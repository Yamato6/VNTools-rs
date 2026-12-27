# flyingshine-fs

Reader and writer for the **`.pd` packs of FlyingShine's FS engine**, used
by **CROSS†CHANNEL** (2003), and a reader for its **`.dsf` scripts**. The
packs are ported from the CrossChannel MultiTool of the Python
[VNTools](https://github.com/Yamato6/VNTools).

| Format | Status |
|---|---|
| `.pd` packs (`bgm`, `cg`, `script`, `se`, `voice`), `PackOnly` and `PackPlus` | ✅ read, list, extract, write; the shipped packs rebuild byte for byte |
| Pictures (`.png`), music, effects and voices (`.ogg`) | ✅ standard files, extracted as is |
| Scripts (`.dsf`, `.def`) | ✅ Shift-JIS text; every line classified as the engine does (text, command and arguments, label, comment), written back byte for byte |

Format details: [FORMATS.md](FORMATS.md).

## Tests and fuzzing

`cargo test -p flyingshine-fs` runs the unit tests. Set `FS_GAME_DIR` to
the game folder (the one with `cc.exe`) to add `tests/game_data.rs`: every
member of the five packs is read and every pack is rebuilt and compared
with the original byte for byte; every script is split into lines,
classified and written back unchanged.

`fuzz/` has `pack` and `script` targets for [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz)
(needs a nightly toolchain):

```sh
cd flyingshine-fs/fuzz
cargo +nightly fuzz run pack
```

On Windows the targets are built with AddressSanitizer and need
`clang_rt.asan_dynamic-x86_64.dll` on `PATH`; it ships with Visual Studio
in `VC\Tools\MSVC\<version>\bin\Hostx64\x64`.

## Command line

```sh
vntools fs list    "<game>/script.pd" --filter cca
vntools fs extract "<game>/cg.pd" --output extracted/cg
vntools fs pack    extracted/cg --output cg.pd             # mode and order from _pdinfo.json
vntools fs pack    mod/script --output script.pd --mode PackPlus
vntools fs disasm  "<game>/script.pd" --output listing   # one <name>.txt per script
```

`disasm` writes each script as a numbered listing (one line per script
line): `text`, `text>`, `label`, `comment`, or the command with its
arguments, the statement an `IF` runs and any words the engine never
reads.

`pack` writes to `<output>.tmp` and renames it at the end, so a failed
run never replaces a good pack with a broken one.
