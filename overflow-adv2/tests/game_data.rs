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
