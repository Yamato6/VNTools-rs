# topcat-tcd3

Readers for **TOPCAT's engine with `TCD3` packs**, used by
**果てしなく青い、この空の下で…。[完全版]** (2009).

| Format | Status |
|---|---|
| `.TCD` packs (`DATA`, `DATA2`, `DATA3`, `DATA4`) | ✅ read, list, extract |
| Images (`.SPD`) | ✅ decode all four methods, export to PNG |
| Music, effects and voices (`.OGG`) | ✅ plain Ogg Vorbis, extracted as is |
| Scripts (`.TCT`) | ✅ unpack to bytecode; label table read; bytecode not yet decoded |
| `TITLE.DAT` | MPEG-1 movie, identified only |
| `AO_VO.TSD`, saves | not yet decoded |

Format details: [FORMATS.md](FORMATS.md).

## Command line

```sh
vntools tcd3 info    "<game>/DATA.TCD"
vntools tcd3 list    "<game>/DATA4.TCD" --filter VO\AI
vntools tcd3 extract "<game>/DATA.TCD"  --output extracted/gd --convert
vntools tcd3 extract "<game>/DATA2.TCD" --output extracted/txt --convert
vntools tcd3 extract "<game>/DATA3.TCD" --output extracted/se
vntools tcd3 disasm  "<game>/DATA2.TCD" --output disasm
```

Members are written under one folder per pack directory (`GD/SYS/…`).
`--convert` turns `.SPD` into PNG and `.TCT` into its unpacked bytecode
(`.bin`). `disasm` writes one text file per script with labels, command
names, arguments, expressions and text.

## Tests

```sh
TCD3_GAME_DIR="D:/Games/AO_VO" cargo test -p topcat-tcd3
```

Without `TCD3_GAME_DIR` the game-data tests are skipped. With it they open
the four packs, check the counts, directories and member tiling, decode
every image and unpack every script.
