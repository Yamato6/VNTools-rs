//! Checks against a real ＬＯＳＴ−Ｍ install.
//!
//! Set `LOST_M_GAME_DIR` to the folder that contains `PACK\` (the root of the
//! install, not `Orig\`). Without it these tests are skipped, so CI never
//! needs copyrighted data.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Cursor;
use std::path::PathBuf;

use overflow_mainsystem::lz;
use overflow_mainsystem::pack::{
    self, DATA_OFFSET, Entry, FOOTER_SIZE, KEY_LOST_M, Key, NewMember, PackError,
};
use overflow_mainsystem::xml_script::{Node, Operator, ValueKind, XmlScript};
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

/// Every GRAPHIC member decodes and passes the checks of the other
/// MainSystem games; the counts, parts and sizes are this game's.
#[test]
fn lost_m_every_graphic_decodes() {
    let Some(path) = pack_path("GRAPHIC") else {
        eprintln!("LOST_M_GAME_DIR not set, skipping");
        return;
    };
    let mut pictures = common::Pictures::default();
    let mut pack = Pack::open(&path).unwrap();
    for e in pack.entries().to_vec() {
        let data = pack.read(&e).unwrap();
        let what = format!("GRAPHIC/{}", e.name);
        let ext = common::extension(&e.name);
        assert!(pictures.check(&ext, &data, &what), "{what}: not a picture");
    }
    let counts: Vec<(&str, usize)> = (pictures.counts.iter())
        .map(|(k, v)| (k.as_str(), *v))
        .collect();
    assert_eq!(
        counts,
        [
            ("ALP", 29),
            ("BGD", 118),
            ("CGD", 192),
            ("CHR", 287),
            ("CMAP", 7),
            ("TEXB", 11)
        ]
    );
    assert_eq!(pictures.cgd_without_block, 0);
    assert_eq!(pictures.cgd_parts, 130);
    assert_eq!(pictures.chr_parts, 279);
    assert_eq!(pictures.chr_outside, 0);
    assert_eq!(pictures.shapes, BTreeMap::from([((3, 0, 0), 409)]));
    assert_eq!(
        pictures.characters.iter().copied().collect::<Vec<_>>(),
        [3, 4, 5, 6, 8]
    );
    // Every background and event fills the screen; the wipe masks are
    // 妹でいこう！'s, 200x150.
    for ((ext, w, h), n) in &pictures.sizes {
        match ext.as_str() {
            "BGD" => assert_eq!((*w, *h, *n), (800, 600, 118)),
            "CGD" => assert_eq!((*w, *h, *n), (800, 600, 192)),
            "ALP" => assert_eq!((*w, *h, *n), (200, 150, 29)),
            _ => {}
        }
    }
}

/// `GRAPHIC000.cmp`: every picture decodes and keeps the size of the one
/// it replaces. Two sprites gain the mouth the others of the character
/// have, one is redrawn, one strip of the replay screen changes, one
/// member is the main pack's under another case, and one event is new.
#[test]
fn lost_m_patch_pictures_decode() {
    use overflow_mainsystem::graphic::{Chr, Image, decode_texb, parse_anim};

    let Some(dir) = pack_dir() else {
        eprintln!("LOST_M_GAME_DIR not set, skipping");
        return;
    };
    let mut main = Pack::open(dir.join("GRAPHIC.cmp")).unwrap();
    let mut patch = Pack::open(dir.join("GRAPHIC000.cmp")).unwrap();
    let mut pictures = common::Pictures::default();
    /// Name, changed pixels and their box, characters of the old and new parts.
    type Change = (String, usize, (u32, u32, u32, u32), Vec<i16>, Vec<i16>);
    let mut changes: Vec<Change> = Vec::new();
    let mut new = Vec::new();
    for e in patch.entries().to_vec() {
        let data = patch.read(&e).unwrap();
        let what = format!("GRAPHIC000/{}", e.name);
        let ext = common::extension(&e.name);
        assert!(pictures.check(&ext, &data, &what), "{what}");
        let Some(old) = main.find(&e.name).cloned() else {
            new.push(e.name.clone());
            continue;
        };
        let old = main.read(&old).unwrap();
        let decode = |d: &[u8]| -> (Image, Vec<i16>) {
            if ext == "CHR" {
                let h = Chr::parse(d).unwrap();
                let (parts, _) = parse_anim(h.anim_block(d).unwrap()).unwrap();
                let who = parts.iter().map(|p| p.character).collect();
                (Chr::decode(d).unwrap().0, who)
            } else {
                (decode_texb(d).unwrap(), Vec::new())
            }
        };
        let ((a, old_parts), (b, new_parts)) = (decode(&old), decode(&data));
        assert_eq!((a.width, a.height), (b.width, b.height), "{what}: size");
        let (mut n, mut area) = (0, (u32::MAX, u32::MAX, 0, 0));
        for y in 0..a.height {
            for x in 0..a.width {
                let i = ((y * a.width + x) * 4) as usize;
                if a.rgba[i..i + 4] != b.rgba[i..i + 4] {
                    n += 1;
                    area = (area.0.min(x), area.1.min(y), area.2.max(x), area.3.max(y));
                }
            }
        }
        if n == 0 {
            assert_eq!(old, data, "{what}: same picture, other bytes");
        }
        changes.push((e.name.clone(), n, area, old_parts, new_parts));
    }
    assert_eq!(new, ["c25a.CGD"]);
    let none = (u32::MAX, u32::MAX, 0, 0);
    assert_eq!(
        changes,
        [
            ("MODE/CG.TEXB".into(), 0, none, vec![], vec![]),
            (
                "MODE/REPLAY.TEXB".into(),
                6731,
                (150, 2588, 380, 2644),
                vec![],
                vec![]
            ),
            (
                "ST_OTM01a.CHR".into(),
                26515,
                (30, 0, 388, 562),
                vec![5],
                vec![5]
            ),
            // The mouth's place is cleared under the new part.
            (
                "ST_SMS08a2.CHR".into(),
                484,
                (101, 115, 122, 136),
                vec![],
                vec![6]
            ),
            (
                "ST_SMS09a2.CHR".into(),
                440,
                (101, 116, 122, 135),
                vec![],
                vec![6]
            ),
        ]
    );
}

