//! Checks against a real game install.
//!
//! Set `FVP_GAME_DIR` to the 星空のメモリア HD folder (the one with
//! `HoshiMemo_HD.exe` and the `.bin` packs). Without it these tests are
//! skipped, so CI never needs copyrighted data.

use std::fs::File;
use std::io::{self, BufReader, Read, Write};
use std::path::PathBuf;

use favorite_fvp::pack::{ENTRY_SIZE, HEADER_SIZE};
use favorite_fvp::{Damage, Format, Kind, NewMember, Pack, PackWriter, Picture, nvsg};

fn game_file(name: &str) -> Option<PathBuf> {
    let dir = std::env::var_os("FVP_GAME_DIR")?;
    Some(PathBuf::from(dir).join(name))
}

/// `(pack, members, first member, kind of every member)` for the shipped
/// install.
const PACKS: &[(&str, usize, &str, Kind)] = &[
    ("bgm.bin", 47, "01", Kind::Ogg),
    ("bgm2.bin", 44, "02", Kind::Ogg),
    ("graph_bg.bin", 480, "BG001_000", Kind::Nvsg),
    ("graph_vis.bin", 326, "ASUHO_e01a", Kind::Nvsg),
    ("graph_vis1.bin", 332, "ASUHO_h01a", Kind::Nvsg),
    ("graph_vis2.bin", 80, "VIS_CUT_e01a", Kind::Nvsg),
    ("se.bin", 222, "001", Kind::Wav),
    ("se_env.bin", 64, "001", Kind::Wav),
    ("se_sys.bin", 13, "001", Kind::Wav),
    ("voice.bin", 28458, "0000010", Kind::Ogg),
    ("voice2.bin", 24, "0001000", Kind::Ogg),
    (
        "graph_bs/graph_bs.bin",
        608,
        "CHR_かーくん_基_乗り",
        Kind::Nvsg,
    ),
];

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

#[test]
fn every_member_reads_and_every_pack_rebuilds_byte_for_byte() {
    for &(name, count, first, kind) in PACKS {
        let Some(path) = game_file(name) else { return };
        let mut pack = Pack::open(&path).unwrap();
        let entries = pack.entries().to_vec();
        assert_eq!(entries.len(), count, "{name}");
        assert_eq!(entries[0].name, first, "{name}");

        // The data tiles the file right after the names, in table order.
        let mut next = entries[0].offset;
        for entry in &entries {
            assert_eq!(entry.offset, next, "{name}: {}", entry.name);
            next += entry.size;
            let head = pack.read_prefix(entry, 4).unwrap();
            assert_eq!(Kind::detect(&head), Some(kind), "{name}: {}", entry.name);
        }
        assert_eq!(next, std::fs::metadata(&path).unwrap().len(), "{name}");

        let members: Vec<NewMember> = entries
            .iter()
            .map(|e| NewMember {
                name: e.name.clone(),
                size: e.size,
            })
            .collect();
        let compare = Compare {
            original: BufReader::new(File::open(&path).unwrap()),
            position: 0,
        };
        let mut writer = PackWriter::with_name_order(compare, members, &pack.name_order()).unwrap();
        for entry in &entries {
            writer.write_member(&pack.read(entry).unwrap()).unwrap();
        }
        let compare = writer.finish().unwrap();
        assert_eq!(compare.position, next, "{name}");
        assert!(entries[0].offset >= HEADER_SIZE + count as u64 * ENTRY_SIZE);
    }
}

/// Every NVSG picture of the install: in the packs and loose in `graph\`
/// and `graph_bs\`, as `(where, bytes)`.
fn every_picture(mut visit: impl FnMut(&str, &[u8])) -> bool {
    let Some(dir) = std::env::var_os("FVP_GAME_DIR").map(PathBuf::from) else {
        return false;
    };
    for &(name, _, _, kind) in PACKS {
        if kind != Kind::Nvsg {
            continue;
        }
        let mut pack = Pack::open(dir.join(name)).unwrap();
        for entry in pack.entries().to_vec() {
            visit(
                &format!("{name}:{}", entry.name),
                &pack.read(&entry).unwrap(),
            );
        }
    }
    for folder in ["graph", "graph_bs"] {
        for item in std::fs::read_dir(dir.join(folder)).unwrap() {
            let path = item.unwrap().path();
            let data = std::fs::read(&path).unwrap();
            if nvsg::is_nvsg(&data) {
                visit(&path.display().to_string(), &data);
            }
        }
    }
    true
}

