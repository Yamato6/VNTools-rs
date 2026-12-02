# Large PonPon data formats

Large PonPon (らーじPonPon, Overflow, 1999-11-26) is Overflow's first game.
Its engine is the ancestor of OverflowADV2 (`../overflow-adv2/FORMATS.md`):
the C++ classes carry a `GC` prefix (`GCPackFile`, `GCPackFileIndex`,
`GCFiles`, `GCMidi`) and several asset extensions are shared with ADV2
(`.OBJ`, `.CRGB`, `.CHAR`, `.ALPF`, `.ALPM`, `.ADP4`), but the pack container
is different and all code lives in `MAIN.EXE` (no CPU helper DLLs).

Legend: ✅ confirmed in the executable, 🔶 inferred from the data only.

Addresses are for `MAIN.EXE` 1.01I (167 936 bytes,
SHA-256 `2eb0bcfd7d2a80868d17cada10c88a23b693b2a79f1d4eb7a2e945c8a66de7ba`).

## Install layout

| Path | Contents |
|------|----------|
| `MAIN.EXE` | engine (MSVC, Win32) |
| `MAINSYS.INI` | config (`[ConfigData]` `ConfigNN`), player names, sound devices, save slot captions, 21 font slots (`FontNameNN`/`FontSizeNN`/`FontColorNN`) |
| `PACK\SCRIPT.DAT` | `.OBJ` scripts |
| `PACK\GRAPHIC.DAT` | images and animations |
| `PACK\SOUND.DAT` | `.ADP4` voice/effects, `.SMFD` MIDI music |
| `SAVEDATA\SAVEDATAnn.DAT` | save slots 00-19 and 99, 1568 bytes each |

The registry key `HKCU\Software\Overflow\L_PONPON` value `InstallTYPE`
selects where `GRAPHIC.DAT` and `SOUND.DAT` are read from (1 = hard disk,
2 = CD path) ✅ (`WinMainBody`, `0x413260`).

## `MAINSYS.INI` ✅

Read by `Ini_LoadMainSys` (`0x413a30`), Shift-JIS; `src/ini.rs` follows it.

* `[ConfigData]`: `ConfigNN` goes to `u16` slot NN of the config block
  (`*0x8ebea8`). Only the slots of five groups are read: `BaseMax1`
  slots from 0, `BaseMax2` from 16, `BaseMax3` from 32, `BaseMax4` from 48,
  `BaseMax5` from 56. `Config33` is read on its own (default 1).
