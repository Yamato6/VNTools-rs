//! Checks against a real サマーラディッシュ２ install.
//!
//! Set `SUMMER_RADISH2_GAME_DIR` to the folder that contains `PACK\`. Without
//! it these tests are skipped, so CI never needs copyrighted data.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Cursor;
use std::path::PathBuf;

use overflow_mainsystem::lz;
use overflow_mainsystem::pack::{
    self, DATA_OFFSET, Entry, FOOTER_SIZE, KEY_SUMMER_RADISH2, Key, NewMember,
};
use overflow_mainsystem::{Pack, PackGroup};

fn pack_path(name: &str) -> Option<PathBuf> {
    let dir = std::env::var_os("SUMMER_RADISH2_GAME_DIR")?;
    Some(PathBuf::from(dir).join("PACK").join(format!("{name}.cmp")))
}

/// Expected members per (folder, extension, compressed).
type Census = &'static [(&'static str, &'static str, bool, usize)];
const SUMMER_RADISH2: &[(&str, Census)] = &[
    (
        "GRAPHIC",
        &[
            ("", "BGD", false, 39),
            ("", "CGD", false, 194),
            ("", "CHR", true, 213),
            ("ALPMASK", "ALP", true, 29),
            ("CALENDAR", "CGD", false, 14),
            ("CONFIG", "CGD", false, 1),
            ("CONFIG", "CMAP", false, 1),
            ("CONFIG", "CMAP", true, 1),
            ("CONFIG", "TEXB", true, 1),
            ("ENDING", "CGD", false, 8),
            ("KANJYO", "CGD", false, 3),
            ("KANJYO", "CHR", true, 40),
            ("KANJYO", "TEXB", true, 1),
            ("MAP", "CGD", false, 4),
            ("MAP", "CMAP", true, 1),
            ("MAP", "TEXB", false, 1),
            ("MAP", "TEXB", true, 3),
            ("MESFRAME", "CMAP", false, 1),
            ("MESFRAME", "CMAP", true, 1),
            ("MESFRAME", "TEXB", true, 4),
            ("MODE", "CGD", false, 3),
            ("MODE", "CMAP", false, 3),
            ("MODE", "TEXB", true, 3),
            ("SAVELOAD", "CGD", false, 2),
            ("SAVELOAD", "CMAP", true, 1),
            ("SAVELOAD", "TEXB", false, 2),
            ("TITLE", "CGD", false, 3),
            ("TITLE", "TEXB", true, 1),
            ("UNIFORM", "CGD", false, 4),
            ("UNIFORM", "CMAP", false, 2),
            ("UNIFORM", "TEXB", true, 2),
        ],
    ),
    ("INI", &[("", "INI", true, 10)]),
    ("SCRIPT", &[("", "XML", true, 65)]),
    (
        "SOUND",
        &[
            ("BGM", "OGG", false, 20),
            ("BGM/INTORO", "OGG", false, 16),
            ("SE", "OGG", false, 91),
            ("SE/SELMAP", "OGG", false, 9),
            ("SE/SELUNI", "OGG", false, 8),
        ],
    ),
    (
        "VOICE",
        &[
            ("LOGO", "OGG", false, 4),
            ("MAP", "OGG", false, 17),
            ("S2_000", "OGG", false, 265),
            ("S2_001", "OGG", false, 197),
            ("S2_002", "OGG", false, 151),
            ("S2_END", "OGG", false, 22),
            ("S2_END2", "OGG", false, 176),
            ("S2_HOME", "OGG", false, 33),
            ("S2_I00", "OGG", false, 456),
            ("S2_K00", "OGG", false, 183),
            ("S2_KUU", "OGG", false, 145),
            ("S2_KUU2", "OGG", false, 224),
            ("S2_MUJI", "OGG", false, 163),
            ("S2_R00", "OGG", false, 375),
            ("S2_RIKA", "OGG", false, 354),
            ("S2_RIKA", "WAV", false, 1),
            ("S2_RIKA2", "OGG", false, 116),
            ("S2_RINN", "OGG", false, 1278),
            ("S2_S00", "OGG", false, 389),
            ("S2_SAYU", "OGG", false, 778),
            ("S2_TOMA", "OGG", false, 84),
            ("S2_TOMA2", "OGG", false, 76),
            ("S2_TOMA3", "OGG", false, 955),
            ("choice", "OGG", false, 15),
            ("choice2", "OGG", false, 18),
            ("follow", "OGG", false, 37),
            ("follow2", "OGG", false, 102),
            ("guest_bugbug", "OGG", false, 1),
            ("guest_comp", "OGG", false, 10),
            ("guest_hime", "OGG", false, 3),
            ("guest_megami", "OGG", false, 3),
            ("guest_megastore", "OGG", false, 5),
            ("guest_pasoapra", "OGG", false, 5),
            ("guest_pasopara", "OGG", false, 5),
            ("guest_pcangel", "OGG", false, 4),
            ("guest_puregirl", "OGG", false, 3),
            ("guest_push", "OGG", false, 2),
            ("guest_tech", "OGG", false, 7),
            ("morning", "OGG", false, 248),
            ("morning2", "OGG", false, 45),
        ],
    ),
    // Patch packs (dated 2004-08-10/12), searched before the main ones.
    (
        "GRAPHIC000",
        &[("MODE", "TEXB", true, 1), ("UNIFORM", "CMAP", true, 1)],
    ),
    ("INI000", &[("", "INI", true, 4)]),
    ("SCRIPT000", &[("", "XML", true, 53)]),
    (
        "VOICE000",
        &[
            ("", "RB", false, 1),
            ("S2_HOME", "OGG", false, 1),
            ("S2_I00", "OGG", false, 1),
            ("S2_TOMA3", "OGG", false, 1),
        ],
    ),
];

