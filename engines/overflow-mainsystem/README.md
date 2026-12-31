# overflow-mainsystem

Reads and writes the data of **MainSystem**, Overflow's modular engine, in its
two generations.

| | |
|---|---|
| **Tried with** | 妹でいこう！ (Imouto de Ikou!, PlentyOfPretty, 2002); サマー・ラディッシュ・バケーション！！ Ver1.1 (Summer Radish Vacation!!, 2004) and サマーラディッシュ２ (Summer Radish Vacation!! 2, 2004), with XML scripts |
| **Command** | `vntools mainsystem`, or `vntools ms` |
| **Played by** | [VNRevival](https://github.com/Yamato6/VNRevival) |

[Format notes](FORMATS.md) · [Commands](#commands) · [Translating](#translating) · [User manual](../../docs/MANUAL.md) · [All engines](../../README.md#supported-engines)

## What it reads

### 妹でいこう！

| Format | Status |
|---|---|
| `.CMP` packs | ✅ read and write (LZ members included) |
| Pictures: `.BGD`, `.CGD`, `.CHR`, `.TEXB`, `.ALP`, `.MANP`, `.CMAP` | ✅ decode, with mouth animations and `.MANP` sequences |
| Scripts (`.scr`) | ✅ parse, write back, disassemble; command arguments found by stack tracking |
| Text and translations (`text.rs`) | ✅ export to PO, check and apply |
| Saves, `SYSTEM.BIN`, `.BIT`, message history | ✅ read and write back |
| Opening movie `OPEN.avi` | ✅ through the [`indeo`](../../codecs/indeo/) crate |

### Summer Radish Vacation!! Ver1.1

| Format | Status |
|---|---|
| `.cmp` packs (same format, members in subfolders) | ✅ read and write |
| Pictures (`.BGD`, `.CGD`, ...) | ✅ decode, same readers as 妹でいこう！ |
| Sound and voices (Ogg Vorbis) | ✅ checked page by page (CRC) |
| XML scripts (`xml_script.rs`) | ✅ parse, write back byte for byte, listing; every engine function checked against its handler |
| Text and translations | ✅ export to PO, check and apply (keyed by `STR` number) |
| Profiles: UTF-16 `.INI` members, `SAVE\SMRADISH.INI`, wrapped `ENGINE.INI` (`ini.rs`) | ✅ read, edit and write back |
| Saves `SAVE\GLOBAL.DAT`, `SAVE\LOCALnnnn.DAT` (`xml_save.rs`) | ✅ read and write back; slot titles as the save dialog shows them |
| Opening movie `summer_op.mpg` | ✅ through the [`mpeg1`](../../codecs/mpeg1/) crate |
| Engine behaviour (title, save dialog, popup menu, settings, quick save, back to choice, voices) | ✅ documented from the modules |

## Commands

```sh
vntools ms info    "<game>/PACK/GRAPHIC.cmp"
vntools ms list    "<game>/PACK/SCRIPT.cmp"
vntools ms extract "<game>/PACK/GRAPHIC.cmp" --output extracted/graphic --convert
vntools ms disasm  "<game>/PACK/SCRIPT.cmp" --output disasm
vntools ms text export "<game>/PACK/SCRIPT.cmp" --output po --lang es
vntools ms text check  "<game>/PACK/SCRIPT.cmp" po
vntools ms save    "<game>/SAVE/LOCAL0000.DAT"
vntools ms ini     "<game>/ENGINE.INI"
```

| Command | What it does |
|---|---|
| `extract --convert` | pictures to PNG, with the mouth frames of `.CGD` and `.CHR` and a listing of each `.MANP` animation |
| `disasm` | a listing of each script, `.scr` or `.xml` |
| `save` | shows saves, read marks and message histories. It only reads |
| `ini` | shows a profile of Summer Radish Vacation!! as the engine reads it |

The crate can also write packs, scripts, saves and profiles; the command line
does not.

## Translating

The PO files are for VNRevival, and are never written back into the game. The
steps are in the [manual](../../docs/MANUAL.md#translating-a-game). In Summer Radish
Vacation!! the messages have the number of their `STR` element as key.

## Tests

```sh
cargo test -p overflow-mainsystem                         # without the games
MAINSYSTEM_GAME_DIR="<game>" cargo test --release -p overflow-mainsystem
SUMMER_RADISH_GAME_DIR="<game>" cargo test --release -p overflow-mainsystem
SUMMER_RADISH2_GAME_DIR="<game>" cargo test --release -p overflow-mainsystem
```

The first variable is the folder of 妹でいこう！ with `pack\` and `SAVE\`; the
second, that of Summer Radish Vacation!! with `PACK\` (and `SAVE\`, after a
first run); the third, that of サマーラディッシュ２, whose `PACK\` also holds
its update packs.

**Fuzz targets**: `pack`, `lz`, `graphic`, `script`, `save`, `xml_script`
(`-max_len=16384`), `ini_utf16` (`-max_len=4096`) and `xml_save`. All but `pack`
and `graphic` also check that the crate reads back what it writes. How to run
them: [Developing](../../docs/DEVELOPING.md#fuzzing).
