# kirikiri

Reader and writer for the data of **KiriKiri 2** (KAG / KAGEX), the engine of
**ノーブル☆ワークス** (Yuzusoft, 2010) and many other games. Ported from the
KiriKiri Tools of the Python [VNTools](https://github.com/Yamato6/VNTools).

| Format | Status |
|---|---|
| `.xp3` packs | ✅ read, list, extract, write; the 13 packs of the game rebuild byte for byte. Encrypted packs of other games ❌ |
| TLG5 pictures | ✅ to PNG and back |
| TLG6 and TLG0 pictures | ✅ to PNG, only with made-up data; edited ones go back as TLG5 |
| Layered sprites | ✅ composed as PNG |
| PSB data, plain or compressed (`mdf`) | ✅ to JSON, only to read; encrypted ❌ |
| Scene databases (`.sdb`, SQLite) | ✅ read and written, without SQLite |
| Text for translation | ✅ lines, names, choices and titles to PO, and back as a patch pack; imports the Python tool's `.txt` files |
| PNG, Ogg, `.sli`, WMV, fonts, scripts (`.ks`, `.tjs`) | plain files, extracted and packed as they are |

Format details: [FORMATS.md](FORMATS.md).

> **The authors' notice.** Yuzusoft and other makers put a file in their packs
> that asks not to extract them. They are not encrypted, but please respect
> it: use the files only with your own copy of the game, and do not share
> them.

## Tests and fuzzing

`cargo test -p kirikiri` runs the unit tests. Set `KRKR_GAME_DIR` to the game
folder (the one with `nobleworks.exe`) and run in release to add
`tests/game_data.rs`: each pack is rebuilt and compared with the original byte
for byte, every picture is read and written back, every PSB is read, and every
text is translated and read again.

```sh
KRKR_GAME_DIR="<game>" cargo test --release -p kirikiri --test game_data
```

`fuzz/` has `xp3`, `tlg`, `psb`, `sprite`, `sqlite` and `text` targets for
[cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz) (needs a nightly
toolchain); see [`criware`](../../codecs/criware/) for the AddressSanitizer DLL on
Windows. The first byte of the input of `xp3`, `tlg`, `psb` and `sqlite`
chooses between a file and the parts to build one from. Use `-max_len=16384`
for whole files.

## Command line

```sh
vntools krkr list    "<game>/data.xp3" --filter .tjs
vntools krkr extract "<game>" --output extracted
vntools krkr patch   extracted --output patch4.xp3
vntools krkr pack    extracted/main --like "<game>/main.xp3" --output main.xp3
vntools krkr psb     extracted/video/NAME.psb --output NAME.json
vntools krkr text export "<game>" --output po --lang es --reference
vntools krkr text check  "<game>" po
vntools krkr text apply  "<game>" po --output patch4.xp3
```

`extract` writes to `<output>/<pack>/`: pictures as `NAME.png`, PSB data also
as `NAME.psb.json` and the rest as it is. The layered sprites are composed in
`_composed`, every dress with the first face; `--no-composed` leaves them out.
With `--members`, those of the tables of layers in the list are composed.
`--resume` goes on with an extraction that was interrupted, and `--raw`
converts nothing.

`patch` finds the files edited since then by `_files.json` and writes them as
a patch pack, with edited pictures as TLG. If the patch exists, its other
files are kept, so pictures and text can go in the same one. A patch has no
folders: two edited files with one name are an error.

`pack` makes a whole pack from a folder. With `--like` it keeps the header,
the order and the stored bytes of another pack. The folder must be from
`extract --raw` if the pack has TLG pictures.

`text` works on the game folder, since the text depends on its patches.
`export` writes `<script>.po` for each script, with who speaks each line and
its voice, and `_names.po` with the characters; a name shown instead of the
character's is one message per script. `--reference` adds, as comments, the
text without the last patch that changes it, such as the Japanese under a
translation. `import-txt` fills it with the Python tool's text files. A
translation may have any length and any character that the game's font has.
`check` reports texts whose original changed, broken codes and characters'
names that the game would not find.

Copy the patch to the game folder with the next free number (`patch4.xp3`
after `patch3.xp3`): the game stops at the first one missing. Once it is
there, use `--without patch4.xp3` with `export` and `check` to read the text
without it; `apply` does not need it.
