# overflow-mainsystem

Readers for Overflow's modular **MainSystem** engine, used by
**妹でいこう！** (Imouto de Ikou!, PlentyOfPretty, 2002).

| Format | Status |
|---|---|
| `.CMP` packs | ✅ read and write (LZ members included) |
| Pictures: `.BGD`, `.CGD`, `.CHR`, `.TEXB`, `.ALP`, `.MANP`, `.CMAP` | ✅ decode, with mouth animations and `.MANP` sequences |
| Scripts (`.scr`) | ✅ parse, write back, disassemble; command arguments found by stack tracking |
| Text and translations (`text.rs`) | ✅ export to PO, check and apply |
| Saves, `SYSTEM.BIN`, `.BIT`, message history | ✅ read and write back |
| Opening movie `OPEN.avi` | ✅ through the [`indeo`](../indeo/) crate |

Format details, with the engine addresses they come from:
[FORMATS.md](FORMATS.md).

## Testing

The game-data tests read the real install. Set `MAINSYSTEM_GAME_DIR` to the
folder that contains `pack\` and `SAVE\`:

```sh
MAINSYSTEM_GAME_DIR="D:/Visual Novel/OVERFLOW/PlentyOfPretty" cargo test -p overflow-mainsystem
```

Without the variable, those tests are skipped.

## Fuzzing

`fuzz/` has one target per reader: `pack`, `lz`, `graphic`, `script` and
`save`. The `lz`, `script` and `save` targets also check that the crate
reads back what it writes. It needs nightly and `cargo-fuzz`, and it is not
part of the workspace:

```sh
cd overflow-mainsystem/fuzz
cargo +nightly fuzz run graphic -- -max_total_time=180 -max_len=65536
```

On Windows MSVC, the AddressSanitizer runtime (`clang_rt.asan_dynamic-x86_64.dll`,
shipped with Visual Studio) must be on `PATH`, or the target exits with
`STATUS_DLL_NOT_FOUND`.
