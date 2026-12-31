//! Checks against a real game install.
//!
//! Set `NEXAS_GAME_DIR` to the マジこい！ folder, the one with `まじこい.exe`.
//! Without it these tests are skipped, so CI never needs copyrighted data.
//! Run them in release: the packs hold 7 GB.

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufReader, Read, Write};
use std::path::PathBuf;

use giga_nexas::dat::Table;
use giga_nexas::fil::Mask;
use giga_nexas::pac::unique_paths;
use giga_nexas::script::{Layout, Script, TextKind};
use giga_nexas::spm::{Picture, Spm};
use giga_nexas::text::{self, Document, Translation};
use giga_nexas::visual;
use giga_nexas::{Compression, Member, Pac, PacWriter, lzss};

/// The English patch replaces some packs and keeps the original ones in
/// `Back Up`: those are the ones to read.
fn game_file(name: &str) -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("NEXAS_GAME_DIR")?);
    let original = dir.join("Back Up").join(name);
    Some(if original.is_file() {
        original
    } else {
        dir.join(name)
    })
}

/// A writer that checks every byte against a reader instead of storing it.
struct Compare<R: Read> {
    original: R,
    position: u64,
}

impl<R: Read> Write for Compare<R> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let mut expected = vec![0u8; data.len()];
        self.original.read_exact(&mut expected)?;
        if let Some(i) = expected.iter().zip(data).position(|(a, b)| a != b) {
            panic!("first difference at {:#x}", self.position + i as u64);
        }
        self.position += data.len() as u64;
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Reads every member and writes the pack again: it must give its bytes.
/// `repeated` is how many members repeat an earlier name.
fn check_pack(name: &str, members: usize, compression: Compression, repeated: usize) {
    let Some(path) = game_file(name) else { return };
    let mut pac = Pac::open(&path).unwrap();
    let entries = pac.entries().to_vec();
    assert_eq!(entries.len(), members);
    assert_eq!(pac.compression(), compression);
    assert!(!pac.has_plain_index());
    let numbered = unique_paths(&entries)
        .iter()
        .zip(&entries)
        .filter(|(path, entry)| **path != entry.name)
        .count();
    assert_eq!(numbered, repeated);

    let compare = Compare {
        original: BufReader::new(File::open(&path).unwrap()),
        position: 0,
    };
    let mut writer = PacWriter::new(compare, members as u32, compression).unwrap();
    for entry in &entries {
        let stored = pac.read_stored(entry).unwrap();
        let member = Member::Stored {
            bytes: &stored,
            size: entry.size,
        };
        writer.write_member(&entry.name_bytes, member).unwrap();
        if compression != Compression::None {
            pac.unpack(entry, stored).unwrap();
        }
    }
    let compare = writer.finish().unwrap();
    let len = std::fs::metadata(&path).unwrap().len();
    assert_eq!(compare.position, len, "shorter than the original");
}

/// One test per pack, so they run at the same time.
macro_rules! pack_tests {
    ($($test:ident: $name:literal, $members:literal, $compression:ident, $repeated:literal;)*) => {
        $(#[test]
        fn $test() {
            check_pack($name, $members, Compression::$compression, $repeated);
        })*
    };
}

pack_tests! {
    bgm: "Bgm.pac", 116, None, 58;
    config: "Config.pac", 19, Zlib, 0;
    face: "Face.pac", 16264, Zlib, 10410;
    script: "Script.pac", 27, Zlib, 0;
    se: "Se.pac", 256, None, 0;
    stand: "Stand.pac", 23065, Zlib, 0;
    system: "System.pac", 6098, Zlib, 528;
    thumbnail: "Thumbnail.pac", 973, Lzss, 0;
    update: "Update.pac", 5, None, 0;
    visual: "Visual.pac", 961, Zlib, 0;
    voice: "Voice.pac", 12454, None, 0;
    voice2: "Voice2.pac", 11804, None, 0;
    voice3: "Voice3.pac", 17330, None, 0;
    voice4: "Voice4.pac", 14811, None, 7;
}