* `[NameData]` `Max`, `NameNN`: 32-byte buffers. Shipped: `伊能`, `歩`,
  `いのう`, `あゆむ` (the hero's family name, given name, and readings).
* `[FontData]` `Max`, `FontNameNN`, `FontSizeNN` (default 400; a GDI weight),
  `FontColorNN` (default `00FFFFFF`; hex digits 2–7, parsed without checks).
* `[SoundDevice]` `WaveDevice`, `MidiDevice`.
* `[SaveData]` `DataMax`, then per slot `SaveTimeNN`, `SaveTextNN`,
  `SaveName0NN`–`SaveName3NN` (the four names when saved), and
  `SaveTime99` for the automatic slot.

`ConfigNN` slots with a known effect (from the code that reads them; the
others are options of the original settings dialog):

| Slot | Shipped | Read by | Meaning |
|---|---|---|---|
| 03 | 1 | `MsgWin_Update` | auto mode waits for the voice to end (0 = do not wait) |
| 04 | 3 | `Cmd_Transition`, `0x4010f0`, `0x402ff0` | effect speed: durations use 3 − value steps; 0 skips effects |
| 05 | 0 | `0x40e7c0`, `0x4147e0` | 🔶 full screen (toggled with Alt+Enter) |
| 17 | 1 | `0x406d00`, `0x4072c0` … | 🔶 message window option (read by the window drawing code) |
| 20 | 1 | `MsgWin_Update` | 🔶 move the mouse pointer onto the choices |
| 21 | 192 | `MsgWin_Update`, `Cmd_PlayAdp4`, `Cmd_PlayPchr` | voice volume (0 = off; × 0x101 for `waveOutSetVolume`) |
| 22 | 192 | `MsgWin_Update` | volume of voices flagged by `voice` (sound effects) |
| 23 | 160 | `Cmd_PlaySmfd`, `0x408fb0` | music volume (0 = no music) |
| 56–63 | 1 | `MsgWin_Update` | voice on/off for characters 2–9 (`voice_char`) |

The text speed is not a setting: the base delay per glyph is 80 ms
(`+0x750`, set in the window constructor `0x4047e0`), scaled by `03xx`.

## Pack archives (`*.DAT`) ✅

`GCPackFileIndex::OpenPackFile` (`0x4178f0`) reads word 0, then loads
`word0 * 512` bytes as the index. `GCPackFile::Find` (`0x417440`) looks a name
up, and `GCPackFile::OpenFile` (`0x417680`, `0x417750` for a caller-owned
buffer) reads the member. All offsets are in 512-byte sectors.

```text
0x000  u32       index size in sectors (also the first data sector)
0x004  u32[255]  bucket table: word k = byte offset of the first entry whose
                 key byte 0 is >= k; Find scans entries from word k to word k+1
0x400  entry[]   sorted by key, 16 bytes each:
                   +0x0  key[12]
                   +0xC  u32 first sector of the member
       sentinel  key FF x 12, sector = end of the pack
```

Member size = next entry's sector − this sector, so members are padded to a
whole sector; the formats inside carry their own length. Members are stored
as is (no compression or encryption at pack level). Bytes after the sentinel
up to the end of the index are leftover garbage.

### Key encoding

Each character `c` becomes the 6-bit code `(c - 0x20) & 0x3F`. The base name
(up to the first `.`, max 12 characters) and the extension (max 4) are padded
with code 0 and packed four codes per 24-bit big-endian group: three groups
for the name, one for the extension. Matching is exact, so it is
case-sensitive; every shipped name is uppercase.

Example: `BGMMODE.OBJ` → `8a 7b 6d | be 49 40 | 00 00 00 | be 2a 80`.

### Large PonPon contents

| Pack | Members | By extension |
|------|---------|--------------|
| SCRIPT.DAT | 241 | `.OBJ` 241 |
| GRAPHIC.DAT | 703 | `.CANM` 251, `.CRGB` 232, `.CHAR` 111, `.BGD` 76, `.PCHR` 11, `.ALPF` 7, `.ALPM` 5, `.P256` 4, `.PRGB` 4, `.ICON` 2 |
| SOUND.DAT | 4400 | `.ADP4` 4385, `.SMFD` 15 |

## Graphics ✅

The screen is 800 × 600, 24-bit, bottom-up (a DIB section). Script
commands load each kind of picture into its own layer: `.BGD` background
(`Cmd_LoadBgd`, `0x40a2c0`), `.CRGB` event CG (`Cmd_LoadCrgb`, `0x409fb0`;
`0x40a100` appends `_H`, `_P` or `_HP` to the name for variants), up to two
`.CHAR` sprites (`Cmd_LoadChar`, `0x40a410`; the name `@` clears the slot),
and a `.CANM` overlay per layer (`Cmd_LoadCanm`, `0x40a840`).
`0x40a9c0` composes them.

| Extension | Count | Codec | Size |
|---|---|---|---|
| `.CRGB` | 232 | ADV2 `.crgb` (`0x411d20`) | 800 × 600 |
| `.BGD` | 76 | ADV2 `.crgb` (same routine) | 800 × 600 |
| `.CHAR` | 111 | ADV2 `.char` | 800 × 600 |
| `.PCHR` | 11 (50 frames) | frame table of `.char` | 800 × 600 |
| `.ICON` | 2 (16 frames) | frame table of `.char` | 32 × 32 |
| `.CANM` | 251 (785 frames) | own format, below | per track |
| `.PRGB` | 4 (190 frames) | frame table of raw BGR | per frame |
| `.P256` | 4 (324 records) | palettised, below | 150 × 112 |
| `.ALPF` | 7 | raw 8-bit | 200 × 150 |
| `.ALPM` | 5 | raw 8-bit | 800 × 600 |

All 1 796 pictures and frames decode (`tests/game_data.rs`).

### Codecs shared with ADV2

* `.CRGB`/`.BGD`: same command stream as ADV2 `LoadRgb`; the delta table
  is built at `0x411c60` with the same formula. Every file decodes to
  exactly 480 000 pixels.
* `.CHAR`: same commands as ADV2 `DecodeChr`. Three draw routines are
  picked by the display setting: `0x411df0` (alpha ≥ `0x40` drawn opaque,
  the rest skipped), `0x411f30` (five levels, thresholds `0x1A, 0x34,
  0x4D, 0x67`) and `0x416a10` (MMX, weight tables at `0x58b9c8`).
  `DrawChar` (`0x416b70`) places the sprite at a script-given (x, y):
  negative x clips columns, positive y skips rows of the stream. The
  stream always holds 600 rows of 800 pixels.

### Frame tables (`.PCHR`, `.ICON`, `.PRGB`)

```text
u32 count
u32 offset[count]   from the start of the file
frames ...          each runs to the next offset
```

* `.PCHR` (`Cmd_PlayPchr`, `0x40a5d0`): full-screen `.char` frames shown
  one after another (script arguments: flags, x, y, repeat count, name, and
  an optional `.ADP4` sound played with it). Frames change every 125 ms
  (`0x408fb0`, state `0xa502`).
* `.ICON` (`0x407cd0`, drawn by `0x4072c0` / `0x407420`): the message
  window's 8-frame waiting icons, `.char` at 32 × 32 (stride 96 bytes).
* `.PRGB` (`FUN_00401bb0`, drawn by `DrawPrgbFrame` `0x401c50`): each frame
  is `u16 width, u16 height`, then `width × height` `B, G, R` pixels, rows
  **top-down**, sometimes followed by padding. Buttons and menu art
  (`TITLEPACK`, `PACKCGMD`, `PACKMAP`, `PACKHART`).

### `.P256` (`DrawP256Thumb`, `0x401da0`)

CG-gallery thumbnails, `CGMODE01`–`05` (the EXE asks for 05; the pack has
01–04). Back-to-back `0x45A0`-byte records, 81 per file (20 thumbnails × 4
states + 1):

```text
+0x000  u8[256]      grey level per index (drawn when not selected)
+0x100  u8[256][3]   B, G, R per index (drawn when selected)
+0x400  u8[112][150] indices, rows top-down
```

### `.CANM` (`Canm_SetupTracks`, `0x411090`)

Four 16-byte track headers, then frame data:

```text
+0x0  u16 x, u16 y, u16 width, u16 height   screen rectangle
+0x8  u8  kind        0 = unused; 1 = animated eyes/mouth, 3 = mosaic patch (data)
+0x9  u8  ?           2 in every file
+0xA  u8  frames
+0xC  u32 offset      first frame, from the start of the file
```

A frame is `width × height` pixels of `A, B, G, R`, rows bottom-up; frames
of a track follow each other (`width × height × 4` bytes apart). Opacity is
`A / 128` (`0x80` opaque): the MMX path (`0x411210`) indexes the weight
table one slot lower than for `.char`, and the five-level path (`0x4112c0`)
uses thresholds `0x1B, 0x35, 0x4E, 0x68`. When loaded, the engine blends
every frame against the layer underneath once, in place, turning it into
3-byte pixels; drawing then only copies.

Check: frame 0 of track 0 of `ATHR3AEV.CANM` equals the same rectangle of
`ATHR3A.CRGB` pixel for pixel.

## Audio

### `.ADP4` ✅

Same file format and decoder as ADV2 `.adp4` (`Adp4_DecodeRuns`,
`0x417ce0`): the delta and state tables at `0x422080` / `0x423680` are
byte-identical to `PMAIL.EXE` `0x44cff8` / `0x44e5f8`; run flags, lengths
(`0x417cb0`), XOR key and the −32 767 clamp match. Playback differs:
`GCWave_Open` (`0x418130`) opens `waveOut` as **22 050 Hz, 16-bit mono**.
Voices and effects both live in `SOUND.DAT` (4 385 files); all decode.

The player also flags each 2 205-sample block as loud (|sample| > 64) for
lip-sync (`0x418060`).

### `.SMFD` ✅

MIDI music for `GCMidi` (`GCMidi_Play`, `0x4159f0`; `Cmd_PlaySmfd`,
`0x40ac10`). `GCMidi_Play` sets the time division from the first `u16`
(`MIDIPROP_TIMEDIV`) and the tempo to 500 000 µs, then queues two
0x2000-byte stream buffers; `GCMidi_FillBuffer` (`0x415ed0`) refills one
each time the `MOM_DONE` callback `GCMidi_OnBufferDone` (`0x415e50`)
returns it. Both are reached only through the callback pointer, so
Ghidra's auto-analysis misses them (`re/ghidra/LppDefineCommands.java`
defines them).

