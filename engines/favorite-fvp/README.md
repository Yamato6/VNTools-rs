# favorite-fvp

Reader and writer for the **`.bin` packs of Favorite's FVP engine**
(Favorite View Point System), used by **星空のメモリア -Wish upon a
Shooting Star-** and other Favorite games, for its **NVSG pictures** and
its **`.hcb` script**.
Ported from the FVP Tools of
the Python [VNTools](https://github.com/Yamato6/VNTools).

| Format | Status |
|---|---|
| `.bin` packs (music, pictures, sound effects, voices) | ✅ read, list, extract, write; the shipped packs rebuild byte for byte |
| Music and voices (Ogg Vorbis), sound effects (RIFF WAVE) | ✅ standard files, extracted as is |
| NVSG pictures (formats 0–4: BGR, BGRA, frames, grey, mask) | ✅ to PNG and back, with the Python tool's `decode_log.txt`; every picture of the install decodes (two damaged backgrounds with `decode_lenient`) |
| `.hcb` script (bytecode and sysdesc) | ✅ parse, list (`disasm`), write; rebuilds byte for byte, and relocates jumps, calls, `ThreadStart` pointers and the entry point when texts change length |
| Font patch for a character map | ✅ TrueType/OpenType `cmap` (formats 4 and 12) and family rename, as the Python tool's `font-patch`; same mappings and names as fontTools |
| `.hcb` text | ✅ export to PO, check, apply (relocating or fixed size), character map for a patched font, import of the Python tool's text files; same output as the Python rebuild |

Format details: [FORMATS.md](FORMATS.md).

## Tests and fuzzing

`cargo test -p favorite-fvp` runs the unit tests. Set `FVP_GAME_DIR` to
the game folder (the one with `HoshiMemo_HD.exe`) to add
`tests/game_data.rs`: every member of the twelve packs is recognised and
read, and every pack is rebuilt and compared with the original byte for
byte; every NVSG picture (3 494, packed and loose) decodes, and the first
of each format in each place encodes back to the same pixels. The script
parses and rebuilds byte for byte, and gives the original back after some
texts are lengthened and restored; its text exports, applies unchanged to
the same file, and a translation through a character map exports back
with its accents. The game's font is patched for a character map.

`fuzz/` has `pack`, `nvsg`, `hcb`, `text` and `font` targets for [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz)
(needs a nightly toolchain):

```sh
cd engines/favorite-fvp/fuzz
cargo +nightly fuzz run pack
```

On Windows the targets are built with AddressSanitizer and need
`clang_rt.asan_dynamic-x86_64.dll` on `PATH`; it ships with Visual Studio
in `VC\Tools\MSVC\<version>\bin\Hostx64\x64`.

## Command line

```sh
vntools fvp list    "<game>/se.bin" --filter 01
vntools fvp extract "<game>/bgm.bin" --output extracted/bgm
vntools fvp extract "<game>/graph_bg.bin" --output extracted/bg --no-ext
vntools fvp extract "<game>/graph_bg.bin" --output extracted/bg --png   # and the pictures in extracted/bg/_png
vntools fvp pack    extracted/bg --output graph_bg.bin
vntools fvp decode  extracted/bg --output png/bg          # every picture, + decode_log.txt
vntools fvp encode  png/bg --output extracted/bg          # headers from png/bg/decode_log.txt
vntools fvp decode  "<game>/graph/gaiji_heart" --output heart.png
vntools fvp encode  heart.png --output gaiji_heart --format 4
vntools fvp disasm  "<game>/Hoshimemo_HD.hcb" --output hoshimemo.txt
vntools fvp disasm  Hoshimemo_HD.hcb --output translated.txt --charmap charmap.txt
vntools fvp text export     "<game>/Hoshimemo_HD.hcb" --output po --lang es
vntools fvp text import-txt "<game>/Hoshimemo_HD.hcb" strings.txt --output po --lang es
vntools fvp text check      "<game>/Hoshimemo_HD.hcb" po --charmap charmap.txt
vntools fvp text apply      "<game>/Hoshimemo_HD.hcb" po --charmap charmap.txt --output Hoshimemo_HD.hcb
vntools fvp font-patch      "<game>/fontfix/mplus-1c-regular.ttf" --charmap charmap.txt --output mplus-1c-es.ttf --name "M+ 1c ES"
```

`extract` writes each member as `NNNN_<name>`, where `NNNN` is its place
in the table, adds `.ogg` or `.wav` to sound (not with `--no-ext`), and
records every file's member name in `_bininfo.json`. `pack` packs the
folder's files in the order of their `NNNN_` prefix, under the names in
`_bininfo.json` (or the file name without the prefix). The files and
`_bininfo.json` are those of the Python tool, so a folder extracted by
either tool repacks with the other. `decode` turns an NVSG picture into a PNG (RGB, RGBA, or grey for formats
3 and 4; the frames of format 2 one below the other). Given a folder, it
decodes every picture in it to `<name>.png` and writes their headers to
`decode_log.txt`; `encode` given a folder encodes every PNG with the
header its line in the log gives, under the name without `.png`. The log
is the Python tool's, so either tool can encode the other's PNG files.
Unlike the Python tool, `decode` keeps the whole name (`graph\x1.0` …
`x2.8` would otherwise all become `x1.png` and `x2.png`) and decodes
format 4. A damaged picture decodes with a warning.

`pack` writes to `<output>.tmp` and
renames it at the end, so a failed run never replaces a good pack with a
broken one.
