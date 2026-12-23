//! Checks against a real game install.
//!
//! Set `LPP_GAME_DIR` to the folder that contains `PACK\` (the Large PonPon
//! install). Without it these tests are skipped, so CI never needs
//! copyrighted data.

use std::collections::BTreeMap;
use std::path::PathBuf;

use overflow_lpp::Pack;
use overflow_lpp::pack::{ENTRIES_OFFSET, ENTRY_SIZE, SECTOR_SIZE, encode_key};

fn pack_path(name: &str) -> Option<PathBuf> {
    let dir = std::env::var_os("LPP_GAME_DIR")?;
    Some(PathBuf::from(dir).join("PACK").join(name))
}

/// Expected member counts per extension for Large PonPon (MAIN.EXE 1.01I).
const LARGE_PONPON: &[(&str, &[(&str, usize)])] = &[
    ("SCRIPT.DAT", &[("OBJ", 241)]),
    (
        "GRAPHIC.DAT",
        &[
            ("ALPF", 7),
            ("ALPM", 5),
            ("BGD", 76),
            ("CANM", 251),
            ("CHAR", 111),
            ("CRGB", 232),
            ("ICON", 2),
            ("P256", 4),
            ("PCHR", 11),
            ("PRGB", 4),
        ],
    ),
    ("SOUND.DAT", &[("ADP4", 4385), ("SMFD", 15)]),
];

#[test]
fn large_ponpon_packs_open_and_every_member_reads() {
    for &(name, expected) in LARGE_PONPON {
        let Some(path) = pack_path(name) else {
            eprintln!("LPP_GAME_DIR not set, skipping {name}");
            return;
        };
        let file_size = std::fs::metadata(&path).unwrap().len();
        let mut pack = Pack::open(&path).unwrap_or_else(|e| panic!("{name}: {e}"));

        let mut census = BTreeMap::new();
        for entry in pack.entries() {
            let ext = entry.name.rsplit_once('.').map_or("", |(_, e)| e);
            *census.entry(ext.to_owned()).or_insert(0usize) += 1;
        }
        let expected: BTreeMap<_, _> = expected.iter().map(|&(e, n)| (e.to_owned(), n)).collect();
        assert_eq!(census, expected, "{name} census");

        let entries = pack.entries().to_vec();

        // Members follow the index back to back and end at the file end.
        let mut next = u64::from(pack.index_sectors()) * SECTOR_SIZE;
        for entry in &entries {
            assert_eq!(entry.offset, next, "{name}: {}", entry.name);
            next += entry.size;
        }
        assert_eq!(next, file_size, "{name}: data end");

        // Names round-trip through the key, and the engine lookup finds them.
        for entry in &entries {
            assert_eq!(encode_key(&entry.name), entry.key, "{name}: {}", entry.name);
            assert_eq!(
                pack.find(&entry.name),
                Some(entry),
                "{name}: {}",
                entry.name
            );
        }

        // The bucket table matches the sorted keys.
        for (k, &offset) in (1..256).zip(pack.buckets()) {
            let first = entries.iter().position(|e| usize::from(e.key[0]) >= k);
            let want = ENTRIES_OFFSET + first.unwrap_or(entries.len()) * ENTRY_SIZE;
            assert_eq!(offset as usize, want, "{name}: bucket {k}");
        }

        for entry in &entries {
            let data = pack.read(entry).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(data.len() as u64, entry.size);
        }
    }
}

fn open(name: &str) -> Option<Pack<std::io::BufReader<std::fs::File>>> {
    let Some(path) = pack_path(name) else {
        eprintln!("LPP_GAME_DIR not set, skipping {name}");
        return None;
    };
    Some(Pack::open(&path).unwrap_or_else(|e| panic!("{name}: {e}")))
}

fn ext(name: &str) -> &str {
    name.rsplit_once('.').map_or("", |(_, e)| e)
}