/// Every `.ogg` of SOUND and VOICE is a whole Ogg Vorbis file (VOICE000 is
/// only the stub), all 44 100 Hz, and nothing else is in those packs.
#[test]
fn lost_m_every_sound_is_ogg_vorbis() {
    let mut formats: BTreeMap<(&str, String, (u8, u32)), usize> = BTreeMap::new();
    for name in ["SOUND", "VOICE"] {
        let Some(path) = pack_path(name) else {
            eprintln!("LOST_M_GAME_DIR not set, skipping");
            return;
        };
        let mut pack = Pack::open(&path).unwrap();
        for e in pack.entries().to_vec() {
            let data = pack.read(&e).unwrap();
            let what = format!("{name}/{}", e.name);
            assert_eq!(common::extension(&e.name), "OGG", "{what}");
            // Voices are counted per pack, sounds per folder.
            let folder = match name {
                "SOUND" => e.name.rsplit_once('/').map_or("", |(d, _)| d).to_owned(),
                _ => String::new(),
            };
            let format = common::check_ogg(&data, &what);
            *formats.entry((name, folder, format)).or_default() += 1;
        }
    }
    let formats: Vec<(&str, &str, u8, u32, usize)> = formats
        .iter()
        .map(|((pack, folder, (channels, rate)), n)| (*pack, folder.as_str(), *channels, *rate, *n))
        .collect();
    assert_eq!(
        formats,
        [
            ("SOUND", "BGM", 2, 44100, 21),
            ("SOUND", "BGM/INTORO", 2, 44100, 7),
            ("SOUND", "SE", 1, 44100, 182),
            ("SOUND", "SE", 2, 44100, 31),
            ("SOUND", "SE/SR11", 1, 44100, 128),
            ("SOUND", "SE/SR11", 2, 44100, 4),
            ("SOUND", "SE/SR2", 1, 44100, 1),
            ("SOUND", "SE/SR2", 2, 44100, 75),
            ("VOICE", "", 1, 44100, 4435),
        ]
    );
}

/// The scripts the game runs, by upper-cased stem (only `SCRIPT.cmp`: there
/// is no `SCRIPT000.cmp`).
fn lost_m_scripts(dir: &std::path::Path) -> Vec<(String, XmlScript)> {
    let mut group = PackGroup::open(dir, "SCRIPT").unwrap();
    let names: Vec<String> = group.names().into_iter().map(str::to_owned).collect();
    names
        .into_iter()
        .map(|name| {
            let data = group.read(&name).unwrap().unwrap();
            let stem = name.strip_suffix(".XML").unwrap().to_uppercase();
            (stem, XmlScript::parse(&data).unwrap())
        })
        .collect()
}

/// Every script parses and is written back byte for byte, none has a
/// statement outside a block, and all but three show text (FORMATS.md,
/// "ＬＯＳＴ−Ｍ" > "Scripts").
#[test]
fn lost_m_every_script_parses_and_writes_back() {
    let Some(dir) = pack_dir() else {
        eprintln!("LOST_M_GAME_DIR not set, skipping");
        return;
    };
    let mut pack = Pack::open(dir.join("SCRIPT.cmp")).unwrap();
    let (mut files, mut blocks, mut functions, mut messages) = (0, 0, 0, 0);
    let mut silent = BTreeSet::new();
    for e in pack.entries().to_vec() {
        let data = pack.read(&e).unwrap();
        let script = XmlScript::parse(&data).unwrap_or_else(|err| panic!("{}: {err}", e.name));
        assert!(script.to_bytes() == data, "{}: write-back differs", e.name);
        assert!(script.blocks.iter().all(|b| !b.bare), "{}", e.name);
        files += 1;
        blocks += script.blocks.len();
        let mut text = 0;
        for n in script.walk() {
            if let Node::Function { name, .. } = n {
                functions += 1;
                messages += usize::from(name == "MESSAGE");
                text += usize::from(name == "MESSAGE" || name == "SELECT");
            }
        }
        if text == 0 {
            silent.insert(e.name.clone());
        }
    }
    assert_eq!(
        (files, blocks, functions, messages),
        (103, 252, 24_345, 17_133)
    );
    // The calendar, the ending pictures and the title.
    assert_eq!(
        silent,
        ["date.XML", "ending.XML", "START.XML"]
            .map(String::from)
            .into()
    );
}

#[test]
fn lost_m_scripts_follow_the_engine() {
    let Some(dir) = pack_dir() else {
        eprintln!("LOST_M_GAME_DIR not set, skipping");
        return;
    };
    let scripts: BTreeMap<_, _> = lost_m_scripts(&dir).into_iter().collect();
    assert_eq!(scripts.len(), 103);
    let c = common::scripts::follow_the_engine(&scripts);
    assert_eq!(
        (c.messages, c.voiced, c.renamed, c.choices),
        (17_133, 4_875, 606, 21)
    );
    // The one target in a variable: `call FILE` in `REPLAY`.
    assert_eq!((c.literal, c.whole_file, c.dynamic), (344, 157, 1));
}

