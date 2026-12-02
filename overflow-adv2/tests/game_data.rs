//! Checks against a real game install.
//!
//! Set `ADV2_GAME_DIR` to the folder that contains `PACK\` (for example the
//! Pure Mail DVD install). Without it these tests are skipped, so CI never
//! needs copyrighted data.

use std::path::PathBuf;

use overflow_adv2::Pack;

fn pack_path(name: &str) -> Option<PathBuf> {
    let dir = std::env::var_os("ADV2_GAME_DIR")?;
    Some(PathBuf::from(dir).join("PACK").join(name))
}

/// Expected entry counts for the Pure Mail DVD release.
const PURE_MAIL: &[(&str, usize)] = &[
    ("SCRIPT.DAT", 385),
    ("SOUND.DAT", 544),
    ("GRAPHIC.DAT", 2359),
    ("VOICE.DAT", 15429),
];

#[test]
fn pure_mail_packs_open_and_members_decode() {
    for &(name, count) in PURE_MAIL {
        let Some(path) = pack_path(name) else {
            eprintln!("ADV2_GAME_DIR not set, skipping {name}");
            return;
        };
        let mut pack = Pack::open(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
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
        }
        assert_eq!(expected_offset, pack.data_end(), "{name}: data end");

        // Decode the first and last members fully.
        for entry in [&entries[0], &entries[entries.len() - 1]] {
            let data = pack.read(entry).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(data.len(), entry.size as usize, "{name}: {}", entry.name);
        }
    }
}

#[test]
fn pure_mail_every_script_decodes() {
    let Some(path) = pack_path("SCRIPT.DAT") else {
        eprintln!("ADV2_GAME_DIR not set, skipping");
        return;
    };
    let mut pack = Pack::open(&path).unwrap();
    let entries = pack.entries().to_vec();
    for entry in &entries {
        assert!(entry.is_compressed(), "{}", entry.name);
        let data = pack
            .read(entry)
            .unwrap_or_else(|e| panic!("{}: {e}", entry.name));
        assert_eq!(data.len(), entry.size as usize, "{}", entry.name);
    }
    assert!(pack.find("START.OBJ").is_some());
}

#[test]
fn pure_mail_every_graphic_decodes() {
    use overflow_adv2::graphic;

    let Some(path) = pack_path("GRAPHIC.DAT") else {
        eprintln!("ADV2_GAME_DIR not set, skipping");
        return;
    };
    let mut pack = Pack::open(&path).unwrap();
    let entries = pack.entries().to_vec();
    let mut pictures = 0usize;
    for entry in &entries {
        assert!(graphic::is_graphic(&entry.name), "{}", entry.name);
        let data = pack.read(entry).unwrap();
        let decoded =
            graphic::decode(&entry.name, &data).unwrap_or_else(|e| panic!("{}: {e}", entry.name));
        assert!(!decoded.is_empty(), "{}", entry.name);
        pictures += decoded.len();
    }
    // 2359 files; the 620 animations hold 2037 frames between them.
    assert_eq!(pictures, 2359 - 620 + 2037);
}

/// The first frame of a character's blink animation is a copy of the
/// base picture under it, which pins down the frame orientation and the
/// meaning of the track rectangle.
#[test]
fn pure_mail_overlay_frame_matches_base_image() {
    use overflow_adv2::graphic;

    let Some(path) = pack_path("GRAPHIC.DAT") else {
        eprintln!("ADV2_GAME_DIR not set, skipping");
        return;
    };
    let mut pack = Pack::open(&path).unwrap();
    let mut load = |name: &str| {
        let entry = pack.find(name).unwrap().clone();
        let data = pack.read(&entry).unwrap();
        graphic::decode(name, &data).unwrap()
    };
    let base = load("HIRO03_1.CRGB").remove(0).image;
    let frames = load("HIRO03_1.ANIM");
    let frame = &frames[0];
    assert_eq!(frame.label, "t00_1");
    let (x, y) = frame.position.unwrap();
    assert_eq!((x, y), (568, 216));
    for row in 0..frame.image.height {
        let start = x as usize * 3;
        let end = start + frame.image.width as usize * 3;
        assert_eq!(
            frame.image.row(row),
            &base.row(y + row)[start..end],
            "row {row}"
        );
    }
}

/// Mean absolute difference between neighbouring samples relative to the
/// mean amplitude. Real audio at 44.1 kHz is smooth (about 0.1-0.2);
/// a wrong nibble order or table gives noise (above 1).
fn roughness(samples: impl Iterator<Item = i16> + Clone) -> f64 {
    let (mut amp, mut diff, mut prev, mut n) = (0f64, 0f64, 0i32, 0f64);
    for s in samples {
        let s = i32::from(s);
        amp += f64::from(s.abs());
        diff += f64::from((s - prev).abs());
        prev = s;
        n += 1.0;
    }
    if amp == 0.0 { 0.0 } else { diff / amp.max(n) }
}

