//! Checks against a real サマー・ラディッシュ・バケーション！！ Ver1.1 install.
//!
//! Set `SUMMER_RADISH_GAME_DIR` to the folder that contains `PACK\`. Without
//! it these tests are skipped, so CI never needs copyrighted data.

use std::collections::BTreeMap;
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
        let size = pack::write(&mut out, stub, &members).unwrap();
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