```text
u16 division                 480 in every file
event:
  delta    0nnnnnnn, or 1nnnnnnn nnnnnnnn (15 bits, big-endian)
  status   always present (no running status)
  80..BF   channel message, 2 data bytes
  C0..DF   channel message, 1 data byte
  E0..EF   channel message, 2 data bytes
  F0       no data; its delta is added to the next event (never used)
  F1       tempo (MEVT_TEMPO): 1 high byte, then a little-endian u16
  F2..FF   end of track (the files use FF); sector padding follows
```

The tempo byte order gives round values in every file (135, 90, 152 BPM
…); reading it big-endian, as this crate did before, gave 150.8, 90.6,
133.9.

Playback details from the same functions:

* On each start the filler first sends GM System On (`F0 7E 7F 09 01 F7`,
  a 6-byte `MEVT_LONGMSG`).
* At the end marker, with the loop flag set (`play_music`'s second
  argument), reading restarts at the first event and the end's delta is
  dropped; otherwise the stream stops.
* `play_music` with the name that is already playing does nothing; with
  music turned off in the settings (`+0x2e` of the config block) it does
  nothing either.
* Volume and fades use `midiOutSetVolume`. `GCMidi_StartFade` (`0x415cf0`)
  fades out over 1 000, 2 000, 4 000, 500 or 250 ms for codes 0, 1, 2, −1,
  −2; `GCMidi_StepFade` (`0x415da0`) lowers the volume linearly and stops
  at 0.

