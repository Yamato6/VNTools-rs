//! Checks against a Pleasure Box install (engine build 201).
//!
//! Set `PBOX_GAME_DIR` to the folder that contains `pack\`. Without it these
//! tests are skipped, so CI never needs copyrighted data.

use std::path::PathBuf;

use overflow_adv2::Pack;
use overflow_adv2::pack::Layout;

fn pack_path(name: &str) -> Option<PathBuf> {
    let dir = std::env::var_os("PBOX_GAME_DIR")?;
    Some(PathBuf::from(dir).join("pack").join(name))
}

/// Expected entry counts for Pleasure Box.
const PLEASURE_BOX: &[(&str, usize)] = &[
    ("script.dat", 81),
    ("sound.dat", 134),
    ("graphic.dat", 1604),
    ("voice.dat", 5926),
];

#[test]
fn pbox_packs_open_and_every_member_reads() {
    for &(name, count) in PLEASURE_BOX {
        let Some(path) = pack_path(name) else {
            eprintln!("PBOX_GAME_DIR not set, skipping {name}");
            return;
        };
        let mut pack = Pack::open(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(pack.layout(), Layout::Adv201, "{name}");
        assert_eq!(pack.trailer().unknown, None, "{name}");
        assert_eq!(pack.entries().len(), count, "{name} entry count");

        // Members are stored back to back from offset 0 up to the index.
        let entries = pack.entries().to_vec();
        let mut expected_offset = 0u64;
        for entry in &entries {
            assert_eq!(
                u64::from(entry.offset),
                expected_offset,
                "{name}: {}",
                entry.name
            );
            expected_offset += u64::from(entry.packed_size);
            // Header byte 3 bit 1 makes the engine read a big-endian size
            // prefix and look for a patch in `SUB.DAT`; no shipped member
            // uses it.
            assert_eq!(entry.header[3] & 2, 0, "{name}: {}", entry.name);

            let data = pack
                .read(entry)
                .unwrap_or_else(|e| panic!("{name}: {}: {e}", entry.name));
            assert_eq!(data.len(), entry.size as usize, "{name}: {}", entry.name);
        }
        assert_eq!(expected_offset, pack.data_end(), "{name}: data end");
    }
}

#[test]
fn pbox_every_graphic_decodes() {
    use overflow_adv2::graphic::{self, GraphicKind};

    let Some(path) = pack_path("graphic.dat") else {
        eprintln!("PBOX_GAME_DIR not set, skipping");
        return;
    };
    let mut pack = Pack::open(&path).unwrap();
    let entries = pack.entries().to_vec();
    let mut pictures = 0usize;
    let mut animations = 0usize;
    let mut patches = 0usize;
    let mut bitmaps = 0usize;
    for entry in &entries {
        assert!(graphic::is_graphic(&entry.name), "{}", entry.name);
        let data = pack.read(entry).unwrap();
        let decoded =
            graphic::decode(&entry.name, &data).unwrap_or_else(|e| panic!("{}: {e}", entry.name));
        assert!(!decoded.is_empty(), "{}", entry.name);
        match graphic::kind(&entry.name, data.len()).unwrap() {
            GraphicKind::Anim => animations += 1,
            GraphicKind::Sanm => {
                // Mini game patches stay on the 800x600 screen.
                let picture = &decoded[0];
                let (x, y) = picture.position.unwrap();
                assert!(x + picture.image.width <= 800, "{}", entry.name);
                assert!(y + picture.image.height <= 600, "{}", entry.name);
                patches += 1;
            }
            GraphicKind::Bmp => {
                assert_eq!(
                    (decoded[0].image.width, decoded[0].image.height),
                    (800, 600)
                );
                bitmaps += 1;
            }
            _ => {}
        }
        pictures += decoded.len();
    }
    assert_eq!((patches, bitmaps), (41, 1));
    // The 284 animations hold 1143 frames between them.
    assert_eq!(animations, 284);
    assert_eq!(pictures, 1604 - 284 + 1143);
}

/// The wallpapers in `OMAKE\bmp`: `.LZ` files holding 24-bit BMPs.
#[test]
fn pbox_omake_wallpapers_unpack() {
    use overflow_adv2::{graphic, lzfile};

    let Some(dir) = std::env::var_os("PBOX_GAME_DIR") else {
        eprintln!("PBOX_GAME_DIR not set, skipping");
        return;
    };
    let dir = PathBuf::from(dir).join("OMAKE").join("bmp");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lz")))
        .collect();
    files.sort();
    assert_eq!(files.len(), 33);
    for path in &files {
        let data = std::fs::read(path).unwrap();
        let (header, file) =
            lzfile::read(&data).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert!(header.is_compressed(), "{}", path.display());
        assert_eq!(header.flags, [0, 0, 1, 0], "{}", path.display());
        // The stored data runs to the end of the file.
        assert_eq!(
            lzfile::HEADER_SIZE + header.packed_size as usize,
            data.len(),
            "{}",
            path.display()
        );
        // `PB01_800.LZ` holds `PB01_800.BMP`.
        let stem = path.file_stem().unwrap().to_string_lossy();
        assert_eq!(header.name, format!("{stem}.BMP"), "{}", path.display());
        let image = graphic::decode(&header.name, &file).unwrap()[0]
            .image
            .clone();
        let size = (image.width, image.height);
        assert!(
            [(800, 600), (1024, 768), (1280, 960)].contains(&size),
            "{}: {size:?}",
            path.display()
        );
    }
}

/// The Pure Mail Checker characters in `OMAKE\pmc`: every file reads, its
/// blocks follow the table back to back, and every line `pmchk.exe` uses
/// (0–46) has a text.
#[test]
fn pbox_mail_checker_characters_read() {
    use overflow_adv2::pmc::{self, Character, Event};

    let Some(dir) = std::env::var_os("PBOX_GAME_DIR") else {
        eprintln!("PBOX_GAME_DIR not set, skipping");
        return;
    };
    let dir = PathBuf::from(dir).join("OMAKE").join("pmc");
    let names = [
        "美紀",
        "綾華",
        "藍",
        "衣里",
        "悠美",
        "リン",
        "碧（調教済み）",
        "美紀(浴衣)",
        "碧様",
        "マヨ",
        "マヨ（地声）",
    ];
    for (n, name) in names.iter().enumerate() {
        let path = dir.join(format!("{:04}.pmc", n + 1));
        let data = std::fs::read(&path).unwrap();
        let unpacked = pmc::unpack(&data).unwrap();
        let ch = Character::parse(&unpacked).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert_eq!(ch.name, *name, "{}", path.display());
        assert_eq!(ch.lines.len(), 47, "{}", path.display());
        // Picture, mask, then each voice in table order, up to the end.
        let pixels = (pmc::PICTURE_WIDTH * pmc::PICTURE_HEIGHT) as usize;
        let mut end = pmc::HEADER_SIZE + pixels * 4;
        for (index, line) in ch.lines.iter().enumerate() {
            assert_eq!(line.index, index, "{}", path.display());
            assert!(!line.text.is_empty(), "{}: line {index}", path.display());
            assert!(
                !matches!(line.event(), Event::Unused(_)),
                "{}",
                path.display()
            );
            if let Some(voice) = &line.voice {
                assert_eq!(&voice[..4], b"RIFF", "{}: line {index}", path.display());
                assert_eq!(&voice[8..12], b"WAVE", "{}: line {index}", path.display());
                end += voice.len();
            }
        }
        assert_eq!(end, unpacked.len(), "{}", path.display());
        // The mask is 0 or 255 and leaves the corners out.
        let alpha: Vec<u8> = ch
            .picture
            .pixels
            .iter()
            .skip(3)
            .step_by(4)
            .copied()
            .collect();
        assert!(alpha.iter().all(|&a| a == 0 || a == 255));
        assert_eq!(alpha[0], 0, "{}", path.display());
    }
}

/// Every sound and voice member decodes: ADPCM (`.ADPS`, `.adp4`) with the
/// Pure Mail decoders, MIDI music (`.midd`) as Standard MIDI Files.
#[test]
fn pbox_every_sound_decodes() {
    use overflow_adv2::audio;

    let (Some(sound), Some(voice)) = (pack_path("sound.dat"), pack_path("voice.dat")) else {
        eprintln!("PBOX_GAME_DIR not set, skipping");
        return;
    };
    let mut music = 0usize;
    let mut midi = 0usize;
    let mut mono = 0usize;
    let mut empty = 0usize;
    for path in [sound, voice] {
        let mut pack = Pack::open(&path).unwrap();
        assert_eq!(pack.layout().sample_rate(), audio::SAMPLE_RATE_201);
        let entries = pack.entries().to_vec();
        for entry in &entries {
            let data = pack.read(entry).unwrap();
            let name = entry.name.to_ascii_lowercase();
            if name.ends_with(".adps") {
                let decoded =
                    audio::decode_adps(&data).unwrap_or_else(|e| panic!("{}: {e}", entry.name));
                assert!(
                    !decoded.intro.is_empty() || !decoded.looped.is_empty(),
                    "{}",
                    entry.name
                );
                music += 1;
            } else if name.ends_with(".midd") {
                audio::check_midd(&data).unwrap_or_else(|e| panic!("{}: {e}", entry.name));
                // Format 0, one track, 480 ticks per quarter note.
                assert_eq!(data[8..14], [0, 0, 0, 1, 1, 0xE0], "{}", entry.name);
                midi += 1;
            } else {
                assert!(name.ends_with(".adp4"), "{}", entry.name);
                let samples =
                    audio::decode_adp4(&data).unwrap_or_else(|e| panic!("{}: {e}", entry.name));
                // Silent stubs: just a length of 0.
                assert_eq!(samples.is_empty(), data.len() == 4, "{}", entry.name);
                empty += usize::from(samples.is_empty());
                mono += 1;
            }
        }
    }
    assert_eq!((music, midi, mono), (100, 34, 5926));
    // Voices shipped as 4-byte stubs (Pure Mail has 135 such stubs too).
    assert_eq!(empty, 143);
}

#[test]
fn pbox_every_script_disassembles() {
    use overflow_adv2::script::{self, Opcode, Operand};

    // Engine functions registered by pleasure.exe (calls to 0x403bf0 in
    // 0x430260).
    const SYS: &[u8] = &[
        0x01, 0x02, 0x03, 0x04, 0x05, 0x07, 0x08, 0x09, 0x0A, 0x10, 0x11, 0x12, 0x13, 0x14, 0x15,
        0x16, 0x17, 0x18, 0x19, 0x1A, 0x1B, 0x1C, 0x20, 0x21, 0x22, 0x23, 0x30, 0x31, 0x32, 0x33,
        0x34, 0x35, 0x36, 0x40, 0x41, 0x42, 0x45, 0x50, 0x51, 0x52, 0x53, 0x54, 0x55, 0x56, 0x57,
        0x58, 0x60, 0x61, 0x62, 0x63, 0x64, 0x65, 0x70, 0x73, 0x74, 0x75, 0x78, 0x79, 0x7A, 0x7B,
        0x7C, 0x7D, 0x80, 0x83, 0x84, 0x85, 0x88, 0x89, 0x90, 0x91, 0x92, 0x93, 0x94, 0x95, 0x96,
        0x97, 0x98, 0x99, 0x9A, 0x9B, 0x9C, 0x9D, 0x9E, 0x9F, 0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xB0,
        0xB1, 0xB2, 0xB3, 0xB4, 0xB5, 0xB6, 0xC0, 0xC1, 0xC2, 0xC3, 0xD0, 0xD1, 0xD2, 0xD3, 0xD4,
        0xD5, 0xD6, 0xD7, 0xD8, 0xE0, 0xE1, 0xE2, 0xE8, 0xE9, 0xEA, 0xEB, 0xEC, 0xED, 0xEE, 0xEF,
        0xF0, 0xF1, 0xF2, 0xF3, 0xF4,
    ];

    let Some(path) = pack_path("script.dat") else {
        eprintln!("PBOX_GAME_DIR not set, skipping");
        return;
    };
    let mut pack = Pack::open(&path).unwrap();
    let entries = pack.entries().to_vec();
    let mut instructions = 0usize;
    let mut exporters = Vec::new();
    for entry in &entries {
        let name = &entry.name;
        let data = pack.read(entry).unwrap();
        let s = script::Script::parse(&data).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(s.id.to_le_bytes(), entry.header[..2], "{name}: id");
        assert_eq!(s.version, 3, "{name}");
        for (pc, ins) in s.code.iter().enumerate() {
            let op = ins
                .op()
                .unwrap_or_else(|| panic!("{name}:{pc}: opcode {ins:?}"));
            match ins.operand() {
                Operand::Unknown { .. } => panic!("{name}:{pc}: mode {ins:?}"),
                Operand::Pool(n) | Operand::Expression(n) => {
                    assert!(usize::from(n) < s.pool.len(), "{name}:{pc}: pool {n}")
                }
                Operand::Pair(n, _) if op == Opcode::Sys => {
                    assert!(SYS.contains(&n), "{name}:{pc}: sys {n:#x}")
                }
                _ => {}
            }
            if let Some(target) = ins.jump_target(pc) {
                assert!(target <= s.code.len(), "{name}:{pc}: jump to {target}");
            }
        }
        for f in &s.functions {
            let begin = s.code[usize::from(f.start) - 1];
            assert_eq!(begin.op(), Some(Opcode::Begin), "{name}");
            assert_eq!(begin.operand(), Operand::High(f.index), "{name}");
            let end = s.code[usize::from(f.end) - 1];
            assert_eq!(end.op(), Some(Opcode::End), "{name}");
        }
        if !s.functions.is_empty() {
            exporters.push((name.to_ascii_lowercase(), s.functions.len()));
        }
        let listing = script::disassemble_in(&s, Layout::Adv201);
        // The message variants are named by the build 201 table, and its
        // 0x50 is the quiz, not Pure Mail's clock.
        assert!(!listing.contains(" clock, "), "{name}");
        instructions += s.code.len();
    }
    exporters.sort();
    let total: usize = exporters.iter().map(|e| e.1).sum();
    assert_eq!(total, 43, "{exporters:?}");
    assert_eq!(instructions, 179_142);
}

#[test]
fn pbox_text_exports_and_applies() {
    use std::collections::BTreeMap;

    use overflow_adv2::script::Script;
    use overflow_adv2::text::{self, Library, Role, Translation};

    let Some(path) = pack_path("script.dat") else {
        eprintln!("PBOX_GAME_DIR not set, skipping");
        return;
    };
    let mut pack = Pack::open(&path).unwrap();
    let entries = pack.entries().to_vec();
    let mut scripts: Vec<(String, Script)> = entries
        .iter()
        .map(|e| {
            (
                e.name.clone(),
                Script::parse(&pack.read(e).unwrap()).unwrap(),
            )
        })
        .collect();
    let library = Library::from_scripts_in(scripts.iter().map(|(_, s)| s), pack.layout());
    assert_eq!(library.layout(), Layout::Adv201);
    // The functions of pbox.obj and sub.obj that show a parameter as text.
    // There is no clock: 0x50 is the quiz in this build.
    use Role::*;
    assert_eq!(
        library.text_parameters(),
        [
            (20, 1, History),
            (54, 1, Label),
            (54, 2, Label),
            (54, 3, Label),
            (68, 2, Speaker),
            (68, 3, Speaker),
            (69, 1, Label),
            (85, 1, Label),
            (88, 0, Typing),
        ]
    );

    // Export, write and read back every catalog, and "translate" every
    // text by wrapping it, keeping its placeholders.
    let mut translation = Translation::new();
    let mut exported = 0usize;
    let mut roles = BTreeMap::<Role, usize>::new();
    for (name, script) in &scripts {
        for entry in text::analyze(script, &library) {
            for role in entry.roles {
                *roles.entry(role).or_default() += 1;
            }
        }
        let catalog = text::export(name, script, &library, "xx");
        let mut catalog = vntools_po::Catalog::parse(&catalog.write()).unwrap();
        for m in &mut catalog.messages {
            assert!(!m.id.is_empty(), "{name}");
            m.string = format!("<{}>", m.id);
        }
        exported += catalog.messages.len();
        assert!(translation.add_catalog(name, &catalog).is_empty(), "{name}");
    }
    // The 537 lines dropped with 0x0a are not among them.
    assert_eq!(exported, 20_781);
    assert_eq!(
        roles.into_iter().collect::<Vec<_>>(),
        [
            (Dialogue, 7_231),
            (Choice, 15),
            (Speaker, 6_692),
            (History, 258),
            (Date, 21),
            (Chapter, 254),
            (Label, 595),
            (Quiz, 4_580),
            (Typing, 1_135),
        ]
    );

    let mut applied = 0usize;
    for (name, script) in &mut scripts {
        let (progress, issues) = translation.apply(name, script, &library);
        assert!(issues.is_empty(), "{name}: {issues:?}");
        assert_eq!(progress.translated, progress.total, "{name}");
        applied += progress.translated;
    }
    assert_eq!(applied, exported);
}

/// The global save state in `SAVE\` (written by the game when it runs; an
/// install that was never started has none). Every file must read and write
/// back byte for byte, every record must name a script and a string entry
/// of `SCRIPT.DAT`, and the stamp must match the script pack.
#[test]
fn pbox_save_state_reads_and_round_trips() {
    use std::collections::HashMap;

    use overflow_adv2::save::{self, Flags};
    use overflow_adv2::script::Script;

    let Some(path) = pack_path("script.dat") else {
        eprintln!("PBOX_GAME_DIR not set, skipping");
        return;
    };
    let folder = PathBuf::from(std::env::var_os("PBOX_GAME_DIR").unwrap()).join("SAVE");
    let read = |name: &str| std::fs::read(folder.join(name)).ok();

    let mut pack = Pack::open(&path).unwrap();
    let entries = pack.entries().to_vec();
    let pools: HashMap<u16, usize> = entries
        .iter()
        .map(|e| {
            let s = Script::parse(&pack.read(e).unwrap()).unwrap();
            (s.id, s.pool.len())
        })
        .collect();
    let known = |script: u16, string: u16| {
        pools
            .get(&script)
            .is_some_and(|&len| usize::from(string) < len)
    };

    if let Some(stamp) = read("SAVETM99.SAV") {
        assert_eq!(stamp.len(), save::STAMP_LEN);
        let head = std::fs::read(&path).unwrap();
        assert_eq!(stamp, head[..save::STAMP_LEN], "stamp is the pack's start");
        assert!(save::stamp_matches(&stamp, &head));
        assert_eq!(save::patch_level(&stamp), None);
    }
    if let Some(data) = read("SAVEFL99.SAV") {
        assert_eq!(data.len(), save::FLAG_BLOCK);
        let flags = Flags::parse(&data).unwrap();
        assert_eq!(flags.to_bytes(), data);
        // `InitGamePaths` sets this slot at every startup.
        assert_eq!(flags.get(save::SCENE_BASE), Some(1));
    }
    if let Some(data) = read("SAVERD99.SAV") {
        let records = save::parse_read(&data).unwrap();
        assert_eq!(save::write_read(&records), data);
        for r in &records {
            assert!(known(r.script, r.string), "{r:?}");
        }
        let mut keys: Vec<_> = records.iter().map(|r| (r.script, r.string)).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), records.len(), "records are unique");
    }
    if let Some(data) = read("SAVESW99.SAV") {
        let records = save::parse_switch(&data).unwrap();
        assert_eq!(save::write_switch(&records), data);
        for r in &records {
            assert!(known(r.script, r.string), "{r:?}");
        }
    }
}
