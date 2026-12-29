//! Checks against a real game install.
//!
//! Set `SIGLUS_GAME_DIR` to the 星織ユメミライ Perfect Edition folder, the one
//! with `SiglusEngine.exe`. Without it these tests are skipped, so CI never
//! needs copyrighted data. Run them in release.

use std::collections::BTreeMap;
use std::path::PathBuf;

use visualarts_siglus::{Dbs, ScenePck, Value, gameexe};

fn read(name: &str) -> Option<Vec<u8>> {
    let dir = std::env::var_os("SIGLUS_GAME_DIR").map(PathBuf::from)?;
    Some(std::fs::read(dir.join(name)).unwrap_or_else(|e| panic!("{name}: {e}")))
}

#[test]
fn scene_pack_reads_and_writes_back() {
    let Some(file) = read("Scene.pck") else {
        return;
    };
    let pack = ScenePck::parse(file.clone()).unwrap();
    assert_eq!(pack.names().len(), 510);
    for (i, name) in pack.names().iter().enumerate() {
        let scene = pack.scene(i).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(scene[..4], [0x84, 0, 0, 0], "{name}");
    }
    let mut out = Vec::new();
    pack.write(&mut out, &BTreeMap::new()).unwrap();
    assert!(out == file, "the pack written differs");

    let changed = BTreeMap::from([(7, pack.scene(8).unwrap())]);
    let mut out = Vec::new();
    pack.write(&mut out, &changed).unwrap();
    let edited = ScenePck::parse(out).unwrap();
    for i in 0..510 {
        let from = if i == 7 { 8 } else { i };
        assert!(edited.scene(i).unwrap() == pack.scene(from).unwrap());
    }
}

#[test]
fn the_key_is_found_from_the_scenes() {
    let Some(file) = read("Scene.pck") else {
        return;
    };
    let pack = ScenePck::parse(file).unwrap();
    assert!(pack.key().is_some());
    assert_eq!(pack.find_key().as_ref(), pack.key());
}

#[test]
fn configuration_reads_and_writes_back() {
    let Some(file) = read("Gameexe.dat") else {
        return;
    };
    let text = gameexe::read(&file, None).unwrap();
    assert!(text.lines().any(|line| line.starts_with("#GAMENAME")));
    let edited = gameexe::write(&text, &file, None).unwrap();
    assert_eq!(gameexe::read(&edited, None).unwrap(), text);
}

#[test]
fn tables_read() {
    for (name, columns) in [("BGM_LIST", 5), ("CALENDAR", 21), ("name_chg", 2)] {
        let Some(file) = read(&format!("dat/{name}.dbs")) else {
            return;
        };
        let table = Dbs::parse(&file).unwrap();
        assert_eq!(table.columns.len(), columns, "{name}");
        assert!(!table.rows.is_empty(), "{name}");
        let texts = table.rows.iter().flat_map(|(_, values)| values);
        for value in texts {
            if let Value::Text(text) = value {
                assert!(!text.contains(char::REPLACEMENT_CHARACTER), "{name}");
            }
        }
    }
}
