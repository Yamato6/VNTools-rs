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
