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
| Audio (`.adp4`, `.adps`) | ✅ decode, export to WAV |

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

Sounds become 44 100 Hz 16-bit WAV files (`NAME.adp4.wav`, mono). Music
(`.adps`) is written as intro followed by the loop, with the loop marked
in a `smpl` chunk so players that support it can repeat it.

PNG names keep the original extension (`HIRO03_1.cgg.png`) because
several formats share a stem. Each animation frame becomes its own PNG:
`NAME.anim.t00_1.png` (track 0, slot 1) for overlays and
`NAME.anim.003.png` for sequences. Raw overlay frames cover only their
rectangle; the screen position is stored in a `vntools:position` text
chunk (`x,y`).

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

## Tests with real data

Point `ADV2_GAME_DIR` at the install folder (the one that contains
`PACK/`):

```sh
ADV2_GAME_DIR="/path/to/PMAILDVD" cargo test --release -p overflow-adv2
```

Without it, those tests are skipped.
