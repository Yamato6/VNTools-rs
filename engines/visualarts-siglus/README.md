# visualarts-siglus

Reader and writer for the data of **SiglusEngine** (VisualArt's), the engine
of **星織ユメミライ Perfect Edition** (tone work's, 2017) and many other games.
Ported from the Siglus Tools of the Python
[VNTools](https://github.com/Yamato6/VNTools).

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

Format details: [FORMATS.md](FORMATS.md).

## Tests and fuzzing

`cargo test -p visualarts-siglus` runs the unit tests. Set `SIGLUS_GAME_DIR`
to the game folder (the one with `SiglusEngine.exe`) and run in release to add
`tests/game_data.rs`: the pack is written back and compared byte for byte,
every scene is read and gets longer texts, and pictures, sounds, voices,
movies and tables are read.

```sh
SIGLUS_GAME_DIR="<game>" cargo test --release -p visualarts-siglus --test game_data
```

`fuzz/` has `pck` (with `Gameexe.dat`), `lz`, `scene`, `g00`, `sound` (`.nwa`,
`.ovk` and `.omv`), `dbs` and `text` targets for
[cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz) (needs a nightly
toolchain); see [`criware`](../../codecs/criware/) for the AddressSanitizer DLL on
Windows. The first byte of the input of all but `text` chooses between a file
and the parts to build one from. Use `-max_len=16384` for whole files.

## Command line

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

`extract` keeps the folders of the game. A picture with regions apart from one
another is one PNG, and one with regions over others is a PNG for each
(`NAME_00.png`). Many event pictures and sprites come without a face, which is
in another file; they are also saved complete, with the first face, in
`g00/_composed`, only to look at: `--no-composed` leaves them out. `--resume`
goes on with an extraction that was interrupted.

`pack` finds the pictures and the `Gameexe.txt` edited since then by
`_files.json`, and writes them as files of the game. A picture has to keep its
size. What is painted outside the regions of the original is lost, and `pack`
says how many pixels were. One with a palette takes only its colours.

`text export` writes `<scene>.po` for each scene, with who speaks each message
and its voice. A name is one message per scene. `--reference` adds, as
comments, the text of another `Scene.pck`, such as the Japanese under a
translation. `import-txt` fills it with the Python tool's text files.
`apply` writes the whole pack. A translation may have any length and any
character that the game's font has; `--charmap` replaces those of a patched
font.

Before translating:

- `％Ａ` and `％Ｂ` are the family and given name of the main character, and
  `#N` a line break on the telephone, whose messages start with the sender
  (`【Marika】`). Keep them as they are; `check` does not look at them.
- The names of the speakers are also keys in `Gameexe.dat`: `#CHRKOE` has the
  voice settings by character, and `#NAMAE` the name that is shown for another.
  If a name changes in the scenes, change it there too (`Gameexe.txt`, with
  `extract` and `pack`).
- A text with the comment "compared by the scene" is compared with a value,
  such as a day of the week. Translate it only together with the others.

Copy the files written over the game's, and keep the originals.
