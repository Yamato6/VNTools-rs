//! Checks against a real サマーラディッシュ２ install.
//!
//! Set `SUMMER_RADISH2_GAME_DIR` to the folder that contains `PACK\`. Without
//! it these tests are skipped, so CI never needs copyrighted data.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Cursor;
use std::path::PathBuf;

use overflow_mainsystem::lz;
use overflow_mainsystem::pack::{
    self, DATA_OFFSET, Entry, FOOTER_SIZE, KEY_SUMMER_RADISH2, Key, NewMember,
};
use overflow_mainsystem::xml_script::{Node, Operator, ValueKind, XmlScript};
use overflow_mainsystem::{Pack, PackGroup};

/// The install's `PACK` folder.
fn pack_dir() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("SUMMER_RADISH2_GAME_DIR")?).join("PACK"))
}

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

#[test]
fn summer_radish2_every_graphic_decodes() {
    use overflow_mainsystem::graphic::Chr;

    let Some(path) = pack_path("GRAPHIC") else {
        eprintln!("SUMMER_RADISH2_GAME_DIR not set, skipping");
        return;
    };
    let mut pictures = common::Pictures::default();
    let mut hearts: BTreeMap<String, Vec<(u32, u32)>> = BTreeMap::new();
    let mut pack = Pack::open(&path).unwrap();
    for e in pack.entries().to_vec() {
        let data = pack.read(&e).unwrap();
        let ext = common::extension(&e.name);
        let what = format!("GRAPHIC/{}", e.name);
        assert!(pictures.check(&ext, &data, &what), "{what}: not a picture");
        if let Some(stem) = e.name.strip_prefix("KANJYO/h_")
            && ext == "CHR"
        {
            let (image, _) = Chr::decode(&data).unwrap();
            let (who, n) = stem.trim_end_matches(".CHR").split_at(3);
            let n: u32 = n.parse().unwrap();
            hearts
                .entry(who.to_owned())
                .or_default()
                .push((n, image.height));
            assert_eq!(image.width, 46, "{what}");
        }
    }
    let counts: Vec<(&str, usize)> = pictures
        .counts
        .iter()
        .map(|(k, v)| (k.as_str(), *v))
        .collect();
    assert_eq!(
        counts,
        [
            ("ALP", 29),
            ("BGD", 39),
            ("CGD", 236),
            ("CHR", 253),
            ("CMAP", 11),
            ("TEXB", 18)
        ]
    );
    // As in 1.1, every .CGD carries an animation block.
    assert_eq!(pictures.cgd_without_block, 0);
    assert_eq!(pictures.cgd_parts, 184);
    assert_eq!(pictures.chr_parts, 127);
    assert_eq!(pictures.chr_outside, 0);
    assert_eq!(pictures.shapes, BTreeMap::from([((3, 0, 0), 311)]));
    assert_eq!(
        pictures.characters.iter().copied().collect::<Vec<_>>(),
        [1, 2, 3, 4]
    );
    // Full screen backgrounds and events, but EV10 is 1200x600, wider than
    // the screen. The wipe masks are 妹でいこう！'s, 200x150.
    for ((ext, w, h), n) in &pictures.sizes {
        match ext.as_str() {
            "BGD" => assert_eq!((*w, *h, *n), (800, 600, 39)),
            "CGD" => assert!((*w, *h, *n) == (800, 600, 235) || (*w, *h, *n) == (1200, 600, 1)),
            "ALP" => assert_eq!((*w, *h, *n), (200, 150, 29)),
            _ => {}
        }
    }
    // The affection meter of each heroine: h_<who>01..10 stack 1 to 10
    // hearts of 40 pixels, one pixel apart.
    assert_eq!(
        hearts.keys().map(String::as_str).collect::<Vec<_>>(),
        ["rid", "rik", "rin", "say"]
    );
    for (who, mut stacks) in hearts {
        stacks.sort_unstable();
        let expected: Vec<(u32, u32)> = (1..=10).map(|n| (n, 41 * n - 1)).collect();
        assert_eq!(stacks, expected, "{who}");
    }
}

#[test]
fn summer_radish2_patch_pictures_decode() {
    let Some(dir) = pack_path("GRAPHIC").and_then(|p| p.parent().map(PathBuf::from)) else {
        eprintln!("SUMMER_RADISH2_GAME_DIR not set, skipping");
        return;
    };
    // The two pictures GRAPHIC000.cmp replaces keep their sizes.
    let group = PackGroup::open(&dir, "GRAPHIC").unwrap();
    let mut main = Pack::open(dir.join("GRAPHIC.cmp")).unwrap();
    let mut patch = Pack::open(dir.join("GRAPHIC000.cmp")).unwrap();
    let mut pictures = common::Pictures::default();
    for e in patch.entries().to_vec() {
        let data = patch.read(&e).unwrap();
        let what = format!("GRAPHIC000/{}", e.name);
        assert!(pictures.check(&common::extension(&e.name), &data, &what));
        assert_eq!(group.find(&e.name).unwrap().0, 0, "{what}");
        let old = main.find(&e.name).cloned().unwrap();
        let old = main.read(&old).unwrap();
        assert_eq!(old[..8], data[..8], "{what}: size");
    }
    let sizes: Vec<(&str, u32, u32)> = pictures
        .sizes
        .keys()
        .map(|(ext, w, h)| (ext.as_str(), *w, *h))
        .collect();
    assert_eq!(sizes, [("CMAP", 387, 92), ("TEXB", 540, 2143)]);
}