/// The unpacked index exactly as stored in the file.
fn raw_index(file: &[u8], key: &Key) -> Vec<u8> {
    let end = file.len() - FOOTER_SIZE as usize;
    let offset = u32::from_le_bytes(file[end + 4..].try_into().unwrap()) as usize;
    let size = u32::from_le_bytes(file[offset..offset + 4].try_into().unwrap()) as usize;
    let mut packed = file[offset + 4..end].to_vec();
    for (i, b) in packed.iter_mut().enumerate() {
        *b ^= key[i % key.len()];
    }
    lz::decompress(&packed, size).unwrap().0
}

/// The unpacked index serialised back from parsed entries.
fn index_of(entries: &[Entry], end: u64) -> Vec<u8> {
    let mut index = Vec::new();
    for e in entries {
        let units: Vec<u16> = e.name.encode_utf16().collect();
        index.extend_from_slice(&(e.offset as u32).to_le_bytes());
        index.push(units.len() as u8);
        index.push(e.flags);
        index.extend_from_slice(&e.reserved.to_le_bytes());
        for u in units {
            index.extend_from_slice(&u.to_le_bytes());
        }
    }
    index.extend_from_slice(&(end as u32).to_le_bytes());
    index.extend_from_slice(&[0; 6]);
    index
}

