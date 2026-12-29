#![no_main]

use std::collections::BTreeMap;

use libfuzzer_sys::fuzz_target;
use visualarts_siglus::Scene;
use visualarts_siglus::text::{Game, entries, export};

fn check(file: &[u8]) {
    let Ok(scene) = Scene::parse(file) else {
        return;
    };
    assert_eq!(scene.as_bytes(), file);
    assert!(scene.listing().lines().count() >= scene.instructions().len());
    let texts = entries(&scene, &Game::default());
    assert_eq!(export("a", &texts, "", None).messages.len(), texts.len());

    let count = scene.string_count();
    for (part, more) in [(1, ""), (3, "ñ𝄞"), (1, "a longer text")] {
        let changed: BTreeMap<usize, String> = (0..count)
            .step_by(part)
            .map(|n| {
                let text = scene.string(n).unwrap();
                let text = if more.is_empty() {
                    String::new()
                } else {
                    text + more
                };
                (n, text)
            })
            .collect();
        let edited = scene.with_strings(&changed);
        let read = Scene::parse(edited.as_bytes()).unwrap();
        assert_eq!(read.instructions(), scene.instructions());
        for n in 0..count {
            let expected = changed.get(&n).cloned().or(scene.string(n));
            assert_eq!(read.string(n), expected);
        }
        // Going on from an edited scene, and back.
        let back = (0..count).map(|n| (n, scene.string(n).unwrap())).collect();
        let back = Scene::parse(edited.with_strings(&back).as_bytes()).unwrap();
        assert!((0..count).all(|n| back.string(n) == scene.string(n)));
    }
}

/// A scene with this bytecode, as many flags as `lines` and some strings;
/// `order` moves its tables.
fn build(order: u8, lines: &[u8], code: &[u8]) -> Vec<u8> {
    let strings = ["one", "", "星 two", "a_1"];
    let (mut index, mut pool) = (Vec::new(), Vec::new());
    for (n, string) in strings.iter().enumerate() {
        let units: Vec<u16> = string.encode_utf16().collect();
        index.extend((pool.len() as u32 / 2).to_le_bytes());
        index.extend((units.len() as u32).to_le_bytes());
        let key = (n * 28807) as u16;
        pool.extend(units.iter().flat_map(|unit| (unit ^ key).to_le_bytes()));
    }
    let flags: Vec<u8> = lines
        .iter()
        .flat_map(|&n| u32::from(n).to_le_bytes())
        .collect();
    let mut parts = [
        (0, code.len(), code),
        (1, strings.len(), &index),
        (2, strings.len(), &pool),
        (15, lines.len(), &flags),
    ];
    parts.rotate_left(usize::from(order % 4));
    let mut tables = [(0x84u32, 0u32); 16];
    let mut out = vec![0; 0x84];
    for (table, count, bytes) in parts {
        tables[table] = (out.len() as u32, count as u32);
        out.extend(bytes);
    }
    out[..4].copy_from_slice(&0x84u32.to_le_bytes());
    for (n, (start, count)) in tables.into_iter().enumerate() {
        out[4 + 8 * n..][..4].copy_from_slice(&start.to_le_bytes());
        out[8 + 8 * n..][..4].copy_from_slice(&count.to_le_bytes());
    }
    out
}

// A scene, or the lines of four read flags and the bytecode of one.
fuzz_target!(|data: &[u8]| {
    match data.split_first() {
        Some((0, data)) => check(data),
        Some((&order, data)) => {
            if let Some((lines, code)) = data.split_first_chunk::<4>() {
                check(&build(order, lines, code));
            }
        }
        None => {}
    }
});
