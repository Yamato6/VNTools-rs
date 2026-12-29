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
| `.bin` scripts | ✅ read to the last byte (code, strings, variables, scenes), listed and rebuilt byte for byte; same code listing as the Python tool. 🔶 the two-block layout of マジこい！S, not tried on a real one |
| Text for translation | ✅ scripts and tables to PO and back, whole or as a patch pack; imports the Python tool's `.txt` files; same packs as the Python tool |
| `.nmv` animations | 🔶 frames split into their JPEG (version 4); no real file at hand |

Format details: [FORMATS.md](FORMATS.md).

## Tests and fuzzing

`cargo test -p giga-nexas` runs the unit tests. Set `NEXAS_GAME_DIR` to the
game folder (the one with `まじこい.exe`) and run in release to add
`tests/game_data.rs`: each pack has the expected members, every member
decompresses to its size, the pack is rebuilt and compared with the
original byte for byte, the LZSS encoder gives the shipped bytes, sprites
are read to the end, masks, tables and scripts round trip, and every text is
exported, changed and written back.

```sh
NEXAS_GAME_DIR="<game>" cargo test --release -p giga-nexas --test game_data
```

`fuzz/` has `pac`, `huffman`, `lzss`, `formats` and `text` targets for
[cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz) (needs a nightly
toolchain); see [`criware`](../../codecs/criware/) for the AddressSanitizer DLL on
Windows. `formats` gets much further with `-max_len=2048`.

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
vntools nexas disasm  "<game>/Script.pac" --output listing
vntools nexas text export "<game>/Script.pac" --output po --lang es
vntools nexas text check  "<game>/Script.pac" po
vntools nexas text apply  "<game>/Script.pac" po --output Script.pac
vntools nexas text apply  "<game>/Script.pac" po --patch --output patch.pac
```

`extract` writes to `<output>/<pack>/`. Where a pack repeats a name, the
first member keeps it and the rest get a number (`day10.png`,
`Day10#2.png`). Masks become `<name>.fil.png` unless `--raw` is given.
`_spm` (JSON), `_csv`, `_frames` and, with `--sprites`, `_sprites` are only
to look at: editing them changes nothing. The movies of the game folder are
copied too; they are plain MPEG-1, which `vntools mpeg` shows and converts to
PNG frames and WAV.

`repack` finds the files edited since `extract` by the SHA-1 kept in
`_files.json` and copies the other members as they are; a deleted file keeps
the original. `--patch` writes the changed members only, `--add-new` adds
the files that are not in the pack, and pictures must keep their size unless
`--allow-resize` is given.

`pack` takes the files as they are, so the folder must come from
`extract --raw`. With `--like` it puts each file back in its place, copies
the unchanged members and adds new files at the end; members whose file is
gone are left out.

`disasm` writes `<name>.bin.txt` per script (75 MB for the whole pack;
`--filter` picks some): variables, scenes, then one instruction per line.

`text` works on `Script.pac`, `Config.pac` or one extracted `.bin` or `.dat`.
`export` writes `<name>.po` for each file with text, with who speaks each
message; `--reference` adds the text of another version of the pack as
comments. `import-txt` fills it with the Python tool's text files. A
translation may have any length, but Shift-JIS must have its characters:
for others (`ñ`, `á`…) give a font that draws them and `--charmap` with one
`á=ｱ` per line. `check` reports what cannot be written, texts whose
original changed, and `@` codes that differ (but for `@n`, the line break);
`apply` keeps the original of what cannot be written.

The game breaks a full line at any letter, not between words: break the lines
with `@n`, at 56 narrow characters or fewer. After a voice or face code
(`@v00250003`, `@h…`) do not start with a Latin letter, a digit or `_`, or the
game takes it for part of the name; `check` reports it as a code that
differs. Speakers' names can be translated freely. The codes are listed in
[FORMATS.md](FORMATS.md).

A patch pack goes in the game folder as `Update.pac` to `Update5.pac`: take a
number that is free. Its members replace those of the same name in any other
pack, except `Voice2` to `Voice4`, and the highest number wins. The game has
its own `Update.pac`, and the English patch uses 2 to 4.

Of the members that repeat a name in a pack the game only loads the first.
`repack` warns when one of the others (`Day10#2.png`) was edited, and leaves
it out of a patch pack, where it would replace the first.
