# indeo

Movies of old Windows games: an **AVI** reader and an **Intel Indeo
Video 5** (`IV50`) decoder, in safe Rust with no dependencies on codecs
or system libraries.

| Format | Status |
|---|---|
| AVI (RIFF, OpenDML) | ✅ video frames, sound chunks |
| PCM, Microsoft ADPCM sound | ✅ to 16-bit samples (ADPCM bit-exact with FFmpeg on Imouto de Ikou's `OPEN.avi`) |
| Indeo 5 key and inter frames | ✅ decode (bit-exact with FFmpeg on Pure Mail's movies and Imouto de Ikou's `OPEN.avi`) |
| Indeo 5 scalable bands | ❌ not yet |

Format details: [FORMATS.md](FORMATS.md).

## Command line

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

## Tests with real data

```sh
INDEO_MOVIE="/path/to/PMAILDVD/MOVIE/PM01L_I5.AVI" cargo test --release -p indeo
```

Without it, those tests are skipped. `tests/reference.rs` compares every
frame with raw output from another decoder; see the file for how.

## Fuzzing

`fuzz/` has three targets: `avi` (the container, then a few frames and the
sound), `video` (a sequence of packets through one decoder, so that inter
frames meet a reference) and `audio` (Microsoft ADPCM). It needs nightly
and `cargo-fuzz`, and it is not part of the workspace:

```sh
cd codecs/indeo/fuzz
cargo +nightly fuzz run video -- -max_total_time=180 -max_len=262144
```

On Windows MSVC, the AddressSanitizer runtime (`clang_rt.asan_dynamic-x86_64.dll`,
shipped with Visual Studio) must be on `PATH`.