`vntools lpp extract --convert` writes them as format-0 Standard MIDI
Files.

## Scripts (`.OBJ`) ✅ (bytecode, commands; command meanings partly 🔶)

Byte-coded programs with no header; execution starts at offset 0. This VM
is unrelated to ADV2's `u32` instruction set. Interpreter: `Vm_Step`
(`0x412160`, one instruction per call). Implementation: `src/script.rs`;
all 241 scripts (124 132 instructions, 11 651 texts) parse
(`tests/game_data.rs`), and `vntools lpp disasm` prints them.

Since members are sector-padded, the code is found by following control
flow from offset 0; what no path reaches is padding. One jump leaves the
code: `COM_COM1.OBJ` `jf 0x918` targets the first padding byte (an opcode
with no handler); it should never be taken.

### Start-up and script calls

`DEFINE.OBJ` runs first in its own frame (`0x408d00`…`0x408ea5`) until its
`end`; it defines the 67 global subroutines the other scripts call with
`gosub`. Then `TITLE.OBJ` (or `START.OBJ` on later loads,
`Script_LoadTitleOrStart` `0x409710`) runs in frame 0. Frames are `0xCC`
bytes at `0x427d38` (`+0` code, `+4` pc, `+8` subroutine depth, `+0x8C`
return stack). `goto_script` (`F0`) replaces the current frame's code,
`call_script` (`F1`) pushes a frame, and `end` (`00`) pops it
(`0x409960`; at depth 0 it is a fatal error).

### Encodings

* **Number** (`Vm_ReadNumber`, `0x4128b0`): `0nnnnnnn` = 0–127, else
  `1sLLvvvv` + `LL` bytes (big-endian), `s` = negative.
* **Value argument** (`Vm_ReadValue`, `0x412bc0`): tag `44` + number, or
  tag `04` + expression; another tag reads as 0 (never used).
* **File name** (`Vm_ReadName`, `0x4096d0`): number *n*, then *n* bytes
  XORed with `0x5A, 0x59, 0x58…`; the pack lookup adds the extension.