/// Every call fits the signature of its handler (the modules are Summer
/// Radish 2's, with no game module; `QUAKEX` and `QUAKEY`, which the Summer
/// Radish games never call, included), but for the `WAITTIME` slip 1.1 and
/// Summer Radish 2 have too; every picture is a member, and every sound but
/// `SE/200` and the title's logo calls (FORMATS.md, "ＬＯＳＴ−Ｍ" >
/// "Scripts").
#[test]
fn lost_m_function_calls_fit_their_handlers() {
    use overflow_mainsystem::xml_script::{ResourceView, picture_suffix, summer_radish2_signature};
    let Some(dir) = pack_dir() else {
        eprintln!("LOST_M_GAME_DIR not set, skipping");
        return;
    };
    let upper = |name| -> BTreeSet<String> {
        let group = PackGroup::open(&dir, name).unwrap();
        group.names().iter().map(|n| n.to_uppercase()).collect()
    };
    let (members, sounds) = (upper("GRAPHIC"), upper("SOUND"));
    let scripts = lost_m_scripts(&dir);

    let mut calls: BTreeMap<&str, usize> = BTreeMap::new();
    let mut slips: BTreeMap<String, usize> = BTreeMap::new();
    let mut quakes = Vec::new();
    let mut choices: BTreeMap<&str, usize> = BTreeMap::new();
    let mut self_compared = Vec::new();
    let mut missing = BTreeSet::new();
    for (file, script) in &scripts {
        for n in script.walk() {
            match n {
                Node::Function { name, args } => {
                    *calls.entry(name).or_default() += 1;
                    if name.starts_with("QUAKE") {
                        quakes.push((file.as_str(), name.as_str(), args.clone()));
                    }
                    let sig =
                        summer_radish2_signature(name).unwrap_or_else(|| panic!("{file}: {name}"));
                    if !sig.accepts(args) {
                        let shape: Vec<_> = args
                            .iter()
                            .map(|a| match a {
                                Node::Value { kind, .. } => kind.name(),
                                _ => "expression",
                            })
                            .collect();
                        *slips
                            .entry(format!("{name}({})", shape.join(", ")))
                            .or_default() += 1;
                    }
                    if let Some(member) = common::scripts::sound_member(name, args)
                        && !sounds.contains(&member)
                    {
                        missing.insert(format!("{file}: {name} {member}"));
                    }
                }
                Node::Resource { .. } => {
                    if let Some(ResourceView::Choices(_)) = n.resource_view() {
                        *choices.entry(file).or_default() += 1;
                    }
                }
                Node::Operator {
                    op: Operator::Eq,
                    args,
                } if args[0] == args[1] => self_compared.push((file.as_str(), args[0].clone())),
                _ => {}
            }
        }
    }
    // `Config.sdll` sets `HAIR<name>` to 0x10000 or 0 (the `_h` events), as
    // in Summer Radish 2; `SAVE\GLOBAL.DAT` holds 65536 for all three.
    let hair = [0, 0x1_0000];
    let set_by_modules = [
        ("HAIR円", &hair[..]),
        ("HAIR操子", &hair[..]),
        ("HAIR美沙子", &hair[..]),
    ];
    let (mut pictures, mut unresolved) = (0, 0);
    for call in common::scripts::picture_calls(&scripts, &set_by_modules) {
        let Some(suffixes) = call.suffixes else {
            unresolved += 1;
            continue;
        };
        for s in suffixes {
            let member = format!("{}{}.{}", call.stem, picture_suffix(s), call.extension);
            if !members.contains(&member.to_uppercase()) {
                missing.insert(format!("{}: {} {member}", call.file, call.function));
            }
            pictures += 1;
        }
    }
    assert_eq!((pictures, unresolved), (2_697, 0));
    // `SE/200` (199 and 201 are members) and the five logo calls of the
    // title, of which the first always runs: it tests `ロゴ表示 ==
    // ロゴ表示`.
    let logos = ["ALL", "AYAKO", "MADOKA", "MEI", "MISAKO"]
        .map(|l| format!("START: PLAYSE SE/LOGO_{l}.OGG"));
    let mut expected: BTreeSet<String> = logos.into();
    expected.insert("20MISAKO: PLAYSE SE/200.OGG".into());
    expected.insert("REP006: PLAYSE SE/200.OGG".into());
    assert_eq!(missing, expected);
    let logo = Node::Value {
        kind: ValueKind::Global,
        text: "ロゴ表示".into(),
    };
    assert_eq!(self_compared, [("START", logo)]);
    assert_eq!(
        calls,
        BTreeMap::from([
            ("EASYCGMODE", 1),
            ("EASYREPLAYMODE", 1),
            ("EASYSOUNDMODE", 1),
            ("EASYTITLE", 1),
            ("ERASECHAR", 163),
            ("FADEOUTBGM", 233),
            ("LOADBACK", 987),
            ("LOADCHAR", 1_398),
            ("LOADEVENT", 237),
            ("MESSAGE", 17_133),
            ("MESSWINDOW", 2),
            ("NAMEENTRY", 1),
            ("PLAYBGM", 453),
            ("PLAYMOVIE", 2),
            ("PLAYSE", 727),
            ("QUAKEX", 2),
            ("QUAKEY", 1),
            ("SELECT", 21),
            ("SETDEFAULTNAME", 1),
            ("SETQUITCODE", 2),
            ("STOPBGM", 42),
            ("STOPSE", 11),
            ("WAITSE", 177),
            ("WAITTIME", 101),
            ("WIPE", 2_647),
        ])
    );
    // `WAITTIME` reads its `STR` through `_wtol`.
    assert_eq!(slips, BTreeMap::from([("WAITTIME(STR)".to_string(), 91)]));
    let int = |v: i32| Node::Value {
        kind: ValueKind::Int,
        text: v.to_string(),
    };
    // Pixels, times, milliseconds per step: 8 px four times.
    assert_eq!(
        quakes,
        [
            ("10MEIKO", "QUAKEX", vec![int(8), int(4), int(2)]),
            ("10MEIKO", "QUAKEY", vec![int(8), int(4), int(2)]),
            ("15MADOKA", "QUAKEX", vec![int(6), int(4), int(3)]),
        ]
    );
    // 20 choices in the story; the 21st, in `REPLAY`, is 1.1's uniform
    // choice in a block nothing jumps to.
    assert_eq!(choices.remove("REPLAY"), Some(1));
    assert_eq!(choices.values().sum::<usize>(), 20);
    assert_eq!(choices.len(), 14);
    let replay = &scripts.iter().find(|(f, _)| f == "REPLAY").unwrap().1;
    let dead = replay
        .blocks
        .iter()
        .position(|b| b.label.as_deref() == Some("SELUNIORG"));
    assert!(dead.is_some());
    for (_, script) in &scripts {
        for n in script.walk() {
            if let Node::Jump(t) | Node::Call(t) = n
                && let Some(s) = t.value(ValueKind::Str)
            {
                assert!(!s.contains("SELUNIORG"));
            }
        }
    }
}

/// The text of the scripts: an identity translation gives every file back
/// byte for byte, and a full one that keeps the placeholders reads back
/// (FORMATS.md, "ＬＯＳＴ−Ｍ" > "Text").
#[test]
fn lost_m_text_exports_and_applies() {
    use overflow_mainsystem::text::{self, Progress, Role, Translation};
    use vntools_po::Catalog;
    let Some(dir) = pack_dir() else {
        eprintln!("LOST_M_GAME_DIR not set, skipping");
        return;
    };
    let mut roles = BTreeMap::new();
    let (mut with_text, mut placeholders) = (0, BTreeMap::new());
    let mut variables = BTreeSet::new();
    for (stem, script) in lost_m_scripts(&dir) {
        let name = format!("{stem}.XML");
        let data = script.to_bytes();
        let entries = text::analyze_xml(&script);
        for entry in &entries {
            *roles.entry(entry.role).or_insert(0) += 1;
            if entry.text.starts_with('@') {
                variables.insert((stem.clone(), entry.text.clone()));
            }
            for p in text::placeholders(&entry.text) {
                *placeholders.entry(p).or_insert(0) += 1;
            }
        }
        if entries.is_empty() {
            continue;
        }
        with_text += 1;

        let mut catalog = text::export_xml(&name, &script, "en");
        assert_eq!(catalog.messages.len(), entries.len());
        for m in &mut catalog.messages {
            m.string = m.id.clone();
        }
        let mut same = Translation::new();
        let issues = same.add_catalog("same.po", &Catalog::parse(&catalog.write()).unwrap());
        assert!(issues.is_empty(), "{issues:?}");
        let mut copy = script.clone();
        let (progress, issues) = same.apply_xml(&name, &mut copy);
        assert!(issues.is_empty(), "{name}: {issues:?}");
        assert_eq!(progress.translated, entries.len());
        assert!(copy.to_bytes() == data, "{name}: identity changed the file");

        let mut t = Translation::new();
        for entry in &entries {
            let names: String = text::placeholders(&entry.text).concat();
            t.insert(
                &name,
                entry.index,
                entry.text.clone(),
                format!("<{}> & {names}", entry.index),
            );
        }
        let (progress, issues) = t.check_xml(&name, &script);
        assert!(issues.is_empty(), "{name}: {issues:?}");
        let mut translated = script.clone();
        assert_eq!(t.apply_xml(&name, &mut translated), (progress, Vec::new()));
        assert_eq!(
            progress,
            Progress {
                total: entries.len(),
                translated: entries.len()
            }
        );
        let back = XmlScript::parse(&translated.to_bytes()).unwrap();
        assert_eq!(back, translated, "{name}");
        let after = text::analyze_xml(&back);
        assert_eq!(after.len(), entries.len());
        for (a, b) in after.iter().zip(&entries) {
            assert_eq!((a.index, a.role), (b.index, b.role));
            assert!(a.text.starts_with(&format!("<{}> & ", b.index)), "{a:?}");
            assert_eq!(
                text::placeholders(&a.text),
                text::placeholders(&b.text),
                "{a:?}"
            );
        }
    }
    // 100 scripts show text (all but the date, the ending and START), as
    // `ms text export` counts: 17 177 texts.
    assert_eq!(with_text, 100);
    assert_eq!(
        roles,
        BTreeMap::from([(Role::Dialogue, 17_133), (Role::Choice, 44)])
    );
    // The hero's family name (`*0`, 遠野) and given name (`*1`, 周平); no
    // reading. No option names a local.
    assert_eq!(
        placeholders,
        BTreeMap::from([("*0".to_owned(), 21), ("*1".to_owned(), 607)])
    );
    assert!(variables.is_empty(), "{variables:?}");
}

