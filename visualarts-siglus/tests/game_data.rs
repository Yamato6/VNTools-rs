//! Checks against a real game install.
//!
//! Set `SIGLUS_GAME_DIR` to the 星織ユメミライ Perfect Edition folder, the one
//! with `SiglusEngine.exe`. Without it these tests are skipped, so CI never
//! needs copyrighted data. Run them in release.

use std::collections::BTreeMap;
use std::path::PathBuf;

use visualarts_siglus::scene::Operation;
use visualarts_siglus::text::{self, Game, TextKind};
use visualarts_siglus::{Dbs, G00, Scene, ScenePck, Value, gameexe, nwa, omv, ovk};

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
fn scenes_disassemble_and_give_their_text() {
    let Some(file) = read("Scene.pck") else {
        return;
    };
    let pack = ScenePck::parse(file).unwrap();
    let game = Game {
        scenes: pack.names().iter().cloned().collect(),
        ..Game::default()
    };
    let (mut messages, mut names, mut others) = (0, 0, 0);
    for (i, name) in pack.names().iter().enumerate() {
        let scene = Scene::parse(&pack.scene(i).unwrap());
        let scene = scene.unwrap_or_else(|e| panic!("{name}: {e}"));
        // Every flag is used, in order.
        let flags = scene
            .instructions()
            .iter()
            .filter_map(|i| match i.operation {
                Operation::Text(flag) => Some(flag),
                Operation::Command { read_flag, .. } => read_flag,
                _ => None,
            });
        assert!(flags.eq(0..scene.read_flag_count() as i32), "{name}");

        let entries = text::entries(&scene, &game);
        let mut longer = BTreeMap::new();
        for entry in &entries {
            match entry.kind {
                TextKind::Message => messages += 1,
                TextKind::Name => names += entry.numbers.len(),
                TextKind::Other | TextKind::Compared => others += 1,
            }
            for &number in &entry.numbers {
                longer.insert(number, format!("{} y más", entry.text));
            }
        }
        let edited = scene.with_strings(&longer);
        let edited = Scene::parse(edited.as_bytes()).unwrap();
        assert_eq!(edited.instructions(), scene.instructions(), "{name}");
        for number in 0..scene.string_count() {
            let original = scene.string(number);
            let expected = longer.get(&number).cloned().or(original);
            assert_eq!(edited.string(number), expected, "{name} {number}");
        }
    }
    // Those of the English patch, without the empty ones.
    assert_eq!((messages, names, others), (93_886, 60_604, 2_771));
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

/// The files of a folder with an extension, in order.
fn files(folder: &str, extension: &str) -> Vec<PathBuf> {
    let Some(dir) = std::env::var_os("SIGLUS_GAME_DIR").map(PathBuf::from) else {
        return Vec::new();
    };
    let items = std::fs::read_dir(dir.join(folder)).unwrap();
    let mut files: Vec<_> = items.map(|item| item.unwrap().path()).collect();
    files.retain(|path| path.extension().is_some_and(|e| e == extension));
    files.sort();
    files
}

#[test]
fn pictures_read_and_write_back() {
    let files = files("g00", "g00");
    assert!(files.is_empty() || files.len() == 3896);
    // One in 40; all of them take minutes.
    std::thread::scope(|scope| {
        for start in 0..4 {
            let files = files.iter().skip(start * 40).step_by(160);
            scope.spawn(move || {
                for path in files {
                    let file = std::fs::read(path).unwrap();
                    let picture = G00::parse(&file).unwrap_or_else(|e| panic!("{path:?}: {e}"));
                    let mut edited = picture.clone();
                    if picture.is_whole() {
                        let whole = picture.whole().unwrap();
                        assert_eq!(edited.replace_whole(&whole), Ok(0), "{path:?}");
                    }
                    let written = G00::parse(&edited.to_bytes().unwrap()).unwrap();
                    assert!(written == picture, "{path:?}");
                }
            });
        }
    });
}

#[test]
fn sounds_read() {
    let files = [files("bgm", "nwa"), files("wav", "nwa")].concat();
    assert!(files.is_empty() || files.len() == 637);
    for path in files.iter().step_by(8) {
        let sound = nwa::decode(&std::fs::read(path).unwrap());
        let sound = sound.unwrap_or_else(|e| panic!("{path:?}: {e}"));
        assert_eq!(sound.bits, 16, "{path:?}");
    }
}

#[test]
fn voices_and_movies_are_ogg() {
    let archives = files("koe", "ovk");
    assert!(archives.is_empty() || archives.len() == 594);
    for path in archives.iter().step_by(8) {
        let archive = std::fs::read(path).unwrap();
        for voice in ovk::read(&archive).unwrap() {
            assert!(
                voice.data(&archive).unwrap().starts_with(b"OggS"),
                "{path:?}"
            );
        }
    }
    for path in files("mov", "omv") {
        let start = omv::ogg_start(std::fs::File::open(&path).unwrap()).unwrap();
        assert!(start.is_some(), "{path:?}");
    }
}
