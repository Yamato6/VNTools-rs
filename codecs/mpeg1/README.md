# mpeg1

Movies of old Windows games: an **MPEG-1 program stream** demuxer and
decoders for **MPEG-1 video** and **MPEG-1 Layer II** sound, in safe Rust
with no dependencies on codecs or system libraries.

| Format | Status |
|---|---|
| Program stream (ISO 11172-1) | ✅ packs, packets, time stamps |
| MPEG-1 video (ISO 11172-2) | ✅ I, P and B pictures, frames in display order (D pictures are not supported) |
| MPEG-1 audio Layer II (ISO 11172-3) | ✅ mono, stereo, joint stereo, dual channel |
| Layers I and III, MPEG-2 | ❌ |

Checked against FFmpeg (used only as an oracle) on the opening movie of
果てしなく青い、この空の下で…。 (5531 pictures and 184.555 s of sound) and
on that of サマー・ラディッシュ・バケーション！！ Ver1.1 (`summer_op.mpg`,
3721 pictures at 8 Mbit/s), and on the three movies of CROSS†CHANNEL,
WillPlus edition (`ccop_a.dat`, `ccop_b.dat`, `ED.dat`, 800×600), and on the
seven of マジこい！ (`Opening.mpg`, 1280×720, and six endings, 800×600), and
on the six `.mpg` of グリザイアの果実 (1024×576).
Format details and results: [FORMATS.md](FORMATS.md).

## Command line

```sh
vntools mpeg info   "<game>/TITLE.DAT"
vntools mpeg frames "<game>/TITLE.DAT" --output frames [--every 30]
vntools mpeg audio  "<game>/TITLE.DAT" --output title.wav
```

## Library

```rust
let data = std::fs::read("TITLE.DAT")?;
for frame in mpeg1::video_frames(&data) {
    let frame = frame?;
    let rgba = frame.to_rgba(); // or frame.y / frame.u / frame.v (4:2:0)
}
if let Some((header, samples)) = mpeg1::audio_samples(&data)? {
    // interleaved f32 in -1.0..1.0; mpeg1::audio::to_i16 for 16-bit
}
```

For playback, `VideoDecoder::push` and `AudioDecoder::push` take the
streams in pieces of any size (for example each packet from
`mpeg1::ps::units`) and return what became ready.

## Tables and credits

The variable-length codes, quantizer matrix and Layer II tables are
written out from the standards. The synthesis window (ISO 11172-3, table
3-B.3) is kept as exact integers: every coefficient is a multiple of
2^-16. The IDCT follows the Independent JPEG Group's `jrevdct.c`; this
software is based in part on the work of the Independent JPEG Group.

## Tests and fuzzing

```sh
TCD3_GAME_DIR="/path/to/AO_VO" cargo test --release -p mpeg1   # or MPEG1_MOVIE=movie.mpg
```

Without either variable, the tests that need a real movie are skipped.
`tests/reference.rs` compares every frame and sample with raw output from
another decoder; see the file for how. `tests/robustness.rs` is a
mutation fuzzer on stable Rust, and `fuzz/` has the same targets for
[cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz)
(`cargo +nightly fuzz run video`; also `demux`, `audio`).
