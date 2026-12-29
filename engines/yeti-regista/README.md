# yeti-regista

Reads and writes the data of the **Yeti / Regista engine**: its LZSS, pak
containers, XTX textures and `sn.bin` scripts. The `.cpk` packs that hold them
are read by [`criware`](../../codecs/criware/).

| | |
|---|---|
| **Tried with** | CROSS†CHANNEL -Final Complete- (PC, 2014, a port of the Xbox 360 release) |
| **Command** | `vntools yeti` |
| **Ported from** | the Yeti Tools of the Python [VNTools](https://github.com/Yamato6/VNTools) |

[Format notes](FORMATS.md) · [Commands](#commands) · [Translating](#translating) · [User manual](../../docs/MANUAL.md) · [All engines](../../README.md#supported-engines)

## What it reads

| Format | Status |
|---|---|
| `.cpk` packs (pictures, interface, music, sound effects, voices) | ✅ through `criware`: list, extract (CRILAYLA and LZSS undone), repack edited members; the six packs rebuild byte for byte; same files and packs as the Python tool |
| Yeti LZSS (`sys.cpk`, `sn.bin`) | ✅ decompress and compress; same compressed bytes as the Python tool |
| Pak containers | ✅ walked, nested paks included, and rebuilt with leaves replaced; every pak of the game rebuilds to its bytes |
| XTX textures (ARGB8888, ARGB4444, DXT5, Xbox 360 tiling) | ✅ to PNG and back; every texture of the game gives the same pixels as the Python tool, and edited pictures are written in their own format (DXT5 the same bytes as the Python tool) |
| HCA sound (`bgm`, `se`, `vo`) | ✅ extracted as is, as WAV through vgmstream-cli when it is at hand |
| `sn.bin` scripts | ✅ parsed, disassembled (the same listing as the Python tool) and rebuilt with jumps and the headers' entry points moved |
| Movies (`movie\*.wmv`) | — plain Windows Media files outside the packs; not handled |
| Script text for translation | ✅ PO export, check, apply (relocating, or fixed size; script 000 always fixed), character map, import of the Python tool's `.txt` files; applied `sn.bin` byte for byte the Python tool's, apart from the headers' entry points (D26) |

## Commands

```sh
vntools yeti list    "<game>/data/sys.cpk"
vntools yeti extract "<game>/data/sys.cpk" --output extracted/sys
vntools yeti extract "<game>/data/bg.cpk"  --output extracted/bg --ids 0-40,100
vntools yeti pack    "<game>/data/sys.cpk" extracted/sys --output sys.cpk
vntools yeti images  "<game>/data" --output png
vntools yeti images-pack "<game>/data/sys.cpk" png --output sys.cpk
vntools yeti extract "<game>/data/sys.cpk" --output extracted/sys --png
vntools yeti bin-png extracted/sys --output png/sys
vntools yeti xtx     "<game>/data/font48.xtx" --output font48.png --split
vntools yeti audio   "<game>/data" --output audio
vntools yeti disasm  "<game>/data/sn.bin" --output listing
vntools yeti text export     "<game>/data/sn.bin" --output po --lang es
vntools yeti text import-txt "<game>/data/sn.bin" python-text --output po --lang es
vntools yeti text check      "<game>/data/sn.bin" po --charmap charmap.txt
vntools yeti text apply      "<game>/data/sn.bin" po --charmap charmap.txt --output sn.bin
```

| Command | What it writes |
|---|---|
| `extract` | each member decompressed, as `<id>.bin`: the packs have no names. With `--png`, the textures of each one instead |
| `pack` | the original with the `<id>.bin` or `<id>.hca` that differ; those that had LZSS are compressed again |
| `images` | every texture of `bg`, `bgs` and `sys.cpk` as PNG, named after the member and its entries (`00012_003.png`) |
| `images-pack` | the original with the textures whose PNG changed, each in its format and size |
| `bin-png` | the textures of `.bin` files already extracted |
| `xtx` | one texture; `--split` writes each channel of `font48.xtx` apart, with a sheet of glyphs in each |
| `audio` | the `.hca` files, and WAV if `vgmstream-cli` is on the `PATH` or beside `vntools` (`--no-wav` skips it) |
| `disasm` | a listing of each script, `<NNN>.txt` |

* `images` can go on after an interruption (`--resume`), take some members
  (`--ids 0-40,100`) and make several at once (`--workers`).
* `images-pack` writes nothing if a PNG has the wrong size or cannot be read.
  In DXT5 textures only the 4×4 blocks that changed are encoded again.

## Translating

`text` works on `sn.bin`. The steps are in the
[manual](../../docs/MANUAL.md#translating-a-game); this is what this engine adds:

* **Messages** have the key `<NNN>:<n>`: texts, names and choices, with the
  speaker of each one.
* **Length.** Any: the jumps after a longer text, and the entry points of the
  headers, are moved. With `--fixed`, every text keeps its size instead, padded
  with spaces or cut. Script 000, the debug menu, is always written that way.
* **Characters.** Those of Shift-JIS; for others use a
  [patched font](../../docs/MANUAL.md#characters-that-the-game-lacks) and `--charmap`.
* **Codes** start with `%`: `%N` breaks lines.

## Tests

```sh
cargo test -p yeti-regista                                     # without the game
YETI_GAME_DIR="<game>" cargo test --release -p yeti-regista
```

With the game (the folder with `cc.exe` and `data\`): the six packs are rebuilt
byte for byte and every member is read (3.5 GB); every texture and pak goes out
and back to its bytes; every script is rebuilt, also with longer texts; and
every text is exported and applied. The ignored test
`reloc_matches_the_reference` compares with the Python tool: set
`YETI_RELOC_REF` to its decompressed `script-rebuild` output, with `x` added to
every line.

**Fuzz targets**: `lzss`, `xtx`, `script` and `text`. How to run them: [Developing](../../docs/DEVELOPING.md#fuzzing).