#[test]
fn every_member_of_every_pack_reads() {
    let mut reserved = BTreeMap::new();
    for &(name, expected) in SUMMER_RADISH2 {
        let Some(path) = pack_path(name) else {
            eprintln!("SUMMER_RADISH2_GAME_DIR not set, skipping {name}");
            return;
        };
        let file = fs::read(&path).unwrap();
        let mut pack =
            Pack::from_reader(Cursor::new(&file)).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(pack.key(), &KEY_SUMMER_RADISH2, "{name}: key");
        let entries = pack.entries().to_vec();

        let mut census = BTreeMap::new();
        for e in &entries {
            let (dir, file) = e.name.rsplit_once('/').unwrap_or(("", &e.name));
            let ext = file.rsplit_once('.').map_or("", |(_, x)| x);
            *census
                .entry((dir.to_owned(), ext.to_ascii_uppercase(), e.is_compressed()))
                .or_insert(0usize) += 1;
        }
        let expected: BTreeMap<_, _> = expected
            .iter()
            .map(|&(d, x, c, n)| ((d.to_owned(), x.to_owned(), c), n))
            .collect();
        assert_eq!(census, expected, "{name} census");

        // The parser keeps every field of the index.
        assert_eq!(
            index_of(&entries, pack.index_offset()),
            raw_index(&file, pack.key()),
            "{name}: index"
        );

        // Members follow the stub back to back and end at the index.
        let mut next = DATA_OFFSET;
        for e in &entries {
            assert_eq!(e.offset, next, "{name}/{}: offset", e.name);
            assert_eq!(e.flags & !1, 0, "{name}/{}: flags", e.name);
            *reserved.entry((name, e.reserved)).or_insert(0usize) += 1;
            next += e.size;
        }
        assert_eq!(next, pack.index_offset(), "{name}: end of members");

        for e in &entries {
            let raw = pack.read_raw(e).unwrap();
            if e.is_compressed() {
                // The stream must end exactly at the member's end.
                let size = u32::from_le_bytes(raw[..4].try_into().unwrap()) as usize;
                let (data, used) = lz::decompress(&raw[4..], size)
                    .unwrap_or_else(|err| panic!("{name}/{}: {err}", e.name));
                assert_eq!(used, raw.len() - 4, "{name}/{}: stream length", e.name);
                assert_eq!(data.len(), size);
            }
        }
    }
    // The +6 word is 0 in the main packs and 1 in every script of
    // SCRIPT000 and in the second copy of each name stored twice in INI000.
    reserved.retain(|_, n| *n != 0);
    let ones: Vec<_> = reserved
        .iter()
        .filter(|((_, word), _)| *word != 0)
        .map(|(&(name, word), &n)| (name, word, n))
        .collect();
    assert_eq!(ones, [("INI000", 1, 2), ("SCRIPT000", 1, 53)], "+6 words");
}

/// Rebuilds every pack with [`pack::write`] and the key it was read with.
/// This crate's LZ encoder is not the original one, so compressed members
/// and the packed index come out different; the stub, the stored members and
/// every member's contents must not.
#[test]
fn every_pack_rebuilds() {
    for (name, _) in SUMMER_RADISH2 {
        let Some(path) = pack_path(name) else {
            eprintln!("SUMMER_RADISH2_GAME_DIR not set, skipping {name}");
            return;
        };
        let file = fs::read(&path).unwrap();
        let mut pack = Pack::from_reader(Cursor::new(&file)).unwrap();
        let entries = pack.entries().to_vec();
        let data: Vec<Vec<u8>> = entries.iter().map(|e| pack.read(e).unwrap()).collect();
        let members: Vec<NewMember<'_>> = entries
            .iter()
            .zip(&data)
            .map(|(e, d)| NewMember {
                name: &e.name,
                data: d,
                compress: e.is_compressed(),
                reserved: e.reserved,
            })
            .collect();
        let stub = &file[..DATA_OFFSET as usize];
        let mut out = Vec::new();
        let size = pack::write(&mut out, pack.key(), stub, &members).unwrap();
        assert_eq!(size, out.len() as u64, "{name}: size");
        assert_eq!(&out[..stub.len()], stub, "{name}: stub");

        let mut rebuilt = Pack::from_reader(Cursor::new(&out)).unwrap();
        assert_eq!(rebuilt.key(), pack.key(), "{name}: key");
        let again = rebuilt.entries().to_vec();
        assert_eq!(again.len(), entries.len(), "{name}: count");
        for ((old, new), d) in entries.iter().zip(&again).zip(&data) {
            assert_eq!(new.name, old.name, "{name}: name");
            assert_eq!(new.flags, old.flags, "{name}/{}: flags", old.name);
            assert_eq!(new.reserved, old.reserved, "{name}/{}: reserved", old.name);
            assert_eq!(&rebuilt.read(new).unwrap(), d, "{name}/{}: data", old.name);
            if !old.is_compressed() {
                assert_eq!(new.size, old.size, "{name}/{}: size", old.name);
            }
        }
        if entries.iter().all(|e| !e.is_compressed()) {
            // Nothing recompressed: the members sit byte for byte where they were.
            let end = pack.index_offset() as usize;
            assert_eq!(&out[..end], &file[..end], "{name}: members");
        }
    }
}

