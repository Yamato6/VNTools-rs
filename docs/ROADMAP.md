# Roadmap

What is done, what is open and what comes next.

* [Where it stands](#where-it-stands)
* [Next](#next)
* [How an engine is done](#how-an-engine-is-done)
* [Engine by engine](#engine-by-engine)

## Where it stands

| Engine | Files | Text | Written back | Played in | Open |
|---|:-:|:-:|:-:|---|---|
| Overflow's first engine | ✅ | ✅ | — | VNRevival 0.8.0 | — |
| OverflowADV2 | ✅ | ✅ | — | VNRevival 0.7.0 | — |
| … build 201 | ✅ | ✅ | — | VNRevival 1.2.0 | — |
| OverflowADV3 | ✅ | ✅ | — | VNRevival 1.0.0 | — |
| Overflow MainSystem | ✅ | ✅ | — | VNRevival 1.1.0 | — |
| … with XML scripts | ✅ | ✅ | — | VNRevival 1.3.0 | — |
| … Summer Radish 2 | ✅ | ✅ | — | VNRevival 1.5.0 | — |
| … マジカル★ユニティー | ✅ | ✅ | — | — | VNRevival backend |
| … LOST-M | ✅ | ✅ | — | — | VNRevival backend |
| TOPCAT TCD3 | ✅ | ✅ | — | VNRevival 0.10.0 | — |
| FS, FVP, AdvHD, Yeti, NeXAS, CatSystem2, BGI, KiriKiri 2, SiglusEngine | ✅ | ✅ | ✅ | the original game | see a translated scene in the running game |

## Next

- [x] Port the engines of the Python VNTools at parity (D20): FS, FVP, AdvHD, Yeti, NeXAS, CatSystem2, BGI, KiriKiri 2 and SiglusEngine
- [ ] One graphical launcher for every engine, rewritten from scratch (the Python tools' interfaces are not ported)
  - [x] Window with VNRevival's look; packs, files by kind and name, preview of pictures and scripts for the nine engines ported from VNTools (`vntools-gui`)
  - [x] The same for Overflow's engines and TOPCAT's, and the loose files of the games that have them
  - [x] Preview the pictures put together from layers (SiglusEngine, KiriKiri 2), and PSB data as text
  - [x] Extract and repack, with the options of each engine; extract only what is selected
  - [x] Text for translation: export, check, apply, with a report; `.txt` import; listings of the scripts
  - [x] Listen to sound: Ogg Vorbis, WAV, NWA, HCA, ADP4 and ADPS, with their drawing; MIDI music is only told
  - [x] Icon, and the user manual
  - [x] Packages for each system: `.zip`, `.dmg`, `.AppImage` and `.tar.gz`, built by `release.yml`
  - [x] First release, 1.0.0
  - [x] 1.1.0: NeXAS event pictures drawn on their base, packs and sprites read as the game does
  - [x] 1.2.0: Summer Radish 2 (packs with their key and patch packs, scripts, text, saves), NeXAS PNG parts drawn by their opacity
  - [x] 1.3.0: マジカル★ユニティー (packs, pictures, sound, movies, quiz, stage tables, text), Majikoi A event pictures, NeXAS sprites composed by default
  - [ ] Later: watch movies (MPEG-1 and Indeo 5 have decoders here; WMV, MP4 and Theora do not)
- [ ] Picture and sound replacement mods (needs a format for them in VNRevival first)

## How an engine is done

```
 packs ─► pictures ─► sound ─► scripts ─► text (PO) ─► saves ─► fuzzing ─► VNRevival
```

The details of every format are in the crate's `FORMATS.md`. Engine work
happens on a branch named `engine/<name>`, merged into `main` when a step is
done.

## Engine by engine

### Overflow's first engine — Large PonPon (`overflow-lpp`)

<details>
<summary>9 steps, all done</summary>

- [x] Packs, pictures, sound, MIDI music, script VM and disassembler, command names
- [x] Text export and check (PO), `MAINSYS.INI`, asset census, Ghidra name scripts
- [x] Screens (title, gallery, map, staff roll, choices, log), save layout
- [x] VNRevival backend (`vnr-lpp`, complete in 0.8.0)
- [x] Save file reader (`save` module, `vntools lpp save`, fuzz target)
- [x] `.SMFD` filler routine (`GCMidi` playback in FORMATS.md)
- [x] Which `ConfigNN` key each settings-dialog control writes (Settings dialog in FORMATS.md)
- [x] Window frame and text shadow; `b20` in save labels (the chapter, Save dialog in FORMATS.md)
- [x] Fuzz targets: pack, graphic, script, markup, smfd, ini (5 min each clean)

</details>

### OverflowADV2 — Pure Mail (`overflow-adv2`)

<details>
<summary>3 steps, all done</summary>

- [x] Packs, LZSS, pictures, sound, animations, scripts, text export and translations
- [x] VNRevival backend (`vnr-adv2`, complete in 0.7.0)
- [x] Fuzz targets (shared with build 201)

</details>

### OverflowADV3 — Snow Radish Vacation (`overflow-adv3`)

<details>
<summary>7 steps, all done</summary>

- [x] Packs, pictures, sprites, `.snw`, sound (22050 Hz), scripts, all 82 `sys` handlers
- [x] Expressions, text export through library functions, translations, saves, fuzzing
- [x] VNRevival backend (`vnr-adv3`, complete in 1.0.0)
- [x] Check expression values against the engine: the EXE's evaluator run in an emulator (`re/adv3_expr_oracle.py`) matches the crate on all 1 092 referenced expressions; the engine rewrites the string after each operator, which differs from a stack only on shapes the scripts never use
- [x] Find the writer of flag slots 2, 7, 33 and 42–48: none, the getter answers them from engine state (2 full screen, 7 Large PonPon registered without `MAIN.EXE`, 33 INI `PonPonMode`, 42–48 INI `Char02_Cg`–`Char08_Cg`)
- [x] `PACK\SUB.DAT`, `SAVETM.SAV` and `savedata%02d.dat`: the game never creates them. `savedata` and `MAINSYS.INI` are Large PonPon's saves (checked on its install), scanned at start-up but never used; the `SUB.DAT` patch lookup is never loaded and `SAVETM.SAV` (a save wipe on a version change) is switched off. A loose file in `PACK\` overrides the pack member
- [x] Anchor rule for `.chd` `y` (599 in standing sprites, top edge elsewhere); the 6 `STHTK1` and 1 `map_h01` headers one pixel larger than the pixels

</details>

### TOPCAT — 果てしなく青い、この空の下で…。[完全版] (`topcat-tcd3`)

<details>
<summary>5 steps, all done</summary>

- [x] Packs (read and write), SPD pictures, Ogg, scripts, interpreter, UI set-up, text export
- [x] Saves, opening movie (`mpeg1`), census, fuzzing
- [x] VNRevival backend (`vnr-tcd3`, complete in 0.10.0)
- [x] Verify a real `SAVEnnn.DAT` slot (layout, state words, scene list)
- [x] Check the command handler addresses against `Vm_Run`'s switch (`0x416090`): all right for the fixed `AO_VO.exe` but IF and CALL; addresses taken from the unfixed build moved back; the slot's last 🔶 fields (state word 6, history records, words 1–99 at `0x52f100`, the header's season) explained

</details>

### Overflow MainSystem — 妹でいこう！ (`overflow-mainsystem`)

<details>
<summary>5 steps, all done</summary>

- [x] `.CMP` packs (read and write), all picture formats, `.CMAP`, mouth animations, `.MANP`
- [x] Scripts, disassembler, the 30 commands, text export, saves, flags, message history
- [x] Opening movie (Indeo 5 inter frames, MS ADPCM), fuzzing, staff roll / title / extras tables
- [x] VNRevival backend (`vnr-mainsystem`, complete in 1.1.0)
- [x] Setmes voice choice: the names cannot change in the shipped game (name dialog never shown), so voice 1 always plays; the history always replays voice 1

</details>

### OverflowADV2 build 201 — ぷれじゃ〜ボックス (`overflow-adv2`)

<details>
<summary>12 steps, all done</summary>

- [x] Identified: older pack layout (8-byte trailer, 32-byte entries), decoders inside the program, Indeo 3 and 5 movies
- [x] Packs (build 201 layout, detected from the trailer)
- [x] Pictures in Pure Mail formats (1562 of 1604; the decoders inside the program match LOCPU)
- [x] New pictures: `.sanm` scene patches, `.bmp`, `OMAKE` `.LZ` wallpapers (all 1604 members decode)
- [x] Sound (22050 Hz; Pure Mail ADPCM decoders) and MIDI music (`.midd` = Standard MIDI Files)
- [x] Scripts: same bytecode, own engine function table (messages per window style, quiz, typing game)
- [x] Text export (message variants, discarded lines, quiz and typing words)
- [x] Save state: no slots; global flags, read and choice records, script stamp (`vntools adv2 save`)
- [x] Extras: Pure Mail Checker characters (`vntools adv2 pmc`); Indeo 3 movie skipped (same movie in Indeo 5)
- [x] Minigame screens: quiz and typing-game menus, options, continue, VS and score screens named (engine functions 54-58, 78, 7d, 93-9f)
- [x] Fuzz targets: pack (both layouts), lzss, lzfile, image, audio, script, save, pmc (5 min each clean)
- [x] VNRevival backend (`vnr-adv2` build 201, complete in 1.2.0)

</details>

### Overflow MainSystem, XML scripts — サマー・ラディッシュ・バケーション！！ Ver1.1 (`overflow-mainsystem`)

<details>
<summary>21 steps, all done</summary>

- [x] Identified: same `.CMP` packs (member names with folders), plain XML scripts, UTF-16 INI members, new save files
- [x] Packs: member folders in `extract`, round trip of all five packs
- [x] Pictures and sound: every `GRAPHIC.cmp` member decodes with the 妹でいこう！ decoders (`ADDCHAR/` mouth patches, 10 button maps); all 5 422 Ogg are whole Vorbis files at 44.1 kHz; `extract -c` keeps the extension when names collide
- [x] XML scripts: parser and writer, all 167 scripts back byte for byte
- [x] XML scripts: meaning of the elements, messages and choices (SCRIPT.mod, Message.sdll)
- [x] XML scripts: Graphic.sdll functions (pictures, suffixes, character positions, wipes)
- [x] XML scripts: Sound.sdll functions (music with intros, fades, sound effects)
- [x] XML scripts: SummerRadish.sdll functions (maps and places, uniforms, job pictures)
- [x] XML scripts: Engine.sdll functions (waits, quit code)
- [x] XML scripts: NameEntry.sdll functions (hero's name)
- [x] XML scripts: EasyTitle.sdll function (title menu)
- [x] XML scripts: EasyOmakeMode.sdll functions (CG, sound and replay modes)
- [x] XML scripts: listing in the CLI (`ms disasm`)
- [x] Text export for translation (PO): 11 592 messages and 335 choices; `ms text export|check` read `.scr` or `.xml`
- [x] Profiles: UTF-16 INI members, `ENGINE.INI` (`StackWorkFile1.0`, pack LZ), `SMRADISH.INI` (engine writer), all back byte for byte
- [x] Saves: `GLOBAL.DAT` (globals, GSCRIPT flags per file), `LOCALnnnn.DAT` (recorded steps, checkpoints with locals), all back byte for byte; `ms save`
- [x] Opening movie (`summer_op.mpg`): reads with `mpeg1` unchanged, compared with FFmpeg
- [x] Screens: save/load dialog and slot titles (`SummerRadish.sdll`), popup menu, settings pages, key selection; `EasySaveLoad`/`EasyConfig` unused
- [x] Census of referenced vs present assets: all present but 93 voices of six scripts; 21 pictures, 17 sounds, 92 voices never named
- [x] Fuzz targets: xml_script, ini_utf16, xml_save (5 min each clean); pack, lz and graphic shared with the older MainSystem
- [x] VNRevival backend (`vnr-summer-radish`, complete in 1.3.0)

</details>

### Overflow MainSystem, XML scripts — サマーラディッシュ２ (`overflow-mainsystem`)

- [x] Identified: modules shared with Ver1.1 are identical; three new ones (`SummerRadish2.sdll`, `SystemVoice.sdll`, `WallPaper.sdll`); packs with another key; patch packs `*000.cmp`
- [x] Packs: key found from the footer (`pack::KEYS`), patch packs searched as the engine does (`PackGroup`), every pack back byte for byte (unpacked index)
- [x] Pictures and sound: every member decodes (the `.ALP` wipe masks are 妹でいこう！'s), every Ogg checked and decoded by FFmpeg; a stray WAV and the studio's conversion script told apart
- [x] XML scripts: every script of both packs back byte for byte (a statement outside a block kept as the engine keeps it); first calls of `SCROLLCG` and `ADDVOICEANIMECHAR`; `LOADEVENT`'s position; a missing sound effect found
- [x] Functions of `SummerRadish2.sdll`: four maps of 11 places with day and time, the uniform screen (`制服番号` = 24 + choice, every picture it gives is a member), the affection meter; signatures per game
- [x] Text export for translation (PO): 10 574 messages and 92 choices of the scripts that run, patch packs first (D60)
- [x] Profiles and saves: every INI member (both copies of the patch's doubles), plain `ENGINE.INI`, the engine-written `SummerRadish2.INI` and the saves back byte for byte; saves name script versions the packs hold; the patch's CG-mode list checked against the pictures; EasySaveLoad slot titles and comments
- [x] Opening movie (MPEG-1, compared with FFmpeg), the screens' code (`EasySaveLoad` title and comment, the CG mode's empty keys, `HAIR` from `Config.sdll`), wallpaper and system voice modules (installed, never loaded), asset census (only the heroines are voiced; misnamed and unused takes listed)
- [x] Fuzz targets: the shared ones cover every format; seeds from this game, packs under the second key (5 min each clean)
- [x] VNRevival backend (`vnr-summer-radish`, second edition, complete in 1.5.0)

### Overflow MainSystem, no scripts — マジカル★ユニティー (`overflow-mainsystem`)

- [x] Identified: modules of Summer Radish Vacation!!'s generation, packs under 妹でいこう！'s key, no scripts: the game is one module (`M-UNITY.sdll`) with its scenes in tables; 499 quiz questions in `QUIZ/DATA.INI`; Indeo 5 movies
- [x] Packs, pictures, sound and the quiz data back byte for byte: 398 members, every picture decodes, FFmpeg decodes all 258 Oggs, `quiz::Quiz` reads the 499 questions and writes `DATA.INI` back unchanged
- [x] Movies: video chunks tagged `00iv` read by stream number; all ten movies decode identical to FFmpeg, pictures and sound
- [x] The game module: stage flow, quiz rules (`ANSER0` is right, answers shuffled, no repeats), stage table layout, eight endings
- [x] The scene tables as data: `stages::GameModule` reads the five stages (51 scene lines, 27 battles) from `M-UNITY.sdll`, `vntools mainsystem stages` lists them; every name they and the code use is a pack member, unused members listed
- [x] Text export for translation (PO): quiz and scene lines; `vntools ms text export|check` given the game folder writes `data.po` (499 questions, 1996 answers) and `m-unity.po` (50 lines, 7 names), D62
- [x] Profile and saves: none to read; the only kept setting is `FullScreen` in the registry (Alt+Enter), clear flags are not kept
- [x] Fuzz targets: quiz (`DATA.INI` back byte for byte, translated and read back) and stages (the module's tables, translated); pack and graphic shared, seeded from this game (5 min each clean). Applying a whole quiz translation was quadratic in `Profile::set`; a changed value no longer rebuilds the index
- [x] Crate README section, user manual and CLI help
- [ ] VNRevival backend

### Overflow MainSystem, XML scripts — ＬＯＳＴ−Ｍ (`overflow-mainsystem`)

- [x] Identified: every module but `MainSystem.dll` is Summer Radish 2's, no module of its own (the stock title, CG, sound and replay screens); packs under a third key; `VOICE000.cmp` is the pack stub alone; two MPEG-1 movies
- [x] Packs: the key (resource 109), the empty patch pack skipped as the engine does, every pack rebuilt; the loader skips the disc prompt
- [x] Pictures and sound: every picture and Ogg checked (FFmpeg decodes all 4 884); the patch pack gives two sprites their mouth
- [x] XML scripts: every script back byte for byte, every call fits its handler (`QUAKEX`/`QUAKEY` read), every picture a member; `SE/200` and the title's logo voices missing
- [x] Text export for translation (PO): 17 177 texts, identity back byte for byte; the hero's family and given name in 619 messages, every voiced one with its take for a renamed hero
- [x] Profiles and saves: every profile and save back byte for byte, a complete save and three slots; the CG mode stops at 117 of 125 (eight pictures no script shows)
- [x] Movies, the stock screens as this game sets them up, asset census: both movies match FFmpeg; the extras wait for the ending; 21 event pictures and 223 sounds nothing names
- [x] Fuzz targets: the shared ones cover every format; seeds from this game, packs under the third key (5 min each clean)
- [x] Crate README section and CLI help (the manual needs nothing new: the usual MainSystem commands)
- [ ] VNRevival backend

### FlyingShine FS engine — CROSS†CHANNEL (`flyingshine-fs`, ported from VNTools)

<details>
<summary>6 steps, 5 done, 1 open</summary>

- [x] `.pd` packs (`PackOnly`, `PackPlus`): list, extract, pack with `_pdinfo.json`; the shipped packs rebuild byte for byte; extraction matches the Python tool
- [x] `.dsf` scripts: lines with their endings, classified as the engine's dispatcher does (58 commands, `sscanf` arguments, `IF` tails), `vntools fs disasm`, census; all 315 scripts write back byte for byte
- [x] Text for translation: PO export (one message per text line, notes kept) and `text check` (Shift-JIS, line breaks, line and script size); translating every text into itself rebuilds every script byte for byte
- [x] Fuzz targets: pack, script, text (5 min each clean)
- [x] Apply a translation: `text apply` rebuilds script.pd (no translation: byte for byte); `--fold` for characters Shift-JIS lacks
- [ ] See a translated scene in the running game (narrow ASCII, D22)

</details>

### Favorite FVP engine — 星空のメモリア HD (`favorite-fvp`, ported from VNTools)

<details>
<summary>8 steps, 7 done, 1 open</summary>

- [x] `.bin` packs: list, extract, pack with `_bininfo.json`; all 12 shipped packs rebuild byte for byte; extraction matches the Python tool
- [x] NVSG pictures: to PNG and back with `decode_log.txt`, pixel-equal to the Python tool; format 4 (masks) that it lacks; two damaged backgrounds decoded with a warning
- [x] `.hcb` script: parse, sysdesc, `disasm` listing (same lines as the Python tool), rebuild byte for byte and with relocation (only the `ThreadStart` function pointers, not the 31 numbers the Python tool moves by chance)
- [x] `.hcb` text: export as PO (`<script>:<string number>`), check, apply relocating or fixed size, character map, import of the Python `.txt` files; same bytes as the Python rebuild (fixed) or but for its 31 chance numbers (relocating)
- [x] Font patch from the character map (own sfnt code: cmap formats 4 and 12, family rename); same mappings and names as fontTools
- [x] Fuzz targets: pack, nvsg, hcb, text, font (5 min each clean); crate README and FORMATS.md (packs, pictures, script, text, font)
- [x] Parity with the Python tool's commands (`hcb-strings`, `hcb-split` and `hcb-merge` replaced by PO export and `text import-txt`; `disasm --charmap` for `hcb-decode --reverse`)
- [ ] See a translated scene with the patched font in the running game

</details>

### WillPlus AdvHD engine — CROSS†CHANNEL, WillPlus edition (`willplus-advhd`, ported from VNTools)

<details>
<summary>8 steps, 7 done, 1 open</summary>

- [x] `.arc` packs: list, extract, pack; the shipped packs rebuild byte for byte; extraction matches the Python tool
- [x] WIPF pictures (LZSS): to PNG with masks as transparency, and back (`images`, `images-pack`), audio; pixel-equal to the Python tool, same re-encoded bytes
- [x] `.wsc` scripts: decrypt, parse, disassemble, rebuild with relocated jumps; every script rebuilds byte for byte; listing identical to the Python tool
- [x] Text for translation: PO export, check, apply (relocating or fixed size), character map, import of the Python `.txt` files; applied `Rio.arc` byte for byte the Python tool's
- [x] Movies (`ccop_a.dat`, `ccop_b.dat`, `ED.dat`): plain MPEG-1, read by `mpeg1`; every frame and sample matches FFmpeg (IDCT rounding aside)
- [x] Fuzz targets: arc, wipf, wsc, text (5 min each clean); crate README and FORMATS.md (packs, pictures, WIPF, LZSS, scripts, text)
- [x] Parity with the Python tool's commands (`wsc-strings` and `wsc-rebuild` replaced by `disasm`, PO export and `text import-txt`)
- [ ] See a translated scene in the running game

</details>

### Yeti/Regista engine — CROSS†CHANNEL -Final Complete- (`criware`, `yeti-regista`, ported from VNTools)

<details>
<summary>8 steps, 7 done, 1 open</summary>

- [x] CRIWARE `.cpk` packs (@UTF tables, ITOC, CRILAYLA) and Yeti LZSS: list, extract, pack; unchanged packs rebuild byte for byte; extraction and repacked packs match the Python tool
- [x] Pak containers and XTX textures (Xbox 360 tiling; ARGB8888, ARGB4444, DXT5): to PNG, pixel-equal to the Python tool; HCA audio
- [x] Repack edited pictures in their original texture format (DXT5 byte-equal to the Python tool)
- [x] `sn.bin` scripts: parse, disassemble (listing equal to the Python tool's), rebuild with relocated jumps and header entry points
- [x] Text for translation: PO export, check, apply, character map, import of the Python `.txt` files; applied `sn.bin` matches the Python tool's
- [x] Parity with the Python tool's commands (the `movie\*.wmv` files are plain Windows Media, left out as the Python tool does)
- [x] Fuzz targets, crate READMEs and FORMATS.md
- [ ] See a translated scene in the running game

</details>

### NeXAS engine — マジこい！ (`giga-nexas`, ported from VNTools)

<details>
<summary>9 steps, 8 done, 1 open</summary>

- [x] `.pac` packs (Huffman index; zlib, LZSS and stored members): list, extract, pack, with the repeated names some packs hold; unchanged packs rebuild byte for byte
- [x] FIL masks, SPM sprites (areas and animations too) and `.dat` tables; repack edited members, whole or as a patch pack
- [x] `.bin` scripts: parse, list and rebuild both layouts (this game's single code block, with its variables and scenes; and the later one with two, without real files to try)
- [x] Text for translation (scripts and tables): PO export, check, apply (whole or as a patch pack), character map, reference pack, import of the Python `.txt` files; applied packs match the Python tool's
- [x] Names and order of the patch packs the game loads (`Update.pac` to `Update5.pac`, the highest wins), and which of the members that repeat a name
- [ ] See a translated scene in the running game
- [x] Movies (`Movie\*.mpg`): plain MPEG-1, read by `mpeg1`; every frame and sample matches FFmpeg (IDCT rounding aside)
- [x] Parity with the Python tool's commands (its JSON text export is left out: the PO files hold the same)
- [x] Fuzz targets: pac, huffman, lzss, formats, text (5 min each clean); crate README and FORMATS.md (packs, masks, sprites, tables, scripts, message codes)

</details>

### CatSystem2 — グリザイアの果実 (`ares-cs2`, ported from VNTools)

<details>
<summary>10 steps, 9 done, 1 open</summary>

- [x] `.int` packs, encrypted or not, with the passphrase read from the game: list, extract, pack
- [x] HG-3 pictures: every frame to PNG and back, pixel-equal to the Python tool, same streams before zlib; repack edited members
- [x] `.cst` scripts: parse, list, rebuild (all give the same bytes before zlib)
- [x] Text for translation: PO export, check, apply, character map, import of the Python `.txt` files; applied packs match the Python tool's
- [x] How the program reads titles and choices: split at spaces unless written as `(:The text)`; `text check` and `apply` warn of those the game would cut, and of texts longer than its buffers
- [x] Movies (the 6 `.mpg` of `movie.int`): plain MPEG-1, read by `mpeg1`; every frame and sample matches FFmpeg (IDCT rounding aside). The 7 `.wmv` are plain Windows Media, left as they are
- [x] Parity with the Python tool's commands (its JSON text export is left out: the PO files hold the same; `text --reverse` is `text export --charmap`)
- [x] Patch packs: `repack --patch` and `text apply --patch` write only what changed; the program loads every `update??.int` before its own packs, the highest number first
- [x] Fuzz targets: int, hg3, cst, text, key (5 min each clean); crate README and FORMATS.md (packs, encryption, patch packs, pictures, scripts, how the game reads a line)
- [ ] See a translated scene in the running game

</details>

### BGI / Ethornell — 大図書館の羊飼い (`buriko-bgi`, ported from VNTools)

<details>
<summary>9 steps, 8 done, 1 open</summary>

- [x] Inventory: 64 `.arc` packs with 40 897 members (CompressedBG v1 and v2, raw BGI pictures, `bw` sound, scripts); script instructions walked to their exact end in all 232 scripts, which finds 482 text lines the Python tool misses
- [x] `.arc` packs, DSC compression and BSE encryption: list, extract, pack (64 packs rebuilt byte for byte; no data here for `BURIKO ARC20` or BSE)
- [x] Pictures (CompressedBG, raw BGI) to PNG and back, `bw` sound to Ogg and back; repack edited members; loose files of a patch; join music loops. All 9 766 pictures and 30 770 sounds read; pixels equal to the Python tool's, but for two faults of it (D35)
- [x] Scripts (read instruction by instruction, listing); text as PO: export, check, apply, character map, reference text, import of the Python `.txt` files. The whole English patch, imported and applied, gives the Python tool's scripts byte for byte but for the names of one (D36, D37)
- [x] Movies (`movie.mpg`, `mvop.mpg` of `data02890`): plain MPEG-1, read by `mpeg1`; every frame and sample matches FFmpeg (IDCT rounding aside). The 24 `BF_Movie` animations are left as they are
- [x] Parity with the Python tool's commands (its JSON text export is left out: the PO files hold the same). The whole game (41 650 files) extracted by both gives the same files and pixels, with the first fault of D35 mended in a copy of the Python tool, but for the 28 thumbnails its second fault damages
- [x] Translations as loose scripts (`text apply --loose`), the form of the English patch (D38)
- [x] Fuzz targets: arc, dsc, picture, sound, script, text (5 min each clean); crate README and FORMATS.md (packs, DSC, BSE, pictures, sound, scripts, text)
- [ ] See a translated scene in the running game

</details>

### KiriKiri 2 — ノーブル☆ワークス (`kirikiri`, ported from VNTools)

<details>
<summary>7 steps, 6 done, 1 open</summary>

- [x] Inventory: 13 `.xp3` packs, not encrypted, every checksum right; TLG5 pictures, layered sprites, PSB data; the text is in SQLite databases (57 690 lines), and a scene found in the patch database is read whole from it
- [x] `.xp3` packs: list, extract, pack (`--like`); all 13 rebuild byte for byte
- [x] TLG pictures, composed sprites, PSB to JSON; edited files as a patch pack (same pixels and JSON as the Python tool; TLG6 only tested with made-up pictures)
- [x] Text for translation: PO export (`--reference`), check, apply as a patch, import of the Python `.txt` files (D41, D42). The same translations applied by both tools give the same rows in every table, with and without the English patch
- [x] Parity with the Python tool's commands (its JSON text export is left out: the PO files hold the same). The whole game (45 194 files and 142 composed sprites) extracted by both gives the same files and pixels, and each tool takes the other's extraction
- [x] Fuzz targets (`xp3`, `tlg`, `psb`, `sprite`, `sqlite`, `text`); crate README and FORMATS.md
- [ ] See a translated scene in the running game

</details>

### SiglusEngine — 星織ユメミライ Perfect Edition (`visualarts-siglus`, ported from VNTools)

<details>
<summary>7 steps, 6 done, 1 open</summary>

- [x] Inventory: `Scene.pck` (510 scenes, 330 896 strings; its key is found from the scenes), 3896 G00 pictures, 637 NWA sounds, 594 OVK archives with 37 882 voices, 40 OMV movies, `Gameexe.dat` and 3 `.dbs` tables, all read. The bytecode of every scene is walked to its end, with as many read flags as the scene declares
- [x] `Scene.pck`, LZ and keys; `Gameexe.dat`; `.dbs` tables: `siglus detect`, `list` and `findkey`. The 510 scenes, the configuration, the tables as CSV and an edited pack are the same as the Python tool's, and an unedited pack is rewritten byte for byte
- [x] G00 pictures, NWA, OVK, OMV: `siglus extract` and `pack` for the edited pictures and `Gameexe.txt` (D43, D44). Every picture and sound decodes to the Python tool's pixels and samples, and every picture is written and read back equal
- [x] Scenes and their text: `siglus disasm` and `siglus text export`, `import-txt`, `check`, `apply` (D45, D46). The 98 951 messages are the Python tool's lines, with the same voices, and a translation of 92 910 lines imported from its text files gives the same `Scene.pck` byte for byte
- [x] Parity with the Python tool's commands (its JSON text export is left out: the PO files hold the same). The whole game (49 914 files) extracted by both gives the same files and pixels, and each tool takes the other's extraction
- [x] Fuzz targets: pck, lz, scene, g00, sound, dbs, text (5 min each clean); crate README and FORMATS.md (packs, keys, LZ, scenes, text, pictures, sound, tables)
- [ ] See a translated scene in the running game

</details>

### Movies

<details>
<summary>3 steps, 2 done, 1 open</summary>

- [x] `indeo`: AVI, Indeo 5 key and inter frames, PCM and MS ADPCM sound (bit-exact with FFmpeg)
- [ ] `indeo`: Indeo 5 scalable frames (type 2); no test data yet
- [x] `mpeg1`: program streams, MPEG-1 video, Layer II sound

</details>