/// Every voiced message that names the hero has a take for a renamed hero;
/// three more have one though their text does not name him (FORMATS.md,
/// "ＬＯＳＴ−Ｍ" > "Text").
#[test]
fn lost_m_messages_that_name_the_hero() {
    use overflow_mainsystem::xml_script::ResourceView;
    let Some(dir) = pack_dir() else {
        eprintln!("LOST_M_GAME_DIR not set, skipping");
        return;
    };
    // (names him, voiced, renamed take) -> messages
    let mut census = BTreeMap::new();
    let mut unnamed = Vec::new();
    for (stem, script) in lost_m_scripts(&dir) {
        for n in script.walk() {
            if let Some(ResourceView::Message(m)) = n.resource_view() {
                let names = m.text.chars().any(|c| matches!(c, '\u{f8f0}' | '\u{f8f1}'));
                let voiced = m.voice.is_some_and(|v| !v.is_empty());
                let renamed = m.renamed_voice.is_some_and(|v| !v.is_empty());
                *census.entry((names, voiced, renamed)).or_insert(0) += 1;
                if renamed && !names {
                    unnamed.push(format!("{stem}:{}", m.voice.unwrap()));
                }
            }
        }
    }
    assert_eq!(
        census,
        BTreeMap::from([
            ((false, false, false), 12_242),
            ((false, true, false), 4_269),
            ((false, true, true), 3),
            ((true, false, false), 16),
            ((true, true, true), 603),
        ])
    );
    assert_eq!(
        unnamed,
        ["13B_MEIKO:13B_MEIKO/096", "5G:5G/144", "7G:7G/174"]
    );
}

/// The CG mode's pictures as `CGMODE.INI` lists them: per `[GRAPHICnnn]`
/// (`nnn` below `CGMAX`), `CGnnn` for `nnn` below `COUNT`. Gives the
/// listed names and the `(section, key)` pairs that are missing.
fn cg_mode_pictures(
    profile: &overflow_mainsystem::ini::Profile,
) -> (Vec<String>, Vec<(String, String)>) {
    let (mut names, mut missing) = (Vec::new(), Vec::new());
    for g in 0..profile.int("TOTAL", "CGMAX", 0) {
        let section = format!("GRAPHIC{g:03}");
        for c in 0..profile.int(&section, "COUNT", 0) {
            let key = format!("CG{c:03}");
            match profile.get(&section, &key) {
                Some(name) => names.push(name.to_owned()),
                None => missing.push((section.clone(), key)),
            }
        }
    }
    (names, missing)
}

/// Every profile of `INI.cmp` (there is no `INI000.cmp`) reads and is
/// written back; the CG mode's 125 pictures are all in the packs;
/// `ENGINE.INI` is the same file in the root and in `Orig\` and loads
/// NameEntry where Summer Radish 2 loads its game module;
/// the profile the engine wrote (`SAVE\LOAST-M.INI`, the game's spelling)
/// comes back byte for byte.
#[test]
fn lost_m_profiles_read_and_rebuild() {
    use overflow_mainsystem::ini::{self, Profile, WorkFile};
    let Some(dir) = pack_dir() else {
        eprintln!("LOST_M_GAME_DIR not set, skipping");
        return;
    };
    assert!(!dir.join("INI000.cmp").exists());
    let mut pack = Pack::open(dir.join("INI.cmp")).unwrap();
    let mut profiles = BTreeMap::new();
    for e in pack.entries().to_vec() {
        let data = pack.read(&e).unwrap();
        let profile = Profile::parse(&data);
        assert_eq!(profile.to_bytes(), data, "{}", e.name);
        assert_eq!(profile.odd_lines(), 0, "{}", e.name);
        let name = e.name.rsplit(['/', '\\']).next().unwrap().to_uppercase();
        profiles.insert(name, profile);
    }
    assert_eq!(profiles.len(), 10);
    let int = |file: &str, section: &str, key: &str| profiles[file].int(section, key, -1);
    let get = |file: &str, section: &str, key: &str| profiles[file].get(section, key).unwrap();
    assert_eq!(
        get("CONFIG.INI", "System", "ProfileName"),
        "SAVE\\LOAST-M.INI"
    );
    assert_eq!(
        get("CONFIG.INI", "System", "Info"),
        "ＬＯＳＴ－Ｍ\\Version 1.0"
    );
    assert_eq!(
        get("CONFIG.INI", "System", "EasyConfigINI"),
        "@INI/EASYCONFIG.INI"
    );
    // The hero's default names, in the `@` form (FORMATS.md, "Text").
    let player: Vec<&str> = (0..4)
        .map(|n| get("CONFIG.INI", "Player", &format!("PlayerName{n:02}")))
        .collect();
    assert_eq!(player, ["@遠野", "@周平", "@とおの", "@しゅうへい"]);
    assert_eq!(int("CGMODE.INI", "TOTAL", "CGMAX"), 53);
    assert_eq!(int("REPLAYMODE.INI", "TOTAL", "REPLAYMAX"), 24);
    assert_eq!(int("SOUNDMODE.INI", "TOTAL", "SOUNDMAX"), 18);
    assert_eq!(int("SOUNDMODE.INI", "TOTAL", "TITLEMAX"), 18);
    assert_eq!(int("EASYTITLE.INI", "TOTAL", "TITLEMAX"), 1);
    assert_eq!(int("EASYSAVELOAD.INI", "PAGE", "PAGEMAX"), 5);
    assert_eq!(int("EASYSAVELOAD.INI", "BUTTON", "BASEMAX"), 10);
    assert_eq!(int("EASYCONFIG.INI", "TOTAL", "GROUPMAX"), 9);
    assert_eq!(
        get("GRAPHIC.INI", "Charactor", "Position"),
        "0,-200,200,-1,-2,1,2"
    );

    // The CG mode names pictures the packs hold.
    let graphic = PackGroup::open(&dir, "GRAPHIC").unwrap();
    let pictures: BTreeSet<String> = graphic
        .names()
        .into_iter()
        .filter_map(|n| n.to_uppercase().strip_suffix(".CGD").map(str::to_owned))
        .collect();
    let (names, missing) = cg_mode_pictures(&profiles["CGMODE.INI"]);
    let absent: Vec<&String> = names
        .iter()
        .filter(|n| !pictures.contains(&n.to_uppercase()))
        .collect();
    assert_eq!((names.len(), absent.len()), (125, 0));
    assert!(missing.is_empty(), "{missing:?}");

    let root = dir.parent().unwrap();
    let engine = fs::read(root.join("ENGINE.INI")).unwrap();
    assert_eq!(
        fs::read(root.join("Orig").join("ENGINE.INI")).ok(),
        Some(engine.clone())
    );
    assert!(!WorkFile::is_work_file(&engine));
    assert_eq!(Profile::parse(&engine).to_bytes(), engine);
    let engine = ini::read_profile(&engine).unwrap();
    assert_eq!(engine.odd_lines(), 0);
    assert_eq!(engine.int("Window", "Width", 0), 800);
    assert_eq!(engine.get("SaveFile", "INI"), Some("@INI/EASYSAVELOAD.INI"));
    assert_eq!(
        engine.get("SaveFile", "LocalData"),
        Some("SAVE\\LOCAL%04d.DAT")
    );
    let modules: Vec<&str> = (0..)
        .map_while(|n| engine.get("ExtendModule", &format!("Module{n:03}")))
        .collect();
    // Summer Radish 2's list with NameEntry for its game module.
    assert_eq!(
        modules,
        [
            "Graphic.sdll",
            "Message.sdll",
            "Sound.sdll",
            "Config.sdll",
            "PopupMenu.sdll",
            "EasyConfig.sdll",
            "EasySelect.sdll",
            "EasyTitle.sdll",
            "EasySaveLoad.sdll",
            "NameEntry.sdll",
            "EasyOmakeMode.sdll",
        ]
    );

    // Written by the engine: its own writer gives the same bytes back.
    let data = fs::read(root.join("SAVE").join("LOAST-M.INI")).unwrap();
    let profile = Profile::parse(&data);
    assert_eq!(profile.to_engine_bytes(), data);
    assert_eq!(profile.to_bytes(), data);
}

