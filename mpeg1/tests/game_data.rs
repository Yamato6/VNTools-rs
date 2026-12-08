//! Checks against a real movie.
//!
//! Set `MPEG1_MOVIE` to an MPEG-1 program stream, or `TCD3_GAME_DIR` to
//! the folder of 果てしなく青い、この空の下で…。 (its `TITLE.DAT` is used
//! and the counts below are checked). Without either, these tests are
//! skipped, so CI never needs copyrighted data.

use std::path::PathBuf;

use mpeg1::{PictureType, ps, video};

/// The movie, and whether it is the TOPCAT opening (exact counts known).
fn movie() -> Option<(Vec<u8>, bool)> {
    if let Some(path) = std::env::var_os("MPEG1_MOVIE") {
        return Some((std::fs::read(path).unwrap(), false));
    }
    let dir = std::env::var_os("TCD3_GAME_DIR")?;
    Some((
        std::fs::read(PathBuf::from(dir).join("TITLE.DAT")).unwrap(),
        true,
    ))
}

#[test]
fn every_frame_decodes_in_display_order() {
    let Some((data, topcat)) = movie() else {
        return;
    };
    let streams = ps::elementary_streams(&data).unwrap();
    let summary = video::summary(&streams[&0xE0]);
    let mut shown = Vec::new();
    for frame in mpeg1::video_frames(&data) {
        let frame = frame.unwrap_or_else(|e| panic!("frame {}: {e}", shown.len()));
        shown.push(frame.picture_type);
    }
    assert_eq!(shown.len(), summary.pictures.len());
    for kind in [PictureType::I, PictureType::P, PictureType::B] {
        assert_eq!(
            shown.iter().filter(|&&p| p == kind).count(),
            summary.count(kind)
        );
    }
    if topcat {
        let counts = [PictureType::I, PictureType::P, PictureType::B].map(|k| summary.count(k));
        assert_eq!(counts, [312, 1540, 3679]);
        assert_eq!(summary.gops, 312);
        // Display order: each group shows I B B P B B P … from the second
        // anchor on.
        assert_eq!(&shown[..7], {
            use PictureType::*;
            &[I, B, B, P, B, B, P]
        });
    }
}

#[test]
fn the_sound_decodes_without_gaps() {
    let Some((data, topcat)) = movie() else {
        return;
    };
    let streams = ps::elementary_streams(&data).unwrap();
    let mut decoder = mpeg1::AudioDecoder::new();
    let samples = decoder.push(&streams[&0xC0]).unwrap();
    assert_eq!(decoder.skipped(), 0, "bytes between frames");
    let h = *decoder.header().unwrap();
    assert_eq!(samples.len(), decoder.frames() * 1152 * h.channels());
    assert!(samples.iter().all(|s| s.abs() <= 1.5));
    if topcat {
        assert_eq!((h.layer, h.sample_rate, h.bit_rate), (2, 44100, 192_000));
        assert_eq!(decoder.frames(), 7065);
        // 7065 frames of 1152 samples: 184.555 s, as FFmpeg reports.
        let seconds = (decoder.frames() * 1152) as f64 / 44100.0;
        assert!((seconds - 184.555).abs() < 0.001);
    }
}