#[test]
fn large_ponpon_every_graphic_decodes() {
    use overflow_lpp::graphic::{
        ALPF_SIZE, ICON_SIZE, SCREEN_HEIGHT, SCREEN_WIDTH, decode_char, decode_gray,
        decode_prgb_frame, decode_screen_char, decode_screen_rgb,
    };
    use overflow_lpp::{Canm, FrameTable, P256};

    let Some(mut pack) = open("GRAPHIC.DAT") else {
        return;
    };
    let mut decoded = BTreeMap::<String, usize>::new();
    for entry in pack.entries().to_vec() {
        let data = pack.read(&entry).unwrap();
        let name = &entry.name;
        let images = match ext(name) {
            "CRGB" | "BGD" => {
                decode_screen_rgb(&data).unwrap_or_else(|e| panic!("{name}: {e}"));
                1
            }
            "CHAR" => {
                decode_screen_char(&data).unwrap_or_else(|e| panic!("{name}: {e}"));
                1
            }
            "PCHR" | "ICON" => {
                let table = FrameTable::parse(&data).unwrap_or_else(|e| panic!("{name}: {e}"));
                for frame in &table.frames {
                    if ext(name) == "ICON" {
                        decode_char(frame, ICON_SIZE.0, ICON_SIZE.1)
                    } else {
                        decode_screen_char(frame)
                    }
                    .unwrap_or_else(|e| panic!("{name}: {e}"));
                }
                table.frames.len()
            }
            "PRGB" => {
                let table = FrameTable::parse(&data).unwrap_or_else(|e| panic!("{name}: {e}"));
                for frame in &table.frames {
                    let image = decode_prgb_frame(frame).unwrap_or_else(|e| panic!("{name}: {e}"));
                    // Frames are padded to at most 3 bytes past the pixels.
                    let used = 4 + image.pixels.len();
                    assert!(
                        frame.len() - used < 4 || frame == table.frames.last().unwrap(),
                        "{name}"
                    );
                }
                table.frames.len()
            }
            "P256" => {
                let p256 = P256::parse(&data);
                assert_eq!(p256.records.len(), 81, "{name}");
                for record in &p256.records {
                    P256::decode(record, false).unwrap_or_else(|e| panic!("{name}: {e}"));
                    P256::decode(record, true).unwrap_or_else(|e| panic!("{name}: {e}"));
                }
                p256.records.len()
            }
            "CANM" => {
                let canm = Canm::parse(&data).unwrap_or_else(|e| panic!("{name}: {e}"));
                let mut n = 0;
                for track in canm.tracks.iter().filter(|t| t.kind != 0) {
                    assert!(
                        u32::from(track.x) + u32::from(track.width) <= SCREEN_WIDTH,
                        "{name}"
                    );
                    assert!(
                        u32::from(track.y) + u32::from(track.height) <= SCREEN_HEIGHT,
                        "{name}"
                    );
                    for frame in 0..usize::from(track.frame_count) {
                        Canm::decode_frame(&data, track, frame)
                            .unwrap_or_else(|e| panic!("{name}: {e}"));
                        n += 1;
                    }
                }
                n
            }
            "ALPF" => {
                let len = (ALPF_SIZE.0 * ALPF_SIZE.1) as usize;
                decode_gray(&data[..len], ALPF_SIZE.0, ALPF_SIZE.1).unwrap();
                1
            }
            "ALPM" => {
                let len = (SCREEN_WIDTH * SCREEN_HEIGHT) as usize;
                decode_gray(&data[..len], SCREEN_WIDTH, SCREEN_HEIGHT).unwrap();
                1
            }
            other => panic!("unexpected extension {other}"),
        };
        *decoded.entry(ext(name).to_owned()).or_default() += images;
    }
    eprintln!("decoded images per extension: {decoded:?}");
}