#[test]
fn summer_radish2_every_sound_is_ogg_vorbis() {
    let mut formats: BTreeMap<(&str, String, (u8, u32)), usize> = BTreeMap::new();
    let mut others = Vec::new();
    for name in ["SOUND", "VOICE", "VOICE000"] {
        let Some(path) = pack_path(name) else {
            eprintln!("SUMMER_RADISH2_GAME_DIR not set, skipping");
            return;
        };
        let mut pack = Pack::open(&path).unwrap();
        for e in pack.entries().to_vec() {
            let data = pack.read(&e).unwrap();
            let what = format!("{name}/{}", e.name);
            if common::extension(&e.name) != "OGG" {
                others.push((what, data));
                continue;
            }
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
            ("SOUND", "BGM", 2, 44100, 20),
            ("SOUND", "BGM/INTORO", 2, 44100, 16),
            ("SOUND", "SE", 1, 44100, 15),
            ("SOUND", "SE", 2, 44100, 76),
            ("SOUND", "SE/SELMAP", 1, 44100, 9),
            ("SOUND", "SE/SELUNI", 1, 44100, 8),
            ("VOICE", "", 1, 44100, 6954),
            ("VOICE000", "", 1, 44100, 3),
        ]
    );

    // Two members the game never opens (it asks for VOICE/<name>.ogg): the
    // studio's WAV to Ogg script, and one WAV it left behind, a 16-bit mono
    // PCM take as long as the Ogg beside it.
    let names: Vec<&str> = others.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["VOICE/S2_RIKA/264.wav", "VOICE000/WaveOgg.rb"]);
    assert!(others[1].1.starts_with(b"#!/usr/local/bin/ruby"));
    let wav = &others[0].1;
    assert_eq!(&wav[..4], b"RIFF");
    assert_eq!(&wav[8..12], b"WAVE");
    assert_eq!(
        u32::from_le_bytes(wav[4..8].try_into().unwrap()) as usize + 8,
        wav.len()
    );
    let mut chunks = BTreeMap::new();
    let mut at = 12;
    while at < wav.len() {
        let size = u32::from_le_bytes(wav[at + 4..at + 8].try_into().unwrap()) as usize;
        chunks.insert(&wav[at..at + 4], &wav[at + 8..at + 8 + size]);
        at += 8 + size + (size & 1);
    }
    assert_eq!(at, wav.len());
    // format 1 (PCM), 1 channel, 44 100 Hz, 88 200 bytes/s, block 2, 16 bits
    assert_eq!(
        chunks[&b"fmt "[..]],
        [1, 0, 1, 0, 0x44, 0xac, 0, 0, 0x88, 0x58, 1, 0, 2, 0, 16, 0]
    );
    let samples = chunks[&b"data"[..]].len() / 2;
    let mut voice = Pack::open(pack_path("VOICE").unwrap()).unwrap();
    let ogg = voice.find("S2_RIKA/264.ogg").cloned().unwrap();
    let ogg = voice.read(&ogg).unwrap();
    let last = ogg.windows(4).rposition(|w| w == b"OggS").unwrap();
    let granule = u64::from_le_bytes(ogg[last + 6..last + 14].try_into().unwrap());
    assert_eq!(granule, samples as u64);
}