/// The thumbnails are what [`lzss::encode`] writes, then leftover bytes.
#[test]
fn the_lzss_encoder_is_the_games() {
    let Some(path) = game_file("Thumbnail.pac") else {
        return;
    };
    let mut pac = Pac::open(path).unwrap();
    for entry in pac.entries().to_vec() {
        let stored = pac.read_stored(&entry).unwrap();
        let encoded = lzss::encode(&pac.read(&entry).unwrap());
        assert!(stored.starts_with(&encoded), "{}", entry.name);
        assert!(stored.len() - encoded.len() <= 16, "{}", entry.name);
    }
}

/// The members of a pack with one extension: name and contents.
fn members(pack: &str, extension: &str) -> Vec<(String, Vec<u8>)> {
    let Some(path) = game_file(pack) else {
        return Vec::new();
    };
    let mut pac = Pac::open(path).unwrap();
    let entries = pac.entries().to_vec();
    entries
        .iter()
        .filter(|e| e.extension() == extension)
        .map(|e| (e.name.clone(), pac.read(e).unwrap()))
        .collect()
}

/// `groups` is how many times each sprite repeats its animations.
fn check_sprites(pack: &str, sprites: usize, groups: usize) {
    if game_file(pack).is_none() {
        return;
    }
    let files = members(pack, "spm");
    assert_eq!(files.len(), sprites);
    for (name, data) in files {
        let spm = Spm::parse(&data).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(spm.rest.is_empty(), "{name}");
        assert_eq!(spm.groups.len(), groups, "{name}");
        assert!(spm.groups.iter().all(|g| *g == spm.groups[0]), "{name}");
        assert!(spm.groups[0].patterns_per_frame == 1, "{name}");
        for pattern in &spm.patterns {
            assert_eq!(pattern.unknown, [0; 3], "{name}");
        }
    }
}

#[test]
fn system_sprites_are_read_to_the_end() {
    check_sprites("System.pac", 126, 2);
}

#[test]
fn stand_sprites_are_read_to_the_end() {
    check_sprites("Stand.pac", 6507, 1);
}

#[test]
fn masks_and_tables_round_trip() {
    if game_file("System.pac").is_none() {
        return;
    }
    let masks = members("System.pac", "fil");
    assert_eq!(masks.len(), 19);
    for (name, data) in masks {
        assert_eq!(Mask::parse(&data).unwrap().to_bytes(), data, "{name}");
    }
    let tables = members("Config.pac", "dat");
    assert_eq!(tables.len(), 19);
    for (name, data) in tables {
        match Table::parse(&data) {
            Ok(table) => assert_eq!(table.to_bytes(), data, "{name}"),
            // A leftover that is no table.
            Err(_) => assert_eq!(name, "TDM45.dat"),
        }
    }
}

/// Black is what a part leaves as it was: nothing else it draws is as it was,
/// and no part goes out of its picture.
#[test]
fn parts_of_event_pictures_fit_on_their_base() {
    if game_file("Visual.pac").is_none() {
        return;
    }
    let tables = members("Config.pac", "dat");
    let (_, table) = tables
        .iter()
        .find(|(name, _)| name == "Visual.dat")
        .unwrap();
    let table = Table::parse(table).unwrap();
    assert_eq!(table.rows.len(), 961);
    let partials = visual::partials(&table).unwrap();
    assert_eq!(partials.len(), 578);
    let pictures: HashMap<String, Picture> = members("Visual.pac", "bmp")
        .into_iter()
        .map(|(name, data)| (name, visual::decode_bmp(&data).unwrap()))
        .collect();
    assert_eq!(pictures.len(), 961);
    let (mut kept, mut drawn) = (0usize, 0usize);
    for partial in &partials {
        let (base, part) = (&pictures[&partial.base], &pictures[&partial.name]);
        assert!(!partials.iter().any(|p| p.name == partial.base));
        let (x, y) = (partial.x as u32, partial.y as u32);
        assert!(x + part.width <= base.width && y + part.height <= base.height);
        let mut keyed = part.clone();
        visual::clear_black(&mut keyed);
        let whole = visual::compose(base, &keyed, partial);
        for row in 0..part.height {
            for column in 0..part.width {
                let at = |p: &Picture, x: u32, y: u32| {
                    let i = ((y * p.width + x) * 4) as usize;
                    p.pixels[i..i + 4].to_vec()
                };
                let over = at(part, column, row);
                let under = at(base, x + column, y + row);
                if over[..3] == [0, 0, 0] {
                    kept += 1;
                    assert_eq!(at(&whole, x + column, y + row), under);
                } else {
                    drawn += 1;
                    assert_ne!(over, under, "{}", partial.name);
                }
            }
        }
    }
    assert_eq!((kept, drawn), (76_103_043, 18_501_892));
}

