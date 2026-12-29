# topcat-tcd3

Reads the data of **TOPCAT's engine with `TCD3` packs**.

| | |
|---|---|
| **Tried with** | 果てしなく青い、この空の下で…。[完全版] (2009) |
| **Command** | `vntools tcd3` |
| **Played by** | [VNRevival](https://github.com/Yamato6/VNRevival) |

[Format notes](FORMATS.md) · [Commands](#commands) · [Translating](#translating) · [User manual](../../docs/MANUAL.md) · [All engines](../../README.md#supported-engines)

## What it reads

| Format | Status |
|---|---|
| `.TCD` packs (`DATA`, `DATA2`, `DATA3`, `DATA4`) | ✅ read, list, extract |
| Images (`.SPD`) | ✅ decode all four methods, export to PNG |
| Music, effects and voices (`.OGG`) | ✅ plain Ogg Vorbis, extracted as is |
| Scripts (`.TCT`) | ✅ unpack, parse and disassemble; interpreter documented |
| Script text | ✅ export to PO for translation, check translations |
| `TITLE.DAT` | ✅ MPEG-1 movie (640×480, Layer II audio); decoded by the [`mpeg1`](../../codecs/mpeg1/README.md) crate (`vntools mpeg`) |
| `AO_VO.TSD` start-up list | ✅ read and write |
| `SAVE\SYSTEM.DAT`, `SAVE\SAVEnnn.DAT` | ✅ read and write; checked against a real slot |

## Commands

```sh
vntools tcd3 info    "<game>/DATA.TCD"
vntools tcd3 list    "<game>/DATA4.TCD" --filter VO\AI
vntools tcd3 extract "<game>/DATA.TCD"  --output extracted/gd --convert
vntools tcd3 extract "<game>/DATA2.TCD" --output extracted/txt --convert
vntools tcd3 extract "<game>/DATA3.TCD" --output extracted/se
vntools tcd3 disasm  "<game>/DATA2.TCD" --output disasm
vntools tcd3 text export "<game>/DATA2.TCD" --output po --lang es
vntools tcd3 text check  "<game>/DATA2.TCD" po
vntools tcd3 save "<game>/SAVE/SYSTEM.DAT"
vntools tcd3 save "<game>/SAVE/SAVE001.DAT" --thumbnail save001.png
vntools tcd3 movie "<game>/TITLE.DAT"
vntools tcd3 census "<game>"
```

| Command | What it does |
|---|---|
| `extract` | writes the members in the folders of the pack (`GD/SYS/…`). `--convert` turns `.SPD` into PNG and `.TCT` into its unpacked bytecode (`.bin`) |
| `disasm` | writes a text file for each script, with labels, command names, arguments, expressions and text. Each line starts with its offset in hex, then its source line number |
| `save` | shows `AO_VO.TSD`, the settings and progress in `SYSTEM.DAT`, or what a slot holds; `--thumbnail` writes the slot's picture. It only reads |
| `movie` | describes the opening movie, which [`vntools mpeg`](../../codecs/mpeg1/) decodes |
| `census` | counts how the scripts use each command, and checks the files they name |

## Translating

Translations are PO files for
[VNRevival](https://github.com/Yamato6/VNRevival), which applies them
when it loads a script, so they can use any character, not only
Shift-JIS. They are never written back into `DATA2.TCD`.

1. Export the text: `vntools tcd3 text export "<game>/DATA2.TCD" --output
   po --lang es`. This writes one `<script>.po` per script that has text
   (645 files, 27 911 texts: 27 517 messages, 93 speaker names, 301
   choices). It refuses to overwrite existing files unless given `--force`.
2. Translate the `msgstr` of each message with any PO editor (Poedit,
   Lokalize, Weblate, Crowdin, OmegaT) or a text editor. Above each
   message, the editor shows its role (`dialogue`, `speaker` or `choice`)
   and, for dialogue, who says it (`speaker: 悠夏`, `ＭＥＳ` for narration)
   and its voice file.
3. Check the folder: `vntools tcd3 text check "<game>/DATA2.TCD" po`. It
   prints the progress of each script and the problems it finds.

Rules:

* A message is its lines joined with line breaks. The original breaks
  lines by hand (about 17 full-width characters in the side window, 28 in
  the wide `EVENT` window); break the translation where it should break.
* `[reading,text]` is ruby (the reading drawn small above the text) and
  `[text]` puts emphasis dots on the text; both may be kept or dropped.
* `@CR` breaks the line and may be kept, moved or dropped; `@FS(n)` …
  `@FSE` changes the font size. The voice (`@TALK`) and the final `@LF`
  (click, new page) are not in the text: they are kept from the original.
  `@LF` inside a message needs a command after it (`@LF@CR`).
* Write a literal `[`, `]`, `@` or `\` as `\[`, `\]`, `\@`, `\\` (and `,`
  inside brackets as `\,`).
* Leave `msgctxt` and `msgid` unchanged: `msgctxt` says where the text
  goes (`s1-r0-01-a:000070` is the record at offset `0x70` of
  `TXT\S1-R0-01-A`, as `disasm` prints it) and `msgid` lets the checker
  notice a translation made for another version of the game.
* Speaker names live in `init.po`; translate them there once. Each name
  also has a `★` variant to translate the same way.
* Empty and *fuzzy* (needs review) translations are not used; the game
  shows the original text for them.

## Tests

```sh
cargo test -p topcat-tcd3                                     # without the game
TCD3_GAME_DIR="<game>" cargo test --release -p topcat-tcd3
```

With the game (the folder with `AO_VO.exe`): the four packs are read whole,
every picture is decoded, every script is read, and the text is exported and
applied back. `tests/robustness.rs` is a small fuzzer on stable Rust; with the
game it starts from its files.

**Fuzz targets**: `spd`, `lz`, `script`, `pack`, `save`, `movie` and `markup`. How to run them: [Developing](../../docs/DEVELOPING.md#fuzzing).
