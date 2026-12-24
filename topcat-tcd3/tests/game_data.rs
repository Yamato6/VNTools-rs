//! Checks against a real game install.
//!
//! Set `TCD3_GAME_DIR` to the folder that contains `DATA.TCD` (the
//! 果てしなく青い、この空の下で…。[完全版] install). Without it these tests are
//! skipped, so CI never needs copyrighted data.

use std::collections::BTreeMap;
use std::path::PathBuf;

use topcat_tcd3::spd::{self, Layout};
use topcat_tcd3::{Kind, Pack};

fn game_file(name: &str) -> Option<PathBuf> {
    let dir = std::env::var_os("TCD3_GAME_DIR")?;
    Some(PathBuf::from(dir).join(name))
}

/// `(pack, kind, members, directories)` for the shipped install.
const PACKS: &[(&str, Kind, usize, &[&str])] = &[
    ("DATA.TCD", Kind::Spd, 1467, &["GD", "GD\\SYS"]),
    ("DATA2.TCD", Kind::Tct, 660, &["TXT"]),
    ("DATA3.TCD", Kind::Ogg, 105, &["SE"]),
    (
        "DATA4.TCD",
        Kind::Ogg,
        8593,
        &[
            "VO", "VO\\AI", "VO\\AMA", "VO\\ASU", "VO\\DOU", "VO\\ERI", "VO\\ETC", "VO\\FUM",
            "VO\\HOT", "VO\\SAI", "VO\\SOU", "VO\\TUJ", "VO\\YUU",
        ],
    ),
];

#[test]
fn packs_open_and_members_tile_the_data() {
    for &(name, kind, count, _) in PACKS {
        let Some(path) = game_file(name) else { return };
        let pack = Pack::open(&path).unwrap();
        assert_eq!(pack.entries().len(), count, "{name}");
        assert_eq!(pack.sections().len(), 1, "{name}");
        let section = &pack.sections()[0];
        assert_eq!(section.kind, kind, "{name}");
        assert_eq!(
            section.data_size + topcat_tcd3::pack::HEADER_SIZE as u32,
            section.index_offset,
            "{name}"
        );
        // Members follow each other with no gap from 0xA8 to the index.
        let mut end = topcat_tcd3::pack::HEADER_SIZE as u64;
        for entry in pack.entries() {
            assert_eq!(entry.offset, end, "{name}: {}", entry.name);
            end += entry.size;
        }
        assert_eq!(end, u64::from(section.index_offset), "{name}");
    }
}

#[test]
fn directories_match_the_engine_paths() {
    for &(name, _, _, dirs) in PACKS {
        let Some(path) = game_file(name) else { return };
        let pack = Pack::open(&path).unwrap();
        let mut found: Vec<&str> = pack.entries().iter().map(|e| e.dir.as_str()).collect();
        found.dedup();
        assert_eq!(found, dirs, "{name}");
    }
    let Some(path) = game_file("DATA.TCD") else {
        return;
    };
    let pack = Pack::open(&path).unwrap();
    // Names the executable asks for.
    for wanted in [
        "GD\\SYS\\T_TCLOGO",
        "GD\\SYS\\CONF_MAIN",
        "GD\\SYS\\KAISOU_ERIKO",
    ] {
        assert!(pack.find(wanted).is_some(), "{wanted}");
    }
}

#[test]
fn every_ogg_member_is_plain_ogg() {
    for name in ["DATA3.TCD", "DATA4.TCD"] {
        let Some(path) = game_file(name) else { return };
        let mut pack = Pack::open(&path).unwrap();
        let entries = pack.entries().to_vec();
        for entry in &entries {
            let data = pack.read(entry).unwrap();
            assert_eq!(&data[..4], b"OggS", "{}", entry.name);
        }
    }
}

#[test]
fn every_image_decodes() {
    let Some(path) = game_file("DATA.TCD") else {
        return;
    };
    let mut pack = Pack::open(&path).unwrap();
    let entries = pack.entries().to_vec();
    let mut layouts: BTreeMap<Layout, usize> = BTreeMap::new();
    let mut failures = Vec::new();
    for entry in &entries {
        let data = pack.read(entry).unwrap();
        let header = spd::parse_header(&data).unwrap();
        *layouts.entry(header.layout().unwrap()).or_default() += 1;
        match spd::decode(&data) {
            Ok(image) => assert_eq!(
                image.pixels.len(),
                image.width as usize * image.height as usize * image.format.bytes_per_pixel()
            ),
            Err(e) => failures.push(format!("{}: {e}", entry.name)),
        }
    }
    assert!(
        failures.is_empty(),
        "{} failures: {failures:#?}",
        failures.len()
    );
    let expected = BTreeMap::from([
        (Layout::Runs, 135),
        (Layout::Raw, 10),
        (Layout::AlphaRuns, 801),
        (Layout::Predictive, 521),
    ]);
    assert_eq!(layouts, expected);
}

