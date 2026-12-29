# buriko-bgi

Reads and writes the data of **BGI / Ethornell** (Buriko General
Interpreter).

| | |
|---|---|
| **Tried with** | 大図書館の羊飼い (August, 2013) |
| **Command** | `vntools bgi` |
| **Ported from** | the BGI Tools of the Python [VNTools](https://github.com/Yamato6/VNTools) |

[Format notes](FORMATS.md) · [Commands](#commands) · [Translating](#translating) · [User manual](../../docs/MANUAL.md) · [All engines](../../README.md#supported-engines)

## What it reads

| Format | Status |
|---|---|
| `.arc` packs | ✅ read, list, extract, write; the 64 packs of the game rebuild byte for byte. `BURIKO ARC20` packs only with made-up data |
| DSC compression | ✅ read and written, about as small as the game's own |
| BSE encryption (later games) | ✅ read, only with made-up data; edited members are written without it |
| `CompressedBG` pictures, versions 1 and 2 | ✅ to PNG; edited ones go back as raw pictures |
| Raw BGI pictures | ✅ to PNG and back; scrambled ones (flag 1) ❌, no real file at hand |
| `bw` sound | ✅ to Ogg and back, without encoding again |
| Scripts (`BurikoCompiledScriptVer1.00`) | ✅ read to the last instruction, listed, and written with other strings; the 232 of the game and the 218 of its English patch |
| Text for translation | ✅ messages, speakers' names and choices to PO and back, in the pack or as loose scripts; imports the Python tool's `.txt` files |
| Movies (`.mpg`) | plain files, extracted as they are; [`mpeg1`](../../codecs/mpeg1/) reads them |
| `BF_Movie` animations (`.bmv`), the engine's programs (`._bp`) | extracted and packed as they are, not read |

## Commands

```sh
vntools bgi list    "<game>/data02400.arc" --filter bg_
vntools bgi extract "<game>" --output extracted
vntools bgi extract "<game>/data02400.arc" --output extracted
vntools bgi repack  "<game>/data02400.arc" extracted --output data02400.arc
vntools bgi pack    my-files --like "<game>/sysgrp.arc" --output sysgrp.arc
vntools bgi join-loops extracted/data05000 --output music
vntools bgi disasm  "<game>/data01000.arc" --output listing
vntools bgi text export "<game>/data01000.arc" --output po --lang es
vntools bgi text check  "<game>/data01000.arc" po
vntools bgi text apply  "<game>/data01000.arc" po --output data01000.arc
vntools bgi text apply  "<game>/data01000.arc" po --loose --output scripts
```

**`extract`** writes to `<output>/<pack>/`.

* Pictures become `NAME.png`, sounds `NAME.ogg`, and the rest loses its
  compression. `--raw` converts nothing.
* The loose files of the game's folder, such as those of a patch, go to
  `<output>/loose_files/`.
* `--resume` goes on with an extraction that was interrupted.

**`repack`** finds the files edited since then by `_files.json` and copies the
other members as they are. Pictures must keep their size. `--add-new` adds the
files that are not in the pack.

**`pack`** takes `.png` files as pictures and `.ogg` files as sounds. With
`--like` it keeps the order and the compressed members of another pack.

**`join-loops`** joins the two parts of each piece of music, `NAME_head`
(played once) and `NAME_loop` (repeated), into one file for listening.

## Translating

`text` works on `data01000.arc` or one extracted script. The steps are in the
[manual](../../docs/MANUAL.md#translating-a-game); this is what this engine adds:

* **Names.** A speaker's name is one message per script. Each message tells
  who speaks it and its voice.
* **Length.** Any.
* **Characters.** Those of Shift-JIS; for others (`ñ`, `á`…) use a
  [patched font](../../docs/MANUAL.md#characters-that-the-game-lacks) and `--charmap`.
* **Marks.** `check` reports the broken ones: `<R reading>word</R>`, and `&` at
  the end.
* **`--reference`** adds the text of another version as comments, such as that
  of the game's folder with a patch.

**In the pack or loose.** The game takes the loose files of its folder before
those in the packs. `apply --loose` writes only the scripts that changed, to
copy there; it does not replace files unless `--force` is given. If a patch has
loose scripts, a translation inside the pack is not seen.

## Tests

```sh
cargo test -p buriko-bgi                                     # without the game
BGI_GAME_DIR="<game>" cargo test --release -p buriko-bgi
```

With the game (the folder with `BGI.exe`): each pack is rebuilt byte for byte,
every picture and sound is read, and every script is read and its texts
exported, changed and written back.

**Fuzz targets**: `arc`, `dsc`, `picture`, `sound`, `script` and `text`. How to run them: [Developing](../../docs/DEVELOPING.md#fuzzing).