#[test]
fn large_ponpon_every_sound_decodes() {
    use overflow_lpp::Smfd;
    use overflow_lpp::audio::decode_adp4;

    let Some(mut pack) = open("SOUND.DAT") else {
        return;
    };
    let mut samples = 0usize;
    for entry in pack.entries().to_vec() {
        let data = pack.read(&entry).unwrap();
        match ext(&entry.name) {
            "ADP4" => {
                let pcm = decode_adp4(&data).unwrap_or_else(|e| panic!("{}: {e}", entry.name));
                let declared = u32::from_le_bytes(data[..4].try_into().unwrap()) as usize;
                assert_eq!(pcm.len(), declared * 2, "{}", entry.name);
                samples += pcm.len();
            }
            "SMFD" => {
                let smfd = Smfd::parse(&data).unwrap_or_else(|e| panic!("{}: {e}", entry.name));
                assert_eq!(smfd.division, 480, "{}", entry.name);
                // Only sector padding follows the end marker.
                assert!(data.len() - smfd.end < 512, "{}", entry.name);
                assert!(!smfd.to_smf().is_empty());
                // Tempos are whole BPM values (up to µs rounding) with the engine's byte order
                // (high byte, then a little-endian u16), except in TM015.
                for timed in &smfd.events {
                    if let overflow_lpp::smfd::Event::Tempo(us) = timed.event {
                        let bpm = 60_000_000.0 / f64::from(us);
                        assert!(
                            entry.name == "TM015.SMFD" || (bpm - bpm.round()).abs() < 0.05,
                            "{}: {bpm} BPM",
                            entry.name
                        );
                    }
                }
            }
            other => panic!("unexpected extension {other}"),
        }
    }
    eprintln!("decoded {samples} ADP4 samples");
}

