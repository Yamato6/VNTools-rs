//! Damaged input must give an error, never a panic.
//!
//! A small mutation fuzzer that runs on stable Rust: the demuxer and both
//! decoders get random bytes and mutated copies of seeds (bit flips,
//! overwritten bytes and words, cuts). With `MPEG1_MOVIE` or
//! `TCD3_GAME_DIR` set, the start of a real movie is added. The `fuzz/`
//! crate has the same targets for `cargo fuzz`.

use std::panic::{self, AssertUnwindSafe};
use std::path::PathBuf;

use mpeg1::{AudioDecoder, VideoDecoder, ps};

/// xorshift64*, so every run tries the same inputs.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

fn mutate(rng: &mut Rng, seed: &[u8]) -> Vec<u8> {
    let mut data = seed.to_vec();
    if data.is_empty() {
        return (0..rng.below(64)).map(|_| rng.next() as u8).collect();
    }
    for _ in 0..1 + rng.below(8) {
        if data.is_empty() {
            data.push(rng.next() as u8);
        }
        let len = data.len();
        match rng.below(6) {
            0 => {
                let at = rng.below(len);
                data[at] ^= 1 << rng.below(8);
            }
            1 => {
                let at = rng.below(len);
                data[at] = rng.next() as u8;
            }
            2 if len >= 4 => {
                let at = rng.below(len - 3);
                let v: u32 = match rng.below(3) {
                    0 => 0,
                    1 => u32::MAX,
                    _ => rng.next() as u32,
                };
                data[at..at + 4].copy_from_slice(&v.to_le_bytes());
            }
            3 => data.truncate(rng.below(len)),
            4 => {
                let at = rng.below(len);
                data[at] = [0, 0xFF, 1, 0xB3][rng.below(4)];
            }
            _ => {
                let extra = rng.below(32);
                data.extend((0..extra).map(|_| rng.next() as u8));
            }
        }
    }
    data
}

/// Runs `reader` on `iterations` inputs from each seed and on random
/// bytes; panics listing how many inputs made it panic.
fn hammer(name: &str, seeds: &[Vec<u8>], iterations: usize, reader: impl Fn(&[u8])) {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15 ^ name.len() as u64);
    let hook = panic::take_hook();
    panic::set_hook(Box::new(|_| {}));
    let mut failures = Vec::new();
    let mut inputs: Vec<Vec<u8>> = seeds.to_vec();
    inputs.push(Vec::new());
    for seed in &inputs {
        for _ in 0..iterations {
            let data = mutate(&mut rng, seed);
            if panic::catch_unwind(AssertUnwindSafe(|| reader(&data))).is_err() {
                failures.push(data);
            }
        }
    }
    panic::set_hook(hook);
    if let Some(first) = failures.first() {
        let head: Vec<String> = first.iter().take(48).map(|b| format!("{b:02x}")).collect();
        panic!(
            "{name}: {} of {} inputs panicked; first ({} bytes) starts {}",
            failures.len(),
            inputs.len() * iterations,
            first.len(),
            head.join(" ")
        );
    }
}

#[test]
#[should_panic(expected = "inputs panicked")]
fn the_harness_reports_panics() {
    hammer("self-check", &[vec![1, 2, 3]], 10, |d| {
        assert!(d.len() > 1000);
    });
}

/// The start of a real movie, if one is configured.
fn real_movie(len: usize) -> Option<Vec<u8>> {
    let path = match std::env::var_os("MPEG1_MOVIE") {
        Some(p) => PathBuf::from(p),
        None => PathBuf::from(std::env::var_os("TCD3_GAME_DIR")?).join("TITLE.DAT"),
    };
    let mut data = std::fs::read(path).ok()?;
    data.truncate(len);
    Some(data)
}

/// The tiny test stream wrapped in one program stream pack and packet.
fn tiny_program_stream() -> Vec<u8> {
    let es = mpeg1::video::tiny_stream();
    let mut s = vec![0, 0, 1, 0xBA, 0x21, 0, 1, 0, 1, 0x80, 0x28, 0x69];
    let mut body = vec![0x0F];
    body.extend_from_slice(&es);
    s.extend_from_slice(&[0, 0, 1, 0xE0, 0, body.len() as u8]);
    s.extend_from_slice(&body);
    s.extend_from_slice(&[0, 0, 1, 0xB9]);
    s
}

#[test]
fn the_demuxer_never_panics() {
    let mut seeds = vec![tiny_program_stream()];
    seeds.extend(real_movie(1 << 16));
    hammer("demux", &seeds, 2000, |d| {
        let _ = ps::units(d).count();
        let _ = ps::elementary_streams(d);
    });
}

#[test]
fn the_video_decoder_never_panics() {
    let mut seeds = vec![mpeg1::video::tiny_stream()];
    if let Some(data) = real_movie(1 << 20) {
        let es = ps::elementary_streams(&data).unwrap();
        // The sequence header, the first I picture and a few P and B.
        seeds.push(es[&0xE0][..es[&0xE0].len().min(200_000)].to_vec());
    }
    let iterations = if seeds.len() > 1 { 60 } else { 3000 };
    hammer("video", &seeds, iterations, |d| {
        let mut decoder = VideoDecoder::new();
        // Feed in two pieces to exercise the buffering too.
        let half = d.len() / 2;
        if decoder.push(&d[..half]).is_ok() && decoder.push(&d[half..]).is_ok() {
            let _ = decoder.finish();
        }
    });
    // The program stream path, whole.
    hammer("frames", &[tiny_program_stream()], 1000, |d| {
        for frame in mpeg1::video_frames(d).take(8).flatten() {
            let _ = frame.to_rgba();
        }
    });
}

#[test]
fn the_audio_decoder_never_panics() {
    // A silent stereo frame and a joint stereo one with some allocations.
    let mut silent = vec![0xFF, 0xFD, 0xA0, 0x04];
    silent.resize(626, 0);
    let mut joint = vec![0xFF, 0xFD, 0xA0, 0x64];
    joint.extend((0..622).map(|i| (i * 37 % 251) as u8));
    let mut seeds = vec![silent, joint];
    if let Some(data) = real_movie(1 << 20) {
        let es = ps::elementary_streams(&data).unwrap();
        seeds.push(es[&0xC0][..es[&0xC0].len().min(8 * 626)].to_vec());
    }
    hammer("audio", &seeds, 1500, |d| {
        let mut decoder = AudioDecoder::new();
        let _ = decoder.push(d);
    });
}
