# kirikiri

Reads and writes the data of **KiriKiri 2** (KAG / KAGEX).

| | |
|---|---|
| **Tried with** | ノーブル☆ワークス (Yuzusoft, 2010) |
| **Command** | `vntools krkr` |
| **Ported from** | the KiriKiri Tools of the Python [VNTools](https://github.com/Yamato6/VNTools) |

[Format notes](FORMATS.md) · [Commands](#commands) · [Translating](#translating) · [User manual](../../docs/MANUAL.md) · [All engines](../../README.md#supported-engines)

> **The authors' notice.** Yuzusoft and other makers put a file in their packs
> that asks not to extract them. They are not encrypted, but please respect
> it: use the files only with your own copy of the game, and do not share
> them.

## What it reads

| Format | Status |
|---|---|
| `.xp3` packs | ✅ read, list, extract, write; the 13 packs of the game rebuild byte for byte. Encrypted packs of other games ❌ |
| TLG5 pictures | ✅ to PNG and back |
| TLG6 and TLG0 pictures | ✅ to PNG, only with made-up data; edited ones go back as TLG5 |
| Layered sprites | ✅ composed as PNG |
| PSB data, plain or compressed (`mdf`) | ✅ to JSON, only to read; encrypted ❌ |
| Scene databases (`.sdb`, SQLite) | ✅ read and written, without SQLite |
| Text for translation | ✅ lines, names, choices and titles to PO, and back as a patch pack; imports the Python tool's `.txt` files |
| PNG, Ogg, `.sli`, WMV, fonts, scripts (`.ks`, `.tjs`) | plain files, extracted and packed as they are |

## Commands

```sh
vntools krkr list    "<game>/data.xp3" --filter .tjs
vntools krkr extract "<game>" --output extracted
vntools krkr patch   extracted --output patch4.xp3
vntools krkr pack    extracted/main --like "<game>/main.xp3" --output main.xp3
vntools krkr psb     extracted/video/NAME.psb --output NAME.json
vntools krkr text export "<game>" --output po --lang es --reference
vntools krkr text check  "<game>" po
vntools krkr text apply  "<game>" po --output patch4.xp3
```

**`extract`** writes to `<output>/<pack>/`.

* Pictures become `NAME.png`; PSB data is also written as `NAME.psb.json`. With
  `--raw` nothing is converted.
* Layered sprites are put together in `_composed`: every dress with the first
  face. `--no-composed` leaves them out, and with `--members` those of the
  tables of layers in the list are made.
* `--resume` goes on with an extraction that was interrupted.

**`patch`** finds the files edited since then by `_files.json` and writes them
as a patch, with edited pictures as TLG.

* If the patch exists, its other files are kept: pictures and text can go in
  the same one.
* A patch has no folders: two edited files with one name are an error.

**`pack`** makes a whole pack from a folder. With `--like` it keeps the header,
the order and the stored bytes of another one. The folder must be from
`extract --raw` if the pack has TLG pictures.

## Installing a patch

Copy it to the game's folder with the next free number (`patch4.xp3` after
`patch3.xp3`): the game stops at the first one missing.

## Translating

`text` works on the game's folder, since the text depends on its patches. The
steps are in the [manual](../../docs/MANUAL.md#translating-a-game); this is what this engine
adds:

* **Names.** The characters are in `_names.po`. A name shown instead of the
  character's is one message per script.
* **Length and characters.** Any that the game's font has.
* **`--reference`** adds, as comments, the text without the last patch that
  changes it, such as the Japanese under a translation.
* **`check`** reports texts whose original changed, broken codes and names that
  the game would not find.
* **Once your patch is in the game's folder**, give `--without patch4.xp3` to
  `export` and `check`, to read the text without it. `apply` does not need it.

## Tests

```sh
cargo test -p kirikiri                                     # without the game
KRKR_GAME_DIR="<game>" cargo test --release -p kirikiri
```

With the game (the folder with `nobleworks.exe`): each pack is rebuilt byte for
byte, every picture is read and written back, every PSB is read, and every text
is translated and read again.

**Fuzz targets**: `xp3`, `tlg`, `psb`, `sprite`, `sqlite` and `text`. How to run them: [Developing](../../docs/DEVELOPING.md#fuzzing).
