# overflow-adv2

Reads the data of **OverflowADV2**, the engine of early Overflow visual
novels. The one before it is in [`overflow-lpp`](../overflow-lpp/), and the one
after it in [`overflow-adv3`](../overflow-adv3/); both take decoders from here.

| | |
|---|---|
| **Tried with** | Pure Mail (2001), ぷれじゃ〜ボックス (Pleasure Box, 2001, build 201) |
| **Command** | `vntools adv2` |
| **Played by** | [VNRevival](https://github.com/Yamato6/VNRevival) |

[Format notes](FORMATS.md) · [Commands](#commands) · [Translating](#translating) · [Library](#library) · [User manual](../../docs/MANUAL.md) · [All engines](../../README.md#supported-engines)

## What it reads

| Format | Status |
|---|---|
| `.DAT` packs (`GRAPHIC`, `SCRIPT`, `SOUND`, `VOICE`) | ✅ read, list, extract |
| LZSS (`DecodeLz`) | ✅ decode |
| Images (`.crgb`, `.char`, `.anim`, `.img`, `.edg`, `.cgg`, `.cgm`, `.dib`, `.alp*`, `.msk`, `.map`, `.rol`) | ✅ decode, export to PNG |
| Scripts (`.obj`) | ✅ parse, disassemble, engine functions named (except the extras menu) |
| Script text | ✅ export to PO for translation, check and apply translations |
| Audio (`.adp4`, `.adps`) | ✅ decode, export to WAV |
| Pleasure Box extras (`OMAKE\bmp\*.LZ`, Pure Mail Checker `.pmc`) | ✅ unpack, export to PNG and WAV |

## Commands

```sh
vntools adv2 info    "<game>/PACK/GRAPHIC.DAT"
vntools adv2 list    "<game>/PACK/SCRIPT.DAT" --filter start
vntools adv2 extract "<game>/PACK/SCRIPT.DAT" --output extracted/script [--raw]
vntools adv2 extract "<game>/PACK/GRAPHIC.DAT" --output extracted/graphic --png
vntools adv2 extract "<game>/PACK/SOUND.DAT" --output extracted/sound --wav
vntools adv2 convert extracted/graphic/TITL01.IMG extracted/graphic/mouse.anim --output png
vntools adv2 disasm "<game>/PACK/SCRIPT.DAT" --output disasm
vntools adv2 disasm extracted/script/start.obj
vntools adv2 text export "<game>/PACK/SCRIPT.DAT" --output po --lang es
vntools adv2 text check  "<game>/PACK/SCRIPT.DAT" po
vntools adv2 pmc "<game>/OMAKE/pmc/"*.pmc --output pmc
```

**`extract`** undoes the compression of the members; `--raw` writes them as
stored. **`convert`** does the same as `--png` and `--wav` for files already
extracted.

* **Pictures** (`--png`) keep their original extension (`HIRO03_1.cgg.png`), as
  several formats share a name.
* **Animations** give a PNG for each frame: `NAME.anim.t00_1.png` (track 0,
  slot 1) for overlays and `NAME.anim.003.png` for sequences. Overlays cover
  only their rectangle; its place on the screen is in a `vntools:position` text
  chunk (`x,y`).
* **Sound** (`--wav`) becomes 16-bit WAV at 44 100 Hz, or at 22 050 Hz in
  build 201.
* **Music** (`.adps`) is the intro followed by the loop, which is marked in a
  `smpl` chunk so that players can repeat it.

**`disasm`** takes `.obj` files or a whole `SCRIPT.DAT` and prints a listing of
each script, or writes `NAME.obj.txt` files with `--output`. Strings are shown
in place, jumps land on `Lnnnn:` labels, and the engine's functions have their
names (`sys 0x01 message, 0`).

**`pmc`** unpacks the Pure Mail Checker characters of ぷれじゃ〜ボックス: a
folder for each file, with `picture.png`, the voices (`NN_<event>.wav`) and
`lines.txt`.

**`save`** shows the save state of build 201: flags, and what was read and
chosen.

## Translating

Translations are meant for [VNRevival](https://github.com/Yamato6/VNRevival),
which loads them as a mod and shows them in place of the original text
(see [its manual](https://github.com/Yamato6/VNRevival/blob/main/docs/MANUAL.md#translations)
for how to package and install one).
Translations are never written back into `SCRIPT.DAT`, so they can use
any character (`á`, `ñ`, `ü`...), not only Shift-JIS.

1. Export the text: `vntools adv2 text export "<game>/PACK/SCRIPT.DAT"
   --output po --lang es`. This writes one `<script>.po` per script (382
   files, 86 561 texts for Pure Mail). It refuses to overwrite existing
   files unless given `--force`.
2. Translate the `msgstr` of each message with any PO editor (Poedit,
   Lokalize, Weblate, Crowdin, OmegaT) or a text editor. Above each
   message, the editor shows its role (`dialogue`, `choice`, `speaker`,
   `chat`, `mail`, `letter`, `label`, `date`, `clock`, `history`,
   `chapter`) and, for dialogue, who says it.
3. Check the folder: `vntools adv2 text check "<game>/PACK/SCRIPT.DAT"
   po`. It prints the progress of each script and the problems it finds.

Rules:

* Keep the placeholders: `$M0` is the hero's family name, `$N0` his given
  name and `$H0` his chat handle. They may move inside the sentence.
* `\n` (shown as a backslash and `n`) is a line break in chat, mail and
  labels. A line break typed in the editor works the same way.
* Leave `msgctxt` and `msgid` unchanged: `msgctxt` says where the text
  goes (`hiro01:35` is pool entry 35 of `hiro01.obj`) and `msgid` lets the
  checker notice a translation made for another version of the game.
* Empty and *fuzzy* (needs review) translations are not used; the game
  shows the original text for them.

## Library

```rust
use overflow_adv2::{graphic, Pack};

let mut pack = Pack::open("PACK/GRAPHIC.DAT")?;
let entry = pack.find("TITL01.IMG").unwrap().clone();
let data = pack.read(&entry)?;
for picture in graphic::decode(&entry.name, &data)? {
    // picture.image: width, height, format (Rgb8 / Rgba8 / Gray8),
    // pixels top-down.
}
```

The codecs can also be used on their own: `image::decode_crgb`,
`image::decode_char`, `image::decode_bgr`, `image::decode_gray`,
`anim::Anim`, `audio::decode_adp4`, `audio::decode_adps`,
`script::Script::parse` and `script::disassemble`.

Translations (`text`): `text::Library::from_scripts` learns which
parameters of the shared functions are text, `text::analyze` lists a
script's translatable strings, `text::export` builds its PO catalog, and
`text::Translation` loads a folder of PO files and applies it to a parsed
script (`Script::text` then returns the translation):

```rust
use overflow_adv2::text::{Library, Translation};

let library = Library::from_scripts(&all_scripts);
let (translation, problems) = Translation::load_dir("mods/es".as_ref())?;
let (progress, issues) = translation.apply("hiro01.obj", &mut script, &library);
```

## Tests

```sh
cargo test -p overflow-adv2                                     # without the game
ADV2_GAME_DIR="<game>" cargo test --release -p overflow-adv2
```

With Pure Mail (the folder with `PACK/`), or ぷれじゃ〜ボックス in
`PBOX_GAME_DIR`, they read the real install.

**Fuzz targets**: `pack` (both layouts), `lzss`, `lzfile`, `image`, `audio`,
`script`, `save` and `pmc`. How to run them: [Developing](../../docs/DEVELOPING.md#fuzzing).
