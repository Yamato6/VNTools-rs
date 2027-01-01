//! Checks against a real マジカル★ユニティー install.
//!
//! Set `MAGICAL_UNITY_GAME_DIR` to the folder that contains `PACK\`. Without
//! it these tests are skipped, so CI never needs copyrighted data.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::io::Cursor;
use std::path::PathBuf;

use overflow_mainsystem::lz;
use overflow_mainsystem::pack::{self, DATA_OFFSET, Entry, FOOTER_SIZE, KEY, Key, NewMember};
use overflow_mainsystem::{Pack, Profile, Quiz};

fn pack_path(name: &str) -> Option<PathBuf> {
    let dir = std::env::var_os("MAGICAL_UNITY_GAME_DIR")?;
    Some(PathBuf::from(dir).join("PACK").join(format!("{name}.cmp")))
}

/// Expected members per (folder, extension, compressed).
type Census = &'static [(&'static str, &'static str, bool, usize)];
const MAGICAL_UNITY: &[(&str, Census)] = &[
    (
        "GRAPHIC",
        &[
            ("", "CGD", true, 2),
            ("", "CHR", true, 1),
            ("ALPMASK", "ALP", true, 29),
            ("BG", "BGD", true, 7),
            ("CHR", "CHR", true, 16),
            ("CONTINUE", "CGD", true, 1),
            ("CONTINUE", "CMAP", true, 1),
            ("CONTINUE", "TEXB", true, 1),
            ("EVT", "CGD", true, 39),
            ("MANPU", "MANP", true, 30),
            ("QUIZ", "CHR", true, 6),
            ("QUIZ", "CMAP", true, 1),
            ("QUIZ", "TEXB", true, 2),
            ("TITLE", "CGD", true, 1),
            ("TITLE", "CMAP", true, 1),
            ("TITLE", "TEXB", true, 1),
        ],
    ),
    ("QUIZ", &[("", "INI", true, 1)]),
    (
        "SOUND",
        &[
            ("BGM", "OGG", false, 8),
            ("BGM/INTORO", "OGG", false, 6),
            ("SE", "OGG", false, 36),
            ("VOICE", "OGG", false, 208),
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

/// Every pack opens with 妹でいこう！'s key, holds the expected members,
/// keeps every field of its index, and every compressed stream ends where
/// its member does.
#[test]
fn magical_unity_every_member_of_every_pack_reads() {
    let mut stubs = Vec::new();
    for &(name, expected) in MAGICAL_UNITY {
        let Some(path) = pack_path(name) else {
            eprintln!("MAGICAL_UNITY_GAME_DIR not set, skipping {name}");
            return;
        };
        let file = fs::read(&path).unwrap();
        let mut pack =
            Pack::from_reader(Cursor::new(&file)).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(pack.key(), &KEY, "{name}: key");
        stubs.push(file[..DATA_OFFSET as usize].to_vec());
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

        assert_eq!(
            index_of(&entries, pack.index_offset()),
            raw_index(&file, pack.key()),
            "{name}: index"
        );

        // Members follow the stub back to back and end at the index; the +6
        // word is always 0.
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
                let size = u32::from_le_bytes(raw[..4].try_into().unwrap()) as usize;
                let (data, used) = lz::decompress(&raw[4..], size)
                    .unwrap_or_else(|err| panic!("{name}/{}: {err}", e.name));
                assert_eq!(used, raw.len() - 4, "{name}/{}: stream length", e.name);
                assert_eq!(data.len(), size);
            }
        }
    }
    // The three packs share one stub.
    stubs.dedup();
    assert_eq!(stubs.len(), 1, "stubs");
}

/// Rebuilds every pack with [`pack::write`]: the stub, the stored members
/// and every member's contents come back.
#[test]
fn magical_unity_every_pack_rebuilds() {
    for (name, _) in MAGICAL_UNITY {
        let Some(path) = pack_path(name) else {
            eprintln!("MAGICAL_UNITY_GAME_DIR not set, skipping {name}");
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
            let end = pack.index_offset() as usize;
            assert_eq!(&out[..end], &file[..end], "{name}: members");
        }
    }
}

#[test]
fn magical_unity_every_graphic_decodes() {
    let Some(path) = pack_path("GRAPHIC") else {
        eprintln!("MAGICAL_UNITY_GAME_DIR not set, skipping");
        return;
    };
    let mut pictures = common::Pictures::default();
    let mut pack = Pack::open(&path).unwrap();
    for e in pack.entries().to_vec() {
        let data = pack.read(&e).unwrap();
        let what = format!("GRAPHIC/{}", e.name);
        assert!(
            pictures.check(&common::extension(&e.name), &data, &what),
            "{what}: not a picture"
        );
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
            ("BGD", 7),
            ("CGD", 43),
            ("CHR", 23),
            ("CMAP", 3),
            ("MANP", 30),
            ("TEXB", 4)
        ]
    );
    // Every .CGD carries an animation block, all of them empty; 13 sprite
    // parts, none outside its sprite, all of character 0.
    assert_eq!(pictures.cgd_without_block, 0);
    assert_eq!(pictures.cgd_parts, 0);
    assert_eq!(pictures.chr_parts, 13);
    assert_eq!(pictures.chr_outside, 0);
    assert_eq!(pictures.shapes, BTreeMap::from([((3, 0, 0), 13)]));
    assert_eq!(pictures.characters.iter().copied().collect::<Vec<_>>(), [0]);
    let ops: Vec<(&str, usize)> = pictures.ops.iter().map(|(k, v)| (k.as_str(), *v)).collect();
    assert_eq!(
        ops,
        [
            ("End", 150),
            ("Frame", 330),
            ("Loop", 30),
            ("LoopEnd", 30),
            ("Rest", 210)
        ]
    );
    // Full screen backgrounds, events and maps; 妹でいこう！'s 200x150 wipe
    // masks.
    for ((ext, w, h), n) in &pictures.sizes {
        match ext.as_str() {
            "ALP" => assert_eq!((*w, *h, *n), (200, 150, 29)),
            "BGD" => assert_eq!((*w, *h, *n), (800, 600, 7)),
            "CGD" => assert_eq!((*w, *h, *n), (800, 600, 43)),
            "CMAP" => assert_eq!((*w, *h, *n), (800, 600, 3)),
            _ => {}
        }
    }
}

