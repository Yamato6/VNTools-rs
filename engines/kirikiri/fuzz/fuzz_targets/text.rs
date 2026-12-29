#![no_main]

use std::collections::{BTreeMap, HashMap, HashSet};

use kirikiri::Database;
use kirikiri::sqlite::Value;
use kirikiri::text::{
    Databases, GameText, Issue, Key, Translation, export, fill_from_txt, read_txt,
};
use libfuzzer_sys::fuzz_target;

const SCENE: [(&str, &str); 3] = [
    ("name", "CREATE TABLE name (id INTEGER PRIMARY KEY, name)"),
    (
        "storage",
        "CREATE TABLE storage (id INTEGER PRIMARY KEY, name)",
    ),
    (
        "scene",
        "CREATE TABLE scene (id INTEGER PRIMARY KEY, storage, title)",
    ),
];
const DATA: [(&str, &str); 2] = [
    (
        "text",
        "CREATE TABLE text (scene, idx, name, disp, text, voice)",
    ),
    ("next", "CREATE TABLE next (scene, idx, text)"),
];
/// The columns in another order, and one more.
const PATCH: [(&str, &str); 2] = [
    (
        "text",
        "CREATE TABLE text (text, disp, scene, idx, name, voice, state)",
    ),
    ("next", "CREATE TABLE next (scene, idx, next, text)"),
];

fn value(text: &str) -> Value {
    match text.parse() {
        Ok(number) => Value::Integer(number),
        Err(_) if text.is_empty() => Value::Null,
        Err(_) => Value::Text(text.to_owned()),
    }
}

/// A line of `data` is a row: a letter for the table, and its values split
/// by `|`.
fn build(data: &str) -> Databases {
    let [mut scene, mut base, mut patch] =
        [&SCENE[..], &DATA, &PATCH].map(|tables| Database::new(tables).unwrap());
    let mut has_patch = false;
    for line in data.lines() {
        let mut chars = line.chars();
        let (db, table) = match chars.next() {
            Some('n') => (&mut scene, "name"),
            Some('s') => (&mut scene, "storage"),
            Some('c') => (&mut scene, "scene"),
            Some('t') => (&mut base, "text"),
            Some('x') => (&mut base, "next"),
            Some('T') => (&mut patch, "text"),
            Some('X') => (&mut patch, "next"),
            _ => continue,
        };
        has_patch |= line.starts_with(['T', 'X']);
        let values = chars.as_str().split('|').map(value).collect();
        db.table_mut(table).unwrap().push(values);
    }
    Databases {
        scene,
        data: base,
        patch: has_patch.then_some(patch),
    }
}

fn owned(texts: HashMap<Key, &str>) -> BTreeMap<Key, String> {
    texts.into_iter().map(|(k, t)| (k, t.to_owned())).collect()
}

fn check(dbs: &Databases, txt: &str, envinit: &str) {
    let game = GameText::new(dbs).unwrap();
    let (mut texts, _) = read_txt(txt);
    let mut translation = Translation::default();
    let mut expected = owned(game.by_key());
    // Two lines may have one number, and then only one of them is found.
    let count: usize = game.entries().map(|entry| entry.keys.len()).sum();
    let is_unique = count == expected.len();
    let mut changes = Vec::new();
    for script in &game.scripts {
        let mut catalog = export(script, "es", &HashMap::new());
        fill_from_txt(&mut catalog, script, &mut texts);
        for (message, entry) in catalog.messages.iter().zip(&script.entries) {
            if message.is_translated() {
                changes.push((entry.keys.clone(), message.string.clone()));
            }
        }
        let issues = translation.add_catalog("a.po", &catalog);
        assert!(issues.is_empty() || !is_unique, "{issues:?}");
    }
    let applied = translation.apply(dbs, Some(envinit)).unwrap();
    if !is_unique {
        return;
    }
    assert_eq!(applied.progress.total, game.entries().count());

    // What was just exported is neither stale nor unknown.
    let mut skipped = HashSet::new();
    for issue in &applied.issues {
        match issue {
            Issue::Control { key, .. } | Issue::Blank { key } => {
                skipped.insert(*key);
            }
            Issue::Codes { .. } | Issue::LostCharacter { .. } | Issue::SameName { .. } => {}
            other => panic!("{other}"),
        }
    }
    assert_eq!(applied.progress.translated + skipped.len(), changes.len());
    for (keys, text) in changes {
        if !skipped.contains(&keys[0]) {
            expected.extend(keys.into_iter().map(|key| (key, text.clone())));
        }
    }

    // The files that go to the game have the new texts, and the others as
    // they were.
    let [scene, patch] = [&applied.scene, &applied.patch].map(|db| db.to_bytes().unwrap());
    let new = Databases::parse(&scene, &dbs.data.to_bytes().unwrap(), Some(&patch)).unwrap();
    assert_eq!(owned(GameText::new(&new).unwrap().by_key()), expected);
}

// The rows of the databases, a text file of the Python tool and envinit.tjs,
// split by NULs.
fuzz_target!(|data: &str| {
    let mut parts = data.splitn(3, '\0');
    let mut next = || parts.next().unwrap_or_default();
    let (rows, txt, envinit) = (next(), next(), next());
    check(&build(rows), txt, envinit);
});
