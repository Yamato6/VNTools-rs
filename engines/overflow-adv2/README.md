# overflow-adv2

Readers for **OverflowADV2**, the engine of early Overflow visual novels
such as **Pure Mail** (2001). Its predecessor, used by Large PonPon (1999),
is covered by [`overflow-lpp`](../overflow-lpp/), which reuses this crate's
`.crgb`, `.char` and `.adp4` decoders.

| Format | Status |
|---|---|
| `.DAT` packs (`GRAPHIC`, `SCRIPT`, `SOUND`, `VOICE`) | ✅ read, list, extract |
| LZSS (`DecodeLz`) | ✅ decode |
| Images (`.crgb`, `.char`, `.anim`, `.img`, `.edg`, `.cgg`, `.cgm`, `.dib`, `.alp*`, `.msk`, `.map`, `.rol`) | ✅ decode, export to PNG |
| Scripts (`.obj`) | ✅ parse, disassemble, engine functions named (except the extras menu) |
| Script text | ✅ export to PO for translation, check and apply translations |
| Audio (`.adp4`, `.adps`) | ✅ decode, export to WAV |
| Pleasure Box extras (`OMAKE\bmp\*.LZ`, Pure Mail Checker `.pmc`) | ✅ unpack, export to PNG and WAV |

Format details: [FORMATS.md](FORMATS.md).

## Command line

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

`extract` decompresses LZSS members; `--raw` writes them as stored.
`--png` converts every image to PNG and `--wav` every sound to WAV; other
members are written unchanged. `convert` does the same for files that
are already extracted.

`disasm` takes `.obj` files or a whole `SCRIPT.DAT` and prints one
listing per script (or writes `NAME.obj.txt` files with `--output`).
Strings from the pool are shown inline, jump targets get `Lnnnn:`
labels, and engine calls with a known purpose are named
(`sys 0x01 message, 0`).

`pmc` unpacks the Pure Mail Checker characters of Pleasure Box: one
folder per file with `picture.png`, the voices (`NN_<event>.wav`) and
`lines.txt`.

`text export` writes the text shown to the player as PO files, one per
script, for translation; `text check` checks a translated folder. See
[Translating](#translating).

Sounds become 44 100 Hz 16-bit WAV files (`NAME.adp4.wav`, mono). Music
(`.adps`) is written as intro followed by the loop, with the loop marked
in a `smpl` chunk so players that support it can repeat it.

PNG names keep the original extension (`HIRO03_1.cgg.png`) because
several formats share a stem. Each animation frame becomes its own PNG:
`NAME.anim.t00_1.png` (track 0, slot 1) for overlays and
`NAME.anim.003.png` for sequences. Raw overlay frames cover only their
rectangle; the screen position is stored in a `vntools:position` text
chunk (`x,y`).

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

## Tests with real data

Point `ADV2_GAME_DIR` at the install folder (the one that contains
`PACK/`):

```sh
ADV2_GAME_DIR="/path/to/PMAILDVD" cargo test --release -p overflow-adv2
```

Without it, those tests are skipped.

## Fuzzing

`fuzz/` has one target per reader: `pack` (both layouts), `lzss`, `lzfile`,
`image` (every graphics format, picked by the first byte), `audio`, `script`
(listing and text export in both builds), `save` and `pmc`. It needs nightly
and `cargo-fuzz`, and it is not part of the workspace:

```sh
cd engines/overflow-adv2/fuzz
cargo +nightly fuzz run pack -- -max_total_time=300
```

On Windows MSVC, the AddressSanitizer runtime (`clang_rt.asan_dynamic-x86_64.dll`,
shipped with Visual Studio) must be on `PATH`, or the target exits with
`STATUS_DLL_NOT_FOUND`.
