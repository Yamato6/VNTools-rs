# ares-cs2

Reader and writer for the data of **CatSystem2**, the engine of Ares inc.,
used by **グリザイアの果実** (Frontwing; the 2024 Full HD edition) and other
games. Ported from the CatSystem2 Tools of the Python
[VNTools](https://github.com/Yamato6/VNTools).

| Format | Status |
|---|---|
| `.int` packs, encrypted or not | ✅ read, list, extract, write; the 28 packs of the game and the one of its English patch rebuild byte for byte |
| The game's passphrase | ✅ found in the program or in `config\startup.xml` |
| `.hg3` pictures (`img0000`) | ✅ to PNG and back, one PNG per frame; the 85 142 frames encode to the same streams, and those compared have the Python tool's pixels |
| `.hg3` pictures (`img_jpg`) | ❌ kept as they are; no real file at hand |
| `.cst` scripts | ✅ read to the last byte, listed and rebuilt: same bytes before zlib for the 556 of the game and its patch |
| Text for translation | ✅ messages, speakers' names, scene titles and choices to PO and back, whole or as a patch pack; imports the Python tool's `.txt` files; same scripts as the Python tool |
| Sound (`.ogg`) and movies (`.mpg`, `.wmv`) | plain files, extracted as they are; [`mpeg1`](../../codecs/mpeg1/) reads the `.mpg` |
| `.kcs`, `.fes`, `.kx2`, `.anm`, `.zt` | extracted and packed as they are, not read |

Format details: [FORMATS.md](FORMATS.md).

## Tests and fuzzing

`cargo test -p ares-cs2` runs the unit tests. Set `CS2_GAME_DIR` to the game
folder (the one with `Grisaia.exe`) and run in release to add
`tests/game_data.rs`: the passphrase is found, each pack is deciphered,
rebuilt and compared with the original byte for byte, every picture is
decoded and encoded again, and every script is rebuilt and its texts
exported, changed and written back.

```sh
CS2_GAME_DIR="<game>" cargo test --release -p ares-cs2 --test game_data
```

`fuzz/` has `int`, `hg3`, `cst`, `text` and `key` targets for
[cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz) (needs a nightly
toolchain); see [`criware`](../../codecs/criware/) for the AddressSanitizer DLL on
Windows. The first byte of the input of `int`, `hg3` and `cst` chooses
between a file and its contents without the encryption or zlib, which a
fuzzer hardly gets through. `hg3` needs `-max_len=16384` for whole files.

## Command line

```sh
vntools cs2 key     "<game>"
vntools cs2 list    "<game>/image00.int" --filter bg
vntools cs2 extract "<game>" --output extracted
vntools cs2 extract "<game>/image00.int" --output extracted
vntools cs2 extract "<game>" --output extracted --only images,scripts --resume
vntools cs2 repack  "<game>/image00.int" extracted --output image00.int
vntools cs2 repack  "<game>/image00.int" extracted --patch --output update91.int
vntools cs2 pack    raw/config --like "<game>/config.int" --output config.int
vntools cs2 disasm  "<game>/scene.int" --output listing
vntools cs2 text export "<game>/scene.int" --output po --lang es
vntools cs2 text check  "<game>/scene.int" po
vntools cs2 text apply  "<game>/scene.int" po --output scene.int
vntools cs2 text apply  "<game>/scene.int" po --patch --output update91.int
```

The passphrase is read from the program or the settings beside the pack; for
a pack that is elsewhere, give it with `--key`.

`extract` writes to `<output>/<pack>/`. Pictures become `NAME.png`, or
`NAME_00.png`, `NAME_01.png`… if they have several frames; `--raw` keeps
them as `.hg3`. `repack` finds the files edited since then by `_files.json`
and copies the other members as they are. Pictures must keep their size.
`--add-new` adds the files that are not in the pack.

`pack` takes the files as they are, so the folder must come from
`extract --raw`. With `--like` it keeps the order and the encryption of
another pack; without it the pack is not encrypted.

`text` works on `scene.int` or one extracted `.cst`. `export` writes
`<name>.po` for each script, with who speaks each message and its voice; a
speaker's name is one message per script. `import-txt` fills it with the
Python tool's text files. A translation may have any length up to 259
characters per line, but Shift-JIS must have its characters: for others
(`ñ`, `á`…) give a font that draws them and `--charmap` with one `á=ｱ` per
line. `check` reports what cannot be written, texts whose original changed,
codes (`\@`, `\w0;`…) that differ, and what the game would not show whole;
`apply` keeps the original of what cannot be written.

The game cuts titles and choices at the first space: write them as
`(:The text)`. The codes are listed in [FORMATS.md](FORMATS.md).

A patch pack (`--patch`) has only the changed members, and goes in the game
folder as `update00.int` to `update99.int`: take a number that is free. Its
members replace those of the same name in any other pack, and the highest
number wins; the English patch is `update90.int`.