* **Text** (`Vm_ReadText`, `0x409680`): number *n*, then *n*/2 `u16`
  words XORed with `0x5A5A, 0x5A5B…`. Words (`Text_Layout`, `0x4069d0`;
  *p* = low byte − 0x80; markup names as written by `vntools`):

| Word | Markup | Meaning |
|---|---|---|
| `0000`–`00FF` | | single-byte character |
| `01xx` | `{font p}` | ✅ colour: the glyph is drawn in `FontColorNN` *p* (byte 7, from `+0x700`) |
| `02xx` | `{spacing p}` | ✅ character size, the GDI font height (`+0x6f4`): 0 → 28 px; 1…50 → 28·(50+p)/50; > 50 → 28·p/25; −50…−1 → 28·(100+p)/100; < −50 → 700/−p |
| `03xx` | `{offset p}` | ✅ typing speed of the following glyphs (`+0xc`, from `+0x6fc`): delay per glyph = base · 100 / (100 − 9*p*) for *p* < 0, base · (100 + 9*p*) / 100 for *p* > 0 |
| `04xx` | `{pause p}` | ✅ writes *|p|* × 100 into the previous glyph's `+0xc`. *p* > 0 also sets bit 7 of its byte 15: a pause of *p* × 100 ms after it. *p* < 0 only changes that glyph's speed value (as `03xx` would) |
| `05xx` | `{effect p}` | ✅ font slot (`+0x704`): `MAINSYS.INI` `FontNameNN`, `FontSizeNN` (a weight) and `FontColorNN` |
| `06xx`–`10xx` | `{name p}` | ✅ insert name *p* (up to 16 characters; table `0x8c7bf0`, 16 `u16` per name); `{name 1}` is the hero |
| `11xx` *w* | `{namechar p w}` | ✅ character *w* of name *p* (nothing if it is 0) |
| `1200`+ | | Shift-JIS character, lead byte high |

  Each character becomes a 16-byte glyph record (`0x406740`): advance
  width (byte 4, from `0x416480`), size (byte 5), byte 7 (`01xx`), the
  character (`+8`), signed size (`+0xa`), `03xx` (`+0xc`), font slot
  (`+0xe`), flags (byte 15: bit 0 = last glyph, bit 1 = line end, bit 7 =
  pause). The font is recreated when the size or slot changes.

  The message window is a state machine, `MsgWin_Update` (`0x404a10`,
  state at `+8`):

  * State 0 (page start) stores the page's voice record: the `voice`
    name, its flag, and the current `voice_char` value. The voice is
    loaded and played when the flag is set, or when the `voice_char`
    value *k* is 2–9 and `Config(54+k)` (`Config56`–`Config63`) is on.
    Volume: `Config22` for flagged voices, `Config21` otherwise (× 0x101
    for `waveOutSetVolume`). So the `voice` flag means "always play" (the
    10 uses are sound effects such as `SE904`), and `voice_char` 0–1
    (narration, the hero) is never voiced without it.
  * State `0x5a` draws the speaker name: font slot 8, size 28, from
    x = 48, in `FontColor08`.
  * State 200 draws one glyph at (`+0`, `+2` + line y) in the colour of
    its byte 7, then waits the glyph's delay (`+0x750` base, scaled by
    `+0xc` as above) before the next one. Skipping (`0x4255cf`, `0x4255d1`
    with the read flag, a click) draws without waiting.
  * A glyph with bit 1 (line end) moves down by its line height + 4; if
    the next line would pass y = 128 the page is full: state 300 waits for
    a click (wait icon frame 3, or 7 in auto mode), then clears the area
    and continues.
  * Bit 0 (last glyph) leads to state 1000/`0x3e9`: the page-end wait,
    with the icon animated over frames `0x42134c` (5 frames, 100 ms each;
    +4 in auto mode). Auto mode (`+0x747`) moves on after `+0x74c` ms
    (half of it for a full page).

  `Msg_ShowPage` (`0x408000`) starts each page at size 28 and slot 0, lays
  out at most 0x200 glyphs and breaks lines at 656 px (advance = width + 1
  per glyph), moving up to three glyphs to the next line for kinsoku
  (`0x406820` checks characters that cannot start a line, `0x406930` those
  that cannot end one). A line is as tall as its largest glyph + 4 px.