#[test]
fn every_picture_decodes_and_encodes_back() {
    let mut formats = std::collections::BTreeMap::new();
    let mut same_bytes = 0;
    let mut encoded_once = std::collections::HashSet::new();
    let mut damaged = Vec::new();
    let found = every_picture(|name, data| {
        let (picture, damage) =
            nvsg::decode_lenient(data).unwrap_or_else(|e| panic!("{name}: {e}"));
        if let Some(damage) = damage {
            damaged.push((name.to_owned(), damage));
        }
        let h = picture.header;
        assert_eq!(
            (h.version, h.unknown1, h.unknown2, h.unknown3, h.unknown4),
            (256, 0, 0, 0, 0),
            "{name}"
        );
        assert_eq!(h.image_count > 0, h.format == Format::Frames, "{name}");
        if h.format == Format::Mask {
            assert!(picture.pixels.iter().all(|&b| b <= 1), "{name}");
        }
        *formats.entry(h.format.code()).or_insert(0) += 1;
        // Compressing at the best level takes seconds for a background:
        // encode back only the first picture of each format in each place.
        let place = name.rsplit_once([':', '\\', '/']).map_or(name, |(p, _)| p);
        if !encoded_once.insert((place.to_owned(), h.format.code())) {
            return;
        }
        let encoded = nvsg::encode(&picture).unwrap();
        assert_eq!(encoded[..44], data[..44], "{name}");
        same_bytes += usize::from(encoded == data);
        let png = picture.to_png_pixels();
        assert_eq!(nvsg::decode(&encoded).unwrap(), picture, "{name}");
        assert_eq!(Picture::from_png_pixels(h, png).unwrap(), picture, "{name}");
    });
    if !found {
        return;
    }
    eprintln!(
        "{formats:?}; {same_bytes} of {} encoded back to the same bytes",
        encoded_once.len()
    );
    // Two backgrounds are damaged in the shipped pack.
    assert_eq!(
        damaged,
        [
            (
                "graph_bg.bin:BG019_000b".to_owned(),
                Damage::Checksum {
                    stored: 0xbd57_579d,
                    actual: 0x45b2_574f
                }
            ),
            ("graph_bg.bin:BG020_010b".to_owned(), Damage::Missing(39)),
        ]
    );
    // 3 494 pictures: the 608 of graph_bs.bin are also loose in graph_bs\.
    let expected = [(0, 1345), (1, 1480), (2, 608), (3, 49), (4, 12)];
    assert_eq!(formats.into_iter().collect::<Vec<_>>(), expected);
}

#[test]
fn script_parses_rebuilds_and_relocates() {
    use favorite_fvp::hcb::{OP_INITSTACK, OP_PUSHINT32, OP_PUSHSTRING};
    use favorite_fvp::{Hcb, Operand, Sysdesc};

    let Some(path) = game_file("Hoshimemo_HD.hcb") else {
        eprintln!("FVP_GAME_DIR not set, skipping");
        return;
    };
    let data = std::fs::read(path).unwrap();
    let hcb = Hcb::parse(&data).unwrap();
    let count = |op: u8| hcb.instrs.iter().filter(|i| i.opcode == op).count();
    assert_eq!(hcb.instrs.len(), 1_411_432);
    assert_eq!(count(OP_PUSHSTRING), 115_344);
    assert_eq!(count(OP_INITSTACK), 4_983);
    assert!(hcb.instrs.iter().all(|i| i.name().is_some()), "raw bytes");
    assert_eq!(hcb.code_end(), 0x8adc73);
    let s = Sysdesc::parse(&hcb.sysdesc).unwrap();
    assert_eq!(s.entry_point, 0x368fb);
    assert_eq!(
        (s.non_volatile_globals, s.volatile_globals, s.game_mode),
        (1613, 1456, 14)
    );
    assert_eq!(s.syscalls.len(), 148);
    assert!(s.custom_syscalls.is_empty() && s.trailing == 0);
    let pointers = hcb.function_pointers().unwrap();
    assert_eq!(pointers.len(), 103);

    // Every jump lands on an instruction, every pointer on a function.
    let starts = |a: u32| hcb.index_at(a);
    for i in &hcb.instrs {
        if let Some(t) = i.jump_target() {
            assert!(starts(t).is_some(), "jump at {:#x}", i.addr);
        }
    }
    for &p in &pointers {
        let Operand::I32(t) = hcb.instrs[p].operand else {
            panic!()
        };
        assert_eq!(hcb.instrs[starts(t as u32).unwrap()].opcode, OP_INITSTACK);
    }

    let (bytes, reloc) = hcb.to_bytes().unwrap();
    assert!(!reloc.moved);
    assert!(
        bytes == data,
        "unchanged script did not rebuild byte for byte"
    );

    // Grow every 500th string, rebuild, then shrink them back: the second
    // rebuild must give the original file.
    let mut grown = hcb.clone();
    let strings: Vec<usize> = (0..grown.instrs.len())
        .filter(|&i| grown.instrs[i].opcode == OP_PUSHSTRING)
        .step_by(500)
        .collect();
    for &i in &strings {
        if let Operand::String(s) = &mut grown.instrs[i].operand
            && s.len() < 250
        {
            s.splice(0..0, *b"ABC");
        }
    }
    let (moved, reloc) = grown.to_bytes().unwrap();
    assert!(reloc.moved && reloc.entry_point);
    assert_eq!((reloc.jumps, reloc.function_pointers), (282_885, 103));
    let mut back = Hcb::parse(&moved).unwrap();
    assert_eq!(back.instrs.len(), hcb.instrs.len());
    // Integers that equal a function's address by chance are not touched.
    for (a, b) in hcb.instrs.iter().zip(&back.instrs) {
        if a.opcode == OP_PUSHINT32 && !pointers.contains(&hcb.index_at(a.addr).unwrap()) {
            assert_eq!(a.operand, b.operand, "pushint at {:#x}", a.addr);
        }
    }
    for &i in &strings {
        back.instrs[i].operand = hcb.instrs[i].operand.clone();
    }
    let (restored, reloc) = back.to_bytes().unwrap();
    assert!(reloc.moved);
    assert!(
        restored == data,
        "grow and shrink did not give the original"
    );
}

