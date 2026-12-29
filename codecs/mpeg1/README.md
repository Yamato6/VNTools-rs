# mpeg1

Movies of old Windows games: an **MPEG-1 program stream** reader and decoders
for **MPEG-1 video** and **Layer II** sound, in safe Rust, without codecs or
system libraries.

| | |
|---|---|
| **Command** | `vntools mpeg` |
| **Compared with** | FFmpeg, used only to check the output |

[Format notes](FORMATS.md) · [User manual](../../docs/MANUAL.md#movies) · [All engines](../../README.md#supported-engines)

## What it reads

| Format | Status |
|---|---|
| Program stream (ISO 11172-1) | ✅ packs, packets, time stamps |
| MPEG-1 video (ISO 11172-2) | ✅ I, P and B pictures, frames in display order (D pictures are not supported) |
| MPEG-1 audio Layer II (ISO 11172-3) | ✅ mono, stereo, joint stereo, dual channel |
| Layers I and III, MPEG-2 | ❌ |

**Tried with** the movies of these games:

| Game | Movies |
|---|---|
| 果てしなく青い、この空の下で…。 | the opening: 5531 pictures and 184.555 s of sound |
| サマー・ラディッシュ・バケーション！！ Ver1.1 | `summer_op.mpg`: 3721 pictures at 8 Mbit/s |
| CROSS†CHANNEL, WillPlus edition | `ccop_a.dat`, `ccop_b.dat`, `ED.dat`: 800×600 |
| マジこい！ | `Opening.mpg`, 1280×720, and six endings, 800×600 |
| グリザイアの果実 | six `.mpg`: 1024×576 |
| 大図書館の羊飼い | `movie.mpg` and `mvop.mpg` |

## Commands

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

## Tests

```sh
cargo test -p mpeg1                                       # without a movie
TCD3_GAME_DIR="<game>" cargo test --release -p mpeg1      # or MPEG1_MOVIE=movie.mpg
```

`tests/reference.rs` compares every frame and sample with the raw output of
another decoder; the file tells how. `tests/robustness.rs` is a small fuzzer on
stable Rust.

**Fuzz targets**: `demux`, `video` and `audio`. How to run them:
[Developing](../../docs/DEVELOPING.md#fuzzing).
