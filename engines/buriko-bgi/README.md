# buriko-bgi

Reader and writer for the data of **BGI / Ethornell** (Buriko General
Interpreter), the engine of **大図書館の羊飼い** (August, 2013) and many other
games. Ported from the BGI Tools of the Python
[VNTools](https://github.com/Yamato6/VNTools).

| Format | Status |
|---|---|
| `.arc` packs | ✅ read, list, extract, write; the 64 packs of the game rebuild byte for byte. `BURIKO ARC20` packs only with made-up data |
| DSC compression | ✅ read and written, about as small as the game's own |
| BSE encryption (later games) | ✅ read, only with made-up data; edited members are written without it |
| `CompressedBG` pictures, versions 1 and 2 | ✅ to PNG; edited ones go back as raw pictures |
| Raw BGI pictures | ✅ to PNG and back; scrambled ones (flag 1) ❌, no real file at hand |
| `bw` sound | ✅ to Ogg and back, without encoding again |
| Scripts (`BurikoCompiledScriptVer1.00`) | ✅ read to the last instruction, listed, and written with other strings; the 232 of the game and the 218 of its English patch |
| Text for translation | ✅ messages, speakers' names and choices to PO and back, in the pack or as loose scripts; imports the Python tool's `.txt` files |
| Movies (`.mpg`) | plain files, extracted as they are; [`mpeg1`](../../codecs/mpeg1/) reads them |
| `BF_Movie` animations (`.bmv`), the engine's programs (`._bp`) | extracted and packed as they are, not read |

Format details: [FORMATS.md](FORMATS.md).

## Tests and fuzzing

`cargo test -p buriko-bgi` runs the unit tests. Set `BGI_GAME_DIR` to the
game folder (the one with `BGI.exe`) and run in release to add
`tests/game_data.rs`: each pack is rebuilt and compared with the original byte
for byte, every picture and sound is read, and every script is read and its
texts exported, changed and written back.

```sh
BGI_GAME_DIR="<game>" cargo test --release -p buriko-bgi --test game_data
```

`fuzz/` has `arc`, `dsc`, `picture`, `sound`, `script` and `text` targets for
[cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz) (needs a nightly
toolchain); see [`criware`](../../codecs/criware/) for the AddressSanitizer DLL on
Windows. The first byte of the input of `arc`, `dsc`, `picture` and `script`
chooses between a file and the parts to build one from, as a fuzzer hardly
gets a checksum or a code table right. Use `-max_len=16384` for whole files.

## Command line

```sh
vntools bgi list    "<game>/data02400.arc" --filter bg_
vntools bgi extract "<game>" --output extracted
vntools bgi extract "<game>/data02400.arc" --output extracted
vntools bgi repack  "<game>/data02400.arc" extracted --output data02400.arc
vntools bgi pack    my-files --like "<game>/sysgrp.arc" --output sysgrp.arc
vntools bgi join-loops extracted/data05000 --output music
vntools bgi disasm  "<game>/data01000.arc" --output listing
vntools bgi text export "<game>/data01000.arc" --output po --lang es
vntools bgi text check  "<game>/data01000.arc" po
vntools bgi text apply  "<game>/data01000.arc" po --output data01000.arc
vntools bgi text apply  "<game>/data01000.arc" po --loose --output scripts
```

`extract` writes to `<output>/<pack>/`: pictures as `NAME.png`, sounds as
`NAME.ogg` and the rest without its compression. The loose files of the game
folder, such as those of a patch, go to `<output>/loose_files/`. `--resume`
goes on with an extraction that was interrupted, and `--raw` converts nothing.
`repack` finds the files edited since then by `_files.json` and copies the
other members as they are. Pictures must keep their size. `--add-new` adds the
files that are not in the pack.

`pack` takes `.png` files as pictures and `.ogg` files as sounds. With
`--like` it keeps the order and the compressed members of another pack.

Music comes in two parts, `NAME_head`, played once, and `NAME_loop`, which
repeats. `join-loops` joins them into one file for listening.

`text` works on `data01000.arc` or one extracted script. `export` writes
`<name>.po` for each script, with who speaks each message and its voice; a
speaker's name is one message per script. `--reference` adds the text of
another version, such as the game folder with a patch, as comments.
`import-txt` fills it with the Python tool's text files. A translation may
have any length, but Shift-JIS must have its characters: for others (`ñ`,
`á`…) give a font that draws them and `--charmap` with one `á=ｱ` per line.
`check` reports what cannot be written, texts whose original changed and
broken marks (`<R reading>word</R>`, `&` at the end); `apply` keeps the
original of what cannot be written.

The game takes loose files in its folder before those in the packs. `apply
--loose` writes only the scripts that changed, to copy there; it does not
replace files that exist unless `--force` is given. If a patch has loose
scripts, a translation inside the pack is not seen.
