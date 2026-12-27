# giga-nexas

Reader and writer for the data of **NeXAS**, GIGA's engine, used by
**マジこい！** (Minato Soft, 2009) and other games. Ported from the NeXAS
Tools of the Python [VNTools](https://github.com/Yamato6/VNTools), which
were made for its sequel, マジこい！S.

| Format | Status |
|---|---|
| `.pac` packs (stored, LZSS, Huffman or zlib members) | ✅ read, list, extract, write; the 14 packs of the install rebuild byte for byte, those with repeated names included; same files as the Python tool |
| `.pac` packs with a plain index (older games) | 🔶 read; not tried on a real one |

Format details: [FORMATS.md](FORMATS.md).

## Tests and fuzzing

`cargo test -p giga-nexas` runs the unit tests. Set `NEXAS_GAME_DIR` to the
game folder (the one with `まじこい.exe`) and run in release to add
`tests/game_data.rs`: each pack has the expected members, every member
decompresses to its size, the pack is rebuilt and compared with the
original byte for byte, and the LZSS encoder gives the shipped bytes.

```sh
NEXAS_GAME_DIR="<game>" cargo test --release -p giga-nexas --test game_data
```

`fuzz/` has `pac`, `huffman` and `lzss` targets for
[cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz) (needs a nightly
toolchain); see [`criware`](../criware/) for the AddressSanitizer DLL on
Windows.

## Command line

```sh
vntools nexas list    "<game>/System.pac" --filter day
vntools nexas extract "<game>" --output extracted
vntools nexas extract "<game>/System.pac" --output extracted
vntools nexas pack    extracted/System --like "<game>/System.pac" --output System.pac
vntools nexas pack    my-files --compression zlib --output new.pac
```

`extract` writes to `<output>/<pack>/`. Where a pack repeats a name, the
first member keeps it and the rest get a number (`day10.png`,
`Day10~2.png`). `pack --like` puts each file back in its place, copies the
unchanged members as they are and adds new files at the end; members whose
file is gone are left out.
