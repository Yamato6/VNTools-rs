# giga-nexas

Reads and writes the data of **NeXAS**, GIGA's engine.

| | |
|---|---|
| **Tried with** | マジこい！ (Minato Soft, 2009) |
| **Command** | `vntools nexas` |
| **Ported from** | the NeXAS Tools of the Python [VNTools](https://github.com/Yamato6/VNTools), made for its sequel, マジこい！S |

[Format notes](FORMATS.md) · [Commands](#commands) · [Translating](#translating) · [User manual](../../docs/MANUAL.md) · [All engines](../../README.md#supported-engines)

## What it reads

| Format | Status |
|---|---|
| `.pac` packs (stored, LZSS, Huffman or zlib members) | ✅ read, list, extract, write; the 14 packs of the install rebuild byte for byte, those with repeated names included; same files as the Python tool |
| `.pac` packs with a plain index (older games) | 🔶 read; not tried on a real one |
| `.fil` masks | ✅ to PNG and back |
| `.spm` sprites | ✅ read to the last byte (parts, areas, animations); put together as PNG, same pixels as the Python tool |
| `.dat` tables | ✅ read, write, to CSV |
| `.bin` scripts | ✅ read to the last byte (code, strings, variables, scenes), listed and rebuilt byte for byte; same code listing as the Python tool. 🔶 the two-block layout of マジこい！S, not tried on a real one |
| Text for translation | ✅ scripts and tables to PO and back, whole or as a patch pack; imports the Python tool's `.txt` files; same packs as the Python tool |
| `.nmv` animations | 🔶 frames split into their JPEG (version 4); no real file at hand |

## Commands

```sh
vntools nexas list    "<game>/System.pac" --filter day
vntools nexas extract "<game>" --output extracted
vntools nexas extract "<game>/System.pac" --output extracted
vntools nexas extract "<game>/Stand.pac" --output extracted --no-composed
vntools nexas extract "<game>" --output extracted --only images,data --resume
vntools nexas repack  "<game>/System.pac" extracted --output System.pac
vntools nexas repack  "<game>/System.pac" extracted --patch --output patch.pac
vntools nexas pack    raw/System --like "<game>/System.pac" --output System.pac
vntools nexas pack    my-files --compression zlib --output new.pac
vntools nexas disasm  "<game>/Script.pac" --output listing
vntools nexas text export "<game>/Script.pac" --output po --lang es
vntools nexas text check  "<game>/Script.pac" po
vntools nexas text apply  "<game>/Script.pac" po --output Script.pac
vntools nexas text apply  "<game>/Script.pac" po --patch --output patch.pac
```

**`extract`** writes to `<output>/<pack>/`.

* Masks become `<name>.fil.png`, unless `--raw` is given.
* Where a pack repeats a name, the first member keeps it and the rest get a
  number (`day10.png`, `Day10#2.png`).
* The event pictures that are only the part of another that changes are also
  saved complete, drawn on it as the game shows them, in `Visual/_composed`.
  That reads `Visual.dat` and the other pictures from the packs beside. A
  part that a patch pack replaces goes on the base of its own pack.
* Each sprite (`.spm`) is also put together as PNG in `_sprites`, a picture
  per pattern: the body with each of its faces, which the pack keeps apart.
  `--no-composed` leaves out `_sprites` and `_composed`.
* `_spm` (JSON), `_csv`, `_frames`, `_composed` and `_sprites` are only to
  look at: editing them changes nothing. `--no-extras` leaves them out.
* The movies of the game's folder are copied too. They are MPEG-1, which
  [`vntools mpeg`](../../codecs/mpeg1/) reads.

**`repack`** finds the files edited since then by `_files.json` and copies the
other members as they are. A file that was deleted keeps the original.

* `--patch` writes only what changed: see [Patch packs](#patch-packs).
* `--add-new` adds the files that are not in the pack.
* Pictures must keep their size, unless `--allow-resize` is given.

**`pack`** takes the files as they are, so the folder must come from `extract
--raw`. With `--like` each file goes back to its place, the unchanged members
are copied, new files go at the end, and members without a file are left out.

**`disasm`** writes `<name>.bin.txt` for each script: variables, scenes, then
one instruction per line. The whole pack takes 75 MB; `--filter` picks some.

## Patch packs

A patch goes in the game's folder as `Update.pac` to `Update5.pac`.

* Take a number that is free: the game has its own `Update.pac`, and the
  English patch uses 2 to 4.
* Its members replace those of the same name in any other pack, except `Voice2`
  to `Voice4`. The highest number wins.
* Of the members that repeat a name in a pack, the game only loads the first.
  `repack` warns when one of the others (`Day10#2.png`) was edited, and leaves
  it out of a patch, where it would replace the first.

## Translating

`text` works on `Script.pac`, `Config.pac` or one extracted `.bin` or `.dat`.
The steps are in the [manual](../../docs/MANUAL.md#translating-a-game); this is what this
engine adds:

* **Length.** Any, but the game breaks a full line at any letter, not between
  words: break the lines with `@n`, at 56 narrow characters or fewer.
* **Characters.** Those of Shift-JIS; for others (`ñ`, `á`…) use a
  [patched font](../../docs/MANUAL.md#characters-that-the-game-lacks) and `--charmap`.
* **Codes.** After one of voice or face (`@v00250003`, `@h…`) do not start with
  a Latin letter, a digit or `_`, or the game takes it for part of the name.
  `check` reports the codes that differ, but for `@n`. They are listed in the
  [format notes](FORMATS.md).
* **Names** of speakers can be translated freely.
* **`--reference`** adds the text of another version of the pack as comments.

## Tests

```sh
cargo test -p giga-nexas                                     # without the game
NEXAS_GAME_DIR="<game>" cargo test --release -p giga-nexas
```

With the game (the folder with `まじこい.exe`): every member of every pack is
read and each pack is rebuilt byte for byte; sprites are read to the end;
masks, tables and scripts go out and back; and every text is exported, changed
and written back.

**Fuzz targets**: `pac`, `huffman`, `lzss`, `formats` and `text`. `formats`
gets much further with `-max_len=2048`. How to run them: [Developing](../../docs/DEVELOPING.md#fuzzing).