/// The scripts the game runs, by upper-cased stem: `SCRIPT000.cmp` before
/// `SCRIPT.cmp` (`PackGroup`).
fn summer_radish2_scripts(dir: &std::path::Path) -> Vec<(String, XmlScript)> {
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

/// Every script of both packs parses and is written back byte for byte;
/// the one statement outside a block (FORMATS.md, "Summer Radish 2" >
/// "Scripts") is dead: the block before it ends with `RETURN`.
#[test]
fn summer_radish2_every_script_parses_and_writes_back() {
    let Some(dir) = pack_dir() else {
        eprintln!("SUMMER_RADISH2_GAME_DIR not set, skipping");
        return;
    };
    let mut counts = BTreeMap::new();
    let mut bare = Vec::new();
    for name in ["SCRIPT", "SCRIPT000"] {
        let mut pack = Pack::open(dir.join(format!("{name}.cmp"))).unwrap();
        let (mut files, mut blocks, mut functions, mut messages) = (0, 0, 0, 0);
        for e in pack.entries().to_vec() {
            let data = pack.read(&e).unwrap();
            let script = XmlScript::parse(&data).unwrap_or_else(|err| panic!("{}: {err}", e.name));
            assert!(
                script.to_bytes() == data,
                "{name}/{}: write-back differs",
                e.name
            );
            files += 1;
            blocks += script.blocks.len();
            for (k, b) in script.blocks.iter().enumerate() {
                if b.bare {
                    assert_eq!(script.blocks[k - 1].body.last(), Some(&Node::Return));
                    bare.push((name, e.name.clone(), b.body.clone()));
                }
            }
            for n in script.walk() {
                if let Node::Function { name, .. } = n {
                    functions += 1;
                    messages += usize::from(name == "MESSAGE");
                }
            }
        }
        counts.insert(name, (files, blocks, functions, messages));
    }
    assert_eq!(
        counts,
        BTreeMap::from([
            ("SCRIPT", (65, 575, 19_041, 10_534)),
            ("SCRIPT000", (53, 560, 19_052, 10_443))
        ])
    );
    let flag = Node::Operator {
        op: Operator::Assign,
        args: vec![
            Node::Value {
                kind: ValueKind::Local,
                text: "FLAG310".into(),
            },
            Node::Value {
                kind: ValueKind::Int,
                text: "1".into(),
            },
        ],
    };
    assert_eq!(
        bare,
        [
            ("SCRIPT", "arbeit.XML".to_string(), vec![flag.clone()]),
            ("SCRIPT000", "arbeit.XML".to_string(), vec![flag]),
        ]
    );
}

#[test]
fn summer_radish2_scripts_follow_the_engine() {
    let Some(dir) = pack_dir() else {
        eprintln!("SUMMER_RADISH2_GAME_DIR not set, skipping");
        return;
    };
    let scripts: BTreeMap<_, _> = summer_radish2_scripts(&dir).into_iter().collect();
    assert_eq!(scripts.len(), 65);
    let c = common::scripts::follow_the_engine(&scripts);
    assert_eq!(
        (c.messages, c.voiced, c.renamed, c.choices),
        (10_574, 10_570, 0, 34)
    );
    assert_eq!((c.literal, c.whole_file, c.dynamic), (385, 6, 101));
}

/// The pictures the screens of `SummerRadish2.sdll` name in code, besides
/// those of `SUMMER_RADISH2_MAPS` (FORMATS.md, "Summer Radish 2" > "The
/// game's own module").
const MODULE_PICTURES: [&str; 15] = [
    "MAP/FACE.TEXB",
    "MAP/TIME.TEXB",
    "MAP/MAPNAME.TEXB",
    "UNIFORM/UNICHOICE.CGD",
    "UNIFORM/UNICHOICE.CMAP",
    "UNIFORM/UNICHOICE.TEXB",
    "UNIFORM/KAKUNIN.CMAP",
    "UNIFORM/KAKUNIN.TEXB",
    "UNIFORM/DECCRU.CGD",
    "UNIFORM/DECLEM.CGD",
    "UNIFORM/DECSUK.CGD",
    "KANJYO/BASE0.CGD",
    "KANJYO/BASE1.CGD",
    "KANJYO/BASE2.CGD",
    "KANJYO/HART.TEXB",
];

/// The sound effects (`SOUND/SE/`) those screens play.
const MODULE_SOUNDS: [&str; 9] = [
    "SELMAP/016",
    "SELMAP/018",
    "SELUNI/000",
    "SELUNI/002",
    "SELUNI/004",
    "SELUNI/006",
    "SELUNI/008",
    "SELUNI/010",
    "SELUNI/014",
];

/// Every call fits the signature of its handler, but for two slips the
/// handlers let pass (FORMATS.md, "Summer Radish 2" > "Scripts"); every
/// picture and sound named from constants is a member.
#[test]
fn summer_radish2_function_calls_fit_their_handlers() {
    use overflow_mainsystem::xml_script::{
        SUMMER_RADISH2_MAPS, SUMMER_RADISH2_PLACES, UNIFORM_BASES, picture_suffix,
        summer_radish2_signature,
    };
    let Some(dir) = pack_dir() else {
        eprintln!("SUMMER_RADISH2_GAME_DIR not set, skipping");
        return;
    };
    let upper = |name| -> BTreeSet<String> {
        let group = PackGroup::open(&dir, name).unwrap();
        group.names().iter().map(|n| n.to_uppercase()).collect()
    };
    let (members, sounds) = (upper("GRAPHIC"), upper("SOUND"));
    let scripts = summer_radish2_scripts(&dir);

    let mut calls: BTreeMap<&str, usize> = BTreeMap::new();
    let mut slips: BTreeMap<String, usize> = BTreeMap::new();
    let mut scrolls = Vec::new();
    let mut missing = BTreeSet::new();
    for (file, script) in &scripts {
        for b in &script.blocks {
            let mut lists = Vec::new();
            common::scripts::statement_lists(&b.body, &mut lists);
            for list in lists {
                for (i, n) in list.iter().enumerate() {
                    let Node::Function { name, args } = n else {
                        continue;
                    };
                    let sig =
                        summer_radish2_signature(name).unwrap_or_else(|| panic!("{file}: {name}"));
                    *calls.entry(name).or_default() += 1;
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
                    match name.as_str() {
                        // Comes before the resource of the message it adds
                        // mouths to, or before another one.
                        "ADDVOICEANIMECHAR" => assert!(match &list[i + 1] {
                            Node::Resource { .. } => true,
                            Node::Function { name: next, .. } => next == name,
                            _ => false,
                        }),
                        "SCROLLCG" => scrolls.push((file.as_str(), args.clone())),
                        _ => {}
                    }
                }
            }
        }
    }
    let (mut pictures, mut unresolved, mut meters) = (0, 0, 0);
    // `UNISELECT` sets both to 24 + the uniform chosen (0 to 2).
    let (uniform, event_uniform) = UNIFORM_BASES[1];
    let uniforms = [uniform, uniform + 1, uniform + 2];
    let event_uniforms = [event_uniform, event_uniform + 1, event_uniform + 2];
    // `Config.sdll` sets `HAIR<name>` to 0x10000 or 0 (the `_h` events) for
    // the heroines whose `CHRnnnCgFlag` has bit 0x8000.
    let hair = [0, 0x1_0000];
    let set_by_modules = [
        ("制服番号", &uniforms[..]),
        ("EV制服", &event_uniforms[..]),
        ("HAIRりでる", &hair[..]),
        ("HAIRさゆら", &hair[..]),
        ("HAIRりん", &hair[..]),
    ];
    for call in common::scripts::picture_calls(&scripts, &set_by_modules) {
        // The affection meter: `LOVE…` = the affection, 0 to 10, plus
        // 0x2000 (two digits) when above 0.
        if call.stem.starts_with("KANJYO/h_") {
            for v in 1..=10 {
                let member = format!("{}{}.CHR", call.stem, picture_suffix(0x2000 + v));
                assert!(members.contains(&member.to_uppercase()), "{member}");
            }
            meters += 1;
            continue;
        }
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
    // `SE/111` is not in `SOUND.cmp` (110 and 112 are).
    let se111 = [
        "REP001", "REP007", "REP012", "REP013", "S2_KUU2", "S2_RINN", "S2_SAYU", "S2_TOMA3",
    ]
    .map(|f| format!("{f}: PLAYSE SE/111.OGG"));
    assert_eq!(missing, BTreeSet::from(se111));
    // `h_rik` twice: placed by `FLAG522`.
    assert_eq!(meters, 5);
    assert_eq!(
        calls,
        BTreeMap::from([
            ("ADDVOICEANIMECHAR", 3),
            ("EASYCGMODE", 1),
            ("EASYREPLAYMODE", 1),
            ("EASYSOUNDMODE", 1),
            ("EASYTITLE", 1),
            ("ERASECHAR", 320),
            ("FADEOUTBGM", 35),
            ("LOADBACK", 911),
            ("LOADCHAR", 2_706),
            ("LOADEVENT", 192),
            ("MAPSELECT", 4),
            ("MESSAGE", 10_574),
            ("MESSWINDOW", 2),
            ("PLAYBGM", 360),
            ("PLAYMOVIE", 1),
            ("PLAYSE", 816),
            ("SCROLLCG", 2),
            ("SELECT", 34),
            ("SETQUITCODE", 2),
            ("STOPBGM", 9),
            ("STOPSE", 6),
            ("UNISELECT", 1),
            ("WAITSE", 1),
            ("WAITTIME", 24),
            ("WIPE", 3_364),
        ])
    );
    // `WAITTIME` reads its `STR` through `_wtol`; `WIPE` reads one argument.
    assert_eq!(
        slips,
        BTreeMap::from([
            ("WAITTIME(STR)".to_string(), 8),
            ("WIPE(INT, INT)".to_string(), 1)
        ])
    );
    // 47 events add `EV制服` and `HAIR<heroine>`: both ways of each are members.
    assert_eq!((pictures, unresolved), (6_954, 0));

    // The screens of `SummerRadish2.sdll` name their pictures and sounds in
    // code (FORMATS.md, "Summer Radish 2" > "The game's own module").
    for path in SUMMER_RADISH2_MAPS
        .iter()
        .flat_map(|m| [m.picture, m.click_map, m.chips])
        .chain(MODULE_PICTURES)
    {
        assert!(members.contains(&path.to_uppercase()), "{path} missing");
    }
    for se in MODULE_SOUNDS {
        assert!(sounds.contains(&format!("SE/{se}.OGG")), "SE/{se} missing");
    }
    // `移動場所` is only compared with place numbers, and every `CHAR_`
    // variable is a place.
    let (mut places, mut char_vars) = (BTreeSet::new(), BTreeSet::new());
    for (_, script) in &scripts {
        for n in script.walk() {
            match n {
                Node::Operator { args, .. } => {
                    if let [Node::Value { text: var, .. }, value] = args.as_slice()
                        && var == "移動場所"
                        && let Some(v) = value.value(ValueKind::Int)
                    {
                        places.insert(v.parse::<usize>().unwrap());
                    }
                }
                Node::Value { text, .. } => {
                    if let Some(place) = text.strip_prefix("CHAR_") {
                        char_vars.insert(place);
                    }
                }
                _ => {}
            }
        }
    }
    // `day` also tests 11 and 12, which `MAPSELECT` never stores (both
    // branches jump to `::昼`).
    assert_eq!(places, (0..SUMMER_RADISH2_PLACES.len() + 2).collect());
    assert_eq!(char_vars, SUMMER_RADISH2_PLACES.into_iter().collect());
    // The 1200 x 600 panorama, loaded at (0, 0): over to its right half and
    // back, 2 s each.
    let int = |v: i32| Node::Value {
        kind: ValueKind::Int,
        text: v.to_string(),
    };
    let minus = |v| Node::Operator {
        op: Operator::Minus,
        args: vec![int(v)],
    };
    assert_eq!(
        scrolls,
        [
            ("S2_RINN", vec![int(2000), minus(400), int(0)]),
            ("S2_RINN", vec![int(2000), int(0), int(0)]),
        ]
    );
}

/// The text of the scripts the game runs (`PackGroup`: `SCRIPT000.cmp`
/// before `SCRIPT.cmp`): an identity translation gives every file back byte
/// for byte, and a full one that keeps the placeholders reads back.
#[test]
fn summer_radish2_text_exports_and_applies() {
    use overflow_mainsystem::text::{self, Progress, Role, Translation};
    use vntools_po::Catalog;
    let Some(dir) = pack_dir() else {
        eprintln!("SUMMER_RADISH2_GAME_DIR not set, skipping");
        return;
    };
    let mut group = PackGroup::open(&dir, "SCRIPT").unwrap();
    let names: Vec<String> = group.names().into_iter().map(str::to_owned).collect();
    let mut roles = BTreeMap::new();
    let (mut with_text, mut placeholders) = (0, BTreeMap::new());
    let (mut from_patch, mut variables) = (0, BTreeSet::new());
    for name in &names {
        let (pack, _) = group.find(name).unwrap();
        let data = group.read(name).unwrap().unwrap();
        let script = XmlScript::parse(&data).unwrap();
        let entries = text::analyze_xml(&script);
        for entry in &entries {
            *roles.entry(entry.role).or_insert(0) += 1;
            if entry.text.starts_with('@') {
                variables.insert((name.clone(), entry.text.clone()));
            }
            for p in text::placeholders(&entry.text) {
                *placeholders.entry(p).or_insert(0) += 1;
            }
        }
        if entries.is_empty() {
            continue;
        }
        with_text += 1;
        from_patch += usize::from(pack == 0);

        let mut catalog = text::export_xml(name, &script, "en");
        assert_eq!(catalog.messages.len(), entries.len());
        for m in &mut catalog.messages {
            m.string = m.id.clone();
        }
        let mut same = Translation::new();
        let issues = same.add_catalog("same.po", &Catalog::parse(&catalog.write()).unwrap());
        assert!(issues.is_empty(), "{issues:?}");
        let mut copy = script.clone();
        let (progress, issues) = same.apply_xml(name, &mut copy);
        assert!(issues.is_empty(), "{name}: {issues:?}");
        assert_eq!(progress.translated, entries.len());
        assert!(copy.to_bytes() == data, "{name}: identity changed the file");

        let mut t = Translation::new();
        for entry in &entries {
            let names: String = text::placeholders(&entry.text).concat();
            t.insert(
                name,
                entry.index,
                entry.text.clone(),
                format!("<{}> & {names}", entry.index),
            );
        }
        let (progress, issues) = t.check_xml(name, &script);
        assert!(issues.is_empty(), "{name}: {issues:?}");
        let mut translated = script.clone();
        assert_eq!(t.apply_xml(name, &mut translated), (progress, Vec::new()));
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
        }
    }
    // 56 scripts show text, 45 of them from the patch pack.
    assert_eq!((with_text, from_patch), (56, 45));
    assert_eq!(
        roles,
        BTreeMap::from([(Role::Dialogue, 10_574), (Role::Choice, 92)])
    );
    // No text holds a name placeholder (`*n`).
    assert!(placeholders.is_empty(), "{placeholders:?}");
    // Options naming a local (`@EKIMAE`) are only in selmap.XML, which no
    // script calls.
    assert_eq!(variables.len(), 11);
    assert!(variables.iter().all(|(n, _)| n == "selmap.XML"));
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

/// Every profile of `INI.cmp` and `INI000.cmp` (both copies of the names
/// stored twice) reads and is written back; the copies the engine opens
/// by name come from the patch pack; `ENGINE.INI` loads EasySaveLoad and
/// EasyConfig, which Ver1.1 leaves out; the profile the engine wrote
/// (`SAVE\SummerRadish2.INI`) comes back byte for byte.
#[test]
fn summer_radish2_profiles_read_and_rebuild() {
    use overflow_mainsystem::ini::{self, Profile, WorkFile};
    let Some(dir) = pack_dir() else {
        eprintln!("SUMMER_RADISH2_GAME_DIR not set, skipping");
        return;
    };
    let mut members = 0;
    for name in ["INI", "INI000"] {
        let mut pack = Pack::open(dir.join(format!("{name}.cmp"))).unwrap();
        for e in pack.entries().to_vec() {
            let data = pack.read(&e).unwrap();
            let profile = Profile::parse(&data);
            assert_eq!(profile.to_bytes(), data, "{name}: {}", e.name);
            assert_eq!(profile.odd_lines(), 0, "{name}: {}", e.name);
            members += 1;
        }
    }
    assert_eq!(members, 14);

    // What the engine opens: patch copies with +6 word 0 first.
    let mut group = PackGroup::open(&dir, "INI").unwrap();
    let mut profiles = BTreeMap::new();
    for name in group
        .names()
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>()
    {
        let data = group.read(&name).unwrap().unwrap();
        profiles.insert(name.to_uppercase(), Profile::parse(&data));
    }
    assert_eq!(profiles.len(), 10);
    let int = |file: &str, section: &str, key: &str| profiles[file].int(section, key, -1);
    let get = |file: &str, section: &str, key: &str| profiles[file].get(section, key).unwrap();
    assert_eq!(
        get("CONFIG.INI", "System", "ProfileName"),
        "SAVE\\SummerRadish2.INI"
    );
    assert_eq!(
        get("CONFIG.INI", "System", "Info"),
        "サマーラディッシュ２\\Version 1.0  update 1"
    );
    assert_eq!(
        get("CONFIG.INI", "System", "EasyConfigINI"),
        "@INI/EASYCONFIG.INI"
    );
    assert_eq!(get("CONFIG.INI", "Char", "CHR009FontColor"), "00F06E80");
    assert_eq!(profiles["CONFIG.INI"].get("Player", "PlayerName00"), None);
    assert_eq!(int("CGMODE.INI", "TOTAL", "CGMAX"), 36);
    assert_eq!(int("REPLAYMODE.INI", "TOTAL", "REPLAYMAX"), 17);
    assert_eq!(int("SOUNDMODE.INI", "TOTAL", "SOUNDMAX"), 15);
    assert_eq!(int("EASYTITLE.INI", "TOTAL", "TITLEMAX"), 1);
    assert_eq!(int("EASYSAVELOAD.INI", "PAGE", "PAGEMAX"), 5);
    assert_eq!(int("EASYSAVELOAD.INI", "BUTTON", "BASEMAX"), 10);
    assert_eq!(int("EASYCONFIG.INI", "TOTAL", "GROUPMAX"), 9);
    assert_eq!(
        get("GRAPHIC.INI", "Charactor", "Position"),
        "0,-200,200,-1,-2,1,2"
    );

    // The CG mode: the copy the engine opens names only pictures that
    // exist; the main pack's names three that do not and misspells a key;
    // the patch's second copy (+6 word 1) puts back three pictures the
    // first leaves out.
    let graphic = PackGroup::open(&dir, "GRAPHIC").unwrap();
    let pictures: BTreeSet<String> = graphic
        .names()
        .into_iter()
        .filter_map(|n| n.to_uppercase().strip_suffix(".CGD").map(str::to_owned))
        .collect();
    let absent = |names: &[String]| -> Vec<String> {
        names
            .iter()
            .filter(|n| !pictures.contains(&n.to_uppercase()))
            .cloned()
            .collect()
    };
    // In every copy two sections say COUNT = 2 but give `CG000` twice: the
    // later value wins and entry 1 has no key, so it never unlocks.
    let cg = &profiles["CGMODE.INI"];
    assert_eq!(cg.get("GRAPHIC013", "CG000"), Some("ev14b"));
    assert_eq!(cg.get("GRAPHIC015", "CG000"), Some("ev16_h"));
    assert_eq!(cg.get("GRAPHIC015", "FLAG000"), Some("$CG0034"));
    let short = |extra: &[(&str, &str)]| -> Vec<(String, String)> {
        [("GRAPHIC013", "CG001"), ("GRAPHIC015", "CG001")]
            .iter()
            .chain(extra)
            .map(|&(s, k)| (s.to_owned(), k.to_owned()))
            .collect()
    };
    let (opened, missing) = cg_mode_pictures(&profiles["CGMODE.INI"]);
    assert_eq!((opened.len(), absent(&opened).len()), (180, 0));
    assert_eq!(missing, short(&[]));
    let mut main = Pack::open(dir.join("INI.cmp")).unwrap();
    let e = main.find("CGMODE.INI").cloned().unwrap();
    let (names, missing) = cg_mode_pictures(&Profile::parse(&main.read(&e).unwrap()));
    assert_eq!(absent(&names), ["ev18ax", "ev18ay", "ev18az"]);
    assert_eq!(missing, short(&[("GRAPHIC026", "CG020")]));
    let (_, e) = group.find_version("CGMODE.INI", 1).unwrap();
    let e = e.clone();
    let mut patch = Pack::open(dir.join("INI000.cmp")).unwrap();
    let (second, missing) = cg_mode_pictures(&Profile::parse(&patch.read(&e).unwrap()));
    assert!(absent(&second).is_empty());
    assert_eq!(missing, short(&[]));
    let extra: Vec<&String> = second.iter().filter(|n| !opened.contains(n)).collect();
    assert_eq!(extra, ["ev27cx_h", "ev27cy_h", "ev27cz_h"]);

    let root = dir.parent().unwrap();
    // A plain UTF-16 profile with `##` comments, not a work file as in
    // Ver1.1.
    let engine = fs::read(root.join("ENGINE.INI")).unwrap();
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
            "SummerRadish2.sdll",
            "EasySaveLoad.sdll",
            "EasyOmakeMode.sdll",
        ]
    );

    // Written by the engine: its own writer gives the same bytes back.
    if let Ok(data) = fs::read(root.join("SAVE").join("SummerRadish2.INI")) {
        let profile = Profile::parse(&data);
        assert_eq!(profile.to_engine_bytes(), data);
        assert_eq!(profile.to_bytes(), data);
    }
}