#[test]
fn magical_unity_every_sound_is_ogg_vorbis() {
    let Some(path) = pack_path("SOUND") else {
        eprintln!("MAGICAL_UNITY_GAME_DIR not set, skipping");
        return;
    };
    let mut formats: BTreeMap<(String, (u8, u32)), usize> = BTreeMap::new();
    let mut stereo = Vec::new();
    let mut pack = Pack::open(&path).unwrap();
    for e in pack.entries().to_vec() {
        let data = pack.read(&e).unwrap();
        let what = format!("SOUND/{}", e.name);
        assert_eq!(common::extension(&e.name), "OGG", "{what}");
        let folder = e.name.rsplit_once('/').map_or("", |(d, _)| d).to_owned();
        let format = common::check_ogg(&data, &what);
        if format.0 == 2 && !folder.starts_with("BGM") {
            stereo.push(e.name.clone());
        }
        *formats.entry((folder, format)).or_default() += 1;
    }
    let formats: Vec<(&str, u8, u32, usize)> = formats
        .iter()
        .map(|((folder, (channels, rate)), n)| (folder.as_str(), *channels, *rate, *n))
        .collect();
    assert_eq!(
        formats,
        [
            ("BGM", 2, 44100, 8),
            ("BGM/INTORO", 2, 44100, 6),
            ("SE", 1, 44100, 35),
            ("SE", 2, 44100, 1),
            ("VOICE", 1, 44100, 206),
            ("VOICE", 2, 44100, 2),
        ]
    );
    // Music is stereo, effects and voices mono but for three takes.
    assert_eq!(
        stereo,
        ["SE/000.ogg", "VOICE/000.ogg", "VOICE/4面ボス逃走_010.ogg"]
    );
}

