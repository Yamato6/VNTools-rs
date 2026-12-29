# ares-cs2

Reads and writes the data of **CatSystem2**, the engine of Ares inc.

| | |
|---|---|
| **Tried with** | グリザイアの果実 (Frontwing; the 2024 Full HD edition) |
| **Command** | `vntools cs2` |
| **Ported from** | the CatSystem2 Tools of the Python [VNTools](https://github.com/Yamato6/VNTools) |

[Format notes](FORMATS.md) · [Commands](#commands) · [Translating](#translating) · [User manual](../../docs/MANUAL.md) · [All engines](../../README.md#supported-engines)

## What it reads

| Format | Status |
|---|---|
| `.int` packs, encrypted or not | ✅ read, list, extract, write; the 28 packs of the game and the one of its English patch rebuild byte for byte |
| The game's passphrase | ✅ found in the program or in `config\startup.xml` |
| `.hg3` pictures (`img0000`) | ✅ to PNG and back, one PNG per frame; the 85 142 frames encode to the same streams, and those compared have the Python tool's pixels |
| `.hg3` pictures (`img_jpg`) | ❌ kept as they are; no real file at hand |
| `.cst` scripts | ✅ read to the last byte, listed and rebuilt: same bytes before zlib for the 556 of the game and its patch |
| Text for translation | ✅ messages, speakers' names, scene titles and choices to PO and back, whole or as a patch pack; imports the Python tool's `.txt` files; same scripts as the Python tool |
| Sound (`.ogg`) and movies (`.mpg`, `.wmv`) | plain files, extracted as they are; [`mpeg1`](../../codecs/mpeg1/) reads the `.mpg` |
| `.kcs`, `.fes`, `.kx2`, `.anm`, `.zt` | extracted and packed as they are, not read |

## Commands

```sh
vntools cs2 key     "<game>"
vntools cs2 list    "<game>/image00.int" --filter bg
vntools cs2 extract "<game>" --output extracted
vntools cs2 extract "<game>/image00.int" --output extracted
vntools cs2 extract "<game>" --output extracted --only images,scripts --resume
vntools cs2 repack  "<game>/image00.int" extracted --output image00.int
vntools cs2 repack  "<game>/image00.int" extracted --patch --output update91.int
vntools cs2 pack    raw/config --like "<game>/config.int" --output config.int
vntools cs2 disasm  "<game>/scene.int" --output listing
vntools cs2 text export "<game>/scene.int" --output po --lang es
vntools cs2 text check  "<game>/scene.int" po
vntools cs2 text apply  "<game>/scene.int" po --output scene.int
vntools cs2 text apply  "<game>/scene.int" po --patch --output update91.int
```

**`extract`** writes to `<output>/<pack>/`.

* Pictures become `NAME.png`, or `NAME_00.png`, `NAME_01.png`… if they have
  several frames. `--raw` keeps them as `.hg3`.
* `_files.json` lets `repack` find what was edited.

**`repack`** writes the files edited since then and copies the other members
as they are.

* Pictures must keep their size.
* `--add-new` adds the files that are not in the pack.
* `--patch` writes only what changed: see [Patch packs](#patch-packs).

**`pack`** takes the files as they are, so the folder must come from `extract
--raw`. With `--like` it keeps the order and the encryption of another pack;
without it the pack is not encrypted.

**The passphrase** is read from the program or the settings beside the pack.
For a pack that is elsewhere, give it with `--key`.

## Patch packs

A patch has only the changed members, and goes in the game's folder as
`update00.int` to `update99.int`.

* Take a number that is free; the English patch is `update90.int`.
* Its members replace those of the same name in any other pack.
* The highest number wins.

## Translating

`text` works on `scene.int` or one extracted `.cst`. The steps are in the
[manual](../../docs/MANUAL.md#translating-a-game); this is what this engine adds:

* **Names.** A speaker's name is one message per script. Each message tells
  who speaks it and its voice.
* **Length.** Up to 259 characters per line.
* **Characters.** Those of Shift-JIS; for others (`ñ`, `á`…) use a
  [patched font](../../docs/MANUAL.md#characters-that-the-game-lacks) and `--charmap`.
* **Titles and choices** are cut by the game at the first space: write them as
  `(:The text)`.
* **Codes** (`\@`, `\w0;`…) are listed in the
  [format notes](FORMATS.md#codes-in-texts-). `check` reports those that
  differ.

`check` also reports what cannot be written, texts whose original changed and
what the game would not show whole. `apply` keeps the original of what cannot
be written.

## Tests

```sh
cargo test -p ares-cs2                                     # without the game
CS2_GAME_DIR="<game>" cargo test --release -p ares-cs2
```

With the game (the folder with `Grisaia.exe`): the passphrase is found, each
pack is deciphered and rebuilt byte for byte, every picture is decoded and
encoded again, and every script is rebuilt and its texts exported, changed and
written back.

**Fuzz targets**: `int`, `hg3`, `cst`, `text` and `key`. `hg3` needs
`-max_len=16384` for whole files. How to run them: [Developing](../../docs/DEVELOPING.md#fuzzing).
