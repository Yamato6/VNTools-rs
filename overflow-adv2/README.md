# overflow-adv2

Readers for **OverflowADV2**, the engine of early Overflow visual novels
such as **Pure Mail** (2001).

| Format | Status |
|---|---|
| `.DAT` packs (`GRAPHIC`, `SCRIPT`, `SOUND`, `VOICE`) | ✅ read, list, extract |
| LZSS (`DecodeLz`) | ✅ decode |
| `.dib` images | ✅ understood (raw BGR24, bottom-up), no converter yet |
| Other images (`.crgb`, `.char`, `.anim`, …) | ❓ |
| Scripts (`.obj`) | ❓ |
| Audio (`.adp4`, `.adps`) | ❓ |

Format details: [FORMATS.md](FORMATS.md).

## Command line

```sh
vntools adv2 info    "<game>/PACK/GRAPHIC.DAT"
vntools adv2 list    "<game>/PACK/SCRIPT.DAT" --filter start
vntools adv2 extract "<game>/PACK/SCRIPT.DAT" --output extracted/script [--raw]
```

`extract` decompresses LZSS members; `--raw` writes them as stored.

## Tests with real data

Point `ADV2_GAME_DIR` at the install folder (the one that contains
`PACK/`):

```sh
ADV2_GAME_DIR="/path/to/PMAILDVD" cargo test --release -p overflow-adv2
```

Without it, those tests are skipped.
