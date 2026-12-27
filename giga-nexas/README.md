# giga-nexas

Reader and writer for the data of **NeXAS**, GIGA's engine, used by
**マジこい！** (Minato Soft, 2009) and other games. Ported from the NeXAS
Tools of the Python [VNTools](https://github.com/Yamato6/VNTools), which
were made for its sequel, マジこい！S.

| Format | Status |
|---|---|
| `.pac` packs (stored, LZSS, Huffman or zlib members) | ✅ read, list, extract, write; the 14 packs of the install rebuild byte for byte, those with repeated names included; same files as the Python tool |
| `.pac` packs with a plain index (older games) | 🔶 read; not tried on a real one |
| `.fil` masks | ✅ to PNG and back |
| `.spm` sprites | ✅ read to the last byte (parts, areas, animations); put together as PNG, same pixels as the Python tool |
| `.dat` tables | ✅ read, write, to CSV |
| `.nmv` animations | 🔶 frames split into their JPEG (version 4); no real file at hand |

Format details: [FORMATS.md](FORMATS.md).

## Tests and fuzzing

`cargo test -p giga-nexas` runs the unit tests. Set `NEXAS_GAME_DIR` to the
game folder (the one with `まじこい.exe`) and run in release to add
`tests/game_data.rs`: each pack has the expected members, every member
decompresses to its size, the pack is rebuilt and compared with the
original byte for byte, the LZSS encoder gives the shipped bytes, sprites
are read to the end, and masks and tables round trip.

```sh
NEXAS_GAME_DIR="<game>" cargo test --release -p giga-nexas --test game_data
```

`fuzz/` has `pac`, `huffman`, `lzss` and `formats` targets for
[cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz) (needs a nightly
toolchain); see [`criware`](../criware/) for the AddressSanitizer DLL on
Windows.

## Command line

```sh
vntools nexas list    "<game>/System.pac" --filter day
vntools nexas extract "<game>" --output extracted
vntools nexas extract "<game>/System.pac" --output extracted
vntools nexas extract "<game>/Stand.pac" --output extracted --sprites
vntools nexas extract "<game>" --output extracted --only images,data --resume
vntools nexas repack  "<game>/System.pac" extracted --output System.pac
vntools nexas repack  "<game>/System.pac" extracted --patch --output patch.pac
vntools nexas pack    raw/System --like "<game>/System.pac" --output System.pac
vntools nexas pack    my-files --compression zlib --output new.pac
```

`extract` writes to `<output>/<pack>/`. Where a pack repeats a name, the
first member keeps it and the rest get a number (`day10.png`,
`Day10#2.png`). Masks become `<name>.fil.png` unless `--raw` is given.
`_spm` (JSON), `_csv`, `_frames` and, with `--sprites`, `_sprites` are only
to look at: editing them changes nothing. The movies of the game folder are
copied too.

`repack` finds the files edited since `extract` by the SHA-1 kept in
`_files.json` and copies the other members as they are; a deleted file keeps
the original. `--patch` writes the changed members only, `--add-new` adds
the files that are not in the pack, and pictures must keep their size unless
`--allow-resize` is given.

`pack` takes the files as they are, so the folder must come from
`extract --raw`. With `--like` it puts each file back in its place, copies
the unchanged members and adds new files at the end; members whose file is
gone are left out.
