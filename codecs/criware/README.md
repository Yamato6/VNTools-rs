# criware

Reads and writes the containers of **CRI Middleware**: `.cpk` packs, the
`@UTF` tables that describe them and CRILAYLA compression.

| | |
|---|---|
| **Tried with** | CROSS†CHANNEL -Final Complete-, through [`yeti-regista`](../../engines/yeti-regista/) |
| **Command** | the one of the engine: `vntools yeti` |
| **Ported from** | the Yeti Tools of the Python [VNTools](https://github.com/Yamato6/VNTools) |

[Format notes](FORMATS.md) · [User manual](../../docs/MANUAL.md) · [All engines](../../README.md#supported-engines)

## What it reads

| Format | Status |
|---|---|
| `@UTF` tables (plain or XOR-encrypted) | ✅ read and write; every table of the install writes back byte for byte |
| `.cpk` packs with a TOC or an ITOC | ✅ read, list, extract |
| `.cpk` packs with an ITOC | ✅ write with members replaced; the six packs of the install rebuild byte for byte; same bytes as the Python tool |
| CRILAYLA | ✅ decompress; same output as the Python tool |
| HCA sound | ✅ detected and copied as is |

## Commands

The packs are read through the engine that uses them:

```sh
vntools yeti list    "<game>/data/sys.cpk"
vntools yeti extract "<game>/data/bg.cpk" --output extracted/bg --ids 0-40
vntools yeti pack    "<game>/data/sys.cpk" extracted/sys --output sys.cpk
```

## Tests

`cargo test -p criware` runs the unit tests. Those with the game are in
`engines/yeti-regista/tests/game_data.rs`.

**Fuzz targets**: `utf`, `cpk` (`-max_len=65536`) and `crilayla`. How to run
them: [Developing](../../docs/DEVELOPING.md#fuzzing).