#[test]
fn scripts_round_trip_and_their_jumps_have_labels() {
    if game_file("Script.pac").is_none() {
        return;
    }
    let scripts = members("Script.pac", "bin");
    assert_eq!(scripts.len(), 27);
    let mut texts = std::collections::BTreeMap::new();
    for (name, data) in scripts {
        let script = Script::parse(&data).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(script.layout, Layout::Single, "{name}");
        assert_eq!(script.to_bytes(), data, "{name}");

        // Every string is used once, by a call.
        let mut used: Vec<usize> = script
            .string_uses(&script.code)
            .iter()
            .map(|u| {
                assert!(u.call.is_some(), "{name}: {u:?}");
                u.string
            })
            .collect();
        used.sort_unstable();
        assert!(used.into_iter().eq(0..script.strings.len()), "{name}");
        for kind in script.texts().into_values() {
            *texts.entry(kind).or_insert(0) += 1;
        }

        // The scenes are those of the code, in its order.
        let args = |op| {
            let code = script.code.iter();
            code.filter(move |i| i.op == op).map(|i| i.arg)
        };
        let scenes = script.symbols().unwrap().scenes;
        assert!(args(27).eq(scenes.iter().map(|s| s.id as u32)), "{name}");

        // A jump goes to its label or, without one, to its block's end.
        let labels: std::collections::HashSet<u32> = args(3).collect();
        for target in args(1).chain(args(2)) {
            assert!(
                labels.contains(&target) || labels.contains(&(target | 0xFFFF)),
                "{name}: {target:#x}"
            );
        }
    }
    assert_eq!(
        texts.into_iter().collect::<Vec<_>>(),
        [
            (TextKind::Name, 76596),
            (TextKind::Choice, 452),
            (TextKind::Message, 93555),
            (TextKind::Title, 27),
        ]
    );
}

/// Exports a member with every text translated as itself and a letter, and
/// applies that: only the texts change.
#[test]
fn texts_are_exported_and_applied() {
    if game_file("Script.pac").is_none() {
        return;
    }
    for (pack, extension, expected) in [("Script.pac", "bin", 170_630), ("Config.pac", "dat", 1102)]
    {
        let documents: Vec<(String, Document)> = members(pack, extension)
            .into_iter()
            .filter_map(|(name, data)| Some((name, Document::parse(extension, &data).ok()?)))
            .collect();
        let known = text::known_texts(documents.iter().map(|(_, document)| document));
        let mut total = 0;
        for (name, document) in &documents {
            let mut catalog = text::export(name, document, &known, "", None);
            total += catalog.messages.len();
            for message in &mut catalog.messages {
                message.string = format!("{} x", message.id);
            }
            let mut translation = Translation::default();
            assert_eq!(translation.add_catalog(name, &catalog), []);
            let applied = translation.apply(name, document, &known, None);
            assert_eq!(applied.issues, [], "{name}");
            assert_eq!(applied.progress.translated, catalog.messages.len());
            let grown = applied.document.to_bytes().len() - document.to_bytes().len();
            assert_eq!(grown, 2 * catalog.messages.len(), "{name}");
        }
        assert_eq!(total, expected);
    }
}
