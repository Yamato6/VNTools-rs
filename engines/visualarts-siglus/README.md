# visualarts-siglus

Reads and writes the data of **SiglusEngine**, of VisualArt's.

| | |
|---|---|
| **Tried with** | 星織ユメミライ Perfect Edition (tone work's, 2017) |
| **Command** | `vntools siglus` |
| **Ported from** | the Siglus Tools of the Python [VNTools](https://github.com/Yamato6/VNTools) |

[Format notes](FORMATS.md) · [Commands](#commands) · [Translating](#translating) · [User manual](../../docs/MANUAL.md) · [All engines](../../README.md#supported-engines)

## What it reads

| Format | Status |
|---|---|
| `Scene.pck` | ✅ read, list, write; the pack of the game is written back byte for byte. The game's key is found from the scenes |
| Compiled scenes | ✅ read whole, listing |
| Text for translation | ✅ messages, names, choices and other texts to PO, and back into `Scene.pck`; imports the Python tool's `.txt` files |
| `.g00` pictures, kinds 0 to 2 | ✅ to PNG and back |
| `.g00` pictures, kind 3 | ✅ to JPEG and back, only with made-up data |
| `.nwa` sound | ✅ to WAV; levels 1 to 5, repeats and 8 bits only with made-up data. Not written ❌ |
| `.ovk` voices, `.omv` movies | ✅ to Ogg. Not written ❌ |
| `Gameexe.dat` | ✅ to text and back |
| `.dbs` tables | ✅ to CSV, only to read |
| WMV, Ogg, fonts, `.gan`, `.tcr` | plain or unknown files, extracted as they are |

## Commands

```sh
vntools siglus detect  "<game>"
vntools siglus list    "<game>" --filter start
vntools siglus findkey "<game>"
vntools siglus extract "<game>" --output extracted
vntools siglus pack    extracted "<game>" --output edited
vntools siglus disasm  "<game>" --output listing
vntools siglus text export "<game>" --output po --lang es
vntools siglus text check  "<game>" po
vntools siglus text apply  "<game>" po --output edited/Scene.pck
```

**`extract`** keeps the folders of the game.

* A picture with regions apart from one another is one PNG. One with regions
  over others is a PNG for each (`NAME_00.png`).
* Many event pictures and sprites come without a face, which is in another
  file. They are also saved complete, with the first face, in `g00/_composed`,
  only to look at. `--no-composed` leaves them out.
* `--resume` goes on with an extraction that was interrupted.

**`pack`** finds the pictures and the `Gameexe.txt` edited since then by
`_files.json`, and writes them as files of the game.

* A picture has to keep its size.
* What is painted outside the regions of the original is lost; `pack` says how
  many pixels were.
* A picture with a palette takes only its colours.

Copy the files over the game's, and keep the originals.

## Translating

`text` works on the game's folder or its `Scene.pck`. The steps are in the
[manual](../../docs/MANUAL.md#translating-a-game); this is what this engine adds:

* **Names.** One message per scene. They are also keys in `Gameexe.dat`:
  `#CHRKOE` has the voice settings by character, and `#NAMAE` the name that is
  shown for another. If a name changes in the scenes, change it there too
  (`Gameexe.txt`, with `extract` and `pack`).
* **Length and characters.** Any that the game's font has. `--charmap` replaces
  those of a patched font.
* **`％Ａ` and `％Ｂ`** are the family and given name of the main character. Keep
  them.
* **`#N`** is a line break on the telephone, whose messages start with the
  sender (`【Marika】`). Keep both as they are: `check` does not look at them.
* **"Compared by the scene"**: a text with this comment is compared with a
  value, such as a day of the week. Translate it only together with the others.
* **`--reference`** adds the text of another `Scene.pck` as comments, such as
  the Japanese under a translation.

## Tests

```sh
cargo test -p visualarts-siglus                                     # without the game
SIGLUS_GAME_DIR="<game>" cargo test --release -p visualarts-siglus
```

With the game (the folder with `SiglusEngine.exe`): the pack is written back
byte for byte, every scene is read and gets longer texts, and pictures, sounds,
voices, movies and tables are read.

**Fuzz targets**: `pck` (with `Gameexe.dat`), `lz`, `scene`, `g00`, `sound` (`.nwa`,
`.ovk` and `.omv`), `dbs` and `text`. How to run them: [Developing](../../docs/DEVELOPING.md#fuzzing).
