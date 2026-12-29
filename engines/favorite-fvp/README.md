# favorite-fvp

Reads and writes the data of the **FVP engine** of Favorite (Favorite View
Point System): `.bin` packs, NVSG pictures and the `.hcb` script.

| | |
|---|---|
| **Tried with** | 星空のメモリア -Wish upon a Shooting Star- (HD edition) |
| **Command** | `vntools fvp` |
| **Ported from** | the FVP Tools of the Python [VNTools](https://github.com/Yamato6/VNTools) |

[Format notes](FORMATS.md) · [Commands](#commands) · [Translating](#translating) · [User manual](../../docs/MANUAL.md) · [All engines](../../README.md#supported-engines)

## What it reads

| Format | Status |
|---|---|
| `.bin` packs (music, pictures, sound effects, voices) | ✅ read, list, extract, write; the shipped packs rebuild byte for byte |
| Music and voices (Ogg Vorbis), sound effects (RIFF WAVE) | ✅ standard files, extracted as is |
| NVSG pictures (formats 0–4: BGR, BGRA, frames, grey, mask) | ✅ to PNG and back, with the Python tool's `decode_log.txt`; every picture of the install decodes (two damaged backgrounds with `decode_lenient`) |
| `.hcb` script (bytecode and sysdesc) | ✅ parse, list (`disasm`), write; rebuilds byte for byte, and relocates jumps, calls, `ThreadStart` pointers and the entry point when texts change length |
| Font patch for a character map | ✅ TrueType/OpenType `cmap` (formats 4 and 12) and family rename, as the Python tool's `font-patch`; same mappings and names as fontTools |
| `.hcb` text | ✅ export to PO, check, apply (relocating or fixed size), character map for a patched font, import of the Python tool's text files; same output as the Python rebuild |

## Commands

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

**`extract`** writes each member as `NNNN_<name>`, where `NNNN` is its place in
the pack.

* It adds `.ogg` or `.wav` to sound, but with `--no-ext`.
* `_bininfo.json` keeps every member's name, for `pack`.

**`pack`** packs a folder's files in the order of their `NNNN_`, with the names
of `_bininfo.json`, or the file name without the number.

**`decode`** turns an NVSG picture into a PNG, or every one of a folder.

* Formats 3 and 4 are grey; the frames of format 2 go one below the other.
* For a folder, `decode_log.txt` keeps the headers for `encode`.
* A damaged picture is decoded with a warning.

**`encode`** goes back: for a folder, each PNG with the header that the log
gives.

A new pack is written to `<output>.tmp` and renamed at the end, so a run that
fails never replaces a good one. The files are those of the Python tool: a
folder of either one can be packed with the other.

## Translating

`text` works on the `.hcb` file. The steps are in the
[manual](../../docs/MANUAL.md#translating-a-game); this is what this engine adds:

* **Length.** Any: the code after a longer text is moved. With `--fixed`, every
  text keeps its size instead, padded with spaces or cut.
* **Characters.** Those of Shift-JIS; for others give a
  [character map](../../docs/MANUAL.md#characters-that-the-game-lacks) with `--charmap` and
  make its font with `font-patch`. The game's own is
  `fontfix/mplus-1c-regular.ttf`.

## Tests

```sh
cargo test -p favorite-fvp                                     # without the game
FVP_GAME_DIR="<game>" cargo test --release -p favorite-fvp
```

With the game (the folder with `HoshiMemo_HD.exe`): the twelve packs are read
and rebuilt byte for byte; the 3 494 NVSG pictures decode, and one of each
format goes back to the same pixels; the script is rebuilt, also with longer
texts; and a translation goes through a character map and its font.

**Fuzz targets**: `pack`, `nvsg`, `hcb`, `text` and `font`. How to run them: [Developing](../../docs/DEVELOPING.md#fuzzing).
