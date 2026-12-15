//! Checks against a real game install.
//!
//! Set `MAINSYSTEM_GAME_DIR` to the folder that contains `pack\` (the
//! 妹でいこう！ install). Without it these tests are skipped, so CI never needs
//! copyrighted data.

use std::collections::BTreeMap;
use std::path::PathBuf;

use overflow_mainsystem::Pack;
use overflow_mainsystem::lz;
use overflow_mainsystem::pack::DATA_OFFSET;

fn pack_path(name: &str) -> Option<PathBuf> {
    let dir = std::env::var_os("MAINSYSTEM_GAME_DIR")?;
    Some(PathBuf::from(dir).join("pack").join(name))
}

/// Expected members per (extension, compressed) for 妹でいこう！.
type Census = &'static [(&'static str, bool, usize)];
const IMOUTO: &[(&str, Census)] = &[
    ("BGDATA.CMP", &[("ALP", false, 29), ("BGD", true, 149)]),
    ("BGMDATA.cmp", &[("OGG", false, 29)]),
    ("CHRDATA.cmp", &[("CHR", true, 326)]),
    ("EVDATA.cmp", &[("CGD", true, 291)]),
    ("SCRIPT.cmp", &[("SCR", true, 166)]),
    ("SEDATA.cmp", &[("OGG", false, 458)]),
    (
        "SYSDAT.cmp",
        &[
            ("CGD", true, 88),
            ("CHR", true, 12),
            ("CMAP", true, 1),
            ("MANP", true, 55),
            ("OGG", true, 5),
            ("TEXB", true, 32),
        ],
    ),
    (
        "VDATA.cmp",
        &[("OGG", false, 22707), ("OGG", true, 3), ("RB", false, 1)],
    ),
];

