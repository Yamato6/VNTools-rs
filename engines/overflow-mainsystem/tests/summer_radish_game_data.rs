//! Checks against a real サマー・ラディッシュ・バケーション！！ Ver1.1 install.
//!
//! Set `SUMMER_RADISH_GAME_DIR` to the folder that contains `PACK\`. Without
//! it these tests are skipped, so CI never needs copyrighted data.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Cursor;
use std::path::PathBuf;

use overflow_mainsystem::Pack;
use overflow_mainsystem::lz;
use overflow_mainsystem::pack::{self, DATA_OFFSET, Entry, FOOTER_SIZE, KEY, NewMember};

fn pack_path(name: &str) -> Option<PathBuf> {
    let dir = std::env::var_os("SUMMER_RADISH_GAME_DIR")?;
    Some(PathBuf::from(dir).join("PACK").join(format!("{name}.cmp")))
}

/// Expected members per (folder, extension, compressed).
type Census = &'static [(&'static str, &'static str, bool, usize)];
const SUMMER_RADISH: &[(&str, Census)] = &[
    (
        "GRAPHIC",
        &[
            ("", "BGD", true, 45),
            ("", "CGD", true, 136),
            ("", "CHR", false, 116),
            ("ADDCHAR", "CHR", false, 20),
            ("BYTE", "CGD", true, 5),
            ("DATE", "CGD", true, 14),
            ("END", "CGD", true, 7),
            ("FRAME", "CMAP", true, 2),
            ("FRAME", "TEXB", true, 4),
            ("MAP", "CGD", true, 3),
            ("MAP", "CMAP", true, 3),
            ("MAP", "TEXB", true, 3),
            ("MODE", "CGD", true, 3),
            ("MODE", "CMAP", true, 3),
            ("MODE", "TEXB", true, 3),
            ("TITLE", "CGD", true, 3),
            ("TITLE", "TEXB", true, 1),
            ("UNIFORM", "CGD", true, 4),
            ("UNIFORM", "CMAP", true, 2),
            ("UNIFORM", "TEXB", true, 2),
        ],
    ),
    ("INI", &[("", "INI", true, 8)]),
    ("SCRIPT", &[("", "XML", true, 167)]),
    (
        "SOUND",
        &[
            ("", "OGG", false, 160),
            ("BGM", "OGG", false, 14),
            ("BGM/INTORO", "OGG", false, 12),
        ],
    ),
    ("VOICE", &[("", "OGG", false, 5236)]),
];