/// The first text of resource `no` of a script, as the XML holds it.
fn first_text_of_resource(xml: &str, no: u16) -> Option<&str> {
    let start = xml.find(&format!("<RESOURCE no=\"{no}\">"))?;
    let body = &xml[start..start + xml[start..].find("</RESOURCE>")?];
    let text = body.split("<CREATE type=\"STR\">").nth(1)?;
    text.split("</CREATE>").next()
}

/// Every file of `SAVE\` is rebuilt byte for byte. `GLOBAL.DAT` holds the
/// hero's names (without the `@` of the defaults) and `HAIR<heroine>` as
/// `Config.sdll` sets it from `CHRnnnCgFlag`; the pictures seen are
/// `CGnnnn` flags the scripts set;
/// each flag table names a script the pack holds and its flags are
/// `GSCRIPT` numbers of it. Every slot with a `LOCALnnnn.DAT` has a title
/// (`EasySaveLoad.sdll`: date and time) and a comment, the first text of
/// the last `RESOURCE` the game recorded.
#[test]
fn lost_m_saves_parse_and_rebuild() {
    use overflow_mainsystem::ini::Profile;
    use overflow_mainsystem::xml_save::{GlobalData, LocalData, Record, Value, slots};
    let Some(dir) = pack_dir() else {
        eprintln!("LOST_M_GAME_DIR not set, skipping");
        return;
    };
    let save = dir.parent().unwrap().join("SAVE");
    let Ok(listing) = fs::read_dir(&save) else {
        eprintln!("no SAVE folder, skipping");
        return;
    };
    let group = PackGroup::open(&dir, "SCRIPT").unwrap();
    let packs: Vec<PathBuf> = group.packs().map(|(p, _)| p.to_path_buf()).collect();
    let mut packs: Vec<_> = packs.iter().map(|p| Pack::open(p).unwrap()).collect();
    // The script a save names, by file and version.
    let mut script = |file: &str, version: u32| -> String {
        let (i, e) = group
            .find_version(&format!("{file}.XML"), version)
            .unwrap_or_else(|| panic!("{file}.v{version:08X}"));
        let e = e.clone();
        String::from_utf8(packs[i].read(&e).unwrap()).unwrap()
    };
    let profile = Profile::parse(&fs::read(save.join("LOAST-M.INI")).unwrap());
    let mut ini = Pack::open(dir.join("INI.cmp")).unwrap();
    let e = ini.find("CONFIG.INI").cloned().unwrap();
    let config = Profile::parse(&ini.read(&e).unwrap());
    let (mut globals, mut locals) = (0, 0);
    for entry in listing {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().to_uppercase();
        let data = fs::read(&path).unwrap();
        if name == "GLOBAL.DAT" {
            let g = GlobalData::parse(&data).unwrap();
            assert_eq!(g.to_bytes(), data);
            // The hero's four names, as NameEntry or the defaults left them.
            for n in 0..4 {
                let v = g.global(&format!("PlayerName{n:02}"));
                assert!(v.and_then(Value::as_str).is_some_and(|s| !s.is_empty()));
            }
            // `HAIR<name>` from bit 0 of `CHRnnnCgFlag` when it has bit
            // 0x8000; `[CharConfig]` overrides `[Char]`.
            let mut hair = Vec::new();
            for c in 0.. {
                let Some(name) = config.get("Char", &format!("CHR{c:03}Name")) else {
                    break;
                };
                let key = format!("CHR{c:03}CgFlag");
                let flag = profile.int("CharConfig", &key, config.int("Char", &key, 0));
                if flag & 0x8000 != 0 {
                    let var = format!("HAIR{}", name.trim_start_matches('@'));
                    assert_eq!(g.global(&var), Some(&Value::Int((flag & 1) << 16)));
                    hair.push(var);
                }
            }
            assert_eq!(hair, ["HAIR円", "HAIR操子", "HAIR美沙子"]);
            // Pictures seen: only flags the scripts set.
            let cg = lost_m_cg_flags(&lost_m_scripts(&dir));
            for (name, v) in &g.globals {
                if name.starts_with("CG") {
                    assert!(cg.contains_key(name), "{name}");
                    assert_eq!(v, &Value::Int(1), "{name}");
                }
            }
            for t in &g.tables {
                let (file, version) = t.file_and_version().unwrap();
                let xml = script(file, version);
                for (n, _) in &t.flags {
                    let tag = format!("<CREATE type=\"GSCRIPT\">{n}</CREATE>");
                    assert!(xml.contains(&tag), "{file}: flag {n}");
                }
                assert!(t.flags.windows(2).all(|w| w[0].0 < w[1].0));
            }
            globals += 1;
        } else if let Some(slot) = name
            .strip_prefix("LOCAL")
            .and_then(|n| n.strip_suffix(".DAT"))
        {
            let slot: u32 = slot.parse().unwrap();
            let l = LocalData::parse(&data).unwrap();
            assert_eq!(l.to_bytes(), data, "{name}");
            assert!(matches!(l.records.first(), Some(Record::Checkpoint { .. })));
            let (mut xml, mut last) = (String::new(), None);
            for r in &l.records {
                match r {
                    Record::Checkpoint { place, .. }
                    | Record::Call(place)
                    | Record::Return(place) => xml = script(&place.file, place.version),
                    Record::Resource(n) => {
                        assert!(
                            xml.contains(&format!("<RESOURCE no=\"{n}\">")),
                            "{name}: {n}"
                        );
                        last = first_text_of_resource(&xml, *n).map(str::to_owned);
                    }
                    Record::Other(k) => panic!("unknown kind {k:#x} in {name}"),
                    _ => {}
                }
            }
            let title = profile
                .get("SaveData", &format!("Title{slot:03}"))
                .unwrap_or_else(|| panic!("slot {slot} has a file but no title"));
            let numbers: Vec<u16> = title
                .split(|c: char| !c.is_ascii_digit())
                .filter(|n| !n.is_empty())
                .map(|n| n.parse().unwrap())
                .collect();
            let weekday = "日月火水木金土"
                .chars()
                .position(|w| title.contains(&format!("({w})")))
                .unwrap();
            let [year, month, day, hour, minute] = numbers[..] else {
                panic!("{title}");
            };
            let want = slots::title(
                year,
                month as u8,
                day as u8,
                weekday as u8,
                hour as u8,
                minute as u8,
                "",
            );
            assert_eq!(title, want.trim_end_matches('\u{3000}'));
            let comment = profile
                .get("SaveData", &format!("Comment{slot:03}"))
                .unwrap();
            assert!(comment.encode_utf16().count() <= 31);
            assert_eq!(Some(comment), last.as_deref(), "slot {slot}");
            locals += 1;
        }
    }
    assert_eq!(globals, 1);
    assert!(locals > 0);
}