#[test]
fn every_member_of_every_pack_reads() {
    for &(name, expected) in IMOUTO {
        let Some(path) = pack_path(name) else {
            eprintln!("MAINSYSTEM_GAME_DIR not set, skipping {name}");
            return;
        };
        let mut pack = Pack::open(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
        let entries = pack.entries().to_vec();

        let mut census = BTreeMap::new();
        for e in &entries {
            let ext = e.name.rsplit_once('.').map_or("", |(_, x)| x);
            *census
                .entry((ext.to_ascii_uppercase(), e.is_compressed()))
                .or_insert(0usize) += 1;
        }
        let expected: BTreeMap<_, _> = expected
            .iter()
            .map(|&(x, c, n)| ((x.to_owned(), c), n))
            .collect();
        assert_eq!(census, expected, "{name} census");

        // Members follow the stub back to back and end at the index.
        let mut next = DATA_OFFSET;
        for e in &entries {
            assert_eq!(e.offset, next, "{name}/{}: offset", e.name);
            assert_eq!(e.flags & !1, 0, "{name}/{}: flags", e.name);
            assert_eq!(e.reserved, 0, "{name}/{}: reserved", e.name);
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

#[test]
fn every_picture_decodes() {
    use overflow_mainsystem::graphic::{Bgd, Cgd, Manp, SeqOp, decode_alp, decode_texb};

    let mut counts = BTreeMap::new();
    let mut parts = Parts::default();
    for name in ["BGDATA.CMP", "CHRDATA.cmp", "EVDATA.cmp", "SYSDAT.cmp"] {
        let Some(path) = pack_path(name) else {
            eprintln!("MAINSYSTEM_GAME_DIR not set, skipping {name}");
            return;
        };
        let mut pack = Pack::open(&path).unwrap();
        for e in pack.entries().to_vec() {
            let data = pack.read(&e).unwrap();
            let ext = e
                .name
                .rsplit_once('.')
                .map_or("", |(_, x)| x)
                .to_ascii_uppercase();
            let what = format!("{name}/{}", e.name);
            match ext.as_str() {
                "BGD" => {
                    let h = Bgd::parse(&data).unwrap();
                    assert_eq!(h.data_size, h.width * h.height * 3 / 2, "{what}");
                    assert_eq!(data.len(), 16 + h.data_size as usize, "{what}");
                    assert_eq!(h.reserved, 0, "{what}");
                    Bgd::decode(&data).unwrap();
                }
                "CGD" => {
                    let h = Cgd::parse(&data).unwrap();
                    let (_, end) = Cgd::decode(&data).unwrap_or_else(|err| panic!("{what}: {err}"));
                    if h.anim_offset == 0 {
                        // 34 pictures without a block count the size without
                        // the header and pad the stream to 4 bytes.
                        assert_eq!(h.file_size as usize + 16, data.len(), "{what}");
                        assert_eq!(end.next_multiple_of(4), data.len(), "{what}");
                    } else {
                        // The block starts at the next 4-byte boundary.
                        assert_eq!(h.file_size as usize, data.len(), "{what}");
                        assert_eq!(end.next_multiple_of(4), h.anim_offset as usize, "{what}");
                        let (base, _) = Cgd::decode(&data).unwrap();
                        let block = h.anim_block(&data).unwrap().unwrap();
                        parts.check(&base, block, (0, 0), false, &what);
                    }
                }
                "CHR" => check_chr(&data, &what, &mut parts),
                "MANP" => {
                    let m = Manp::parse(&data).unwrap_or_else(|err| panic!("{what}: {err}"));
                    let ids: Vec<i32> = m.frames.iter().map(|(id, _)| *id).collect();
                    for (id, frame) in &m.frames {
                        check_chr(frame, &format!("{what}#{id}"), &mut parts);
                    }
                    assert!(!m.seqs.sequences.is_empty(), "{what}");
                    for &(seq, _) in &m.seqs.sequences {
                        let ops = m.seqs.sequence(seq).unwrap();
                        let mut depth = 0i32;
                        for op in ops {
                            match op {
                                SeqOp::Frame(n) => assert!(ids.contains(&(n as i32)), "{what}"),
                                SeqOp::Loop(_) | SeqOp::TimedLoop(_) => depth += 1,
                                SeqOp::LoopEnd | SeqOp::TimedLoopEnd => depth -= 1,
                                SeqOp::Unknown(w) => panic!("{what}: op {w:#x}"),
                                _ => {}
                            }
                            *parts
                                .ops
                                .entry(format!("{op:?}").split('(').next().unwrap().to_owned())
                                .or_default() += 1;
                        }
                        assert_eq!(depth, 0, "{what}: unbalanced loops");
                    }
                }
                "CMAP" => {
                    let map = overflow_mainsystem::Cmap::parse(&data).unwrap();
                    assert_eq!(data.len(), 8 + map.ids.len(), "{what}");
                    // The 11 character buttons of the recollection screen,
                    // in two rows: 1-5 above, 6-11 below.
                    assert_eq!((map.width, map.height), (800, 114), "{what}");
                    assert_eq!(map.ids.iter().copied().max(), Some(11), "{what}");
                    assert_eq!(map.region_at(159, 33), 1, "{what}");
                    assert_eq!(map.region_at(99, 79), 6, "{what}");
                }
                "TEXB" => {
                    let img = decode_texb(&data).unwrap();
                    assert_eq!(data.len(), 8 + img.rgba.len(), "{what}");
                }
                "ALP" => {
                    let img = decode_alp(&data).unwrap();
                    assert_eq!(data.len(), 8 + img.rgba.len() / 4, "{what}");
                    // A quarter of the 800x600 screen in both sides.
                    assert_eq!((img.width, img.height), (200, 150), "{what}");
                }
                _ => continue,
            }
            *counts.entry(ext).or_insert(0usize) += 1;
        }
    }
    let expected: BTreeMap<String, usize> = [
        ("ALP", 29),
        ("BGD", 149),
        ("CGD", 379),
        ("CHR", 338),
        ("CMAP", 1),
        ("MANP", 55),
        ("TEXB", 32),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v))
    .collect();
    assert_eq!(counts, expected);
    // Every part is a mouth of three frames for one character; event
    // pictures show it closed, sprites leave its place clear (two sprites'
    // parts are half bodies larger than the sprite).
    assert_eq!(parts.cgd, 239);
    assert_eq!(parts.chr, 322);
    assert_eq!(parts.chr_outside, 2);
    let ops: Vec<(&str, usize)> = parts.ops.iter().map(|(k, v)| (k.as_str(), *v)).collect();
    assert_eq!(
        ops,
        [
            ("End", 58),
            ("Frame", 200),
            ("Hide", 49),
            ("Loop", 14),
            ("LoopEnd", 14),
            ("Rest", 41),
            ("Wait", 165)
        ]
    );
}

/// Counts and checks the animated parts of pictures.
#[derive(Default)]
struct Parts {
    cgd: usize,
    chr: usize,
    chr_outside: usize,
    /// MANP instructions by kind.
    ops: BTreeMap<String, usize>,
}

impl Parts {
    /// Checks the parts of `block` drawn over `base`, whose top left is at
    /// `origin` in the parts' coordinates.
    fn check(
        &mut self,
        base: &overflow_mainsystem::Image,
        block: &[u8],
        origin: (i32, i32),
        sprite: bool,
        what: &str,
    ) {
        use overflow_mainsystem::graphic::parse_anim;
        let (parts, end) = parse_anim(block).unwrap_or_else(|err| panic!("{what}: {err}"));
        assert_eq!(end, block.len(), "{what}");
        for part in &parts {
            assert_eq!(part.frame_count, 3, "{what}");
            assert_eq!((part.variant, part.reserved), (0, 0), "{what}");
            assert!((1..=17).contains(&part.character), "{what}");
            let (x, y) = (i32::from(part.x) - origin.0, i32::from(part.y) - origin.1);
            let (w, h) = (i32::from(part.width), i32::from(part.height));
            if x < 0 || y < 0 || x + w > base.width as i32 || y + h > base.height as i32 {
                assert!(sprite, "{what}: part outside the picture");
                self.chr_outside += 1;
                self.chr += 1;
                continue;
            }
            let frame = part.frame(0).unwrap();
            let mut same = 0;
            let mut clear = 0;
            for j in 0..h {
                for i in 0..w {
                    let b = (((y + j) * base.width as i32 + x + i) * 4) as usize;
                    let f = ((j * w + i) * 4) as usize;
                    same += usize::from(base.rgba[b..b + 4] == frame.rgba[f..f + 4]);
                    clear += usize::from(base.rgba[b + 3] == 0);
                }
            }
            if sprite {
                assert_eq!(
                    clear,
                    (w * h) as usize,
                    "{what}: sprite not clear under its part"
                );
                self.chr += 1;
            } else {
                assert_eq!(
                    same,
                    (w * h) as usize,
                    "{what}: frame 0 differs from the picture"
                );
                self.cgd += 1;
            }
        }
    }
}

fn check_chr(data: &[u8], what: &str, parts: &mut Parts) {
    use overflow_mainsystem::graphic::Chr;
    let h = Chr::parse(data).unwrap();
    assert_eq!(h.size as usize, data.len(), "{what}");
    assert_eq!(h.reserved, [0, 0], "{what}");
    let (base, end) = Chr::decode(data).unwrap_or_else(|err| panic!("{what}: {err}"));
    assert_eq!(end.next_multiple_of(4), h.rows_end as usize, "{what}");
    parts.check(&base, h.anim_block(data).unwrap(), (h.x, h.y), true, what);
}

#[test]
fn every_script_parses_and_round_trips() {
    use overflow_mainsystem::script::{Insn, Script};

    let Some(path) = pack_path("SCRIPT.cmp") else {
        eprintln!("MAINSYSTEM_GAME_DIR not set, skipping SCRIPT.cmp");
        return;
    };
    let mut pack = Pack::open(&path).unwrap();
    let mut calls = 0usize;
    let mut names = BTreeMap::new();
    for e in pack.entries().to_vec() {
        let data = pack.read(&e).unwrap();
        let script = Script::parse(&data).unwrap_or_else(|err| panic!("{}: {err}", e.name));
        assert_eq!(script.to_bytes(), data, "{}: round trip", e.name);
        assert_eq!(script.sources.len(), 1, "{}", e.name);
        assert_eq!(script.insns().last(), Some(Insn::End), "{}", e.name);
        let n = script.code.len() as u32;
        let heads = script.call_heads();
        for (i, insn) in script.insns().enumerate() {
            if matches!(insn, Insn::Call(_)) {
                let name = heads[i].and_then(|h| script.command_from_head(h));
                let name = name.map_or_else(|| format!("? {}:{i}", e.name), str::to_owned);
                *names.entry(name).or_insert(0usize) += 1;
            }
        }
        for (i, insn) in script.insns().enumerate() {
            match insn {
                Insn::PushStr(id) => {
                    assert!((id as usize) < script.strings.len(), "{}:{i}", e.name)
                }
                Insn::Jump(t) | Insn::JumpIfZero(t, _) | Insn::JumpIfNotZero(t, _) => {
                    assert!(t < n, "{}:{i}", e.name)
                }
                Insn::Unknown(..) | Insn::Call2(_) | Insn::Op14(_) | Insn::Line(_) => {
                    panic!("{}:{i}: unexpected {insn:?}", e.name)
                }
                Insn::Call(_) => calls += 1,
                _ => {}
            }
        }
    }
    assert_eq!(calls, 366_114);
    assert_eq!(names.values().sum::<usize>(), calls);
    // One call has no name: the compiler turned an undefined identifier
    // (`%かづき２部屋着１緊張`) into an array reference that pops "Ldchr".
    let unnamed: Vec<_> = names.keys().filter(|k| k.starts_with('?')).collect();
    assert_eq!(unnamed, ["? 729ka.scr:5705"]);
    assert_eq!(names.len(), 29, "{names:?}");
}

#[test]
fn every_text_is_found_and_translates() {
    use overflow_mainsystem::Script;
    use overflow_mainsystem::text::{self, Role, Translation};

    let Some(path) = pack_path("SCRIPT.cmp") else {
        eprintln!("MAINSYSTEM_GAME_DIR not set, skipping SCRIPT.cmp");
        return;
    };
    let mut pack = Pack::open(&path).unwrap();
    let mut roles: BTreeMap<Role, usize> = BTreeMap::new();
    let mut placeholders: BTreeMap<String, usize> = BTreeMap::new();
    for e in pack.entries().to_vec() {
        let data = pack.read(&e).unwrap();
        let script = Script::parse(&data).unwrap();

        // Every string is pushed once, so keying translations by string
        // index changes one place in the code.
        let mut pushes = vec![0usize; script.strings.len()];
        for i in 0..script.code.len() {
            if let Some(id) = script.pushed_string(i) {
                pushes[id as usize] += 1;
            }
        }
        assert!(pushes.iter().all(|&n| n == 1), "{}: shared string", e.name);

        // A script's read-message bits (`.BIT`) hold 0x200 bytes; only the
        // writer's notes (vtext*.scr, up to message 7000) go past them.
        if !e.name.to_lowercase().starts_with("vtext") {
            for insn in script.insns() {
                if let overflow_mainsystem::Insn::Message(n) = insn {
                    assert!(n < 0x1000, "{}: message {n}", e.name);
                }
            }
        }

        let entries = text::analyze(&script);
        for entry in &entries {
            *roles.entry(entry.role).or_default() += 1;
            for p in text::placeholders(&script.strings[entry.index as usize]) {
                *placeholders.entry(p).or_default() += 1;
            }
            if entry.role == Role::Dialogue {
                assert!(entry.message.is_some(), "{}:{}", e.name, entry.insn);
            }
        }

        // Translate everything, rebuild the script and read it back.
        let mut translation = Translation::new();
        for entry in &entries {
            let original = script.strings[entry.index as usize].clone();
            let mut text = format!("T{}", entry.index);
            for p in text::placeholders(&original) {
                text.push_str(&p);
            }
            translation.insert(&e.name, entry.index, original, text);
        }
        let mut translated = script.clone();
        let (progress, issues) = translation.apply(&e.name, &mut translated);
        assert!(issues.is_empty(), "{}: {issues:?}", e.name);
        assert_eq!(progress.translated, entries.len(), "{}", e.name);
        let reread = Script::parse(&translated.to_bytes()).unwrap();
        assert_eq!(reread, translated, "{}", e.name);
        assert_eq!(text::analyze(&reread), entries, "{}", e.name);
    }
    // Every Setmes, chr_set name and Setsel option is a string constant.
    // (87 219 three-argument and 727 four-argument chr_set; Setsel with 2,
    // 3, 4 and 8 options.)
    assert_eq!(roles[&Role::Dialogue], 113_884);
    assert_eq!(roles[&Role::Speaker], 87_946);
    assert_eq!(roles[&Role::Choice], 290);
    assert_eq!(placeholders.get("*1"), Some(&239));
    assert_eq!(placeholders.get("*2"), Some(&736));
    assert_eq!(placeholders.len(), 2);
}

#[test]
fn saves_rebuild() {
    use overflow_mainsystem::save::{BIT_SIZE, Flags, History, SYSTEM_SIZE, Save, SavedHistory};

    let Some(dir) = std::env::var_os("MAINSYSTEM_GAME_DIR") else {
        eprintln!("MAINSYSTEM_GAME_DIR not set, skipping saves");
        return;
    };
    let game = PathBuf::from(dir);
    let dir = game.join("SAVE");
    let Ok(read) = std::fs::read_dir(&dir) else {
        eprintln!("no SAVE folder, skipping saves");
        return;
    };
    let mut games = 0;
    for path in read.filter_map(Result::ok).map(|e| e.path()) {
        let name = path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .to_ascii_uppercase();
        let data = std::fs::read(&path).unwrap();
        if name == "SYSTEM.BIN" {
            assert_eq!(data.len(), SYSTEM_SIZE);
        } else if name.ends_with(".BIT") {
            assert_eq!(data.len(), BIT_SIZE, "{name}");
        } else if name.ends_with(".HIS") {
            let h = SavedHistory::parse(&data).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(h.to_bytes(), data, "{name}");
            check_history(&h.history, &name);
            let last = h.history.records.last().unwrap();
            assert_eq!(h.last, last.sequence, "{name}");
            assert_eq!(h.last_size as usize, last.size(), "{name}");
        } else if name.ends_with(".BIN") {
            let save = Save::parse(&data).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(save.to_bytes(), data, "{name}");
            assert_eq!(save.flags.len(), SYSTEM_SIZE);
            // The persistent regions of a game's flags are in SYSTEM.BIN.
            let system = std::fs::read(dir.join("SYSTEM.BIN")).unwrap();
            let (game, sys) = (Flags(&save.flags), Flags(&system));
            for n in game.systems_set() {
                assert!(sys.system(n), "{name}: system bit {n}");
            }
            for n in game.pictures_seen() {
                assert!(sys.picture_seen(n), "{name}: picture {n}");
            }
            games += 1;
        }
    }
    eprintln!("{games} saved games rebuilt");
    let current = game.join("current.his");
    if current.exists() {
        let data = std::fs::read(&current).unwrap();
        let h = History::parse(&data).unwrap();
        assert_eq!(h.to_bytes(), data);
        check_history(&h, "current.his");
        eprintln!("current.his: {} records", h.records.len());
    }
}

/// Sequence numbers count up by one and every message keeps its speaker in
/// brackets.
fn check_history(h: &overflow_mainsystem::History, name: &str) {
    use overflow_mainsystem::HistoryKind;
    for (a, b) in h.records.iter().zip(&h.records[1..]) {
        assert_eq!(a.sequence + 1, b.sequence, "{name}");
    }
    for r in &h.records {
        if let HistoryKind::Message {
            speaker, voices, ..
        } = &r.kind
        {
            assert!(
                speaker.is_empty() || (speaker.starts_with('【') && speaker.ends_with('】')),
                "{name}: {speaker}"
            );
            assert!(voices[1].is_empty() || !voices[0].is_empty(), "{name}");
        }
    }
}