### Expressions (`Vm_EvalExpr`, `0x412550`)

Postfix bytes ending with `00`: `40`–`43`, `08`, `09` + number push a
variable; `44` + number pushes a constant; operators `20 +`, `21 -`,
`22 *`, `23 /`, `24 &`, `25 |`, `26 ^`, `27 ||`, `28 &&`, `30 <`, `31 >`,
`32 <=`, `33 >=`, `34 ==`, `35 !=` (comparisons give −1 or 0). Other bytes
are skipped. The result is also written to `w0`.

### Variables (`Vars_Init`, `0x412be0`)

| Code | Prefix | Kind | Count | Saved |
|---|---|---|---|---|
| `40` | `f` | bit | 4 096 | yes |
| `41` | `c` | `i8` | 512 (shared with `b`) | yes |
| `42` | `b` | `u8` | 512 | yes |
| `43` | `w` | `i16`, clamped on store | 256 | yes |
| `08` | `t` | `u8` | 8 | no |
| `09` | `u` | `u16` | 64 | no |

`w0` holds the last expression result and `w1` the chosen option after
`choice_run`; `w2`–`w15` read engine values (`w2` from `0x4194ad`, others
−1). The first bytes of `b` hold the current script name (`0x40afe0`).

### Instructions (`< 0x80`)

| Op | Operands | Meaning |
|---|---|---|
| `00` | | `end`: return to the calling script |
| `01` | *n* | jump to op + 1 + *n* |
| `02` / `03` | *n*, expr | jump if non-zero / zero |
| `04` | expr | evaluate |
| `0A` | | return from a subroutine |
| `12`–`15` | *v* | store `w0` into `f`/`c`/`b`/`w` *v* |
| `52` | id, byte, *n* | define subroutine *id* at the next instruction; skip to op + 3 + *n*. The byte (always 1) is skipped |
| `53` | id | call subroutine *id* (global table `0x8c670c`) |
| `54` | kind, start, count | clear variables |
| `60`–`63` / `64`–`67` | *v* | set `f`/`c`/`b`/`w` *v* to 0 / 1 |

Other opcodes below `0x80` are ignored by the engine (none appear).

### Commands (`≥ 0x80`)

Registered by `Game_RegisterCommands` (`0x408850`) into `0x8c690c`. `i` is a
value, `n` a file name, `t` a text. Meanings come from the handlers;
"(usage)" marks what was confirmed only from how the scripts use them.

