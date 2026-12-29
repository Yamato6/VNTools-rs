# willplus-advhd

Reads and writes the data of WillPlus' **AdvHD engine**: `.arc` packs, WIPF
pictures and `.wsc` scripts.

| | |
|---|---|
| **Tried with** | CROSS†CHANNEL, WillPlus edition (2012) |
| **Command** | `vntools advhd` |
| **Ported from** | the AdvHD Tools of the Python [VNTools](https://github.com/Yamato6/VNTools) |

[Format notes](FORMATS.md) · [Commands](#commands) · [Translating](#translating) · [User manual](../../docs/MANUAL.md) · [All engines](../../README.md#supported-engines)

## What it reads

| Format | Status |
|---|---|
| `.arc` packs (pictures, scripts, music, sound effects, voices) | ✅ read, list, extract, write; the shipped packs rebuild byte for byte |
| Music, sound effects and voices (Ogg Vorbis), `PNG` pictures | ✅ standard files, extracted as is |
| WIPF pictures (`WIP`, `MSK`, `MOS`), LZSS | ✅ read and write; every picture of the install decodes and re-encodes; same packed bytes as the Python tool |
| Pictures as PNG (masks as transparency) and back | ✅ `images` and `images-pack`, pixel-equal to the Python tool, same `_images.json` |
| `.wsc` scripts | ✅ decrypt, parse, disassemble (same listing as the Python tool), rebuild with relocated jumps; every script rebuilds byte for byte |
| Opening and ending movies (`ccop_a.dat`, `ccop_b.dat`, `ED.dat`) | ✅ plain MPEG-1, decoded by the [`mpeg1`](../../codecs/mpeg1/) crate (`vntools mpeg`), checked against FFmpeg |
| Script text for translation | ✅ PO export, check, apply (relocating, or fixed size), character map, import of the Python tool's `.txt` files; applied packs byte for byte the Python tool's |

## Commands

```sh
vntools advhd list    "<game>/Chip.arc" --filter txt
vntools advhd extract "<game>/Rio.arc" --output extracted/Rio
vntools advhd pack    extracted/Rio --output Rio.arc
vntools advhd images  "<game>" --output png --resume
vntools advhd images-pack "<game>/Chip_T.arc" png --output Chip_T.arc
vntools advhd audio   "<game>" --output sound
vntools advhd disasm  "<game>/Rio.arc" --output listing
vntools advhd text export     "<game>/Rio.arc" --output po --lang es
vntools advhd text import-txt "<game>/Rio.arc" python-text --output po --lang es
vntools advhd text check      "<game>/Rio.arc" po --charmap charmap.txt
vntools advhd text apply      "<game>/Rio.arc" po --charmap charmap.txt --output Rio.arc
vntools mpeg frames "<game>/ccop_a.dat" --output frames --every 30
vntools mpeg audio  "<game>/ED.dat" --output ED.wav
```

**`extract`** writes each member unchanged, as `NAME.ext`. **`pack`** packs
every `NAME.ext` of a folder but those that start with `_`, in the order of the
game's packs, so an unchanged folder gives the same pack.

**`images`** takes the game's folder or one pack, and writes to
`<output>/<pack>/`:

| Members | Output |
|---------|--------|
| `PNG` + `MSK` | `NAME.png` with transparency |
| `PNG` alone | `NAME.png`, copied unchanged |
| `WIP` (+ `MSK`) | `NAME.png`, or `NAME_000.png`, `NAME_001.png`… for several frames |
| `MSK` alone | `NAME_msk.png` |
| `MOS` | `NAME_mos.png` |
| `ANM`, `TBL`, `TXT`, `MAT` | unchanged |
| `OGG` | unchanged, only with `--audio` |

* A mask that does not fit its picture, or is fully transparent (`CHATWND`), is
  not applied: it is saved apart, as `NAME_msk.png`, with a warning.
  `--no-alpha` does that for every picture.
* `--resume` goes on with a run that was interrupted (`_progreso.txt`),
  `--workers` sets how many pictures are made at once, and `--png-level` the
  compression.

**`images-pack`** writes the pack with the pictures edited since then, which it
finds by `_images.json`.

* Colours go to the `PNG` or `WIP` member and transparency to the `MSK`. Each
  frame keeps its place and palette.
* Pictures must keep their size, unless `--allow-resize` is given.
* If any picture fails, no pack is written.

**`audio`** copies the Ogg files of `Bgm.arc`, `Se.arc` and `Voice.arc`.

**`disasm`** writes `<output>/<NAME>.txt` for each script: one instruction per
line with its address, its name (`msg`, `msgname`, `choice`, `title`, `if`,
`jmp`, or `op_XX`) and its arguments, and `label_XXXXX:` where jumps land.

Files are written to `<output>.tmp` and renamed at the end, so a run that fails
never replaces a good one. They are those of the Python tool: either one can
pack the other's folders.

## Translating

`text` works on `Rio.arc` or one `.wsc` file. The steps are in the
[manual](../../docs/MANUAL.md#translating-a-game); this is what this engine adds:

* **Messages** have the key `<script>:<n>`, with a comment for names, scene
  titles and choices, and the speaker of each message with a name.
* **Length.** Any: the jumps after a longer text are moved. With `--fixed`,
  every text keeps its size instead, padded with spaces or cut.
* **Characters.** Those of Shift-JIS; for others use a
  [patched font](../../docs/MANUAL.md#characters-that-the-game-lacks) and `--charmap`.
* **Codes** start with `%`: `%K%P` ends every message. Keep them.

## Tests

```sh
cargo test -p willplus-advhd                                     # without the game
ADVHD_GAME_DIR="<game>" cargo test --release -p willplus-advhd
```

With the game (the folder with `CROSSCHANNEL.exe`): every pack is rebuilt byte
for byte; the 835 WIPF pictures go out and back to the same frames; the 324
scripts are rebuilt, also with longer texts; and every text is exported,
translated through a character map and read back.

**Fuzz targets**: `arc`, `wipf`, `wsc` and `text`. How to run them: [Developing](../../docs/DEVELOPING.md#fuzzing).