/// `QUIZ/DATA.INI` reads as a profile with no odd line, holds 499
/// questions, and is written back byte for byte, both by the profile and by
/// [`Quiz::to_bytes`].
#[test]
fn magical_unity_quiz_reads_and_writes_back() {
    let Some(path) = pack_path("QUIZ") else {
        eprintln!("MAGICAL_UNITY_GAME_DIR not set, skipping");
        return;
    };
    let mut pack = Pack::open(&path).unwrap();
    let e = pack.find("DATA.INI").cloned().unwrap();
    let data = pack.read(&e).unwrap();

    let profile = Profile::parse(&data);
    assert_eq!(profile.odd_lines(), 0);
    assert_eq!(profile.to_bytes(), data);
    // The layout of the engine's own profile writer, but for the trailing
    // spaces of a few values, which the engine cuts.
    let trailing = |data: &[u8]| {
        let units: Vec<u16> = data
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        units.windows(2).filter(|w| w == &[0x20, 0x0A]).count()
    };
    assert_eq!(trailing(&data), 9);
    let engine = profile.to_engine_bytes();
    assert_eq!(trailing(&engine), 0);
    assert_eq!(engine.len() + 9 * 2, data.len());
    assert_eq!(profile.sections().len(), 500);

    let quiz = Quiz::parse(&data).unwrap();
    assert_eq!(quiz.questions.len(), 499);
    assert_eq!(quiz.to_bytes(), data);

    let mut line_counts = BTreeMap::new();
    for (n, q) in quiz.questions.iter().enumerate() {
        // Lines fill from the top, answers are never empty.
        let used = q
            .lines
            .iter()
            .rposition(|l| !l.is_empty())
            .map_or(0, |i| i + 1);
        assert!(
            q.lines[..used].iter().all(|l| !l.is_empty()),
            "QUIZ{n:04}: gap"
        );
        *line_counts.entry(used).or_insert(0usize) += 1;
        assert!(q.answers.iter().all(|a| !a.is_empty()), "QUIZ{n:04}");
    }
    assert_eq!(line_counts, BTreeMap::from([(1, 167), (2, 215), (3, 117)]));
}

/// The ten movies in `MOVIE\`: Indeo 5 at 512 × 384. The four long ones
/// tag their frames `00iv` and carry Microsoft ADPCM stereo sound; the
/// boss clips are silent. Every frame decodes; `indeo`'s reference test
/// compares them with another decoder (FORMATS.md).
#[test]
fn magical_unity_every_movie_decodes() {
    let Some(dir) = std::env::var_os("MAGICAL_UNITY_GAME_DIR") else {
        eprintln!("MAGICAL_UNITY_GAME_DIR not set, skipping");
        return;
    };
    // (name, frames, fps, bytes of 16-bit sound)
    const MOVIES: &[(&str, usize, f64, usize)] = &[
        ("1bosskaiten1", 8, 12.0, 0),
        ("1bosskaiten2", 8, 12.0, 0),
        ("2bos2", 20, 12.0, 0),
        ("4henkei", 20, 12.0, 0),
        ("4kaiten1", 8, 12.0, 0),
        ("4kaiten2", 8, 12.0, 0),
        ("prorogue", 4109, 24.0, 30_197_952),
        ("stage1", 3042, 24.0, 22_355_280),
        ("stage2", 2604, 24.0, 19_138_400),
        ("stage3", 3378, 24.0, 24_822_912),
    ];
    let folder = PathBuf::from(dir).join("MOVIE");
    for &(name, frames, fps, sound) in MOVIES {
        let mut avi = indeo::Avi::open(folder.join(format!("{name}.avi"))).unwrap();
        let video = avi.video().unwrap().clone();
        assert_eq!(&video.codec, b"IV50", "{name}");
        assert_eq!((video.width, video.height), (512, 384), "{name}");
        assert_eq!((video.frame_count(), video.fps()), (frames, fps), "{name}");
        let mut decoder = indeo::Decoder::new();
        for i in 0..frames {
            let packet = avi.read_video(i).unwrap();
            let frame = decoder
                .decode(&packet)
                .unwrap_or_else(|e| panic!("{name} frame {i}: {e}"));
            assert_eq!((frame.width, frame.height), (512, 384), "{name} frame {i}");
        }
        match avi.audio().cloned() {
            None => assert_eq!(sound, 0, "{name}"),
            Some(audio) => {
                assert_eq!(
                    (audio.format, audio.channels, audio.sample_rate),
                    (2, 2, 44_100),
                    "{name}"
                );
                let samples = audio.decode(&avi.read_audio().unwrap()).unwrap();
                assert_eq!(samples.len() * 2, sound, "{name}");
                // The sound lasts as long as the pictures, to a frame.
                let seconds = samples.len() as f64 / 2.0 / 44_100.0;
                assert!((seconds - frames as f64 / fps).abs() < 1.0 / fps, "{name}");
            }
        }
    }
}

