#![no_main]

use std::collections::HashSet;

use libfuzzer_sys::fuzz_target;
use visualarts_siglus::Scene;
use visualarts_siglus::text::{
    CharMap, Game, Issue, Translation, add_reference, entries, export, fill_from_txt, read_txt,
};

/// A line of `rows` is an instruction, and what it pushes: `s` pushes a
/// string, `v` a number, `n` and `t` push a string and use it as a name and
/// as a message, and `c` and `=` are a command and a comparison.
fn build(rows: &str) -> Vec<u8> {
    let (mut code, mut index, mut pool) = (Vec::new(), Vec::new(), Vec::new());
    let mut count = 0u32;
    for row in rows.split('\n') {
        let mut chars = row.chars();
        let kind = chars.next().unwrap_or_default();
        let text = chars.as_str();
        if matches!(kind, 's' | 'n' | 't') {
            code.push(2);
            code.extend(20u32.to_le_bytes());
            code.extend(count.to_le_bytes());
            let units: Vec<u16> = text.encode_utf16().collect();
            index.extend((pool.len() as u32 / 2).to_le_bytes());
            index.extend((units.len() as u32).to_le_bytes());
            let key = count.wrapping_mul(28807) as u16;
            pool.extend(units.iter().flat_map(|unit| (unit ^ key).to_le_bytes()));
            count += 1;
        }
        match kind {
            'v' => {
                code.push(2);
                code.extend(10u32.to_le_bytes());
                code.extend(text.parse::<i32>().unwrap_or(60_500_026).to_le_bytes());
            }
            'n' => code.push(0x32),
            't' => code.extend([0x31, 0, 0, 0, 0]),
            'c' => {
                code.push(0x30);
                code.extend([0; 16]);
            }
            '=' => code.extend([0x22, 20, 0, 0, 0, 20, 0, 0, 0, 0x10]),
            _ => {}
        }
    }
    let mut file = 0x84u32.to_le_bytes().to_vec();
    let mut start = 0x84;
    for (size, count) in [
        (code.len(), code.len() as u32),
        (index.len(), count),
        (pool.len(), count),
    ] {
        file.extend((start as u32).to_le_bytes());
        file.extend(count.to_le_bytes());
        start += size;
    }
    file.resize(0x84, 0);
    [file, code, index, pool].concat()
}

fn check(rows: &str, txt: &str, charmap: &str) {
    let scene = Scene::parse(&build(rows)).unwrap();
    let game = Game {
        scenes: HashSet::from(["共通".to_owned()]),
        ..Game::default()
    };
    let texts = entries(&scene, &game);
    let numbers: Vec<usize> = texts.iter().flat_map(|t| t.numbers.clone()).collect();
    let unique: HashSet<&usize> = numbers.iter().collect();
    assert_eq!(unique.len(), numbers.len());

    let (lines, _) = read_txt(txt);
    let mut catalog = export("a", &texts, "es", None);
    fill_from_txt(&mut catalog, &scene, &texts, lines.clone(), None);
    let mut translation = Translation::default();
    assert_eq!(translation.add_catalog("a.po", &catalog), []);
    let applied = translation.apply("a", &scene, &texts, None);

    // What was just exported is neither stale nor unknown.
    let mut skipped = HashSet::new();
    for issue in &applied.issues {
        match issue {
            Issue::Encoding { context, .. } => skipped.insert(context.clone()),
            other => panic!("{other}"),
        };
    }
    let read = Scene::parse(applied.scene.as_bytes()).unwrap();
    assert_eq!(read.instructions(), scene.instructions());
    let mut expected: Vec<Option<String>> =
        (0..scene.string_count()).map(|n| scene.string(n)).collect();
    let mut translated = 0;
    for (message, entry) in catalog.messages.iter().zip(&texts) {
        let context = message.context.as_ref().unwrap();
        if message.is_translated() && !skipped.contains(context) {
            translated += 1;
            for &number in &entry.numbers {
                expected[number] = Some(message.string.clone());
            }
        }
    }
    assert_eq!(applied.progress.translated, translated);
    for (n, expected) in expected.into_iter().enumerate() {
        assert_eq!(read.string(n), expected);
    }
    add_reference(&mut catalog, &scene, &read).unwrap();

    if let Ok(map) = CharMap::parse(charmap) {
        let mut catalog = export("a", &texts, "", Some(&map));
        fill_from_txt(&mut catalog, &scene, &texts, lines, Some(&map));
        let mut translation = Translation::default();
        translation.add_catalog("a.po", &catalog);
        let applied = translation.apply("a", &scene, &texts, Some(&map));
        assert!(!(applied.issues.iter()).any(|issue| matches!(issue, Issue::Stale { .. })));
        Scene::parse(applied.scene.as_bytes()).unwrap();
    }
}

// The instructions of a scene, a text file of the Python tool and a character
// map, split by NULs.
fuzz_target!(|data: &str| {
    let mut parts = data.splitn(3, '\0');
    let mut next = || parts.next().unwrap_or_default();
    let (rows, txt, charmap) = (next(), next(), next());
    check(rows, txt, charmap);
});