#[test]
fn every_script_unpacks_and_labels_point_inside() {
    let Some(path) = game_file("DATA2.TCD") else {
        return;
    };
    let mut pack = Pack::open(&path).unwrap();
    let entries = pack.entries().to_vec();
    let labels = pack.labels().unwrap().clone();
    assert_eq!(labels.names.len(), 695);
    assert_eq!(labels.first.len(), entries.len() + 1);
    assert_eq!(*labels.first.last().unwrap() as usize, labels.names.len());
    for (i, entry) in entries.iter().enumerate() {
        let code = topcat_tcd3::tct::unpack(&pack.read(entry).unwrap()).unwrap();
        for (name, offset) in labels.of_script(i) {
            assert!(
                (offset as usize) < code.len(),
                "{}: label {name} at {offset}",
                entry.name
            );
        }
    }
    let init: Vec<&str> = labels.of_script(0).map(|(name, _)| name).collect();
    assert_eq!(init, ["INIT_WORK", "INITIALIZE"]);
}

#[test]
fn every_script_parses_and_labels_sit_on_their_sc_records() {
    use topcat_tcd3::Script;
    use topcat_tcd3::script::{Arg, Body, Token};

    let Some(path) = game_file("DATA2.TCD") else {
        return;
    };
    let mut pack = Pack::open(&path).unwrap();
    let entries = pack.entries().to_vec();
    let labels = pack.labels().unwrap().clone();
    let mut records = 0;
    let mut sc = 0;
    for (i, entry) in entries.iter().enumerate() {
        let code = topcat_tcd3::tct::unpack(&pack.read(entry).unwrap()).unwrap();
        let script = Script::parse(&code).unwrap_or_else(|e| panic!("{}: {e}", entry.name));
        records += script.records.len();
        for record in &script.records {
            assert_ne!(record.keyword(), "?", "{}: {record:?}", entry.name);
        }
        // Every label is an SC record whose first argument is the label's
        // global number.
        let first = labels.first[i] as usize;
        for (n, (name, offset)) in labels.of_script(i).enumerate() {
            let record = script
                .records
                .iter()
                .find(|r| r.offset == offset as usize)
                .unwrap_or_else(|| panic!("{}: label {name} off a record", entry.name));
            assert_eq!(record.keyword(), "SC", "{}: {name}", entry.name);
            let Body::Args(args) = &record.body else {
                panic!()
            };
            assert_eq!(
                args.first(),
                Some(&Arg::Expr(vec![Token::Int((first + n) as i32)])),
                "{}: {name}",
                entry.name
            );
            sc += 1;
        }
    }
    assert_eq!(sc, 695);
    assert!(records > 100_000);
}