/// The `CGnnnn` globals the scripts set, each with the event pictures the
/// next `LOADEVENT` shows (some flags stand for a picture and its variants).
fn lost_m_cg_flags(scripts: &[(String, XmlScript)]) -> BTreeMap<String, BTreeSet<String>> {
    let mut flags: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (_, script) in scripts {
        let mut pending = None;
        for n in script.walk() {
            match n {
                Node::Operator {
                    op: Operator::Assign,
                    args,
                } => {
                    if let [var, value] = args.as_slice()
                        && let Some(var) = var.value(ValueKind::Global)
                        && var.starts_with("CG")
                    {
                        assert_eq!(value.value(ValueKind::Int), Some("1"), "{var}");
                        flags.entry(var.to_owned()).or_default();
                        pending = Some(var.to_owned());
                    }
                }
                Node::Function { name, args } if name == "LOADEVENT" => {
                    let picture = args[0].value(ValueKind::Str).unwrap();
                    if let Some(var) = pending.take() {
                        flags.get_mut(&var).unwrap().insert(picture.to_lowercase());
                    }
                }
                _ => {}
            }
        }
    }
    flags
}

/// The CG mode against the scripts: 117 of its 125 pictures unlock; the
/// other eight are in `GRAPHIC.cmp` but no script shows them or sets their
/// flag, so the mode never fills. `c41` has a second flag the mode does not
/// read, and `c60e` is shown and flagged but not in the mode (FORMATS.md,
/// "ＬＯＳＴ−Ｍ" > "Profiles and saves").
#[test]
fn lost_m_cg_mode_against_the_scripts() {
    use overflow_mainsystem::ini::Profile;
    let Some(dir) = pack_dir() else {
        eprintln!("LOST_M_GAME_DIR not set, skipping");
        return;
    };
    let scripts = lost_m_scripts(&dir);
    let set = lost_m_cg_flags(&scripts);
    assert_eq!(set.len(), 90);
    let shown: BTreeSet<String> = scripts
        .iter()
        .flat_map(|(_, s)| s.walk())
        .filter_map(|n| match n {
            Node::Function { name, args } if name == "LOADEVENT" => {
                Some(args[0].value(ValueKind::Str).unwrap().to_lowercase())
            }
            _ => None,
        })
        .collect();

    let mut pack = Pack::open(dir.join("INI.cmp")).unwrap();
    let e = pack.find("CGMODE.INI").cloned().unwrap();
    let mode = Profile::parse(&pack.read(&e).unwrap());
    let (mut unset, mut read) = (Vec::new(), BTreeSet::new());
    for g in 0..mode.int("TOTAL", "CGMAX", 0) {
        let section = format!("GRAPHIC{g:03}");
        for c in 0..mode.int(&section, "COUNT", 0) {
            // Some name the `_h` picture the scripts load through `HAIR…`.
            let picture = mode.get(&section, &format!("CG{c:03}")).unwrap();
            let picture = picture.strip_suffix("_h").unwrap_or(picture);
            let flag = mode.get(&section, &format!("FLAG{c:03}")).unwrap();
            let flag = flag.strip_prefix('$').unwrap();
            read.insert(flag.to_owned());
            match set.get(flag) {
                Some(p) => assert!(p.contains(picture), "{flag}: {picture} {p:?}"),
                None => {
                    assert!(!shown.contains(picture), "{picture}");
                    unset.push(format!("{picture}:{flag}"));
                }
            }
        }
    }
    assert_eq!(read.len(), 96);
    assert_eq!(
        unset,
        [
            "c27a:CG0035",
            "c32a:CG0145",
            "c59c:CG0076",
            "c59d:CG0077",
            "c59f:CG0079",
            "c60f:CG0087",
            "c62:CG0094",
            "c63b:CG0197",
        ]
    );
    let unread: Vec<String> = set
        .iter()
        .filter(|(f, _)| !read.contains(*f))
        .map(|(f, p)| format!("{f}:{}", p.first().unwrap()))
        .collect();
    assert_eq!(unread, ["CG0065:c41", "CG0086:c60e"]);
}

/// `opening.mpg` and `spmovie.mpg`, outside the packs, and the scripts that
/// play them (FORMATS.md, "ＬＯＳＴ−Ｍ" > "Movies").
#[test]
fn lost_m_movies_read() {
    let Some(dir) = std::env::var_os("LOST_M_GAME_DIR").map(PathBuf::from) else {
        eprintln!("LOST_M_GAME_DIR not set, skipping");
        return;
    };
    // (file, frame rate code, pictures, groups, (I, P, B), kbit/s)
    let movies = [
        ("opening.mpg", 4, 2_957, 173, (173, 835, 1_949), 320),
        ("spmovie.mpg", 2, 1_347, 75, (75, 375, 897), 256),
    ];
    for (file, rate, pictures, gops, types, kbits) in movies {
        let data = fs::read(dir.join(file)).unwrap();
        let streams = mpeg1::ps::elementary_streams(&data).unwrap();
        // Padding packets (0xBE) are left out.
        assert_eq!(streams.keys().copied().collect::<Vec<_>>(), [0xC0, 0xE0]);

        let v = mpeg1::video::summary(&streams[&0xE0]);
        let seq = v.sequence.as_ref().unwrap();
        assert_eq!(
            (seq.width, seq.height, seq.frame_rate_code),
            (640, 480, rate),
            "{file}"
        );
        assert_eq!((v.pictures.len(), v.gops), (pictures, gops), "{file}");
        assert_eq!(
            (
                v.count(mpeg1::PictureType::I),
                v.count(mpeg1::PictureType::P),
                v.count(mpeg1::PictureType::B)
            ),
            types,
            "{file}"
        );

        let audio = &streams[&0xC0];
        let h = mpeg1::AudioHeader::parse(audio[..4].try_into().unwrap()).unwrap();
        assert_eq!(
            (h.layer, h.sample_rate, h.bit_rate),
            (2, 44_100, kbits * 1000)
        );
        assert_eq!(h.channels(), 2);
        // Every frame is whole; `opening.mpg` ends with one byte more, which
        // FFmpeg reports as invalid data and both decoders drop.
        let (_, samples) = mpeg1::audio_samples(&data).unwrap().unwrap();
        let frames = samples.len() / (1152 * 2);
        assert_eq!(samples.len() % (1152 * 2), 0);
        assert_eq!(frames, if file == "opening.mpg" { 3_778 } else { 2_149 });
    }

    // `0G` plays the opening after its last message; the title menu's
    // `_SPMOVIE` button (shown once `$clear` is set) plays the other.
    let mut played = BTreeSet::new();
    for (file, script) in &lost_m_scripts(&dir.join("PACK")) {
        for n in script.walk() {
            if let Node::Function { name, args } = n
                && name == "PLAYMOVIE"
            {
                let movie = args[0].value(ValueKind::Str).unwrap();
                played.insert(format!("{file}: {movie}"));
            }
        }
    }
    assert_eq!(
        played,
        BTreeSet::from([
            "0G: opening.mpg".to_owned(),
            "START: spmovie.mpg".to_owned()
        ])
    );
}

