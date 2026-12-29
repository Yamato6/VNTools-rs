# VNTools-rs

Rust tools for extracting, inspecting and repacking the assets of old
Japanese visual novels. This is the Rust successor of
[VNTools](https://github.com/Yamato6/VNTools) (Python): new engines start
here, and those of VNTools have been ported.

The format crates are also the data layer of
[VNRevival](https://github.com/Yamato6/VNRevival), a modern runtime that
plays these games from your own copy.

VNTools-rs ships **no game data**.

This documentation, including each engine's format notes, can also be
read on the [website](https://yamato6.github.io/VNRevival-web/vntools/).

| Crate | Engine | Games | Formats |
|---|---|---|---|
| [`overflow-lpp`](engines/overflow-lpp/) | Overflow's first engine | [Large PonPon](https://yamato6.github.io/VNRevival-web/games/large-ponpon/) (1999) | `.DAT` packs, images (to PNG), audio (to WAV), music (to MIDI), script disassembler, text export for translation (PO), save files |
| [`overflow-adv2`](engines/overflow-adv2/) | OverflowADV2 | [Pure Mail](https://yamato6.github.io/VNRevival-web/games/pure-mail/) (2001), Pleasure Box (2001, build 201) | `.DAT` packs, LZSS, images (to PNG), audio (to WAV), script disassembler, text export for translation (PO), save files; Pleasure Box's `.LZ` pictures and Pure Mail Checker `.pmc` characters |
| [`overflow-adv3`](engines/overflow-adv3/) | OverflowADV3 | [Snow Radish Vacation](https://yamato6.github.io/VNRevival-web/games/snow-radish/) (2001) | `.DAT` packs (shared with ADV2), scripts (`.obj`) with disassembler and text export for translation (PO), `.evd`, `.img` and sprite images (to PNG), ADPS/ADP4 audio (to WAV), save files; engine notes down to the screens and the CPU module's effects |
| [`overflow-mainsystem`](engines/overflow-mainsystem/) | Overflow MainSystem (modular) | [妹でいこう！](https://yamato6.github.io/VNRevival-web/games/imouto-de-ikou/) (2002), [サマー・ラディッシュ・バケーション！！](https://yamato6.github.io/VNRevival-web/games/summer-radish/) Ver1.1 (2004) | `.CMP` packs (read and write), `.BGD`/`.CGD`/`.CHR`/`.TEXB`/`.ALP`/`.MANP` images and `.CMAP` click maps (to PNG) with mouth animations and `.MANP` sequences, Ogg audio, script (`.scr`) parser and disassembler, XML scripts (read, write back, listing), text export to PO and translation check, save files and message history, UTF-16 profiles (`.INI`) and XML-generation saves (`GLOBAL.DAT`, `LOCALnnnn.DAT`) |
| [`topcat-tcd3`](engines/topcat-tcd3/) | TOPCAT (TCD3 packs) | [果てしなく青い、この空の下で…。](https://yamato6.github.io/VNRevival-web/games/hateshinaku-aoi/)[完全版] (2009) | `.TCD` packs, images (to PNG), Ogg audio, script disassembler, text export for translation (PO), save files |
| [`flyingshine-fs`](engines/flyingshine-fs/) | FlyingShine FS engine | CROSS†CHANNEL (2003) | `.pd` packs (read and write; ported from VNTools' CrossChannel MultiTool), `.dsf` scripts (read, listing), translation (PO export, check, apply into `script.pd`) |
| [`favorite-fvp`](engines/favorite-fvp/) | Favorite FVP engine | 星空のメモリア -Wish upon a Shooting Star- (2009, HD release) | `.bin` packs (read and write; ported from VNTools' FVP Tools), NVSG pictures (to PNG and back), `.hcb` script (listing, rebuild with relocation), text export for translation (PO) and rebuild with it, character map and the font patch for it |
| [`willplus-advhd`](engines/willplus-advhd/) | WillPlus AdvHD engine | CROSS†CHANNEL (2012, WillPlus edition) | `.arc` packs (read and write; ported from VNTools' AdvHD Tools), WIPF pictures (to PNG with masks as transparency, and back), sound, `.wsc` scripts (disassemble, rebuild), text as PO (export, check, apply, character map, `.txt` import); movies through `mpeg1` |
| [`yeti-regista`](engines/yeti-regista/) | Yeti/Regista engine | CROSS†CHANNEL -Final Complete- (2014, PC) | CRIWARE `.cpk` packs through `criware` (list, extract, repack edited members; ported from VNTools' Yeti Tools), Yeti LZSS (decompress and compress), pak containers, XTX textures to PNG and back (Xbox 360 tiling; ARGB8888, ARGB4444, DXT5), HCA sound, `sn.bin` scripts (disassemble, rebuild), text as PO (export, check, apply, character map, `.txt` import) |
| [`giga-nexas`](engines/giga-nexas/) | GIGA NeXAS engine | マジこい！ (2009, Minato Soft) | `.pac` packs (read and write; repack edited members, whole or as a patch pack; ported from VNTools' NeXAS Tools), `.fil` masks to PNG and back, `.spm` sprites (to PNG and JSON), `.dat` tables (to CSV), `.bin` scripts (read, listing, rebuild), translations as PO |
| [`ares-cs2`](engines/ares-cs2/) | Ares CatSystem2 engine | グリザイアの果実 (Frontwing, 2024 Full HD edition) | `.int` packs, encrypted or not (read and write; repack edited members, whole or as a patch pack; ported from VNTools' CatSystem2 Tools), HG-3 pictures (to PNG and back), `.cst` scripts (read, listing, rebuild), text as PO (export, check, apply, character map, `.txt` import); movies through `mpeg1` |
| [`buriko-bgi`](engines/buriko-bgi/) | BGI / Ethornell | 大図書館の羊飼い (August, 2013) | `.arc` packs with DSC compression (read and write; repack edited members; ported from VNTools' BGI Tools), CompressedBG and raw pictures (to PNG and back), `bw` sound (to Ogg and back), scripts (read, listing), text as PO (export, check, apply to the pack or as loose scripts, character map, `.txt` import); movies through `mpeg1` |
| [`kirikiri`](engines/kirikiri/) | KiriKiri 2 (KAGEX) | ノーブル☆ワークス (Yuzusoft, 2010) | `.xp3` packs (read and write; edited files as a patch pack; ported from VNTools' KiriKiri Tools), TLG pictures (to PNG and back), layered sprites (composed to PNG), PSB data (to JSON), scene databases (SQLite, read and write), text as PO (export, check, apply as a patch pack, `.txt` import) |
| [`visualarts-siglus`](engines/visualarts-siglus/) | SiglusEngine | 星織ユメミライ Perfect Edition (tone work's, 2017) | `Scene.pck` (read and write; the game's key is found from it; ported from VNTools' Siglus Tools), scenes (read, listing), `.g00` pictures (to PNG and back, faces composed), `.nwa` sound (to WAV), `.ovk` voices and `.omv` movies (to Ogg), `Gameexe.dat` (to text and back), `.dbs` tables (to CSV), text as PO (export, check, apply, character map, `.txt` import) |
| [`indeo`](codecs/indeo/) | any (movies) | Pure Mail's opening | AVI, Intel Indeo Video 5 (to PNG), PCM sound (to WAV) |
| [`mpeg1`](codecs/mpeg1/) | any (movies) | 果てしなく青い's opening (`TITLE.DAT`), [Summer Radish Vacation!!](https://yamato6.github.io/VNRevival-web/games/summer-radish/)'s (`summer_op.mpg`), CROSS†CHANNEL's (WillPlus edition), グリザイアの果実's, 大図書館の羊飼い's | MPEG-1 program streams, MPEG-1 video (to PNG), Layer II sound (to WAV) |
| [`criware`](codecs/criware/) | any (CRIWARE) | CROSS†CHANNEL -Final Complete- | `.cpk` packs (TOC and ITOC; write ITOC packs), `@UTF` tables (read and write), CRILAYLA, HCA detection |
| [`vntools-po`](tools/vntools-po/) | any (translations) | — | gettext PO catalogs, read and write; character maps and the Python VNTools' text files |

## Window

[`vntools-gui`](tools/vntools-gui/) browses the packs of the engines ported from
VNTools, shows their pictures and scripts and plays their sound before anything is
extracted, and extracts and repacks them with the options of each engine, and exports, checks
and applies translations:

```sh
cargo run --release -p vntools-gui
```

## Command line

```sh
cargo install --path vntools-cli     # installs the `vntools` binary

vntools adv2 info    "<game>/PACK/GRAPHIC.DAT"
vntools adv2 list    "<game>/PACK/SCRIPT.DAT" --filter start
vntools adv2 extract "<game>/PACK/SCRIPT.DAT" --output extracted/script
vntools adv2 extract "<game>/PACK/GRAPHIC.DAT" --output extracted/graphic --png
vntools adv2 extract "<game>/PACK/SOUND.DAT" --output extracted/sound --wav
vntools adv2 disasm  "<game>/PACK/SCRIPT.DAT" --output disasm
vntools adv2 text export "<game>/PACK/SCRIPT.DAT" --output po --lang es
vntools adv2 text check  "<game>/PACK/SCRIPT.DAT" po
vntools adv3 info    "<game>/PACK/SCRIPT.DAT"
vntools adv3 extract "<game>/PACK/GRAPHIC.DAT" --output extracted/graphic --png
vntools adv3 extract "<game>/PACK/SOUND.DAT" --output extracted/sound --wav
vntools adv3 disasm  "<game>/PACK/SCRIPT.DAT" --output disasm
vntools adv3 text export "<game>/PACK/SCRIPT.DAT" --output po --lang es
vntools adv3 text check  "<game>/PACK/SCRIPT.DAT" po
vntools ms   extract "<game>/PACK/GRAPHIC.cmp" --output extracted/graphic --convert
vntools ms   disasm  "<game>/PACK/SCRIPT.cmp" --output disasm
vntools ms   text export "<game>/PACK/SCRIPT.cmp" --output po --lang es
vntools ms   save    "<game>/SAVE/LOCAL0000.DAT"
vntools ms   ini     "<game>/ENGINE.INI"
vntools lpp  extract "<game>/PACK/GRAPHIC.DAT" --output extracted/graphic --convert
vntools lpp  disasm  "<game>/PACK/SCRIPT.DAT" --output disasm
vntools lpp  text export "<game>/PACK/SCRIPT.DAT" --output po --lang es
vntools lpp  save    "<game>/SAVEDATA/SAVEDATA99.DAT"
vntools tcd3 extract "<game>/DATA.TCD" --output extracted/gd --convert
vntools tcd3 disasm  "<game>/DATA2.TCD" --output disasm
vntools tcd3 text export "<game>/DATA2.TCD" --output po --lang es
vntools fs   extract "<game>/cg.pd" --output extracted/cg
vntools fs   pack    extracted/cg --output cg.pd
vntools fs   disasm  "<game>/script.pd" --output listing
vntools fs   text export "<game>/script.pd" --output po --lang en
vntools fs   text apply  "<game>/script.pd" po --output script.pd --fold
vntools fvp  extract "<game>/bgm.bin" --output extracted/bgm
vntools fvp  pack    extracted/bg --output graph_bg.bin
vntools fvp  decode  extracted/bg --output png/bg
vntools fvp  disasm  "<game>/Hoshimemo_HD.hcb" --output hoshimemo.txt
vntools fvp  text export "<game>/Hoshimemo_HD.hcb" --output po --lang es
vntools advhd extract "<game>/Rio.arc" --output extracted/Rio
vntools advhd pack    extracted/Rio --output Rio.arc
vntools advhd images  "<game>" --output png
vntools advhd disasm  "<game>/Rio.arc" --output listing
vntools advhd text apply "<game>/Rio.arc" po --output Rio.arc
vntools yeti list    "<game>/data/sys.cpk"
vntools yeti extract "<game>/data/bg.cpk" --output extracted/bg --ids 0-40
vntools yeti pack    "<game>/data/sys.cpk" extracted/sys --output sys.cpk
vntools yeti images  "<game>/data" --output png
vntools yeti images-pack "<game>/data/sys.cpk" png --output sys.cpk
vntools yeti audio   "<game>/data" --output audio
vntools yeti disasm  "<game>/data/sn.bin" --output listing
vntools yeti text apply "<game>/data/sn.bin" po --output sn.bin
vntools nexas extract "<game>" --output extracted
vntools nexas repack "<game>/System.pac" extracted --output System.pac
vntools nexas pack   my-files --like "<game>/System.pac" --output System.pac
vntools nexas disasm "<game>/Script.pac" --output listing
vntools nexas text export "<game>/Script.pac" --output po --lang es
vntools nexas text apply "<game>/Script.pac" po --output Script.pac
vntools cs2 extract "<game>" --output extracted
vntools cs2 repack  "<game>/image00.int" extracted --output image00.int
vntools cs2 disasm  "<game>/scene.int" --output listing
vntools cs2 text export "<game>/scene.int" --output po --lang es
vntools cs2 text apply  "<game>/scene.int" po --patch --output update91.int
vntools bgi extract "<game>" --output extracted
vntools bgi repack  "<game>/data02400.arc" extracted --output data02400.arc
vntools bgi disasm  "<game>/data01000.arc" --output listing
vntools bgi text export "<game>/data01000.arc" --output po --lang es
vntools bgi text apply  "<game>/data01000.arc" po --loose --output scripts
vntools krkr extract "<game>" --output extracted
vntools krkr patch   extracted --output patch4.xp3
vntools krkr text export "<game>" --output po --lang es
vntools krkr text apply  "<game>" po --output patch4.xp3
vntools siglus extract "<game>" --output extracted
vntools siglus pack    extracted "<game>" --output edited
vntools siglus text export "<game>" --output po --lang es
vntools siglus text apply  "<game>" po --output edited/Scene.pck
vntools avi  info    "<game>/MOVIE/PM01L_I5.AVI"
vntools avi  frames  "<game>/MOVIE/PM01L_I5.AVI" --output frames
vntools mpeg info    "<game>/TITLE.DAT"
vntools mpeg frames  "<game>/TITLE.DAT" --output frames --every 30
vntools mpeg audio   "<game>/TITLE.DAT" --output title.wav
```

Each engine (`adv2`, `adv3`, `advhd`, `bgi`, `cs2`, `fs`, `fvp`, `krkr`, `lpp`, `mainsystem` or `ms`, `nexas`, `siglus`, `tcd3`, `yeti`, and `avi` and `mpeg` for movies) is a subcommand;
`vntools <engine> --help` lists what it can do.

## Using a crate from another project

```toml
[dependencies]
overflow-adv2 = { git = "https://github.com/Yamato6/VNTools-rs" }
```

```rust
let mut pack = overflow_adv2::Pack::open("PACK/SCRIPT.DAT")?;
let entry = pack.find("start.obj").unwrap().clone();
let script = pack.read(&entry)?; // decompressed bytes
```

## Building and testing

Requires Rust 1.85 or newer.

```sh
cargo build --release
cargo test
```

Tests that need real game data are skipped unless an environment variable
points at the install; see each crate's README.

## Layout

```
engines/<engine>/    one library crate per engine: readers and, for some, writers
  FORMATS.md         reverse-engineering notes for that engine
codecs/              formats that are not of one engine
  indeo/             AVI movies and the Indeo 5 video codec
  mpeg1/             MPEG-1 movies: program streams, video, Layer II sound
  criware/           CRIWARE .cpk packs, @UTF tables and CRILAYLA
tools/
  vntools-cli/       the `vntools` command, one subcommand per engine
  vntools-gui/       the window, for every engine
  vntools-po/        PO files, the format game translations are exchanged in
docs/                roadmap and decisions
re/                  scripts for Ghidra and other reverse-engineering helpers
```

## License

[MIT](LICENSE).

Game names and trademarks belong to their owners. This project is not
affiliated with them.