#[test]
fn every_message_starts_with_a_set_name_speaker() {
    use std::collections::BTreeSet;
    use topcat_tcd3::Script;
    use topcat_tcd3::script::{Arg, Body, Chunk};

    let Some(path) = game_file("DATA2.TCD") else {
        return;
    };
    let mut pack = Pack::open(&path).unwrap();
    let entries = pack.entries().to_vec();
    let scripts: Vec<Script> = entries
        .iter()
        .map(|entry| {
            let code = topcat_tcd3::tct::unpack(&pack.read(entry).unwrap()).unwrap();
            Script::parse(&code).unwrap()
        })
        .collect();

    // SET_NAME (opcode 58) defines the speakers, all of them in INIT.
    let mut speakers = BTreeSet::new();
    for record in scripts.iter().flat_map(|s| &s.records) {
        if let (58, Body::Args(args)) = (record.opcode, &record.body)
            && let Some(Arg::Str(name)) = args.first()
        {
            speakers.insert(name.clone());
        }
    }
    assert_eq!(speakers.len(), 93);

    let mut messages = 0;
    let mut voiced = 0;
    for (entry, script) in entries.iter().zip(&scripts) {
        let records = &script.records;
        let chunks = |k: usize| -> Vec<&Chunk> {
            let Body::Text(chunks) = &records[k].body else {
                return Vec::new();
            };
            chunks
                .iter()
                .filter(|c| !matches!(c, Chunk::LineBreak | Chunk::End))
                .collect()
        };
        // A text record whose first chunk is a speaker's name starts a
        // message; the message runs to the next such record or the first
        // record that is not text.
        let starts =
            |k: usize| matches!(chunks(k).first(), Some(Chunk::Text(t)) if speakers.contains(t));
        for k in 0..records.len() {
            if records[k].opcode != 0 {
                continue;
            }
            let line = records[k].line;
            if k == 0 || records[k - 1].opcode != 0 {
                assert!(
                    starts(k),
                    "{} line {line}: text without a speaker",
                    entry.name
                );
            }
            if starts(k) {
                // The name record holds the name alone and text follows.
                assert_eq!(chunks(k).len(), 1, "{} line {line}", entry.name);
                assert!(
                    k + 1 < records.len() && records[k + 1].opcode == 0 && !starts(k + 1),
                    "{} line {line}: empty message",
                    entry.name
                );
                messages += 1;
                continue;
            }
            // A voice is always the first chunk after the name.
            for (n, chunk) in chunks(k).iter().enumerate() {
                if let Chunk::Inline { code: 17, .. } = chunk {
                    assert!(starts(k - 1) && n == 0, "{} line {line}", entry.name);
                    voiced += 1;
                }
            }
        }
    }
    assert_eq!(voiced, 9134);
    assert_eq!(messages, 27517);
}

#[test]
fn text_exports_and_an_identity_translation_applies() {
    use topcat_tcd3::Script;
    use topcat_tcd3::text::{self, Role, Translation};

    let Some(path) = game_file("DATA2.TCD") else {
        return;
    };
    let mut pack = Pack::open(&path).unwrap();
    let scripts: Vec<(String, Script)> = pack
        .entries()
        .to_vec()
        .iter()
        .map(|entry| {
            let code = topcat_tcd3::tct::unpack(&pack.read(entry).unwrap()).unwrap();
            (entry.name.clone(), Script::parse(&code).unwrap())
        })
        .collect();
    let speakers = text::speaker_names(scripts.iter().map(|(_, s)| s));

    let mut roles: BTreeMap<Role, usize> = BTreeMap::new();
    let mut messages = 0;
    let mut translation = Translation::new();
    for (name, script) in &scripts {
        messages += text::messages(script, &speakers).len();
        let mut catalog = text::export(name, script, &speakers, "es");
        for m in &mut catalog.messages {
            // The markup reads back to the same text.
            let lines = text::parse_markup(&m.id).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(text::lines_to_markup(&lines), m.id, "{name}");
            m.string = m.id.clone();
        }
        assert!(translation.add_catalog(name, &catalog).is_empty());
        for entry in text::analyze(script, &speakers) {
            *roles.entry(entry.role).or_default() += 1;
        }
    }
    assert_eq!(messages, 27517);
    assert_eq!(roles[&Role::Speaker], 93);
    assert_eq!(roles[&Role::Choice], 301);
    assert!(roles[&Role::Dialogue] > 27000, "{roles:?}");

    let (mut total, mut translated) = (0, 0);
    for (name, script) in &scripts {
        let (applied, progress, issues) = translation.apply(name, script, &speakers);
        assert!(issues.is_empty(), "{name}: {issues:?}");
        assert_eq!(applied.texts.len(), progress.total);
        total += progress.total;
        translated += progress.translated;
    }
    assert_eq!(total, translated);
}

#[test]
fn startup_list_names_the_packs_and_folders() {
    use topcat_tcd3::save::Startup;
    let Some(path) = game_file("AO_VO.TSD") else {
        return;
    };
    let data = std::fs::read(path).unwrap();
    let startup = Startup::parse(&data).unwrap();
    assert_eq!(
        startup.packs().collect::<Vec<_>>(),
        ["DATA2", "DATA", "DATA3", "DATA4"]
    );
    let folders: Vec<_> = (1..=4).map(|k| startup.folder(k).unwrap()).collect();
    assert_eq!(folders, ["TXT", "SYSTEM", "GD", "SE"]);
    assert_eq!(startup.to_bytes(), data);
}

