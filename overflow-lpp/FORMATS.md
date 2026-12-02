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

### `.SMFD` 🔶

MIDI music for `GCMidi` (`GCMidi_Play`, `0x4159f0`; `Cmd_PlaySmfd`,
`0x40ac10`, with a loop flag). Confirmed: the first `u16` is the time
division (`MIDIPROP_TIMEDIV`), the starting tempo is 500 000 µs, and the
event data starts right after it. The routine that fills the stream
buffers has not been found (it runs from the window callback), so the event
encoding is inferred; all 15 files parse exactly to the end marker:

```text
u16 division                 480 in every file
event:
  delta    0nnnnnnn, or 1nnnnnnn nnnnnnnn (15 bits, big-endian)
  status   always present (no running status)
  8n..En   channel message: 2 data bytes (1 for Cn, Dn)
  F1       tempo, 3 bytes big-endian µs per quarter note
  FF       end of track; sector padding follows
```

`vntools lpp extract --convert` writes them as format-0 Standard MIDI
Files.

## Still to reverse

- Scripts: `.OBJ` bytecode, VM dispatch, engine functions.
- `.SMFD`: the buffer-filling routine, to confirm the event encoding.
- `.CANM` byte 9 and the frame timing; `.PCHR` script flags.
- Save files and `MAINSYS.INI` `ConfigNN` meanings.