#[test]
fn script_text_exports_and_applies() {
    use favorite_fvp::Hcb;
    use favorite_fvp::text::{self, CharMap, Translation};

    let Some(path) = game_file("Hoshimemo_HD.hcb") else {
        eprintln!("FVP_GAME_DIR not set, skipping");
        return;
    };
    let data = std::fs::read(path).unwrap();
    let hcb = Hcb::parse(&data).unwrap();
    let entries = text::entries(&hcb);
    assert_eq!(entries.len(), 115_344);
    assert_eq!(entries.iter().filter(|e| e.text.is_empty()).count(), 105);
    // Most lines are pushed twice: as written, then wrapped shorter for
    // another function.
    let shown_by = |f: &str| {
        entries
            .iter()
            .filter(|e| e.consumer.as_deref() == Some(f))
            .count()
    };
    assert_eq!(
        (
            shown_by("call FUNCTION_4339"),
            shown_by("call FUNCTION_4341")
        ),
        (55_208, 55_199)
    );
    assert_eq!(entries[20_000].text, "Say cheese!");

    let mut catalog = text::export("Hoshimemo_HD.hcb", &hcb, "es", None);
    assert_eq!(catalog.messages.len(), 115_239);
    assert_eq!(
        catalog.messages[0].context.as_deref(),
        Some("hoshimemo_hd:0")
    );

    // A catalog with every text copied unchanged rebuilds the same file.
    for m in &mut catalog.messages {
        m.string.clone_from(&m.id);
    }
    let mut translation = Translation::new();
    assert!(translation.add_catalog("hd.po", &catalog).is_empty());
    let (same, progress, issues) = translation.apply("Hoshimemo_HD.hcb", &hcb, None, false);
    assert!(issues.is_empty());
    assert_eq!(progress.translated, 115_239);
    assert!(same.to_bytes().unwrap().0 == data);

    // Accents through a character map come back in a new export.
    let map = CharMap::parse("á=ｱ\né=ｲ\n").unwrap();
    let index = catalog
        .messages
        .iter()
        .position(|m| m.id == "Say cheese!")
        .unwrap();
    for m in &mut catalog.messages {
        m.string.clear();
    }
    catalog.messages[index].string = "Di patata, José, ya está!".into();
    let mut translation = Translation::new();
    translation.add_catalog("hd.po", &catalog);
    let (out, progress, issues) = translation.apply("Hoshimemo_HD.hcb", &hcb, Some(&map), false);
    assert!(issues.is_empty(), "{issues:?}");
    assert_eq!((progress.translated, progress.replaced), (1, 1));
    let (bytes, reloc) = out.to_bytes().unwrap();
    assert!(reloc.moved);
    let back = Hcb::parse(&bytes).unwrap();
    let again = text::export("Hoshimemo_HD.hcb", &back, "es", Some(&map));
    assert_eq!(again.messages[index].id, "Di patata, José, ya está!");
    assert_eq!(
        text::entries(&back)[20_000].text,
        "Di patata, Josｲ, ya estｱ!"
    );
}

#[test]
fn font_patch_on_the_shipped_font() {
    use favorite_fvp::font;
    use favorite_fvp::text::CharMap;

    let Some(path) = game_file("fontfix/mplus-1c-regular.ttf") else {
        eprintln!("FVP_GAME_DIR not set, skipping");
        return;
    };
    let data = std::fs::read(path).unwrap();
    let map = CharMap::parse("á=ｱ\né=ｲ\nñ=ｳ\n¿=ｴ\n¡=ｵ\n").unwrap();
    let (out, changes) = font::patch(&data, &map, Some("M+ 1c ES")).unwrap();
    assert_eq!(changes.len(), 5);
    // Patching again maps the same glyphs: the replacements were added to
    // the subtables the lookup reads.
    let (_, again) = font::patch(&out, &map, None).unwrap();
    assert_eq!(again, changes);
}