/// Every pack carries the same stub, and `INI000.cmp` holds two members of
/// each of two names.
#[test]
fn stubs_and_duplicate_names() {
    let mut stubs = BTreeSet::new();
    for (name, _) in SUMMER_RADISH2 {
        let Some(path) = pack_path(name) else {
            eprintln!("SUMMER_RADISH2_GAME_DIR not set, skipping {name}");
            return;
        };
        let file = fs::read(&path).unwrap();
        stubs.insert(file[..DATA_OFFSET as usize].to_vec());
        let pack = Pack::from_reader(Cursor::new(&file)).unwrap();
        let mut seen = BTreeSet::new();
        let mut twice = Vec::new();
        for e in pack.entries() {
            if !seen.insert(e.name.to_ascii_uppercase()) {
                twice.push(e.name.as_str());
            }
        }
        // The first copy has +6 word 0, the second 1.
        let expected: &[&str] = if *name == "INI000" {
            &["CGMODE.INI", "CONFIG.INI"]
        } else {
            &[]
        };
        assert_eq!(twice, expected, "{name}: names stored twice");
    }
    assert_eq!(stubs.len(), 1, "stubs");
}

/// What the engine opens once the patch packs are searched first: for each
/// group, how many names resolve to a patch pack, how many of those differ
/// from the main pack's member, and the names only a patch pack has.
#[test]
fn patch_packs_hide_main_members() {
    let Some(dir) = pack_path("GRAPHIC").and_then(|p| p.parent().map(PathBuf::from)) else {
        eprintln!("SUMMER_RADISH2_GAME_DIR not set, skipping");
        return;
    };
    let expected: &[(&str, usize, usize, usize, &[&str])] = &[
        ("GRAPHIC", 586, 2, 2, &[]),
        ("INI", 10, 2, 2, &[]),
        ("SCRIPT", 65, 53, 44, &[]),
        ("SOUND", 144, 0, 0, &[]),
        ("VOICE", 6957, 4, 2, &["S2_TOMA3/1478.ogg", "WaveOgg.rb"]),
    ];
    for &(name, count, patched, changed, new) in expected {
        let mut group = PackGroup::open(&dir, name).unwrap();
        let packs: Vec<PathBuf> = group.packs().map(|(p, _)| p.to_path_buf()).collect();
        let last = packs.len() - 1;
        let mut main = Pack::open(&packs[last]).unwrap();
        let names: Vec<String> = group.names().into_iter().map(String::from).collect();
        assert_eq!(names.len(), count, "{name}: names");
        let (mut seen_patched, mut seen_changed, mut seen_new) = (0, 0, Vec::new());
        for n in &names {
            if group.find(n).unwrap().0 == last {
                continue;
            }
            seen_patched += 1;
            let data = group.read(n).unwrap().unwrap();
            match main.find(n).cloned() {
                None => seen_new.push(n.as_str()),
                Some(e) => seen_changed += usize::from(main.read(&e).unwrap() != data),
            }
        }
        assert_eq!(
            (seen_patched, seen_changed, &seen_new[..]),
            (patched, changed, new),
            "{name}"
        );
    }

    // By name, the engine opens the first CONFIG.INI of INI000.cmp (+6 word
    // 0, "update 1"); the second (+6 word 1) is only reached by version.
    let group = PackGroup::open(&dir, "INI").unwrap();
    let (i, entry) = group.find("config.ini").unwrap();
    assert_eq!((i, entry.reserved), (0, 0));
    let (i, entry) = group.find_version("CONFIG.INI", 1).unwrap();
    assert_eq!((i, entry.reserved), (0, 1));
    // Scripts: by name the patch, version 0 the main pack's copy.
    let group = PackGroup::open(&dir, "SCRIPT").unwrap();
    assert_eq!(group.find("S2_000.XML").unwrap().0, 0);
    assert_eq!(group.find_version("S2_000.XML", 0).unwrap().0, 1);
}