/// The unpacked index exactly as stored in the file.
fn raw_index(file: &[u8]) -> Vec<u8> {
    let end = file.len() - FOOTER_SIZE as usize;
    let offset = u32::from_le_bytes(file[end + 4..].try_into().unwrap()) as usize;
    let size = u32::from_le_bytes(file[offset..offset + 4].try_into().unwrap()) as usize;
    let mut packed = file[offset + 4..end].to_vec();
    for (i, b) in packed.iter_mut().enumerate() {
        *b ^= KEY[i % KEY.len()];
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
    for &(name, expected) in SUMMER_RADISH {
        let Some(path) = pack_path(name) else {
            eprintln!("SUMMER_RADISH_GAME_DIR not set, skipping {name}");
            return;
        };
        let file = fs::read(&path).unwrap();
        let mut pack =
            Pack::from_reader(Cursor::new(&file)).unwrap_or_else(|e| panic!("{name}: {e}"));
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
            raw_index(&file),
            "{name}: index"
        );

        // Members follow the stub back to back and end at the index.
        let mut next = DATA_OFFSET;
        for e in &entries {
            assert_eq!(e.offset, next, "{name}/{}: offset", e.name);
            assert_eq!(e.flags & !1, 0, "{name}/{}: flags", e.name);
            // Only scripts carry the +6 word, as 0x0200000n.
            let reserved_ok = e.reserved == 0
                || (name == "SCRIPT" && e.reserved >> 8 == 0x02_0000 && e.reserved & 0xff <= 3);
            assert!(reserved_ok, "{name}/{}: reserved {:#x}", e.name, e.reserved);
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

/// Rebuilds every pack with [`pack::write`]. This crate's LZ encoder is not
/// the original one, so compressed members and the packed index come out
/// different; the stub, the stored members and every member's contents must
/// not.
#[test]
fn every_pack_rebuilds() {
    for (name, _) in SUMMER_RADISH {
        let Some(path) = pack_path(name) else {
            eprintln!("SUMMER_RADISH_GAME_DIR not set, skipping {name}");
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

#[test]
fn summer_radish_every_graphic_decodes() {
    use overflow_mainsystem::Cmap;
    use overflow_mainsystem::graphic::Chr;

    let Some(path) = pack_path("GRAPHIC") else {
        eprintln!("SUMMER_RADISH_GAME_DIR not set, skipping");
        return;
    };
    let mut pictures = common::Pictures::default();
    let mut maps = BTreeMap::new();
    let mut sprites = BTreeMap::new();
    let mut pack = Pack::open(&path).unwrap();
    for e in pack.entries().to_vec() {
        let data = pack.read(&e).unwrap();
        let ext = common::extension(&e.name);
        let what = format!("GRAPHIC/{}", e.name);
        assert!(pictures.check(&ext, &data, &what), "{what}: not a picture");
        match ext.as_str() {
            "CMAP" => {
                let map = Cmap::parse(&data).unwrap();
                let max = map.ids.iter().copied().max().unwrap();
                maps.insert(e.name.clone(), (map.width, map.height, max));
            }
            "CHR" => {
                let h = Chr::parse(&data).unwrap();
                let (image, _) = Chr::decode(&data).unwrap();
                sprites.insert(e.name.clone(), (h.x, h.y, image));
            }
            _ => {}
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
            ("BGD", 45),
            ("CGD", 175),
            ("CHR", 136),
            ("CMAP", 10),
            ("TEXB", 13)
        ]
    );
    // Unlike 妹でいこう！, every .CGD carries an animation block, most of
    // them empty.
    assert_eq!(pictures.cgd_without_block, 0);
    assert_eq!(pictures.cgd_parts, 116);
    assert_eq!(pictures.chr_parts, 118);
    assert_eq!(pictures.chr_outside, 0);
    // Mouths of three frames, as in 妹でいこう！.
    assert_eq!(pictures.shapes, BTreeMap::from([((3, 0, 0), 234)]));
    assert_eq!(
        pictures.characters.iter().copied().collect::<Vec<_>>(),
        [2, 3, 4, 5, 6, 7, 8, 14]
    );
    // Full screen backgrounds and events; only the part-time job scenes
    // (BYTE/) are smaller.
    for ((ext, w, h), n) in &pictures.sizes {
        match ext.as_str() {
            "BGD" => assert_eq!((*w, *h, *n), (800, 600, 45)),
            "CGD" => assert!((*w, *h, *n) == (800, 600, 170) || (*w, *h, *n) == (368, 278, 5)),
            _ => {}
        }
    }
    // The clickable regions of the screens; ids count from 1.
    let maps: Vec<(&str, (u32, u32, u8))> = maps.iter().map(|(k, v)| (k.as_str(), *v)).collect();
    assert_eq!(
        maps,
        [
            ("FRAME/BACKLOG.CMAP", (56, 600, 6)),
            ("FRAME/MESSFRAME.CMAP", (800, 209, 6)),
            ("MAP/map_map.CMAP", (800, 600, 10)),
            ("MAP/map_yoru.CMAP", (800, 600, 10)),
            ("MAP/tennai_map.CMAP", (800, 600, 5)),
            ("MODE/CG.CMAP", (800, 600, 15)),
            ("MODE/kaisou.CMAP", (800, 600, 13)),
            ("MODE/sound.CMAP", (800, 600, 19)),
            ("UNIFORM/kakunin.CMAP", (225, 27, 2)),
            ("UNIFORM/unichoice.CMAP", (800, 600, 3)),
        ]
    );
    // ADDCHAR/ holds, for 20 sprites of the root, a patch of the skin
    // around the mouth with a hole for the mouth frames it carries: drawn
    // over the sprite, it adds the lip movement the sprite lacks. Where both
    // are opaque they are equal; only ST_YHK4d has a mouth of its own, whose
    // hole the patch partly covers.
    let mut patches = 0;
    let mut filled = BTreeMap::new();
    for (name, (x, y, patch)) in &sprites {
        let Some(base) = name.strip_prefix("ADDCHAR/") else {
            continue;
        };
        let (bx, by, sprite) = &sprites[base];
        let (dx, dy) = ((x - bx) as u32, (y - by) as u32);
        assert!(dx + patch.width <= sprite.width && dy + patch.height <= sprite.height);
        for j in 0..patch.height {
            for i in 0..patch.width {
                let p = ((j * patch.width + i) * 4) as usize;
                let b = (((dy + j) * sprite.width + dx + i) * 4) as usize;
                if patch.rgba[p + 3] != 0 && sprite.rgba[b + 3] == 0 {
                    *filled.entry(name.as_str()).or_insert(0) += 1;
                } else if patch.rgba[p + 3] != 0 {
                    assert_eq!(patch.rgba[p..p + 4], sprite.rgba[b..b + 4], "{name}");
                }
            }
        }
        patches += 1;
    }
    assert_eq!(patches, 20);
    assert_eq!(filled, BTreeMap::from([("ADDCHAR/ST_YHK4d.CHR", 90)]));
}

/// The Ogg CRC: polynomial 0x04C11DB7, no reflection, starting at 0.
fn ogg_crc(data: &[u8]) -> u32 {
    data.iter().fold(0u32, |mut crc, &b| {
        crc ^= u32::from(b) << 24;
        for _ in 0..8 {
            crc = if crc & 0x8000_0000 != 0 {
                (crc << 1) ^ 0x04C1_1DB7
            } else {
                crc << 1
            };
        }
        crc
    })
}

/// Walks the Ogg pages of a whole file: one logical stream, pages in order
/// with good checksums up to the last byte, beginning and end flagged, and a
/// Vorbis identification header first. Returns (channels, sample rate).
fn check_ogg(data: &[u8], what: &str) -> (u8, u32) {
    let mut at = 0;
    let mut sequence = 0;
    let mut serial = None;
    let mut last_flags = 0;
    let mut first_page = Vec::new();
    while at < data.len() {
        let page = &data[at..];
        assert!(
            page.len() >= 27 && &page[..4] == b"OggS",
            "{what}: page at {at:#x}"
        );
        assert_eq!(page[4], 0, "{what}: version");
        let flags = page[5];
        assert_eq!(flags & 2 != 0, at == 0, "{what}: beginning flag at {at:#x}");
        let page_serial = u32::from_le_bytes(page[14..18].try_into().unwrap());
        assert_eq!(*serial.get_or_insert(page_serial), page_serial, "{what}");
        let page_sequence = u32::from_le_bytes(page[18..22].try_into().unwrap());
        assert_eq!(page_sequence, sequence, "{what}: page at {at:#x}");
        let segments = usize::from(page[26]);
        let body: usize = page[27..27 + segments]
            .iter()
            .map(|&n| usize::from(n))
            .sum();
        let size = 27 + segments + body;
        let mut copy = page[..size].to_vec();
        copy[22..26].fill(0);
        let crc = u32::from_le_bytes(page[22..26].try_into().unwrap());
        assert_eq!(ogg_crc(&copy), crc, "{what}: checksum of page at {at:#x}");
        if at == 0 {
            first_page = page[27 + segments..size].to_vec();
        }
        last_flags = flags;
        sequence += 1;
        at += size;
    }
    assert_eq!(at, data.len(), "{what}");
    assert!(last_flags & 4 != 0, "{what}: no end flag");
    assert_eq!(&first_page[..7], b"\x01vorbis", "{what}");
    let channels = first_page[11];
    let rate = u32::from_le_bytes(first_page[12..16].try_into().unwrap());
    (channels, rate)
}

#[test]
fn summer_radish_every_sound_is_ogg_vorbis() {
    let mut formats = BTreeMap::new();
    for name in ["SOUND", "VOICE"] {
        let Some(path) = pack_path(name) else {
            eprintln!("SUMMER_RADISH_GAME_DIR not set, skipping");
            return;
        };
        let mut pack = Pack::open(&path).unwrap();
        for e in pack.entries().to_vec() {
            let data = pack.read(&e).unwrap();
            let what = format!("{name}/{}", e.name);
            let folder = e.name.rsplit_once('/').map_or("", |(d, _)| d).to_owned();
            let format = check_ogg(&data, &what);
            *formats.entry((name, folder, format)).or_insert(0usize) += 1;
        }
    }
    // (pack, folder, channels, rate): all 44.1 kHz; BGM/INTORO/ holds the
    // openings of 12 of the 14 tracks in BGM/.
    let formats: Vec<(&str, &str, u8, u32, usize)> = formats
        .iter()
        .map(|((pack, folder, (channels, rate)), n)| (*pack, folder.as_str(), *channels, *rate, *n))
        .collect();
    assert_eq!(
        formats,
        [
            ("SOUND", "", 1, 44100, 147),
            ("SOUND", "", 2, 44100, 13),
            ("SOUND", "BGM", 2, 44100, 14),
            ("SOUND", "BGM/INTORO", 2, 44100, 12),
            ("VOICE", "", 1, 44100, 5228),
            ("VOICE", "", 2, 44100, 8),
        ]
    );
}

#[test]
fn summer_radish_every_script_parses_and_writes_back() {
    use overflow_mainsystem::xml_script::{Node, XmlScript};
    let Some(path) = pack_path("SCRIPT") else {
        eprintln!("SUMMER_RADISH_GAME_DIR not set, skipping");
        return;
    };
    let mut pack = Pack::open(&path).unwrap();
    let (mut blocks, mut functions, mut messages, mut resources) = (0, 0, 0, 0);
    let mut unlabelled = Vec::new();
    for e in pack.entries().to_vec() {
        let data = pack.read(&e).unwrap();
        let script = XmlScript::parse(&data).unwrap_or_else(|err| panic!("{}: {err}", e.name));
        assert!(script.to_bytes() == data, "{}: write-back differs", e.name);
        blocks += script.blocks.len();
        let listing = script.listing();
        let lines = |prefix: &str| {
            listing
                .lines()
                .filter(|l| l.trim_start().starts_with(prefix))
                .count()
        };
        assert_eq!(lines("block"), script.blocks.len(), "{}", e.name);
        resources += lines("resource ");
        unlabelled.extend(
            script
                .blocks
                .iter()
                .filter(|b| b.label.is_none())
                .map(|_| e.name.clone()),
        );
        for n in script.walk() {
            if let Node::Function { name, .. } = n {
                functions += 1;
                messages += usize::from(name == "MESSAGE");
            }
        }
    }
    assert_eq!(pack.entries().len(), 167);
    assert_eq!((blocks, functions, messages), (775, 17_994, 11_592));
    assert_eq!(resources, 11_724, "one listing line per RESOURCE");
    assert_eq!(unlabelled, ["ENDING.XML", "START.XML"]);
}

/// Every statement list: block bodies and `IF` bodies, nested ones too.
fn statement_lists<'a>(
    body: &'a [overflow_mainsystem::xml_script::Node],
    out: &mut Vec<&'a [overflow_mainsystem::xml_script::Node]>,
) {
    use overflow_mainsystem::xml_script::Node;
    out.push(body);
    for n in body {
        if let Node::IfBlock(ifs) = n {
            for i in ifs {
                statement_lists(&i.body, out);
            }
        }
    }
}

/// What SCRIPT.mod and Message.sdll expect of a script (FORMATS.md, "XML
/// scripts"): resources numbered from 0 in file order, each followed by the
/// function that reads it, unique GSCRIPT flags, `else` only last, and every
/// literal JUMP/CALL target naming a file of the pack and a label in it.
#[test]
fn summer_radish_scripts_follow_the_engine() {
    use std::collections::HashSet;

    use overflow_mainsystem::xml_script::{
        MAX_CHOICES, Node, PLAYER_NAME_BASE, ResourceView, Target, ValueKind, XmlScript,
    };
    let Some(path) = pack_path("SCRIPT") else {
        eprintln!("SUMMER_RADISH_GAME_DIR not set, skipping");
        return;
    };
    let mut pack = Pack::open(&path).unwrap();
    let mut scripts = BTreeMap::new();
    for e in pack.entries().to_vec() {
        let data = pack.read(&e).unwrap();
        let stem = e.name.strip_suffix(".XML").unwrap().to_uppercase();
        scripts.insert(stem, XmlScript::parse(&data).unwrap());
    }
    let labels: BTreeMap<&str, HashSet<&str>> = scripts
        .iter()
        .map(|(f, s)| {
            let l = s.blocks.iter().filter_map(|b| b.label.as_deref());
            (f.as_str(), l.collect())
        })
        .collect();

    let (mut messages, mut voiced, mut renamed, mut choices) = (0, 0, 0, 0);
    let (mut literal, mut dynamic, mut whole_file) = (0, 0, 0);
    for (file, script) in &scripts {
        let mut lists = Vec::new();
        for b in &script.blocks {
            statement_lists(&b.body, &mut lists);
        }
        // `walk` goes in file order.
        let mut next_no = 0;
        let mut seen = HashSet::new();
        for n in script.walk() {
            if let Node::Resource { no, values } = n {
                assert_eq!(*no, next_no.to_string(), "{file}: resource order");
                next_no += 1;
                for v in values {
                    if let Some(id) = v.value(ValueKind::GScript) {
                        assert!(id.parse::<u32>().is_ok(), "{file}: GSCRIPT {id}");
                        assert!(seen.insert(id), "{file}: GSCRIPT {id} twice");
                    }
                }
            }
        }
        for list in &lists {
            for (i, n) in list.iter().enumerate() {
                match n {
                    Node::Resource { no, .. } => {
                        let view = n
                            .resource_view()
                            .unwrap_or_else(|| panic!("{file}: resource {no} fits no layout"));
                        let Some(Node::Function { name, args }) = list.get(i + 1) else {
                            panic!("{file}: resource {no} not followed by a function");
                        };
                        match view {
                            ResourceView::Message(m) => {
                                assert_eq!(name, "MESSAGE", "{file}: resource {no}");
                                assert!(args.is_empty());
                                assert!(m.style & 0xfff != 0 && m.style & !0x8fff == 0);
                                assert!(
                                    m.text
                                        .chars()
                                        .all(|c| !('\u{e000}'..='\u{f8ff}').contains(&c)
                                            || (PLAYER_NAME_BASE..='\u{f8f7}').contains(&c))
                                );
                                messages += 1;
                                voiced += usize::from(m.voice.is_some());
                                renamed += usize::from(m.renamed_voice.is_some());
                            }
                            ResourceView::Choices(c) => {
                                assert_eq!(name, "SELECT", "{file}: resource {no}");
                                assert!(c.len() <= MAX_CHOICES);
                                // The result variable, then one "enabled"
                                // expression per choice.
                                assert_eq!(args.len(), 1 + c.len(), "{file}: resource {no}");
                                assert!(args[0].value(ValueKind::Local).is_some());
                                choices += 1;
                            }
                        }
                    }
                    Node::Function { name, .. } if name == "MESSAGE" || name == "SELECT" => {
                        assert!(
                            i > 0 && matches!(list[i - 1], Node::Resource { .. }),
                            "{file}: {name} without a resource"
                        );
                    }
                    Node::IfBlock(ifs) => {
                        for (k, branch) in ifs.iter().enumerate() {
                            assert!(!branch.body.is_empty(), "{file}: IF without a body");
                            match &branch.condition {
                                Node::Operator { .. } => {}
                                c => {
                                    assert_eq!(c.value(ValueKind::Int), Some("1"), "{file}");
                                    assert_eq!(k, ifs.len() - 1, "{file}: else not last");
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        for n in script.walk() {
            let (Node::Jump(t) | Node::Call(t)) = n else {
                continue;
            };
            let Some(s) = t.value(ValueKind::Str) else {
                assert!(t.value(ValueKind::Local).is_some(), "{file}: target {t:?}");
                dynamic += 1;
                continue;
            };
            let target = Target::parse(s);
            let to = target.file.map_or(file.clone(), str::to_uppercase);
            let Some(l) = labels.get(to.as_str()) else {
                panic!("{file}: {s}: no such script");
            };
            match target.label {
                Some(label) => assert!(l.contains(label), "{file}: {s}: no such label"),
                None => whole_file += 1,
            }
            literal += 1;
        }
    }
    assert_eq!(
        (messages, voiced, renamed, choices),
        (11_592, 5_012, 307, 132)
    );
    assert_eq!((literal, whole_file, dynamic), (778, 16, 32));
}

/// The scripts of `SCRIPT.cmp`, by member name.
fn summer_radish_scripts(
    path: PathBuf,
) -> Vec<(String, overflow_mainsystem::xml_script::XmlScript)> {
    let mut pack = Pack::open(&path).unwrap();
    pack.entries()
        .to_vec()
        .into_iter()
        .map(|e| {
            let data = pack.read(&e).unwrap();
            (
                e.name,
                overflow_mainsystem::xml_script::XmlScript::parse(&data).unwrap(),
            )
        })
        .collect()
}

/// Upper-cased member names of a pack.
fn member_names(path: PathBuf) -> std::collections::HashSet<String> {
    Pack::open(&path)
        .unwrap()
        .entries()
        .iter()
        .map(|e| e.name.to_uppercase())
        .collect()
}

/// A picture a script asks `Graphic.sdll` for.
struct PictureCall<'a> {
    file: &'a str,
    function: &'a str,
    /// Folder and base name, before the suffix.
    stem: String,
    extension: &'static str,
    /// The suffix values: the constant argument, or every constant assigned
    /// to the variable passed; `None` when computed.
    suffixes: Option<Vec<i32>>,
}

/// Every `LOADBACK`, `LOADEVENT`, `LOADCHAR` and `LOADADDCHAR` call.
fn picture_calls(
    scripts: &[(String, overflow_mainsystem::xml_script::XmlScript)],
) -> Vec<PictureCall<'_>> {
    use overflow_mainsystem::xml_script::{Node, Operator, ValueKind};
    // Constants assigned to variables anywhere, for suffix arguments.
    let mut assigned: BTreeMap<&str, BTreeSet<i32>> = BTreeMap::new();
    for (_, script) in scripts {
        for n in script.walk() {
            if let Node::Operator {
                op: Operator::Assign,
                args,
            } = n
                && let [Node::Value { text: var, .. }, value] = args.as_slice()
                && let Some(v) = value.value(ValueKind::Int)
            {
                assigned.entry(var).or_default().insert(v.parse().unwrap());
            }
        }
    }
    let mut calls = Vec::new();
    for (file, script) in scripts {
        for n in script.walk() {
            let Node::Function { name, args } = n else {
                continue;
            };
            let (folder, extension) = match name.as_str() {
                "LOADBACK" => ("", "BGD"),
                "LOADEVENT" => ("", "CGD"),
                "LOADCHAR" => ("", "CHR"),
                "LOADADDCHAR" => ("ADDCHAR/", "CHR"),
                _ => continue,
            };
            let base = args[0].value(ValueKind::Str).unwrap();
            let suffixes = match args.get(1) {
                None => Some(vec![0]),
                Some(Node::Value { kind, text }) if *kind == ValueKind::Int => {
                    Some(vec![text.parse().unwrap()])
                }
                Some(Node::Value { text, .. }) => assigned
                    .get(text.as_str())
                    .map(|s| s.iter().copied().collect()),
                Some(_) => None,
            };
            calls.push(PictureCall {
                file,
                function: name,
                stem: format!("{folder}{base}"),
                extension,
                suffixes,
            });
        }
    }
    calls
}

/// The upper-cased `SOUND.cmp` member a `PLAYBGM`, `FADEOUTBGM` or `PLAYSE`
/// call names, if it names one.
fn sound_member(function: &str, args: &[overflow_mainsystem::xml_script::Node]) -> Option<String> {
    use overflow_mainsystem::xml_script::ValueKind;
    let sound = match function {
        "PLAYBGM" | "FADEOUTBGM" => format!("BGM/{}", args.first()?.value(ValueKind::Str)?),
        "PLAYSE" => args[0].value(ValueKind::Str)?.to_string(),
        _ => return None,
    };
    Some(format!("{sound}.OGG").to_uppercase())
}

/// Every call of a function whose handler has been read fits its signature,
/// and every picture `Graphic.sdll` is asked for, with a constant suffix or
/// one taken from a constant assigned to the suffix variable, is a member of
/// `GRAPHIC.cmp` (FORMATS.md, "Pictures and wipes"); every BGM and sound
/// effect `Sound.sdll` is asked for is a member of `SOUND.cmp` ("Sound");
/// the pictures of `SummerRadish.sdll` are members, and the place numbers
/// and `CHAR_` variables the scripts use are its places ("Maps").
#[test]
fn summer_radish_function_calls_fit_their_handlers() {
    use overflow_mainsystem::xml_script::{
        BYTE_PICTURES, MAPS, Node, PLACES, ValueKind, picture_suffix, signature,
    };
    let (Some(script_path), Some(graphic_path), Some(sound_path)) = (
        pack_path("SCRIPT"),
        pack_path("GRAPHIC"),
        pack_path("SOUND"),
    ) else {
        eprintln!("SUMMER_RADISH_GAME_DIR not set, skipping");
        return;
    };
    let members = member_names(graphic_path);
    let sounds = member_names(sound_path);
    let scripts = summer_radish_scripts(script_path);

    for m in &MAPS {
        for path in [m.picture, m.click_map, m.chips] {
            assert!(members.contains(&path.to_uppercase()), "{path} missing");
        }
    }
    for path in BYTE_PICTURES.iter().chain(&["MAP/FACE.TEXB"]) {
        assert!(members.contains(&path.to_uppercase()), "{path} missing");
    }
    // `移動場所` is only compared with place numbers, and every `CHAR_`
    // variable but `CHAR_バイト` (the job of the day) is a place.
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
    assert_eq!(places, (0..PLACES.len()).collect());
    let mut expected: BTreeSet<&str> = PLACES.into_iter().filter(|p| *p != "瞬").collect();
    expected.insert("バイト");
    assert_eq!(char_vars, expected);

    let mut calls: BTreeMap<&str, usize> = BTreeMap::new();
    let mut unread = BTreeSet::new();
    let (mut pictures, mut unresolved) = (0, 0);
    // PLAYBGM calls by whether `SOUND/BGM/INTORO/` holds an intro for them.
    let mut intros: BTreeMap<bool, usize> = BTreeMap::new();
    for (file, script) in &scripts {
        for n in script.walk() {
            let Node::Function { name, args } = n else {
                continue;
            };
            let Some(sig) = signature(name) else {
                unread.insert(name.as_str());
                continue;
            };
            assert!(sig.accepts(args), "{file}: {name} {args:?}");
            *calls.entry(sig.module).or_default() += 1;
            if let Some(member) = sound_member(name, args) {
                assert!(sounds.contains(&member), "{file}: {name} {member} missing");
                if name == "PLAYBGM" {
                    let intro = member.replacen("BGM/", "BGM/INTORO/", 1);
                    *intros.entry(sounds.contains(&intro)).or_default() += 1;
                }
            }
        }
    }
    for call in picture_calls(&scripts) {
        let Some(suffixes) = call.suffixes else {
            unresolved += 1;
            continue;
        };
        for s in suffixes {
            let member = format!("{}{}.{}", call.stem, picture_suffix(s), call.extension);
            assert!(
                members.contains(&member.to_uppercase()),
                "{}: {} {member} missing",
                call.file,
                call.function
            );
            pictures += 1;
        }
    }
    assert_eq!(
        calls,
        BTreeMap::from([
            ("EasyOmakeMode.sdll", 3),
            ("EasyTitle.sdll", 1),
            ("Engine.sdll", 12),
            ("Graphic.sdll", 5_265),
            ("Message.sdll", 11_726),
            ("NameEntry.sdll", 2),
            ("Sound.sdll", 963),
            ("SummerRadish.sdll", 22),
        ])
    );
    assert_eq!(intros, BTreeMap::from([(false, 1), (true, 438)]));
    // The rest take a suffix computed from a choice (`2 + RESULT`) or set by
    // Config.sdll (`HAIR…`).
    assert_eq!((pictures, unresolved), (2_772, 445));
    // Every function the scripts call has a signature.
    assert!(unread.is_empty(), "{unread:?}");
}

#[test]
fn summer_radish_text_exports_and_applies() {
    use overflow_mainsystem::text::{self, Progress, Role, Translation};
    use overflow_mainsystem::xml_script::XmlScript;
    use vntools_po::Catalog;
    let Some(path) = pack_path("SCRIPT") else {
        eprintln!("SUMMER_RADISH_GAME_DIR not set, skipping");
        return;
    };
    let mut pack = Pack::open(&path).unwrap();
    let mut roles = BTreeMap::new();
    let (mut with_text, mut placeholders) = (0, BTreeMap::new());
    for e in pack.entries().to_vec() {
        let data = pack.read(&e).unwrap();
        let script = XmlScript::parse(&data).unwrap();
        let entries = text::analyze_xml(&script);
        for entry in &entries {
            *roles.entry(entry.role).or_insert(0) += 1;
            for p in text::placeholders(&entry.text) {
                *placeholders.entry(p).or_insert(0) += 1;
            }
        }
        if entries.is_empty() {
            continue;
        }
        with_text += 1;

        // Untouched texts give the file back byte for byte.
        let mut catalog = text::export_xml(&e.name, &script, "en");
        assert_eq!(catalog.messages.len(), entries.len());
        for m in &mut catalog.messages {
            m.string = m.id.clone();
        }
        let mut same = Translation::new();
        let issues = same.add_catalog("same.po", &Catalog::parse(&catalog.write()).unwrap());
        assert!(issues.is_empty(), "{issues:?}");
        let mut copy = script.clone();
        let (progress, issues) = same.apply_xml(&e.name, &mut copy);
        assert!(issues.is_empty(), "{}: {issues:?}", e.name);
        assert_eq!(progress.translated, entries.len());
        assert!(
            copy.to_bytes() == data,
            "{}: identity changed the file",
            e.name
        );

        // A full translation that keeps the placeholders and needs escaping.
        let mut t = Translation::new();
        for entry in &entries {
            let names: String = text::placeholders(&entry.text).concat();
            t.insert(
                &e.name,
                entry.index,
                entry.text.clone(),
                format!("<{}> & {names}", entry.index),
            );
        }
        let (progress, issues) = t.check_xml(&e.name, &script);
        assert!(issues.is_empty(), "{}: {issues:?}", e.name);
        let mut translated = script.clone();
        assert_eq!(
            t.apply_xml(&e.name, &mut translated),
            (progress, Vec::new())
        );
        assert_eq!(
            progress,
            Progress {
                total: entries.len(),
                translated: entries.len()
            }
        );
        let back = XmlScript::parse(&translated.to_bytes()).unwrap();
        assert_eq!(back, translated, "{}", e.name);
        let after = text::analyze_xml(&back);
        assert_eq!(after.len(), entries.len());
        for (a, b) in after.iter().zip(&entries) {
            assert_eq!((a.index, a.role), (b.index, b.role));
            assert!(a.text.starts_with(&format!("<{}> & ", b.index)), "{a:?}");
        }
    }
    assert_eq!(with_text, 150);
    assert_eq!(
        roles,
        BTreeMap::from([(Role::Dialogue, 11_592), (Role::Choice, 335)])
    );
    assert_eq!(
        placeholders,
        BTreeMap::from([("*0".to_owned(), 10), ("*1".to_owned(), 356)])
    );
}

#[test]
fn summer_radish_profiles_read_and_rebuild() {
    use overflow_mainsystem::ini::{self, Profile, WorkFile};
    let Some(path) = pack_path("INI") else {
        eprintln!("SUMMER_RADISH_GAME_DIR not set, skipping");
        return;
    };
    let mut pack = Pack::open(&path).unwrap();
    let mut profiles = BTreeMap::new();
    for e in pack.entries().to_vec() {
        let data = pack.read(&e).unwrap();
        let profile = Profile::parse(&data);
        assert_eq!(profile.to_bytes(), data, "{}", e.name);
        assert_eq!(profile.odd_lines(), 0, "{}", e.name);
        profiles.insert(e.name.clone(), profile);
    }
    let int = |file: &str, section: &str, key: &str| profiles[file].int(section, key, -1);
    let get = |file: &str, section: &str, key: &str| profiles[file].get(section, key).unwrap();
    assert_eq!(
        get("CONFIG.INI", "System", "ProfileName"),
        "SAVE\\SMRADISH.INI"
    );
    assert_eq!(get("CONFIG.INI", "Player", "PlayerName00"), "E99693");
    assert_eq!(int("CGMODE.INI", "TOTAL", "CGMAX"), 31);
    assert_eq!(int("REPLAYMODE.INI", "TOTAL", "REPLAYMAX"), 19);
    assert_eq!(int("SOUNDMODE.INI", "TOTAL", "SOUNDMAX"), 14);
    assert_eq!(int("EASYTITLE.INI", "TOTAL", "TITLEMAX"), 2);
    assert_eq!(get("GRAPHIC.INI", "Charactor", "Position"), "0,-200,200");
    assert_eq!(
        get("MESSAGE.INI", "Message", "Texture"),
        "GRAPHIC/FRAME/MESSFRAME.TEXB"
    );

    let root = path.parent().unwrap().parent().unwrap();
    let engine = fs::read(root.join("ENGINE.INI")).unwrap();
    let work = WorkFile::parse(&engine).unwrap();
    assert!(work.compressed);
    assert_eq!(work.data.len(), 1572);
    assert_eq!(work.to_bytes(), engine);
    let mut changed = work.clone();
    changed.data.extend_from_slice(&[0x23, 0, 10, 0]);
    assert_eq!(
        WorkFile::parse(&changed.to_bytes()).unwrap().data,
        changed.data
    );
    let engine = ini::read_profile(&engine).unwrap();
    assert_eq!(engine.odd_lines(), 0);
    assert_eq!(engine.int("Window", "Width", 0), 800);
    assert_eq!(
        engine.get("SaveFile", "LocalData"),
        Some("SAVE\\LOCAL%04d.DAT")
    );
    assert_eq!(engine.get("PackFile", "File004"), Some("INI"));
    assert_eq!(
        engine.get("ExtendModule", "Module009"),
        Some("EasyOmakeMode.sdll")
    );

    // Written by the engine: its own writer gives the same bytes back.
    if let Ok(data) = fs::read(root.join("SAVE").join("SMRADISH.INI")) {
        let profile = Profile::parse(&data);
        assert_eq!(profile.to_engine_bytes(), data);
        assert_eq!(profile.to_bytes(), data);
    }
}

#[test]
fn summer_radish_saves_parse_and_rebuild() {
    use overflow_mainsystem::xml_save::{GlobalData, LocalData, Record, Value};
    let Some(path) = pack_path("SCRIPT") else {
        eprintln!("SUMMER_RADISH_GAME_DIR not set, skipping");
        return;
    };
    let save = path.parent().unwrap().parent().unwrap().join("SAVE");
    let Ok(dir) = fs::read_dir(&save) else {
        eprintln!("no SAVE folder, skipping");
        return;
    };
    let mut pack = Pack::open(&path).unwrap();
    // Per file (upper case, as the file system matches names): resource
    // count and GSCRIPT flag numbers.
    let mut resources = BTreeMap::new();
    let mut gscripts: BTreeMap<String, BTreeSet<u16>> = BTreeMap::new();
    let mut versions = BTreeMap::new();
    for e in pack.entries().to_vec() {
        let data = String::from_utf8(pack.read(&e).unwrap()).unwrap();
        let stem = e.name.to_uppercase().trim_end_matches(".XML").to_string();
        versions.insert(stem.clone(), e.reserved);
        resources.insert(stem.clone(), data.matches("<RESOURCE no=").count());
        let flags = gscripts.entry(stem).or_default();
        for part in data.split("<CREATE type=\"GSCRIPT\">").skip(1) {
            flags.insert(part.split('<').next().unwrap().parse().unwrap());
        }
    }
    let (mut globals, mut locals) = (0, 0);
    for entry in dir {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().to_uppercase();
        let data = fs::read(&path).unwrap();
        if name == "GLOBAL.DAT" {
            let g = GlobalData::parse(&data).unwrap();
            assert_eq!(g.to_bytes(), data);
            assert!(g.global("PlayerName00").and_then(Value::as_str).is_some());
            let mut names: Vec<_> = g
                .globals
                .iter()
                .map(|(n, _)| n.encode_utf16().collect::<Vec<_>>())
                .collect();
            let sorted = {
                let mut s = names.clone();
                s.sort();
                s
            };
            assert_eq!(names, sorted, "globals are in name order");
            names.clear();
            for t in &g.tables {
                let (file, version) = t.file_and_version().unwrap();
                assert_eq!(version, versions[&file.to_uppercase()], "{file}");
                let known = &gscripts[&file.to_uppercase()];
                assert!(t.flags.iter().all(|(n, _)| known.contains(n)), "{file}");
                assert!(t.flags.windows(2).all(|w| w[0].0 < w[1].0));
            }
            globals += 1;
        } else if name.starts_with("LOCAL") && name.ends_with(".DAT") {
            let l = LocalData::parse(&data).unwrap();
            assert_eq!(l.to_bytes(), data, "{name}");
            assert!(matches!(l.records.first(), Some(Record::Checkpoint { .. })));
            let mut file = String::new();
            for r in &l.records {
                match r {
                    Record::Checkpoint { place, .. } | Record::Call(place) => {
                        assert!(
                            resources.contains_key(&place.file.to_uppercase()),
                            "{}",
                            place.file
                        );
                        file = place.file.to_uppercase();
                        assert_eq!(place.version, versions[&file], "{file}");
                    }
                    Record::Resource(n) => assert!(usize::from(*n) < resources[&file]),
                    Record::Other(k) => panic!("unknown kind {k:#x} in {name}"),
                    _ => {}
                }
            }
            let (_, locals_now) = l.last_checkpoint().unwrap();
            assert!(locals_now.contains_key("PlayerName00"));
            locals += 1;
        }
    }
    assert_eq!(globals, 1);
    assert!(locals > 0);
}

/// The dialogs the game uses: `ENGINE.INI` loads neither
/// `EasySaveLoad.sdll` nor `EasyConfig.sdll` (`SummerRadish.sdll` and
/// `Config.sdll` show Windows dialogs instead), and every slot title in
/// `SMRADISH.INI` belongs to a `LOCALnnnn.DAT` whose checkpoints hold
/// the progress text that ends the title.
#[test]
fn summer_radish_save_dialog_titles_match_the_saves() {
    use overflow_mainsystem::ini::{self, Profile};
    use overflow_mainsystem::xml_save::{LocalData, slots};
    let Some(dir) = std::env::var_os("SUMMER_RADISH_GAME_DIR") else {
        return;
    };
    let root = PathBuf::from(dir);
    let engine = ini::read_profile(&fs::read(root.join("ENGINE.INI")).unwrap()).unwrap();
    let modules: Vec<&str> = (0..)
        .map_while(|n| engine.get("ExtendModule", &format!("Module{n:03}")))
        .collect();
    assert_eq!(modules.len(), 10);
    assert!(modules.contains(&"EasySelect.sdll") && modules.contains(&"PopupMenu.sdll"));
    assert!(!modules.contains(&"EasySaveLoad.sdll") && !modules.contains(&"EasyConfig.sdll"));
    assert_eq!(engine.get("SaveFile", "INI"), None, "no EasySaveLoad INI");
    assert_eq!(engine.get("ShortCut", "Use"), Some("AC"), "Ctrl menu (200)");

    let save = root.join("SAVE");
    let Ok(data) = fs::read(save.join("SMRADISH.INI")) else {
        return;
    };
    let profile = Profile::parse(&data);
    let mut titles = 0;
    for slot in (0..slots::SLOTS + 10).chain([slots::QUICK]) {
        let Some(title) = profile.get("SaveData", &format!("Title{slot:03}")) else {
            continue;
        };
        assert!(
            profile
                .get("SaveData", &format!("Comment{slot:03}"))
                .is_some()
        );
        let local = fs::read(save.join(format!("LOCAL{slot:04}.DAT")))
            .unwrap_or_else(|_| panic!("slot {slot} has a title but no file"));
        let local = LocalData::parse(&local).unwrap();
        let (_, locals) = local.last_checkpoint().unwrap();
        let text = locals.get(slots::PROGRESS).and_then(|v| v.as_str());
        let end = if slot == slots::QUICK {
            slots::QUICK_PROGRESS
        } else {
            slots::progress(text)
        };
        let (date, rest) = title.split_once('\u{3000}').unwrap();
        assert_eq!(rest, end, "slot {slot}");
        // Same layout as the engine's format, checked on a fixed date.
        assert_eq!(
            date.chars().count(),
            slots::title(2026, 1, 1, 4, 0, 0, "").chars().count() - 1,
            "{title}"
        );
        titles += 1;
    }
    assert!(titles > 0);
}

/// `summer_op.mpg`, the movie `PLAYMOVIE` plays from the game folder: a
/// plain MPEG-1 program stream that the `mpeg1` crate reads. Only the
/// headers are checked here; `mpeg1`'s reference test compares every
/// frame and sample with another decoder.
#[test]
fn summer_radish_opening_movie_reads() {
    let Some(dir) = std::env::var_os("SUMMER_RADISH_GAME_DIR") else {
        return;
    };
    let data = fs::read(PathBuf::from(dir).join("summer_op.mpg")).unwrap();
    let streams = mpeg1::ps::elementary_streams(&data).unwrap();
    // Padding packets (0xBE) are left out.
    assert_eq!(streams.keys().copied().collect::<Vec<_>>(), [0xC0, 0xE0]);

    let v = mpeg1::video::summary(&streams[&0xE0]);
    let seq = v.sequence.as_ref().unwrap();
    assert_eq!((seq.width, seq.height, seq.frame_rate_code), (640, 480, 4));
    assert_eq!(v.pictures.len(), 3721);
    assert_eq!(v.gops, 219);
    assert_eq!(v.count(mpeg1::PictureType::I), 219);

    let audio = &streams[&0xC0];
    let h = mpeg1::AudioHeader::parse(audio[..4].try_into().unwrap()).unwrap();
    assert_eq!((h.layer, h.sample_rate, h.bit_rate), (2, 44_100, 192_000));
    assert_eq!(h.channels(), 2);
}

/// What the scripts and the INIs ask for, against what the packs hold
/// (FORMATS.md, "Asset census"). Every voice of a `MESSAGE`, every
/// `GRAPHIC/` path of an INI, every picture of the CG mode, every track of
/// the sound and replay modes and every replay script is a member; the
/// members nothing names are counted.
#[test]
fn summer_radish_asset_census() {
    use overflow_mainsystem::ini::Profile;
    use overflow_mainsystem::xml_script::{
        BYTE_PICTURES, MAPS, Node, ResourceView, picture_suffix,
    };
    let (Some(script_path), Some(ini_path)) = (pack_path("SCRIPT"), pack_path("INI")) else {
        eprintln!("SUMMER_RADISH_GAME_DIR not set, skipping");
        return;
    };
    let graphics = member_names(pack_path("GRAPHIC").unwrap());
    let sounds = member_names(pack_path("SOUND").unwrap());
    let voices = member_names(pack_path("VOICE").unwrap());
    let script_names = member_names(script_path.clone());
    let scripts = summer_radish_scripts(script_path);
    let mut pack = Pack::open(&ini_path).unwrap();
    let inis: BTreeMap<String, Profile> = pack
        .entries()
        .to_vec()
        .into_iter()
        .map(|e| {
            (
                e.name.to_uppercase(),
                Profile::parse(&pack.read(&e).unwrap()),
            )
        })
        .collect();

    // Upper-cased members asked for, per pack.
    let (mut graphic, mut sound, mut voice) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    // Names asked for that no member has, by who asks.
    let mut missing: BTreeMap<String, usize> = BTreeMap::new();
    let mut need = |set: &mut BTreeSet<String>,
                    have: &std::collections::HashSet<String>,
                    name: String,
                    who: &str| {
        let name = name.to_uppercase();
        if !have.contains(&name) {
            *missing.entry(who.to_owned()).or_default() += 1;
        }
        set.insert(name);
    };

    // Scripts.
    let (mut messages, mut takes) = (0, 0);
    for (file, script) in &scripts {
        for n in script.walk() {
            if let Some(ResourceView::Message(m)) = n.resource_view() {
                messages += 1;
                for v in [m.voice, m.renamed_voice].into_iter().flatten() {
                    if !v.is_empty() {
                        need(&mut voice, &voices, format!("{v}.OGG"), file);
                        takes += 1;
                    }
                }
            }
            if let Node::Function { name, args } = n
                && let Some(member) = sound_member(name, args)
            {
                need(&mut sound, &sounds, member, file);
            }
        }
    }
    let mut computed = BTreeSet::new();
    for call in picture_calls(&scripts) {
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
        let (folder, base) = stem
            .rsplit_once('/')
            .map_or(("", stem.as_str()), |(d, b)| (d, b));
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
    // `SummerRadish.sdll`.
    for m in &MAPS {
        for path in [m.picture, m.click_map, m.chips] {
            need(&mut graphic, &graphics, path.into(), "SummerRadish.sdll");
        }
    }
    // The uniform screen of `UNISELECT` names its pictures in code.
    let uniform = [
        "UNIFORM/UNICHOICE.CGD",
        "UNIFORM/UNICHOICE.CMAP",
        "UNIFORM/UNICHOICE.TEXB",
        "UNIFORM/KAKUNIN.CMAP",
        "UNIFORM/KAKUNIN.TEXB",
        "UNIFORM/KAKUNIN_A.CGD",
        "UNIFORM/KAKUNIN_B.CGD",
        "UNIFORM/KAKUNIN_C.CGD",
    ];
    for path in BYTE_PICTURES
        .iter()
        .chain(&["MAP/FACE.TEXB"])
        .chain(&uniform)
    {
        need(&mut graphic, &graphics, (*path).into(), "SummerRadish.sdll");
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
    // CG mode: each value of MODEnnn, with and without `_H` when
    // FIXFLAGnnn names a variable.
    let cg = &inis["CGMODE.INI"];
    let mut cg_pictures = BTreeSet::new();
    for g in 0..cg.int("TOTAL", "CGMAX", 0) {
        let section = format!("GRAPHIC{g:03}");
        for i in 0..cg.int(&section, "COUNT", 0) {
            let base = cg.get(&section, &format!("CG{i:03}")).unwrap();
            let modes: Vec<i32> = cg
                .get(&section, &format!("MODE{i:03}"))
                .map_or(vec![0], |m| {
                    m.split(',').map(|v| v.trim().parse().unwrap()).collect()
                });
            let hair: &[i32] = match cg.get(&section, &format!("FIXFLAG{i:03}")) {
                Some(_) => &[0, 0x1_0000],
                None => &[0],
            };
            for m in &modes {
                for h in hair {
                    let member = format!("{base}{}.CGD", picture_suffix(m | h));
                    need(&mut graphic, &graphics, member.clone(), "CGMODE.INI");
                    cg_pictures.insert(member);
                }
            }
        }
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

    let unused = |have: &std::collections::HashSet<String>, used: &BTreeSet<String>| {
        let mut u: Vec<String> = have
            .iter()
            .filter(|m| !used.contains(*m))
            .cloned()
            .collect();
        u.sort();
        u
    };
    assert_eq!((messages, takes), (11_592, 5_319));
    assert_eq!(
        (ini_paths, cg_pictures.len(), tracks.len(), replays),
        (18, 121, 15, 19)
    );
    // Only voices are missing: 93 takes of six scripts have no file in
    // `VOICE.cmp`.
    assert_eq!(
        missing,
        BTreeMap::from([
            ("jishitsu2.XML".to_owned(), 15),
            ("lastday2.XML".to_owned(), 5),
            ("morning2.XML".to_owned(), 1),
            ("natuhi.XML".to_owned(), 33),
            ("natuhi2.XML".to_owned(), 38),
            ("yhk_evt5.XML".to_owned(), 1),
        ])
    );

    // Members nothing names.
    assert_eq!(
        unused(&graphics, &graphic),
        [
            "BG001_1.BGD",
            "BG001_2.BGD",
            "BG008_0.BGD",
            "BG008_1.BGD",
            "BG008_2.BGD",
            "EV_KG4D.CGD",
            "EV_KG4D_H.CGD",
            "ST_WKB1B.CHR",
            "ST_WKB1C.CHR",
            "ST_WKB1D.CHR",
            "ST_WKB2B.CHR",
            "ST_WKB2C.CHR",
            "ST_WKB2D.CHR",
            "ST_WKB3B.CHR",
            "ST_WKB3C.CHR",
            "ST_WKB3D.CHR",
            "ST_WKB5B.CHR",
            "ST_WKB5C.CHR",
            "ST_WKB5D.CHR",
            "人物相関図.CGD",
            "茶.BGD",
        ]
    );
    assert_eq!(
        unused(&sounds, &sound),
        [
            "001B.OGG",
            "0100.OGG",
            "169.OGG",
            "170.OGG",
            "171.OGG",
            "172.OGG",
            "173.OGG",
            "60.OGG",
            "LOGO_0016.OGG",
            "LOGO_0020.OGG",
            "SYSTEMMSG_0000.OGG",
            "SYSTEMMSG_0004.OGG",
            "SYSTEMMSG_0008.OGG",
            "SYSTEMMSG_0012.OGG",
            "SYSTEMMSG_0016.OGG",
            "SYSTEMMSG_0020.OGG",
            "SYSTEMMSG_0024.OGG",
        ]
    );
    // Voices by the scene, the part of the name before the first `_`: the
    // warning and system messages and the logo calls are never played.
    let mut by_scene: BTreeMap<String, usize> = BTreeMap::new();
    for v in unused(&voices, &voice) {
        let scene = v.split_once('_').map_or(v.as_str(), |(s, _)| s).to_owned();
        *by_scene.entry(scene).or_default() += 1;
    }
    let by_scene: Vec<(&str, usize)> = by_scene.iter().map(|(k, v)| (k.as_str(), *v)).collect();
    assert_eq!(
        by_scene,
        [
            ("JISHITSU", 1),
            ("JISHUTSU2", 16),
            ("LASTDAY", 10),
            ("LOGO", 9),
            ("MORNING", 7),
            ("NATUHI", 1),
            ("PRORO2", 12),
            ("RINARIO", 1),
            ("SYSTEMMSG", 7),
            ("TOMARU", 2),
            ("WARNING", 25),
            ("YOHKO3", 1),
        ]
    );
}
