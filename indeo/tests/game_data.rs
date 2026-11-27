//! Checks against a real movie.
//!
//! Set `INDEO_MOVIE` to an Indeo 5 AVI; without it these tests are
//! skipped, so CI never needs copyrighted data. The fingerprints are those
//! of Pure Mail's opening (`MOVIE/PM01S_I5.AVI` and `MOVIE/PM01L_I5.AVI`),
//! whose frames were checked pixel for pixel against FFmpeg's decoder
//! (see `reference.rs`).

use indeo::{Avi, Decoder, Frame};

/// FNV-1a of the Y, U and V planes.
fn fingerprint(frame: &Frame) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for plane in [&frame.y, &frame.u, &frame.v] {
        for &byte in plane.iter() {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    hash
}

/// (width, frames, fingerprints of frames 0, 1, 700 and the last).
const KNOWN: &[(u32, usize, [u64; 4])] = &[
    (
        320,
        1351,
        [
            0x7d4607ed12c00565,
            0x1b8d74e8643e1f53,
            0x5f97e83d1700f216,
            0xca3d705232a821fa,
        ],
    ),
    (
        640,
        1351,
        [
            0xa60440a06d6f57a5,
            0xd57ecd7ae2652edd,
            0xf34ede33d0b30f75,
            0x7a487bac3d3fe984,
        ],
    ),
];

#[test]
fn decodes_a_whole_movie() {
    let Some(path) = std::env::var_os("INDEO_MOVIE") else {
        eprintln!("INDEO_MOVIE not set, skipping");
        return;
    };
    let mut avi = Avi::open(path).unwrap();
    let video = avi.video().unwrap().clone();
    assert_eq!(&video.codec, b"IV50");
    let audio = avi.audio().unwrap();
    assert!(audio.is_pcm());
    assert_eq!(
        (audio.channels, audio.sample_rate, audio.bits),
        (2, 44100, 16)
    );

    let mut decoder = Decoder::new();
    let count = video.frame_count();
    let mut prints = Vec::new();
    for i in 0..count {
        let frame = decoder.decode(&avi.read_video(i).unwrap()).unwrap();
        assert_eq!(
            (frame.width, frame.height),
            (video.width as usize, video.height as usize)
        );
        if [0, 1, 700, count - 1].contains(&i) {
            prints.push(fingerprint(frame));
        }
    }
    if let Some((_, frames, want)) = KNOWN.iter().find(|k| k.0 == video.width) {
        assert_eq!(count, *frames);
        assert_eq!(prints, want, "frame fingerprints");
    }
    let duration = count as u64 * video.frame_micros();
    let samples = avi.read_audio().unwrap().len() / 4;
    // Picture and sound last the same (90 s) within a frame.
    assert!((samples as u64 * 1_000_000 / 44100).abs_diff(duration) < video.frame_micros());
}
