# overflow-lpp

Reads the data of **Overflow's first engine**. It is the ancestor of
OverflowADV2: the packs and the script machine are different, but several
picture and sound formats are the same, and this crate takes them from
[`overflow-adv2`](../overflow-adv2/).

| | |
|---|---|
| **Tried with** | Large PonPon (1999) |
| **Command** | `vntools lpp` |
| **Played by** | [VNRevival](https://github.com/Yamato6/VNRevival) 0.6.0 and later; its tests play the game to its endings |

[Format notes](FORMATS.md) · [Commands](#commands) · [Translating](#translating) · [Library](#library) · [User manual](../../docs/MANUAL.md) · [All engines](../../README.md#supported-engines)

## What it reads

| Format | Status |
|---|---|
| `.DAT` packs (`GRAPHIC`, `SCRIPT`, `SOUND`) | ✅ read, list, extract |
| Images (`.CRGB`, `.BGD`, `.CHAR`, `.PCHR`, `.ICON`, `.CANM`, `.PRGB`, `.P256`, `.ALPF`, `.ALPM`) | ✅ decode, export to PNG |
| Voices and sound effects (`.ADP4`) | ✅ decode, export to WAV |
| Music (`.SMFD`) | ✅ parse, export to MIDI |
| Scripts (`.OBJ`) | ✅ parse, disassemble, census; all 43 engine commands named |
| Script text | ✅ export to PO for translation, check and apply translations |
| `MAINSYS.INI` | ✅ read (settings, default names, fonts, save labels) |
| Save files (`SAVEDATAnn.DAT`) | ✅ read and write (variables, resume point, checksums and the label checks) |

## Commands

```sh
vntools lpp info    "<game>/PACK/GRAPHIC.DAT"
vntools lpp list    "<game>/PACK/SOUND.DAT" --filter SMFD
vntools lpp extract "<game>/PACK/SCRIPT.DAT" --output extracted/script
vntools lpp extract "<game>/PACK/GRAPHIC.DAT" --output extracted/graphic --convert
vntools lpp extract "<game>/PACK/SOUND.DAT" --output extracted/sound --convert
vntools lpp disasm  "<game>/PACK/SCRIPT.DAT" --output disasm
vntools lpp disasm  extracted/script/START.OBJ
vntools lpp census  "<game>"
vntools lpp text export "<game>/PACK/SCRIPT.DAT" --output po --lang es
vntools lpp text check  "<game>/PACK/SCRIPT.DAT" po
vntools lpp save    "<game>/SAVEDATA/SAVEDATA99.DAT"
```

**`extract`** writes members as stored: they are padded to 512-byte sectors, so
files may end in a few bytes of padding. With **`--convert`**:

| Files | Become |
|---|---|
| pictures | PNG named after the member (`FUTY.CHAR.png`), one for each picture of the file |
| … frame tables | `EA002.PCHR.000.png` |
| … thumbnails | `CGMODE01.P256.000.png` and `.000_grey.png`, for their two palettes |
| … overlays | `ATHR3AEV.CANM.t0_01.png` (track 0, frame 1). They cover only their rectangle; its place on the screen is in a `vntools:position` text chunk (`x,y`) |
| `.ADP4` | WAV, 22 050 Hz, 16-bit mono (`NAME.ADP4.wav`) |
| `.SMFD` | a Standard MIDI File of format 0 (`NAME.SMFD.mid`) |
| scripts and the rest | copied unchanged |

**`disasm`** takes `.OBJ` files or a whole `SCRIPT.DAT` and prints a listing of
each script, or writes `NAME.OBJ.txt` files with `--output`. Only code that can
be reached from offset 0 is listed. Texts show their control codes:

```
000073  choice_add 0, (f2731), "出かける"
000104  choice_run (0)
000109  jf 000145, w1 0 ==
000128  text "さて、また出かけるか"
0001da  text "{namechar 3 0}、{name 1}さんっ・・・ごほごほっ"
```

**`save`** shows a save slot: the script and place it resumes at, the
playthrough count, the `f`, `b` and `w` variables that are set, and whether its
label in `MAINSYS.INI` (two folders up) lets the game load it.

**`census`** reads the three packs of a game's folder and prints how often each
instruction and command is used, the values its arguments take, the files that
scripts name and are missing, and those that no script names. The engine itself
opens some of the last ones, such as menu pictures.

## Translating

Translations work like Pure Mail's (see
[overflow-adv2](../overflow-adv2/README.md#translating)): they are meant
for [VNRevival](https://github.com/Yamato6/VNRevival), which applies them
when it loads a script, so they can use any character, not only
Shift-JIS. They are never written back into `SCRIPT.DAT`.

1. Export the text: `vntools lpp text export "<game>/PACK/SCRIPT.DAT"
   --output po --lang es`. This writes one `<script>.po` per script that
   has text (182 files, 11 605 texts). It refuses to overwrite existing
   files unless given `--force`.
2. Translate the `msgstr` of each message with any PO editor (Poedit,
   Lokalize, Weblate, Crowdin, OmegaT) or a text editor. Above each
   message, the editor shows its role (`dialogue`, `speaker` or `choice`)
   and, for dialogue, who says it (`speaker: 【るり香】`; none for
   narration).
3. Check the folder: `vntools lpp text check "<game>/PACK/SCRIPT.DAT" po`.
   It prints the progress of each script and the problems it finds.

Rules:

* Control codes are written as tags in braces. Keep `{name 1}` (the
  hero's name) and `{namechar N I}` (character *I* of name *N*, used for
  stutters); they may move inside the sentence. Formatting tags
  (`{spacing 15}`, `{font 2}`, `{offset -3}`, `{pause 5}`, `{effect 1}`)
  may be kept, moved or dropped.
* Write a literal `{` as `\{` and `\` as `\\`. A misspelled tag
  (`{nombre}`) is reported and the original text is kept.
* The engine wraps lines by itself; there is no line-break code.
* Leave `msgctxt` and `msgid` unchanged: `msgctxt` says where the text
  goes (`common4:000041` is the instruction at offset `0x41` of
  `COMMON4.OBJ`, as `disasm` prints it) and `msgid` lets the checker
  notice a translation made for another version of the game.
* Speaker names live in `define.po` (the `speaker` messages); translate
  them there once.
* Empty and *fuzzy* (needs review) translations are not used; the game
  shows the original text for them.

## Library

```rust
use overflow_lpp::{graphic, Pack, Script};

let mut pack = Pack::open("PACK/GRAPHIC.DAT")?;
let entry = pack.find("FUTY.CHAR").unwrap().clone();
let image = graphic::decode_screen_char(&pack.read(&entry)?)?;
// image: width, height, format (Rgba8), pixels top-down.

let mut scripts = Pack::open("PACK/SCRIPT.DAT")?;
let entry = scripts.find("START.OBJ").unwrap().clone();
let script = Script::parse(&scripts.read(&entry)?)?;
for instruction in &script.instructions {
    println!("{instruction}");
}
```

Modules: `pack` (archive and name keys), `graphic` (`decode_screen_rgb`,
`decode_screen_char`, `FrameTable`, `decode_prgb_frame`, `P256`, `Canm`),
`audio` (`decode_adp4`, `SAMPLE_RATE`), `smfd` (`Smfd::parse`,
`Smfd::to_smf`), `ini` (`MainSys::parse`), `refs` (`asset_refs`: the
members a script asks for), `script` (`Script::parse`, `COMMANDS`, `Text::markup`,
`Text::from_markup`) and `text` (`Speakers`, `analyze`, `export`,
`Translation::load_dir`, `Translation::apply`).

## Tests

```sh
cargo test -p overflow-lpp                                     # without the game
LPP_GAME_DIR="<game>" cargo test --release -p overflow-lpp
```

With the game (the folder with `PACK/`): every picture, frame, sound and song
is decoded, and the 241 scripts are read and their text exported and applied
back.

**Fuzz targets**: `pack`, `graphic`, `script`, `markup`, `smfd`, `ini` and `save`. `.ADP4`
is fuzzed in `overflow-adv2`. How to run them: [Developing](../../docs/DEVELOPING.md#fuzzing).
