# indeo

Movies of old Windows games: an **AVI** reader and an **Intel Indeo Video 5**
(`IV50`) decoder, in safe Rust, without codecs or system libraries.

| | |
|---|---|
| **Tried with** | the movies of Pure Mail and 妹でいこう！ |
| **Command** | `vntools avi` |

[Format notes](FORMATS.md) · [User manual](../../docs/MANUAL.md#movies) · [All engines](../../README.md#supported-engines)

## What it reads

| Format | Status |
|---|---|
| AVI (RIFF, OpenDML) | ✅ video frames, sound chunks |
| PCM, Microsoft ADPCM sound | ✅ to 16-bit samples (ADPCM bit-exact with FFmpeg on Imouto de Ikou's `OPEN.avi`) |
| Indeo 5 key and inter frames | ✅ decode (bit-exact with FFmpeg on Pure Mail's movies and Imouto de Ikou's `OPEN.avi`) |
| Indeo 5 scalable bands | ❌ not yet |

## Commands

```sh
vntools avi info   "<game>/MOVIE/PM01L_I5.AVI"
vntools avi frames "<game>/MOVIE/PM01L_I5.AVI" --output frames [--every 15]
vntools avi audio  "<game>/MOVIE/PM01L_I5.AVI" --output pm01.wav
```

## Library

```rust
use indeo::{Avi, Decoder};

let mut avi = Avi::open("MOVIE/PM01L_I5.AVI")?;
let video = avi.video().unwrap().clone();
let mut decoder = Decoder::new();
for i in 0..video.frame_count() {
    let frame = decoder.decode(&avi.read_video(i)?)?;
    let rgba = frame.to_rgba(); // or frame.y / frame.u / frame.v (4:1:0)
}
let audio = avi.audio().unwrap().clone();
let samples = audio.decode(&avi.read_audio()?)?; // interleaved i16
```

## Tables

The codec's fixed tables (Huffman codebooks, run/value maps,
dequantization) were read from Intel's own `ir50_32.dll` with
[`tools/extract_tables.py`](tools/extract_tables.py); the DLL is not
part of this repository.

## Tests

```sh
cargo test -p indeo                                       # without a movie
INDEO_MOVIE="<game>/MOVIE/PM01L_I5.AVI" cargo test --release -p indeo
```

`tests/reference.rs` compares every frame with the raw output of another
decoder; the file tells how.

**Fuzz targets**: `avi` (the container, then some frames and the sound),
`video` (several packets through one decoder; use `-max_len=262144`) and
`audio`. How to run them: [Developing](../../docs/DEVELOPING.md#fuzzing).