/// What the scripts and the INIs the engine opens ask for, against the
/// members of the packs it reads (`PackGroup`: the patch packs first),
/// names compared in upper case; the stock Easy* screens as this game sets
/// them up (FORMATS.md, "ＬＯＳＴ−Ｍ" > "Screens" and "Asset census").
#[test]
fn lost_m_asset_census() {
    use overflow_mainsystem::ini::Profile;
    use overflow_mainsystem::xml_script::{ResourceView, picture_suffix};
    let Some(dir) = pack_dir() else {
        eprintln!("LOST_M_GAME_DIR not set, skipping");
        return;
    };
    let upper = |name| -> BTreeSet<String> {
        let group = PackGroup::open(&dir, name).unwrap();
        group.names().iter().map(|n| n.to_uppercase()).collect()
    };
    let (graphics, sounds, voices) = (upper("GRAPHIC"), upper("SOUND"), upper("VOICE"));
    let script_names = upper("SCRIPT");
    let scripts = lost_m_scripts(&dir);
    let mut group = PackGroup::open(&dir, "INI").unwrap();
    let mut inis = BTreeMap::new();
    for name in group
        .names()
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>()
    {
        let data = group.read(&name).unwrap().unwrap();
        inis.insert(name.to_uppercase(), Profile::parse(&data));
    }

    let (mut graphic, mut sound, mut voice) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    let mut missing: BTreeSet<String> = BTreeSet::new();
    let mut need =
        |set: &mut BTreeSet<String>, have: &BTreeSet<String>, name: String, who: &str| {
            let name = name.to_uppercase();
            if !have.contains(&name) {
                missing.insert(format!("{who}: {name}"));
            }
            set.insert(name);
        };

    // Scripts. Per text colour set (the speaker): (with a file, without).
    let mut by_speaker: BTreeMap<i32, (usize, usize)> = BTreeMap::new();
    let mut silent: BTreeMap<(i32, String), usize> = BTreeMap::new();
    let (mut messages, mut unnamed) = (0, 0);
    // Globals the scripts set to 1.
    let mut set_globals: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut masks = BTreeSet::new();
    for (file, script) in &scripts {
        for n in script.walk() {
            if let Some(ResourceView::Message(m)) = n.resource_view() {
                messages += 1;
                let Some(v) = m.voice else {
                    unnamed += 1;
                    continue;
                };
                let v = format!("{v}.OGG").to_uppercase();
                let speaker = m.style & 0xFFF;
                let counts = by_speaker.entry(speaker).or_default();
                if voices.contains(&v) {
                    counts.0 += 1;
                } else {
                    counts.1 += 1;
                    *silent.entry((speaker, file.clone())).or_default() += 1;
                }
                voice.insert(v);
                if let Some(r) = m.renamed_voice {
                    let r = format!("{r}.OGG").to_uppercase();
                    voice.insert(r);
                }
            }
            if let Node::Operator {
                op: Operator::Assign,
                args,
            } = n
                && let Some(var) = args[0].value(ValueKind::Global)
                && args[1].value(ValueKind::Int) == Some("1")
            {
                set_globals
                    .entry(var.to_owned())
                    .or_default()
                    .insert(file.clone());
            }
            let Node::Function { name, args } = n else {
                continue;
            };
            if let Some(member) = common::scripts::sound_member(name, args) {
                need(&mut sound, &sounds, member, file);
            }
            if name == "WIPE"
                && let Some(kind) = args.first().and_then(|a| a.value(ValueKind::Int))
                && let kind = kind.parse::<i32>().unwrap()
                && (0x100..0x700).contains(&kind)
            {
                let mask = format!("ALPMASK/{:04}.ALP", kind & 0xFF);
                masks.insert(mask.clone());
                need(&mut graphic, &graphics, mask, file);
            }
        }
    }
    let hair = [0, 0x1_0000];
    let set_by_modules = [
        ("HAIR円", &hair[..]),
        ("HAIR操子", &hair[..]),
        ("HAIR美沙子", &hair[..]),
    ];
    for call in common::scripts::picture_calls(&scripts, &set_by_modules) {
        for &s in call.suffixes.as_ref().unwrap() {
            let member = format!("{}{}.{}", call.stem, picture_suffix(s), call.extension);
            need(&mut graphic, &graphics, member, call.file);
        }
    }

    // INIs: every path of GRAPHIC.cmp.
    let mut ini_paths = BTreeMap::new();
    for (file, profile) in &inis {
        for section in profile.sections() {
            for (_, value) in &section.entries {
                if let Some(path) = value.strip_prefix("GRAPHIC/") {
                    need(&mut graphic, &graphics, path.into(), file);
                    *ini_paths.entry(file.as_str()).or_insert(0) += 1;
                }
            }
        }
    }
    let (cg_pictures, _) = cg_mode_pictures(&inis["CGMODE.INI"]);
    for p in &cg_pictures {
        need(&mut graphic, &graphics, format!("{p}.CGD"), "CGMODE.INI");
    }
    let sm = &inis["SOUNDMODE.INI"];
    let rm = &inis["REPLAYMODE.INI"];
    let tracks: Vec<&str> = (0..sm.int("TOTAL", "SOUNDMAX", 0))
        .map(|i| sm.get(&format!("SOUND{i:03}"), "NAME").unwrap())
        .chain(rm.get("TOTAL", "BGMNAME"))
        .collect();
    for t in &tracks {
        need(&mut sound, &sounds, format!("BGM/{t}.OGG"), "mode INI");
    }
    let intros: Vec<String> = sound
        .iter()
        .map(|s| s.replacen("BGM/", "BGM/INTORO/", 1))
        .filter(|s| sounds.contains(s))
        .collect();
    sound.extend(intros);
    let mut replay_setters = Vec::new();
    for i in 0..rm.int("TOTAL", "REPLAYMAX", 0) {
        let section = format!("REPLAY{i:03}");
        let script = rm.get(&section, "SCRIPT").unwrap();
        assert!(
            script_names.contains(&format!("{script}.XML").to_uppercase()),
            "{script}"
        );
        let flag = rm.get(&section, "FLAG").unwrap().strip_prefix('$').unwrap();
        let setters = &set_globals[flag];
        assert_eq!(setters.len(), 1, "{flag}: {setters:?}");
        replay_setters.push(setters.first().unwrap().clone());
    }
    let title = &inis["EASYTITLE.INI"];
    let chips: Vec<String> = (0..title.int("TITLE000", "CHIPMAX", 0))
        .map(|i| {
            let s = format!("CHIP{i:03}");
            format!(
                "{}{}",
                title.get(&s, "NAME").unwrap(),
                title.get(&s, "FLAG").unwrap_or("")
            )
        })
        .collect();

    assert_eq!((messages, unnamed), (17_133, 12_258));
    assert_eq!(
        ini_paths,
        BTreeMap::from([
            ("CGMODE.INI", 3),
            ("EASYCONFIG.INI", 3),
            ("EASYSAVELOAD.INI", 6),
            ("EASYTITLE.INI", 2),
            ("MESSAGE.INI", 6),
            ("REPLAYMODE.INI", 3),
            ("SOUNDMODE.INI", 3),
        ])
    );
    assert_eq!(cg_pictures.len(), 125);
    // LM01 to LM17 and the title theme; the replay mode plays LM01.
    assert_eq!(tracks.len(), 19);
    assert_eq!(tracks.last(), Some(&"LM01"));
    // 27 of the 29 masks: 0001 to 0028 but 0006 (not a member).
    assert_eq!(masks.len(), 27);

    // Per text colour set (`CHRnnn` of CONFIG.INI): the three heroines and
    // 芽衣子 are voiced; 孝蔵 and その他 name a take on every line, but one
    // take has a file. The lines without one: the hero `3G/108`, the
    // monologue `6G/101` and `21MISAKO_008` (`_` for `/`, and no 008 take),
    // 芽衣子 `13B_MISAKO/E_004` and 美沙子 `20MISAKO/500`, `502`, named
    // only by its replay `REP006`.
    assert_eq!(
        by_speaker,
        BTreeMap::from([
            (1, (0, 1)),
            (2, (0, 2)),
            (3, (972, 1)),
            (4, (1_038, 0)),
            (5, (995, 0)),
            (6, (1_364, 2)),
            (7, (0, 226)),
            (8, (1, 273)),
        ])
    );
    let heroines: Vec<(i32, &str, usize)> = silent
        .iter()
        .filter(|((speaker, _), _)| *speaker < 7)
        .map(|((speaker, file), n)| (*speaker, file.as_str(), *n))
        .collect();
    assert_eq!(
        heroines,
        [
            (1, "3G", 1),
            (2, "21MISAKO", 1),
            (2, "6G", 1),
            (3, "13B_MISAKO", 1),
            (6, "REP006", 2)
        ]
    );

    // Every picture and sound is a member but those of the scripts (see
    // `lost_m_function_calls_fit_their_handlers`).
    let logos =
        ["ALL", "AYAKO", "MADOKA", "MEI", "MISAKO"].map(|l| format!("START: SE/LOGO_{l}.OGG"));
    let mut expected: BTreeSet<String> = logos.into();
    expected.insert("20MISAKO: SE/200.OGG".into());
    expected.insert("REP006: SE/200.OGG".into());
    assert_eq!(missing, expected);

    // Each of the 24 replays is unlocked by one script; `13B_MEIKO` unlocks
    // four (`rep020` to `rep023`).
    assert_eq!(replay_setters.len(), 24);
    assert_eq!(
        replay_setters.iter().filter(|s| *s == "13B_MEIKO").count(),
        4
    );
    // The title menu: the extras wait for `$clear`, which `ending` sets.
    assert_eq!(
        chips,
        [
            "START",
            "LOAD",
            "CONFIG",
            "_CG$clear",
            "_REPLAY$clear",
            "_SOUND$clear",
            "_SPMOVIE$clear",
            "EXIT"
        ]
    );
    assert_eq!(set_globals["clear"], BTreeSet::from(["ENDING".to_owned()]));

    // Members nothing names.
    let unused = |have: &BTreeSet<String>, used: &BTreeSet<String>| -> Vec<String> {
        have.difference(used).cloned().collect()
    };
    let (sprites, others): (Vec<String>, Vec<String>) = unused(&graphics, &graphic)
        .into_iter()
        .partition(|m| m.starts_with("ST_"));
    let others: Vec<&str> = others
        .iter()
        .map(|m| m.rsplit_once('.').unwrap().0)
        .collect();
    assert_eq!(
        others.join(" "),
        "ALPMASK/0029 ALPMASK/0030 BG02_1 BG03_0 BG03_1 BG03_2 BG10_1 BG10_2 BG13_2 \
         BG14_2 BG15_1 BG16_2 BG17_1 BG17_2 BG18_2 BG19_1 BG19_2 BG20_1 BG20_2 BG21_0 \
         BG21_1 BG22_2 BG23_1 BG23_2 BG24_1 BG25_1 BG25_2 BG26_1 BG27_0 BG27_1 BG31_1 \
         BG31_2 BG32_1 BG32_2 BG33_1 BG33_2 BG35_1 BG35_2 BG36_2 BG37_0 BG37_1 BG38_2 \
         C02A C21 C21A C27A_H C43_H C49A_H C49_H C60A C60C C60G C60H C60I C62B C62C \
         C62D C62F C62H C87 C87A C87C C87D"
    );
    // Sprites, per character.
    let mut per_character: BTreeMap<&str, usize> = BTreeMap::new();
    for m in &sprites {
        *per_character.entry(&m[3..6]).or_default() += 1;
    }
    assert_eq!(
        per_character,
        BTreeMap::from([
            ("KMS", 42),
            ("MAD", 19),
            ("MEK", 8),
            ("MPA", 1),
            ("SMS", 66)
        ])
    );
    // Sound: the effects of the two Summer Radish games (all of `SE/SR2/`,
    // all of `SE/SR11/` but 149) and 16 of the game's own.
    let (radish, own): (Vec<String>, Vec<String>) = unused(&sounds, &sound)
        .into_iter()
        .partition(|m| m.starts_with("SE/SR"));
    assert_eq!(
        (
            radish.iter().filter(|m| m.starts_with("SE/SR2/")).count(),
            radish.iter().filter(|m| m.starts_with("SE/SR11/")).count()
        ),
        (76, 131)
    );
    assert!(sound.contains("SE/SR11/149.OGG"));
    let own: Vec<&str> = own
        .iter()
        .map(|m| m.strip_prefix("SE/").unwrap().strip_suffix(".OGG").unwrap())
        .collect();
    assert_eq!(
        own.join(" "),
        "118B 122 141 142 142B 145 167 16B 191B 1B 32 32B 58 60B 86 87"
    );
    assert_eq!(
        unused(&voices, &voice),
        [
            "13B_MISAKO/003.OGG",
            "17B_MISAKO/030.OGG",
            "21AYAKO/094B.OGG",
            "5G/086B.OGG",
            "5G/154.OGG",
            "7G/020B.OGG",
            "9MADOKA/008.OGG",
            "9MEIKO/062.OGG",
            "9MEIKO/064.OGG",
            "9MEIKO/066.OGG",
        ]
    );
}
