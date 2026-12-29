# overflow-lpp

Readers for **Overflow's first engine**, used by **Large PonPon** (1999).
It is the ancestor of OverflowADV2 ([`overflow-adv2`](../overflow-adv2/)):
the pack container and the script VM are different, but several image and
sound codecs are the same, and this crate reuses them from `overflow-adv2`.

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

Format details: [FORMATS.md](FORMATS.md).

[VNRevival](https://github.com/Yamato6/VNRevival) (0.6.0 and later) plays
Large PonPon with this crate through its `vnr-lpp` backend, which follows
FORMATS.md. Its tests play the game from the title to its endings (the
five-heroine route and twelve routes of a walkthrough), so the command
meanings, screens and save rules documented here have been exercised
end to end.

## Command line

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

`extract` writes members as stored. Pack members are padded to 512-byte
sectors, so extracted files may end in a few bytes of padding.

With `--convert`:

* Images become PNG files named after the member (`FUTY.CHAR.png`). Files
  with several pictures get one PNG each: `EA002.PCHR.000.png` for frame
  tables, `CGMODE01.P256.000.png` and `.000_grey.png` for the two palettes
  of a thumbnail, and `ATHR3AEV.CANM.t0_01.png` (track 0, frame 1) for
  overlays. Overlay frames cover only their rectangle; the screen position
  is stored in a `vntools:position` text chunk (`x,y`).
* `.ADP4` becomes 22 050 Hz 16-bit mono WAV (`NAME.ADP4.wav`).
* `.SMFD` becomes a format-0 Standard MIDI File (`NAME.SMFD.mid`).
* Scripts and anything else are copied unchanged.

`disasm` takes `.OBJ` files or a whole `SCRIPT.DAT` and prints one listing
per script (or writes `NAME.OBJ.txt` files with `--output`). Only code
reachable from offset 0 is listed, so the sector padding is left out.

`save` shows a save slot: the script and pc it resumes at, the
playthrough count, the `f`, `b` and `w` variables that are set (global
flags apart), and whether its label in `MAINSYS.INI` (two folders up)
passes the engine's checks, so the slot loads.
Texts are decoded with their control codes shown inline:

```
000073  choice_add 0, (f2731), "出かける"
000104  choice_run (0)
000109  jf 000145, w1 0 ==
000128  text "さて、また出かけるか"
0001da  text "{namechar 3 0}、{name 1}さんっ・・・ごほごほっ"
```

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

`census` reads the three packs of a game folder and prints how often each
instruction and engine command is used, the values each command argument
takes, every asset a script names that is missing from its pack, and the
members no script names (the engine itself opens some of those, such as
menu pictures and transition masks).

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

## Tests with real data

Point `LPP_GAME_DIR` at the install folder (the one that contains
`PACK/`):

```sh
LPP_GAME_DIR="/path/to/LPONPON" cargo test --release -p overflow-lpp
```

They open the three packs and decode every member: all pictures and
frames, every sound and song, and all 241 scripts, and export every
script's text and apply it back. Without the variable,
those tests are skipped.

## Fuzzing

`fuzz/` has one target per reader: `pack`, `graphic` (every picture
format, picked by the first byte), `script` (listing, asset census, text
export, and translating every message into itself), `markup` (the tags
translators edit), `smfd`, `ini` and `save` (slots read back to
the same bytes, and the label written for a slot passes its checks). `.ADP4` sound is the `overflow-adv2`
decoder, fuzzed there. It needs nightly and `cargo-fuzz`, and it is not
part of the workspace:

```sh
cd engines/overflow-lpp/fuzz
cargo +nightly fuzz run script -- -max_total_time=300
```

On Windows MSVC, the AddressSanitizer runtime (`clang_rt.asan_dynamic-x86_64.dll`,
shipped with Visual Studio) must be on `PATH`, or the target exits with
`STATUS_DLL_NOT_FOUND`.
