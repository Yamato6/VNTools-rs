# overflow-mainsystem

Readers for Overflow's modular **MainSystem** engine, used by
**妹でいこう！** (Imouto de Ikou!, PlentyOfPretty, 2002) and, in a later
generation with XML scripts, by **サマー・ラディッシュ・バケーション！！ Ver1.1**
(Summer Radish Vacation!!, 2004).

### 妹でいこう！

| Format | Status |
|---|---|
| `.CMP` packs | ✅ read and write (LZ members included) |
| Pictures: `.BGD`, `.CGD`, `.CHR`, `.TEXB`, `.ALP`, `.MANP`, `.CMAP` | ✅ decode, with mouth animations and `.MANP` sequences |
| Scripts (`.scr`) | ✅ parse, write back, disassemble; command arguments found by stack tracking |
| Text and translations (`text.rs`) | ✅ export to PO, check and apply |
| Saves, `SYSTEM.BIN`, `.BIT`, message history | ✅ read and write back |
| Opening movie `OPEN.avi` | ✅ through the [`indeo`](../../codecs/indeo/) crate |

### Summer Radish Vacation!! Ver1.1

| Format | Status |
|---|---|
| `.cmp` packs (same format, members in subfolders) | ✅ read and write |
| Pictures (`.BGD`, `.CGD`, ...) | ✅ decode, same readers as 妹でいこう！ |
| Sound and voices (Ogg Vorbis) | ✅ checked page by page (CRC) |
| XML scripts (`xml_script.rs`) | ✅ parse, write back byte for byte, listing; every engine function checked against its handler |
| Text and translations | ✅ export to PO, check and apply (keyed by `STR` number) |
| Profiles: UTF-16 `.INI` members, `SAVE\SMRADISH.INI`, wrapped `ENGINE.INI` (`ini.rs`) | ✅ read, edit and write back |
| Saves `SAVE\GLOBAL.DAT`, `SAVE\LOCALnnnn.DAT` (`xml_save.rs`) | ✅ read and write back; slot titles as the save dialog shows them |
| Opening movie `summer_op.mpg` | ✅ through the [`mpeg1`](../../codecs/mpeg1/) crate |
| Engine behaviour (title, save dialog, popup menu, settings, quick save, back to choice, voices) | ✅ documented from the modules |

Format details, with the engine addresses they come from:
[FORMATS.md](FORMATS.md).

## Testing

The game-data tests read the real install. Set `MAINSYSTEM_GAME_DIR` to the
folder that contains `pack\` and `SAVE\`:

```sh
MAINSYSTEM_GAME_DIR="D:/Visual Novel/OVERFLOW/PlentyOfPretty" cargo test -p overflow-mainsystem
```

For Summer Radish Vacation!!, set `SUMMER_RADISH_GAME_DIR` to the folder
that contains `PACK\` (and `SAVE\`, after a first run):

```sh
SUMMER_RADISH_GAME_DIR="D:/Visual Novel/OVERFLOW/SummerRadish1.1" cargo test -p overflow-mainsystem
```

Without the variables, those tests are skipped.

## Fuzzing

`fuzz/` has one target per reader: `pack`, `lz`, `graphic`, `script`,
`save`, `xml_script`, `ini_utf16` and `xml_save`. All but `pack` and
`graphic` also check that the crate reads back what it writes. Run
`xml_script` with `-max_len=16384` and `ini_utf16` with `-max_len=4096`. It needs nightly and `cargo-fuzz`, and it is not
part of the workspace:

```sh
cd engines/overflow-mainsystem/fuzz
cargo +nightly fuzz run graphic -- -max_total_time=180 -max_len=65536
```

On Windows MSVC, the AddressSanitizer runtime (`clang_rt.asan_dynamic-x86_64.dll`,
shipped with Visual Studio) must be on `PATH`, or the target exits with
`STATUS_DLL_NOT_FOUND`.
