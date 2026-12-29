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
| Text for translation | ✅ PO export, check and apply (rebuilds `script.pd`); a translation is encoded the way the engine draws text (two-byte cells) |

Format details: [FORMATS.md](FORMATS.md).

## Tests and fuzzing

`cargo test -p flyingshine-fs` runs the unit tests. Set `FS_GAME_DIR` to
the game folder (the one with `cc.exe`) to add `tests/game_data.rs`: every
member of the five packs is read and every pack is rebuilt and compared
with the original byte for byte; every script is split into lines,
classified and written back unchanged, and translating every text into
itself rebuilds every script byte for byte.

`fuzz/` has `pack`, `script` and `text` targets for [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz)
(needs a nightly toolchain):

```sh
cd engines/flyingshine-fs/fuzz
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
vntools fs text export "<game>/script.pd" --output po --lang en
vntools fs text check  "<game>/script.pd" po --fold
vntools fs text apply  "<game>/script.pd" po --output script.pd --fold
```

`disasm` writes each script as a numbered listing (one line per script
line): `text`, `text>`, `label`, `comment`, or the command with its
arguments, the statement an `IF` runs and any words the engine never
reads.

`text export` writes one PO file per script, one message per text line,
keyed `<script>:<line>` with the line numbers of `disasm`. `text check`
reports stale translations (the original changed), characters Shift-JIS
lacks (it has no accented Latin letters), line breaks, and lines or
scripts too long for the engine, then prints the progress. `text apply`
writes a new `script.pd` with the translations in; lines whose
translation has a problem keep the original. `--fold` (both commands)
writes the characters Shift-JIS lacks in their plain form (`á` → `a`,
`ñ` → `n`, no `¿ ¡`). The game reads its scripts from `script.pd` only, so
the new pack replaces the original (keep a copy); the already-read marks
in `global.dat` do not match a translated script.

`pack` writes to `<output>.tmp` and renames it at the end, so a failed
run never replaces a good pack with a broken one.
