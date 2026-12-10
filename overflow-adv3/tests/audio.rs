//! Checks of the audio members against a real game install.
//!
//! Set `ADV3_GAME_DIR` to the folder that contains `PACK\`. Without it these
//! tests are skipped, so CI never needs copyrighted data.

use std::path::PathBuf;

use overflow_adv2::audio;
use overflow_adv3::Pack;

/// Mean absolute difference between neighbouring samples relative to the
/// mean amplitude. Real audio is smooth (about 0.1-0.2); a wrong table or
/// nibble order gives noise (above 1).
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
fn snow_radish_every_sound_decodes_and_is_smooth() {
    let Some(dir) = std::env::var_os("ADV3_GAME_DIR") else {
        eprintln!("ADV3_GAME_DIR not set, skipping");
        return;
    };
    let dir = PathBuf::from(dir).join("PACK");
    for (pack_name, ext) in [("SOUND.DAT", "adps"), ("VOICE.DAT", "adp4")] {
        let mut pack = Pack::open(dir.join(pack_name)).unwrap();
        let entries = pack.entries().to_vec();
        let mut rough = Vec::new();
        for entry in &entries {
            assert!(
                entry.name.to_ascii_lowercase().ends_with(ext),
                "{}",
                entry.name
            );
            let data = pack.read(entry).unwrap();
            let r = if ext == "adp4" {
                let samples =
                    audio::decode_adp4(&data).unwrap_or_else(|e| panic!("{}: {e}", entry.name));
                let total = u32::from_le_bytes(data[..4].try_into().unwrap()) as usize;
                assert_eq!(samples.len(), total * 2, "{}", entry.name);
                roughness(samples.iter().copied())
            } else {
                let music =
                    audio::decode_adps(&data).unwrap_or_else(|e| panic!("{}: {e}", entry.name));
                assert!(!music.looped.is_empty(), "{}", entry.name);
                roughness(music.looped.iter().step_by(2).copied())
            };
            if r > 0.6 {
                rough.push((entry.name.clone(), r));
            }
        }
        eprintln!(
            "{pack_name}: {} members, {} rough: {:?}",
            entries.len(),
            rough.len(),
            rough.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>()
        );
        // Header is the same in every file, so a broken decoder would hit most
        // members. Some `se*` effects are noise-like (roughly 0.6-1.0), so only
        // a majority failure is treated as a bug.
        assert!(
            rough.len() * 2 < entries.len(),
            "{pack_name}: {} rough",
            rough.len()
        );
    }
}
