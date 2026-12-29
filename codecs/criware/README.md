# criware

Reader and writer for **CRI Middleware's `.cpk` packs**, the **`@UTF`
tables** that describe them and **CRILAYLA** compression. CROSS†CHANNEL
-Final Complete- (the Yeti engine, see [`yeti-regista`](../../engines/yeti-regista/))
ships its data this way, as do many other games built on CRIWARE. Ported
from the Yeti Tools of the Python [VNTools](https://github.com/Yamato6/VNTools).

| Format | Status |
|---|---|
| `@UTF` tables (plain or XOR-encrypted) | ✅ read and write; every table of the install writes back byte for byte |
| `.cpk` packs with a TOC or an ITOC | ✅ read, list, extract |
| `.cpk` packs with an ITOC | ✅ write with members replaced; the six packs of the install rebuild byte for byte; same bytes as the Python tool |
| CRILAYLA | ✅ decompress; same output as the Python tool |
| HCA sound | ✅ detected and copied as is |

Format details: [FORMATS.md](FORMATS.md).

## Tests and fuzzing

`cargo test -p criware` runs the unit tests. The checks against the game
are in `engines/yeti-regista/tests/game_data.rs`.

`fuzz/` has `utf`, `cpk` and `crilayla` targets for [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz)
(needs a nightly toolchain):

```sh
cd codecs/criware/fuzz
cargo +nightly fuzz run cpk -- -max_len=65536
```

On Windows the targets are built with AddressSanitizer and need
`clang_rt.asan_dynamic-x86_64.dll` on `PATH`; it ships with Visual Studio
in `VC\Tools\MSVC\<version>\bin\Hostx64\x64`.

## Command line

The packs are read through the engine that uses them:

```sh
vntools yeti list    "<game>/data/sys.cpk"
vntools yeti extract "<game>/data/bg.cpk" --output extracted/bg --ids 0-40
vntools yeti pack    "<game>/data/sys.cpk" extracted/sys --output sys.cpk
```
