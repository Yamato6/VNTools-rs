//! Checks against a real ＬＯＳＴ−Ｍ install.
//!
//! Set `LOST_M_GAME_DIR` to the folder that contains `PACK\` (the root of the
//! install, not `Orig\`). Without it these tests are skipped, so CI never
//! needs copyrighted data.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Cursor;
use std::path::PathBuf;

use overflow_mainsystem::lz;
use overflow_mainsystem::pack::{
    self, DATA_OFFSET, Entry, FOOTER_SIZE, KEY_LOST_M, Key, NewMember, PackError,
};
use overflow_mainsystem::{Pack, PackGroup};

/// The install's `PACK` folder.
fn pack_dir() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOST_M_GAME_DIR")?).join("PACK"))
}

fn pack_path(name: &str) -> Option<PathBuf> {
    Some(pack_dir()?.join(format!("{name}.cmp")))
}

/// Expected members per (folder, extension, compressed).
type Census = &'static [(&'static str, &'static str, bool, usize)];
const LOST_M: &[(&str, Census)] = &[
    (
        "GRAPHIC",
        &[
            ("", "BGD", true, 118),
            ("", "CGD", false, 152),
            ("", "CHR", true, 287),
            ("ALPMASK", "ALP", true, 29),
            ("CALENDAR", "CGD", true, 22),
            ("CONFIG", "CGD", false, 1),
            ("CONFIG", "CMAP", true, 1),
            ("CONFIG", "TEXB", true, 1),
            ("ENDING", "CGD", false, 9),
            ("MESFRAME", "CMAP", true, 2),
            ("MESFRAME", "TEXB", true, 4),
            ("MODE", "CGD", false, 3),
            ("MODE", "CMAP", true, 3),
            ("MODE", "TEXB", true, 3),
            ("SAVELOAD", "CGD", false, 2),
            ("SAVELOAD", "CMAP", true, 1),
            ("SAVELOAD", "TEXB", true, 2),
            ("TITLE", "CGD", false, 3),
            ("TITLE", "TEXB", true, 1),
        ],
    ),
    ("INI", &[("", "INI", true, 10)]),
    ("SCRIPT", &[("", "XML", true, 103)]),
    (
        "SOUND",
        &[
            ("BGM", "OGG", false, 21),
            ("BGM/INTORO", "OGG", false, 7),
            ("SE", "OGG", false, 213),
            ("SE/SR11", "OGG", false, 132),
            ("SE/SR2", "OGG", false, 76),
        ],
    ),
    (
        "VOICE",
        &[
            ("0G", "OGG", false, 39),
            ("10AYAKO", "OGG", false, 73),
            ("10B_MISAKO", "OGG", false, 19),
            ("10G", "OGG", false, 37),
            ("10MADOKA", "OGG", false, 41),
            ("10MEIKO", "OGG", false, 42),
            ("10MEIKO2", "OGG", false, 55),
            ("10MISAKO", "OGG", false, 83),
            ("11AYAKO", "OGG", false, 73),
            ("11B_MEIKO", "OGG", false, 116),
            ("11B_MISAKO", "OGG", false, 101),
            ("11MADOKA", "OGG", false, 67),
            ("11MEIKO", "OGG", false, 100),
            ("11MISAKO", "OGG", false, 52),
            ("12AYAKO", "OGG", false, 22),
            ("12B_MEIKO", "OGG", false, 79),
            ("12B_MISAKO", "OGG", false, 48),
            ("12MADOKA", "OGG", false, 16),
            ("12MISAKO", "OGG", false, 39),
            ("13B_MEIKO", "OGG", false, 152),
            ("13B_MISAKO", "OGG", false, 26),
            ("13MADOKA", "OGG", false, 67),
            ("13MISAKO", "OGG", false, 71),
            ("14AYAKO", "OGG", false, 55),
            ("14B_MISAKO", "OGG", false, 67),
            ("14MADOKA", "OGG", false, 41),
            ("14MISAKO", "OGG", false, 73),
            ("15AYAKO", "OGG", false, 105),
            ("15B_AYAKO", "OGG", false, 32),
            ("15B_MISAKO", "OGG", false, 73),
            ("15MADOKA", "OGG", false, 36),
            ("15MISAKO", "OGG", false, 46),
            ("16AYAKO", "OGG", false, 48),
            ("16B_AYAKO", "OGG", false, 79),
            ("16B_MISAKO", "OGG", false, 73),
            ("16MADOKA", "OGG", false, 30),
            ("16MISAKO", "OGG", false, 92),
            ("17AYAKO", "OGG", false, 15),
            ("17B_AYAKO", "OGG", false, 39),
            ("17B_MISAKO", "OGG", false, 79),
            ("17MADOKA", "OGG", false, 5),
            ("17MISAKO", "OGG", false, 24),
            ("18AYAKO", "OGG", false, 13),
            ("18MADOKA", "OGG", false, 42),
            ("18MISAKO", "OGG", false, 18),
            ("19AYAKO", "OGG", false, 34),
            ("19MADOKA", "OGG", false, 21),
            ("19MISAKO", "OGG", false, 73),
            ("1G", "OGG", false, 66),
            ("20AYAKO", "OGG", false, 109),
            ("20MADOKA", "OGG", false, 172),
            ("20MISAKO", "OGG", false, 152),
            ("21AYAKO", "OGG", false, 171),
            ("2G", "OGG", false, 38),
            ("3G", "OGG", false, 48),
            ("4G", "OGG", false, 113),
            ("5G", "OGG", false, 147),
            ("6G", "OGG", false, 103),
            ("7G", "OGG", false, 116),
            ("7MADOKA", "OGG", false, 51),
            ("8AYAKO", "OGG", false, 5),
            ("8G", "OGG", false, 31),
            ("8MADOKA", "OGG", false, 91),
            ("8MEIKO", "OGG", false, 47),
            ("8MISAKO", "OGG", false, 67),
            ("9AYAKO", "OGG", false, 35),
            ("9G", "OGG", false, 28),
            ("9MADOKA", "OGG", false, 80),
            ("9MEIKO", "OGG", false, 32),
            ("9MISAKO", "OGG", false, 20),
            ("ED_B_AYAKO", "OGG", false, 25),
            ("ED_B_MEIKO1", "OGG", false, 17),
            ("ED_B_MISAKO", "OGG", false, 40),
        ],
    ),
    // The one real patch pack, searched before GRAPHIC.
    (
        "GRAPHIC000",
        &[
            ("", "CGD", false, 1),
            ("", "CHR", true, 3),
            ("MODE", "TEXB", true, 2),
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
    for &(name, expected) in LOST_M {
        let Some(path) = pack_path(name) else {
            eprintln!("LOST_M_GAME_DIR not set, skipping {name}");
            return;
        };
        let file = fs::read(&path).unwrap();
        let mut pack =
            Pack::from_reader(Cursor::new(&file)).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(pack.key(), &KEY_LOST_M, "{name}: key");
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

        // Members follow the stub back to back and end at the index; no
        // entry has a version (+6 word) or a flag other than bit 0.
        let mut next = DATA_OFFSET;
        for e in &entries {
            assert_eq!(e.offset, next, "{name}/{}: offset", e.name);
            assert_eq!(e.flags & !1, 0, "{name}/{}: flags", e.name);
            assert_eq!(e.reserved, 0, "{name}/{}: +6 word", e.name);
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
}

/// Rebuilds every pack with [`pack::write`] and the key it was read with.
/// This crate's LZ encoder is not the original one, so compressed members
/// and the packed index come out different; the stub, the stored members and
/// every member's contents must not.
#[test]
fn every_pack_rebuilds() {
    for (name, _) in LOST_M {
        let Some(path) = pack_path(name) else {
            eprintln!("LOST_M_GAME_DIR not set, skipping {name}");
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

/// Every pack carries the same stub and no name twice; `VOICE000.cmp` is
/// that stub and nothing else.
#[test]
fn stubs_and_the_empty_patch_pack() {
    let Some(voice000) = pack_path("VOICE000") else {
        eprintln!("LOST_M_GAME_DIR not set, skipping");
        return;
    };
    let mut stubs = BTreeSet::new();
    for (name, _) in LOST_M {
        let file = fs::read(pack_path(name).unwrap()).unwrap();
        stubs.insert(file[..DATA_OFFSET as usize].to_vec());
        let pack = Pack::from_reader(Cursor::new(&file)).unwrap();
        let mut seen = BTreeSet::new();
        for e in pack.entries() {
            assert!(
                seen.insert(e.name.to_ascii_uppercase()),
                "{name}/{}: twice",
                e.name
            );
        }
    }
    assert_eq!(stubs.len(), 1, "stubs");

    let file = fs::read(&voice000).unwrap();
    assert_eq!(file.len() as u64, DATA_OFFSET, "VOICE000 size");
    assert!(stubs.contains(&file), "VOICE000 is the common stub");
    assert!(matches!(Pack::open(&voice000), Err(PackError::StubOnly)));
}

/// What the engine opens for each group once the patch packs are searched
/// first: the packs it keeps, how many names resolve to a patch pack, how
/// many of those differ from the main pack's member, and the names only a
/// patch pack has. `VOICE000.cmp` does not open, so VOICE is the main pack
/// alone.
#[test]
fn every_group_opens_as_the_engine_does() {
    let Some(dir) = pack_dir() else {
        eprintln!("LOST_M_GAME_DIR not set, skipping");
        return;
    };
    /// Group, its packs, names, from a patch, changed, only in a patch.
    type Group = (
        &'static str,
        &'static [&'static str],
        usize,
        usize,
        usize,
        &'static [&'static str],
    );
    let expected: &[Group] = &[
        (
            "GRAPHIC",
            &["GRAPHIC000.cmp", "GRAPHIC.cmp"],
            645,
            6,
            4,
            &["c25a.CGD"],
        ),
        ("INI", &["INI.cmp"], 10, 0, 0, &[]),
        ("SCRIPT", &["SCRIPT.cmp"], 103, 0, 0, &[]),
        ("SOUND", &["SOUND.cmp"], 449, 0, 0, &[]),
        ("VOICE", &["VOICE.cmp"], 4435, 0, 0, &[]),
    ];
    for &(name, files, count, patched, changed, new) in expected {
        let mut group = PackGroup::open(&dir, name).unwrap();
        let packs: Vec<PathBuf> = group.packs().map(|(p, _)| p.to_path_buf()).collect();
        let seen: Vec<_> = (packs.iter())
            .map(|p| p.file_name().unwrap().to_str().unwrap())
            .collect();
        assert_eq!(seen, files, "{name}: packs");
        let last = packs.len() - 1;
        let mut main = Pack::open(&packs[last]).unwrap();
        let names: Vec<String> = group.names().into_iter().map(String::from).collect();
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
            (names.len(), seen_patched, seen_changed, &seen_new[..]),
            (count, patched, changed, new),
            "{name}"
        );
    }
}
