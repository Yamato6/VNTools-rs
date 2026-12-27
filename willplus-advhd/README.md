# willplus-advhd

Reader and writer for the **`.arc` packs of WillPlus' AdvHD engine**, used
by the **WillPlus edition of CROSS†CHANNEL** (2012) and other WillPlus
games, for its **WIPF pictures** and its **`.wsc` scripts**. Ported from the AdvHD Tools of the Python
[VNTools](https://github.com/Yamato6/VNTools).

| Format | Status |
|---|---|
| `.arc` packs (pictures, scripts, music, sound effects, voices) | ✅ read, list, extract, write; the shipped packs rebuild byte for byte |
| Music, sound effects and voices (Ogg Vorbis), `PNG` pictures | ✅ standard files, extracted as is |
| WIPF pictures (`WIP`, `MSK`, `MOS`), LZSS | ✅ read and write; every picture of the install decodes and re-encodes; same packed bytes as the Python tool |
| Pictures as PNG (masks as transparency) and back | ✅ `images` and `images-pack`, pixel-equal to the Python tool, same `_images.json` |
| `.wsc` scripts | ✅ decrypt, parse, disassemble (same listing as the Python tool), rebuild with relocated jumps; every script rebuilds byte for byte |
| Script text for translation | ⏳ planned |

Format details: [FORMATS.md](FORMATS.md).

## Tests and fuzzing

`cargo test -p willplus-advhd` runs the unit tests. Set `ADVHD_GAME_DIR`
to the game folder (the one with `CROSSCHANNEL.exe`) to add
`tests/game_data.rs`: every pack of the install has the expected types
and member counts, its names sorted and its data in table order, and is
rebuilt and compared with the original byte for byte; every WIPF picture
(835, 1 812 frames) decodes, encodes and decodes back to the same frames;
every script (324) parses to its end, rebuilds byte for byte, and with
every text made longer still parses to the same instructions with every
jump on an instruction.

`fuzz/` has `arc`, `wipf` and `wsc` targets for [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz)
(needs a nightly toolchain):

```sh
cd willplus-advhd/fuzz
cargo +nightly fuzz run arc
```

On Windows the targets are built with AddressSanitizer and need
`clang_rt.asan_dynamic-x86_64.dll` on `PATH`; it ships with Visual Studio
in `VC\Tools\MSVC\<version>\bin\Hostx64\x64`.

## Command line

```sh
vntools advhd list    "<game>/Chip.arc" --filter txt
vntools advhd extract "<game>/Rio.arc" --output extracted/Rio
vntools advhd pack    extracted/Rio --output Rio.arc
vntools advhd images  "<game>" --output png --resume
vntools advhd images-pack "<game>/Chip_T.arc" png --output Chip_T.arc
vntools advhd audio   "<game>" --output sound
vntools advhd disasm  "<game>/Rio.arc" --output listing
```

`extract` writes each member unchanged as `NAME.ext` (the type in lower
case). `pack` packs every `NAME.ext` file of a folder, skipping files that
start with `_`; types are sorted alphabetically and names by their
Shift-JIS bytes, as in the game's packs, so an unchanged folder gives an
identical pack. The files are those of the Python tool, so a folder
extracted by either tool repacks with the other. `pack` writes to
`<output>.tmp` and renames it at the end, so a failed run never replaces
a good pack with a broken one.

`images` takes the game folder (every pack but `Rio.arc` and, without
`--audio`, the sound) or one pack, and writes `<output>/<pack>/`:

| Members | Output |
|---------|--------|
| `PNG` + `MSK` | `NAME.png` with transparency |
| `PNG` alone | `NAME.png`, copied unchanged |
| `WIP` (+ `MSK`) | `NAME.png`, or `NAME_000.png`, `NAME_001.png`… for several frames |
| `MSK` alone | `NAME_msk.png` |
| `MOS` | `NAME_mos.png` |
| `ANM`, `TBL`, `TXT`, `MAT` | unchanged |
| `OGG` | unchanged, only with `--audio` |

A mask that does not fit its picture, or is fully transparent
(`CHATWND`), is not applied: the picture is saved opaque and the mask as
`NAME_msk.png`, with a warning; `--no-alpha` does that for every picture.
Finished names go to `_progreso.txt`, so `--resume` continues an
interrupted run; `--workers` sets how many pictures are converted at once
(default half the cores) and `--png-level` the PNG compression.
`_images.json` records the SHA-1 of every PNG written, so `images-pack`
re-encodes only the pictures edited since: the colours into the `PNG`
member or the `WIP` frames, the transparency into the `MSK` mask, keeping
each frame's place and palette. Pictures must keep their size unless
`--allow-resize` is given; if any picture fails, no pack is written. The
files are the Python tool's, so either tool repacks the other's folder,
and both give the same WIPF bytes. `audio` copies the Ogg files of
`Bgm.arc`, `Se.arc` and `Voice.arc`.

`disasm` takes `Rio.arc` or one extracted `.wsc` file and writes
`<output>/<NAME>.txt` for each script: one instruction per line, its
address, its name (`msg`, `msgname`, `choice`, `title`, `if`, `jmp`, or
`op_XX`) and its arguments, strings decoded and quoted, `label_XXXXX:`
where jumps land, and the tail after `end`. The text is the same as the
Python tool's `wsc-strings --listing`.