| Op | Name | Args | Handler | Notes |
|---|---|---|---|---|
| `80` | text | t | `0x4099b0` | append to the page buffer |
| `81` | show_text | | `0x4099e0` | open the window if needed, lay out and show the page (`0x408000`) |
| `82` / `83` | window_on / window_off | | `0x409a50` / `0x409a90` | |
| `84` | speaker | t | `0x409aa0` | name plate (`0x4082a0`, 32 chars max); `" "` clears it |
| `85` | choice_clear | | `0x409b20` | window off, free the option list (`0x408340`) |
| `86` | choice_add | i i t | `0x409b40` | value, enabled, label (`0x408380`) |
| `87` | choice_run | i | `0x409b90` | the chosen value lands in `w1` (usage) |
| `88` | read_flag | i | `0x409bb0` | the page was read before; enables skipping (`0x408750`) |
| `89` | voice | n i | `0x409ad0` | `.ADP4` voice for the next page; flag 1 = play even when the character's voice is off (`Msg_SetVoice` `0x4082f0`) |
| `A0` | transition | i i | `0x409bd0` | effect, direction; loads `*.ALPF`/`ALPM` masks |
| `A1` | load_cg | n | `0x409fb0` | `.CRGB` |
| `A2` | load_bg | n | `0x40a2c0` | `.BGD` |
| `A3` | load_char | i n | `0x40a410` | slot, `.CHAR` (`@` clears) |
| `A4` | fill | i | `0x40a590` | fill the screen with a `0xRRGGBB` colour |
| `A5` | play_pchr | n i i i i n | `0x40a5d0` | name, flags, x, y, repeat, `.ADP4` (`@` = none) |
| `A6` | shake | i i i | `0x40a800` | dx, dy, count; alternates offsets every 125 ms |
| `A7` | load_cg_variant | n i i | `0x40a100` | adds `_H`/`_P`/`_HP` |
| `A8` | load_canm | i n | `0x40a840` | layer, `.CANM` |
| `A9` | redraw | | `0x40a9c0` | compose the layers |
| `AA` | canm_frame | i i i i | `0x40ab60` | target (0 = back buffer), layer, track kind, frame |
| `AB` | layer_pos | i i i | `0x40abe0` | layer, x, y |
| `C0` | play_music | n i | `0x40ac10` | `.SMFD`, loop |
| `C1` | stop_music | | `0x40ad70` | |
| `C2` | fade_music | i | `0x40ad90` | 0–4 → 1, 0.5, 2, 0.25, 4 s |
| `C4` | play_voice | n i | `0x40ae10` | `.ADP4` now |
| `C5` | stop_voice | | `0x40af80` | |
| `C6` | wait_voice | i | `0x40afb0` | wait for the sound to end (or a click) |
| `C7` | voice_char | i | `0x40afd0` | the speaking character for the next pages' voices: 2–9 are switched by `Config56`–`63`, 0–1 are never voiced (see the message window) |
| `F0` | goto_script | n | `0x40afe0` | |
| `F1` | call_script | n | `0x40b0e0` | |
| `F2` | wait | i i | `0x40b1f0` | milliseconds, flags (bit 0: no click skip, bit 7: until click) |
| `F3` | name_dialog | | `0x40b230` | dialog `0x71`: the four `[NameData]` names |
| `F4` | map | | `0x40b280` | map screen (`PACKMAP.PRGB`); choice in `w1` |
| `F5` | checkpoint | | `0x40b290` | snapshot variables and pc; saves resume after it |
| `F6` | allow_save | i | `0x40b2d0` | enables the save/load menu entries (dialogs `0x73`/`0x74`) |
| `F7` | has_saves | | `0x40b2f0` | `w1` = −1 if a save slot is in use |
| `F8` | load_dialog | | `0x40b320` | dialog `0x73` |
| `F9` | to_title | i | `0x40b370` | 0 also resets the variables |
| `FA` | heart_menu | i | `0x40b3d0` | heroine screen (`PACKHART.PRGB`, flags `f90`–`f94`) |
| `FB` | cg_mode | i | `0x40b3f0` | CG gallery (`0x4023a0`) |
| `FC` | title_menu | i | `0x40b410` | `TITLEPACK.PRGB` |
| `FD` | staff_roll | i | `0x40b430` | staff roll page *n* (`SROLL.OBJ`) |

Loading a save (`0x4097b0`) reads the script name from `b0`–`b15` and the
pc from bytes 16–19 of `b`, and refuses it unless the byte before that pc
is `F5`: games always resume right after a `checkpoint`.

### Translatable text and speakers

Texts are the `t` arguments of `text` (`80`), `speaker` (`84`) and
`choice_add` (`86`); 11 605 of them have characters (the rest are only
control codes, like the `{effect 10}{font 10}` that sets each
character's voice style). The speaker is chosen indirectly: a line is
preceded by `eval <n>`, `store w16`, `gosub 4`, and `DEFINE.OBJ`'s
subroutine 4 is a chain of `jf <next>, w16 <n> ==` blocks, each running
`speaker "【name】"`, a style `text` and `voice_char <k>`. `w16` = 1 is
narration (`speaker " "`), 10 the hero (`【{name 1}】`). Implementation:
`src/text.rs` (`Speakers`, `analyze`), used by `vntools lpp text`.

## Still to reverse

- `.CANM` byte 9 and the frame timing; `.PCHR` script flags.
- Save files (`Save_ReadSlot` `0x4150d0`: 0x1E-byte header, `u16`
  checksum, then the variable block; bytes 0x80–0x200 are OR-merged
  across slots) and the remaining `ConfigNN` meanings.