#[test]
fn pure_mail_every_sound_decodes() {
    use overflow_adv2::audio;

    for pack_name in ["SOUND.DAT", "VOICE.DAT"] {
        let Some(path) = pack_path(pack_name) else {
            eprintln!("ADV2_GAME_DIR not set, skipping");
            return;
        };
        let mut pack = Pack::open(&path).unwrap();
        let entries = pack.entries().to_vec();
        let mut rough = 0usize;
        for entry in &entries {
            let data = pack.read(entry).unwrap();
            let name = entry.name.to_ascii_lowercase();
            let r = if name.ends_with(".adp4") {
                let samples =
                    audio::decode_adp4(&data).unwrap_or_else(|e| panic!("{}: {e}", entry.name));
                let total = u32::from_le_bytes(data[..4].try_into().unwrap()) as usize;
                assert_eq!(samples.len(), total * 2, "{}", entry.name);
                roughness(samples.iter().copied())
            } else {
                assert!(name.ends_with(".adps"), "{}", entry.name);
                let music =
                    audio::decode_adps(&data).unwrap_or_else(|e| panic!("{}: {e}", entry.name));
                assert!(!music.looped.is_empty(), "{}", entry.name);
                roughness(music.looped.iter().step_by(2).copied())
            };
            if r > 0.6 {
                rough += 1;
            }
        }
        // Some sound effects are noise (15 of 544, all quiet `se*` files);
        // a decoding bug would hit nearly every file.
        assert!(
            rough * 20 < entries.len(),
            "{pack_name}: {rough} rough files"
        );
    }
}

#[test]
fn pure_mail_every_script_disassembles() {
    use overflow_adv2::script::{self, Opcode, Operand};

    // Engine functions registered by PMAIL.EXE (calls to 0x401300).
    const SYS: &[u8] = &[
        0x01, 0x02, 0x03, 0x04, 0x05, 0x07, 0x08, 0x09, 0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16,
        0x17, 0x18, 0x19, 0x20, 0x21, 0x22, 0x30, 0x31, 0x32, 0x33, 0x34, 0x35, 0x40, 0x41, 0x45,
        0x50, 0x60, 0x61, 0x62, 0x63, 0x64, 0x65, 0x70, 0x73, 0x74, 0x75, 0x80, 0x83, 0x84, 0x85,
        0x88, 0x89, 0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xB0, 0xB1, 0xB2, 0xB3, 0xC0, 0xC1, 0xC2, 0xC3,
        0xD0, 0xD1, 0xD2, 0xD3, 0xD4, 0xD5, 0xD6, 0xD7, 0xD8, 0xE0, 0xE1, 0xE2, 0xF0, 0xF1, 0xF2,
        0xF3,
    ];

    let Some(path) = pack_path("SCRIPT.DAT") else {
        eprintln!("ADV2_GAME_DIR not set, skipping");
        return;
    };
    let mut pack = Pack::open(&path).unwrap();
    let entries = pack.entries().to_vec();
    let mut instructions = 0usize;
    let mut functions = 0usize;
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
        assert!(!script::disassemble(&s).is_empty());
        instructions += s.code.len();
        functions += s.functions.len();
    }
    assert_eq!(functions, 26);
    assert_eq!(instructions, 758_906);
}

#[test]
fn pure_mail_text_exports_and_applies() {
    use overflow_adv2::script::Script;
    use overflow_adv2::text::{self, Library, Role, Translation};

    let Some(path) = pack_path("SCRIPT.DAT") else {
        eprintln!("ADV2_GAME_DIR not set, skipping");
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
    let library = Library::from_scripts(scripts.iter().map(|(_, s)| s));
    // The functions of pmail.obj that show a parameter as text.
    use Role::*;
    assert_eq!(
        library.text_parameters(),
        [
            (20, 1, History),
            (50, 1, Clock),
            (54, 1, Label),
            (54, 2, Label),
            (54, 3, Label),
            (68, 2, Speaker),
            (68, 3, Speaker),
            (69, 1, Label),
        ]
    );

    // Export, write and read back every catalog, and "translate" every
    // text by wrapping it, keeping its placeholders.
    let mut translation = Translation::new();
    let mut exported = 0usize;
    let mut roles = std::collections::BTreeMap::<Role, usize>::new();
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
    assert_eq!(exported, 86_561);
    assert_eq!(roles[&Dialogue], 40_001);
    assert_eq!(roles[&Choice], 519);
    assert_eq!(roles[&Chat], 8_392);

    assert!(
        translation
            .unknown_scripts(scripts.iter().map(|(n, _)| n.as_str()))
            .is_empty()
    );
    let mut applied = 0usize;
    for (name, script) in &mut scripts {
        let entries = text::analyze(script, &library);
        let (progress, issues) = translation.apply(name, script, &library);
        assert!(issues.is_empty(), "{name}: {issues:?}");
        assert_eq!(progress.translated, progress.total, "{name}");
        applied += progress.translated;
        for e in entries {
            let original = script.original_text(e.index).unwrap();
            assert_eq!(script.text(e.index).unwrap(), format!("<{original}>"));
            // A message's voice is the pool entry after its text: it must
            // stay as it is.
            if e.roles.contains(&Dialogue) {
                let next = e.index + 1;
                assert_eq!(script.text(next), script.original_text(next), "{name}");
            }
        }
    }
    assert_eq!(applied, exported);
}