/// `SAVE\SYSTEM.DAT` is the player's own file: read it, never write it.
#[test]
fn system_data_reads_and_writes_back_unchanged() {
    use topcat_tcd3::save::{self, SystemData};
    let Some(path) = game_file("SAVE/SYSTEM.DAT") else {
        return;
    };
    let Ok(data) = std::fs::read(path) else {
        return;
    };
    let system = SystemData::parse(&data).unwrap();
    assert_eq!(system.header.system_size as usize, save::SYSTEM_DATA_SIZE);
    assert_eq!(system.header.state_size as usize, save::STATE_SIZE);
    assert_eq!(
        system.header.slot_size as usize,
        save::SLOT_HEADER_SIZE + save::STATE_SIZE
    );
    for i in [
        save::setting::BGM_VOLUME,
        save::setting::VOICE_VOLUME,
        save::setting::SE_VOLUME,
        save::setting::TEXT_DELAY,
        save::setting::AUTO_WAIT,
        save::setting::WINDOW_OPACITY,
    ] {
        assert!(system.settings[i] <= 100, "setting {i}");
    }
    assert_eq!(system.to_bytes(), data);
    for &scene in system.scenes_visited() {
        assert!(scene < 600_000, "scene {scene}");
    }
}

/// Every `SAVE\SAVEnnn.DAT` the player has: the layout, the values the
/// engine restores and a byte-for-byte write back. Read only.
#[test]
fn save_slots_read_and_write_back_unchanged() {
    use topcat_tcd3::save::{self, SaveSlot, c_str, info, scene_id};
    let Some(dir) = game_file("SAVE") else { return };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut scripts = Pack::open(game_file("DATA2.TCD").unwrap()).unwrap();
    for entry in entries {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().to_uppercase();
        if !(name.starts_with("SAVE") && name.ends_with(".DAT")) || name == "SYSTEM.DAT" {
            continue;
        }
        let data = std::fs::read(&path).unwrap();
        let slot = SaveSlot::parse(&data).unwrap();
        assert_eq!(slot.to_bytes(), data, "{name}");
        let h = &slot.header;
        assert!((1..=12).contains(&h.month) && h.weekday < 7, "{name}");
        let st = &slot.state;
        // The script named by the state is in the pack, and the line to
        // resume at is not before the start of the page on screen.
        let script = c_str(&st.script);
        let member = script.rsplit('\\').next().unwrap();
        let entry = scripts
            .entries()
            .iter()
            .find(|e| e.stem == member)
            .cloned()
            .unwrap_or_else(|| panic!("{name}: {script}"));
        assert!(st.info[info::PAGE_LINE] <= st.info[info::LINE], "{name}");
        assert_eq!(st.info[info::ZERO], 0, "{name}");
        assert!(st.info[info::CALL_DEPTH] < 4, "{name}");
        assert_eq!(st.info[info::NO_COCKPIT], 0, "{name}");
        assert!(h.season <= 5, "{name}");
        assert!(st.locals[1..].iter().all(|&w| w == 0), "{name}");
        // The history walk covers as many records as the engine counted;
        // the last page is in the saved script and ends at the saved
        // statement, and every offset starts a text record.
        let records = st.history_records();
        assert_eq!(
            records.len() as u32,
            u32::from_le_bytes(st.history[4..8].try_into().unwrap()),
            "{name}"
        );
        let last = records.last().expect("history");
        assert_eq!(last.script, entry.index, "{name}");
        assert_eq!(last.offsets.last(), Some(&st.info[info::PC]), "{name}");
        for r in &records {
            assert!(r.window == 1 || r.window == 2, "{name}");
            let member = scripts
                .entries()
                .iter()
                .find(|e| e.index == r.script)
                .cloned()
                .unwrap_or_else(|| panic!("{name}: script {}", r.script));
            let code = topcat_tcd3::tct::unpack(&scripts.read(&member).unwrap()).unwrap();
            for &o in &r.offsets {
                let op = u16::from_le_bytes([code[o as usize], code[o as usize + 1]]);
                assert_eq!(op, 0, "{name}: {} at {o}", member.stem);
            }
        }
        // Layers past the count in use are free (−1 in word 2).
        let used = st.info[info::LAYERS] as usize;
        assert!(used <= 32, "{name}");
        assert!(
            st.layers[used..].iter().all(|l| l.values[2] == u32::MAX),
            "{name}"
        );
        // The current scene is the last label passed before the saved
        // offset (outside a CALL).
        if st.info[info::CALL_DEPTH] == 0 {
            let labels = scripts.labels().unwrap();
            let last = labels
                .of_script(entry.index as usize)
                .filter(|&(_, offset)| offset <= st.info[info::PC])
                .last()
                .map(|(label, _)| label)
                .unwrap_or_else(|| panic!("{name}: no label before the offset"));
            assert_eq!(Some(st.locals[0]), scene_id(last), "{name}: {last}");
        }
        let thumb = slot.thumbnail.as_ref().expect("thumbnail");
        assert_eq!(h.rest[2], thumb.unpacked_size, "{name}");
        assert_eq!(
            thumb.bgr().unwrap().len(),
            save::THUMB_WIDTH * save::THUMB_HEIGHT * 3
        );
    }
}

