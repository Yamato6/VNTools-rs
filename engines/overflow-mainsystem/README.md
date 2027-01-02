# overflow-mainsystem

Reads and writes the data of **MainSystem**, Overflow's modular engine, in its
two generations.

| | |
|---|---|
| **Tried with** | 妹でいこう！ (Imouto de Ikou!, PlentyOfPretty, 2002); サマー・ラディッシュ・バケーション！！ Ver1.1 (Summer Radish Vacation!!, 2004) and サマーラディッシュ２ (Summer Radish Vacation!! 2, 2004), with XML scripts; マジカル★ユニティー (MagicalUNITy, 2003), a quiz game with no scripts; ＬＯＳＴ−Ｍ (LOST-M, 2004), with XML scripts |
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

### マジカル★ユニティー

Same generation as Summer Radish Vacation!! Ver1.1, but with no scripts: the
stages, the scene lines and the quiz rules are code and tables in
`module\M-UNITY.sdll`.

| Format | Status |
|---|---|
| `.cmp` packs (the 妹でいこう！ key) | ✅ read and write |
| Pictures (`.BGD`, `.CGD`, `.CHR`, `.MANP`, ...) | ✅ decode, same readers as 妹でいこう！ |
| Sound and voices (Ogg Vorbis, all in `SOUND.cmp`) | ✅ checked page by page (CRC) |
| Movies `MOVIE\*.avi` (Indeo 5) | ✅ through the [`indeo`](../../codecs/indeo/) crate, with their sound |
| The quiz, `QUIZ/DATA.INI` (`quiz.rs`) | ✅ read, edit and write back byte for byte |
| Stage tables of `M-UNITY.sdll` (`stages.rs`): music, scenes and lines, battles, movies, voices | ✅ read; every name they hold checked against the packs |
| Text and translations (`unity_text.rs`): the quiz and the scene lines | ✅ export to PO, check and apply |
| Game flow, quiz rules, endings | ✅ documented from the module |
| Profile and saves | nothing to read: the game keeps only the screen mode, in the registry |

### ＬＯＳＴ−Ｍ

Runs Summer Radish 2's modules with a newer `MainSystem.dll` and no module of
its own: the title, CG, sound and replay screens are the stock ones. Its
packs use a third key, and its empty patch pack `VOICE000.cmp` is skipped, as
the engine does.

| Format | Status |
|---|---|
| `.cmp` packs (the game's own key) and the patch packs | ✅ read and write |
| Pictures (`.BGD`, `.CGD`, `.CHR`, ...) | ✅ decode, same readers as 妹でいこう！ |
| Sound and voices (Ogg Vorbis) | ✅ checked page by page (CRC) |
| XML scripts | ✅ parse, write back byte for byte, listing; every engine function checked against its handler |
| Text and translations | ✅ export to PO, check and apply; the hero's name is a placeholder, and a renamed hero gets the takes that do not say it |
| Profiles and saves (`SAVE\LOAST-M.INI`, `GLOBAL.DAT`, `LOCALnnnn.DAT`) | ✅ read, edit and write back |
| Movies `opening.mpg` and `spmovie.mpg` | ✅ through the [`mpeg1`](../../codecs/mpeg1/) crate |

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
vntools ms stages  "<game>/module/M-UNITY.sdll"
vntools ms text export "<game>" --output po --lang es   # マジカル★ユニティー: the game folder
```

| Command | What it does |
|---|---|
| `extract --convert` | pictures to PNG, with the mouth frames of `.CGD` and `.CHR` and a listing of each `.MANP` animation |
| `disasm` | a listing of each script, `.scr` or `.xml` |
| `save` | shows saves, read marks and message histories. It only reads |
| `ini` | shows a profile of Summer Radish Vacation!! as the engine reads it |
| `stages` | shows the stage tables of マジカル★ユニティー: music, scenes and their lines, battles, movies and voices |

The crate can also write packs, scripts, saves and profiles; the command line
does not.

## Translating

The PO files are for VNRevival, and are never written back into the game. The
steps are in the [manual](../../docs/MANUAL.md#translating-a-game). In Summer Radish
Vacation!! the messages have the number of their `STR` element as key.

マジカル★ユニティー has no scripts: `text export` and `text check` take its
game folder (the one with `PACK\` and `module\`) and write two files,
`data.po` (499 questions and their answers, keyed `QUIZnnnn/QUESTION` and
`QUIZnnnn/ANSER0` to `3`) and `m-unity.po` (the scene lines and the speakers'
names, keyed by their address in `M-UNITY.sdll`). A question may have three
lines at most; answers and scene lines, one.

## Tests

```sh
cargo test -p overflow-mainsystem                         # without the games
MAINSYSTEM_GAME_DIR="<game>" cargo test --release -p overflow-mainsystem
SUMMER_RADISH_GAME_DIR="<game>" cargo test --release -p overflow-mainsystem
SUMMER_RADISH2_GAME_DIR="<game>" cargo test --release -p overflow-mainsystem
MAGICAL_UNITY_GAME_DIR="<game>" cargo test --release -p overflow-mainsystem
LOST_M_GAME_DIR="<game>" cargo test --release -p overflow-mainsystem
```

The first variable is the folder of 妹でいこう！ with `pack\` and `SAVE\`; the
second, that of Summer Radish Vacation!! with `PACK\` (and `SAVE\`, after a
first run); the third, that of サマーラディッシュ２, whose `PACK\` also holds
its update packs; the fourth, that of マジカル★ユニティー, with `PACK\`,
`module\` and `MOVIE\`; the fifth, that of ＬＯＳＴ−Ｍ, with `PACK\`, `SAVE\`
and the two movies.

**Fuzz targets**: `pack`, `lz`, `graphic`, `script`, `save`, `xml_script`
(`-max_len=16384`), `ini_utf16` (`-max_len=4096`), `xml_save`, and `quiz` and
`stages` (`-max_len=140000`) for マジカル★ユニティー. All but `pack`
and `graphic` also check that the crate reads back what it writes. How to run
them: [Developing](../../docs/DEVELOPING.md#fuzzing).
