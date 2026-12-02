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
| Music (`.SMFD`) | 🔶 parse, export to MIDI (event encoding inferred from the data) |
| Scripts (`.OBJ`) | ✅ parse, disassemble; 42 of 43 engine commands named |
| Save files, `MAINSYS.INI` | ❓ not yet |

Format details: [FORMATS.md](FORMATS.md).

## Command line

```sh
vntools lpp info    "<game>/PACK/GRAPHIC.DAT"
vntools lpp list    "<game>/PACK/SOUND.DAT" --filter SMFD
vntools lpp extract "<game>/PACK/SCRIPT.DAT" --output extracted/script
vntools lpp extract "<game>/PACK/GRAPHIC.DAT" --output extracted/graphic --convert
vntools lpp extract "<game>/PACK/SOUND.DAT" --output extracted/sound --convert
vntools lpp disasm  "<game>/PACK/SCRIPT.DAT" --output disasm
vntools lpp disasm  extracted/script/START.OBJ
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
Texts are decoded with their control codes shown inline:

```
000073  choice_add 0, (f2731), "出かける"
000104  choice_run (0)
000109  jf 000145, w1 0 ==
000128  text "さて、また出かけるか"
0001da  text "{namechar 3 0}、{name 1}さんっ・・・ごほごほっ"
```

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
`Smfd::to_smf`) and `script` (`Script::parse`, `COMMANDS`).

## Tests with real data

Point `LPP_GAME_DIR` at the install folder (the one that contains
`PACK/`):

```sh
LPP_GAME_DIR="/path/to/LPONPON" cargo test --release -p overflow-lpp
```

They open the three packs and decode every member: all pictures and
frames, every sound and song, and all 241 scripts. Without the variable,
those tests are skipped.