/// The first text of resource `no` of a script, as the XML holds it.
fn first_text_of_resource(xml: &str, no: u16) -> Option<&str> {
    let start = xml.find(&format!("<RESOURCE no=\"{no}\">"))?;
    let body = &xml[start..start + xml[start..].find("</RESOURCE>")?];
    let text = body.split("<CREATE type=\"STR\">").nth(1)?;
    text.split("</CREATE>").next()
}

/// Every file of `SAVE\` is rebuilt byte for byte; each place and flag
/// table names a script version the packs hold (the patch's +6 word 1, or
/// the main pack's 0 for a script the patch does not replace); the flags
/// are `GSCRIPT` numbers of that copy. Every slot with a `LOCALnnnn.DAT`
/// has a title (`EasySaveLoad.sdll`: date and time, no progress text) and
/// a comment, the first text of the last `RESOURCE` the game recorded.
#[test]
fn summer_radish2_saves_parse_and_rebuild() {
    use overflow_mainsystem::ini::Profile;
    use overflow_mainsystem::xml_save::{GlobalData, LocalData, Record, slots};
    let Some(dir) = pack_dir() else {
        eprintln!("SUMMER_RADISH2_GAME_DIR not set, skipping");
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
    let profile = Profile::parse(&fs::read(save.join("SummerRadish2.INI")).unwrap());
    let (mut globals, mut locals) = (0, 0);
    for entry in listing {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().to_uppercase();
        let data = fs::read(&path).unwrap();
        if name == "GLOBAL.DAT" {
            let g = GlobalData::parse(&data).unwrap();
            assert_eq!(g.to_bytes(), data);
            // No NameEntry module, so no player name.
            assert!(g.global("PlayerName00").is_none());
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
            // `EasySaveLoad.sdll`'s format: 1.1's without `　` + progress.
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
            // The taken text, cut to 31 units (32 with the dropped space).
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

/// `opening.mpg`, the movie `S2_000.XML` plays with `PLAYMOVIE` from the
/// game folder: a plain MPEG-1 program stream, read by the `mpeg1` crate.
/// Only the headers are checked here; `mpeg1`'s reference test compares
/// every frame and sample with another decoder (FORMATS.md).
#[test]
fn summer_radish2_opening_movie_reads() {
    let Some(dir) = std::env::var_os("SUMMER_RADISH2_GAME_DIR") else {
        return;
    };
    let data = fs::read(PathBuf::from(dir).join("opening.mpg")).unwrap();
    let streams = mpeg1::ps::elementary_streams(&data).unwrap();
    // Padding packets (0xBE) are left out.
    assert_eq!(streams.keys().copied().collect::<Vec<_>>(), [0xC0, 0xE0]);

    let v = mpeg1::video::summary(&streams[&0xE0]);
    let seq = v.sequence.as_ref().unwrap();
    assert_eq!((seq.width, seq.height, seq.frame_rate_code), (640, 480, 5));
    assert_eq!(v.pictures.len(), 2880);
    assert_eq!(v.gops, 185);
    assert_eq!(
        (
            v.count(mpeg1::PictureType::I),
            v.count(mpeg1::PictureType::P),
            v.count(mpeg1::PictureType::B)
        ),
        (185, 900, 1795)
    );

    let audio = &streams[&0xC0];
    let h = mpeg1::AudioHeader::parse(audio[..4].try_into().unwrap()).unwrap();
    assert_eq!((h.layer, h.sample_rate, h.bit_rate), (2, 44_100, 192_000));
    assert_eq!(h.channels(), 2);
}

/// What the scripts, `SummerRadish2.sdll` and the INIs the engine opens ask
/// for, against the members of the packs it reads (`PackGroup`: the patch
/// packs first), names compared in upper case (FORMATS.md, "Summer Radish
/// 2" > "Asset census").
#[test]
fn summer_radish2_asset_census() {
    use overflow_mainsystem::ini::Profile;
    use overflow_mainsystem::xml_script::{
        ResourceView, SUMMER_RADISH2_MAPS, UNIFORM_BASES, picture_suffix,
    };
    let Some(dir) = pack_dir() else {
        eprintln!("SUMMER_RADISH2_GAME_DIR not set, skipping");
        return;
    };
    let upper = |name| -> BTreeSet<String> {
        let group = PackGroup::open(&dir, name).unwrap();
        group.names().iter().map(|n| n.to_uppercase()).collect()
    };
    let (graphics, sounds, voices) = (upper("GRAPHIC"), upper("SOUND"), upper("VOICE"));
    let script_names = upper("SCRIPT");
    let scripts = summer_radish2_scripts(&dir);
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

    // Upper-cased members asked for, per pack.
    let (mut graphic, mut sound, mut voice) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    // Pictures and sounds asked for that no member has.
    let mut missing: BTreeSet<String> = BTreeSet::new();
    let mut need =
        |set: &mut BTreeSet<String>, have: &BTreeSet<String>, name: String, who: &str| {
            let name = name.to_uppercase();
            if !have.contains(&name) {
                missing.insert(format!("{who}: {name}"));
            }
            set.insert(name);
        };

    // Scripts. Every message names a voice; per text colour set (the
    // speaker, `CHRnnn` of CONFIG.INI): (with a file, without).
    let mut by_speaker: BTreeMap<i32, (usize, usize)> = BTreeMap::new();
    // Heroine lines (sets 1 to 4) without a file, per script.
    let mut silent: BTreeMap<String, usize> = BTreeMap::new();
    let (mut messages, mut unnamed) = (0, 0);
    for (file, script) in &scripts {
        for n in script.walk() {
            if let Some(ResourceView::Message(m)) = n.resource_view() {
                messages += 1;
                assert_eq!(m.renamed_voice, None);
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
                    if (1..=4).contains(&speaker) {
                        *silent.entry(file.clone()).or_default() += 1;
                    }
                }
                voice.insert(v);
            }
            let Node::Function { name, args } = n else {
                continue;
            };
            if let Some(member) = common::scripts::sound_member(name, args) {
                need(&mut sound, &sounds, member, file);
            }
            // A wipe through a mask: `ALPMASK/<low byte>.ALP`.
            if name == "WIPE"
                && let Some(kind) = args.first().and_then(|a| a.value(ValueKind::Int))
                && let kind = kind.parse::<i32>().unwrap()
                && (0x100..0x700).contains(&kind)
            {
                let mask = format!("ALPMASK/{:04}.ALP", kind & 0xFF);
                need(&mut graphic, &graphics, mask, file);
            }
        }
    }
    let (uniform, event_uniform) = UNIFORM_BASES[1];
    let uniforms = [uniform, uniform + 1, uniform + 2];
    let event_uniforms = [event_uniform, event_uniform + 1, event_uniform + 2];
    // `Config.sdll` sets `HAIR<name>` to 0x10000 or 0 (the `_h` events) for
    // the heroines whose `CHRnnnCgFlag` has bit 0x8000.
    let hair = [0, 0x1_0000];
    let set_by_modules = [
        ("制服番号", &uniforms[..]),
        ("EV制服", &event_uniforms[..]),
        ("HAIRりでる", &hair[..]),
        ("HAIRさゆら", &hair[..]),
        ("HAIRりん", &hair[..]),
    ];
    let mut computed = BTreeSet::new();
    for call in common::scripts::picture_calls(&scripts, &set_by_modules) {
        // The affection meter: 1 to 10 hearts.
        if call.stem.starts_with("KANJYO/h_") {
            for v in 1..=10 {
                let member = format!("{}{}.CHR", call.stem, picture_suffix(0x2000 + v));
                need(&mut graphic, &graphics, member, call.file);
            }
            continue;
        }
        match &call.suffixes {
            Some(suffixes) => {
                for &s in suffixes {
                    let member = format!("{}{}.{}", call.stem, picture_suffix(s), call.extension);
                    need(&mut graphic, &graphics, member, call.file);
                }
            }
            // A suffix computed at run time: any member of that stem.
            None => {
                computed.insert((call.stem.to_uppercase(), call.extension));
            }
        }
    }
    for (stem, extension) in &computed {
        let (folder, base) = stem.rsplit_once('/').unwrap_or(("", stem.as_str()));
        let matches: Vec<&String> = graphics
            .iter()
            .filter(|m| {
                let (d, f) = m.rsplit_once('/').unwrap_or(("", m));
                d == folder && f.starts_with(base) && f.ends_with(&format!(".{extension}"))
            })
            .collect();
        assert!(!matches.is_empty(), "{stem}*.{extension}: nothing matches");
        graphic.extend(matches.into_iter().cloned());
    }
    // `SummerRadish2.sdll`.
    for path in SUMMER_RADISH2_MAPS
        .iter()
        .flat_map(|m| [m.picture, m.click_map, m.chips])
        .chain(MODULE_PICTURES)
    {
        need(&mut graphic, &graphics, path.into(), "SummerRadish2.sdll");
    }
    for se in MODULE_SOUNDS {
        need(
            &mut sound,
            &sounds,
            format!("SE/{se}.OGG"),
            "SummerRadish2.sdll",
        );
    }

    // INIs: every path of GRAPHIC.cmp.
    let mut ini_paths = 0;
    for (file, profile) in &inis {
        for section in profile.sections() {
            for (_, value) in &section.entries {
                if let Some(path) = value.strip_prefix("GRAPHIC/") {
                    need(&mut graphic, &graphics, path.into(), file);
                    ini_paths += 1;
                }
            }
        }
    }
    // CG mode: each `CGnnn` of the copy the engine opens is a picture.
    let (cg_pictures, _) = cg_mode_pictures(&inis["CGMODE.INI"]);
    for p in &cg_pictures {
        need(&mut graphic, &graphics, format!("{p}.CGD"), "CGMODE.INI");
    }
    // Sound and replay modes play tracks of SOUND/BGM/, with their intros.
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
    let mut replays = 0;
    for i in 0..rm.int("TOTAL", "REPLAYMAX", 0) {
        let script = rm.get(&format!("REPLAY{i:03}"), "SCRIPT").unwrap();
        assert!(
            script_names.contains(&format!("{script}.XML").to_uppercase()),
            "{script}"
        );
        replays += 1;
    }

    assert_eq!((messages, unnamed), (10_574, 4));
    assert_eq!(
        (ini_paths, cg_pictures.len(), tracks.len(), replays),
        (26, 180, 16, 17)
    );
    // Only the four heroines are voiced: りでる 1, さゆら 2, りん 3, 理香 4.
    // 時 5, 初花おばさま 6, お母さん 7, 空 8, 止 9 and その他 10 name a
    // voice on every line, but only four have a file.
    assert_eq!(
        by_speaker,
        BTreeMap::from([
            (1, (4_720, 104)),
            (2, (606, 0)),
            (3, (973, 1)),
            (4, (515, 0)),
            (5, (0, 100)),
            (6, (0, 21)),
            (7, (0, 20)),
            (8, (2, 1_878)),
            (9, (2, 1_419)),
            (10, (0, 209)),
        ])
    );
    // The heroine lines without a file: `MAP` names `MAP_nnn` where the
    // takes are `MAP/nnn`, the 11 lines of `MUJIN_DAY` all name
    // `mujin_001`, and runs such as `S2_000/002`…`046` and `S2_END2/000`…
    // `040` were never recorded.
    let silent: Vec<(&str, usize)> = silent.iter().map(|(k, v)| (k.as_str(), *v)).collect();
    assert_eq!(
        silent,
        [
            ("CHOICE2", 1),
            ("MAP", 17),
            ("MORNING", 2),
            ("MUJIN_DAY", 11),
            ("REP014", 2),
            ("S2_000", 24),
            ("S2_001", 3),
            ("S2_END2", 21),
            ("S2_KUU", 1),
            ("S2_KUU2", 7),
            ("S2_RIKA", 2),
            ("S2_RINN", 13),
            ("S2_TOMA3", 1),
        ]
    );
    // Every picture and sound but `SE/111` is a member.
    let se111: BTreeSet<String> = [
        "REP001", "REP007", "REP012", "REP013", "S2_KUU2", "S2_RINN", "S2_SAYU", "S2_TOMA3",
    ]
    .iter()
    .map(|f| format!("{f}: SE/111.OGG"))
    .collect();
    assert_eq!(missing, se111);

    // Members nothing names.
    let unused = |have: &BTreeSet<String>, used: &BTreeSet<String>| -> Vec<String> {
        have.difference(used).cloned().collect()
    };
    let (sprites, others): (Vec<String>, Vec<String>) = unused(&graphics, &graphic)
        .into_iter()
        .partition(|m| m.starts_with("ST_"));
    assert_eq!(
        others,
        [
            "ALPMASK/0007.ALP",
            "ALPMASK/0008.ALP",
            "ALPMASK/0009.ALP",
            "ALPMASK/0010.ALP",
            "ALPMASK/0012.ALP",
            "ALPMASK/0013.ALP",
            "ALPMASK/0015.ALP",
            "ALPMASK/0019.ALP",
            "ALPMASK/0023.ALP",
            "ALPMASK/0029.ALP",
            "ALPMASK/0030.ALP",
            "CONFIG/UNICHOICE.CMAP",
            "EV29BZ_H.CGD",
            "EV35A.CGD",
        ]
    );
    let sprites: Vec<&str> = sprites
        .iter()
        .map(|m| m.strip_prefix("ST_").unwrap().strip_suffix(".CHR").unwrap())
        .collect();
    assert_eq!(
        sprites.join(" "),
        "KUU1AS KUU1BS KUU1CS KUU1DS KUU1FS KUU1GS MAR0DS RAN0DS RAN0ES \
         RDE1AS RDE1BS RDE1CS RDE1CX RDE1CY RDE1CZ RDE1FS RDE1FX RDE1FY RDE1FZ \
         RIN1AS RIN1BS RIN1CS RIN1DS RIN1FS RIN2BS RIN2CS RIN2DS RIN3AS RIN3BS \
         RIN3CS RIN3DS RIN3FS RIN4AS RIN4BS RIN4CS RIN4DS RIN4FS \
         RKA0BP RKA0CP RKA2AP RKA2BP RKA2BS RKA2CP RKA2CS RKA2EP RKA2ES RKA2FP \
         SAY0AX SAY0AY SAY0AZ SAY0BX SAY0BY SAY0BZ SAY0CX SAY0CY SAY0CZ SAY0EX \
         SAY0EY SAY0EZ SAY0GX SAY0GY SAY0GZ SAY0HX SAY0HY SAY0HZ \
         SAY1AS SAY1BS SAY1CS SAY1ES SAY1GS SAY1HS SIZ0FS SZU0IS TIE0AS TOM1BS \
         TOM1DS YUI0FS YUI0GS"
    );
    assert_eq!(
        unused(&sounds, &sound),
        [
            "BGM/INTORO/M14_B.OGG",
            "BGM/M14_B.OGG",
            "BGM/SUMMERRADISH2.OGG",
            "BGM/SUMMERRADISH2_HALF.OGG",
            "BGM/SUMMERRADISH2_HALF_CHO.OGG",
            "SE/002.OGG",
            "SE/008L.OGG",
            "SE/010.OGG",
            "SE/022.OGG",
            "SE/033.OGG",
            "SE/036.OGG",
            "SE/037.OGG",
            "SE/040.OGG",
            "SE/048.OGG",
            "SE/049.OGG",
            "SE/050.OGG",
            "SE/051.OGG",
            "SE/060.OGG",
            "SE/064.OGG",
            "SE/SELMAP/020.OGG",
            "SE/SELMAP/022.OGG",
            "SE/SELMAP/024.OGG",
            "SE/SELMAP/026.OGG",
            "SE/SELMAP/028.OGG",
            "SE/SELMAP/030.OGG",
            "SE/SELMAP/032.OGG",
            "SE/SELUNI/012.OGG",
        ]
    );
    // Voices by folder: the 17 `MAP/` takes `MAP` misnames, four-digit
    // takes of three routes the scripts number with three, and a few
    // others.
    let mut by_folder: BTreeMap<&str, usize> = BTreeMap::new();
    let unused_voices = unused(&voices, &voice);
    for v in &unused_voices {
        let folder = v.split_once('/').map_or(v.as_str(), |(d, _)| d);
        *by_folder.entry(folder).or_default() += 1;
    }
    let by_folder: Vec<(&str, usize)> = by_folder.into_iter().collect();
    assert_eq!(
        by_folder,
        [
            ("CHOICE", 1),
            ("GUEST_PASOAPRA", 5),
            ("LOGO", 4),
            ("MAP", 17),
            ("MORNING", 2),
            ("S2_002", 2),
            ("S2_I00", 2),
            ("S2_KUU", 1),
            ("S2_RIKA", 2),
            ("S2_RINN", 168),
            ("S2_S00", 5),
            ("S2_SAYU", 229),
            ("S2_TOMA3", 274),
            ("WAVEOGG.RB", 1),
        ]
    );
    let four_digit = |folder: &str| {
        unused_voices
            .iter()
            .filter_map(|v| v.strip_prefix(folder)?.strip_prefix('/'))
            .filter(|f| f.len() == 8 && f[..4].bytes().all(|b| b.is_ascii_digit()))
            .count()
    };
    assert_eq!(
        ["S2_RINN", "S2_SAYU", "S2_TOMA3"].map(four_digit),
        [168, 228, 274]
    );
}