#[test]
fn large_ponpon_every_script_parses() {
    use overflow_lpp::Script;
    use overflow_lpp::script::{Arg, Op, TextPart, Token, Value};

    let Some(mut pack) = open("SCRIPT.DAT") else {
        return;
    };
    let mut instructions = 0usize;
    let mut texts = 0usize;
    let mut invalid = Vec::new();
    for entry in pack.entries().to_vec() {
        let data = pack.read(&entry).unwrap();
        let name = &entry.name;
        let script = Script::parse(&data).unwrap_or_else(|e| panic!("{name}: {e}"));
        instructions += script.instructions.len();
        // Only sector padding follows the code.
        assert!(data.len() - script.code_end() < 512, "{name}");
        for ins in &script.instructions {
            match &ins.op {
                // The only invalid opcode sits where a jump leaves the code.
                Op::Invalid(_) => {
                    assert_eq!(ins.offset + ins.len, script.code_end(), "{name}");
                    invalid.push(format!("{name}@{:x}", ins.offset));
                }
                Op::Nop(b) => panic!("{name}: nop {b:#x} at {:#x}", ins.offset),
                Op::Eval(e) | Op::JumpIf { cond: e, .. } => {
                    assert!(
                        !e.0.iter().any(|t| matches!(t, Token::Ignored(_))),
                        "{name}"
                    );
                }
                Op::Command { args, .. } => {
                    for arg in args {
                        match arg {
                            Arg::Value(Value::Missing(tag)) => {
                                panic!("{name}: tag {tag:#x} at {:#x}", ins.offset)
                            }
                            Arg::Text(text) => {
                                texts += 1;
                                for part in &text.0 {
                                    assert!(!matches!(part, TextPart::Raw(_)), "{name}: {ins}");
                                }
                            }
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
    }
    eprintln!("{instructions} instructions, {texts} texts, invalid at {invalid:?}");
    assert_eq!(invalid, ["COM_COM1.OBJ@918"]);
}

#[test]
fn large_ponpon_text_exports_and_applies() {
    use overflow_lpp::Script;
    use overflow_lpp::script::Text;
    use overflow_lpp::text::{self, Speakers, Translation};

    let Some(mut pack) = open("SCRIPT.DAT") else {
        return;
    };
    let mut scripts = Vec::new();
    for entry in pack.entries().to_vec() {
        let data = pack.read(&entry).unwrap();
        scripts.push((entry.name.clone(), Script::parse(&data).unwrap()));
    }
    let speakers = Speakers::from_scripts(scripts.iter().map(|(_, s)| s));
    assert!(!speakers.is_empty());

    // "Translate" every text into itself: everything applies, nothing is
    // reported, and the markup reads back as the same text.
    let mut translation = Translation::new();
    let (mut messages, mut with_speaker) = (0, 0);
    for (name, script) in &scripts {
        let mut catalog = text::export(name, script, &speakers, "");
        for m in &mut catalog.messages {
            assert_eq!(Text::from_markup(&m.id).unwrap().markup(), m.id, "{name}");
            m.string = m.id.clone();
            with_speaker += usize::from(m.extracted_comments.len() > 1);
        }
        messages += catalog.messages.len();
        let parsed = vntools_po::Catalog::parse(&catalog.write()).unwrap();
        assert!(translation.add_catalog(name, &parsed).is_empty(), "{name}");
    }
    let (mut total, mut applied) = (0, 0);
    for (name, script) in &mut scripts {
        let (progress, issues) = translation.apply(name, script);
        assert!(issues.is_empty(), "{name}: {issues:?}");
        total += progress.total;
        applied += progress.translated;
    }
    eprintln!("{messages} texts, {with_speaker} with a speaker");
    assert_eq!((total, applied), (messages, messages));
    assert_eq!(messages, 11_605);
}

#[test]
fn large_ponpon_mainsys_ini_reads() {
    use overflow_lpp::ini::MainSys;

    let Some(dir) = std::env::var_os("LPP_GAME_DIR") else {
        eprintln!("LPP_GAME_DIR not set, skipping MAINSYS.INI");
        return;
    };
    let data = std::fs::read(PathBuf::from(dir).join("MAINSYS.INI")).unwrap();
    let ini = MainSys::parse(&data);
    assert_eq!(ini.names.len(), 4);
    assert!(ini.names.iter().all(|n| !n.is_empty()), "{:?}", ini.names);
    assert_eq!(ini.fonts.len(), 21);
    assert!(ini.fonts.iter().all(|f| (400..=700).contains(&f.weight)));
    assert_eq!(ini.saves.len(), 20);
    // Per-character voice switches, on in a fresh install.
    assert!(ini.config[56..64].iter().all(|&v| v == 1));
    eprintln!("names {:?}, config {:?}", ini.names, &ini.config[..]);
}

#[test]
fn large_ponpon_save_slots_read() {
    use overflow_lpp::ini::MainSys;
    use overflow_lpp::save::{AUTO_SLOT, FILE_SIZE, Save, Stamp, file_name};

    let Some(dir) = std::env::var_os("LPP_GAME_DIR") else {
        eprintln!("LPP_GAME_DIR not set, skipping SAVEDATA");
        return;
    };
    let dir = PathBuf::from(dir);
    let ini = MainSys::parse(&std::fs::read(dir.join("MAINSYS.INI")).unwrap());
    let labels = ini
        .saves
        .iter()
        .map(|s| s.time.as_str())
        .chain([ini.auto_save_time.as_str()]);
    let slots = (0..ini.saves.len() as u8).chain([AUTO_SLOT]);
    let mut read = 0;
    for (slot, label) in slots.zip(labels) {
        let path = dir.join("SAVEDATA").join(file_name(slot));
        let Ok(data) = std::fs::read(&path) else {
            continue;
        };
        assert_eq!(data.len(), FILE_SIZE, "{}", path.display());
        let save = Save::parse(&data).unwrap();
        assert_eq!(save.to_bytes(), data, "slot {slot} round trip");
        assert_eq!(save.stored_sum, save.sum(), "slot {slot} sum");
        if !label.is_empty() {
            assert!(save.matches(&Stamp::parse(label)), "slot {slot}: {label}");
        }
        eprintln!(
            "slot {slot:02}: {} at {:#x}, {} flags, label {label:?}",
            save.script().unwrap_or_else(|| "(blank)".into()),
            save.resume_pc(),
            save.flags_set().len()
        );
        read += 1;
    }
    eprintln!("{read} save slots read");
}
