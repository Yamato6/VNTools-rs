//! Compares decoded frames and sound with raw output from another decoder.
//!
//! `MPEG1_MOVIE` is an MPEG-1 program stream; `MPEG1_VIDEO_REF` the same
//! movie as raw 4:2:0 frames and `MPEG1_AUDIO_REF` its sound as 32-bit
//! float samples, for example from FFmpeg:
//!
//! ```sh
//! ffmpeg -idct int -flags +bitexact -i TITLE.DAT -f rawvideo -pix_fmt yuv420p video.yuv
//! ffmpeg -c:a mp2float -i TITLE.DAT -f f32le audio.f32
//! MPEG1_MOVIE=TITLE.DAT MPEG1_VIDEO_REF=video.yuv MPEG1_AUDIO_REF=audio.f32 \
//!     cargo test --release -p mpeg1 --test reference -- --ignored --nocapture
//! ```
//!
//! MPEG-1 does not fix the IDCT to the bit, so pictures may differ in the
//! last bit. FFmpeg's `int` IDCT is the same algorithm as this crate's
//! but takes shortcuts for sparse blocks with separately rounded
//! constants; the differences are rare and small (see `FORMATS.md`), and
//! the test bounds them.

use std::io::Read;

#[test]
#[ignore = "needs MPEG1_MOVIE and MPEG1_VIDEO_REF"]
fn frames_match_the_reference() {
    let movie = std::fs::read(std::env::var("MPEG1_MOVIE").expect("MPEG1_MOVIE")).unwrap();
    let path = std::env::var("MPEG1_VIDEO_REF").expect("MPEG1_VIDEO_REF");
    let mut reference = std::io::BufReader::new(std::fs::File::open(path).unwrap());
    let mut want = Vec::new();
    let (mut frames, mut samples, mut differ, mut peak) = (0, 0u64, 0u64, 0);
    let mut worst_psnr = f64::INFINITY;
    for frame in mpeg1::video_frames(&movie) {
        let frame = frame.unwrap_or_else(|e| panic!("frame {frames}: {e}"));
        let ours = [frame.y, frame.u, frame.v].concat();
        want.resize(ours.len(), 0);
        reference
            .read_exact(&mut want)
            .unwrap_or_else(|_| panic!("the reference ends before frame {frames}"));
        let mut squares = 0u64;
        for (&a, &b) in ours.iter().zip(&want) {
            let d = (i32::from(a) - i32::from(b)).unsigned_abs();
            peak = peak.max(d);
            differ += u64::from(d != 0);
            squares += u64::from(d * d);
        }
        if squares > 0 {
            let mse = squares as f64 / ours.len() as f64;
            worst_psnr = worst_psnr.min(10.0 * (255.0 * 255.0 / mse).log10());
        }
        samples += ours.len() as u64;
        frames += 1;
    }
    let mut rest = Vec::new();
    reference.read_to_end(&mut rest).unwrap();
    assert!(rest.is_empty(), "the reference has more frames");
    eprintln!(
        "{frames} frames: {differ} of {samples} samples differ ({:.4} %), at most by {peak}; \
         worst frame {worst_psnr:.1} dB",
        differ as f64 * 100.0 / samples as f64
    );
    assert!(peak <= 2, "a sample differs by {peak}");
    assert!(worst_psnr >= 60.0, "worst frame {worst_psnr:.1} dB");
    assert!(differ * 1000 < samples, "too many samples differ");
}

#[test]
#[ignore = "needs MPEG1_MOVIE and MPEG1_AUDIO_REF"]
fn sound_matches_the_reference() {
    let movie = std::fs::read(std::env::var("MPEG1_MOVIE").expect("MPEG1_MOVIE")).unwrap();
    let reference =
        std::fs::read(std::env::var("MPEG1_AUDIO_REF").expect("MPEG1_AUDIO_REF")).unwrap();
    let want: Vec<f32> = reference
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
        .collect();
    let (_, ours) = mpeg1::audio_samples(&movie)
        .unwrap()
        .expect("an audio stream");
    assert_eq!(ours.len(), want.len(), "sample count");
    let mut peak = 0f32;
    let mut squares = 0f64;
    for (a, b) in ours.iter().zip(&want) {
        let d = (a - b).abs();
        peak = peak.max(d);
        squares += f64::from(d) * f64::from(d);
    }
    let rms = (squares / ours.len() as f64).sqrt();
    eprintln!(
        "{} samples: largest difference {peak:e}, RMS {rms:e} (16-bit step {:e})",
        ours.len(),
        1.0 / 32768.0
    );
    // Well under one step of 16-bit sound.
    assert!(peak < 1.0 / 32768.0, "largest difference {peak:e}");
}