/// The stage tables of `M-UNITY.sdll`, and every asset they and the
/// game module's code name, against the packs and `MOVIE\`.
#[test]
fn magical_unity_stage_tables_name_assets_that_exist() {
    use overflow_mainsystem::GameModule;
    use overflow_mainsystem::stages::Command;
    use std::collections::BTreeSet;

    let Some(dir) = std::env::var_os("MAGICAL_UNITY_GAME_DIR").map(PathBuf::from) else {
        eprintln!("MAGICAL_UNITY_GAME_DIR not set, skipping");
        return;
    };
    let module = GameModule::read(&fs::read(dir.join("module/M-UNITY.sdll")).unwrap()).unwrap();

    // (commands, battles, time-over command, background)
    let shape: Vec<_> = module
        .stages
        .iter()
        .map(|s| {
            let battles = s
                .commands
                .iter()
                .filter(|c| matches!(c, Command::Battle(_)))
                .count();
            (
                s.commands.len(),
                battles,
                s.time_over_command,
                s.background.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        shape,
        [
            (13, 5, Some(10), Some("1")),
            (13, 7, Some(10), Some("2")),
            (12, 7, Some(9), Some("3")),
            (14, 8, Some(12), Some("4b")),
            (2, 0, None, None),
        ]
    );
    assert_eq!(module.scenes().map(|s| s.lines.len()).sum::<usize>(), 51);

    // Every member, lower case, per pack.
    let mut members = BTreeMap::new();
    for name in ["GRAPHIC", "SOUND"] {
        let pack = Pack::open(pack_path(name).unwrap()).unwrap();
        let set: BTreeSet<String> = pack
            .entries()
            .iter()
            .map(|e| e.name.to_lowercase())
            .collect();
        members.insert(name, set);
    }
    let mut used: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    let mut missing = Vec::new();
    let mut want = |pack: &'static str, path: String| {
        let path = path.to_lowercase();
        if !members[pack].contains(&path) {
            missing.push(format!("{pack}/{path}"));
        }
        used.entry(pack).or_default().insert(path);
    };
    let mut movies = BTreeSet::new();
    let mut intros = Vec::new();
    for stage in &module.stages {
        if let Some(bg) = &stage.background {
            want("GRAPHIC", format!("BG/{bg}.BGD"));
        }
        for scene in stage.scenes() {
            if let Some(chr) = &scene.sprite {
                want("GRAPHIC", format!("CHR/{chr}.CHR"));
            }
            if let Some(bg) = &scene.background {
                want("GRAPHIC", format!("BG/{bg}.BGD"));
            }
            for line in &scene.lines {
                if let Some(v) = &line.voice {
                    want("SOUND", format!("VOICE/{v}.ogg"));
                }
                if let Some(se) = line.sound {
                    want("SOUND", format!("SE/{se:03}.ogg"));
                }
            }
        }
        for command in &stage.commands {
            match command {
                Command::Music { name, seconds } => {
                    assert_eq!(*seconds, 240);
                    want("SOUND", format!("BGM/{name}.ogg"));
                    intros.push(name.clone());
                }
                Command::Scene { .. } => {}
                Command::Battle(b) => {
                    want("GRAPHIC", format!("MANPU/{}.MANP", b.enemy));
                    if let Some(shadow) = b.shadow_sprite() {
                        want("GRAPHIC", format!("CHR/{shadow}.CHR"));
                    }
                    for v in b.voices.iter().flatten() {
                        want("SOUND", format!("VOICE/{v}.ogg"));
                    }
                    for se in b.sounds.iter().flatten() {
                        want("SOUND", format!("SE/{se:03}.ogg"));
                    }
                }
                Command::Movie(name) => {
                    movies.insert(name.to_lowercase());
                }
                Command::BossMovie { name, sound } => {
                    movies.insert(name.to_lowercase());
                    if let Some(se) = sound {
                        want("SOUND", format!("SE/{se:03}.ogg"));
                    }
                }
                Command::Voice(v) => want("SOUND", format!("VOICE/{v}.ogg")),
            }
        }
    }
    // What the module's code names itself (FORMATS.md, "Flow", "Endings").
    for name in ["LOGO.CGD", "GAMEOVER.CGD", "timeover.CHR"] {
        want("GRAPHIC", name.to_owned());
    }
    for screen in ["TITLE", "CONTINUE"] {
        for ext in ["CGD", "TEXB", "CMAP"] {
            want("GRAPHIC", format!("{screen}/{screen}.{ext}"));
        }
    }
    for bgm in ["opening", "continue", "gameover", "ending_short"] {
        want("SOUND", format!("BGM/{bgm}.ogg"));
        intros.push(bgm.to_owned());
    }
    // `Sound_PlayBgm` plays the intro first when there is one.
    for name in intros {
        let intro = format!("BGM/INTORO/{name}.ogg").to_lowercase();
        if members["SOUND"].contains(&intro) {
            want("SOUND", intro);
        }
    }
    for name in [
        "WAKU1.CHR",
        "WAKU2.CHR",
        "WAKU3.CHR",
        "MARU.CHR",
        "BATU.CHR",
    ] {
        want("GRAPHIC", format!("QUIZ/{name}"));
    }
    for name in ["QUIZ.CMAP", "CHIP.TEXB", "TOPBAR.TEXB", "TOPBAR.CHR"] {
        want("GRAPHIC", format!("QUIZ/{name}"));
    }
    for mask in ["0014", "0030"] {
        want("GRAPHIC", format!("ALPMASK/{mask}.ALP"));
    }
    // `Screen_RunMenu`: cursor move and confirm.
    for se in [31, 32] {
        want("SOUND", format!("SE/{se:03}.ogg"));
    }
    for ed in 1..=14 {
        want("GRAPHIC", format!("EVT/ED{ed:02}.CGD"));
    }
    for k in 1..=8 {
        for suffix in ["", "a", "b"] {
            want("GRAPHIC", format!("EVT/Fin{k}{suffix}.CGD"));
        }
    }
    want("GRAPHIC", "EVT/KRO.CGD".to_owned());
    assert!(
        missing.is_empty(),
        "named but not in the packs: {missing:#?}"
    );

    // Every movie but none of the others in MOVIE\ is named.
    let on_disk: BTreeSet<String> = fs::read_dir(dir.join("MOVIE"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_lowercase())
        .filter_map(|n| n.strip_suffix(".avi").map(str::to_owned))
        .collect();
    assert_eq!(movies, on_disk);

    // What nothing names: wipe masks, a background, enemies (and their
    // voices) defined in the module but in no stage, six sound effects and
    // the ワーニング voices.
    let unused = |pack: &str| -> Vec<&str> {
        members[pack]
            .difference(&used[pack])
            .map(String::as_str)
            .collect()
    };
    let graphic = unused("GRAPHIC");
    let masks: Vec<_> = (1..=30)
        .filter(|n| ![6, 14, 30].contains(n))
        .map(|n| format!("alpmask/{n:04}.alp"))
        .collect();
    let mut expected: Vec<&str> = masks.iter().map(String::as_str).collect();
    expected.extend([
        "bg/4.bgd",
        "manpu/boss301.manp",
        "manpu/boss301a.manp",
        "manpu/daina2.manp",
        "manpu/daina3.manp",
        "manpu/hanedama6.manp",
    ]);
    assert_eq!(graphic, expected);
    let sound = unused("SOUND");
    let (voices, other): (Vec<&str>, Vec<&str>) =
        sound.iter().partition(|n| n.starts_with("voice/"));
    assert_eq!(
        other,
        [
            "se/000.ogg",
            "se/001.ogg",
            "se/025.ogg",
            "se/100.ogg",
            "se/101.ogg",
            "se/102.ogg"
        ]
    );
    assert_eq!(voices.len(), 79);
    for v in voices {
        assert!(
            ["voice/ダイナｂ_", "voice/ダイナｃ_", "voice/ワーニング_"]
                .iter()
                .any(|p| v.starts_with(p)),
            "{v}"
        );
    }
}

/// The PO export of the quiz and the scenes: counts per kind, no text the
/// PO files would change, and a translation of every text into itself
/// checks clean and leaves the quiz's file and the stages as they were.
#[test]
fn magical_unity_text_exports_and_applies() {
    use overflow_mainsystem::GameModule;
    use overflow_mainsystem::unity_text::{self, Kind, Translation};
    use vntools_po::Catalog;

    let Some(dir) = std::env::var_os("MAGICAL_UNITY_GAME_DIR").map(PathBuf::from) else {
        eprintln!("MAGICAL_UNITY_GAME_DIR not set, skipping");
        return;
    };
    let mut pack = Pack::open(pack_path("QUIZ").unwrap()).unwrap();
    let e = pack.find("DATA.INI").cloned().unwrap();
    let data = pack.read(&e).unwrap();
    let mut quiz = Quiz::parse(&data).unwrap();
    let mut module = GameModule::read(&fs::read(dir.join("module/M-UNITY.sdll")).unwrap()).unwrap();

    let quiz_texts = unity_text::quiz_texts(&quiz);
    let module_texts = unity_text::module_texts(&module);
    let mut kinds: BTreeMap<Kind, usize> = BTreeMap::new();
    for t in quiz_texts.iter().chain(&module_texts) {
        *kinds.entry(t.kind).or_default() += 1;
        // Nothing the PO files or the game's line break would read otherwise.
        assert!(!t.text.is_empty(), "{}", t.context);
        assert!(!t.text.contains(['\u{f400}', '\r']), "{}", t.context);
        if t.kind != Kind::Question {
            assert!(!t.text.contains('\n'), "{}", t.context);
        }
    }
    let expected = [
        (Kind::Question, 499),
        (Kind::Answer(0), 499),
        (Kind::Answer(1), 499),
        (Kind::Answer(2), 499),
        (Kind::Answer(3), 499),
        (Kind::Dialogue, 50),
        (Kind::Speaker, 7),
    ];
    assert_eq!(kinds, BTreeMap::from(expected));
    // 51 lines, two of them one string; each name is one string.
    let lines: Vec<_> = module.scenes().flat_map(|s| &s.lines).collect();
    assert_eq!(lines.len(), 51);
    let mut addresses: BTreeMap<&str, std::collections::BTreeSet<u32>> = BTreeMap::new();
    for l in &lines {
        addresses
            .entry(&l.speaker)
            .or_default()
            .insert(l.speaker_address);
    }
    assert!(addresses.values().all(|a| a.len() == 1), "{addresses:?}");

    let mut translation = Translation::new();
    for (catalog, name) in [
        (unity_text::export_quiz(&quiz, "ja"), "data.po"),
        (unity_text::export_module(&module, "ja"), "m-unity.po"),
    ] {
        let mut catalog = Catalog::parse(&catalog.write()).unwrap();
        for m in &mut catalog.messages {
            m.string = m.id.clone();
        }
        assert!(translation.add_catalog(name, &catalog).is_empty());
    }
    let (progress, issues) = translation.check_quiz(&quiz);
    assert_eq!((progress.translated, progress.total), (2495, 2495));
    assert!(issues.is_empty(), "{issues:?}");
    let before = module.clone();
    let (progress, issues) = translation.apply_module(&mut module);
    assert_eq!((progress.translated, progress.total), (57, 57));
    assert!(issues.is_empty(), "{issues:?}");
    assert_eq!(module, before);
    let (_, issues) = translation.apply_quiz(&mut quiz);
    assert!(issues.is_empty(), "{issues:?}");
    assert_eq!(quiz.to_bytes(), data);
    assert!(translation.unknown_files().is_empty());
}
