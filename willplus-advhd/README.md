# willplus-advhd

Reader and writer for the **`.arc` packs of WillPlus' AdvHD engine**, used
by the **WillPlus edition of CROSS†CHANNEL** (2012) and other WillPlus
games. Ported from the AdvHD Tools of the Python
[VNTools](https://github.com/Yamato6/VNTools).

| Format | Status |
|---|---|
| `.arc` packs (pictures, scripts, music, sound effects, voices) | ✅ read, list, extract, write; the shipped packs rebuild byte for byte |
| Music, sound effects and voices (Ogg Vorbis), `PNG` pictures | ✅ standard files, extracted as is |
| WIPF pictures (`WIP`, `MSK`, `MOS`) | ⏳ planned |
| `.wsc` scripts and their text | ⏳ planned |

Format details: [FORMATS.md](FORMATS.md).

## Tests and fuzzing

`cargo test -p willplus-advhd` runs the unit tests. Set `ADVHD_GAME_DIR`
to the game folder (the one with `CROSSCHANNEL.exe`) to add
`tests/game_data.rs`: every pack of the install has the expected types
and member counts, its names sorted and its data in table order, and is
rebuilt and compared with the original byte for byte.

`fuzz/` has an `arc` target for [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz)
(needs a nightly toolchain):

```sh
cd willplus-advhd/fuzz
cargo +nightly fuzz run arc
```

On Windows the targets are built with AddressSanitizer and need
`clang_rt.asan_dynamic-x86_64.dll` on `PATH`; it ships with Visual Studio
in `VC\Tools\MSVC\<version>\bin\Hostx64\x64`.

## Command line

```sh
vntools advhd list    "<game>/Chip.arc" --filter txt
vntools advhd extract "<game>/Rio.arc" --output extracted/Rio
vntools advhd pack    extracted/Rio --output Rio.arc
```

`extract` writes each member unchanged as `NAME.ext` (the type in lower
case). `pack` packs every `NAME.ext` file of a folder, skipping files that
start with `_`; types are sorted alphabetically and names by their
Shift-JIS bytes, as in the game's packs, so an unchanged folder gives an
identical pack. The files are those of the Python tool, so a folder
extracted by either tool repacks with the other. `pack` writes to
`<output>.tmp` and renames it at the end, so a failed run never replaces
a good pack with a broken one.