#[test]
fn opening_movie_is_mpeg1_video_and_layer_2_audio() {
    use topcat_tcd3::movie;
    let Some(path) = game_file("TITLE.DAT") else {
        return;
    };
    let info = movie::scan(&std::fs::read(path).unwrap()).unwrap();
    assert!(info.end_code);
    assert_eq!(
        info.streams.keys().copied().collect::<Vec<_>>(),
        [0xC0, 0xE0]
    );
    let v = info.video.unwrap();
    assert_eq!((v.width, v.height, v.frame_rate_code), (640, 480, 4));
    assert_eq!(info.pictures, 5531);
    let a = info.audio.unwrap();
    assert_eq!((a.layer, a.sample_rate, a.bit_rate), (2, 44100, 192_000));
    // 5531 pictures at 29.97 fps; FFmpeg (as an oracle) reports 184.555 s
    // for the container, under a frame (33 ms) longer.
    assert!((info.duration().unwrap() - 184.555).abs() < 0.033);
}

#[test]
fn pack_builder_rebuilds_the_shipped_headers_and_indexes() {
    use std::io::{Read, Seek, SeekFrom};
    use topcat_tcd3::pack::{HEADER_SIZE, PackBuilder};
    for &(name, ..) in PACKS {
        let Some(path) = game_file(name) else { return };
        let pack = Pack::open(&path).unwrap();
        let builder = PackBuilder::like(&pack).unwrap();
        let (header, index) = builder.header_and_index().unwrap();
        let mut file = std::fs::File::open(&path).unwrap();
        let mut original = vec![0u8; HEADER_SIZE];
        file.read_exact(&mut original).unwrap();
        assert!(header == original, "{name}: header differs");
        file.seek(SeekFrom::Start(pack.sections()[0].index_offset.into()))
            .unwrap();
        let mut original = Vec::new();
        file.read_to_end(&mut original).unwrap();
        assert_eq!(index.len(), original.len(), "{name}: index size");
        if let Some(at) = index.iter().zip(&original).position(|(a, b)| a != b) {
            panic!("{name}: index differs at {at:#x}");
        }
    }
}

#[test]
fn pack_builder_rewrites_the_script_pack_byte_for_byte() {
    use topcat_tcd3::pack::PackBuilder;
    let Some(path) = game_file("DATA2.TCD") else {
        return;
    };
    let mut pack = Pack::open(&path).unwrap();
    let builder = PackBuilder::like(&pack).unwrap();
    let entries = pack.entries().to_vec();
    let mut out = Vec::new();
    builder
        .write(&mut out, |i| {
            pack.read(&entries[i])
                .map_err(|e| std::io::Error::other(e.to_string()))
        })
        .unwrap();
    assert!(out == std::fs::read(&path).unwrap());
}

#[test]
fn every_file_a_script_names_is_in_a_pack() {
    use std::collections::BTreeSet;
    use topcat_tcd3::Script;

    let mut members = BTreeSet::new();
    for &(name, ..) in PACKS {
        let Some(path) = game_file(name) else { return };
        let pack = Pack::open(&path).unwrap();
        members.extend(pack.entries().iter().map(|e| e.path().to_uppercase()));
    }
    let mut pack = Pack::open(game_file("DATA2.TCD").unwrap()).unwrap();
    let mut refs = 0;
    for entry in pack.entries().to_vec() {
        let code = topcat_tcd3::tct::unpack(&pack.read(&entry).unwrap()).unwrap();
        for r in Script::parse(&code).unwrap().asset_refs() {
            refs += 1;
            assert!(
                members.contains(&r.path().to_uppercase()),
                "{}:{:#x} {} {}",
                entry.name,
                r.offset,
                r.command,
                r.path()
            );
        }
    }
    assert_eq!(refs, 16687);
}
