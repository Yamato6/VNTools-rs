# yeti-regista

Reader and writer for the data of the **Yeti/Regista engine**, used by
**CROSS†CHANNEL -Final Complete-** (PC, 2014, a port of the Xbox 360
release): its LZSS and pak containers. The `.cpk` packs that hold them
are read by [`criware`](../criware/). Ported from the Yeti Tools of the
Python [VNTools](https://github.com/Yamato6/VNTools).

| Format | Status |
|---|---|
| `.cpk` packs (pictures, interface, music, sound effects, voices) | ✅ through `criware`: list, extract (CRILAYLA and LZSS undone), repack edited members; the six packs rebuild byte for byte; same files and packs as the Python tool |
| Yeti LZSS (`sys.cpk`, `sn.bin`) | ✅ decompress and compress; same compressed bytes as the Python tool |
| Pak containers | 🔶 detected; pictures inside them come next |
| XTX textures, `sn.bin` scripts, text | not yet |

Format details: [FORMATS.md](FORMATS.md).

## Tests and fuzzing

`cargo test -p yeti-regista` runs the unit tests. Set `YETI_GAME_DIR` to
the game folder (the one with `cc.exe` and `data\`) and run in release to
add `tests/game_data.rs`: each of the six packs has the expected member
count and is rebuilt and compared with the original byte for byte; every
member reads (3.5 GB), with the expected CRILAYLA and LZSS members, every
picture member is a pak or texture and every sound member HCA, and every
LZSS member compresses and decompresses back to itself; `sn.bin`
decompresses to a pak of 353 entries and round trips.

```sh
YETI_GAME_DIR="<game>" cargo test --release -p yeti-regista --test game_data
```

`fuzz/` has an `lzss` target for [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz)
(needs a nightly toolchain); see [`criware`](../criware/) for the pack
targets and the AddressSanitizer DLL on Windows.

## Command line

```sh
vntools yeti list    "<game>/data/sys.cpk"
vntools yeti extract "<game>/data/sys.cpk" --output extracted/sys
vntools yeti extract "<game>/data/bg.cpk"  --output extracted/bg --ids 0-40,100
vntools yeti pack    "<game>/data/sys.cpk" extracted/sys --output sys.cpk
```

`extract` writes each member decompressed as `<id>.bin` (the packs have
no names). `pack` takes the original pack and a folder of `<id>.bin` or
`<id>.hca` files and replaces the members that differ, compressing again
with LZSS those that had it.
