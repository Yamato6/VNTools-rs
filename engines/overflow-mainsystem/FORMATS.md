# Overflow MainSystem formats

The files of Overflow's modular engine, in its two generations.

| | First generation | Second generation, with XML scripts |
|---|---|---|
| **Game read** | 妹でいこう！ (Imouto de Ikou!, PlentyOfPretty, 2002) | サマー・ラディッシュ・バケーション！！ Ver1.1 (2004), サマーラディッシュ２ (2004), マジカル★ユニティー (2003), ＬＯＳＴ−Ｍ (2004) |
| **Where** | the first sections | [Summer Radish Vacation!!](#summer-radish-vacation), [Summer Radish 2](#summer-radish-2), [マジカル★ユニティー](#マジカルユニティー), [ＬＯＳＴ−Ｍ](#ｌｏｓｔｍ) |
| **Addresses** | of its modules | of its own modules, which are different |

**What is where**

| Files | First generation | Second generation | `vntools ms` |
|---|---|---|---|
| `.CMP` packs | [packs](#cmp-packs-filesystemmod), [LZ](#lz-fun_10001000) | [packs](#packs) | `info`, `list`, `extract` |
| pictures | [pictures](#pictures), [mouths](#mouth-animation-gobj_subanimemod), [`MANP` animations](#manp-animations-seqs-fun_10001680), [`.CMAP` click maps](#cmap-click-maps-clickablemapmod) | [pictures](#pictures-1) | `extract --convert` |
| sound | Ogg | [sound](#sound) | |
| scripts | [`.scr` scripts](#scripts-scr), [commands](#commands) | [XML scripts](#xml-scripts) | `disasm`, `text` |
| profiles | | [Profiles](#profiles-ini-localprofilemod) | `ini` |
| saves | [saves](#saves-save-scrthdll) | [saves](#saves-saveglobaldat-savelocalnnnndat) | `save` |
| movie | [AVI, Indeo 5](../../codecs/indeo/FORMATS.md) | [MPEG-1](#opening-movie-summer_opmpg) | `vntools avi`, `vntools mpeg` |

**Source.** Each field gives its own: a function address in one of the
engine's modules, or "inferred" when it comes only from the data.

* [Install layout](#install-layout)
* [`.CMP` packs (`FileSystem.mod`)](#cmp-packs-filesystemmod)
* [Pictures](#pictures)
* [Scripts (`.scr`)](#scripts-scr)
* [Saves (`SAVE\`, `scrth.dll`)](#saves-save-scrthdll)
* [Summer Radish Vacation!!](#summer-radish-vacation)
* [Summer Radish 2](#summer-radish-2)
* [マジカル★ユニティー](#マジカルユニティー)
* [ＬＯＳＴ−Ｍ](#ｌｏｓｔｍ)

## Install layout

```text
MainSystem.exe   loader: reads PROPERTY.CNF, loads module\*.mod and *.dll
PROPERTY.CNF     Shift-JIS key = value file (title, window size, pack folders,
                 extra modules: Detail.dll, runscrmod.dll, scrth.dll)
GAME.INI         [INTEGER] user settings (text speed, font colours, volumes)
Splash.dll       splash screen; also holds the pack key (see below)
OPEN.avi         opening movie
SAVE\SYSTEM.BIN  system save
module\          one DLL per subsystem (FileSystem.mod, ScriptSystem.mod,
                 GObj_BGData.mod, GObj_CGData.mod, GObj_CHRData.mod, ...)
pack\*.CMP       data packs
```

Modules export `InitModule`, `ExitModule`, `GetModuleVersion` and one
obfuscated name with every character shifted up by one
(`_HfuNpevmfMjtu_m1` is `GetModuleList_l0`).

## `.CMP` packs (`FileSystem.mod`)

| Pack          | Members | Contents                                         |
|---------------|--------:|--------------------------------------------------|
| `BGDATA.CMP`  |     178 | 149 `.BGD` backgrounds, 29 `.ALP` wipe masks     |
| `BGMDATA.cmp` |      29 | `.ogg` music                                     |
| `CHRDATA.cmp` |     326 | `.CHR` sprites                                   |
| `EVDATA.cmp`  |     291 | `.CGD` event pictures                            |
| `SCRIPT.cmp`  |     166 | `.scr` compiled scripts                          |
| `SEDATA.cmp`  |     458 | `.ogg` sound effects                             |
| `SYSDAT.cmp`  |     193 | `.TEXB`, `.MANP`, `.CHR`, `.CGD`, `.CMAP`, `.ogg`|
| `VDATA.cmp`   |  22 711 | `.ogg` voices, plus a stray `makeogg.rb`         |

Every pack begins with the same UPX-packed Delphi DLL (`0x6400` bytes). The
engine never runs it: `FUN_100013d0` reads the pack from its end.

```text
0x6400   members, back to back, at absolute offsets
index    u32  unpacked size
         ...  LZ stream, each byte XORed with KEY[i % 16]
footer   u8[4] "PACK" XORed with KEY[0..4]         (FUN_100013d0)
         u32   offset of the index                  (FUN_100013d0)
```

`KEY` = `0f 25 3e 5c 2a 4b 77 90 05 8a 8e 46 eb 3d 11 43`, the first 16
bytes of a `"Binary"` resource of `Splash.dll` (file offset `0x17fa8`; its id
is word 6 of the table `GetResouceNo` returns). `MainSystem.exe` copies it
in `FUN_004010c0` to `DAT_0040ecec` and hands it to `FileSystem.mod` as
module message `0x19` (`FUN_004032e0`), before loading the other modules.
`FileSystem.mod` stores it in `DAT_10011cc0` (`FUN_100013a0`).

Unpacked index entries (walked by `FUN_10001a50`/`FUN_10001a90`, read by
`FUN_100016c0`):

| Offset | Type    | Meaning                                                   |
|--------|---------|-----------------------------------------------------------|
| +0     | u32     | member offset from the start of the pack                  |
| +4     | u8      | name length in UTF-16 units; 0 ends the list              |
| +5     | u8      | flags; bit 0 = compressed (`FUN_10004c00`)                |
| +6     | u32     | copied to the open file at `+0x218`, never read; 0 here   |
| +10    | u16[n]  | name, UTF-16LE, no terminator                             |

A member's stored size is the next entry's offset minus its own
(`FUN_10001ab0`); the closing entry holds the index offset. A compressed
member is `u32 unpacked size` + LZ stream, without XOR (`FUN_10004b20`,
`FUN_10004ba0`, `FUN_10001080`).

Names are compared after folding `a..=z` to uppercase (`FUN_10001ac0`; the
pack object is built with folding on by `FUN_10001340(this, 1)`, which also
folds the stored names, `FUN_10001a60`).

`FUN_100043e0` opens a pack by name. It first looks for patch packs
`<name>099.CMP` down to `<name>000.CMP` (or `.COM`), then `<name>.CMP` (or
`.COM`), first in `WorkDirectory` + `PackFolder`, then in `CurrentDirectory` +
`CurrentPackFolder` (the disc). No patch pack ships with this install.

Checked on all 24 669 members (`tests/game_data.rs`): members are contiguous
from `0x6400` to the index, flags are 0 or 1, the `+6` word is always 0, and
every LZ stream ends exactly at its member's end.

### LZ (`FUN_10001000`)

```text
0x00..=0x7F  n       literal run of n + 1 bytes
0x80..=0xFF  b0 b1   w = b0 << 8 | b1
                     length   = ((w >> 10) & 0x1E) + 2   (even, 2..=32)
                     distance = (w & 0x7FF) + 1           (1..=2048)
```

The decoder stops at the requested size and cuts the last token short.

`lz::compress` writes streams this decoder reads back, but not the same bytes
as the shipped ones: on Summer Radish Vacation!! 58 of 418 compressed members
and three of five indexes come out identical, the rest a few bytes longer.

## Pictures

Rows are bottom-up (DIB order) and pixels BGR in every format. Field-level
layouts are in the rustdoc of `src/graphic.rs`; this is the summary.

| Ext    | Module             | Decoder        | Header (u32 words)                              |
|--------|--------------------|----------------|-------------------------------------------------|
| `BGD`  | `GObj_BGData.mod`  | `FUN_10001000` | data size, width, height, 0                     |
| `CGD`  | `GObj_CGData.mod`  | `FUN_10001060` | size, width, height, animation block offset     |
| `CHR`  | `GObj_CHRData.mod` | `FUN_10001300` | size, rows end, width, height, x, y, 0, 0       |
| `TEXB` | `Texture.mod`      | `FUN_10001140` | width, height                                   |
| `ALP`  | `Wipe_AlphaFade.mod` | `FUN_10001070` | width, height                                 |
| `MANP` | `GObj_Manpu.mod`   | `FUN_10001680` | chunks "PICT", "SEQS", "ENDE" (tag, u32 size)    |

- `BGD`: 3 bytes per pixel pair; each channel is an adaptive 4-bit delta
  coder with three states (`DAT_1000a040` deltas, `DAT_1000a100` next state),
  running across the whole picture from value 0, state 1.
- `CGD`: byte codes with the previous pixel as predictor: `00..7F` a
  big-endian word of three signed 5-bit deltas, `80..BF` repeat, `C0..FE`
  literal BGR pixels, `FF` end. The stream is padded to 4 bytes; the
  animation block (if any) follows. When the block offset is 0 (34 of 379
  pictures), word 0 counts the size without the 16-byte header.
- `CHR`: per row, `00..7E` one translucent pixel of straight colour
  (loading multiplies it by `(c + 1) / 128`, `FUN_10001050`; drawing blends
  `dst * (254 - 2c) / 256 + colour`; checked against a screenshot of Summer
  Radish Vacation!!), `7F..9E` an opaque run,
  `9F..FE` a transparent skip, `FF` end of row (the rest of the row is
  transparent). Rows end at word 1 rounded up to 4; the animation block
  starts there (first word 0 when empty).
- `TEXB`: straight BGRA; `Texture.mod` premultiplies it into 7-bit alpha.
- `ALP`: one byte per pixel, bottom-up rows like the rest. `FUN_10001070`
  scales each byte to 0..128 (`v * 128 / 255`); `FUN_10001110` requires
  the screen to be 4 times the mask in both sides, and `FUN_100011e0` uses
  one byte for a 4x4 block, starting at the screen's bottom row (all 29
  masks are 200x150). During the wipe the old and new pictures are mixed
  with weights from `Wipe_ALPHA64.dll`'s tables at `(m + t) << s`: `t`
  rises from -128, `s` (0..2) sharpens the edge. The two clock masks
  (`0023`, `0028`) start at 12 o'clock only when read bottom-up.
- `MANP`: a list of chunks, each a 4-byte tag and a u32 data size, ended
  by `ENDE` (size 0). `PICT` holds an `(i32 id, u32 offset)` table ended by
  id -1, offsets from the chunk data, and one complete `CHR` per frame.
  `SEQS` holds the animations (below).

Checked on every picture of the game (`tests/game_data.rs`): 149 BGD, 379
CGD, 338 CHR, 55 MANP (all frames and sequences), 32 TEXB, 29 ALP.

### Mouth animation (`GObj_SubAnime.mod`)

The block after a `CGD`'s or `CHR`'s pixels is a list of parts ended by a
0 word:

```text
+0x00  u32  size of the part, this word included
+0x04  i16  character (chr_set's first argument: 1 麻由夏, 4 秋帆, 7 母 ...)
+0x06  i16  variant (always 0; scrth.dll asks for 0)
+0x08  i16  frame count (always 3)
+0x0A  i16  unused (0)
+0x0C  i16  x, i16 y, u16 width, u16 height
+0x14  frames of bottom-up BGRA rows, alpha 0 (clear) to 128 (opaque)
```

`x` and `y` are in the same coordinates as a `CHR`'s position (for a `CGD`,
its top left). `FUN_10002400` loads a part and premultiplies it by
`alpha / 128` (`FUN_10002290`, with an optional per-channel tint);
`FUN_10002530` copies pixels with alpha 128 and up, skips 0, and blends the
rest as `dst * (256 - 2a) / 256 + colour`, like `CHR`.

The parts are mouths. When a voice starts, `scrth.dll` attaches it to the
speaking character ("AttachVoiceAnimetion", `FUN_1001fda0`); each tick
(`FUN_1001b070`, called from `FUN_10009a70` once more than 0x7d ms have
passed since the last) it reads the voice's level and shows frame 0 when the level
is within ±0x40, otherwise the next step of the pattern at `DAT_10044a38`
(`2 1 2 0 1 2 1 0 2 1 2 0 1 0 1 0`, 16 steps), through the interface
`FUN_10001080` (character, variant, frame). In event pictures (239 parts in
222 pictures, up to 3 per picture) frame 0 is the picture's own pixels, the
closed mouth. Sprites (322 parts) leave the part's place clear, so the mouth
is always drawn; two of them (`STharuru04ac`, `STharuru04bc`) animate a
whole half body larger than the sprite.

### `MANP` animations (`SEQS`, `FUN_10001680`)

`(i32 id, u32 offset)` pairs ended by id -1, offsets in bytes from the chunk
data, then instruction words `op << 24 | argument`:

| Op | Meaning                                                              |
|----|----------------------------------------------------------------------|
| 00 | end of the sequence: return to the caller of `90`, or stop            |
| 10 | show frame `n` (a `PICT` id) at the next wait                         |
| 11 | show nothing                                                          |
| 20 | wait `n` ms                                                           |
| 21 | wait `n` ms at a resting point: marks the object idle (`+0x49`), and does not go on while it is held (`+0x4a`) |
| 80 | loop `n` times (0 forever) up to `81`                                 |
| 82 | loop until `n` ms have passed, up to `83`                             |
| 90 | run one of the next `n` words (sequence ids), picked with `rand`, then go on after them |

Waits count from the previous wait's end, so animations do not drift. The
game's 55 files use 00, 10, 11, 20, 21, 80 and 81, with waits of 41, 83, 125,
166, 250 and 333 ms; most loop three frames forever or play them once and
hide. `vntools ms extract --convert` writes them as `<name>.txt`.

### `.CMAP` click maps (`ClickableMap.mod`)

`u32 width`, `u32 height`, then one region id per pixel, 0 for none. Unlike
the pictures the rows are **top-down**: `FUN_100010e0` widens the ids to
u16, `FUN_10001130` places the map, and `FUN_10001040` answers a mouse
position with the id at `width * (y - top) + (x - left)`. `FUN_10001150`
can also fill a rectangle with an id, for maps built in code.

The one file, `SYSDAT/KaisouMap.CMAP` (800x114), is loaded by `scrth.dll`
for the recollection screen and placed at (0, 116) over `kaisou.BGD`; its
regions 1-5 (upper row) and 6-11 (lower row) are the 11 character buttons
and match the drawn buttons only when read top-down.

## Scripts (`.scr`)

Run by `runscrmod.dll` (`FUN_10004df0`); the commands live in `scrth.dll`
(`CScrTh`). `ScriptSystem.mod` has a different, unused u16-opcode VM.

```text
sources    UTF-16LE NUL-terminated strings, ended by an empty string
variables  same; variable 0x400 + i is name i (below 0x400: system[n])
strings    same; constants pushed by id
code       (u32 op, u32 a, u32 b) instructions, right after the strings
tail       u16 0
```

| Op | Meaning                                                             |
|----|---------------------------------------------------------------------|
| 0  | push variable `a` (`b`: 1 direct, 2 `a + pop()`, else array)        |
| 1  | push a reference to variable `a` (same modes)                       |
| 2  | push: `a = 1` integer `b`, `a = 2` string `b`                       |
| 3  | drop                                                                |
| 4  | store: pop value, pop reference, push value                         |
| 5–10 | add, sub, mul, div, mod, neg                                      |
| 11 | compare, `a`: 0x21 `==`, 0x22 `!=`, 0x23 `<`, 0x24 `<=`, 0x25 `>`, 0x26 `>=` |
| 12 | end                                                                 |
| 13 | jump to instruction `a`                                             |
| 14/15 | pop, jump to `a` if zero / not zero (push 0 / 1 first if `b`)    |
| 16 | call a command with `a` arguments; the first pushed is its name     |
| 17 | call through `FUN_100020e0` (unused)                                |
| 19 | source line `a` (debug output; unused)                              |
| 20 | sets `+0x40b0`, runs `FUN_100047f0` (unused)                        |
| 21 | message `a` starts (`FUN_10001f50`)                                 |

All 166 scripts parse and rebuild byte for byte; they hold 366 114 calls
to 28 commands (`Script::call_heads` finds each call's name by tracking the
stack): `chr_set`, `Setmes`, `Putmes` (about 113 880 each), `Fade`, `Ldbg`,
`Cch`, `Ldchr`, `Playbgm`, `Playse`, `Ccc`, `Rch`, `Lch`, `RLdchr`,
`LLdchr`, `Manpu`, `Ldev`, `BgdXY`, `Change`, `Setsel`, `Wait`, `Getflag`,
`Setflag`, `Setsysbit`, `Setrcflag`, `Ending`, `Getsysbit`, `EVScr`,
`Movie`. One call in `729ka.scr` (instruction 5705) has no name: the
compiler turned an undefined identifier into an array reference that pops
the pushed "Ldchr".

### Text

Text is passed to commands as string constants, and the compiler gives
every pushed string its own table entry (checked on all scripts), so
`text.rs` keys a translation by script and string index and applies it by
replacing that entry.

| Command   | Arguments after the name           | Text                 |
|-----------|------------------------------------|----------------------|
| `chr_set` | face, [name, [mode]]               | name (`【久志】`)    |
| `Setmes`  | text, [voice, [voice]]             | text                 |
| `Setsel`  | text, option, [text, option ...]   | every text           |

A `Setmes` follows `message N` (op 21), which numbers the message, and the
last `chr_set`; a `chr_set` with no name makes the message narration. A
typical line:

```text
push "chr_set" / push 1 / push "【麻由夏】" / call 3 / pop
message 0
push "Setmes" / push "ＯＫ。目を覚ましたから、解凍成功" / push "711fu_0000" / call 3 / pop
push "Putmes" / call 1 / pop
```

The scripts show 113 884 messages, 87 946 speaker names and 290 options
(202 120 strings). `func_Setmes` hands the text to `FUN_10008b00`, which
replaces `*1` (239 uses) with the hero's family name (`CScrTh+0x57ce`, 吉住)
and `*2` (736) with his given name (`+0x57c0`, 久志), both saved with each
game; then the text goes through the ANSI code page
(Shift-JIS) and the engine wraps lines itself, so no script has a line
break. `vtext*.scr` hold what look like writer's notes (`・91ma_endへ`) as
messages; they are exported like the rest.

### Commands

`scrth.dll` keeps its commands in a table at `0x10041ca0`: (name, handler)
pairs ended by a null name, registered by `FUN_1000e890`; there are 30, so
`Scroll` and `Resetflag` exist but no script calls them.
`re/ghidra/ScrthNameFunctions.java` names each handler `func_<command>`
after the dll's own error strings (`ERROR(func_Setmes)`). For a call,
`FUN_1000e960` copies the arguments after the name into three arrays of
16: the type (`0x10060448`, 1 integer, 2 string), the integer
(`0x10051a70`) and the string (`0x10058020 + 0x800 * i`, Shift-JIS). An
argument left out has type 0, and the handlers use a default for it.
Below, arguments count from 0 after the name. Defaults are in brackets.

Commands that report a result write it to `system[n]` through
`FUN_10005f20` (`set_system_value`), and the script reads it back with
`push n / push system[0][+pop]`. Here is every slot the scripts use:

| Slot      | Holds                                                         |
|-----------|---------------------------------------------------------------|
| 32        | the picked `Setsel` option, by position from 0 (not its number) |
| 33        | the result of `Getflag` and `Getsysbit` (0 or 1)              |
| 100..112, 200..211 | the scripts' own variables (written with `ref`)      |

The screen is built twice. The current screen (`0x10052abc`) shows the
background and the sprites. Commands that change the scene draw into the
next screen (`0x10052ac0`), and a `Fade` brings it in. So a scene change
reads `Ldbg` / `Ccc` / `Ldchr ...` / `Fade 4`. Sprites keep a stack of up
to 8 (`+0x5720` count, `+0x5724` objects, `+0x8a4` x/y, `+0x8e4` character,
`+0x4a4` file). A sprite's x of 0 is the centre, -200 the left and 200 the
right. A missing picture falls back to `BGDATA/NOBG.BGD`,
`EVDATA/BLACK.CGD` or `CHRDATA/STmayuka01ab.CHR`.

| Command     | Arguments                     | Effect |
|-------------|-------------------------------|--------|
| `chr_set`   | character, [name], [mode]     | speaker of the next message (`0x10051a68`), name for the name plate. Mode 1 stops lip sync for this message |
| `Setmes`    | text, [voice 1], [voice 2]    | prepares the message, plays nothing yet. Names are put in place (`*1`, `*2`), and the voice is loaded from `VDATA/<voice>.ogg` |
| `Putmes`    | —                             | shows the prepared message and plays its voice. Waits for a click |
| `Setsel`    | text, option, [text, option] … | choice of up to 16 lines; see below |
| `Ldbg`      | name, [tint], [x], [y], [layer] | background `BGDATA/<name>.BGD`; see below |
| `Ldchr`     | name, [character], [x], [y], [keep] | sprite `CHRDATA/<name>.CHR` at (x, y). Unless keep is 1, it replaces the sprite at x 0 |
| `LLdchr`    | name, [character]             | sprite at x -200. A lone centre sprite moves to 200, and one already at -200 is replaced |
| `RLdchr`    | name, [character]             | the same on the right: x 200, a centre sprite moves to -200 |
| `Cch` / `Lch` / `Rch` | name, [character]   | replaces the sprite at x 0 / -200 / 200; the others stay |
| `Ccc`       | [ignored]                     | empties the sprite stack; the current screen keeps them until the next `Fade` |
| `Ldev`      | name, [picture], [x], [y], [layer] | event picture `EVDATA/<name>.CGD` (or its `_h` variant, which 39 pictures have, when the setting `+0x12dc→+4` is 1). It clears the sprites, sets flag 0x400 + picture, and starts the picture's mouth parts |
| `Fade`      | type, [ms]                    | transition to the next screen; see below |
| `Playbgm`   | mode, [loop], [intro], [ms out], [ms in] | music; see below |
| `Playse`    | channel, mode, [file or ms]   | sound effects on channels 0..3 (`+0x1d34`). Mode 0 stops. Mode 1 plays `SEDATA/<file>.ogg` once, mode 2 loops it (bit in `+0x12ec`). Mode 3 fades out over ms [2000]. The scripts use modes 0 and 1 on channel 0 |
| `Wait`      | ms                            | waits; a click ends it early (state 0x78) |
| `Manpu`     | see below                     | manga symbols (`SYSDAT/<name>.MANP`) |
| `EVScr`     | dx, dy, steps, ms             | scrolls the event pictures by (dx, dy) per step, one step every ms, until steps (state 0x127; skip jumps to the end) |
| `Scroll`    | dx, dy, steps, ms             | the same for the backgrounds (state 0x122); unused |
| `BgdXY`     | x, y, …                       | does nothing (`ret`) |
| `Setflag` / `Resetflag` / `Getflag` | n  | flag n (< 0x11800) of the game: bit n of the region at 0x80 (`FUN_10007b00`, `FUN_10007a80`) |
| `Setsysbit` | n, value                      | system bit n (< 0x400), region at 0 of the game buffer |
| `Getsysbit` | n                             | reads it into `system[33]` |
| `Setrcflag` | n                             | flag 0x400 + n, as `Ldev` does: the scene counts as seen for the recollection screen |
| `Change`    | script                        | saves the current script's `.BIT`, runs `SCRIPT/<script>.scr` from its start and loads its `.BIT`. Text after a comma is appended to the path; no script does that |
| `Movie`     | file                          | plays the video (`FUN_10027280`; `OPEN.avi`) until it ends or is skipped (state 0xfa) |
| `Ending`    | [1], heroine                  | 1 sets bit 0 of `SYSTEM.BIN`. Then it rolls the staff over heroine 0..10's ending pictures (state 0x212, see "Staff roll" below) |

`chr_set`'s character number picks the voice volume setting (capped at
19), the lip-synced sprite (the one loaded with the same number) and the
font of the message (`+0x12d8→+0x288 + 4 × character`, a face from the
list at `0x10052b38`). The scripts use 0 久志 (the hero), 1 麻由夏, 2 冬乃, 3 春瑠,
4 秋帆, 5 美織, 6 かづき, 7 母, 8 リコ, 9 エナ, 10 ニナ, 11 ユマ, 12 謙吾,
13 純一, 14 郁子, 15 父, 17 きのみ, 18 narration (no name) and 19 for minor
characters. `Ending`'s heroine numbers run 0 mayuka, 1 haruru, 2 akiho,
3 fuyuno, 4 seika, 5 miori, 6 ikuko, 7 riko, 8 kazuki, 9 ena, 10 yuma.

**Voices.** Voice ids follow the source lines: 31 742 messages
have none, 24 964 one and 57 178 two (`n`, `n + 2`). Most of these name
no file: `VDATA.cmp` holds 22 711 voices. The second id matters only for
messages that name the hero (`*1`/`*2`). 468 of them have both files:
voice 1 says the default name, and voice 2 is a take without it.
`FUN_10009070` sets bit 0 of `+0x57bc` while the given name is still 久志
and bit 1 while both readings are still ひさし / よしずみ (the family name's
kanji is not checked). It runs when a game starts or is loaded from the
title (state 0xa0) and after the save/load screen (state 0xdc), but not
after a load from the right-click menu (`FUN_1000f4d0`, case 0x3f3).
`Setmes` (`0x1001ce40`) builds the path `VDATA/<voice>.ogg`. With bit 1
set it uses voice 1 and ignores voice 2. With bit 1 clear it uses voice 2
whenever the script gives one (argument type 2, `0x10060450`), else voice
1; a missing voice 2 file plays nothing rather than falling back.
Bit 0 lets `Putmes` show the hero's name plate as a picture; otherwise it
draws the typed name. A message plays no voice if that character's voice
setting (`+0x12e0→+0xa0 + 4 × character`) is off.

The names can never change in the shipped game, so bit 1 is always set
and voice 2 never plays. Only the constructor (`FUN_1000ecc0`, from the
defaults at `0x10041778`) and `save_read` write them. `scrth.dll` keeps a
dialog for them (resource 130, 名前を変更する: family and given name in kanji
and reading, full-width, at most 6 characters), but it imports neither
`DialogBoxParam` nor `GetDlgItemText`, and neither right-click menu
(resources 136, 1007) has an item for it. `Detail.dll`'s option pages have
no name fields either.

The message history replays a record's voice through `FUN_10018ef0`
(called from the history screen `FUN_1000bad0`, state 0xc9). It starts
from voice 1 and copies voice 2 over it only if bit 1 is set *and* bit 1
of `+0xca8 + 4 × character` is set, the reverse of `Setmes`. It also
copies from the wrong place (`+0x22 + 4 × voice 1 length` instead of 2 ×).
Nothing sets the `+0xca8` block: only `save_read` and `save_write` touch
it, and the prologue saves hold zeros there. So the history always
replays voice 1. `FUN_10018ef0` also builds a `VDATA2/<voice>.ogg` path
that it never uses.
Name plates are pictures, picked by the speaker's place in a table of 80
names at `0x10041788` (`【かづき】` … `【電話の相手】`), eight to a row of
`NAME.TEXB`; any other name is written as text.

**Message window.** The name plate sits at (30, 392). The text is 672
pixels wide at (63, 454), 28 pixels high, in the character's font. While a voice plays, the
music is lowered (`+0x12e0→+0x140`).

**`Setsel`.** It saves to slot 99 first (`FUN_1000cd60`), unless
`+0x5d44` says not to. Each option's text may hold up to 63 characters.
The lines are centred, `(25 - longest) × 16` from the left, at y = 200 +
64 × line. An option already picked in any game (`FUN_10007b80`, bit
0x180 + option of the flags) is drawn in a second style. Clicking one
sets that bit (`FUN_10007bc0`), records it in the history and writes its
position to `system[32]`.

**`Ldbg`.** Layer 0, the default, is the scene's background. Loading it
keeps the old one for the transition (two per layer, `+0x570c` picks the
current one). It also clears the sprites and the event picture. Layers 1
to 4 draw over it. Tint 1 multiplies the sprites' colours by (1.0, 0.9,
0.9) and tint 2 by (0.7, 0.7, 1.0) (`FUN_100188c0`). The scripts use 1
with the evening backgrounds (`bg..b`) and 2 with the night ones (`..c`,
`..d`). The tint is saved (`+0x12f0`) and lasts until the next `Ldbg`.

**`Fade`.** ms defaults to a setting (`+0x12d4→+0x10`). While
skipping it is 0, if `+0x12d4→+0x14` allows that.

| Type | Transition |
|------|------------|
| 0    | clears the scene (background `BLACK`, no sprites, no event picture) and fades to black |
| 1    | fades in from black |
| 2, 3 | the same with white: 2 fades out, 3 fades in |
| 4    | cross-fade to the next screen (8028 of the 9549 calls) |
| 5    | drops every sprite with a cross-fade |
| 6..34 | wipe through a mask, `BGDATA/0001.ALP` … `0030.ALP` in order with `0006` left out (type 11 is `0007`). A missing mask falls back to `0001` |

**`Playbgm`.** There are two players (`+0x1da4`), and `+0x1e14` picks the
current one. Mode 0 fades the music out over the second argument [1000 ms]
(or stops it if fades are off). Mode 3 does the same, waits, then frees it.
Mode 1 fades out the playing track over [ms out], switches players and
starts `BGMDATA/<loop>.ogg`, fading in over [ms in]. When the third
argument is a string, `BGMDATA/<intro>.ogg` plays once before the loop,
and the two times move one place along. Mode 2 starts without fading. An
integer in place of the loop picks `BGMxxI.ogg` / `BGMxxL.ogg` from a
table at `0x100449f0`; no script does that. One call in the scripts passes
a background name (`Playbgm 1, "bg01c", 0`), which plays nothing.

**`Manpu`.** Up to 8 slots (`+0x58e0`) of `MANP` animations, drawn over
the scene. A string first argument loads, an integer one is an order:

```text
Manpu name, mode, [slot], [seq], [x], [y]   load SYSDAT/<name>.MANP into slot, placed at (x, -y);
                                            mode 1 then plays seq and waits for its end,
                                            mode 2 also takes (n, m) pairs from the 7th argument on
Manpu 3, slot, seq, x, y       start sequence seq at (x, -y)
Manpu 4, slot, seq             at the next rest, change to sequence seq; waits for that rest
Manpu 5, slot                  stop at the next rest and wait for it, then unload
Manpu 0, slot                  stop and unload
Manpu 2, slot, x, y, (n, m)…   move the slot and store (n, m) pairs
```

The scripts only use three, always on slot 0: `Manpu "mp03", 2` loads,
`Manpu 3, 0, seq, x, y` starts, and `Manpu 5, 0` waits and unloads (136,
136 and 135 times). Except for `Manpu 0`, nothing happens when the manga symbols
setting (`+0x12dc→+8`) is off. The slots are saved with the game.

A rest is a sequence's op 0x21: the animation holds there until it is
told to go on, and an order waiting on the slot sees it as idle.

**States.** Commands that take time set `CScrTh+0x44` (the old value is
kept at `+0x48`), and the main loop (the state switch in `FUN_1000f4d0`) waits in
that state until it ends: 0x78 `Wait`, 0xfa `Movie`, 0x122 `Scroll`,
0x127 `EVScr`, 400 `Setsel`, 0x212 `Ending`.

### Staff roll (state 0x212, `FUN_10002980`)

`func_Ending` keeps the heroine at `+0x5d70`. The roll plays
`BGMDATA/KOIYORI.ogg` and goes through two tables of `(wchar *file, u32
ms)`: the heroine's pictures at `0x1003f3c8` (seven per heroine,
`SYSDAT/<heroine>ED01.CGD` … `ED06.CGD` and a null) and the staff cards
at `0x1003f6e0` (`SYSDAT/staff01.CHR` … `staff12.CHR`, then a null),
all 18 250 ms. State 700 loads the next picture and card, 800 the next
card alone, so a picture stays for two cards. Each step cross-fades over
2000 ms (`+0x5d6c`, states 100 and 200) inside its 18 250 ms. After the
last card, state 500 clears the sprites and shows `ED07` and `ED08` from
the table at `0x1003f630` (`file, ms, file, ms` per heroine, 18 250 ms
each), then holds the last for 4000 ms; state 0x5a fades to black in
1000 ms, sets bit 1 of `SYSTEM.BIN` and goes to the logo (state 0x109).
The player can end the roll at once (`FUN_10005f10`, `FUN_100256b0`: state 0x5a) only when bit 1 was
already set as it started.

### Title (states 0x109 on)

The logo is `SYSDAT/overflow.BGD`, faded in from black over 1000 ms;
`SYSDAT/0000.ogg` plays over it once bit 0 of `SYSTEM.BIN` (a heroine's
ending seen) is set. It stays 3000 ms (a click ends the wait) and fades
out. The cover, `maintitle.BGD`, fades in over 1000 ms and stays until a
click, then cross-fades in 500 ms to `title.BGD` with the music `M01`.
The menu's rows are cut from `menu.TEXB`, 372 × 39 each, plain from
x = 372 and lit from x = 0, drawn at x = 214, y = 323 + 45 × row:
はじめから, つづきから (always drawn, picked only when there is a save),
おぷしょん, おたのしみ (only once bit 0 is set) and しゅうりょう, which
moves up when おたのしみ is missing. おたのしみ opens a second menu: CG,
sound, recollection and back.

### Extras tables (`scrth.dll`)

- **CG mode**, `0x1003c328`: eleven lists, one per heroine (秋帆, エナ,
  冬乃, 春瑠, かづき, 麻由夏, 美織, リコ, 星夏, 郁子, ユマ), 215 pictures
  in all. Each entry is the flag number n of the picture (seen when flag
  0x400 + n is set), its `EVDATA` name and an optional variant (another
  number and name).
- **Sound mode**, `0x10041718`: 22 tracks (`M10` is there twice), titled
  by the `SMMENU` pictures. They are all open once bit 0 is set.
- **Recollection**, `0x1003fd90`: 16-byte records `(u32 flag, char
  *script, u32 flag, char *script)`, 0x1e0 bytes per heroine in the order
  麻由夏, 春瑠, 秋帆, 冬乃, 星夏, 美織, 郁子, リコ, かづき, エナ, ユマ,
  ended by a null script: 29 scenes, opened by `Setrcflag n` (flag
  0x400 + n). A scene's thumbnail is the k-th 160 × 120 cell of
  `SYSDAT/LBSAMnn.TEXB` for heroine nn, k counting two cells for a record
  with a second script (春瑠's first, which names the same scene twice).
  冬乃 has four scenes and three cells. A scene plays as a game of its own
  (`+0x5d44`), which ends at the scene's end.

### Slips in the scripts

The engine reads these as written:

- `730mi`: the answer おやすみ on 7/30 sets `system[104]` (郁子's count)
  to `system[103]` (美織's) plus one. `731mi` offers the choice that
  leads to 郁子's ending only when `system[104]` is 5 or more.
- `729ka` at 5704: `Ldchr` takes a variable `%かづき２部屋着１緊張[...]`
  in place of a quoted name, so the call has no command name.
- `801ena`: `Ldev "bg27"` names a background; `EVDATA/bg27.CGD` does not
  exist, and `func_Ldev` falls back to `EVDATA/BLACK.CGD`.

## Saves (`SAVE\`, `scrth.dll`)

Layouts come from the code (`FUN_1000cd60` writes a game, `FUN_1000aec0`
reads it) and were checked on four real saves made in the prologue
(`pror1.scr`): each parses whole and rebuilds byte for byte, their system
bits are the `Setsysbit`s played (135, then 132..134 and 125), the flags
1475..1477 are the event pictures 451..453 (`mayuka01`, `01a`, `01b`) and
choice 246 is the option picked. `vntools ms save <file>` shows any of
them. Slot 99 is written along with a slot save (a copy of the latest).

| File            | Contents                                                    |
|-----------------|-------------------------------------------------------------|
| `SYSTEM.BIN`    | the 0x2300-byte flag buffer (`FUN_100070d0` / `FUN_10007160`) |
| `SISGO<nn>.BIN` | a saved game                                                |
| `<script>.BIT`  | 0x200 bytes of read-message bits of one script              |
| `SISGO<nn>.HIS` | `CURRENT.HIS` at the time, `u16 0`, size of the last record (`+0x1ecc`), its sequence number (`+0x1ed0 - 1`) |

### Flags

The game buffer (`+0x56e8`) and the system buffer (`+0x56ec`, saved as
`SYSTEM.BIN`) are both 0x2300 bytes. Bit `n % 8` of byte `n / 8` of a
region. Apart from the system bits, the whole buffer is one flag space:
flag n is bit n of the bytes from 0x80 (`FUN_10007a80` / `FUN_10007b00`).
Pictures seen and choices picked are flags with fixed numbers.

| Bytes            | Holds                                          | Flags          | Merge  | Game end |
|------------------|------------------------------------------------|----------------|--------|----------|
| `0x000..0x080`   | system bits 0..0x3FF (`Setsysbit`, `Getsysbit`) | —              | ORed   | kept |
| `0x080..0x100`   | the scripts' flags (`Setflag`, `Getflag`, `Resetflag`; 102..180 used) | 0..0x3FF | none | cleared |
| `0x100..0x180`   | event pictures seen: `Ldev name n` and `Setrcflag n` (n ≤ 930 used) | 0x400 + n | ORed | kept |
| `0x180..0x280`   | choice options picked, by `Setsel` option number (`FUN_10007bc0`; ≤ 341 used) | 0x800 + n | ORed | kept |
| `0x280..0x300`   | unused                                         | 0x1000..0x13FF | none   | cleared |
| `0x300..0x1300`  | unused                                         | 0x1400..0x93FF | copied | kept |
| `0x1300..0x2300` | unused                                         | 0x9400..0x113FF | none  | cleared |

`FUN_10009390(to, from)` merges one buffer into the other. It ORs the
rows marked ORed and copies `0x300..0x1300` whole, so the last copy
wins. The system gets the game's bits when a game is saved, loaded or ended.
The game gets the system's after loading a save and when a new game starts.
When a game ends (back to the title, or after an ending), `FUN_10005f50`
clears the game's rows marked "cleared".

Nothing reads or writes `0x280..0x2300` apart from these copies: no code in
`scrth.dll` does (the buffers belong to `CScrTh`, and no other module
names `SYSTEM.BIN`), and the scripts' flags stay below 0x400. A script flag from
0x1400 to 0x93FF would have been global, kept across games like the
system bits. `Setflag` accepts flags up to 0x117FF, which reaches 0x80
bytes past the end of the buffer. The recollection screen reads system
bits 100..110, one per button (`FUN_10007ac0`).

### `SISGO<nn>.BIN`

Fields follow each other with no padding (`CScrTh` offsets):

```text
u16[3]      date from _strdate: month, day, year; u16[3] time
char[14]×4  given name (+0x57c0, *2), family name (+0x57ce, *1) and their
            readings (+0x57dc, +0x57ea), Shift-JIS: 久志 吉住 ひさし よしずみ
u32 n, u32 current (+0x570c), n × (i32 x, i32 y, wchar[64] file)   backgrounds, n ≤ 4
u32 n, u32 current (+0x5764), n × (same)                           event pictures (Ldev), n ≤ 4
8 × (i32 x, i32 y), u32[8] running, u32[8] sequence, 8 × wchar[64] file   Manpu slots
u32 n, n × (i32 x, i32 y, wchar[64] file, u32 character)          sprites, n ≤ 8
wchar[64]×3 the running script (+0x904), Playbgm's intro (+0x984) and loop (+0xa04)
u32[7] +0xa84..+0xa9c, byte[0x100] +0xaa0, byte[0x100] +0xba0, u32 +0xca4,
byte[0x100] +0xca8, u32 Ldbg's tint (+0x12f0)
byte[0x2300] the flags; u32 +0x1304; u32 +0x1318
u32 n, n × 8 bytes  the script machine's values (+0x1310); value 31's second word is the ip
u32 n, n × (name bytes, 0, u32 value)   named values (std::map at +0x132c)
u8 0, u8 0
```

The `.BIT` saved with a game is named after the running script, its
directory and extension dropped. `message n` (opcode 21, `runscrmod.dll`
`FUN_10001f50`) sets bit `n % 8` of byte `n / 8`, and skips numbers past the
buffer: only the notes scripts (`vtext*.scr`, up to 7000) have any.

### `CURRENT.HIS` (message history)

`CURRENT.HIS` sits in the game folder. The engine appends one record per
message (`Putmes`, `FUN_1001fe20`) and per picked choice (`FUN_1000f4d0`).
The history object at `CScrTh+0x1ecc` writes records to disk
(`FUN_100124e0`). It keeps the last 0x200 in memory and reloads them by
walking back from the end of the file with each record's previous size
(`FUN_100126c0`). Records follow each other with no file header:

```text
u16 size, u16 size of the previous record (0 for the first)
u32 file offset of this record (-1 in memory until written)
u16 type, u16 0, u32 sequence number (+0x1ed0, from 0)
type 1, message:
  u32 voice 1 length, u32 voice 2 length, u32 speaker length (UTF-16 units)
  u16 character (global 0x10051a68: chr_set's number, 0 for none; it picks
      the voice volume slot), u16 0, u16 0
  at +0x22: voice 1, voice 2, speaker, text, as UTF-16 with no separators,
  then 4 zero bytes
type 2, picked choice:
  u16 0, u16 option index (from 0)
  at +0x14: the option text, then 16 zero bytes
```

Voices are ids such as `pror1_0016`; a record keeps both ids of a message
that has two (`pror1_0432` + `pror1_0434`, see "Voices" under Commands). The speaker keeps its brackets
(`【久志】`), and the text is stored after substitution (`*1` reads 吉住). The
game's `current.his` (432 records) and the four saved histories rebuild
byte for byte. `vntools ms save` prints them.

## Summer Radish Vacation!!

サマー・ラディッシュ・バケーション！！ Ver1.1 (Overflow)
runs a later MainSystem: scripts are XML read by xerces-c instead of compiled
`.scr`, and the subsystems are split into `.mod` and `.sdll` modules. None of
its module files matches 妹でいこう！'s.

### Install layout

```text
SummerRadish.exe   loader
MainSystem.dll     engine core
PROPERTY.CNF       Shift-JIS key = value file: PackFolder = PACK\,
                   INI-ENGINE = @ENGINE.INI, INI-GRAPHIC/MESSAGE/CONFIG = @INI/*.INI
ENGINE.INI         profile in a "StackWorkFile1.0" wrapper (see Profiles)
summer_op.mpg      opening movie, MPEG-1 program stream
module\            Engine, Graphic, GraphicBase, Message, Sound, Config,
                   NameEntry, PopupMenu, SummerRadish, EasyTitle, EasySaveLoad,
                   EasySelect, EasyConfig, EasyOmakeMode (.mod / .sdll),
                   SCRIPT.mod + xerces-c_2_4_0.dll, ogg.dll, vorbis.dll
PACK\*.cmp         data packs
SAVE\              GLOBAL.DAT, LOCALnnnn.DAT, SMRADISH.INI (written on first run)
```

### Packs

Same `.CMP` layout, key and LZ as above. The key is `BINARY` resource 105
of `SummerRadish.exe` (file offset `0x19280`) instead of a `Splash.dll`
resource: the loader passes `MainSystem` a block with the instance, the
title, resource ids (the fourth names the key) and the module folder.
Checked on all 5 976 members (`tests/summer_radish_game_data.rs`):

| Pack          | Members | Contents                                                  |
|---------------|--------:|-----------------------------------------------------------|
| `GRAPHIC.cmp` |     379 | 45 `.BGD`, 175 `.CGD`, 136 `.CHR` (stored), 10 `.CMAP`, 13 `.TEXB` |
| `INI.cmp`     |       8 | `.INI`, UTF-16LE text without BOM                         |
| `SCRIPT.cmp`  |     167 | `.XML` scripts, UTF-8                                     |
| `SOUND.cmp`   |     186 | `.ogg` (stored): 160 at the root, 26 under `BGM/`         |
| `VOICE.cmp`   |    5236 | `.ogg` (stored)                                           |

All members but Ogg and `.CHR` are compressed.

`FileSystem.mod` (sha256 `975f5dfc…`, the same file in Summer Radish 2)
keeps packs in named groups. `PackGroup_Open` (`0x100035f0`) opens group
`<name>` from `WorkDirectory` + `PackFolder` (from `CurrentDirectory` +
`CurrentPackFolder` when neither `<name>.CMP` nor `.COM` is there): every
patch pack `<name>099` down to `<name>000` it finds (`.CMP`, else `.COM`),
then `<name>.CMP` (else `.COM`), which must exist. `Pack_Open`
(`0x10004160`) reads each, with the key in `DAT_10011ef8`.

A path `<group>/<member>` opens through module service 1 (`Service01_Open`
`0x10003aa0` → `FileSystem_Open` `0x10001ed0`): `PackGroup_OpenMember`
(`0x10001cf0`) tries the group's packs in that order and takes the first
entry of that name in the first pack that has one (`Pack_OpenMember`
`0x100043f0`). A path that starts with `/` or a drive (`X:` / `X\`) is a
plain file; a member no pack has falls back to a plain file of that
path. Service 7 (`Service07_OpenVersion` `0x10003b60` →
`FileSystem_OpenVersion` `0x10001f70`) also asks for the `+6` word
(`Pack_OpenMemberVersion` `0x10004610`), so a save made before a patch
still finds the script version it names in the main pack.

`overflow_mainsystem::PackGroup` searches the same way. `pack::file_names`
gives a later member of a name already used `.v%08X` (its `+6` word) before
the extension, which `vntools ms extract` and the browser use so that no
copy overwrites another.

Member names may hold folders, separated by `/`, up to two deep:
`ADDCHAR/ST_YHK2a.CHR`, `BGM/INTORO/…ogg`. GRAPHIC uses `ADDCHAR` (20
`.CHR`), `BYTE`, `DATE`, `END`, `MAP`, `MODE`, `TITLE`, `UNIFORM` (`.CGD`,
plus the `.CMAP`/`.TEXB` of each screen) and `FRAME`; the
other 297 sit at the root. `vntools ms extract` recreates the folders.

The `+6` word of the index entries is 0 everywhere but in `SCRIPT.cmp`, where
it is `0x0200000n` with `n` = 0 (157 scripts), 1 (6), 2 (2) or 3 (2). It is
the version of the script: `SCRIPT.mod` asks for it (`FUN_100147a0`) when it
loads a file without a given one and writes it into the saves. `pack::write`
keeps it, so every unpacked index rebuilds byte for byte; members and their
offsets are contiguous from `0x6400`, and every LZ stream ends at its
member's end.

### Pictures

Every GRAPHIC member decodes with the 妹でいこう！ decoders above, unchanged,
and passes the same checks: sizes in the headers, streams that end at the
4-byte boundary before the animation block, blocks that end at the member's
end, event frame 0 equal to the picture under it, sprites clear under their
parts (`tests/summer_radish_game_data.rs`). What differs is how the game uses
them:

| | 妹でいこう！ | Summer Radish Vacation!! |
|---|---|---|
| `.CGD` without an animation block | 34 | none: all 175 carry one, most of them empty |
| `.CHR` in the pack | compressed | stored |
| animated parts | 561, mouths of 3 frames, characters 1-17 | 234 (116 in events, 118 in sprites), mouths of 3 frames, characters 2-8 and 14 |
| sprite parts outside the sprite | 2 | none |
| `.CMAP` | 1 (recollection screen) | 10: message frame, backlog, maps, CG/recollection/sound modes, uniform choice |
| `.ALP`, `.MANP` | 29, 55 | none |
| picture sizes | 800x600 screens | 800x600, but the 5 `BYTE/` scenes are 368x278 |

The folders of GRAPHIC:

| Folder | Holds |
|---|---|
| (root) | backgrounds `BGnnn_n.BGD` and plain `白`/`茶`/`黒.BGD`, events `EV_*.CGD`, ending events `ED_*.CGD`, sprites `ST_*.CHR` (116), and `doujin01`-`04`, `pinup`, `shift`, `人物相関図` (`.CGD`) |
| `ADDCHAR/` | 20 `.CHR` named like a root sprite (`ST_YHK2a`…`ST_YHK5e`): a 23x17 patch of the skin around the mouth, at the same screen position, with a hole and three mouth frames. Most of those sprites have their mouth painted in and no part, so the patch adds the lip movement; where both are opaque the patch equals the sprite (only `ST_YHK4d` has a mouth part of its own, whose hole the patch partly covers). The script picks it with `LOADADDCHAR` (see "Pictures and wipes"). |
| `BYTE/` | the part-time job (バイト) scenes: `floor`, `misemae`, `opencafe`, `register`, `souko` |
| `DATE/` | day cards `805`…`818` (August 5 to 18) |
| `END/` | `END1`…`END7`, staff roll screens |
| `FRAME/` | message frame, speaker names (`MESSNAME`), backlog and choice buttons (`SELECT`), all `.TEXB`, with the `.CMAP` of their buttons |
| `MAP/` | the town (day, night) and shop maps (`.CGD`), their buttons (`.CMAP`), place chips and character faces (`.TEXB`) |
| `MODE/` | CG, recollection (`kaisou`) and sound modes: background, buttons and thumbnails |
| `TITLE/` | logo, warning, title screen and its menu chips |
| `UNIFORM/` | the uniform choice screen and its confirmation |

Several screens keep a picture, its button map and its chips under one name
(`MODE/CG.CGD`, `CG.CMAP`, `CG.TEXB`; also `MAP/tennai.CGD` with
`TENNAI.TEXB`, which Windows does not tell apart). `vntools ms extract -c`
then keeps the extension in the file names: `CG.cgd.png`, `CG.cmap.png`,
`CG.texb.png`.

### Sound

Every member of SOUND and VOICE is a whole Ogg Vorbis file (libVorbis I
20020717): one logical stream, pages in order with valid checksums up to the
member's last byte, beginning and end flagged. No member carries loop tags.
FFmpeg decodes all 5 422 without an error.

| Pack / folder | Files | Channels | Rate |
|---|--:|--:|--:|
| `SOUND` root (effects) | 147 / 13 | 1 / 2 | 44 100 |
| `SOUND/BGM/` | 14 | 2 | 44 100 |
| `SOUND/BGM/INTORO/` | 12 | 2 | 44 100 |
| `VOICE` | 5 228 / 8 | 1 / 2 | 44 100 |

`BGM/INTORO/` holds a file named like each track of `BGM/` but the opening
and ending themes: the opening `Sound.sdll` plays once before the track
(see "Sound" under "XML scripts").

### Opening movie (`summer_op.mpg`)

A plain MPEG-1 program stream outside the packs, played by `PLAYMOVIE`
(see "Pictures and wipes" under "XML scripts"). The `mpeg1` crate reads it
unchanged:

| Stream | Content |
|---|---|
| `0xE0` video | 640×480, 29.97 fps, 3 721 pictures (219 I, 1 045 P, 2 457 B) in 219 groups, 124.2 s, 8 Mbit/s |
| `0xC0` audio | MPEG-1 Layer II, 44 100 Hz stereo, 192 kbit/s |
| `0xBE` | padding (111 packets) |

63 107 packs, mux rate 1 039 200 bytes/s. Compared with FFmpeg 9.1
(`-idct int`): 631 071 of 1 714 636 800 picture samples (0.037 %) differ,
by at most 2, worst frame 76.4 dB; the 10 950 912 sound samples differ by
at most 7.7·10⁻⁷.

`Graphic.sdll` (`0x10004fa0`) shuts the graphics down and stops the music
first (`Engine.sdll` `0x10003620`) and brings the graphics back afterwards
(`0x10003480`), so the music does not go on. `Movie.mod` plays the file with
DirectShow and the pointer hidden (`0x100014c0`), stretched over the client
area in full screen and at its size times a whole number, centred on black,
in a window. Either mouse button and the first two actions of the keyboard
end it, once it has played for 1 000 ms (`0x10001820`).

Same profile and same IDCT rounding notes as the movie
in `codecs/mpeg1/FORMATS.md`.

### XML scripts

`SCRIPT.cmp` holds 167 `.xml` members: UTF-8 XML read by `SCRIPT.mod`
through xerces-c 2.4, not compiled. Every file has the same layout: the
declaration `<?xml version="1.0"?>`, then one element per line, LF line
ends, no indentation, no comments, a LF at the end. Empty elements are
self-closing (`<FUNCTION name="MESSAGE"/>`, `<RETURN/>`). Only `CREATE`
holds text. `&`, `<` and `>` appear only as `&amp; &lt; &gt;` in `OPERATOR`
types; text uses the character references `&#xF8F0;` (10) and `&#xF8F1;`
(356), private-use characters standing for the hero's names (see
"Messages and choices" below). `overflow_mainsystem::xml_script` reads and
writes this layout; all 167 come back byte for byte.

`vntools ms disasm` lists them (`.xml` files, or the `.xml` members of a
pack; `.scr` ones are disassembled as before), one statement per line,
nested ones indented (`XmlScript::listing`):

```text
block 昼                         <BLOCK label="昼">
  NEXTTIME = "day::自室前判定"     OPERATOR =: LOCAL by name, STR quoted
  if MOVE == 0                   IFBLOCK / IF and its condition
    PLAYBGM("14マップチョイス")     FUNCTION and its arguments
    resource 1: 0, gscript:2, "神楽さん、いないのかな？", 0, 1
    MESSAGE()
  elif (MOVE == 7) && (DATE == 817)
    call FILE_寮                   CALL through a LOCAL
  end                            end of the IFBLOCK
  jump NEXTTIME
```

`INT` values are bare, other kinds `global:clear`, `gscript:2`, `bool:TRUE`;
private-use characters in strings show as `\u{f8f1}`. The listing is for
reading; it is not parsed back.

The addresses below are for `module\SCRIPT.mod` (SHA-256 `3535d4e0…7615ee`)
and `module\Message.sdll` (`bb91bf63…c7bddcc`) of Ver1.1; Ghidra names in
`re/ghidra/SummerRadishNameFunctions.java`. `SCRIPT.mod` parses each file
(`ParseScriptFile` `0x100103c0`, into a `ScriptFile_Construct` `0x10013f00`)
with a SAX handler (`Sax_StartElement` `0x1000d690`, `Sax_EndElement`
`0x1000d3b0`) into a tree of nodes, one class per element, each with an
`Execute` method.

| Element | Attribute | Children | Count |
|---|---|---|--:|
| `SCRIPT` | | `BLOCK`s | 167 |
| `BLOCK` | `label` (2 without, the first block of `START` and `ENDING`) | statements | 775 |
| `CREATE` | `type` = `INT STR BOOL GLOBAL LOCAL GSCRIPT` | text | 80 197 |
| `OPERATOR` | `type` = `= == != < <= > >= + - && \|\| MINUS` | 1 (`MINUS`) or 2 operands | 2 552 |
| `FUNCTION` | `name` (28 names) | arguments, often none | 17 994 |
| `RESOURCE` | `no` (decimal) | `CREATE` values only | 11 724 |
| `IFBLOCK` | | 1 to 14 `IF` | 338 |
| `IF` | | condition, then at least one statement | 745 |
| `JUMP`, `CALL` | | 1 target: `STR` or `LOCAL` | 611, 199 |
| `RETURN`, `GAMESTART`, `GAMEEND` | | none | 444, 1, 1 |

`SCRIPT.mod` also knows `UNTIL`, and `BREAK` and `CONTINUE` with a `label`
attribute (loops); no shipped script uses them, and `xml_script` does not
read them. Any other element name stops the parse (「不明なブロック」).

Statements in a block are `FUNCTION`, `RESOURCE`, `OPERATOR` (`=`
assignments), `IFBLOCK`, `JUMP`, `CALL`, `RETURN`, `GAMEEND` and, once, a
lone `CREATE type="LOCAL"`.

`Sax_StartElement` builds a node for each element and hands it to the node
above (`Node_AddChild` `0x10013eb0`), which takes any kind: a statement
written straight into `SCRIPT`, between blocks, is kept among them (Summer
Radish 2 has one, see "Summer Radish 2" > "Scripts"). `xml_script` reads a
run of such statements as a `bare` block, written back without `<BLOCK>`.
Inside a `RESOURCE` only `CREATE` is allowed.

#### Values and operators

`Create_SetType` (`0x10011740`) maps `type` through a table at `0x10027298`;
`Create_Evaluate` (`0x10011790`) turns the text into a value:

| No. | Type | Value | Used |
|--:|---|---|--:|
| 0 | `NIL` | none | 0 |
| 1 | `BOOL` | the text (`TRUE`) | yes |
| 2 | `INT` | decimal integer | yes |
| 3 | `STR` | the text | yes |
| 4 | `FLOAT` | decimal number | 0 |
| 5 | `GLOBAL` | variable named by the text, kept across games (`SAVE\GLOBAL.DAT`) | yes |
| 6 | `LOCAL` | variable named by the text, saved with the game | yes |
| 7 | `GSCRIPT` | flag number `n` (decimal) of the current script file, kept across games | yes |
| 8 | `LSCRIPT` | variable number `n` of the current script file, saved with the game | 0 |

An unknown `type` leaves the number at 0 (`NIL`); `xml_script` rejects it
instead. A handler that wants an integer reads it through the value's
`Value_GetInt` (`0x1000a550`, vtable `0x100213d0` + `0x84`): an `INT` as
is, a `FLOAT` truncated, a `STR` through `_wtol` (`"1000"` is 1000); any
other value fails and the handler keeps its default. Every `GSCRIPT` sits in a `RESOURCE`, and its numbers are unique
within a file (11 927 in all, up to 1 119): they are the "already read" and
"already chosen" marks.

`Operator_SetType` (`0x10012580`) uses the table at `0x100272e0`: `=` 1,
`+` 2, `-` 3, `*` 4, `/` 5, `%` 6, `&` 7, `|` 8, `^` 9, `==` 10, `!=` 11,
`<` 12, `<=` 13, `>` 14, `>=` 15, `&&` 16, `||` 17, `MINUS` 18, `NOT` 19.
The scripts use the 12 listed in the table above.

`&`, `|` and `^` are methods of the value (vtable `0x100213d0` + `0x34`,
`+0x38`, `+0x3c`: `0x10009a40`, `0x10009be0`, `0x10009d80`; Ghidra does
not make them functions). A `NIL` operand counts as `INT` 0; an `INT` on
the left with a right side that `Value_GetInt` reads gives the bitwise
result as an `INT`, and anything else gives `NIL`. 1.1 never uses them;
Summer Radish 2 does (see its "Scripts").

#### Control flow

- A file runs from a block on (`ScriptFile_Execute` `0x100130c0`):
  `ScriptFile_FindLabel` (`0x10013070`) asks each child of `SCRIPT` for
  its label and stops at the first equal one (no label: the first child),
  then every child from there to the end of the file runs in order. A
  block that ends without `RETURN` or `JUMP` goes on into the next one;
  `RETURN` (`Return_Execute` `0x10012e60`) throws, which ends the file.
- `IFBLOCK` runs its `IF`s in order and stops at the first one that ran. An
  `IF` needs a condition and at least one statement (it stops with an error
  otherwise); it runs its statements when the condition is true. The 5 `IF`s
  with condition `INT 1` are the last of their `IFBLOCK`: the `else`.
- `JUMP` (`Jump_Execute` `0x100122f0`) and `CALL` (`Call_Execute`
  `0x10011190`) evaluate their child to a string and split it: the file is
  everything before the first `:`, the label everything after the run of
  `:` that follows. An empty file means the current one (an empty file and
  label is an error); an empty label starts at the first block.
  `LoadScriptFile` (`0x1000fe80`) upper-cases the file and opens
  `SCRIPT/<FILE>.xml`. `CALL` runs the target and comes back at `RETURN`;
  `JUMP` throws to the loop that runs blocks.

| Target form | `JUMP` | `CALL` |
|---|--:|--:|
| `::label` | 583 | 96 |
| `FILE::label` | 3 | 80 |
| `FILE` | 16 | 0 |
| `LOCAL` variable | 9 | 23 |

Every literal target names a script of the pack and, where it has one, a
label of that script; no label repeats within a file. `xml_script::Target`
splits them the same way.

- `RESOURCE` numbers count from 0 in file order and never repeat within a
  file. Parsing files the resource under its number in the script
  (`ScriptFile_AddResource` `0x10013c90`). Running one makes it the current
  resource and records the file and number (`RecordResourcePosition`
  `0x100047f0`), the position a save restarts from.
- `FUNCTION` (`Function_Execute` `0x10011ba0`) evaluates its children into an
  argument list, then looks the name up among the functions the modules
  registered (`FindScriptFunction` `0x10007fa0`). Functions read the current
  resource through the engine, not through their arguments.

#### Messages and choices

`Message.sdll` registers `MESSWINDOW`, `MESSAGE`, `SELECT` and
`ADDVOICEANIMECHAR` (`RegisterMessageFunctions` `0x1000afa0`; 1.1 never calls
the last one, Summer Radish 2 does). Each reads the current `RESOURCE` value by value
(`Resource_GetValue` `0x1000cca0`). The first value says which reader it is
for: `INT 0` message, `INT 1` choices. `xml_script::Node::resource_view`
reads both layouts.

`MESSAGE` takes no arguments (`Message_Show` `0x10004030`):

| Value | Type | Meaning |
|--:|---|---|
| 0 | `INT` | 0 |
| 1 | `GSCRIPT` | "already read" flag (skip) |
| 2 | `STR` | text; `U+F8F0 + n` becomes the variable `PlayerName0n`, n = 0 to 7 (`ExpandPlayerNames` `0x10003e20`) |
| 3 | `INT` | name plate: the row of the `NameTexture` picture (`MESSAGE.INI`) drawn over the window; negative for none; 0 is the hero, written from `PlayerName01` instead once he has been renamed (`ChangePlayerName` bit 0) (`Message_DrawNamePlate` `0x10001700`) |
| 4 | `INT` | low 12 bits: text colour set, one per speaker (font commands 9 and 31 get `n` and `2n + 1`); 3 sung lines also set `0x8000`: the voice plays but moves no mouth |
| 5 | `STR`, optional | voice file of `VOICE.cmp` (5 012 messages) |
| 6 | `STR`, optional | voice played instead when the hero has been renamed (`ChangePlayerName` bit 1) and this is not empty: a take that does not say his default name (307) |

Name plates and colours go together: plate 0 (the hero, 5 847 lines)
almost always has colour 1, plate 12 colour 3, plate 22 colour 5 (inferred
from the counts).

`SELECT` (`Fn_SELECT` `0x1000ada0`, `Select_Run` `0x10008bd0`) takes the
variable that receives the result, then one expression per choice that
enables it; its resource is `INT 1`, then a `GSCRIPT` "already chosen" flag
and the `STR` text of each choice, at most 32 choices. Choices already taken
are drawn in the second colour set. The result is the number of the choice,
from 0; the chosen flag is set. All 132 `SELECT`s have 2 to 4 choices and
as many enabling arguments (`BOOL TRUE`, or an `OPERATOR` in 12).

`MESSWINDOW` (`Fn_MESSWINDOW` `0x1000ac70`) shows the message window when its
`INT` argument is not 0, and hides it when it is 0 or missing.

`ADDVOICEANIMECHAR` (`Fn_ADDVOICEANIMECHAR` `0x1000ad20`) takes an `INT`
character [0] and adds it to a list of the window
(`MessageWindow_AddVoiceAnimeChar` `0x10007450`). When the next message
starts its voice, `Message_Show` tells `Graphic.sdll` that the speaker of
value 4 is speaking, then each character of the list too, so their mouths
move as well (neither when value 4 has `0x8000`). `Fn_MESSAGE` (`0x1000ac50`)
empties the list after the message (`0x100074b0`): it holds for one
message.

A message shows the window (`0x100038e0`) and nothing but `MESSWINDOW`, a
`SELECT` and the player hides it (`0x10002ca0`): between two messages it stays,
with the last name plate and no text, over wipes too.

- Text: from the left of `Area`, in lines `Area` width − 2 wide. `Margin` is
  the room over and under every line: with 2, lines of 28 pixels are 32 apart
  and the first starts 2 under the top of `Area`. A text that is higher than
  `Area` scrolls up while it is written; it does not wait for a click.
- Name plate: the `NameArea` picture is centred on the `NameBaseArea` one,
  which goes to `NameBasePos`; a written name is centred in its place.
- Mark (`0x10002a90`): `Button0` waits for a click, `Button1` in auto mode and
  `Button2` while skipping; the last two show while the text is written too.
  Its frame is (ms since it appeared / `ButtonNTime`) mod `ButtonNCount`.
- Buttons (`0x10002d70`): picture 0 plain, 1 under the pointer; `SKIP`, `AUTO`,
  `QUICKSAVE` and `QUICKLOAD` add 2 while the mode is on or the action is
  possible.
- Choices (`Select_Run`): a disabled one is not shown. All plates are as wide
  as the widest text + 16, plus `Left` and `Right`, centred on the screen; the
  middle piece is stretched. Plate `i` of `n` is at y = height / 2 −
  (`Height` + 8) n / 2 + 4 + (`Height` + 8) i, its text centred.
  In detail: the middle is `w` = widest text + 16 wide at x = (800 − `w`) / 2,
  `Left` just before it and `Right` just after it. `Right` is drawn
  squeezed to `Left`'s width (`FUN_1000cb00(right, [+0x73], h)`, `+0x73`
  holding `Left`'s width), and every stretch picks source columns in 16.16
  fixed-point steps from the left. A text `tw` wide starts at x =
  (800 − (`tw` + 16)) / 2 + 8 and y = plate top + (`Height` − font
  size) / 2, all halves truncated. A plate is clicked anywhere on `Left`,
  the middle and `Right`. Widths are GDI's (hinted advances).
- Drawing: the window, name plate, marks, buttons and choice plates, and
  the pieces of the game's own screens (uniforms, maps), are blended with
  a 7-bit alpha: `a7 = a × 128 / 255`, each channel `c × a7 / 128 + d ×
  (128 − a7) / 128`, both terms truncated. Fitted on screenshots of the
  original window of Summer Radish 2: 156 402 of the 156 438 window
  pixels outside the glyphs match, the other 36 being in the bottom bar.
  Not traced in the code.

The player sees these texts and one more: the scripts hold no speaker
names (the name plate is a picture), and the other `STR` constants are jump
targets, picture, sound and INI names, but for the progress texts set to
`進行状況` (`【８月　５日（火）】`...), which the save dialog writes at the
end of slot titles (see "Save and load dialog"); `text.rs` leaves them
out. It exports 11 592 messages and 335 choices from 150 of the 167
scripts. The key of each text is the number of
its `STR` among all the `STR` constants of the file, in file order (D18).
The PO files write `U+F8F0 + n` as `*n` (`*0` 10 times, `*1` 356 times),
since no text contains `*`. No text has a line break. A translated text is
escaped like the rest (`&lt;`, `&amp;`, `&#xF8F1;`), so the script still
parses (test `summer_radish_text_exports_and_applies`).

#### Pictures and wipes

`Graphic.sdll` (SHA-256 `70d8c577…232d2aa8`) registers `WIPE`, `LOADEVENT`,
`LOADBACK`, `LOADCHAR`, `LOADADDCHAR`, `ERASECHAR`, `QUAKEX`, `QUAKEY`,
`SCROLLCG`, `SCROLLBG` and `PLAYMOVIE` (`RegisterGraphicFunctions`
`0x10006d00`); 1.1's scripts never call the quake and scroll ones (Summer
Radish 2 calls `SCROLLCG`, ＬＯＳＴ−Ｍ the quakes: see its "Scripts"). A handler
reads argument `i` through the list's method `+0x1c`, an integer through
the value's `+0x84` and a string (up to 1 024 characters) through `+0x8c`;
a missing argument keeps the default below. `xml_script::SIGNATURES` lists
the parameters.

Picture names are built from a base and an optional `suffix` integer
(`Graphic_PictureSuffix` `0x10001420`, `xml_script::picture_suffix`):

- bits 12 to 14 give a digit count `n`. With `n` > 0 the low 12 bits are
  written as a decimal number of `n` digits (`時間` is 4096 to 4098 for
  morning, day and evening: `BG013_` + `0`, `1`, `2`).
- with `n` = 0 the low 12 bits `v` give the letter `A` + `v` − 1, and 0 gives
  nothing (`制服番号` = 2 + the choice: `ST_MAI1` + `B`, `C`, `D`; `EV制服` =
  24 + the choice: `X`, `Y`, `Z`).
- bit 16 appends `_H`. The globals `HAIR<name>` passed to `LOADEVENT` are
  set by `Config.sdll` (its string `HAIR%s`), so the `_h` variants of event
  pictures follow a per-character option (inferred).

Names are matched without regard to case: backgrounds are `<name>.BGD`,
event pictures `<name>.CGD`, characters `<name>.CHR` at the top of
`GRAPHIC.cmp`, added pictures `ADDCHAR/<name>.CHR` (from the members; the
loader is `0x10003070`). Every name the scripts build from constants is a
member (2 772); the 445 others depend on a choice or on `HAIR…`, and all
their possible values are members too.

| Function | Arguments | Effect |
|---|---|---|
| `LOADBACK` (`0x10005400`) | `STR` name, `INT` suffix, `INT` x, `INT` y | background; removes the event picture and every character and added picture (`Graphic_LoadBack` `0x10004f70`, `0x10004d50`) |
| `LOADEVENT` (`0x10005250`) | same | event picture; removes the background and every character and added picture (`Graphic_LoadEvent` `0x10004f40`) |
| `LOADCHAR` (`0x100055b0`) | `STR` name, `INT` suffix, `INT` slot [-1], `INT` position [-1], `INT`, `INT` | character in `slot`, replacing the one already there (`Graphic_LoadChar` `0x10004b00`) |
| `LOADADDCHAR` (`0x100057e0`) | `STR` name, `INT` suffix, `INT` slot [-1] | picture kept in a second list under `slot`, replacing the one already there (`Graphic_LoadAddChar` `0x10004c40`) |
| `ERASECHAR` (`0x10005950`) | `INT` slot [-1] | removes the character and the added picture of `slot` (`Graphic_EraseChar` `0x10003fd0`) |
| `WIPE` (`0x10005110`) | `INT` kind [0] | shows the changes made since the last wipe, then waits for the end of the transition |
| `SCROLLCG` (`0x10005fd0`) | `INT` ms, `INT` x, `INT` y | moves the event picture from where it is to (x, y) in a straight line, over `ms` scaled as for `WIPE`; a click or Enter jumps to the end; nothing unless all three are given |
| `PLAYMOVIE` (`0x10006260`) | `STR` file | plays a movie; nothing for an empty name (called once, with `summer_op.mpg`, which sits in the game folder) |

The two trailing `INT`s of `LOADBACK` and `LOADEVENT` are the picture's
position, x and y (default 0): `Picture_Set` (`0x10002f00`) keeps them at
+0xc and +0x10 of the picture's record, the fields `SCROLLCG` moves
(`Graphic_MoveEvent` `0x100012e0`, only while an event picture is shown).
1.1's scripts never give them; Summer Radish 2 gives 0, 0. The two trailing
`INT`s of `LOADCHAR` are kept with the character; what they do is not
traced. `SCROLLCG` reads the speed setting at the start, then each frame
the time since then (`t`) and the engine's top input handler
(`Graphic_PollInput` `0x100013a0`): position = start + (target − start) ·
`t` / `ms`, redrawn (`Graphic_Redraw` `0x10001280`); at `ms`, or on a click
or Enter, it puts the picture at (x, y). When the host is quitting
(`Host_IsQuitting` `0x10009800`, message 10) it stops where it is. With a
mode of `0x8000` or more it puts the picture at (x, y) without drawing.
`SCROLLBG` (`0x10006840`) moves the background the same way and reads
(slot, x, y) triples after its three arguments for characters; no script
calls it. The scripts use slots 2 to 8 and 14; `LOADADDCHAR` always uses
slot 4.

`position` (`Graphic_LayoutChars` `0x10001cc0`): a number `p` puts the
character at screen position `p`. `0x40000000 | p`
(`xml_script::POSITION_UNLESS_ALONE`) does the same unless the character is
alone on screen, where it takes position 0. A negative position keeps the
place the character had (0 for a new one), position 0 when alone. The
characters are placed in the order they were loaded; `p` from `PositionMax` up
counts as 0. When the place is taken by one with a negative position, that one
moves to the first free place; when it is taken by one placed by number, the
newcomer keeps the place they had. At the end, if there are two characters and
the one at 0 has a negative position, it moves to 1, or to 2 if 1 is taken.
The scripts use 0, 1, 2 and `0x40000001`, `0x40000002`.

`0x10003070` builds the screen in layers, a lower number in front: the
background is 19990, an event picture 19999, character `i` (in loading order)
10001 + 10 `i` and the added picture of their slot 10000 + 10 `i`. So the
first character loaded stands in front of the others. The added picture goes
with the slot, whatever sprite it holds: scripts that change 踊子's sprite to
`ST_YHK1` without a new `LOADADDCHAR` show the patch of the sprite before.

Mouths (`0x10001f20`): every 125 ms or more, while a character speaks, all
animated pictures go one step on in the pattern `2 1 2 0 1 2 1 0 2 1 2 0 1 0 1
0` (`0x10017040`, which holds two more that are never picked); parts of
characters who are not speaking stay at frame 0, and so do the others while the
voice's sample is within ±64. The step starts at 0 after a wipe and goes on
from line to line. During a wipe nothing moves.

`WIPE` kinds (`Graphic_StartWipe` `0x100035f0`). Durations are scaled by
(1000 − s) / 500, `s` being a setting that is, by its default, the wipe
speed (`CONFIG.INI` `WipeSpeed` = 500, so as listed; inferred):

| Kind | Transition | Uses |
|---|---|--:|
| 0 | none (also every kind below `0x8000` while another setting is 1000: wipes turned off, inferred) | 2 |
| 1 | cross-fade, 300 ms | 948 |
| 2 | cross-fade, 1 000 ms | 1 582 |
| 3 | white at once, then the new screen fades in, 1 000 ms | 5 |
| 4 | black at once, then the new screen fades in, 1 000 ms | 4 |
| 5 | cross-fade, 3 000 ms | 0 |
| `0x100` to `0x6ff` | mask `GRAPHIC/ALPMASK/<nnnn>.ALP`, `nnnn` = the low byte in decimal (`%04d`); from `0x400` up, 3 000 ms instead of 1 000 and the kind less `0x300`; the high byte then picks the edge's sharpness (below) | 0 |
| `0x8000` | cross-fade, 4 000 ms, whatever the speed | 8 |

A click or Enter ends a wipe (`Fn_WIPE` asks the engine's top input handler,
which is the message window's `Message_OnInput` `0x100087e0`).

A mask wipe goes through `Wipe_AlphaFade.mod`, whose methods
(`0x10001280` to `0x10001730`) Ghidra does not make functions. The high
byte 1, 2 or 3 sets the sharpness `s` to 0, 1 or 2 (`SetMode`
`0x10001320`, held between 0 and 2). `WipeBase.mod` (`0x100017c0`) gives
the elapsed time over the length, `p` from 0.0 to 1.0, with no easing;
the mask module turns it into `t = trunc((128 + (128 >> s)) * p) − 128`
(`0x10001523`). Each 4 × 4 block whose mask value is `m` (0 to 128) shows
the new picture with weight `ALPHA[(m + t) << s]` of `Wipe_ALPHA64.dll`'s
table (0 below index 0, `2i` up to 128, 256 past it). When the mask is not
in the packs, nothing moves: the new screen is shown at once. 1.1's
scripts use no mask wipe and 1.1 has no `ALPMASK` folder.

`WIPE` and `PLAYMOVIE` do nothing when the second value `SCRIPT.mod` passes
to every handler (not a script argument) is `0x8000` or more. `WIPE` also
does nothing while the engine's flag at `+0x118` is set.

That value, the mode (`GetFunctionMode` `0x100010e0` in `SCRIPT.mod`), is
0 while the script runs and `0x8000` while `SCRIPT.mod` replays its
history. The interpreter records the steps of a game in a list (results
of choices, resource positions, checkpoints that carry the `LOCAL`s
changed since the checkpoint before); host message `0x16` (`History_Load` `0x10004e70`) reads that list back
from a stream, and message `0x18` (`History_ReplayTo` `0x10004930`) goes
back to step `n`. It drops the later steps, clears the locals, applies
those of every checkpoint up to `n` in order, sets the mode to `0x8000`
and restarts the script at the last of them; each recorded step it meets is
taken from the list instead of the player (`History_StepReplay`
`0x10001050`), and the mode returns to 0 at step `n`. So a handler with mode `0x8000` rebuilds the
state it would leave without showing, playing or waiting. `Engine.sdll`
sends both messages, from `Engine_Run` (see "Save and load dialog").

#### Sound

`Sound.sdll` (SHA-256 `8a431807…ed0692f6`) registers `PLAYBGM`,
`FADEOUTBGM`, `STOPBGM`, `PLAYSE`, `STOPSE`, `WAITSE`, `PLAYVOICE`,
`STOPVOICE` and `WAITVOICE` (`RegisterSoundFunctions` `0x10004ac0`); the
scripts never call the voice ones (message voices go through `MESSAGE`).
Arguments are read as in `Graphic.sdll`.

| Function | Arguments | Effect |
|---|---|---|
| `PLAYBGM` (`0x100041f0`) | `STR` name, `INT` loop [1] | music `name`; nothing if it is already playing |
| `FADEOUTBGM` (`0x10004360`) | `STR` unless [""], `INT` speed [0] | fades the music out, unless it is `unless` |
| `STOPBGM` (`0x100044e0`) | none | stops the music at once (`Bgm_Stop` `0x10002580`) |
| `PLAYSE` (`0x100044f0`) | `STR` name, `INT` [0] | sound effect `SOUND/<name>.ogg` (`Se_SetName` `0x10002e10`, `Se_Start` `0x10002ed0`) |
| `STOPSE` (`0x10004680`) | none | stops the sound effect (`Se_Stop` `0x100031d0`) |
| `WAITSE` (`0x10004690`) | `INT` timeout [-1], `INT` flags [0] | waits for the end of the sound effect, then stops it |

Music has two channels that take turns (`+0x48` picks one, 0x38 bytes
each). `PLAYBGM` (`Bgm_Prepare` `0x10001f50`) compares `name` with the
playing track without regard to case: the same name changes nothing; another
one fades the playing track out at speed 1 and moves to the other channel.
An empty name only does that. `Bgm_Start` (`0x10002120`) opens
`SOUND/BGM/INTORO/<name>.ogg`, if there is one, ahead of
`SOUND/BGM/<name>.ogg`: the intro plays once, then the track (looped unless
`loop` is 0). The scripts call `PLAYBGM` 439 times; all names are members,
and 438 have an intro: the one without is `ENDING`'s `エンディング`, the
only call with `loop` 0.

`FADEOUTBGM` (`Bgm_FadeOutUnless` `0x100025e0`) fades over
`xml_script::BGM_FADE_MS[speed]` (1 000, 500, 2 000 ms; 3 and above count
as 0) scaled by (1000 − s) / 500, `s` a speed the host reports (as for
`WIPE`). 26 calls have no argument; one passes `03神楽のテーマ`, so the
music fades unless that track is playing.

`PLAYSE` plays one effect at a time: a new one stops the playing one
(inferred from `Se_SetName`). Its
second `INT` does not reach the player (`Se_SetName` takes it and never
reads it); it matters only when the handler's mode is `0x8000` or more (see
below). The scripts call `PLAYSE` 480 times with names only, all members of
`SOUND.cmp`.

`WAITSE` returns when the effect ends, after `timeout` ms if it is not
negative, or when one of two host checks (input, inferred) fires, unless bit
0 of `flags` is set. The scripts call it 5 times with no argument.

With mode `0x8000` or more, `PLAYBGM` sets the track up without starting
it, `FADEOUTBGM` stops the music at once, `PLAYSE` only records the name
when its second `INT` is not 0, and `WAITSE` does not wait.

#### Maps, uniforms and the job (`SummerRadish.sdll`)

`SummerRadish.sdll` (SHA-256 `1b921ea7…59576565`) is the game's own module.
Its `InitSystem` export registers `UNISELECT`, `MAPSELECT`, `AUTOSAVE`,
`TOPLADY`, `BYTEVIEW` and `TITLE` (`RegisterScriptFunction` `0x100068f0`);
the scripts never call `AUTOSAVE` (`INT`, `STR`, `STR`) or `TITLE`. The
functions read and write script variables by name, not through results.

| Function | Arguments | Effect |
|---|---|---|
| `UNISELECT` (`0x10003d00`) | none | uniform screen (`Uniform_Run` `0x100052c0`, see below); the choice `c` (0 to 2) sets `制服番号` = `c` + 2 and `EV制服` = `c` + 24, the suffixes of "Pictures and wipes" |
| `MAPSELECT` (`0x100044d0`) | `INT` map [0] | map screen; sets `移動場所` to the number of the place clicked |
| `TOPLADY` (`0x10004350`) | none | sets `FLAG020` to 4, 5, 3 or 6 when `FLAG001`, `FLAG002`, `FLAG003` or `FLAG004` is the largest, the first one on a tie (`xml_script::TOPLADY_RESULTS`) |
| `BYTEVIEW` (`0x10003ce0`) | none | when `移動場所` is a place of the shop (10 to 14), shows its picture at (216, 161) for 2 000 ms, scaled as for `WIPE`, or until a click or key (`ByteView_Show` `0x10001080`) |

Places are numbered as in `xml_script::PLACES`: 0 `寮`, 1 `夏蕪`, 2 `駅`,
3 `道路`, 4 `海`, 5 `ロビー`, 6 `瞬`, 7 `神楽`, 8 `踊子`, 9 `舞`, 10 `フロア`,
11 `レジ`, 12 `倉庫`, 13 `カフェ`, 14 `店前`. The maps (`xml_script::MAPS`,
table at `0x100154b0`, 9 words each: picture, click map, highlight
texture, area count, then pointers to per-area tables: where the highlight
goes on the screen and where it is in the texture (rectangles of 16 bytes:
left, top, right, bottom, inclusive), keyboard moves (the areas up, down, left
and right; an extra first row is for when no area is lit), place numbers and
face positions):

| Map | Picture | Places, by click-map area |
|--:|---|---|
| 0 | `MAP/MAP_HIRU.CGD` (day) | 0 to 4 |
| 1 | `MAP/MAP_YORU.CGD` (night) | 0 to 9 |
| 2 | `MAP/TENNAI.CGD` (inside the shop) | 11, 10, 12, 13, 14 |

`Map_Open` (`0x10001f30`) draws on each place the face of cell `v` − 2 of
`MAP/FACE.TEXB` (98 × 62 cells), `v` being the variable `CHAR_<place>`
(14 is cell 7); no face outside cells 0 to 7, nor on place 0 of map 1.
`Map_Run` (`0x10001510`) lights the place under the mouse (area of the
click map − 1) or the one the keys move to, and returns its number on
a click or Enter. The mouse counts as moved from 4 pixels on; a click only
takes the place that is lit. The layers are, back to front, the picture, the
highlight and the faces, the face of the first area in front of the others
(layers 1000, 100 + area and area; the lower one is in front). `DAY` calls each map once and the scripts compare `移動場所` with
every place number; `arb_taiou` calls `BYTEVIEW` 17 times. `CHAR_瞬` is
never set, so that place never shows a face. `CHAR_バイト` is not a place:
the scripts set it to 0 or to the heroine of the job shift, which `DAY`
uses to pick a scene (3 `神楽`, 4 `踊子`, 5 `舞`).

The shop pictures of `BYTEVIEW` (`xml_script::BYTE_PICTURES`) are
`BYTE/FLOOR`, `REGISTER`, `SOUKO`, `OPENCAFE` and `MISEMAE.CGD`, for places
10 to 14.

The uniform screen (`0x10004ec0`) shows `UNIFORM/UNICHOICE.CGD` with the lit
uniform of `UNICHOICE.TEXB` (cells of 362 × 548 in a row, put at (220, 52),
(20, 52) and (420, 52); tables at `0x100155ec` and `0x1001561c`) by the areas of
`UNICHOICE.CMAP`. It opens with uniform 0 lit wherever the mouse is; left and
right move by the tables at `0x10015650` and `0x10015660`. A click or Enter
cross-fades to `kakunin_a` to `_c`; another one shows the question of
`KAKUNIN.TEXB` (386 × 90 at (208, 362)) with the lit answer below it in the
texture (100 × 28 each, at (288, 413) and (414, 413); areas of `KAKUNIN.CMAP`
from (288, 413)). はい ends the screen. いいえ, a click outside both answers, the
right button and Escape cross-fade back. It speaks through the sound effect
player (method `+0x2c`, `SOUND/`): `systemmsg_0000` on opening, `0004`, `0008` or
`0012` for the uniform shown, `0016` for the question, `0020` for はい and `0024`
on going back.

Both screens come out of black (`0x10003e10`) and go back to it (`0x10003f50`,
`0x100040b0`) in 1 000 ms, as long as the cross-fades (`0x10004220`), scaled as
for `WIPE`; a click or Enter ends the fade.

`UNISELECT` and `MAPSELECT` record their result with the host (message 13,
`Host_RecordResult` `0x100069c0`). With a mode other than 0 (the value after
the argument list, see "Pictures and wipes") they show nothing and take the
recorded result back (message 14, `Host_RestoreResult` `0x10006a10`),
writing the log line `ユニフォームロードに失敗しました。` or
`マップロードに失敗しました。` when there is none: the history replay of
"Pictures and wipes" gives the player's earlier choice back. Both screens
give up with
the result −1 when host message 10 answers yes (`Host_IsQuitting`
`0x10006940`, the engine closing, inferred). `BYTEVIEW` does nothing with a
mode of `0x8000` or more; `TOPLADY` ignores the mode.

#### Waits and the quit code (`Engine.sdll`)

`Engine.sdll` (SHA-256 `6f14a3ce…5607f4c412`) registers `WAITTIME` and
`SETQUITCODE` (`RegisterEngineFunctions` `0x10001b50`,
`RegisterScriptFunction` `0x10006b70`).

| Function | Arguments | Effect |
|---|---|---|
| `WAITTIME` (`0x100019e0`) | `INT` ms [0], `INT` flags [0] | waits `ms` milliseconds (`WaitTime` `0x100038e0`) |
| `SETQUITCODE` (`0x10001ad0`) | `INT` code [0] | hands `code` to the host (message 12, `Host_SetQuitCode` `0x10006c50`) |

`WaitTime` returns when `ms` have passed, when host message 10 answers yes
(`Host_IsQuitting` `0x10006c10`), or on one of the same two host checks as
`WAITSE` (input, inferred) unless bit 0 of `flags` is set; bit `0x8000` of
`flags` reads the time with another host call (message 4 instead of 5 of
the same service; what differs is not traced). Two other checks pass a
window message to the host (0 or 1) and keep waiting. With a mode of
`0x8000` or more `WAITTIME` does nothing; `SETQUITCODE` ignores the mode.

The handler of `WAITTIME` reads the value of its first argument twice:
when a second argument is given, `flags` is `ms`, not that argument. The
scripts call it 3 times with one argument (3 000 and 5 000 ms in `START`
and `DATEVIEW`) and 7 times in `ENDING` with 26 000 or 36 000 ms and
`0x8001`, which is never read: 26 000 gives `flags` 0 (input ends the
wait) and 36 000 (`0x8CA0`) sets bit `0x8000`. `ENDING` and `REPLAY` end
with `SETQUITCODE 1`, then jump to their own `LOOP` block forever: the host
stops the script on that code (inferred).

#### The hero's name (`NameEntry.sdll`)

`NameEntry.sdll` (SHA-256 `0650077e…92e8394037`) registers `NAMEENTRY` and
`SETDEFAULTNAME` (`InitSystem` `0x10001020`). Neither reads an argument nor
the mode; each is called once, with no arguments: `NAMEENTRY` in `START`,
`SETDEFAULTNAME` at the top of `REPLAY`.

The hero's name lives in four string variables: `PlayerName00` family name
(`間`), `PlayerName01` given name (`瞬`), `PlayerName02` and `PlayerName03`
their readings (`はざま`, `しゅん`); those are the values in `SAVE\GLOBAL.DAT`
and `LOCAL0000.DAT` of an install whose name was never changed. The module
reads and writes them through the variable service of `SCRIPT.mod`, whose
host messages are a table of handlers indexed by number (`0x100270f0`,
registered by `InitModule`). Variables live in two tables, global
(`0x10028298`) and local (`0x1002829c`, cleared when the history is loaded
or replayed, `Vars_ResetLocals` `0x1000f9a0`):

| Message | Handler | Effect |
|---|---|---|
| 1 | `HostMsg01_CreateValue` `0x10008a50` | a new value (NIL) |
| 2 | `HostMsg02_SetGlobal` `0x10008ac0` | stores a global (`Var_SetGlobal` `0x1000df30`) |
| 3 | `HostMsg03_GetGlobal` `0x10008ae0` | looks a global up (`Var_GetGlobal` `0x1000df10`) |
| 4 | `HostMsg04_SetLocal` `0x10008b00` | stores a local (`Var_SetLocal` `0x1000df70`) |
| 5 | `HostMsg05_GetLocal` `0x10008b20` | looks a local up (`Var_GetLocal` `0x1000df50`) |
| `0x1B` | `HostMsg1B_SetByPrefix` `0x10008df0` | stores by a prefixed name (`Var_SetByPrefix` `0x1000e0a0`) |
| `0x1C` | `HostMsg1C_GetByPrefix` `0x10008e10` | looks a prefixed name up (`Var_GetByPrefix` `0x1000e050`) |

A prefixed name starts with `$` for a global or `@` for a local; the rest
is the variable's name. A name with another first character is not stored
and looks up as NIL. A lookup (`VarTable_Get` `0x10006d10`) answers a copy,
or a new NIL value when there is no such variable, so a missing variable
reads as 0. NameEntry uses `NameEntry_GetVariable` `0x10002180` (message 3),
`NameEntry_GetSavedVariable` `0x100022e0` (message 5),
`NameEntry_SetGlobalString` `0x100020f0` (message 2) and
`NameEntry_SetString` `0x10002250` / `NameEntry_SetInt` `0x100021c0`
(message 4); values are written through `+0x88` for a string and `+0x80`
for an integer. This matches the saves: `GLOBAL.DAT` holds `PlayerName0n`
and `ChangeName0n`, `LOCAL0000.DAT` holds `PlayerName0n` and
`ChangePlayerName`. No script reads or writes these variables.

The first values come from `Config.sdll` (SHA-256 `7ccd82f2…6423bb14`):
its `InitSystem` export runs `Config_Load` (`0x10006900`), which reads
`@INI/CONFIG.INI` and, for `n` from 0 while `[Player] PlayerNamenn` is
not empty, stores the value as both a global and a local of that name
(`Config_SetGlobalString` `0x10007720`, message 2;
`Config_SetLocalString` `0x100077f0`, message 4). Text values in
`CONFIG.INI` are written as UTF-8 bytes in hexadecimal (`PlayerName00 =
E99693` is `間`) unless they start with `@`, which keeps the rest as it is
(`Config_DecodeString` `0x10003cf0`); `[Char] CHRnnnName` uses the same
form. The same pass sets the global integer `HAIR<name>` to `0x10000` or 0
from bit 0 of `CHRnnnCgFlag` when that value has bit `0x8000`
(`Config_SetGlobalInt` `0x10007690`), the variable `FIXFLAGnnn` of the CG
mode reads; per-character settings in `SAVE\SMRADISH.INI` `[CharConfig]`
override those of `[Char]`.

- `NAMEENTRY` (`Fn_NAMEENTRY` `0x100019b0`) opens dialog resource `0x65`
  over the host window (`NameEntry_DialogProc` `0x10001110`). It fills the
  four edit boxes (`0x3E9` to `0x3EC`) with `ChangeName0n`, or
  `PlayerName0n` when that is empty, and stores the result in
  `PlayerName0n`. Button `0x3ED` puts back `PlayerName0n`. OK converts the
  text from the ANSI code page, turns `U+E000` to `U+F8FF` into `?`
  (`NameEntry_MaskPrivateUse` `0x10001080`: `U+F8F0 + n` is how messages
  name the variables) and refuses an empty box (dialog `0x67`) or one
  longer than 6 characters (dialog `0x66`). Otherwise it stores each
  name in `ChangeName0n` (message 2) and `PlayerName0n` (message 4).
  Cancel closes without storing.
- `SETDEFAULTNAME` (`Fn_SETDEFAULTNAME` `0x10001ca0`) does the same
  without the dialog: `PlayerName0n` becomes `ChangeName0n`, or stays when
  that is empty. A replay thus uses the last names typed.

Both then compare each `PlayerName0n` (message 3) with the value message 5
returns and set the integer `ChangePlayerName`: bit 0 when the family or
given name differs, bit 1 when either reading does. `Message.sdll` uses bit
0 for the name plate and bit 1 for the voice (see "Messages and choices").

#### The title menu (`EasyTitle.sdll`)

`EasyTitle.sdll` (SHA-256 `62132bf2…65d55c6907`) registers `EASYTITLE`
(`InitSystem` `0x10001220`, `Fn_EASYTITLE` `0x100010a0`).

| Function | Arguments | Effect |
|---|---|---|
| `EASYTITLE` | `STR` ini, `INT` page [0] | shows the title menu that `ini` describes from page `page`, and stores the name of the chosen button in the `LOCAL` string `RESULT` |

`START` calls it once, in block `TITLEMENU`, with `@INI/EASYTITLE.INI` and
0, then compares `RESULT` with `START`, `_CG`, `_SOUND` and `_REPLAY` and
jumps back to `TITLEMENU`. With a mode other than 0 it shows nothing and
`RESULT` becomes empty.

`EasyTitle_Load` (`0x10002ec0`) reads the INI (`INI.cmp` member, UTF-16LE
without BOM, `KEY = value` lines under `[SECTION]`, `#` comments):

- `[TOTAL]`: `TITLEMAX` pages, `TEXNAME` the picture the buttons are cut
  from (`GRAPHIC/TITLE/TITLECHIP.TEXB`).
- `[TITLEnnn]`, one per page: `BASE` background picture, `ALIGN-X` and
  `ALIGN-Y` (`CENTER` 0, `TOP` or `LEFT` 1, `DOWN` or `RIGHT` 2, `ABSOLUTE` 3,
  table at `0x10012044`) placing the buttons inside `DRAWAREA`, `CHIPMAX`
  and `CHIPnnn` = the number of a `[CHIPnnn]` section. Buttons stack
  vertically, `SIZE` pixels each.
- `[CHIPnnn]`: `NAME`, `FLAG`, `AREA` (the button in `TEXNAME`),
  `DRAWAREA`, `CLICKAREA` and `SIZE`. Rectangles are
  `x,y,width,height,0`.

The picture of the lit button is the one right of `AREA` in `TEXNAME`, as
large. In the game the column starts at `DRAWAREA`'s top plus half of what
its `SIZE`s leave free (negative with five buttons: 200 in 192), and each
button is centred in its `SIZE`.

A button is kept when `EasyTitle_ChipEnabled` (`0x100013d0`) says so:
`START`, `CONFIG` and `EXIT` always; `LOAD` when a host call answers yes
(there are saves, inferred); any other only when `FLAG` is empty or names
a variable whose integer is not 0 (looked up with message `0x1C` of the
variable service, by the whole text, so a missing one locks the button:
`$clear` is the global `clear`, set
to 1 by the endings in `lastday` and `rnro_end`). A name `PAGEn` turns
to page `n` instead of returning.

`EasyTitle_Run` (`0x100024b0`) follows the mouse and the keys and returns
the name clicked; `EasyTitle_Choose` (`0x10002420`) handles three of them
itself:

- `LOAD` opens the load screen; it returns only when a game was loaded
  (host message 10, `Host_IsQuitting` `0x10004530`), else it shows the page
  again (a load stops the script, inferred).
  The menu is hidden before the load screen opens.
- `CONFIG` opens the settings and stays.
- `EXIT` hides the menu and sets the quit code −1 (host message 12,
  `Host_SetQuitCode` `0x10004570`).

`EasyTitle_ShowPage` (`0x10002120`) brings every page in, and takes the
menu away to the scene behind it, with a cross-fade of 500 ms that a click
or Enter ends. The button under the mouse lights once the mouse has moved 4
pixels or more on either axis, so it does not take the light from the keys;
Up and Down go around the column, and start at its last and first button
when none is lit. A click counts only on the lit button.

In the game, page 0 holds `START`, `LOAD`, `CONFIG`, `PAGE01` (once
`clear`) and `EXIT`; page 1 the three `$clear` extras `_CG`, `_SOUND` and
`_REPLAY`, and `PAGE00`.

#### The extras (`EasyOmakeMode.sdll`)

`EasyOmakeMode.sdll` (SHA-256 `d9fe9c08…750c613501`) registers
`EASYSOUNDMODE`, `EASYCGMODE` and `EASYREPLAYMODE` (`InitSystem`
`0x100055b0`). Each takes the `STR` path of its INI, does nothing with a
mode other than 0, and runs its screen until the player leaves it. `START`
calls each once, for the title buttons `_SOUND`, `_CG` and `_REPLAY`.

| Function | Handler | INI |
|---|---|---|
| `EASYSOUNDMODE` | `Fn_EASYSOUNDMODE` `0x10005280` | `@INI/SOUNDMODE.INI` |
| `EASYCGMODE` | `Fn_EASYCGMODE` `0x10005390` | `@INI/CGMODE.INI` |
| `EASYREPLAYMODE` | `Fn_EASYREPLAYMODE` `0x100054a0` | `@INI/REPLAYMODE.INI` |

The places of the click map are the chips of the `## EasySelect` part,
from 0: first the slots of a page, then the buttons, whose lit picture is
their `AREA` at `POS`. A chip lights when the mouse has moved 4 pixels or
more, or by the keys (`EasySelect.sdll` `0x10002060`; from no chip, a key
goes to chip 0). Every change of screen is a cross-fade of 1000 ms
(`0x100051d0`), but turning a page is not. The right button opens the
popup menu (`0x100077d0`).

The rows of thumbnails and scenes in `TEXNAME` start at `CGSTART`, each
`CGWIDTH` × `CGHEIGHT`, in three columns: locked, plain and lit
(`0x10001220`, `0x10005850`). A slot with no entry shows `NOAREA`, and
`SELECTAREA` frames the lit slot. `PAGE0AREA` moved right by the page
(from 1) times its width is the page number at `PAGE0POS`; `PAGE1AREA` is
the number of pages in the same way. The titles of the sound mode have
four columns: plain, lit, and the same two for the track picked last.

The INIs use the layout of `EASYTITLE.INI`. All three have `[TOTAL]`
`BASENAME`, `TEXNAME` and `MAPNAME` (background, button pictures, click
map) and button numbers in the click map (`EXITNO`; `PREVPAGENO`,
`NEXTPAGENO` or `PREVNO`, `NEXTNO`, `PLAYNO`, `STOPNO`). The CG and replay
screens show `INDEXMAX` thumbnails a page; an entry stays locked until
the variable its `FLAG` names (`$name`, a global) is not 0.

- CG mode: `CGMAX` sections `[GRAPHICnnn]` of `COUNT` pictures
  (`CGModeEntry_Load` `0x100039f0`), each `CGnnn` base name, `FLAGnnn`,
  `MODEnnn` and `FIXFLAGnnn`. The viewer (`CGMode_View` `0x10002090`)
  opens `GRAPHIC/<base><suffix>.CGD`, the suffix encoded as in "Pictures
  and wipes" from each value of the `MODEnnn` list in turn (`24,25,26`:
  `X`, `Y`, `Z`), OR the integers of the variables listed in
  `FIXFLAGnnn` (`$HAIR<name>`: `_H`). A click shows the next picture;
  the keys scroll one larger than the screen by 64 pixels, and dragging
  moves it (`0x100014d0`), but every picture of the game is 800 × 600.
  Pictures not seen are passed over; the right button goes back to the
  thumbnails. The 31 entries give 87 pictures, 121 with those of the other
  hair, all in `GRAPHIC.cmp`.
- Sound mode (`SoundMode_Load` `0x10008fe0`): `SOUNDMAX` sections
  `[SOUNDnnn]` (`SoundModeEntry_Load` `0x100082d0`) with `NAME`, `AREA`
  (the title's picture in `TEXNAME`: x, y, width, height and two unused
  zeros), `LOOP` (`TRUE`, compared without regard to case, or anything
  else for once) and `FLAG`; `TITLEMAX` sections `[TITLEnnn]`
  (`SoundModeTitle_Load` `0x100075e0`) with `NO`, `POS` and `ANIME`
  (x, y; not in this game's INI), the slots of
  one page: track `i` shows on page `i / TITLEMAX` in slot `i % TITLEMAX`.
  Each entry is read inside its own `try`: an empty `NAME`, a negative
  `NO`, or a `FLAG` variable that is missing or 0 drops that entry and
  the later ones move up. Picking a track (`SoundMode_Play` `0x10007be0`)
  hands `NAME` and the loop flag to the host's music interface (the
  object behind `PLAYBGM`), so `NAME` is a track of `SOUND/BGM/` and its
  intro plays first as in "Sound"; all 14 names are members. Back and
  next go around the list; without a track yet, back is the last one and
  play does nothing. The screen
  fades the music out (`FADEOUTBGM` speed 0) when it opens and when it closes (`SoundMode_Run`
  `0x10007760`). While a track plays, `ANIMEMAX` frames of `ANIMEAREA`
  (laid side by side in `TEXNAME`) cycle every `ANIMETIMING` ms
  (`SoundMode_Animate` `0x10007ec0`), drawn at `ANIMEPOS`, or, when it is
  empty, at the playing slot's `ANIME` while its page shows. `PLAYNO`,
  `STOPNO`, `PREVNO`, `NEXTNO` and `EXITNO` are the buttons in the click
  map.
- Replay mode: `REPLAYMAX` sections `[REPLAYnnn]` with `SCRIPT` and
  `FLAG` (`ReplayEntry_Load` `0x10006270`), placed by `[INDEXnnn]`. Picking
  an unlocked one (`ReplayMode_Click` `0x10005dc0`) stores `SCRIPT` in the
  `LOCAL` string `RESULT` and asks the host to run the script `REPLAY`
  (message `0x1D` with −1 and 1). `REPLAY` hides the window, calls
  `SETDEFAULTNAME`, `CALL`s the file named by `RESULT` (`HREP_KGR1` …) and
  ends with `SETQUITCODE 1`, which returns control to the replay screen;
  a result of `0x80` or more leaves it closed (the engine quitting,
  inferred). `[TOTAL]` `BGMNAME` and `BGMLOOP` restart the music
  afterwards.

`tests/summer_radish_game_data.rs` (`summer_radish_scripts_follow_the_engine`,
`summer_radish_function_calls_fit_their_handlers`) checks all of this on the
167 scripts.

### Profiles (`*.INI`, `LocalProfile.mod`)

Every `.INI` the engine reads goes through `LocalProfile.mod`: the eight members of `INI.cmp` (`CGMODE CONFIG DEBUG
EASYTITLE GRAPHIC MESSAGE REPLAYMODE SOUNDMODE`), the root `ENGINE.INI`
and `SAVE\SMRADISH.INI`. Its host messages (table `0x1000f098`):

| Message | Handler | Effect |
|---|---|---|
| 0 | `Profile_Open` `0x10002b80` | allocates a profile (0x101C bytes) and loads a file |
| 1 | `Profile_Close` `0x10002d50` | `Profile_Save`, then frees the profile |
| 2 | `Profile_GetString` `0x10002a90` | value, or the given default |
| 3 | `Profile_GetInt` `0x10002ab0` | `_wtol` of the value, or the given default |
| 4 | `Profile_SetString` `0x10002ae0` | sets a value, marks the profile changed |
| 5 | `Profile_SetInt` `0x10002b10` | the same with `%d` |

`Profile_Load` (`0x100029e0`) opens a name starting with `@` as it is
(through `FileSystem.mod`, so `@INI/CONFIG.INI` comes from `INI.cmp`);
any other name is put after the `FileSystemSaveFolder` path, unless
`FileSystem.mod` message `0x17` answers true for it (not traced). The whole file is read,
an LF is put after it, and `Profile_Parse` (`0x10002820`) splits the
UTF-16LE text (no BOM) into lines:

- A line ends with CR LF, LF or a lone CR.
- `#` in the first column makes a comment; elsewhere it is plain text.
- `[` in the first column names a section: the name runs from the next
  character to the first `]` found from the character after that, or to
  the end of the line (`[]` names a section `]`). The line itself creates
  nothing; a section exists once a key is stored in it.
- Any other line is `key = value`. The key is everything before the first
  `=`; tabs become spaces and trailing spaces are cut, leading ones are
  kept. The value starts after the spaces and tabs that follow the `=`,
  with the same tab and trailing-space rule. Keys before the first section
  go to the section `""`.
- A line with no `=` (an empty line too) is not skipped: the key scan
  steps over the line's zeroed end and reads on into the following lines
  until it meets a `=`. No shipped or engine-written profile has one.

Sections are a vector of 0x110-byte records (name of 128 UTF-16 units,
then a vector of keys); each key is a 0x400-byte block with the key at 0
and the value at 0x200. Names are compared with `wcscmp`, so case matters.
A section named twice is the same section, a key set twice keeps its first
place and takes the last value. Asking for a key of a missing section
creates the section, empty (`Profile_FindSection` `0x100025e0`). The parse
buffers are 128 units for the key and 384 for the value, and the stored
value has room for 256: longer ones overrun.

`Profile_Save` (`0x100012d0`) runs only when a set message changed the
profile, and only when message `0x17` answers true for its path (the
test `Profile_Load` makes). It writes every section
in order as `[name]` LF, then `key=value` LF for each key, in UTF-16LE
without a BOM. Comments, spacing and CR are lost. `SAVE\SMRADISH.INI` is
such a file: `[CharConfig]` with `CHRnnnFontName`, `FontColor` (in decimal; the hex
`CONFIG.INI` `[Char]` value `00F0F0F0` is `15790320` here), `FontFlag`,
`VoiceFlag` and `CgFlag` per character (see
"The hero's name" for how `Config.sdll` uses them).

The shipped members mix CR LF (`CGMODE DEBUG EASYTITLE GRAPHIC REPLAYMODE
SOUNDMODE`) and LF (`CONFIG MESSAGE`). Values are plain text, except the
hex-encoded UTF-8 strings of `CONFIG.INI` (see "The hero's name").

#### `ENGINE.INI` (`StackWorkFile1.0`)

`FileSystem.mod` (`FileSystem_OpenWorkFile` `0x100010b0`, called with a
path under `WorkDirectory` by `0x10001270`) reads the first 0x180 bytes of
a loose file and, when they start with `StackWorkFile1.0`, reads the rest
as a wrapped file:

```text
0x000  "StackWorkFile1.0"
0x010  note, Shift-JIS, 64 bytes      「不明だけど圧縮した奴」
0x050  method, Shift-JIS, 176 bytes   「かわら単純バイト圧縮」 = compressed
0x100  u32 skip                       extra header bytes (0)
compressed (method compared on 21 bytes with 0x1000e230):
0x104+skip  u32 stream size, u32 data size, the LZ stream of the packs
otherwise:
0x104+skip  u32 (not read), u32 data size, the data
```

Any other file is read as it is. `ENGINE.INI` is 1024 bytes: a 756-byte
stream that unpacks to a 1572-byte profile (`[Window]` 800 × 600,
`[ShortCut]`, `[Debug] INI = @INI/DEBUG.INI`, `[SaveFile]` `Folder`,
`GlobalData = SAVE\GLOBAL.DAT`, `LocalData = SAVE\LOCAL%04d.DAT`,
`[PackFile]` `File000`..`File004` = `VOICE GRAPHIC SCRIPT SOUND INI`,
`[ExtendModule]` `Module000`..`Module009`, the `.sdll` modules loaded after
`Engine.sdll`).

`overflow_mainsystem::ini` (`Profile`, `WorkFile`, `read_profile`) follows
these rules, keeps every line so an unedited profile rebuilds byte for
byte, and writes the engine's form with `Profile::to_engine_bytes`;
`summer_radish_profiles_read_and_rebuild` checks the eight members,
`ENGINE.INI` and `SMRADISH.INI`.

### Saves (`SAVE\GLOBAL.DAT`, `SAVE\LOCALnnnn.DAT`)

`SCRIPT.mod` writes both into streams the host opens; `ENGINE.INI`
`[SaveFile]` names them (`GlobalData = SAVE\GLOBAL.DAT`, `LocalData =
SAVE\LOCAL%04d.DAT`). Which module picks the slot (EasySaveLoad, presumably)
is not traced. Each ends with a 4-byte mark that the loader checks first,
seeking to 4 bytes before the end, then reads from the start. Numbers are
little-endian; text is a `u16` count of UTF-16 units, then the units.

| Message | Handler | Effect |
|---|---|---|
| 0 | `HostMsg00_StartScript` `0x10008a20` | clears the locals and the history, then runs a script |
| `0x0D` | `HostMsg0D_RecordChoice` `0x10008bf0` | records a choice in the history (`History_RecordChoice` `0x100045c0`) |
| `0x10` | `HostMsg10_StepValue` `0x10008c50` | value `j` of recorded step `i` (`History_StepValue` `0x10001b70`): it reads the step's `RESOURCE` again from its script; 0 for a step before the last restart |
| `0x11` | `HostMsg11_StepCount` `0x10008c70` | number of recorded steps (`History_StepCount` `0x10001200`) |
| `0x13` | `HostMsg13_SaveGlobal` `0x10008c90` | writes `GLOBAL.DAT` (`Global_Save` `0x1000e220`) |
| `0x14` | `HostMsg14_SaveHistory` `0x10008cb0` | writes a `LOCAL` file (`History_Save` `0x10001e20`) |
| `0x15` | `HostMsg15_LoadGlobal` `0x10008cd0` | reads `GLOBAL.DAT` (`Global_Load` `0x1000f260`) |
| `0x16` | `HostMsg16_LoadHistory` `0x10008cf0` | reads a `LOCAL` file (`History_Load` `0x10004e70`) |
| `0x1D` | `HostMsg1D_RunScript` `0x10008e30` | runs a script; with a last argument of 1 it records a restart first (`History_RecordRestart` `0x10003c40`) and puts the locals and the history back at the end |

A value (`Value_Write` `0x10005e90`, `Value_Read` `0x100060e0`) is a `u16`
tag and its data:

| Tag | Data | Value |
|---|---|---|
| `0x8000` and up | none | `INT`: bits 0–13, or −0x4000 to −1 when bit 14 is set (written for −0x4000 to 0x3FFF) |
| 1 | `i32` | `INT` outside that range |
| 2 | `u16` count, UTF-16 | `STR` (read into a 4 096-unit buffer without a check) |
| 3 | `u32` | `BOOL` |
| 4 | `u32` | `FLOAT` (`f32` bits) |
| other | none | `NIL` |

Inside the engine a value's type is 1 `BOOL`, 3 `INT`, 4 `FLOAT`, `0x4002`
`STR` (bit `0x4000`: it owns its string); the saved tags are a separate
numbering. Names longer than `0xFFF` units make both loaders fail.

#### `GLOBAL.DAT`

```text
globals  { u16 len, name, value }...  u16 0xFFFF      VarTable_Write 0x10006770
tables   { u16 len, key,                                Global_Save
           { u16 flag, value }...  u16 0xFFFF }...  u16 0xFFFF   FlagTable_Write 0x10006510
"GLBL"
```

The globals are every `GLOBAL` variable, in name order (a `std::map` on
the UTF-16 units): `PlayerName0n`, `ChangeName0n`, `HAIR<name>`, `CGnnnn`
(pictures seen), `ロゴ表示`, `初回起動`. Each table holds the `GSCRIPT`
flags of one script file, the "already read" and "already chosen" marks of
"XML scripts", in flag order; a flag never set is absent. Its key is
`<file>.v%08X` (`ScriptFile_SetName` `0x100139e0`): the file name and the
version the file was loaded with, the `+6` word of its index entry (see
"Packs"): `PRORO.v02000000`, `PRORO2.v02000001`.

#### `LOCALnnnn.DAT`

A game is the list of steps the interpreter recorded (see "Pictures and
wipes" on how a load replays them). `History_Save` writes each step as a
`u16` kind and its data, then `0x8000` and `BKLG`:

| Kind | Data | Step |
|---|---|---|
| below `0x8000` | none | the `RESOURCE` with that number ran (`RecordResourcePosition` `0x100047f0`) |
| `0xFFF0` (−16) | `i32` enabled, `i32` choice | a choice (`History_RecordChoice`); `SELECT` sends the mask of enabled choices (inferred) and the choice from 0 |
| `0xFFFC` (−4) | place | back from a `CALL` (`History_RecordReturn` `0x10004340`) |
| `0xFFFD` (−3) | place | a `CALL` (`History_RecordCall` `0x100040b0`, from `Call_Execute`) |
| `0xFFFE` (−2) | place, then `{ u16 len, name, value }... u16 0xFFFF` | a file started (`History_RecordCheckpoint` `0x10003e10`, from the run loop `Script_RunLoop` `0x10010000`): the first file and each `JUMP` to a file, with the `LOCAL` variables that are new or changed since the checkpoint before (`Vars_TakeChanged` `0x100074f0` compares them with a copy) |
| `0xFFFF` (−1) | none | `GAMESTART` ran (`GameStart_Execute` `0x10011f90`), or host message `0x1D` ran a script |

A place (`History_WritePlace` `0x10001cd0`, `History_ReadPlace`
`0x10001140`) is the file name, the block label (empty for the top of the
file) and the `u32` version. The loader reads no data for the other kinds
from `0x8000`; the writer never makes them. So a file starts `FE FF`, the
kind of its first checkpoint, not a byte order mark.

The four saves of a test run decode as: `START` checkpoint, choice `0, 0`
(`START` has a `UNISELECT` but no `SELECT`), restart (its `GAMESTART`), `PRORO` checkpoint
with ten locals (`PlayerName0n`, `ChangePlayerName`, `RESULT`, `制服番号`,
`EV制服`, `時間`, `進行状況`), resources 0 to 44, and in the save after the
first choice, choice `3, 1` and resources 82 and 83. The locals of a
longer game are spread over its checkpoints: `LocalData::last_checkpoint`
puts them together.

`overflow_mainsystem::xml_save` (`GlobalData`, `LocalData`, `Record`,
`Value`) reads and writes both; `vntools ms save` shows them, and
`summer_radish_saves_parse_and_rebuild` rebuilds every file of `SAVE\` byte
for byte and checks flags against the scripts' `GSCRIPT` numbers.

#### Save and load dialog (`SummerRadish.sdll`)

`ENGINE.INI` `[ExtendModule]` loads ten modules (Graphic, Message, Sound,
Config, PopupMenu, NameEntry, SummerRadish, EasySelect, EasyTitle,
EasyOmakeMode). `EasySaveLoad.sdll` and `EasyConfig.sdll` sit in `module\`
but are never loaded, and `[SaveFile]` has no `INI` key, so the
`EasySaveLoadINI` variable that `Engine.sdll` publishes
(`Engine_ReadSaveFileKeys` `0x10003320`) stays empty.

`Engine.sdll` owns the save service (host service 2, `SaveService_Instance`
`0x10003dc0`, vtable `0x100114bc`) and leaves the screens to a menu object
a module registers with `SaveService_SetMenu` (slot 0). Of its methods:

| Offset | Method | Does |
|---|---|---|
| `+0x04` | `SaveService_Save` `0x10003b40` | writes `GLOBAL.DAT`, then `LOCAL%04d.DAT` for a slot ≥ 0 |
| `+0x08` | `SaveService_Load` `0x10003c00` | keeps the slot and sets quit code `0x40` (`Engine_RequestLoad` `0x100036a0`); `Engine_Run` (`0x100036d0`) restarts the script from that save |
| `+0x0C` / `+0x10` | `SaveService_CanSave` / `CanLoad` | in a game and the menu says yes (menu `+0x08` / `+0x04`) |
| `+0x14` / `+0x18` | `SaveService_OpenSave` / `OpenLoad` | menu `Open(1)` / `Open(0)` |
| `+0x1C` | `SaveService_QuickSave` `0x10003cf0` | sends the main window the engine's registered message with `wParam` 4 (`Engine_SendServiceMsg` `0x10004fe0`); its handler (`Engine_ServiceMsgProc` `0x10005c80`) calls `SaveService_DoQuickSave` (`0x10003b20`), menu `+0x0C` |
| `+0x20` | `SaveService_HasSaves` | menu `+0x04` (the title's `LOAD` button) |
| `+0x2C` | `SaveService_QuickLoad` `0x10003d90` | loads the menu's quick slot when menu `+0x10` says so |

`Engine_Run` (`0x100036d0`) runs the game as a loop over quit codes. Each
pass sets the globals `初回起動` and `ロゴ表示` (both 0 on the first pass, both
−1 on the others, but for `ロゴ表示` after quit code 1), runs a script, then calls
`SaveService_Save(−1)`, which writes only `GLOBAL.DAT`. The first pass and
quit code `0x80` (タイトルに戻る) run the `START` script from nothing (host message 0,
`Host_RunScript` `0x10006e90`). Quit code 1 (the end of the
credits or of a replay scene) runs `START` again with `ロゴ表示` set to the
local `次回ロゴ`, which the endings set to 0 to 7 to pick the voice of the logo. Quit code `0x40` replays
from the value `Engine_RequestLoad` (`0x100036a0`) stored:

- **−1** comes from `SaveService_Load` and `QuickLoad`, which first put the
  slot at `+0x0C`. `SaveService_LocalReadable` (`0x10003a60`) opens
  `LOCAL%04d.DAT` and hands it to `SCRIPT.mod` (message `0x16`,
  `History_Load`). If that works, the engine asks for the number of
  recorded steps (message `0x11`, `Host_HistoryStepCount` `0x10006c90`)
  and replays to the last one (message `0x18`, `Host_ReplayTo`
  `0x10006e10`). If the file is missing or does not read, no script runs:
  the quit code stays −1 and the loop ends, so the game closes.
- **A step `n` ≥ 0** comes from the host's `+0x4C` method
  (`Host_RequestReplay` `0x10002c40`). The history in memory is replayed
  to step `n` directly, with no file read.

Any other quit code ends the loop and the game. Examples are `0x81`
(ゲームを終了する) and −1 (`EXIT`).

`SummerRadish.sdll` registers the menu (`SaveMenu_Instance` `0x10002950`,
vtable `0x100125ec`):

| Offset | Method | Does |
|---|---|---|
| `+0x00` | `SaveMenu_Open` `0x10003c70` | lists the slots and opens dialog 101 (mode 0 load, else save) |
| `+0x04` | `SaveMenu_HasSaves` `0x100026c0` | some `Title%03d` of slot 100 or 0..49 is not empty |
| `+0x08` | `SaveMenu_CanSave` | always 1 |
| `+0x0C` | `SaveMenu_QuickSave` `0x100027d0` | saves slot 100 with the end `【クイックセーブ】` and no comment |
| `+0x10` | `SaveMenu_HasQuickLoad` | always 0: quick load is off |
| `+0x14` | `SaveMenu_QuickSlot` | 100 |

Dialog 101 (`SaveMenu_DialogProc` `0x100029a0`) is a plain Windows dialog:
a list box (`0x3E9`, MS ゴシック 14), a comment box (`0x3EB`), OK and
Cancel. Load mode: caption `ＤＡＴＡＬＯＡＤ`, button `読み込み`, the list
starts with the quick save, OK only on a used slot, the comment read-only.
Save mode: caption `ＤＡＴＡＳＡＶＥ`, button `保存`, the comment editable,
and a used slot asks dialog 102 (`上書きします。よろしいですか？`) first.
`SaveMenu_ListSlots` (`0x10003530`) builds one line per slot 0..49: the
`Title%03d` text, `《情報不明》` when the file exists without a title,
`----------[ データなし ]----------` when it does not
(`----------[ QUICK-SAVE ]----------` / `《情報不明のクイックセーブ》` for
slot 100). Slot `n` is `LOCAL%04d.DAT`; its title and comment are
`Title%03d` and `Comment%03d` in `[SaveData]` of the profile
(`CFGProfileName`, `SMRADISH.INI`).

`SaveMenu_Save` (`0x10002810`) reads the local `進行状況` (set by the
scripts to `プロローグ`, `【８月　５日（火）】`…; `【状況データなし】` when
empty) and `SaveMenu_WriteTitle` (`0x10002420`) calls `SaveService_Save`,
then stores the title `%4d年%2d月%2d日(%s) %2d時%2d分　%s` (local time,
weekday 日..土, numbers padded with spaces) and the comment. `AUTOSAVE n`
(`SaveMenu_AutoSave` `0x10002680`) would save slot 50 + `n` for `n` in
0..9, but no script calls it.

`overflow_mainsystem::xml_save::slots` holds these numbers and
`slots::title`; `summer_radish_save_dialog_titles_match_the_saves` checks
that every title in `SMRADISH.INI` has its `LOCAL` file and ends with that
file's `進行状況`.

#### Popup menu (`PopupMenu.sdll`)

A right click opens a Windows menu (`Popup_ShowGameMenu` `0x10001640`);
`Popup_Open` (`0x10002120`) loads menu 200 (shortcuts with Ctrl) when the
`SYSShortCut` variable (`ENGINE.INI` `[ShortCut] Use`, here `AC`) holds a
`C`, else menu 201 (Alt). Each has four popups:

| Popup | Items |
|---|---|
| `POPUP0` (title) | ゲームに戻る, 環境設定, タイトルに戻る, ゲームを終了する |
| `POPUP` (game) | ゲームに戻る, LOAD (L), SAVE (S), 一つ前の選択肢に戻る, 環境設定 (C), スキップ (N), 自動送り (A), メッセージ履歴 (B), グラフィックのみ表示 (G), タイトルに戻る, ゲームを終了する (Q) |
| `BACKLOG` | 履歴に戻る, ゲームに戻る (B), 音声再生 (P), ここから再開 |
| `REPLAY` | 回想に戻る, the game items without LOAD/SAVE/back, 回想メニューに戻る (`0x9C48`) |

`Popup_GameCommand` (`0x100019a0`): `0xC9` LOAD and `0xCA` SAVE open the
save service's dialogs when `CanLoad` / `CanSave` allow; `0xCB` asks
through a host call (`+0x48` with `0x80`; 6 = yes) and then goes back to
the previous choice (below); `0xD2` (title) and `0xD3` (quit) use the
same host call with 1 and 0. That call is `Host_Confirm` (`Engine.sdll`
`0x10002be0`). It passes the kind to a handler that a module registers
through host `+0x44`. With no handler it answers 7 (no). After a yes (6),
kind 0 sets quit code `0x81` and kind 1 sets `0x80`; for any other kind it
only returns the answer. `Popup_GameKey`
(`0x10001890`) maps the letters to the same commands.

Modules find each other through host service `0x80`, a registry of five
objects. Each object has a setter and a getter. `Message.sdll`
(`Message_RegisterServices` `0x10001480`) registers its message window
object (vtable `0x100183e8`) through `+0x0C`, and the getter for it is
`+0x10`. The voice player is behind getter `+0x18`, and the message
settings (skip, auto) are behind `+0x20`. `PopupMenu.sdll` looks up the
same objects, so `0xCB` calls the message window's `+0x20` with 1, which is
`Message_BackToChoice` (`0x10001b20`):

- It asks `SCRIPT.mod` for the number of recorded steps (message `0x11`)
  and reads value 0 of each step (message `0x10`) from the last one back.
  A step is a `RESOURCE` that ran (`RecordResourcePosition`), so value 0 is
  0 for a message and 1 for choices. `GAMESTART`, or a script run through message `0x1D`,
  adds a step of its own (`History_RecordRestart`) whose only value is
  `INT −1`. When the last step itself has value 1, the
  search starts one step earlier, so right after a choice it goes back to
  the choice before that one (inferred).
- It stops at the first step whose value is 1 (a choice) and calls host
  `+0x4C` (`Host_RequestReplay`) with that index. The replay then stops
  at the choice, and the player picks again.
- If it meets −1 first (the start of the current script run), or there
  are no steps left, it does nothing and returns false.

Called with 0, it only reports whether such a step exists. That is how the
popup greys out 一つ前の選択肢に戻る.

The message window also has a `QUICKSAVE` button (`MESSAGE.INI` `Menu06`).
`Message_ButtonCode` (`0x10001050`) turns button names into codes:

| Name | Code |
|---|---|
| `SKIP` | `0x8010` |
| `AUTO` | `0x8011` |
| `BACKLOG` | `0x12` |
| `SYSTEM` | `0x13` |
| `CLOSE` | `0x14` |
| `CONFIG` | `0x17` |
| `QUICKSAVE` | `0x8015` |
| `QUICKLOAD` | `0x8016` |
| anything else | 0 |

A click goes to the window's input handler (`Message_OnInput`
`0x100087e0`, which the host calls each frame). For `0x8015` the handler
does the following:

1. Shows the `QSaveArea` picture at `QSavePos` (`MESSAGE.INI`), when there
   is one.
2. Calls `SaveService_QuickSave` (service 2, `+0x1C`), which saves slot 100.
3. Waits 500 ms.
4. Hides the picture again.

`0x8016` calls `SaveService_QuickLoad` (`+0x2C`), which does nothing here
because the save menu turns quick load off.

#### Settings (`Config.sdll`) and key selection (`EasySelect.sdll`)

`CONFIG` (title menu and popup menu, both through host calls, so the
path is inferred) opens the property sheet `環境設定` of `Config.sdll`
(`PropertySheetA`). `CONFIG.INI` `[System] View` lists its pages by letter,
in order: `B` 基本 (dialog 9: message, auto and skip speeds, wipe speed),
`S` サウンド (115: voice, BGM and effect volumes and mutes), `F` フォント
(117: per-character font, bold, colour), `V` ボイス (119: voice per
character), `H` ヘア (118), `v` 画面 (120: full screen or window), `s`
可変速再生機能 (116: voice speed), `I` 情報 (121; the text is likely `[System] Info`). The game
has `BSFVHvsI`, all eight. The values go to the profile's `CFGMess`,
`CFGWipe`, `CFGSound`, `CFGSpeech`, `CFGGraphic` and `CharConfig`
sections (see "Profiles").

`EasySelect.sdll` registers `EASYSELECT` (ini `STR`, flag `INT`; result
in the `LOCAL` `RESULT`, recorded for replay), which no script calls, and
host service `0x8000`, which `EasyOmakeMode.sdll` takes for keyboard
movement in its screens: the `## EasySelect` part of `CGMODE.INI`,
`SOUNDMODE.INI` and `REPLAYMODE.INI` (`[CHIPS]` `CHIPMAX`, `LAYERPOS`;
`[CHIPnnn]` `KEYUP`/`KEYDOWN`/`KEYLEFT`/`KEYRIGHT` = the chip each arrow
moves to, optional `AREA`/`POS`).

### Asset census

The game test `summer_radish_asset_census` sets every name the scripts and
the INIs ask for against the members of the packs (names compared in
upper case):

- Scripts: the pictures of `LOADBACK`, `LOADEVENT`, `LOADCHAR` and
  `LOADADDCHAR` (with a suffix the scripts compute, any member of that
  base name), the tracks and effects of `PLAYBGM`, `FADEOUTBGM` and
  `PLAYSE` with the intros of those tracks, and the voices of `MESSAGE`
  (5 319 takes: 5 012 voices and 307 renamed takes).
- `SummerRadish.sdll`: the map, job and uniform pictures it names in code
  (see "Maps, uniforms and the job").
- INIs: the 18 `GRAPHIC/` paths of their values; the 121 pictures of the CG
  mode; the 14 sound mode tracks and the replay mode's `BGMNAME` in
  `SOUND/BGM/`; the 19 replay scripts in `SCRIPT.cmp`.

Everything is a member except 93 voices of six scripts: `natuhi` 33,
`natuhi2` 38, `jishitsu2` 15, `lastday2` 5, `morning2` 1 and `yhk_evt5` 1
(for example `JISHITSU2_0392`, `NATUHI_1288`). `VOICE.cmp` is the only
place voices come from, so those lines have no voice in this install.
`Message_Show` (`0x10004030`) hands the name to the voice player without
looking for the file. The player is the `Sound.sdll` object (vtable
`0x100101d0`), which registers itself in service `0x80` through `+0x14`
(`Sound_RegisterServices` `0x10003570`):

1. `Voice_SetName` (`+0x0C`, `0x10002880`) stops the voice that is
   playing and keeps the new name.
2. `Voice_Start` (`+0x10`, `0x10002960`) opens `VOICE/<name>.ogg` through
   `FileSystem.mod` (message 1). When the file is missing, the open
   returns 0 and `Voice_Start` returns 0. It shows no error and leaves the
   playing flag clear.
3. `Voice_IsPlaying` (`+0x18`) then answers 0, so auto mode waits only
   its text delay, as on a line with no voice.

A missing voice is therefore silent and stops the voice of the line
before. A player should do the same.

Members nothing names:

- `GRAPHIC.cmp` (21): `BG001_1`, `BG001_2` and `BG008_0` to `_2` (`.BGD`),
  `EV_KG4d` and `EV_KG4d_H` (`.CGD`; the CG mode stops at `EV_KG4c`), the
  `b` to `d` sprites of `ST_WKB1`, `2`, `3` and `5` (`.CHR`), `人物相関図.CGD`
  and `茶.BGD`.
- `SOUND.cmp` (17): `001B`, `0100`, `60`, `169` to `173`, `LOGO_0016`,
  `LOGO_0020` and `SYSTEMMSG_0000` to `_0024` in steps of 4 (the scripts do
  not name these seven, but the uniform screen plays them).
- `VOICE.cmp` (92): 25 `WARNING_`, 7 `SYSTEMMSG_` and 9 `LOGO_` takes
  (the logo calls the scripts make are `PLAYSE`s of `SOUND.cmp`), and 51
  scene takes (16 `JISHUTSU2_`, 12 `PRORO2_`, 10 `LASTDAY_`, 7 `MORNING_`,
  2 `TOMARU_` and one each of `JISHITSU_`, `NATUHI_`, `RINARIO_` and
  `YOHKO3_`).

## Summer Radish 2

サマーラディッシュ２ (Overflow, 2004) runs the same MainSystem generation
as Summer Radish Vacation!! Ver1.1: every module the two share is
byte-identical (`FileSystem.mod`, `SCRIPT.mod`, `Message`, `Graphic`,
`Sound`, `Engine`, `NameEntry`, `EasyTitle`, `EasyOmakeMode`, `Config`,
`PopupMenu`, `EasySaveLoad`, `EasyConfig`, `GObj_*`, xerces), so the
addresses above hold for them.
`MainSystem.dll` and the exe differ.

### Install layout

```text
SummerRadish2.exe  loader (sha256 ed8c8a66…)
MainSystem.dll     engine core (sha256 0cb05887…)
SRadish2.conf      Shift-JIS key = value file, in place of PROPERTY.CNF:
                   ApplicationName = SummerRadish2, PackFolder = PACK\,
                   CurrentPackFolder = DISC1\PACK\, the same INI-* lines
ENGINE.INI         plain UTF-16 profile with `##` comments (1.1's is a work file)
opening.mpg        opening movie, MPEG-1 program stream
module\            the 1.1 modules, with SummerRadish2.sdll (in place of
                   SummerRadish.sdll), SystemVoice.sdll and WallPaper.sdll
PACK\*.cmp         data packs and patch packs
SAVE\              GLOBAL.DAT, LOCALnnnn.DAT, SummerRadish2.INI
```

The loader (`Loader_RunMainSystem` `0x401000`) calls `MainSystem` with a
block that `MainSystem.dll` reads (`MainSystem` `0x100014a0`,
`MainSystem_CreateWindow` `0x100010e0`):

| Offset | Value | Use |
|--------|-------|-----|
| +0x00 | instance | resources come from the exe |
| +0x04 | `"Summer Radish 2"` | window title |
| +0x08 | 105 | bitmap whose `BITMAPINFOHEADER` width and height size the window |
| +0x0C | 106 | icon |
| +0x10 | 107 | small icon |
| +0x14 | 110 | `"Binary"` resource: the 16-byte pack key, copied to `DAT_1000fd00` |
| +0x18 | `"module"` | module folder (`FUN_100019d0`, then `SetCurrentDirectoryA`) |
| +0x1C | 1 | ask for the disc (`CurrentDiscNo`) |
| +0x20 | 0 | passed to the disc check |
| +0x24 | `"SRadish2.conf"` | property file |

After the first module is loaded and the property file read,
`FileSystem_SetPackKey` (`0x100031d0`) sends the key to `FileSystem.mod` as
module message `0x19`, as 妹でいこう！'s `MainSystem.exe` does, before the
other modules load.

### Packs

Same `.CMP` layout and LZ, **another key**:
`6c 14 f2 03 e3 62 32 ac 03 04 ac f2 d3 84 f8 ca`, `BINARY` resource 110 of
`SummerRadish2.exe` (file offset `0x181a0`; see the table above). `Pack` tries every known key
on the footer (`pack::KEYS`) and keeps the one that gives `"PACK"`;
`pack::write` takes the key. Every pack carries the same `0x6400`-byte
stub. Checked on all 7 823 members (`tests/summer_radish2_game_data.rs`):
every member reads, every LZ stream ends at its member's end, every
unpacked index rebuilds byte for byte.

| Pack          | Members | Contents |
|---------------|--------:|----------|
| `GRAPHIC.cmp` |     586 | 39 `.BGD` and 236 `.CGD` (stored), 253 `.CHR`, 29 `ALPMASK/*.ALP`, 11 `.CMAP`, 18 `.TEXB` |
| `INI.cmp`     |      10 | `.INI` |
| `SCRIPT.cmp`  |      65 | `.XML` scripts |
| `SOUND.cmp`   |     144 | `.ogg` (stored) under `BGM/`, `BGM/INTORO/`, `SE/`, `SE/SELMAP/`, `SE/SELUNI/` |
| `VOICE.cmp`   |    6955 | `.ogg` (stored) in 39 folders, and `S2_RIKA/*.wav` (1) |

Unlike 1.1, `.BGD` and `.CGD` are stored and `.CHR` compressed; `.CMAP`
and `.TEXB` come both ways. `.ALP` is new.

### Patch packs

Four patch packs ship (dated 2004-08-10/12). `GRAPHIC000.cmp` (2 members),
`INI000.cmp` (4), `SCRIPT000.cmp` (53) and `VOICE000.cmp` (4) are searched
before their main packs, so what the game opens is:

| Group     | Names | From the patch | Differ from the main pack | Only in the patch |
|-----------|------:|---------------:|--------------------------:|-------------------|
| `GRAPHIC` |   586 |              2 |                         2 | |
| `INI`     |    10 |              2 |                         2 | |
| `SCRIPT`  |    65 |             53 |                        44 | |
| `SOUND`   |   144 |              0 |                         0 | |
| `VOICE`   |  6957 |              4 |                         2 | `S2_TOMA3/1478.ogg`, `WaveOgg.rb` |

The `+6` word is 0 in the main packs and 1 in every member of
`SCRIPT000.cmp`, the new version a save records. `INI000.cmp` holds
`CGMODE.INI` and `CONFIG.INI` twice: first with `+6` word 0, then with 1.
Opened by name, the engine takes the first, whose `CONFIG.INI` reads
`Version 1.0  update 1` and changes a font colour; the second copy differs
from it only in reading `Version 1.0`.

### Pictures

Every GRAPHIC member, and both of `GRAPHIC000.cmp`, decodes with the
妹でいこう！ decoders and passes the same checks as 1.1's
(`tests/summer_radish2_game_data.rs`):

| | Summer Radish Vacation!! | Summer Radish 2 |
|---|---|---|
| `.BGD` / `.CGD` / `.CHR` | 45 / 175 / 136 | 39 / 236 / 253 |
| `.CGD` without an animation block | none | none |
| animated parts | 234 (116 in events, 118 in sprites), characters 2-8 and 14 | 311 (184 in events, 127 in sprites), characters 1-4 |
| mouths | 3 frames | 3 frames |
| sprite parts outside the sprite | none | none |
| `.CMAP` / `.TEXB` | 10 / 13 | 11 / 18 |
| `.ALP` | none | 29 (`ALPMASK/`) |
| picture sizes | 800x600, the 5 `BYTE/` scenes 368x278 | 800x600, `EV10.CGD` 1200x600 |

New in Summer Radish 2:

- `ALPMASK/0001`…`0030.ALP` are byte for byte the 29 wipe masks of
  妹でいこう！ (200x150). The module that uses them, `Wipe_AlphaFade.mod`
  (sha256 f511a405…), is 1.1's, not 妹でいこう！'s (ab3efa12…); 1.1 ships it
  without masks.
- `EV10.CGD` is a 1200x600 panorama (used in `S2_RINN.XML`).
- `KANJYO/h_<who>01`…`10.CHR` (`rid`, `rik`, `rin`, `say`) are the affection
  meter of each heroine: 1 to 10 hearts of 46x40, one pixel apart, so
  `h_<who>NN` is 46 by `41 * NN - 1` (`kanjyou.XML`). `KANJYO/hart.TEXB`
  is the single heart.
- 21 sprites `ST_<who>0<pose>s.CHR` (`mar`, `ran`, `szu`, …) are
  super-deformed busts, 800x600 (or 720x398 and 723x600) with the drawing
  in the middle.
- `GRAPHIC000.cmp` replaces `MODE/REPLAY.TEXB` (540x2143) and
  `UNIFORM/KAKUNIN.CMAP` (387x92) with pictures of the same size.

### Sound

Every `.ogg` of SOUND, VOICE and VOICE000 is a whole Ogg Vorbis file
(libVorbis I 20030909, a year newer than 1.1's encoder) with the same checks as 1.1 (one logical stream, pages in order with valid
checksums up to the member's last byte, beginning and end flagged), all
44 100 Hz. FFmpeg decodes all 7 101 without an error.

| Pack / folder | Files | Channels |
|---|--:|--:|
| `SOUND/BGM/` | 20 | 2 |
| `SOUND/BGM/INTORO/` | 16 | 2 |
| `SOUND/SE/` | 15 / 76 | 1 / 2 |
| `SOUND/SE/SELMAP/`, `SE/SELUNI/` | 9, 8 | 1 |
| `VOICE` (39 folders) | 6 954 | 1 |
| `VOICE000` | 3 | 1 |

Two members are not sound, and the game never opens them, since
`Voice_Start` asks for `VOICE/<name>.ogg`:

- `VOICE000/WaveOgg.rb`: the studio's Ruby script (Shift-JIS) that ran
  `oggenc -b 64` on the `.wav` of each voice folder and deleted them.
- `VOICE/S2_RIKA/264.wav`: one WAV it left behind, 16-bit mono PCM at
  44 100 Hz with an editor's chunks (`bext`, `minf`, `elmo`, `regn`,
  `ovwf`, `umid`); it holds as many samples (66 653) as `S2_RIKA/264.ogg`.

### Opening movie (`opening.mpg`)

A plain MPEG-1 program stream outside the packs, played once by
`PLAYMOVIE` in `S2_000.XML` (both copies), after message 950 of the
prologue. The `mpeg1` crate reads it unchanged:

| Stream | Content |
|---|---|
| `0xE0` video | 640×480, 30 fps, 2 880 pictures (185 I, 900 P, 1 795 B) in 185 groups, 96.0 s |
| `0xC0` audio | MPEG-1 Layer II, 44 100 Hz stereo, 192 kbit/s |
| `0xBE` | padding (3 packets) |

35 916 packs, mux rate 755 000 bytes/s. Compared with FFmpeg 8.1.2
(`-idct int`): 729 381 of 1 327 104 000 picture samples (0.055 %) differ,
by at most 2, worst frame 76.7 dB; the 8 467 200 sound samples differ by
at most 7.2·10⁻⁷.

`Graphic.sdll`, `Movie.mod` and `GObj_Movie.mod` are the same files as
1.1's, so playback is as described for `summer_op.mpg` (music stopped
first, DirectShow, pointer hidden, skippable after 1 000 ms).

### Scripts

The 65 scripts of `SCRIPT.cmp` and the 53 of `SCRIPT000.cmp` are XML
scripts as in 1.1 (UTF-8, the same layout) and all come back byte for byte
from `xml_script`. The patch pack's copy of a script is the one that runs;
the 65 that run (12 from `SCRIPT.cmp`, 53 from `SCRIPT000.cmp`) hold
10 574 messages (10 570 voiced, none with a second voice for a renamed
hero), 34 choices, 385 literal `JUMP`/`CALL` targets (6 without a label)
and 101 through a variable; every literal target names a script and a
label of the set. Four things 1.1 never wrote:

- `&apos;` in text (two French lines of `S2_R00`) and an empty `CREATE`
  written open and closed (`<CREATE type="STR"></CREATE>`, `S2_SAYU`);
  `xml_script` writes both that way.
- In `arbeit.XML` (both copies), the assignment `FLAG310 = 1` sits in
  `SCRIPT` between the blocks `0801朝` and `0801昼`. `SCRIPT.mod` keeps it
  (see "XML scripts"), but it never runs: the block before it ends with
  `RETURN`, and a `JUMP` to `0801昼` starts after it.
- The operator `&`, in `START.XML`: `global:baseOMAKE` is set to −1 and then
  anded with every `global:repNNN` and `global:repENNN` flag, so it stays
  non-zero only when every replay flag is set (see "Values and operators").
- Calls 1.1 never makes, of functions of the shared modules:
  `ADDVOICEANIMECHAR` 1, 3, 4 before the toast of `S2_002` (`かんぱーい！`,
  speaker 8), and `SCROLLCG` in `S2_RINN`: `EV10` (1200 x 600) is loaded
  at (0, 0), then `SCROLLCG 2000, -400, 0` shows its right part and
  `SCROLLCG 2000, 0, 0` goes back.

Two slips the handlers let pass: 8 `WAITTIME` calls give the time as a
`STR` (`"1000"`, `"2000"`, `"3000"`), which `Value_GetInt` reads with
`_wtol`, and one `WIPE` gives a second `INT` that `Fn_WIPE` never reads.

| Function | Calls | | Function | Calls |
|---|--:|---|---|--:|
| `MESSAGE` | 10 574 | | `WAITTIME` | 24 |
| `WIPE` | 3 364 | | `PLAYMOVIE` | 1 |
| `LOADCHAR` | 2 706 | | `ADDVOICEANIMECHAR` | 3 |
| `LOADBACK` | 911 | | `SCROLLCG` | 2 |
| `PLAYSE` | 816 | | `MAPSELECT` | 4 |
| `PLAYBGM` | 360 | | `UNISELECT` | 1 |
| `ERASECHAR` | 320 | | `MESSWINDOW`, `SETQUITCODE` | 2, 2 |
| `LOADEVENT` | 192 | | `STOPSE`, `STOPBGM` | 6, 9 |
| `FADEOUTBGM` | 35 | | `WAITSE` | 1 |
| `SELECT` | 34 | | `EASYTITLE`, `EASY…MODE` (3) | 1 each |

`MAPSELECT` and `UNISELECT` are now `SummerRadish2.sdll`'s (see "The
game's own module" below); `SystemVoice.sdll` and `WallPaper.sdll` register
no script function (they are not even loaded; see below). Picture suffixes
come mostly from `制服番号` (1 258 calls), which no script sets to a
constant: `UNISELECT` sets it to 24 to 26, and every picture that gives is a
member. 47 events take `EV制服` + `HAIR<heroine>` (`HAIRさゆら`,
`HAIRりでる`, `HAIRりん`). `Config.sdll` (1.1's) sets those globals to
`0x10000` (the `_h` picture) or 0 from `CHRnnnCgFlag`, which is 32769 for
りでる, さゆら and りん in every copy of `CONFIG.INI` and in
`SAVE\SummerRadish2.INI` `[CharConfig]` (see "The hero's name"
under 1.1); both pictures of each are members. Every picture named from
constants or those variables is a member (6 954 in all); the affection
meter of `kanjyou.XML` loads `KANJYO/h_{rid,say,rik,rin}` with the
affection (`FLAG001`… clamped to 0 to 10) + `0x2000` when above 0, so
`01` to `10`, all members. Every sound is a member but `SE/111`, which 8
scripts play (`REP001`, `REP007`, `REP012`, `REP013`, `S2_KUU2`,
`S2_RINN`, `S2_SAYU`, `S2_TOMA3`); `SOUND.cmp` has `SE/110` and `SE/112`
only. What `Sound.sdll` does with a missing name is not traced.

### Text

As in 1.1, `text.rs` exports the messages and choices of the scripts that
run (`PackGroup`, `SCRIPT000.cmp` first): 10 574 messages and 92 choices
from 56 scripts, 45 of them from the patch pack. No text holds a name
placeholder. `vntools ms text export` and `check` given `SCRIPT.cmp` read
the patch packs beside it the same way (a patch pack given by name is read
alone); test `summer_radish2_text_exports_and_applies`.

11 of the 92 choices are the names of locals (`@MISEMAE`, `@EKIMAE`...),
in the two `SELECT`s of `selmap.XML`, a menu of places built from the
`CHAR_` variables (`駅前　さゆら`). No script calls `selmap`: `MAPSELECT`
picks the place instead. They are exported as they are. The 14 progress
texts of `dateview.XML` (`【８月　　１日（日）】` to `【８月　１４日（土）】`)
are left out, as in 1.1.

### Profiles and saves

The 1.1 readers handle every file (`ini::Profile`, `xml_save`); tests
`summer_radish2_profiles_read_and_rebuild` and
`summer_radish2_saves_parse_and_rebuild`.

`ENGINE.INI` is a plain UTF-16 profile (no `StackWorkFile1.0` wrapper)
with `##` comment lines; `ini::read_profile` takes both. Unlike 1.1 it
loads eleven modules: Graphic, Message, Sound, Config, PopupMenu,
EasyConfig, EasySelect, EasyTitle, SummerRadish2, EasySaveLoad,
EasyOmakeMode. NameEntry is not loaded, and `CONFIG.INI` has no `[Player]`
section for `Config_Load` to read (see "The hero's name" under 1.1), so no
`PlayerName0n` variable exists (none in the original's `GLOBAL.DAT`
either). `[SaveFile]` `INI = @INI/EASYSAVELOAD.INI` names the save dialog's
profile.

`INI.cmp` holds ten profiles; `INI000.cmp` replaces two of them, each
stored twice (see "Patch packs"). What the engine opens:

| Profile | Count | Notes |
|---|---|---|
| `CONFIG.INI` | | `ProfileName = SAVE\SummerRadish2.INI`, `EasyConfigINI = @INI/EASYCONFIG.INI`, `Info = …Version 1.0  update 1`; no `[Player]` section |
| `CGMODE.INI` | `CGMAX` 36 | 180 pictures, all in `GRAPHIC` |
| `REPLAYMODE.INI` | `REPLAYMAX` 17 | |
| `SOUNDMODE.INI` | `SOUNDMAX` 15 | |
| `EASYTITLE.INI` | `TITLEMAX` 1 | |
| `EASYSAVELOAD.INI` | `PAGEMAX` 5, `BASEMAX` 10 | five pages of ten slots |
| `EASYCONFIG.INI` | `GROUPMAX` 9 | |

The three copies of `CGMODE.INI` differ in two sections:

| Copy | `[GRAPHIC017]` | `[GRAPHIC026]` |
|---|---|---|
| `INI.cmp` | `ev18ax`..`ev18az`, which `GRAPHIC` does not hold | `COUNT = 24`, the key of picture 20 misspelt `CG0020` |
| `INI000.cmp`, `+6` word 0 (opened) | `ev18x`..`ev18z` | `COUNT = 21`, without `ev27cx_h`..`ev27cz_h` |
| `INI000.cmp`, `+6` word 1 | `ev18x`..`ev18z` | `COUNT = 24`, key fixed |

In all three, `[GRAPHIC013]` and `[GRAPHIC015]` say `COUNT = 2` but name
the second picture `CG000`/`FLAG000` again (`ev14a` then `ev14b`, `ev16`
then `ev16_h`), so the later value wins (`ev14b`, `ev16_h`) and there is no
`CG001`. `EasyOmakeMode.sdll` reads each key with an empty default
(`CGModeEntry_Load` `0x100039f0`; `COUNT` of 0 or less throws): entry 1
gets no name and no `FLAG`, so it never unlocks, and the viewer
(`CGMode_View` `0x10002090`) passes over entries not seen. `ev14a` and
`ev16` never show in the CG mode (the scenes still show them). A missing
`MODEnnn` gives an empty list (comma-separated, `_wtol` per item), and the
viewer then shows one picture, `GRAPHIC/<CGnnn><suffix>.CGD` with the
suffix of the `FIXFLAGnnn` variables alone (none in this game, so no
suffix). The patch's `CONFIG.INI` changes `CHR009FontColor` to
`00F06E80`, and the saved profile holds that colour (15756928).

`SAVE\SummerRadish2.INI` is written by the engine as in 1.1
(`Profile::to_engine_bytes` gives it back byte for byte): `[CharConfig]`
with twelve characters, `[CFGMess]`, `[CFGWipe]`, `[CFGSound]`,
`[CFGSpeech]`, `[CFGGraphic]`, `[SaveData]`. `EasySaveLoad.sdll` writes the
slot lines, which differ from 1.1's `SummerRadish.sdll` dialog:

- `Title%03d` is the date and time only (`2026年12月30日(水) 21時58分`),
  with no progress text: 進行状況 plays no part in SR2's titles.
- `Comment%03d` is the first text of the last `RESOURCE` the save
  recorded: the message on screen, or the first choice when the save
  was made at a `SELECT`.

`EasySaveLoad.sdll` (SHA-256 `c6e1ed84…`, 1.1's unused copy):

- `SaveLoad_OpenSave` (`0x10002f90`) builds the screen from the `SAVE`
  section of `@INI/EASYSAVELOAD.INI` (`LOAD` for `SaveLoad_OpenLoad`
  `0x10002470`) and first runs `SaveLoad_TakeComment` (`0x10002d80`): it
  walks the engine's recorded `RESOURCE`s from the last one back
  (`Engine_ResourceCount` `0x100067c0`, `Engine_ResourceValue`
  `0x10006770`, host interface calls 0x11 and 0x10). It takes the first
  one whose value 0 is 0 (a message) or 1 (choices), and keeps its value 2,
  the first `STR`, as the comment (up to 1 024 units). It stops with no
  text at a `RESOURCE` whose value 0 is −1.
- A click on a slot (`SaveLoad_OnClick` `0x100043a0`) saves when that text
  is not empty and loads when it is. Saving over a slot that holds a save
  and loading one ask first (dialog resource `0x66`); loading an empty slot
  does nothing.
- `SaveLoad_SaveSlot` (`0x100016a0`) reads the text of the object named
  `SAVECOMMENT` (`Engine_FindByName` `0x10006730`, interface call 5;
  nothing in the game names it, so it is empty). `SaveLoad_WriteTitle`
  (`0x100012f0`) saves the slot (service `+0x04`), and only when that
  succeeds writes `Title%03d` and `Comment%03d` to `[SaveData]` of the
  profile `CFGProfileName` names (`Profile_SetString` `0x10005950`; up to 100
  tries each):
  - the title `%4d年%2d月%2d日(%s) %2d時%2d分` of the local time
    (`GetLocalTime`), weekday `日月火水木金土`, numbers padded with spaces
    (1.1's format without `　%s`; `xml_save::slots::title` with an empty
    progress text, less the trailing `　`);
  - the comment `%s %s` of the `SAVECOMMENT` text and the taken text, cut
    to 32 UTF-16 units. The three saves have the text alone, with no
    leading space: the profile drops it on the way (`LocalProfile.mod`'s
    `Profile_SetString`, not traced), so a player should store the text,
    cut to 31 units.

`GLOBAL.DAT` and `LOCALnnnn.DAT` have 1.1's layout. Each place and flag
table records the version of the script that ran. That is `v00000001` for
a script from `SCRIPT000.cmp` (`S2_000.v00000001`, `START`). A script that
only the main pack holds keeps `v00000000` (`INIT [initvar]`).
`PackGroup::find_version` finds each one. The globals of a test run are
`CGnnnn`, `HAIRさゆら`, `HAIRりでる` and `HAIRりん` (all 65536),
`ロゴ表示` and `初回起動`. A new game records `START`, choice `0`, a
`CALL` to `INIT [initvar]` and its return, a restart, then the `S2_000`
checkpoint with `EV制服 = 24`, `RESULT`, `clearFLG`, `制服番号 = 24` and
`時間 = 4096`.

### The game's own module (`SummerRadish2.sdll`)

`SummerRadish2.sdll` (SHA-256 `d7e13224…4ad25cdb`) takes the place of
1.1's `SummerRadish.sdll`. Its `InitSystem` export (`0x10003630`) registers
`UNISELECT`, `MAPSELECT`, `TOPLADY`, `KANJYOINFO` and `KANJYOINFOEND`
(`RegisterScriptFunction` `0x10007750`); `BYTEVIEW`, `TITLE` and
`AUTOSAVE` are gone (`xml_script::SUMMER_RADISH2_SIGNATURES`,
`summer_radish2_signature`). The handlers of `MAPSELECT` and the two
`KANJYO…` functions are only reached through the registration call, so
Ghidra's analysis does not make functions of them.

| Function | Arguments | Effect |
|---|---|---|
| `UNISELECT` (`0x10002ce0`) | none | uniform screen; the choice `c` (0 to 2) sets both `制服番号` and `EV制服` to `c` + 24 (1.1: `c` + 2 and `c` + 24; `xml_script::UNIFORM_BASES`) |
| `MAPSELECT` (`0x100034b0`) | `INT` map [0] | map screen; sets `移動場所` to the number of the place clicked |
| `TOPLADY` (`0x10003330`) | none | as in 1.1: `FLAG020` = 4, 5, 3 or 6 by the largest of `FLAG001` to `FLAG004`, the first one on a tie |
| `KANJYOINFO` (`0x10002da0`) | none | shows the affection meter (`Meter_Open` `0x10001120`) and returns once it has faded in |
| `KANJYOINFOEND` (`0x10002dc0`) | none | takes the meter away at once and frees it |

`UNISELECT` and `MAPSELECT` record and restore their result with the host
as in 1.1 (messages 13 and 14; log lines `ユニフォームロードに失敗しました。`
and `マップロードに失敗しました。`, message 0x12), and give up with −1
when the host is closing. The other three ignore the mode.

Before registering them, `InitSystem` makes 15 calls of one shape
(`ResolveInterface01` to `15`, `0x100073e0` …): each asks the host window
for its lookup function (`SendMessageA`, message `0x8040`) and looks up one
16-byte id kept in `.rdata` (`0x10013998` to `0x10013bb8`), keeping the
interface of another module it returns. The module has no save dialog,
pop-up menu or settings screen of its own: `EasySaveLoad.sdll`,
`PopupMenu.sdll` and `EasyConfig.sdll`, which `ENGINE.INI` loads, provide
them, and no string of the module names a save, a menu or `HAIR`.

#### Maps

The four maps (`xml_script::SUMMER_RADISH2_MAPS`, table at `0x100162d8`, 9
words each as in 1.1) are the times of day, `MAP/MAP_ASA`, `MAP_HIRU`,
`MAP_YUU` and `MAP_YORU.CGD`, for arguments 0 to 3. They share the click
map `MAP/map.CMAP`, the highlights of `MAP/MAP_CHIP.TEXB` and 11 areas,
area `n` being place `n` (`xml_script::SUMMER_RADISH2_PLACES`): 0 `店の前`,
1 `レジ`, 2 `フロア`, 3 `事務室`, 4 `更衣室`, 5 `倉庫`, 6 `店の裏`, 7 `駅前`,
8 `豆前`, 9 `空の部屋`, 10 `りでるの部屋`. The face of place `n` is the
variable `CHAR_<place>` (names at `0x10016368`; a twelfth, `CHAR_夏蕪`, is
never read): `v` above 9 counts as 6, and cell `v` − 1 of
`MAP/FACE.TEXB` (90 × 90 cells in a column) is drawn when it is 0 to 6. `day`
also tests `移動場所` against 11 and 12, which never come (both branches
jump to `::昼`).

| Area | Highlight on screen (l, t, r, b) | In `MAP_CHIP.TEXB` | Face at |
|--:|---|---|---|
| 0 | 208, 386, 439, 599 | 0, 0, 231, 213 | 322, 449 |
| 1 | 431, 350, 667, 547 | 232, 0, 468, 197 | 569, 398 |
| 2 | 299, 260, 546, 462 | 469, 0, 716, 202 | 422, 324 |
| 3 | 409, 197, 583, 324 | 717, 0, 891, 127 | 411, 194 |
| 4 | 581, 319, 750, 441 | 0, 214, 169, 336 | 662, 319 |
| 5 | 491, 146, 676, 280 | 170, 214, 355, 348 | 519, 140 |
| 6 | 642, 217, 799, 448 | 356, 214, 513, 445 | 703, 242 |
| 7 | 45, 0, 315, 210 | 514, 214, 784, 424 | 225, 64 |
| 8 | 65, 193, 300, 380 | 0, 446, 235, 633 | 134, 308 |
| 9 | 560, 95, 744, 229 | 236, 446, 420, 580 | 655, 144 |
| 10 | 319, 0, 622, 198 | 421, 446, 724, 644 | 416, 87 |

New in this module, the map also shows, from `MAP/TIME.TEXB`, the day (cell
`DATE` − 801 of 14, 104 × 32 at x 55 in the texture, put at (637, 37);
the scripts set `DATE` to 801 to 814) and the time of day (cell = the
map, 4 of 55 × 32 at x 0, put at (741, 37)), and the name of the lit place
from `MAP/MAPNAME.TEXB` (11 cells of 210 × 75 in a column, at (28, 494)).
The click areas of `MAP/map.CMAP` are ids `n` + 1 for area `n`. They mostly lie
inside the highlights, but area 0 (id 1) also covers x 440 to 537, y 494
to 599, past its highlight's right edge (439); 1 147 of those pixels are
inside area 1's highlight, where a click still goes to `店の前`.
It reads `時間` but does not use it. Layers, back to front: the picture
(1000), the names (250 + area), the day (150 + cell) and time (200 + cell),
the highlights (100 + area) and the faces (area). Opening plays
`SE/SELMAP/018` for map 0 and `SE/SELMAP/016` for the others.

`Map_Run` (`0x10001980`) lights the area under the mouse (from 4 pixels of
movement, as in 1.1) and returns the place of the lit area on a click or
Enter. The keys go by the table at `0x10016070` (up, down, left, right per
row), which has a row per area, but the code reads row `lit` + 1, as 1.1
does with its extra first row for no area lit. So, with nothing lit, up
and left light area 10 and down and right area 1; from area `k` (0 to 9),
up and left stay and down and right go to `k` + 2 (area 9 to 0); from area
10 no key moves (the row it reads is the start of the next table, whose
values are not areas).

#### Uniform screen

`Uniform_Open` (`0x10003720`) shows `UNIFORM/UNICHOICE.CGD` with the lit
uniform of `UNICHOICE.TEXB` (cells of 375 × 600 in a row, at x 0, 375 and
750; put at (208, 0), (0, 0) and (425, 0): uniform 0 is in the middle) by
the areas of `UNICHOICE.CMAP`. It opens with uniform 0 lit. Left and right
go by the tables at `0x100164a0` and `0x100164b0` (row `lit` + 1): from
none, 2 and 1; then left goes 0 → 1 → 2 → 0 and right the other way. It
plays `SE/SELUNI/000` on opening. A click or Enter plays `SE/SELUNI/004`,
`002` or `006` for uniform 0, 1 or 2 and cross-fades to
`UNIFORM/deccru`, `declem` or `decsuk.CGD`. On that screen the right
button or Escape plays `SE/SELUNI/010` and cross-fades back; a click or
Enter plays `SE/SELUNI/008` and shows the question of `KAKUNIN.TEXB` (387 ×
92 at (209, 363)) with the answers below it in the texture (133 × 30 each,
at (257, 410) and (416, 410); areas of `KAKUNIN.CMAP` from (209, 363)), left
and right toggling between them. はい plays `SE/SELUNI/014` and ends the
screen; いいえ or the right button plays `systemmsg_0024` and cross-fades
back. That name is 1.1's: Summer Radish 2's packs have no `systemmsg_*`
sound, so it finds none (as `SE/111`, see "Scripts"). `SE/SELUNI/012` is
in `SOUND.cmp`, but no string of the module names it.

#### Affection meter

`KANJYOINFO` reads `FLAG001` to `FLAG004` (the affection of the four
heroines, as in `TOPLADY`) and builds the meter: `KANJYO/Base2.CGD` with four
columns when `FLAG003` and `FLAG004` are above 0, `Base1.CGD` with three
when only `FLAG003` is, else `Base0.CGD` with two. Each column holds 10
hearts of `KANJYO/HART.TEXB` (cell 45 × 39 at (0, 0), drawn 46 × 40), at x
270, 381, 493 and 599, from y 29 at the top to 398 at the bottom in steps
of 41; the bottom `FLAG00n` hearts are shown (none at 0 or below, all from
10). The meter fades in on layer 1 over the scene (1 000 ms scaled as for
`WIPE`; a click or Enter ends the fade) and stays until `KANJYOINFOEND`.
The scripts draw their own meter instead (`kanjyou.XML`, "Scripts" above).

### `WallPaper.sdll` and `SystemVoice.sdll`

Both are installed (`InstallLog.ini` lists them), but `ENGINE.INI` does not
load them (its `[ExtendModule]` names eleven modules, not these) and no
other file names them, so they never run. Their strings (inferred, not
traced) show what they are for: `WallPaper.sdll` writes the desktop
wallpaper settings (`SOFTWARE\Microsoft\Internet Explorer\Desktop\General`,
a `WallPaper.bmp` under the application's folder), `SystemVoice.sdll` a
Windows sound scheme (`AppEvents\Schemes\Apps\…`) from a `[SystemVoice]`
profile (`ConfName`, `FILEnnn`, `NAMEnnn`) and files
`SYSVOICEnnn.WAV`. The install has none of these files and no such
profile.

### Asset census

The game test `summer_radish2_asset_census` sets every name the scripts,
`SummerRadish2.sdll` and the INIs the engine opens ask for against the
members of the packs as `PackGroup` reads them (the patch pack first;
names compared in upper case), as for 1.1 ("Asset census" above), with
three additions: the wipe masks (`WIPE` kinds `0x100` to `0x6ff` name
`ALPMASK/<low byte>.ALP`; 253 wipes use 18 masks), the affection meter
(`KANJYO/h_<who>01` to `10`), and the CG mode's `CGnnn` names (no `MODE`
or `FIXFLAG` keys in this game). 26 `GRAPHIC/` paths of the INIs, 180 CG
mode pictures, 16 tracks of the sound and replay modes (with their
intros) and 17 replay scripts.

Every picture and sound is a member but `SE/111` (8 `PLAYSE` calls; see
"Scripts").

Voices: 10 570 of the 10 574 messages name a voice, but only the four
heroines are recorded. Per text colour set (the `CHRnnn` of `CONFIG.INI`):

| Set | Speaker | With a file | Without |
|--:|---|--:|--:|
| 1 | りでる | 4 720 | 104 |
| 2 | さゆら | 606 | 0 |
| 3 | りん | 973 | 1 |
| 4 | 理香 | 515 | 0 |
| 5, 6, 7 | 時, 初花おばさま, お母さん | 0 | 141 |
| 8 | 空 | 2 | 1 878 |
| 9 | 止 | 2 | 1 419 |
| 10 | その他 | 0 | 209 |

The 105 heroine lines without a file: `MAP.XML` names `MAP_000` to
`MAP_032` where the takes are `MAP/000` to `MAP/032` (17), the 11 lines of
`MUJIN_DAY.XML` all name `mujin_001`, `S2_000/002`…`046` (24) and
`S2_END2/000`…`040` (21) were never recorded, and 32 lines of other
scripts. A missing voice is silent, as in 1.1.

Members nothing names:

- `GRAPHIC` (92): 11 masks (`0007` to `0010`, `0012`, `0013`, `0015`,
  `0019`, `0023`, `0029`, `0030`), `CONFIG/UNICHOICE.CMAP`, `EV29BZ_H.CGD`,
  `EV35A.CGD` and 78 sprites: the `x`, `y` and `z` variants of `ST_SAY0` and
  `ST_RDE1`, the `p` poses of `ST_RKA`, and `s` variants of most heroines and
  of `MAR`, `RAN`, `SIZ`, `SZU`, `TIE`, `TOM`, `YUI`.
- `SOUND` (27): `BGM/M14_B` (and its intro), `BGM/SUMMERRADISH2`,
  `_HALF` and `_HALF_CHO`, 14 effects of `SE/`, `SE/SELMAP/020` to `032`
  (even numbers) and `SE/SELUNI/012`.
- `VOICE` (713): 670 takes with four digits in `S2_RINN` (168), `S2_SAYU`
  (228) and `S2_TOMA3` (274), which the scripts number with three, the 17
  `MAP/` takes, 4 `LOGO/` takes, 5 of `GUEST_PASOAPRA`, 5 of `S2_S00`, 11
  others, and `WaveOgg.rb`.

## マジカル★ユニティー

マジカル★ユニティー (MagicalUNITy, Overflow, 2003-12) is a quiz game with
stages and bosses on the MainSystem generation of Summer Radish Vacation!!
Ver1.1. Most of its modules are byte-identical to 1.1's and Summer Radish
2's (`GObj_*`, `Audio`, `Input`, `LocalProfile`, `Texture`, `Wipe_*`, …);
`FileSystem.mod`, `GObj_CGData`, `GObj_Font`, `GraphicBase`,
`GraphicLayer`, `Movie.mod`, `PcmBase`, `Timer`, `WipeBase`,
`SysAttachModule.dll` and `MainSystem.dll` differ from both. There are no
scripts and no `SCRIPT.mod`, `Message`, `Engine` or `Config` modules: the
game's flow, its scene lines and the quiz rules are code and tables in one
module, `M-UNITY.sdll`.

### Install layout

```text
MagicalUNITy.exe   loader (217 088 bytes, sha256 a9dfc4b0…)
MainSystem.dll     engine core (73 728 bytes, sha256 737914c8…)
M-UNITY.CNF        Shift-JIS key = value file: ApplicationName = MagicalUNITy,
                   PackFolder = PACK\, CurrentPackFolder = DISC1\PACK\,
                   Module00 = M-UNITY.sdll; no INI-* lines
MOVIE\*.avi        10 movies, Indeo 5 (IV50) 512x384
module\            the 1.1 generation's modules and M-UNITY.sdll (135 168 bytes,
                   sha256 f894d69d…)
PACK\GRAPHIC.cmp   pictures
PACK\QUIZ.cmp      the quiz (DATA.INI)
PACK\SOUND.cmp     music, effects and voices
```

The install holds no `ENGINE.INI`, no xerces and no `SAVE\` folder until
the game is run.

### Packs

Same `.CMP` layout and LZ as 妹でいこう！, with **its key** (`pack::KEY`),
not Summer Radish 2's. The three packs carry the same `0x6400`-byte stub,
and every `+6` word is 0. Checked on all 398 members
(`tests/magical_unity_game_data.rs`): every member reads, every LZ stream
ends at its member's end, every unpacked index rebuilds byte for byte, and
every pack rebuilds with the same contents.

| Pack          | Members | Contents |
|---------------|--------:|----------|
| `GRAPHIC.cmp` |     139 | every member compressed (table below) |
| `QUIZ.cmp`    |       1 | `DATA.INI`, compressed |
| `SOUND.cmp`   |     258 | `.ogg` (stored) under `BGM/` (8), `BGM/INTORO/` (6), `SE/` (36), `VOICE/` (208) |

Unlike the other games, voices are a folder of `SOUND.cmp`, not a pack of
their own.

### Pictures

Every member of `GRAPHIC.cmp` decodes with the 妹でいこう！ decoders and passes
the same checks as 1.1's and Summer Radish 2's:

| Folder | Members |
|---|---|
| (root) | `Logo.CGD`, `gameover.CGD`, `timeover.CHR` |
| `ALPMASK/` | 29 `.ALP`: 妹でいこう！'s wipe masks (200x150), as in Summer Radish 2 |
| `BG/` | 7 `.BGD` (800x600) |
| `CHR/` | 16 `.CHR` |
| `CONTINUE/`, `TITLE/` | one `.CGD`, `.CMAP` and `.TEXB` each: the screen, its click map and its buttons |
| `EVT/` | 39 `.CGD` (800x600) |
| `MANPU/` | 30 `.MANP`: the bosses and their minions, animated |
| `QUIZ/` | 6 `.CHR` (`waku1`…`3`, `maru` ○, `batu` ×, `TOPBAR`), `quiz.CMAP` (the four answer plates), `TOPBAR.TEXB`, `CHIP.TEXB` |

Every `.CGD` (43) carries an animation block with no part in it; the
sprites hold 13 parts, all of character 0 with 3 frames, none outside its
sprite. The 30 `.MANP` hold 150 sequences (330 frame steps, 210 rests, 30
loops). The three `.CMAP` are 800x600.

### Sound

Every `.ogg` is a whole Ogg Vorbis file at 44 100 Hz with the same checks
as Summer Radish 2's (one logical stream, pages in order with valid
checksums up to the member's last byte, beginning and end flagged). FFmpeg
decodes all 258 without an error.

| Folder | Files | Channels |
|---|--:|--:|
| `BGM/` | 8 | 2 |
| `BGM/INTORO/` | 6 | 2 |
| `SE/` | 35 / 1 | 1 / 2 |
| `VOICE/` | 206 / 2 | 1 / 2 |

The three stereo takes outside the music are `SE/000.ogg`,
`VOICE/000.ogg` and `VOICE/4面ボス逃走_010.ogg`. Voices are named after
the speaker or scene and a number (`アメリア_010`, `2面ボス_004`), the names
`M-UNITY.sdll` holds.

### Movies (`MOVIE\*.avi`)

All ten are AVI files with Indeo 5 (`IV50`) video at 512x384, read by the
`indeo` crate and `vntools avi`:

| Movie | Frames | Rate | Sound | Video chunks |
|---|--:|--:|---|---|
| `prorogue` | 4 109 | 24 fps (171.2 s) | Microsoft ADPCM, stereo, 44 100 Hz | `00iv` |
| `stage1` | 3 042 | 24 fps (126.8 s) | same | `00iv` |
| `stage2` | 2 604 | 24 fps (108.5 s) | same | `00iv` |
| `stage3` | 3 378 | 24 fps (140.8 s) | same | `00iv` |
| `1bosskaiten1`, `1bosskaiten2`, `4kaiten1`, `4kaiten2` | 8 | 12 fps | none | `00db` |
| `2bos2`, `4henkei` | 20 | 12 fps | none | `00db` |

The four long movies tag their video chunks `00iv`, not `00dc`/`00db`;
the reader takes a chunk by its stream number, whatever its two letters
(only `pc`, a palette change, is not a frame). Their `idx1` sits at the
end and marks every `00iv` as a key frame, and the frame counts agree with
`avih`. Sound and pictures last as long as each other, to a frame.

`4kaiten1.avi` and `4kaiten2.avi` are longer than their `RIFF` chunk:
after the `idx1` comes leftover data of a longer file (zeros, then a stray
`00db` chunk). The reader stops at the end of the `RIFF`, as `avih` and
`idx1` say (8 frames); FFmpeg scans on and shows a ninth.

Compared with FFmpeg 8.1.2 (`indeo`'s reference test, `-f rawvideo
-pix_fmt yuv410p`): every frame of all ten movies is identical, and the
sound of the four long ones (`vntools avi audio`) is identical sample for
sample. `tests/magical_unity_game_data.rs` decodes every frame and the
sound.

### The quiz (`QUIZ/DATA.INI`)

A profile (UTF-16LE, no BOM, LF line ends; see "Profiles" above) in the
layout of the engine's profile writer:

```text
[HEAD]
MAX=499
[QUIZ0000]
QUESTION0=OVAのOは何の略？
QUESTION1=
QUESTION2=
ANSER0=オリジナル
ANSER1=大石恵三
ANSER2=おっすオラ梧空
ANSER3=おいしい生活
[QUIZ0001]
…
```

| Key | Value |
|---|---|
| `[HEAD] MAX` | number of questions, 499 |
| `[QUIZnnnn]` | one question, `nnnn` = 0000 … `MAX - 1` (`%04d`) |
| `QUESTION0` … `2` | the question in display lines, filled from the top; 167 questions use one line, 215 two, 117 three |
| `ANSER0` … `3` | the four answers (the game's spelling), never empty |

`ANSER0` is the right answer: `Quiz_Ask` (`0x10003c80`) shows the four
answers in a shuffled order and `Quiz_Run` (`0x100040a0`) takes a pick as
right when the plate shows `ANSER0` (see "The quiz in play" below). The
three `QUESTIONn` values are joined with U+F400 (the font object's line
break, `0x10016610`), empty ones included; a missing key reads as empty.

Nine values end in a space (for example `ANSER0=ティファニーで朝食を `),
which the profile reader cuts, so the file is not what the engine's writer
would give back; six end in an ideographic space, which it keeps.
`quiz::Quiz` reads the questions through `Profile` and keeps the file's
lines: unedited, `Quiz::to_bytes` gives `DATA.INI` back byte for byte; an
edited value is set on its own line, and added questions go at the end.

### The game module (`M-UNITY.sdll`)

The module exports `InitModule`, `ExitModule` and `GetModuleVersion`.
`InitModule` builds the game object (`Game_Construct`, `0x10006ae0`): it
seeds `rand` with `GetTickCount`, mounts the `GRAPHIC`, `QUIZ` and `SOUND`
packs, opens an 800x600 screen, sets up three Shift-JIS fonts (24, 24 and
28 px) and reads `Config` / `FullScreen` from the profile. Addresses below
are in the module as loaded (image base `0x10000000`); the names are in
`re/ghidra/MagicalUnityNameFunctions.java`.

#### Flow

`Game_Run` (`0x10006850`, slot 1 of the game object's vtable at
`0x100168dc`) is a state machine; each state returns the next one.

| State | What it does | Next |
|--:|---|---|
| 1 | `Game_Logo`: `LOGO.CGD` for 3 s or until a click | 2 |
| 2 | title (`TITLE/TITLE.CGD`, `.TEXB`, `.CMAP`), BGM `opening`; button 0 starts, button 1 asks to quit | 6, or 5 if the quit is confirmed |
| 3 | continue screen (`CONTINUE/*`), BGM `continue`; lives and the drawn-question flags are reset first, and the stage number goes back one | yes: 13 (the lost stage again), no: 4 |
| 4 | `GAMEOVER.CGD`, BGM `gameover` (once), waits for a click | 2 |
| 5 | quit | |
| 6 | new game: clear flags 0, lives 5, first question drawn | 7 |
| 7 … 11 | stage 1 … 5 (`Stage_Run`) | 13 if won, 3 if lost |
| 12 | `Game_StaffRoll` | 1 |
| 13 | next stage after the last one played (1 → 8, … 4 → 11, 5 → 12) | |

Every stage stops its music and closes when it ends; stage 4 (when won)
and stage 5 first fade the screen to black (`Stage_FadeMovieLayer`). Stage 5 is the epilogue,
with no quiz.

#### The game's own screens

`Screen_Open` (`0x100016a0`) builds the screen of a state, `FUN_100011e0`
brings it in, `Screen_RunMenu` (`0x10001bd0`) runs the title and the
continue screen, and `FUN_10001410` takes a screen away: the music fades
over 500 ms, the screen fades to black over 500 ms (states 1 to 4), then
the music stops.

| State | Pictures | Music | Comes in |
|--:|---|---|---|
| 1 | `LOGO.CGD` | none | from black, 500 ms |
| 2 | `TITLE/TITLE.CGD`, two buttons from `TITLE.TEXB`, `TITLE.CMAP` | `opening`, looped | from black, 500 ms |
| 3 | `CONTINUE/CONTINUE.CGD`, two buttons from `CONTINUE.TEXB`, `CONTINUE.CMAP` | `continue`, looped | over what was shown, 500 ms |
| 4 | `GAMEOVER.CGD` | `gameover`, once | from black, 500 ms |
| 12 | `EVT/KRO.CGD` (black) on two layers | `ending_short`, once | — |

The logo waits 3 s (counted once it is in) or a left click or the
confirm key, the game over waits for a click of either button or either
key (`Screen_WaitClick`, `0x10001180`).

The buttons (cut from the `TEXB`; shown only while picked):

| Screen | Button | Cut (x, y, w, h) | At |
|---|--:|---|---|
| title | 0 start | 0, 0, 0x1fb, 0x5c | 0x94, 0x172 |
| title | 1 quit | 0, 0x5c, 0xbf, 0x4a | 0x133, 0x1d9 |
| continue | 0 yes | 0, 0, 0x83, 0x80 | 0xc5, 0x17b |
| continue | 1 no | 0x84, 0, 0x83, 0x80 | 0x1f2, 0x17b |

The button under the pointer (the `CMAP` region less one) is picked when
the screen opens. Each pass of `Screen_RunMenu`:

1. A left click with the pointer on the picked button, or the confirm
   key, takes the picked button (if any) with SE `032` on channel 1.
2. Else, if the pointer has moved more than 3 pixels (the sum of both
   axes, `FUN_10006500`) from where it last counted, the button under it
   is picked, or none; a new pick of a button plays SE `031` on channel 0.
3. Else the keys move the pick with SE `031`: up and down on the title,
   left and right on the continue screen; back from none or the first
   goes to the last, on from none or the last to the first.

Title: start closes the screen and goes to state 6; quit opens dialog
resource `0x65` (caption マジカル★ユニティー, マジカル★ユニティーを終了しますか？,
the default button 終了 and キャンセル; 143 x 49 dialog units in ＭＳ Ｐゴシック
10 pt, not centred); 終了 (`IDYES`) closes the screen and goes to state 5.
Continue: yes goes to state 13, no to state 4.

The right button anywhere opens menu resource `0x66`: 画面解像度の変更
(full screen on or off) and ゲームの終了, which sends `WM_CLOSE`; the window
answers `WM_CLOSE` with the same dialog, and 終了 sets the quit flag
(`DAT_1001cdf4`) that ends every wait.

`Game_StaffRoll` (`0x100065f0`) shows `EVT/ED01` … `ED13`, `Fin<k>`,
`Fin<k>a`, `Fin<k>b`, `ED14`, then `KRO`; `StaffRoll_ShowPicture`
(`0x10001510`) cross-fades each over the last in 1 s on the other layer.
Each stays 5.5 s (`0x157c` ms) once in, `Fin<k>a` 2 s; only `ED14` ends
early, on a left click or the confirm key. `k` is the ending: the clear
flags xor 4, plus one. Then the logo; the staff roll does not close its
screen, so the music plays on under the logo until it closes.

#### Stage tables

`Stage_Run` (`0x10004930`) reads the table of stage `n` at
`0x1001be34 + 20·n` (stages 1 … 5; the bytes before stage 1 are not a
table):

| Offset | Value |
|--:|---|
| 0 | background, `GRAPHIC/BG/<name>.bgd`, or null |
| 4 | number of commands |
| 8 | index of the command whose time-over has its own scene, or -1 |
| 12 | pointer to the commands, 8 bytes each: code (u32), pointer to its data |
| 16 | the time-over scene |

| Code | Command | Data |
|--:|---|---|
| 1 | play music, start the stage clock | music name, seconds (240 in every stage) |
| 2 | scene, timed: the stage clock runs and may end it | scene |
| 3 | scene, untimed (stops the stage clock) | scene |
| 4 | battle | battle |
| 5 | full-screen movie, `MOVIE\<name>.avi` (fades the music out, and the screen) | movie name |
| 6 | boss movie, centred in front of the HUD | movie name, sound effect |
| 7 | voice, waited for (fades the music out, and the screen) | voice name |

A scene is `{CHR name, BG name, line count, lines}`; `CHR` goes to
`GRAPHIC/CHR/<name>.CHR` and `BG` to `GRAPHIC/BG/<name>.BGD`, either may be
null. A line is 20 bytes: speaker, text, voice, a lip-sync byte, 3 bytes
of padding and a sound effect (`-1`: none). With lip-sync set,
`Scene_LipSync` (`0x10003130`) picks the sprite's mouth frame every 125 ms:
frame 0 while the voice's level is within ±64, else one or two frames on
from the last (of 3).
`Scene_ShowLine` (`0x10003020`) prints speaker, U+F400, text; each line
waits for its voice, and lasts at least one second from its start
(`Stage_PlayScene`, `0x10004420`). In a timed scene the stage clock is
checked while the voice plays; in what is left of the second after a short
voice (under 1 s) it is checked in every scene, so there a stopped clock
ends an untimed scene at once. In the game every such short voice is a
scene's last line, so no scene is cut.

How a scene is drawn (`Stage_PlayScene`, `Stage_DrawHud` `0x10003830`,
`Stage_Construct` `0x100035f0`):

- The sprite goes to the stage's sprite object at the `CHR`'s own
  position; a background replaces the stage's (`Stage + 0x9c`) for the
  rest of the stage. A stage without a background (stage 5) clears it
  (`Stage_Run`).
- Layers, back to front: background (z 2000), sprite (1000),
  `QUIZ/waku3.CHR` (950), the text (900). `waku3` is moved to (30, 400)
  (`FUN_1000b5b0`, which, like every placed `CHR` of the module, adds the
  `CHR`'s own small offset).
- The text object is 658 x 120 at (71, 437); its lines are placed at
  x 0, y `8 + 40 i` and wrapped to its width. `GObj_Font` message 9
  selects font 2 of `Game_Construct`: ＭＳ Ｐゴシック, 28 px, weight
  700 (fonts 0 and 1 are ＭＳ ゴシック and ＭＳ Ｐゴシック at 24 px).
  Message 0x1f picks colour 2 from the module's colour table (message
  0x1e), which `Game_Construct` fills with black for colours 0 to 2
  (white when an index is missing). Glyphs are grey-level masks turned
  into 7-bit alpha; there is no shadow or outline. Message 7 clears the
  text, 0x10 sets the wrap width, 0x17 lays it out, 0x18 counts its lines
  and 0x23 places one.
- Before the first line the scene comes in through a 1 s mask wipe
  (`FUN_100033c0`): `ALPMASK/0014` when the last transition was a
  scene's, `0030` otherwise. The last transition (`Stage + 0x4c`) is reset
  by `Stage_Begin` and by `Stage_FadeMovieLayer`, and set to the command
  code by a scene (2), a battle (4) and a boss movie (6). The text is
  shown after the wipe.
- `Scene_LipSync` draws part 0 of the sprite's animation block; the frame
  it counts from (`DAT_1001cde0`) is kept across lines and scenes, and the
  moves use the game's `rand`. So does every frame: the module's frame
  function (`FUN_10006490`) calls `rand` each time, so the questions drawn
  depend on timing as well as on the `GetTickCount` seed.

Codes 5 and 7 start a 500 ms fade of the music (`FUN_10007140`), fade the
screen when the last transition is set (`Stage_FadeMovieLayer`: the whole
screen to black over 500 ms, then every object of the layer goes, the
last transition reset), then stop the music (`FUN_10007080`). Despite the
name the test is not for a boss movie: any scene, battle or boss movie
since the stage began or the last fade sets it, so only a stage's first
command (stage 1's `prorogue`) plays without the fade; there the music
stops at once. The movie plays
full screen and cannot be skipped: the wait ends only when the game is
asked to close (`FUN_10006490` returns 1 only then).

A battle (code 4) is eight words:

| Index | Value |
|--:|---|
| 0 | enemy, `GRAPHIC/MANPU/<name>.MANP` |
| 1 | shadow sprite: 0 `CHR/kagezako` (stages 1 and 3 only), 1 `kageboss`, 3 `kagebos3`, else none |
| 2, 3 | shadow position |
| 4 | enemy hit points: right answers needed |
| 5 | seconds per question (15; 10 for the last boss) |
| 6 | seven voices: appears, question, under 6 s left, hit, player hit, player out of lives, defeated (null: none) |
| 7 | three sound effects: appears, player hit, defeated (`-1`: none) |

Voices are `SOUND/VOICE/<name>.ogg`; music plays
`SOUND/BGM/INTORO/<name>.ogg` once, if there is one, then loops
`SOUND/BGM/<name>.ogg`; sound effects are `SOUND/SE/%03d.ogg`, played by
`Sound_PlaySe` (`0x10007880`, channel and number).

| Stage | Background | Commands | Battles | Time-over scene at | Movies |
|--:|---|--:|--:|--:|---|
| 1 | `1` | 13 | 5 (last boss: 3 phases) | 10 | `prorogue` first, `stage1` last; boss `1bosskaiten1`, `2` |
| 2 | `2` | 13 | 7 | 10 | `stage2` last; boss `2bos2` |
| 3 | `3` | 12 | 7 | 9 | `stage3` last |
| 4 | `4b` | 14 | 8 (the earlier bosses again, then `boss401`) | 12 | none of its own; boss `4kaiten1`, `2`, `4henkei` |
| 5 | none | 2 | 0 | — | none |

`stages::GameModule` reads these tables (only from this build: PE
timestamp `0x3fe09b2d`); `vntools mainsystem stages M-UNITY.sdll` lists
them. A pointer past a section's raw data but inside the section reads
zero, as when loaded.

#### What the game names

Every name in the tables is a pack member (case ignored) and the ten
movies in `MOVIE\` are exactly the ones the tables name. Besides the
tables, the code names `LOGO.CGD`, `GAMEOVER.CGD`, `TIMEOVER.CHR`,
`TITLE/*` and `CONTINUE/*` (`.CGD`, `.TEXB`, `.CMAP`), the nine
`QUIZ/*` members, `ALPMASK/0014.ALP` and `0030.ALP`, the shadow sprites,
BGM `opening`, `continue`, `gameover`, `ending_short` (and the intros of
any of them that has one), the staff-roll pictures, and SE `031` (cursor
moves) and `032` (confirm) in `Screen_RunMenu`, and SE `001` on a right
answer (`Stage_Run`); every other `Sound_PlaySe` call takes its number from
a table.

Left unnamed:

| Pack | Members |
|---|---|
| `GRAPHIC` | 27 `ALPMASK` masks (all but 0014 and 0030), `BG/4.BGD` (stage 4 uses `4b`), `MANPU/boss301`, `boss301a`, `daina2`, `daina3`, `hanedama6` |
| `SOUND` | SE `000`, `025`, `100`, `101`, `102`; 14 voices `ダイナＢ_*`, `ダイナＣ_*` (the module defines battles for `daina2` and `daina3` with them, but no stage uses those battles); 65 voices `ワーニング_*` (not named anywhere in the module) |

#### The quiz in play

- **Lives.** 5 at a new game and after a continue. A wrong answer or a
  question's time running out costs one; winning a battle gives one back,
  up to 5. At 0 the stage is lost (state 3).
- **Battle.** Each right answer takes one hit point; the enemy is beaten at
  0.
- **Drawing questions.** `Stage_NewGame` (`0x100047d0`) clears one flag per
  question and starts at `rand() % MAX`. `Quiz_Ask` shows the current
  question, flags it, then moves `rand() % MAX + 1` steps forward over
  unflagged questions (wrapping around), so no question repeats until a
  continue or a new game clears the flags. The step is drawn before the
  answers are shuffled: eleven `rand` calls per question.
- **Answers.** The four plates show `ANSER` `order[0…3]`, where `order`
  starts as 0, 1, 2, 3 and gets five random swaps (`(rand() >> 8) & 3`,
  twice per swap). A pick is right when its plate shows `ANSER0`. A click
  on a plate or the keys (up/down/left/right move between the 2x2 plates,
  confirm picks) choose.
- **Clocks.** Each question has its own clock (word 5); under 6 seconds the
  enemy's "hurry" voice plays once. Both clocks count wall time
  (`Stage_TickTimers`, `0x10003f80`): `n` seconds run out `n·1000` ms after
  they start, and the HUD shows the seconds left rounded up. The stage clock
  (command 1, 240 s) runs through timed scenes, battles and boss movies;
  `Stage_Begin`, an untimed scene and the time-over scene stop it. It is
  checked in timed scenes, in boss movies and at every question: when it
  has run out, the stage is lost (`Stage_TimeOver`, `0x10004800`, shows
  `timeover.CHR`), unless the check comes during the command the table
  names: then the time-over scene plays, the stage's other commands (its
  end scene and movie) are skipped, and the stage counts as won without its
  clear flag. Stage 3 plays its time-over scene and is lost anyway. A
  question whose own clock runs out costs a life; one ended by the stage
  clock goes to `Stage_TimeOver` without costing one.

#### The HUD and the quiz screen

`FUN_10001f90` builds the pictures, `Stage_DrawHud` and `FUN_10002a00`
keep the HUD up to date, `FUN_10002c90` puts the quiz's layers up or takes
them down. As for scenes, the smaller z is nearer, and a placed `CHR` moves
by its own offset.

- **HUD** (stages 1 to 4: `Stage_Begin` sets `Stage + 0x99` to stage < 5;
  it stays up through the stage's scenes, and `Stage_End` leaves it):
  `QUIZ/TOPBAR.CHR` at (0, 0), z 950. On it, from `QUIZ/TOPBAR.TEXB`, z
  900: the stage clock, three digits (32 x 44, digit `d` at (`32 d`, 0))
  at x `0x160 + 32 i`, y 0x22, the seconds left rounded up and 000 while
  the clock is stopped; the enemy's hit points (`Stage + 0x74`), up to five
  stars (0x160, 0, 32 x 28) at x `0xf + 40 i`, y 9, none outside a battle;
  the lives (`Stage + 0x6c`), up to five hearts (0x140, 0, 32 x 31) at x
  `0x2ea − 36 i`, y 8, so they go from the right.
- **Quiz** (up from the end of `Quiz_Ask` to the answer): `QUIZ/WAKU1.CHR`
  at (0x1c, 0x14c) and `WAKU2.CHR` at (0x42, 0x1f5), z 950; from
  `QUIZ/CHIP.TEXB`, z 900, the question clock, two digits (35 x 45, digit
  `d` at (`36 d`, 0)) at x `0x6b + 40 i`, y 0x19a, and the stage's number
  (20 x 27 at (`20 (n − 1)`, 0x2e)) at (0x2bd, 0x1b9).
- **Text.** The question is a text object of 430 x 100 at (188, 371)
  (`Stage + 8`, `Stage_Construct`) in font 0 (ＭＳ ゴシック, 24 px, weight
  700), colour 0 (black), no wrap: its three lines (`QUESTION0..2` joined
  with U+F400) at (8, `5 + 33 i`). The object cuts what goes past it: one
  line of the game (`『ホースラディッシュ』って何のこと？`, 18 full-width
  characters) loses its last 10 pixels. Each plate's answer is a 285 x 33
  text object at (0x76, 0x204), moved 0x120 right for plates 1 and 3 and
  0x25 down for plates 2 and 3, in font 1 (ＭＳ Ｐゴシック, 24 px, 700),
  colour 1 (black), its line at x `(285 − width) / 2`, y 0. `GObj_Font`
  messages used besides those of scenes: 0xf appends text, 0x20 measures a
  line.
- **Plates.** The plates' rectangles (`DAT_1001b050`) are 285 x 33 at
  (0x71, 0x200), (0x192, 0x200), (0x71, 0x225), (0x192, 0x225); regions 1
  to 4 of `QUIZ/QUIZ.CMAP` cover them. The lit plate (`Stage + 100`, none
  = −1) shows `CHIP.TEXB` (0x84, 0x2e, 285 x 33) over its rectangle, z
  920. `Quiz_Ask` lights the plate under the pointer at once.
- **The enemy in the quiz.** `Quiz_Run` checks the clocks with
  `Stage_TickTimers(…, 1)`, which runs `Stage_DrawHud`; in a battle (mode
  2) that sends message 11 to the enemy (`FUN_1000b350`), so the enemy's
  animation takes one step on every frame of the question.
- **Input** (`Quiz_Run`, each frame after the clocks are checked, so a
  pick in the frame a clock runs out does not count): a click of mouse
  button 0 picks the lit plate if the pointer is on it; without a click,
  the input module's action 0 picks the lit plate. Then, when the pointer
  has moved more than 3 pixels (the sum of both axes, `FUN_10006500`) from
  where it last counted, the plate under it is lit (none off the plates);
  otherwise the first of the input module's moves 0 to 3 that is down
  moves the light: from none, move 0 lights plate 2, move 1 plate 0, move
  2 plate 1, move 3 plate 0; from a plate, moves 0 and 1 go to the other
  row (`^ 2`), 2 and 3 to the other column (`^ 1`). The moves are the
  input module's (`Game_Construct` hands it a table at `0x1001b0e8`); as
  the defaults show, 0 to 3 are up, down, left, right.
- **Voices.** `Quiz_Run` plays the battle's "question" voice; once the
  question clock shows under 6 seconds it stops the voice and plays the
  "hurry" one. A pick or a clock running out stops the voice.
- **After the answer** (`Stage_Run`): the quiz's layers go, then
  `QUIZ/MARU.CHR` at (0xb6, 0x6f) with SE 001 on channel 0 and the "hit"
  voice for a right answer, or `QUIZ/BATU.CHR` at (0xdd, 0x98) with the
  battle's "player hit" sound on channel 0 and its voice for a wrong one
  or a time-out, z 800. The enemy's animation for the event plays (see
  the battles), then the voice is waited for, the voice and both sound
  channels stop, and `FUN_10002e70` takes the mark down. After a wrong
  answer the module also places `CHIP.TEXB`'s red ring (100, 0x2e, 32 x
  29) on the right plate (`DAT_1001b070`) and shows it, but the quiz's
  layers, the ring's among them, are already down: it never appears.

#### Battles

`Stage_Run` code 4 (`0x10004930`). The enemy is a `GObj_Manpu` object
(`Stage + 0xdc`) and its shadow a `CHR` object (`Stage + 0xe0`); in
battle mode (`Stage + 0x48` = 2) `Stage_DrawHud` puts them at z 1000 and
1001 (the shadow behind the enemy, both behind the quiz) and steps the
enemy in every `Stage_TickTimers` that draws. A scene (mode 1) takes both
down and unloads the enemy; so do `Stage_FadeMovieLayer` and
`Stage_End`. After a battle the beaten enemy stays in mode 2 until one of
those.

1. Battle mode; hit points from word 4. `GRAPHIC/MANPU/<enemy>.MANP`
   is loaded (message 4). The shadow sprite goes at word 2, 3 from its own
   place (`kagezako` only in stages 1 and 3: elsewhere shadow 0 is none).
2. The enemy stops (message 9) and starts sequence 0 (message 6); the
   HUD is drawn, the "appears" sound plays on channel 1, and the 1 s mask
   wipe runs (`FUN_100033c0` with code 4: `ALPMASK/0014` when the last
   battle was the last transition, else `0030`). The enemy is not stepped
   during the wipe, so it shows no frame in it, and its waits catch up
   after.
3. Until the enemy changes to sequence 1 at a rest (message 8); then the
   "appears" voice, waited for.
4. While it has hit points: at 0 lives the music fades over 1000 ms, the
   "out of lives" voice is waited for and the stage is lost (3).
   Otherwise `Quiz_Run`; see "After the answer" for the marks and sounds.
   The enemy changes to sequence 3 (right) or 2 (wrong) at its next rest,
   the voice is waited for, the voice and both sound channels stop; then,
   with lives and hit points left, back to sequence 1 at the next rest;
   then the mark goes.
5. Beaten: one life back (up to 5); sequence 4 at the next rest; with a
   "defeated" voice, the "defeated" sound on channel 0 and the voice,
   waited for, then channel 0 stops (battles without that voice play no
   sound either).

The waits for a change return as soon as the new sequence starts, not
when it ends: sequence 4 plays on under the next command.

`GObj_Manpu.mod` of this game (the same file as Summer Radish's, not
妹でいこう！'s) takes messages through the table at `0x1000c04c`, message
`n` at entry `n`:

| Message | Function | Does |
|--:|---|---|
| 2 | | the layer's draw functions (`0x1000c040`) |
| 3 | `FUN_10001e50` | takes the object off its layer |
| 4 | `FUN_10001f40` | loads a `MANP` from memory |
| 5 | `FUN_10001ef0` | unloads |
| 6 | `FUN_10001c60` | starts a sequence if none runs; true if it started |
| 7 | `FUN_10001d40` | stops at the next rest and hides the frame |
| 8 | `FUN_10001d90` | changes to a sequence at the next rest (starts it if none runs); true once changed. A third word, when not zero, restarts the waits from now: M-UNITY's wrapper (`FUN_1000b2c0`) leaves it out, so the word read is its return address and the waits restart |
| 9 | `FUN_10001df0` | stops at once; the frame stays |
| 11 | `FUN_10001880` | one step of the program ("`MANP` animations"); the rectangle to redraw |
| 12 | `FUN_10001e10` | a flag (`+0x43`) for a redraw call on each new frame; M-UNITY sets 0 |

The frame shown is drawn at its `CHR`'s own place plus the object's
(0, 0), whether the program runs or not.

**Boss movies** (code 6): the last transition is set to 6. A `GObj_Movie`
object (`Stage + 0x134`) at z 100, in front of the HUD and the quiz,
opens `MOVIE\<name>.avi`, goes to `((800 − w) / 2, (600 − h) / 2)`
unscaled (the six clips are 512 x 384, 12 frames a second, 0.67 s or
1.67 s, no sound), and plays while the command's sound plays on channel 1;
the music goes on. Each frame the stage clock is checked (with no HUD
step, so the enemy behind stands still) and the `TOPBAR` redrawn; when
the clock has run out the movie stops and `Stage_TimeOver` follows. At
its end the movie stops and the object leaves its layer (messages 7, 3,
5 of `GObj_Movie`).

`GObj_Movie.mod` numbers its messages as `GObj_Manpu` does (table at
`0x1001504c`: 0 creates, 1 destroys, 2 gives the layer's draw functions
`0x10015040`):

| Message | Function | What it does |
|---|---|---|
| 3 | `FUN_10001980` | takes the object off its layer (`FUN_10001900(0, 0, 0)`) |
| 4 | `FUN_10001990` | opens a file |
| 5 | `FUN_10001660` | closes: stops the graph if it is open and releases it |
| 6 | `FUN_10001b80` | `IMediaControl::Run` |
| 7 | `FUN_10001c00` | `IMediaControl::Stop` |
| 8 | `FUN_10001c80` | true while it plays (`IMediaEvent::WaitForCompletion(0)` gives `E_ABORT`) |

**Time over** (`Stage_TimeOver`, `0x10004800`): at the command the table
names, the time-over scene plays untimed; then, except in stage 3, the
music fades 500 ms, the screen fades (the scene set the last transition),
the music stops and the stage counts as won (13). Otherwise, with the
clock drawn once more, `timeover.CHR` goes at (0x55, 0xfb) from its own
place, z 0 (in front of everything), the music fades over 1000 ms, and
after one second the stage is lost (3); `Stage_End` takes the sign down.

#### Endings

Winning stage 1, 2 or 4 without its time-over sets bit 0, 1 or 2 of the
clear flags (`Game_SetClearFlag`, `0x10006530`); stages 3 and 5 set none.
The staff roll (`Game_StaffRoll`, `0x100065f0`) plays BGM `ending_short`,
cross-fades `EVT/ED01` … `ED13` (5.5 s each), then `EVT/Fin<k>`,
`Fin<k>a` (2 s) and `Fin<k>b`, with `k = (flags XOR 4) + 1`, so 1 … 8 (all
three bits: 4; none: 5), then `ED14` until a click or 5.5 s, and ends on
`KRO`. The pack spells some of these `FIn2`, `FIn6`, `Kro`; names are not
case-sensitive.

### Profile and saves

The game keeps no save files and writes nothing in its folder. Its
profile, opened with no name (`Profile_Open` `0x100097c0`; the messages
are those of "Profiles"), is the registry key
`HKCU\Software\Overflow\MagicalUNITy`, named from `ApplicationCompany`
and `ApplicationName` in `M-UNITY.CNF`:

| Key | Value | Type | Written by |
|---|---|---|---|
| `MagicalUNITy` | `InstallDire` (sic): the game folder | `REG_SZ` | the installer |
| `MagicalUNITy\Config` | `FullScreen`: 0 or 1 | `REG_DWORD` | Alt+Enter |

`Game_Construct` reads `FullScreen` (`Profile_GetInt` `0x10009840`,
default 0) and switches the screen when it differs from the current mode.
The window handler (`Game_WindowMessage`, `0x100062b0`) answers Alt+Enter
(`WM_SYSKEYDOWN`, Enter) by switching the screen
(`Screen_ToggleFullScreen` `0x100096b0`) and writing the new mode
(`Profile_SetInt` `0x100098a0`, its only caller). A right click opens menu
`0x66`: item `0x9c42` switches the screen without writing it, `0x9c44`
posts `WM_CLOSE`, which asks before quitting. There is no other option.

The clear flags and the ending number live only in the game object
(`Game_SetClearFlag`, see "Endings"); the module has no other profile
call, no registry or file-creating import, and `Fin%d`, `Fin%da` and
`Fin%db` are picture names of the staff roll. Nothing carries over between
runs but the screen mode, so there is no reader for this game's saves.

### Text

The text is the quiz and the scene lines; `unity_text` exports them as two
PO files (D62), and `vntools ms text export` and `check` given the game
folder (the one holding `PACK\` and `module\`) write and check them:

| File | Context | Messages |
|---|---|---|
| `data.po` | `data:QUIZnnnn/QUESTION`, `data:QUIZnnnn/ANSER0` … `3` | 499 questions and 1996 answers |
| `m-unity.po` | address of the string in `M-UNITY.sdll`, in hex | 50 lines and 7 speakers' names |

A question's message is its `QUESTIONn` lines joined with `\n`, without
the empty ones at the end; a translation may have three lines at most
(`check` reports more, and they are not applied), since the game shows each
line as it is, joined with U+F400. Answers and scene lines are shown on one
line: a line break in their translation is reported.

The 51 scene lines point at 50 strings: stage 2's and stage 3's
`あぁっ！！　逃げられちゃった` are one. Each speaker's name is one string
for all its lines. No text holds a name placeholder, U+F400 or a line
break. Test `magical_unity_text_exports_and_applies`.

## ＬＯＳＴ−Ｍ

ＬＯＳＴ−Ｍ (Overflow, 2004, two discs) runs Summer Radish 2's modules:
every file in `module\` is byte-identical to Summer Radish 2's (so the
Summer Radish Vacation!! addresses hold), except `DiscCheck.mod` (see
below). It has no game module of its own; its scripts call the stock
`EASYTITLE`, `EASYCGMODE`, `EASYSOUNDMODE` and `EASYREPLAYMODE` screens.
`MainSystem.dll` is a newer build (PE date 2004-09-26; Summer Radish 2's is
2004-07-28).

### Install layout

```text
Lost-M.exe      loader (sha256 d84097e1…, PE date 2004-09-27)
MainSystem.dll  engine core (68f0ce49…)
Lost-M.conf     Shift-JIS property file: ApplicationName = LOST-M,
                PackFolder = PACK\, CurrentPackFolder = DISC2\PACK\,
                CurrentDiscNo = 2, the INI-* lines, Module00 = Engine.sdll
ENGINE.INI      plain UTF-16 profile
opening.mpg     opening movie
spmovie.mpg     extra movie, from the title menu once the game is cleared
module\         Summer Radish 2's modules
PACK\*.cmp      data packs and two patch packs
SAVE\           GLOBAL.DAT, LOAST-M.INI (the profile's name as CONFIG.INI
                spells it)
```

The install read here carries a fix for newer Windows: `Orig\` keeps the
files it replaced. `Orig\Lost-M.exe` (1 320 072 bytes) is the shipped exe,
wrapped by a copy protection; the root `Lost-M.exe` (102 400 bytes, the size
of `SummerRadish2.exe`) is the plain loader. `module\DiscCheck.mod` differs
from `DiscCheck.OLD`, the other games' module, in 2 bytes. `MainSystem.dll`,
`Lost-M.conf` and `ENGINE.INI` are the same in both places.

The root loader is Summer Radish 2's (`Loader_RunMainSystem` `0x401000`)
with other values in the block it hands to `MainSystem`:

| Offset | LOST-M | Summer Radish 2 |
|--------|--------|-----------------|
| +0x04 | `"LOST-M"` | `"Summer Radish 2"` |
| +0x08, +0x0C, +0x10 | bitmap 106, icons 107 and 108 | 105, 106, 107 |
| +0x14 | 109, the pack key | 110 |
| +0x1C | 0 | 1 |
| +0x24 | `"Lost-M.conf"` | `"SRadish2.conf"` |

`MainSystem.dll` differs from Summer Radish 2's only in 69 bytes of
`MainSystem` (`0x100014a0`), besides the build date and PDB path, so every
function keeps its address (`MainSystem_CreateWindow` `0x100010e0`,
`FileSystem_SetPackKey` `0x100031d0`, message `0x19`). The difference is the
order of the disc check. Summer Radish 2's skips the whole check when +0x1C
is 0. LOST-M's always reads `CurrentDiscNo` (and exits without it) and
always asks the disc module (`Disc_Check` `0x100032a0`, module message 1);
+0x1C only decides whether a failed check loops on the `InsertStartDisc`
prompt (`Disc_Wait` `0x10003250`, message 0). With the root loader's 0, the
game never asks for the disc.

### Packs

Same `.CMP` layout, LZ and stub, **a third key**:
`67 d8 16 28 21 05 50 0a 6c c3 89 71 db 5c 03 ce`, `BINARY` resource 109 of
`Lost-M.exe` (file offset `0x181a0`, as in `SummerRadish2.exe`). Checked on
all 5 647 members (`tests/lost_m_game_data.rs`): every member reads, every
LZ stream ends at its member's end, every unpacked index rebuilds byte for
byte, every pack rebuilds, every `+6` word is 0 and no pack holds a name
twice.

| Pack          | Members | Contents |
|---------------|--------:|----------|
| `GRAPHIC.cmp` |     644 | 118 `.BGD` and 287 `.CHR` (compressed), 170 `.CGD` (stored; the 22 of `CALENDAR/` compressed), 29 `ALPMASK/*.ALP`, 7 `.CMAP`, 11 `.TEXB` |
| `INI.cmp`     |      10 | `.INI` |
| `SCRIPT.cmp`  |     103 | `.XML` scripts |
| `SOUND.cmp`   |     449 | `.ogg` (stored) under `BGM/`, `BGM/INTORO/`, `SE/`, `SE/SR11/`, `SE/SR2/` |
| `VOICE.cmp`   |    4435 | `.ogg` (stored) in 73 folders |

### Patch packs

`PackGroup_Open` (`0x100035f0`) opens `<NAME>099` down to `<NAME>000` with
`Pack_New` (`0x100014d0`), which returns null when `Pack_Open`
(`0x10004160`) fails; a null patch pack is left out of the group and the
search goes on (`.CMP` first, then `.COM` of the same number). Only a
failing main pack fails the group. `pack::PackGroup` does the same.

Two patch packs ship:

* `GRAPHIC000.cmp`, 6 members: `c25a.CGD` (new), `ST_OTM01a.CHR`,
  `ST_SMS08a2.CHR`, `ST_SMS09a2.CHR` and `MODE/REPLAY.TEXB` (changed), and
  `MODE/CG.TEXB`, the same bytes as the main pack's `MODE/cg.TEXB`.
* `VOICE000.cmp` is the `0x6400`-byte stub alone, identical to the start of
  every pack: no member, index or footer. `Pack_Open` fails on it, so the
  engine skips it and VOICE is `VOICE.cmp` alone. `Pack::open` reports it as
  `PackError::StubOnly`.

| Group     | Names | From the patch | Differ from the main pack | Only in the patch |
|-----------|------:|---------------:|--------------------------:|-------------------|
| `GRAPHIC` |   645 |              6 |                         4 | `c25a.CGD` |
| `INI`     |    10 |              0 |                         0 | |
| `SCRIPT`  |   103 |              0 |                         0 | |
| `SOUND`   |   449 |              0 |                         0 | |
| `VOICE`   |  4435 |              0 |                         0 | |

### Pictures

Every GRAPHIC member, and the six of `GRAPHIC000.cmp`, decodes with the
妹でいこう！ decoders and passes the same checks as the other games
(`tests/lost_m_game_data.rs`):

| | Summer Radish 2 | ＬＯＳＴ−Ｍ |
|---|---|---|
| `.BGD` / `.CGD` / `.CHR` | 39 / 236 / 253 | 118 / 192 / 287 |
| `.CGD` without an animation block | none | none |
| animated parts | 311 (184 in events, 127 in sprites), characters 1-4 | 409 (130 in events, 279 in sprites), characters 3-6 and 8 |
| mouths | 3 frames | 3 frames |
| sprite parts outside the sprite | none | none |
| `.CMAP` / `.TEXB` | 11 / 18 | 7 / 11 |
| `.ALP` | 29 (`ALPMASK/`) | the same 29, byte for byte |
| picture sizes | 800x600, `EV10.CGD` 1200x600 | 800x600, no wider event |

Sprites without a mouth: `ST_KOZ*` (5), `ST_MPA01a`, and in the main pack
`ST_SMS08a2` and `ST_SMS09a2`, the only two of their character's 99 sprites
without one. `GRAPHIC000.cmp` fixes those two; every changed picture keeps
its size:

| Member | Changed pixels | Area (x, y to x, y) | What changes |
|---|--:|---|---|
| `ST_SMS08a2.CHR` | 484 | 101,115 to 122,136 | the mouth is cleared and a 22x22 mouth part (character 6) added |
| `ST_SMS09a2.CHR` | 440 | 101,116 to 122,135 | the same, 22x20 |
| `ST_OTM01a.CHR` | 26 515 | 30,0 to 388,562 | redrawn; same part (character 5) |
| `MODE/REPLAY.TEXB` | 6 731 | 150,2588 to 380,2644 | one strip of the 540x3012 replay sheet |
| `MODE/CG.TEXB` | 0 | | the main pack's `MODE/cg.TEXB`, byte for byte |
| `c25a.CGD` | | | new event, 800x600, shown twice in `20AYAKO` (before and after `c25`) |

### Sound

Every member of SOUND and VOICE is an `.ogg`, a whole Ogg Vorbis file
(libVorbis I 20030909, as Summer Radish 2) with the same checks as the other
games (one logical stream, pages in order with valid checksums up to the
member's last byte, beginning and end flagged), all 44 100 Hz. FFmpeg 8.1.2
decodes all 4 884 without an error. `VOICE000.cmp` holds none (see above).

| Pack / folder | Files | Channels |
|---|--:|--:|
| `SOUND/BGM/` | 21 | 2 |
| `SOUND/BGM/INTORO/` | 7 | 2 |
| `SOUND/SE/` | 182 / 31 | 1 / 2 |
| `SOUND/SE/SR11/` | 128 / 4 | 1 / 2 |
| `SOUND/SE/SR2/` | 1 / 75 | 1 / 2 |
| `VOICE/` (73 folders) | 4 435 | 1 |

`SE/SR2/` and `SE/SR11/` carry the sound effects of the two Summer Radish
games under their names there (Summer Radish 2's `SE/`, Summer Radish
Vacation!!'s flat `SOUND`), re-encoded at a nominal 96 kbit/s instead of 64:
no file is byte-identical, but every one has the same channels and length in
samples, except `SE/SR11/060.ogg` (194 596 samples; 1.1's `060.ogg` has
176 219 and its `60.ogg` 211 135).

### Scripts

`SCRIPT.cmp` holds 103 XML scripts in 1.1's layout (there is no
`SCRIPT000.cmp`); all come back byte for byte from `xml_script`, and none has
a statement outside a block. They hold 252 blocks and 24 345 function calls:
17 133 messages (4 875 voiced, 606 of them with a second voice for a renamed
hero, as in 1.1), 21 choices, 344 literal `JUMP`/`CALL` targets (157 without
a label: 62 `call "date"`, the chapter jumps and the 8 `jump "ending"`) and
one through a variable (`call FILE` in `REPLAY`, `FILE` being the replay
flag the replay screen returns). Every literal target names a script and a
label of the set. Three scripts show no text: `date` (the calendar picture of
`DATE`: `CALENDAR/dateblank` for 0, `CALENDAR/date01` to `date21`, 2 s),
`ending` (`ENDING/1` to `ENDING/9`, 10 s each, then `SETQUITCODE 1` and back
to `START`) and `START` (warning, logo, title menu).

The 21 choices: 20 in 14 story scripts (`0G` 3; `5G`, `10MEIKO2`,
`11B_MISAKO`, `13B_MEIKO` 2; `1G`, `2G`, `3G`, `6G`, `7G`, `8G`, `10G`,
`14MADOKA`, `15AYAKO` 1), and one in `REPLAY`: 1.1's uniform choice
(`クルセイダー`, `ランペルール`, `スク水`, setting `制服番号` and `EV制服`)
in a block `SELUNIORG` that nothing calls. `REPLAY` calls `::SELUNI`, a block
with `RETURN` alone.

There is no game module; every call is to a function of the stock modules,
the same as Summer Radish 2's (`xml_script::summer_radish2_signature`), and
fits its handler but for the slip both Summer Radish games have: 91
`WAITTIME` calls give the time as a `STR` (`"1000"` to `"3000"`, read with
`_wtol`). Calls 1.1 and Summer Radish 2 never make: `NAMEENTRY` and
`SETDEFAULTNAME` (the name entry of `START` and the default name of
`REPLAY`), and `QUAKEX 8, 4, 2` with `QUAKEY 8, 4, 2` in `10MEIKO` and
`QUAKEX 6, 4, 3` in `15MADOKA`.

`Fn_QUAKEX` (`Graphic.sdll` `0x100059d0`) and `Fn_QUAKEY` (`0x10005cd0`)
read three optional `INT`s, each 0 when missing: `pixels`, `times` and
`step_ms`. The step is scaled as a `FADEOUTBGM` fade is, by
`(1000 - s) / 500` with `s` the speed the host reports; when the step, the
times or the pixels come to 0, nothing happens. Otherwise the screen is
moved `times` times through the offsets (−pixels, 0), (0, 0), (+pixels, 0),
(0, 0) (`QUAKEY`: the same on y), holding each for one step
(`Graphic_SetScreenOffset` `0x10001290`, host message `0xb`). A click or a
quit ends it early, back at (0, 0). Like `WIPE` and `PLAYMOVIE`, both do nothing in
mode `0x8000` or more (a history replay; see "Pictures and wipes" under
1.1). `10MEIKO` shakes by 8 px on x, then on y, four
times each; `15MADOKA` by 6 px on x.

| Function | Calls | | Function | Calls |
|---|--:|---|---|--:|
| `MESSAGE` | 17 133 | | `WAITSE` | 177 |
| `WIPE` | 2 647 | | `ERASECHAR` | 163 |
| `LOADCHAR` | 1 398 | | `WAITTIME` | 101 |
| `LOADBACK` | 987 | | `STOPBGM`, `STOPSE` | 42, 11 |
| `PLAYSE` | 727 | | `SELECT` | 21 |
| `PLAYBGM` | 453 | | `QUAKEX`, `QUAKEY` | 2, 1 |
| `LOADEVENT` | 237 | | `PLAYMOVIE`, `MESSWINDOW`, `SETQUITCODE` | 2 each |
| `FADEOUTBGM` | 233 | | `NAMEENTRY`, `SETDEFAULTNAME`, `EASYTITLE`, `EASY…MODE` (3) | 1 each |

Picture suffixes come from constants and from `HAIR円`, `HAIR操子` and
`HAIR美沙子`, which `Config.sdll` sets to `0x10000` (the `_h` picture) or 0
as in Summer Radish 2 (`SAVE\GLOBAL.DAT` holds 65 536 for all three); both
pictures of each are members, and so is every one of the 2 697 pictures the
scripts name. Every sound is a member but two:

- `SE/200`, played in `20MISAKO` and its replay copy `REP006` (`SE/199` and
  `SE/201` are members).
- The logo voices of `START`: after the `TITLE/OverFlow` picture, an `IF`
  picks `SE/LOGO_ALL`, `_MISAKO`, `_AYAKO`, `_MADOKA` or `_MEI` by the global
  `ロゴ表示`, but its first test is `ロゴ表示 == ロゴ表示`, always true, so
  `SE/LOGO_ALL` is asked for at every start; none of the five is in
  `SOUND.cmp`. As in Summer Radish 2, what `Sound.sdll` does with a missing
  name is not traced.

Tests: `lost_m_every_script_parses_and_writes_back`,
`lost_m_scripts_follow_the_engine`, `lost_m_function_calls_fit_their_handlers`.

### Text

As in 1.1, `text.rs` exports the messages and choices: 17 133 messages and
44 choices (the options of the 21 `SELECT`s, `SELUNIORG`'s included) from
the 100 scripts that show text. `vntools ms text export` and `check` given
`SCRIPT.cmp` write and check one PO file per script. An identity
translation gives every script back byte for byte, and a full one reads
back with the same entries; no option names a local. Test
`lost_m_text_exports_and_applies`.

Unlike the Summer Radish games, the text names the hero, as the name entry
of `START` lets the player rename him (see "The hero's name" under 1.1):
`U+F8F0` (`PlayerName00`, family name) 21 times and `U+F8F1`
(`PlayerName01`, given name) 607 times, in 619 messages (3 hold both, as
`\u{f8f0}\u{f8f1}君`); none names a reading. The PO files write them `*0`
and `*1`, and `check` reports a translation that loses one. The defaults
come from `CONFIG.INI` `[Player]`, in the `@` form rather than hex:
`PlayerName00 = @遠野`, `PlayerName01 = @周平`, `PlayerName02 = @とおの`,
`PlayerName03 = @しゅうへい`.

Every voiced message that names the hero (603) has a take for a renamed
hero (message argument 6), and the 16 that name him without a voice are
the hero's own lines and the narration. Three more messages have such a
take though their text does not name him, as the voice says his name past
the written line: `13B_MEIKO/096` (`よかった！ありがとう！`), `5G/144`
(`……私、神崎円は誓います！神崎哲平と………`) and `7G/174`
(`土産を選ぶのも、苦労するよ……ハハハ。`). That makes the 606 of
"Scripts". Test `lost_m_messages_that_name_the_hero`.

### Profiles and saves

The 1.1 readers handle every file (`ini::Profile`, `xml_save`); tests
`lost_m_profiles_read_and_rebuild` and `lost_m_saves_parse_and_rebuild`.

`INI.cmp` holds the ten profiles of Summer Radish 2 (`DEBUG.INI` still names
that game's heroines); there is no `INI000.cmp`. Each is written back byte
for byte.

| Profile | Count | Notes |
|---|---|---|
| `CONFIG.INI` | | `ProfileName = SAVE\LOAST-M.INI` (the game's spelling), `EasyConfigINI = @INI/EASYCONFIG.INI`, `Info = ＬＯＳＴ－Ｍ\Version 1.0`; `[Player]` defaults (see "Text") |
| `CGMODE.INI` | `CGMAX` 53 | 125 pictures, all in `GRAPHIC`, no missing key |
| `REPLAYMODE.INI` | `REPLAYMAX` 24 | |
| `SOUNDMODE.INI` | `SOUNDMAX` 18, `TITLEMAX` 18 | |
| `EASYTITLE.INI` | `TITLEMAX` 1 | |
| `EASYSAVELOAD.INI` | `PAGEMAX` 5, `BASEMAX` 10 | five pages of ten slots |
| `EASYCONFIG.INI` | `GROUPMAX` 9 | |

`ENGINE.INI` (the same file in the root and in `Orig\`) is a plain UTF-16
profile like Summer Radish 2's and loads the same eleven modules with
NameEntry in the place of the game module: Graphic, Message, Sound,
Config, PopupMenu, EasyConfig, EasySelect, EasyTitle, EasySaveLoad,
NameEntry, EasyOmakeMode. `SAVE\LOAST-M.INI`, written by the engine, comes
back byte for byte through the engine's writer (`to_engine_bytes`).

`SAVE\GLOBAL.DAT` keeps, as in Summer Radish 2, the hero's four names (the
`[Player]` defaults without the `@`), `ロゴ表示` and `初回起動` (set by
`Engine.sdll`, see "Scripts"), one flag table per script read, and
`HAIR円`, `HAIR操子`, `HAIR美沙子`: `Config.sdll` sets them to `0x10000`
from `CHRnnnCgFlag = 32769` of characters 4 to 6, the value both
`CONFIG.INI` `[Char]` and the profile's `[CharConfig]` hold, so the events
and characters of those three load their `_H` pictures. The other globals
are the game's unlocks: `CGnnnn` (pictures seen), `rep000`..`rep023` (the
24 replay scenes), `cAyako`, `cMadoka`, `cMeiko`, `cMisako`, `clear` and
`clear2`. A complete save (129 globals, 75 flag tables) and three local
saves, one per page (slots 0, 10 and 20, the last past the first choice),
are rebuilt byte for byte; every place and `RESOURCE` they record is in
`SCRIPT.cmp`, and each slot's title (date and time) and comment (the first
text of the last `RESOURCE`) in the profile are what `EasySaveLoad.sdll`
writes.

#### The CG mode never fills

A script sets `CGnnnn = 1` just before the `LOADEVENT` of the picture (90
flags, some for a picture and its variants). `CGMODE.INI` reads 96 flags for
its 125 pictures, some named with the `_h` the scripts add through
`HAIR<name>`. Eight of those pictures are in `GRAPHIC.cmp` but no script
shows them or sets their flag, so the CG mode stops at 117 of 125; the
complete save holds exactly the 90 flags the scripts set. Test
`lost_m_cg_mode_against_the_scripts`.

| Picture | Flag |
|---|---|
| `c27a` | `CG0035` |
| `c32a` | `CG0145` |
| `c59c`, `c59d`, `c59f` | `CG0076`, `CG0077`, `CG0079` |
| `c60f` | `CG0087` |
| `c62` | `CG0094` |
| `c63b` | `CG0197` |

Two flags are set but never read: `17B_AYAKO` (and its replay `rep009`)
shows `c41` after `CG0065` where `11B_MISAKO` uses `CG0054`, the one the
mode reads, so seen on that route alone `c41` stays locked; `13B_MEIKO`
(`rep022`, `rep023`) sets `CG0086` for `c60e`, which the mode does not list.

### Movies

Two plain MPEG-1 program streams outside the packs, read unchanged by the
`mpeg1` crate (test `lost_m_movies_read`). `0G.XML` plays `opening.mpg` after
its last message, before it jumps to `1G`; the title menu plays
`spmovie.mpg` for its `_SPMOVIE` button, with the music stopped first.

| | `opening.mpg` | `spmovie.mpg` |
|---|---|---|
| Packs, mux rate | 38 747, 801 650 bytes/s | 28 796, 1 047 300 bytes/s |
| `0xE0` video | 640×480, 29.97 fps, 2 957 pictures (173 I, 835 P, 1 949 B) in 173 groups, 98.7 s | 640×480, 24 fps, 1 347 pictures (75 I, 375 P, 897 B) in 75 groups, 56.1 s |
| `0xC0` audio | Layer II, 44 100 Hz stereo, 320 kbit/s, 3 778 frames | Layer II, 44 100 Hz stereo, 256 kbit/s, 2 149 frames |
| `0xBE` padding | 127 packets | 97 packets |

The sound of `opening.mpg` ends with one byte past its last whole frame;
FFmpeg reports it as invalid data, and both decoders drop it. Compared with
FFmpeg 8.1.2 (`-idct int`, the `mpeg1` reference test): `opening.mpg`
723 723 of 1 362 585 600 picture samples (0.053 %) differ, by at most 2,
worst frame 70.5 dB; `spmovie.mpg` 143 862 of 620 697 600 (0.023 %), by
at most 2, worst frame 80.3 dB. The sound differs by at most 8.7·10⁻⁷
(opening) and 7.7·10⁻⁷ (spmovie). Playback is Summer Radish Vacation!!
1.1's (the same `Graphic.sdll`, `Movie.mod` and `GObj_Movie.mod`).

### Screens

With no game module, the game runs on the stock screens as the INIs set
them up (same modules as Summer Radish 2; `START.XML` calls them):

- Title (`EASYTITLE.INI`, one screen, eight buttons): `START`, `LOAD`,
  `CONFIG` and `EXIT` always; `_CG`, `_REPLAY`, `_SOUND` and `_SPMOVIE`
  (the extras) only once `$clear` is set, which `ending.XML` does at the
  end of every route. `START` runs `NAMEENTRY` and starts at `0G`.
  `START` also computes `clear2` (all four `cMisako`, `cAyako`,
  `cMadoka`, `cMeiko` route flags) and a local `clearFLG`, which nothing
  reads.
- CG mode (`CGMODE.INI`): see "The CG mode never fills".
- Sound mode (`SOUNDMODE.INI`): 18 tracks, `LM01` to `LM17` and
  `SleepInMyLove_Full`, none behind a flag.
- Replay mode (`REPLAYMODE.INI`, music `LM01`): 24 scenes, `rep000` to
  `rep023`, each its own script behind the global of the same name. Every
  flag is set by one story script (`13B_MEIKO` sets four, `rep020` to
  `rep023`). `REPLAY.XML` runs the chosen script through `SELUNI`, an
  empty block (Summer Radish 2's uniform choice, `SELUNIORG`, is left but
  never called).
- Save and load (`EASYSAVELOAD.INI`): five pages of ten slots; settings
  (`EASYCONFIG.INI`): nine groups.

Every `GRAPHIC/` path of these INIs and of `MESSAGE.INI` (26) is a member.

### Asset census

The game test `lost_m_asset_census` sets every name the scripts and the
INIs ask for against the members as `PackGroup` reads them (the patch pack
first; names compared in upper case), as for Summer Radish 2 ("Asset
census" there), with no game module to add: the wipe masks (27 of the 29
members), the 125 CG mode pictures, the 19 tracks of the sound and replay
modes, the 24 replay scripts. Every picture and sound is a member but
`SE/200` and the five `SE/LOGO_*` (see "Scripts").

Voices: 4 875 of the 17 133 messages name a take. Per text colour set
(`CHRnnn` of `CONFIG.INI`):

| Set | Speaker | With a file | Without |
|--:|---|--:|--:|
| 1 | 周平 (the hero) | 0 | 1 |
| 2 | モノローグ | 0 | 2 |
| 3 | 芽衣子 | 972 | 1 |
| 4 | 円 | 1 038 | 0 |
| 5 | 操子 | 995 | 0 |
| 6 | 美沙子 | 1 364 | 2 |
| 7 | 孝蔵 | 0 | 226 |
| 8 | その他 | 1 | 273 |

孝蔵 and the other speakers name a take on every line but were not
recorded (`5G/014` is the one file). The seven other lines without a file:
the hero `3G/108`, the monologue `6G/101` and `21MISAKO_008` (`_` for `/`;
there is no `008` take either), 芽衣子 `13B_MISAKO/E_004`, and 美沙子
`20MISAKO/500` and `502`, named only by the replay `REP006`. A missing
voice is silent.

Members nothing names:

- `GRAPHIC` (199): masks `0029` and `0030`; 40 time-of-day variants of
  backgrounds (`BG03` entirely; `_0`, `_1` or `_2` of 24 others); 21 event
  pictures that neither the scripts nor the CG mode name: `c02a`, `c21`,
  `c21a`, `c60a`, `c60c`, `c60g` to `c60i`, `c62b` to `c62d`, `c62f`,
  `c62h`, `c87`, `c87a`, `c87c`, `c87d`, and the `_h` pictures of `c27a`,
  `c43`, `c49`, `c49a` (on top of the eight of "The CG mode never fills");
  136 sprites (`KMS` 42, `MAD` 19, `MEK` 8, `MPA` 1, `SMS` 66), mostly `d` and
  `e` poses and their `_h`.
- `SOUND` (223): all 76 of `SE/SR2/` and 131 of the 132 of `SE/SR11/` (the
  Summer Radish effects; only `SR11/149` plays), and 16 of the game's own
  (`SE/1B`, `16B`, `32`, `32B`, `58`, `60B`, `86`, `87`, `118B`, `122`,
  `141`, `142`, `142B`, `145`, `167`, `191B`).
- `VOICE` (10): `13B_MISAKO/003`, `17B_MISAKO/030`, `21AYAKO/094B`,
  `5G/086B`, `5G/154`, `7G/020B`, `9MADOKA/008`, `9MEIKO/062`, `064`,
  `066`.
