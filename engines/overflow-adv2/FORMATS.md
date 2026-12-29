# OverflowADV2 data formats

The packs, pictures, scripts and sound of OverflowADV2, and of its earlier
build 201.

| | |
|---|---|
| **Engine** | OverflowADV2 |
| **Games read** | Pure Mail, DVD release (`PMAIL.EXE`, 2006 build; data files from 2001); ぷれじゃ〜ボックス (Pleasure Box, 2001, build 201) |
| **Checked** | against the shipped files, unless marked **unverified** |

**What is where**

| Files | Format | Section | `vntools adv2` |
|---|---|---|---|
| `PACK\*.DAT` | packs | [Pack archives](#pack-archives-dat-), [LZSS](#lzss-decodelz-) | `info`, `list`, `extract` |
| `.crgb`, `.char`, `.anim`, `.img`, `.map`, `.rol`… | pictures | [Graphics](#graphics-) | `extract --png` |
| `.obj` | scripts | [Scripts](#scripts-obj--bytecode-engine-functions), [Engine functions (`sys`)](#engine-functions-sys) | `disasm` |
| the text in them | | [Translatable text](#translatable-text-) | `text` |
| `.adp4`, `.adps`, `.midd` | sound and music | [Audio](#audio-adp4-adps-midd-) | `extract --wav` |
| `MOVIE\*.AVI` | movies | [Video](#video--identified) | `vntools avi` |

**Only in build 201** (Pleasure Box): [packs](#build-201-packs-),
[pictures](#build-201-pleasure-box),
[engine functions](#engine-functions-of-build-201-pleasure-box-),
[save state](#build-201-save-state--pleasure-box) and
[extras](#pleasure-box-extras-).

**Marks.** ✅ understood and implemented · 🟡 partly understood · ❓ unknown.

* [Install layout](#install-layout)
* [CPU helper DLLs](#cpu-helper-dlls-)
* [LZSS (`DecodeLz`)](#lzss-decodelz-)
* [Pack archives (`*.DAT`)](#pack-archives-dat-)
* [Graphics](#graphics-)
* [Scripts (`.obj`)](#scripts-obj--bytecode-engine-functions)
* [Audio (`.adp4`, `.adps`, `.midd`)](#audio-adp4-adps-midd-)
* [Build 201 save state](#build-201-save-state--pleasure-box)
* [Video](#video--identified)
* [Pleasure Box extras](#pleasure-box-extras-)

## Install layout

```
PMAIL.EXE          engine (MSVC, Win32, DirectDraw era)
PMCFG.EXE          settings tool
OF_ADV2.INI        settings, section [OverflowADV2]
LOCPU.DLL          graphics/LZ helpers, plain x86
MMX.DLL            same exports, MMX build
SSE.DLL            same exports, SSE build
SSE2.DLL           same exports, SSE2 build (chosen by CpuModule= in the INI)
PACK\GRAPHIC.DAT   images
PACK\SCRIPT.DAT    compiled scripts
PACK\SOUND.DAT     music and sound effects
PACK\VOICE.DAT     voices
MOVIE\*.AVI        opening movies, Indeo 5 video (FourCC IV50)
SAVE\*.SAV         save data
```

The executable also references `PACK\SUB.DAT`, which the DVD release does
not ship.

## CPU helper DLLs ✅

All four DLLs export the same functions; `PMAIL.EXE` loads the one named by
`CpuModule=`:

`AddRgbChr AddSaturation AlpBlend AlpBlend4 AlpBlend4S AlpBlend4SS BufCopy
ColOffset Cpu DecodeChr DecodeLz DecodeMapChr Effect Fill FillRGB GetCpuid
GetDllInfo HalfTone25P HalfTone50P Init LoadChr LoadMapChr LoadRgb RectCopy
RectGet RectInGet RectInSet RectSet SkipLineChr SubRgbChr SubSaturation XFade`

They are the reference for image decoding (`DecodeChr`, `DecodeMapChr`,
`LoadRgb`, …) and for blending and transition effects. `LOCPU.DLL` is the
easiest to read because it has no SIMD code.

## LZSS (`DecodeLz`) ✅

`DecodeLz(dst, dst_len, src, src_len)`, disassembled from `LOCPU.DLL`
(`0x10001470`):

* 4096-byte ring buffer filled with zeros; the first write goes to `0xFEE`.
* A flag byte covers the next 8 items and is read **MSB first**.
  * bit = 1 → back-reference: little-endian `u16 w`;
    position = `w >> 4`, length = `(w & 0xF) + 3`.
  * bit = 0 → one literal byte.
* Every output byte is also written into the ring buffer. Copies go byte by
  byte, so overlapping references repeat data.
* Decoding stops after `dst_len` bytes.

Implementation: `src/lzss.rs`.

## Pack archives (`*.DAT`) ✅

```
offset 0                                          file end
| member data, back to back | index (LZSS) | trailer (12) |
```

### Trailer

The last 12 bytes, **every byte XORed with `0xF0`**, hold three little-endian
`u32` values:

| # | Meaning |
|---|---|
| 0 | packed (LZSS) index size |
| 1 | unpacked index size (multiple of 80) |
| 2 | ❓ unknown, different in every pack (checksum?) |

The index is at `file_size - 12 - packed_size`. It is LZSS-compressed but
**not** XORed.

### Index entry (80 bytes)

| Offset | Size | Field |
|---|---|---|
| 0 | 4 | header bytes (see below) |
| 4 | 64 | file name, Shift-JIS, NUL-padded |
| 68 | 4 | data offset from the start of the file |
| 72 | 4 | stored (packed) size |
| 76 | 4 | unpacked size |

Header bytes:

| Byte | Meaning |
|---|---|
| 0–1 | ✅ `.obj`: script id (`u16`, also at the end of the file); 0 elsewhere |
| 2 | ✅ `1` = member is LZSS-compressed, `0` = stored |
| 3 | ❓ 1 in scripts, 0 elsewhere (maybe the format version byte) |

Members are stored back to back: entry *n+1* starts at offset *n* + packed
size *n*, and the last one ends exactly where the index starts.

### Pure Mail DVD contents

| Pack | Entries | Members |
|---|---|---|
| SCRIPT.DAT | 385 | `.obj` (all compressed) |
| GRAPHIC.DAT | 2359 | `.crgb` 632, `.anim` 620, `.char` 395, `.edg` 234, `.cgg` 165, `.cgm` 165, `.img` 73, `.alpf` 50, `.rol` 15, `.map` 4, `.alpm` 3, `.alpa` 1, `.msk` 1, `.dib` 1 |
| SOUND.DAT | 544 | `.adp4` 515, `.adps` 29 (all stored) |
| VOICE.DAT | 15429 | `.adp4` (all stored) |

### Build 201 packs ✅

Pleasure Box (`pleasure.exe`, April 2001, window classes `OverFlowADV_201_*`,
`OF_ADV21.INI`) runs an older build of the engine with a smaller pack layout.
The reader tries the Pure Mail layout first and falls back to this one
(`Layout::Adv201`).

```
offset 0                                          file end
| member data, back to back | index (LZSS) | trailer (8) |
```

- **Trailer**: the last 8 bytes, two little-endian `u32` values stored
  **bitwise NOT** (`~x`, not XOR `0xF0`): packed index size, unpacked index
  size (multiple of 32). There is no third word. `LoadPackIndex` (`0x41a590`)
  seeks to `-8` from the end, inverts both words, seeks to `-8 - packed` and
  decodes the index with `DecodeLz` (`0x41aef0`, the same LZSS as above:
  4 KiB ring, zero-filled, write position `0xFEE`). The entry count is
  `unpacked >> 5`.
- **Index entry (32 bytes)**: the same fields as Pure Mail's 80-byte entry
  with a 16-byte name.

  | Offset | Size | Field |
  |---|---|---|
  | 0 | 4 | header bytes (same meaning as above) |
  | 4 | 16 | file name, Shift-JIS, NUL-padded (may fill all 16 bytes) |
  | 20 | 4 | data offset from the start of the file |
  | 24 | 4 | stored (packed) size |
  | 28 | 4 | unpacked size |

- **Header byte 3, bit 1**: when `ReadPackMember` (`0x41aba0`) finds
  `header[3] & 2` set on a compressed member, the stored data starts with a
  big-endian `u32` that replaces the unpacked size. No member of the four
  shipped packs sets the bit (scripts have `header[3] = 1`, everything else 0),
  so the reader ignores it.
- **Lookup order** in `LoadGameFile` (`0x41a730`):
  1. a loose file `<game dir>\PACK\<name>`;
  2. the `PACK\SUB.DAT` index: a match without bit 1 is returned as is;
  3. the pack's own index (`lstrcmpiA`, case-insensitive). When step 2
     matched an entry with bit 1, the `SUB.DAT` copy is applied to the pack
     copy as a patch (`0x41ad90`, not studied).

  The game ships no `SUB.DAT`. `InitGamePaths` (`0x41b3c0`) builds the pack
  paths and calls `LoadPackIndex` for each of the four packs.

Pleasure Box contents (folder `pack\`, lower-case names):

| Pack | Entries | Members |
|---|---|---|
| script.dat | 81 | `.obj` (all compressed) |
| graphic.dat | 1604 | `.char` 971, `.anim` 284, `.crgb` 215, `.alpf` 50, `.sanm` 41, `.img` 31, `.rol` 5, `.alpm` 3, `.alpa` 1, `.msk` 1, `.map` 1, `.bmp` 1 (14 stored) |
| sound.dat | 134 | `.ADPS` 100 (stored), `.midd` 34 (compressed) |
| voice.dat | 5926 | `.adp4` (all stored) |

Implementation: `src/pack.rs`.

## Graphics ✅

No graphics file has a header: the engine knows every size in advance.
Common rules:

* The screen is **800 × 600**.
* Rows are stored **bottom-up** and pixels as **`B, G, R`**, like a BMP
  without its headers. This holds for every format below, including the
  8-bit ones, except the click maps (`.map`), which are top-down.
* `GRAPHIC.DAT` members are LZSS-compressed in the pack; the formats below
  describe the data after decompression.

| Extension | Count | Encoding | Size |
|---|---|---|---|
| `.crgb` | 632 | RLE + delta, opaque | 800 × 600 |
| `.char` | 395 | RLE with alpha | 800 × 600 |
| `.anim` | 620 | header + raw or `.char` frames | see below |
| `.edg` | 234 | raw BGR24 | 460 × 345 (reduced event CGs) |
| `.cgg`, `.cgm` | 165 each | raw BGR24 | 160 × 120 (gallery thumbnails; `cgg` is a darker copy) |
| `.img` | 73 | raw BGR24 | per file, see below |
| `.dib` | 1 | raw BGR24 | 800 wide (`hiro17.DIB` is 800 × 970) |
| `.alpf` | 50 | raw 8-bit | 200 × 150 |
| `.alpa` | 1 | raw 8-bit | 250 × 200 |
| `.alpm` | 3 | raw 8-bit | 800 × 600 (transition masks) |
| `.msk` | 1 | raw 8-bit | 800 × 600 |
| `.map` | 4 | raw 8-bit, **top-down** | 800 × 600 (menu click regions; see below) |
| `.rol` | 15 | raw 8-bit | 608 wide (staff roll) |

Every one of the 2 359 files decodes with these rules
(`tests/game_data.rs`).

Implementation: `src/image.rs` (codecs), `src/anim.rs`, and
`src/graphic.rs` (picks the decoder and size from the file name).

### CPU DLL entry points

The exports are thin `stdcall` wrappers around internal `cdecl` routines.
In `LOCPU.DLL`:

| Export | Wrapper | Routine | Purpose |
|---|---|---|---|
| `LoadRgb` | `0x10001970` | `0x10001260` | decode `.crgb` |
| `DecodeChr` | `0x100018c0` | `0x100023f0` | draw a `.char` (alpha pass at `0x10002570`) |
| `LoadChr` | `0x10001890` | `0x10001190` | clip, then `DecodeChr` |
| `SkipLineChr` | `0x10001950` | `0x10001220` | skip `.char` rows |
| `DecodeMapChr` | `0x100019c0` | `0x10001360` | draw a `.char` shape into an 8-bit map in one colour |
| `LoadMapChr` | `0x10001990` | `0x100012e0` | clip, then `DecodeMapChr` |
| `AddRgbChr` | `0x100018f0` | `0x10002800` | ❓ |
| `SubRgbChr` | `0x10001920` | `0x10002750` | ❓ |

### `.crgb` (`LoadRgb`)

A command stream that ends with `FF`. The current colour is a 32-bit
value whose low three bytes are `B, G, R`; it starts at 0.

| First byte | Length | Meaning |
|---|---|---|
| `00`–`7F` | 2 | big-endian 15-bit index *i*: colour += `delta[i]`, emit the colour |
| `80`–`BF` | 1 | emit the colour `n − 0x7F` times (1–64) |
| `C0`–`FE` | 1 + 3k | `k = n − 0xBF` literal `B, G, R` pixels (1–63); the last becomes the colour |
| `FF` | 1 | end |

`delta[i]` (table built by `LOCPU.DLL` `0x10001140`) splits *i* into three
signed 5-bit fields, `r = i >> 10`, `g = i >> 5`, `b = i` (each `& 0x1F`;
values above 15 minus 32), and packs them as `((r · 256) + g) · 256 + b`.
The add is a plain 32-bit add, so a negative component borrows from the
one above it; the decoder must do the same.

All 632 files decode to exactly 480 000 pixels and use every byte.

### `.char` (`DecodeChr`)

A sprite with alpha, one command list per row; each row ends with `FF`:

| First byte | Length | Meaning |
|---|---|---|
| `00`–`7E` | 1 + 3 | one pixel `B, G, R` with alpha *a* = the byte |
| `7F`–`9E` | 1 + 3 | `n − 0x7E` opaque pixels (1–32), all of one `B, G, R` colour |
| `9F`–`FE` | 1 | skip `n − 0x9E` transparent pixels (1–96) |
| `FF` | 1 | end of row; the rest of the row is transparent |

The number of rows comes from the caller (600 for every shipped file).
Files are padded with up to three zero bytes to a multiple of four.

Alpha: the SIMD DLLs blend with weight tables built at `MMX.DLL`
`0x100024b0`: `out = (dst · (256 − 2(a+1)) + src · 2(a+1)) >> 8`, an
opacity of `(a + 1) / 128`. `LOCPU.DLL` approximates it with five levels
(thresholds `0x1A`, `0x34`, `0x4D`, `0x67`). The exporter writes
`alpha = ceil((a + 1) · 255 / 128)`.

### `.anim`

Two layouts. Both start with a `u32` count.

**Overlay** (character eye and mouth animations; 1 668-byte header). The
count is the number of tracks; each track is a `0x60`-byte record, the
first one at offset 4:

| Offset | Size | Field |
|---|---|---|
| `0x00` | 4 | ❓ 2–9 (timing?) |
| `0x04` | 4 × 8 | frame offsets from the start of the file; slot 0 is always 0 (the base picture shows) |
| `0x24` | 4 × 8 | frame sizes |
| `0x44` | 4 | ❓ always 0 |
| `0x48` | 4 × 4 | left, top, right, bottom (inclusive, screen coordinates from the top) |
| `0x58` | 4 × 2 | width, height |

A frame of exactly `width × height × 3` bytes is raw bottom-up BGR24 for
the track rectangle; any other frame is a full-screen `.char`. (Of 1 818
overlay frames, 1 059 are raw and 759 are `.char`.) The first frame of
`HIRO03_1.ANIM` is identical to the same rectangle of `HIRO03_1.CRGB`,
which confirms the orientation and the coordinates.

**Sequence** (cursors, buttons, the boot screen; 8 324-byte header). The
count is the number of frames, followed by `(offset, size)` pairs. Every
frame (219 in total) is a full-screen `.char`. A file is a sequence when
its first offset is 8 324.

### `.img`

Raw BGR24. `PMAIL.EXE` passes each size to its blit routine (`0x40df50`).

| Files | Size |
|---|---|
| `TITL01`–`TITL03` (+`a`–`g`) | 423 × 55 |
| `cgd00`–`cgd07` | 160 × 120 |
| `n000`–`n109`, `n10s` | 14 × 14 |
| `mnum0`–`mnum9` | 11 × 10 |
| `mnum_a`, `mnum_p` | 24 × 10 |
| `mailmes_c`, `mailmes_d`, `mailmes_u` | 273 × 12, 273 × 18, 273 × 50 |
| `ok`, `error` | 98 × 28 (identical files, not referenced by the EXE; size found by inspection) |
| `pass_c`, `pass_o` | 97 × 27 (same) |

### `.map`

Click maps: each byte is the number of the button under that pixel (0
or 255 for none). The engine copies the file into its hit buffer as
stored (`OMAMENU00.MAP` in `0x41e9f0`, `cgmode00.MAP` in `0x42a4c0`,
`RIRE.MAP` at `0x40387b`) and reads the button at `(x, y)` from
`y · 800 + x` (`0x419f80`), so the first row is the top of the screen,
unlike the pictures. The buttons line up with their pictures that way:
`RIRE.MAP`'s close button (254) is at y 126–144, where `RIRE.CHAR` draws
it. Pleasure Box's `rire.map` is the same file.

| File | Values |
|---|---|
| `OMAMENU00.MAP` | 1–4: CG mode, recollection, music mode, exit |
| `cgmode00.MAP` | 1–12 thumbnails, 13 and 14 previous and next page, 15–18 the row of tabs in front, 19–22 the row behind, 23 exit |
| `musmode00.map` | 25 exit, 26–30 the player's buttons |
| `RIRE.MAP` | 250–253 page back, back, forward, page forward; 254 close |

### `.rol`

Staff roll pages (`Roll_00`–`Roll_11`, with four variants of page 3),
608 bytes per row, bottom-up. Each row is eight bytes whose first is
non-zero on rows with nothing to draw, then 200 pixels of three equal
bytes. The ending's staff roll (`0x411260`, drawing at `0x410df0`)
skips marked rows and subtracts each pixel's value from the picture
behind, inside a 200 × 460 window at (556, 70), scrolling one pixel
every 13 ms.

### Build 201 (Pleasure Box)

`pleasure.exe` has no CPU helper DLLs: the graphics routines are inside the
EXE. They read the same formats as `LOCPU.DLL`, so every rule above holds.
Of the 1 604 members of `graphic.dat`, the 1 562 with a Pure Mail extension
decode with the decoders above (the 284 animations hold 1 143 frames).
The other 42 (`.sanm` 41, `.bmp` 1) are formats that Pure Mail does not
have; they are described below. `tests/pbox_game_data.rs` decodes all
1 604.

| Function | Address | Matches |
|---|---|---|
| `InitGraphicTables` | `0x4203a0` | builds the `.crgb` `delta` table at `0xbac538` (same as `LOCPU.DLL` `0x10001140`) and the alpha weight tables |
| `LoadRgb` | `0x4204e0` | `LoadRgb` (same commands) |
| `SkipLineChr` | `0x420560` | `SkipLineChr` |
| `DrawChr800` | `0x420590` | calls `LoadChr` with an 800-pixel screen (row stride `0x960`, 600 rows) |
| `LoadChr` | `0x4205c0` | `LoadChr`: clips, then picks a `.char` routine from its mode argument |
| `DecodeChrThreshold` | `0x420680` | mode 0: alpha below `0x40` is skipped, the rest drawn opaque |
| `DecodeChrLevels` | `0x4207c0` | mode 1: the five levels of `LOCPU.DLL` (thresholds `0x1A`, `0x34`, `0x4D`, `0x67`) |
| `DecodeChrMmx` | `0x420990` | modes 2 and 3: the `MMX.DLL` blend, `out = (dst · (256 − 2(a+1)) + src · 2(a+1)) >> 8` with saturation; weights at `0xbce540` (dst) and `0xbd2948` (src) |

Callers pass the mode from a global quality setting (`0x156e7fa`); some
force mode 0. The exporter keeps the `MMX.DLL` alpha.

#### `.sanm`: animated patches ✅

Frames of the animated night scene at the oden stall (the dog, the smoke,
the people at the counter). The names are hard-coded in the EXE, not taken
from scripts.

| Function | Address | Role |
|---|---|---|
| `SanmSceneCommand` | `0x401850` | engine function called from the script `sys` dispatcher (`0x430f1c`): `0` loads and starts the scene; `1..=10` store the argument in a per-track field; `0x14..=0x21` and `0x28..=0x35` switch a track on or off; `0xff` stops the scene |
| `LoadSanmScene` | `0x401950` | loads `bg0001.crgb`, `bg0002.crgb`, the 41 `.sanm`, then 28 `.CHAR` into a (pointer, size) table at `0x48570c`; builds the frame sequences (frame, duration, next) |
| `UpdateSanmScene` | `0x402240` | per tick: when a track's frame is due, blits it with `BlitBgr800` |
| `BlitBgr800` | `0x4139d0` | copies `w × h` `B, G, R` pixels opaquely into the 800 × 600 bottom-up back buffer, destination row `600 − y − h` |

Layout:

| Offset | Size | Field |
|---|---|---|
| `0x00` | 16 | four `u32`: inclusive screen rectangle `x0, y0, x1, y1` |
| `0x10` | `w · h · 3` | raw bottom-up `B, G, R`, `w = x1 − x0 + 1`, `h = y1 − y0 + 1` |

No key colour and no alpha: the patch replaces the background. All 41 files
fit (widths are multiples of 8, the largest is 200 × 197). The decoder
returns the picture with its position `(x0, y0)`; pasted on `bg0001.crgb`
the patches line up with the background.

#### `.bmp` ✅

`PB17_800.BMP` is a plain Windows bitmap (`BITMAPINFOHEADER`, 800 × 600,
24-bit, uncompressed, bottom-up). The EXE does not reference it: it is
wallpaper 17, the one missing from `OMAKE\bmp` (below). `decode_bmp` reads
24-bit uncompressed bitmaps only.

#### Extras: `OMAKE\bmp\*.LZ` ✅

33 desktop wallpapers (800 × 600, 1024 × 768, 1280 × 960), each in a
single-file LZSS container. No program in the install reads them; every
field below is checked against all 33 files (`tests/pbox_game_data.rs`).

| Offset | Size | Field |
|---|---|---|
| `0x00` | 4 | header bytes as in a pack entry: byte 2 is the compression flag (`00 00 01 00` in every file) |
| `0x04` | 52 | original file name, Shift-JIS, NUL-padded (`PB01_800.BMP`) |
| `0x38` | 4 | stored size |
| `0x3C` | 4 | original size |
| `0x40` | 4 | wrapping `u32` sum of the original bytes |
| `0x44` | 4 | wrapping `u32` sum of the stored bytes |
| `0x48` | 24 | three `FILETIME`s of the original file (creation, last access, last write; April 2001) |
| `0x60` | stored size | `DecodeLz` stream, ends exactly at the end of the file |

The unpacked files are 24-bit BMPs. Implementation: `src/lzfile.rs`;
`vntools adv2 convert *.LZ -o out` writes `<name>.BMP.png`.

## Scripts (`.obj`) ✅ (bytecode, engine functions)

Compiled bytecode for a stack machine in `PMAIL.EXE`: the loader is at
`0x4011e0`, the interpreter (one instruction per call) at `0x401f30`.
Implementation: `src/script.rs`; all 385 scripts (758 906 instructions)
parse and disassemble (`tests/game_data.rs`).

### File layout

```
u16  pool_end        offset of the function table
u16  pool_count
(u16 offset, u16 length) × pool_count
...  pool data       NUL-terminated Shift-JIS strings
u32  table_size      4 + 8 × functions
function × n         exported functions
u32 × k              instructions
u16  id              script id
u16  version         3 in every file
```

* The script id equals bytes 0–1 of the pack entry header (bytes 2–3 are
  the compression flag and 1), so the "unknown" header bytes of `.obj`
  entries are now explained.
* The loader skips an optional 32-byte header that starts with
  `STACKFile:`; no shipped file has it.
* Function entry (8 bytes): `u8` global function number, `u8` 0,
  `i16` parameter count, `u16` entry point (the instruction after the
  function's `begin`), `u16` one past its `end`. On load, the engine
  copies them into a global table of 42-byte records (`0x459d0c`), which
  is what `usr` calls. Only `pmail.obj` exports functions (26 of them);
  it is the shared library of the game.

### Instructions

Each instruction is a little-endian `u32`:

```
bits 24–31  opcode
bits 16–23  operand mode
bits  0–15  operand
```

| Opcode | Mnemonic | Meaning |
|---|---|---|
| `00` | `halt` | stop the script |
| `01` | `jmp` | jump (relative operand) |
| `02` | `jt` | jump if the accumulator is non-zero |
| `03` | `jf` | jump if the accumulator is zero |
| `04` | `ret` | return from a `usr` function |
| `05` | `sys` | call engine function *n* with *k* arguments (mode `04`: high byte *n*, low byte *k*) |
| `06` | `usr` | call script function *n* (mode `02`, high byte) |
| `07` | `begin` | start of function *n* (no-op) |
| `08` | `end` | end of a function (no-op) |
| `09` | `text` | add the string in the accumulator to the message log (a 128-entry ring at `0x45c70c`) |
| `0A` | `cleartext` | reset that log |
| `10` | `store` | store the accumulator into a variable |
| `11` | `load` | load the operand into the accumulator |
| `20` | `push` | push the accumulator |
| `21` | `pop` | pop *n* values (callers pop the arguments after `sys`/`usr`) |

Operand modes (`0x401fbc`):

| Mode | Operand |
|---|---|
| `00`, `01` | the constants 0 and 1 |
| `02` | high byte of the operand |
| `03` | 16-bit number |
| `04` | two bytes (high, low) |
| `05` | value of the expression in pool entry *n* |
| `10`, `11` | jump forward / backward *n* instructions, counted from the next one |
| `20` | variable *n* |
| `40`–`45` | stack slot *n*: even modes count down from the top, odd ones up (`0x4013e0`, `0x401430`) |
| `80` | pool entry *n* (a string) |

Variables (`0x401480`, `0x4014d0`) are 16-bit ids; bits 12–15 give the
type: `0` bit, `1` `i8`, `2` `u8`, `3` `i16`, `4` `u16`, `5` engine
variable (read and written through callbacks).

### Expressions

Mode `05` evaluates a pool string with `0x4019a0`: tokens separated by
spaces in **postfix** order, e.g. `$12388 7 ==` or `16 48 $12301 * +`.
`$n` is variable *n*; `$H0`, `$N0` and similar appear inside message
text and are expanded by the text renderer. Operators: `* / % + - >> <<
>>> <<< > < >= <= == != & ^ | && ||` and parentheses. A `0xFF` byte
followed by `I` and a digit (`\xFFI4`) is used inside functions; it looks
like a reference to parameter *n* (**unverified**). The disassembler
prints bytes that are not valid Shift-JIS as `\xNN`.

### Engine functions (`sys`)

The engine registers 76 functions in a 256-entry table at `0x459900`
(`0x401300(n, handler)`); the scripts use 60 of them. Arguments are the
top *k* stack values, oldest first; *k* is fixed for each function in
every script. The disassembler prints the names below
(`script::sys_name`).

All of them except the extras menu are implemented by
[VNRevival](https://github.com/Yamato6/VNRevival) (`crates/vnr-adv2`,
module docs of `game.rs` and `pc.rs`), which plays the whole game. The
*Basis* column says where each purpose comes from: a handler address
in `PMAIL.EXE`, or *data* when it is inferred from how the scripts use
it (provisional).

Text and pictures:

| `sys` | Name | Arguments | Purpose | Basis |
|---|---|---|---|---|
| `01` | `message` | — | show the text logged with `text`; its voice is the pool entry after it | data |
| `03` | `hide_window` | — | hide the message window (always before scene changes) | data |
| `04` | `history_entry` | —, text, voice, voice variant | history entry only; the visible text is in a picture or window | `0x422d80` |
| `05` | `speaker` | style, name | speaker colour and name (`'【$N0】'`, empty for narration) | data |
| `07` | `choice` | variable | choice between the logged strings; 1-based answer into the variable | `0x422b80` |
| `12` | `date` | text | in-game date (`'７月９日'`) | data |
| `30` | `background` | name | background or event CG (`.crgb` / `.anim` stem); clears characters and PC overlays | `0x4247b0` |
| `31` | `character` | x, y, name, id, red, green, blue | character sprite (`.char` stem): position, slot, tint for the time of day | `0x423740` |
| `40` | `transition` | kind, pattern, speed | show the staged scene through a transition and wait for it | `0x423d40` |
| `41` | `show_scene` | — | show the staged scene at once | `0x423d20` |
| `45` | `fill` | red, green, blue | fill the scene with a colour | data |
| `35` | `movie` | name | play `MOVIE/<name>L_I5.AVI` | exe strings |

Flow and waits:

| `sys` | Name | Arguments | Purpose | Basis |
|---|---|---|---|---|
| `10` | `goto_script` | file name | continue in another script (`'pm709k1.OBJ'`) | `0x423440` |
| `11` | `clear_variables` | — | clear the game variables (ids below `0x4000`) | `0x401040` |
| `13`, `14` | `restore_point` | — | restore points for the save | `0x425730`, `0x425de0` |
| `15` | `debug_note` | text | developer warning (`'シナリオファイルがまだありません'`) | `0x422d40` |
| `17` | `ask_names` | — | new game: the hero's names dialog (`IDD_NAMEIN`) | `0x421d20` |
| `18`, `d8` | `clear_history` | —; flag | clear the history and the chat log | `0x421d00`, `0x4220f0` |
| `19` | `branch_label` | text | shown in the window title (`%s - [%s][%s]`) | `0x422530` |
| `20` | `wait_click` | — | wait for a click | data |
| `21`, `22` | `wait` | milliseconds | wait | data |
| `d5` | `title_menu` | style, variable | title menu; 1-based choice into the variable (style 0: wipe and pause) | `0x422a10`, `0x42c890` |
| `e1` | `load_screen` | — | open the load screen from the title | `start.obj` |

Sound:

| `sys` | Name | Arguments | Purpose | Basis |
|---|---|---|---|---|
| `60` | `sound` | name, ? | sound effect (`'SE01'`) | data |
| `63`, `65` | `stop_sound`, `wait_sound` | — | stop the sound effect, wait until it ends | `0x426e00`, `0x424000` |
| `64` | `fade_sound` | time code 0–4 | fade out the sound effect | `0x424050` |
| `70` | `music` | track, ? | music `MM%03d` | data |
| `73` | `stop_music` | — | stop the music | data |
| `74` | `fade_music` | time code 0–4 | fade out the music | `0x4246f0` |
| `80` | `voice` | —, voice, voice variant, — | play a voice | data (`usr 113`) |
| `83`, `85` | `stop_voice`, `wait_voice` | — | stop the voice, wait until it ends | `0x424590`, `0x4245c0` |
| `89` | `calendar_voice` | character, date (`MMDD`) | the calendar says the date: `V<c><kind><c>00<nn>` from `SOUND.DAT` | `0x424190` |

The in-game PC:

| `sys` | Name | Arguments | Purpose | Basis |
|---|---|---|---|---|
| `a0`, `a2`, `a4` | `chat_line` | style, text | add a chat line and wait for a click | `0x422e10`, `0x422e90`, `0x422f10` |
| `a1` | `clear_chat` | — | clear the chat log | `0x409c50` |
| `a3` | `show_chat` | — | show the chat log (last 15 rows) | `0x40a120` |
| `b0`, `b2` | `mail_line` | style, text | add a mail line (style 1: subject, sender, date); `b0` also plays the voice after the text | `0x422ff0`, `0x422f80` |
| `b1` | `close_mail` | — | close the mail window and forget its lines | `0x423070` |
| `b3` | `show_mail` | x, y, w, h, text size, line gap, — | open the mail window | `0x423080` |
| `c1` | `close_letter` | — | close the letter | `0x423220` |
| `c2` | `letter_paragraph` | —, text | add a letter paragraph | `0x423130` |
| `c3` | `show_letter` | paragraph | show letter paragraph *n* | data |
| `32` | `game_shortcuts` | ?, ?, ? | desktop icons of other installed games, found through the registry | handler |
| `33` | `popup` | number, x, y | pop-up animation from a name table | `0x423960` |
| `34` | `label` | text, x, y, w, h, character size, line gap | text label (10 slots) | `0x4235b0` |
| `50` | `clock` | text | taskbar clock | `0x423530` |

Extras and endings:

| `sys` | Name | Arguments | Purpose | Basis |
|---|---|---|---|---|
| `d3` | `staff_roll` | heroine, music track | the ending's staff roll; marks the ending seen | `0x422090`, `0x411260` |
| `d6` | `record_memory` | heroine, picture, voice, — | record a memory for her staff roll (her last 12) | `0x421fc0` |
| `d7` | `unlock_scene` | script name | unlock a scene of the replay list (flag `0xC00 + n`) | `0x421f50` |
| `d0`–`d2`, `d4` | — | none (`d0`, `d1`), one value (`d2`, `d4`) | the original's extras menu (`extra.obj`), called once each | ❓ not reversed |

### Engine functions of build 201 (Pleasure Box) ✅

Pleasure Box's 81 scripts (179 142 instructions) use the same file layout,
opcodes and operand modes; all of them parse and disassemble
(`tests/pbox_game_data.rs`). Script ids are again bytes 0–1 of the pack
entry header. Two scripts export functions: `pbox.obj` and `sub.obj`
(43 between them).

The function table is different. `pleasure.exe` registers 125 functions in
`RegisterSysFunctions` (`0x430260`, calls to `0x403bf0(n, handler)`); the
handlers are only pointers, so Ghidra finds most of them only through
`re/ghidra/Adv201NameFunctions.java`, which creates them. Numbers shared
with Pure Mail keep their meaning and argument count, with two
exceptions: `34` (`label`) takes one more argument at the end, and `50`
is the quiz, not the clock. `script::sys_name_201` names them;
`script::disassemble_in` and `vntools adv2 disasm` pick the table from
the pack's layout (`--build-201` for loose `.obj` files).

Messages. Every message function shows the logged text through
`ShowMessage` (`0x431e00`) after `SetMessageWindowStyle(n)` (`0x4243d0`)
picks the window: style 0 is the usual bottom window, 1 and 6 bottom
windows with other margins, 2 to 5 fixed boxes (3 and 4 also change a
drawing parameter). Style 6 waits for the voice differently.

| `sys` | Name | Style | Used in |
|---|---|---|---|
| `01` | `message` | 0 | the story scripts |
| `e8` | `message_1` | 1 | the heroines' quiz battles (`qp_*.obj`) |
| `ea` | `message_2` | 2 | `start.obj` |
| `ec`, `ed`, `ee` | `message_3` … `message_5` | 3, 4, 5 | the typing tutorial (`pc_tut.obj`) |
| `ef` | `message_6` | 6 | the after-story (`afterpm1.obj`, `afterpm2.obj`) |
| `b4`, `b5`, `b6` | `message_7` … `message_9` | 7, 8, 9 (as 0) | registered, never called |
| `09` | `choice_1` | 1 | a choice between the logged strings, 1-based answer into the variable (`qp_main.obj`) |
| `0a` | `discard_message` | — | forget the logged text without showing it |

`0a` follows the alternative spellings of a line the compiler emits
after the one shown, e.g. a line with `$M0くん` shown with `ef`, then the
same line with `キミ` and with `緒方くん`, each dropped with `0a`. Text
logged before the 537 calls of `0a` never reaches the screen. `0a`
(`0x431de0`) also sets the speaker number (`0xd3a190`, the one `sys 05`
sets) back to 1; every call is followed by a `05` before the next
message.

Other new functions:

| `sys` | Name | Arguments | Purpose | Basis |
|---|---|---|---|---|
| `1a` | `quit_game` | — | close the main window | `0x430ae0` |
| `1b` | `stop_skip` | — | turn message skipping off: clears the flag `0x153d45e` that lets Ctrl skip the current message (`CheckReadMessage` sets it for read text; the minigame screens clear it too) | `0x430bd0` |
| `1c` | `install_wallpaper` | — | after an ending: copy `PB17_800.BMP` into the Windows folder if bit 3 of `HKCU\Software\Overflow\PBOX\InstallTYPE` is set | `0x430af0` |
| `f4` | `display_settings` | — | open the display control panel (`Rundll32 Shell32.dll,Control_RunDLL desk.cpl`) | `0x431300` |
| `42` | `clear_scene` | — | clear the staged scene to black | `0x433900` |
| `75` | `wait_music` | — | wait until the music ends | `0x434200` |
| `79` | `sanm_scene` | command, value | the oden-stall scene (`SanmSceneCommand`, see `.sanm`) | `0x430ee0` |
| `7a` | `category_menu` | variable | menu of 7 categories with numbered items; `category × 100 + item` into the variable (`staff.obj`) | `0x43db10` |
| `7b` | `start_menu` | variable | 8-entry menu after the opening, one entry optional (`start.obj`) | `0x42a730` |
| `7c` | `toggle_menu` | variable | 7 switches; their bit mask into the variable (`afterpm1.obj`) | `0x401110` |

Quiz (`quiz*.obj`, `qp_*.obj`): a table of up to 1000 questions.

| `sys` | Name | Arguments | Purpose | Basis |
|---|---|---|---|---|
| `51` | `quiz_question` | category, question, answers 1–4, correct answer (1-based) | add a question (question under 80 bytes, answers under 24) | `0x435c80` |
| `53` | `clear_quiz` | — | empty the table | `0x435e00` |
| `52` | `reset_quiz` | — | mark every question unasked | `0x435e10` |
| `50` | `quiz_round` | value, category, value, result variable, 4 values | ask a random unasked question of the category; the outcome (0 or 1, sounds `SE021` and `SE022`) into the variable | `0x436310` |

Typing game (`pbox.obj`, `pc_tut.obj`): a table of up to 700 words.

| `sys` | Name | Arguments | Purpose | Basis |
|---|---|---|---|---|
| `91` | `typing_word` | category, word, voice | add a word; the word carries its reading as ruby, `<漢字:かな>` (the engine rejects a word without kanji or without ruby) | `0x40af10` |
| `97` | `clear_typing` | — | empty the table | `0x40b060` |
| `92` | `reset_typing` | — | mark every word unused | `0x40b070` |
| `90` | `typing_round` | value, category, value, result variable, 2 variables, value | play a random unused word of the category with its voice and run the round | `0x40b0a0` |

Minigame screens. Most are full-screen menus with the same input loop:
mouse or arrow keys, Enter to pick, a highlighted `.CHAR` over a `.crgb`
background, `SE025` on a move and `SE023` on a pick (`SE024` on the back
entry). A first value of 0 fades the screen in. The result goes into the
variable; it is 0 when the screen is left without a pick (end of the
game).

| `sys` | Name | Arguments | Purpose | Basis |
|---|---|---|---|---|
| `54` | `quiz_title_menu` | value, variable | クイズDE PonPon title (`QTITL.crgb`, `QMEN1`–`QMEN3`): 1 start, 2 options, 3 exit. Saves the global state first, like `96` | `0x431160`, `0x435360` |
| `55` | `quiz_opponent_menu` | value, mask, variable | opponent list (`QIDO.crgb`, `QI01A`–`QI10A`): 1–8, 10 = exit (the ninth opponent is never offered). Bit *n* of the mask marks opponent *n* + 1 as beaten (`QInnB`, "クリア") and takes it out of the list | `0x4311d0`, `0x434e50` |
| `56` | `quiz_continue` | value, variable | コンティニュー (`QKON`, countdown `QKON9`…`QKON0`): 1 yes, 2 no or after 10 seconds | `0x431240`, `0x435e40` |
| `57` | `quiz_options` | value | options screen (`qopb.crgb`): level monkey / human / new type, continues 0 / 2 / 5 / 9 / free, PONPON mode on / off. Kept in engine globals (`0x153cb56`, `0x153cb5a`, `0x153cb5e`), read from and written back to `OF_ADV21.INI` (see "Build 201 save state") | `0x430fa0`, `0x434390` |
| `58` | `reset_quiz_count` | — | zero the question counter that `50` increments | `0x436300` |
| `96` | `pc_menu` | value, screen, variable | a menu of the in-game PC, screen 0–10 (0 is the title, `pctitle2.crgb`; 1–5 the tutorial screens `tut*.crgb`; 6–10 `pctitle3.crgb` with the `ti2sel*` entries); up to 4 entries, the pick (1-based) into the variable. Screen 0 with value 0 first shows `pctitle1.crgb` until a click. Saves the global state first | `0x431530`, `0x42f0b0`, images `0x42f740` |
| `9f` | `pc_submenu` | value, screen, value, variable | the same screens with up to 11 entries and no title (`pc_tut.obj`) | `0x4315c0`, `0x42fe40` |
| `78` | `typing_continue` | value, variable | the typing game's continue prompt: 1 yes, 2 no or after 9 seconds. A value of 10 leaves two pictures out | `0x4312a0`, `0x40fb30` |
| `9a` | `typing_options` | value | the typing game's options (`option0.crgb`, `opchk*`, `pcochk*`): three rows kept in engine globals (`0x153cb62`, `0x153cb66`, `0x153cb6a`), read from and written back to `OF_ADV21.INI` | `0x430f50`, `0x42e400`, images `0x42ece0` |

The typing battle (`pbox.obj`):

| `sys` | Name | Arguments | Purpose | Basis |
|---|---|---|---|---|
| `94` | `typing_versus` | player 1, player 2 | VS screen: `1pNN` and `2pNN` slide in, then the names `1nNN` and `2nNN`, one second each | `0x4313a0`, `0x40b450` |
| `95` | `typing_versus_still` | player 1, player 2 | the same pictures drawn at once, no animation | `0x4313f0`, `0x40b450` |
| `93` | `typing_gauge` | flags, picture | draw gauge picture 0–51 at the top: bit 0 on the right (x 727) instead of the left (x 24), bit 1 on both sides, bit 2 refresh the screen | `0x431350`, `0x40b820` |
| `98` | `map_square` | square | 0 restores the map background; 1–99 marks square *n* (a 60 × 60 tile); 100 and up clears square *n* − 100 | `0x431440`, `0x40aad0` |
| `9b` | `clear_typing_results` | — | forget the per-word records of the round | `0x40ce80` |
| `9c` | `typing_round_score` | 6 values | the round's score sheet (`%svs%s`, input rate, average time per key, miss counts, no-miss and no-damage bonuses); adds the total to the score list. Does nothing when the first value is 3 | `0x430e20`, `0x40cfa0` |
| `9e` | `clear_typing_scores` | — | empty the score list | `0x40ce90` |
| `7d` | `typing_total_score` | 6 values | the sum of the score list (総合スコア). Does nothing when the first value is 3 | `0x430e80`, `0x40cea0` |
| `9d` | `auto_advance` | value | auto mode on (not 0) or off: writes both the messages' auto mode (`0x153d456`, read by `ShowMessage` and the click-wait mark `0x424e70`) and `SetAutoAdvance` (`0x40aa90`, `0x156dc7a`), with which the typing round (`0x40b8d0`) types the next key every 0.2 s and the quiz round (`0x436850`) answers by itself. Only `start.obj` calls it, with 0, before the start menu | `0x4314e0` |

`99` is registered (`0x431490`, `0x40ac70`, a variant of `98`) but never
called.

Shared numbers that behave differently in this build:

| `sys` | Build 201 | Basis |
|---|---|---|
| `32` | puts icon slot *n* (below 10) at x, y; only in `pbox.obj` function 50, which nothing calls | `0x433420` |
| `33` | plays only while the INI's `EffectAnime` (`0x153ca6e`) is on. Kinds 0–18 (`0x408eb0`) play once and hold the script, a frame every given number of milliseconds; the last number restores the background at the end, the seventh lets a click cut the animation to its last frame and a fade (only the boot animation, `osboot`, sets it). Kinds 19–21 (`vs`, `mayo2`, `mayo300`; `0x4091b0`) run behind the script, up to five at once, stepped every 17 ms (`0x4093f0`) | `0x408eb0`, `0x4091b0` |
| `b1`, `c1` | reset a counter (`0xd22e40`, `0x9e64a8`) | handlers |

### Translatable text ✅

Implementation: `src/text.rs` (`vntools adv2 text`). Scripts refer to
strings only by pool index, so a translation replaces pool entries and
leaves the code alone. String lengths do not matter.

The pool mixes text with file names, voice ids and expressions. A string
is translatable when it reaches one of these consumers (found by
following the stack from the `load` to the call; the compiler balances
pushes and pops around every call, so a linear walk is enough):

| Consumer | Role |
|---|---|
| `text`, then `sys 01` | dialogue |
| `text`, then `sys 07` | choice |
| `sys 04` argument 1 | history |
| `sys 05` argument 1 | speaker |
| `sys 12` argument 0 | date |
| `sys 19` argument 0 | chapter |
| `sys 34` argument 0 | label |
| `sys 50` argument 0 | clock |
| `sys a0`, `a2`, `a4` argument 1 | chat |
| `sys b0`, `b2` argument 1 | mail |
| `sys c2` argument 1 | letter |

Arguments are counted from 0, oldest first. `sys 15` (developer notes)
is left out.

Text also passes through the shared functions of `pmail.obj`. Inside a
function, the stack holds its arguments and then one more value, so
`stack[-2]` right after `begin` is the last argument. Following those
loads gives the text parameters, which match a census of the call sites:

| `usr` | Parameters (0-based) | Role |
|---|---|---|
| 20 | 1 | history (2 and 3 are its voice) |
| 50 | 1 | clock |
| 54 | 1, 2, 3 | label (mail subject, sender, date) |
| 68 | 2, 3 | speaker |
| 69 | 1 | label |

In Pure Mail this gives 86 561 translatable strings in 382 scripts:
40 001 dialogue, 519 choices, 8 392 chat lines, among others. The only
non-ASCII strings left out are five `sys 15` notes.

#### Build 201 (Pleasure Box)

`text::Library::from_scripts_in` takes the pack's layout, and with
`Layout::Adv201` the consumers change (`text::sys_argument_role_in`):

| Consumer | Role |
|---|---|
| `text`, then `sys 01`, `e8`, `ea`, `ec`–`ef` (`b4`–`b6`) | dialogue |
| `text`, then `sys 07` or `09` | choice |
| `text`, then `sys 0a` | none: dropped, never shown |
| `sys 50` | none (the quiz, not the clock) |
| `sys 51` arguments 1–5 | quiz (question, then answers 1–4) |
| `sys 91` argument 1 | typing (the word, with its `<漢字:かな>` ruby) |

The others keep Pure Mail's roles. The engine limits a question to under
80 bytes and an answer to under 24, and rejects a typing word without
both kanji and ruby, so translations of those two roles must follow the
same rules to work in the original engine.

Shared functions (`pbox.obj`, `sub.obj`) found by the same trace:

| `usr` | Parameters (0-based) | Role |
|---|---|---|
| 20 | 1 | history |
| 54 | 1, 2, 3 | label |
| 68 | 2, 3 | speaker |
| 69 | 1 | label |
| 85 | 1 | label (one of three rows on the screen) |
| 88 | 0 | typing (a round with a single word; 1 is its voice) |

Pleasure Box has 20 781 translatable strings in 73 scripts: 7 231
dialogue, 6 692 speaker names, 4 580 quiz, 1 135 typing, 595 labels,
258 history, 254 chapters, 21 dates, 15 choices
(`tests/pbox_game_data.rs`). The 537 alternative lines dropped with
`0a` are not exported.

The voice of a message is the pool entry after its text (VNRevival reads
it there). A translation keeps every index, so voices are unaffected.

Text placeholders, expanded when the text is shown: `$M0` and `$N0`, the
hero's family and given names, and `$H0`, his chat handle. `\n` (a
backslash and `n`) is a line break.

## Audio (`.adp4`, `.adps`, `.midd`) ✅

Both formats are a 4-bit ADPCM decoded by `PMAIL.EXE` itself (no codec
DLL). Output goes through `waveOut` as **44 100 Hz, 16-bit stereo**; one
nibble is one sample at that rate, and mono sounds are written to both
channels. Members are stored uncompressed in the packs.

| Extension | Pack | Count | Content |
|---|---|---|---|
| `.adp4` | SOUND.DAT | 515 | mono sound effects (147 `se*`) and voices (368) |
| `.adp4` | VOICE.DAT | 15 429 | mono voices |
| `.adps` | SOUND.DAT | 29 | stereo music (`mm001`…), intro + loop |

The EXE also asks for `MM%03d.P16S` and `MM%03d.SMFD` before `.ADPS`;
the DVD ships neither.

Implementation: `src/audio.rs`. All 15 973 files decode
(`tests/game_data.rs`).

### ADPCM

Tables in `PMAIL.EXE`: deltas at `0x44cff8`, next state at `0x44e5f8`,
both `88 × 16` `i32`, indexed by `state · 16 + nibble`. The state works
like IMA ADPCM, but the step sizes are the engine's own:

* bit 3 of the nibble is the sign; bits 0–2 pick one of eight increasing
  deltas for the current state (the table for nibbles 8–15 is the same
  values negated);
* the state then moves by `−1, −1, −1, −1, +2, +4, +6, +8` (by bits 0–2),
  clamped to 0–87;
* the sample is clamped to 16 bits (the mono decoder uses −32 767 as the
  minimum, the stereo one −32 768).

Each channel starts with state 0 and sample 0.

### `.adp4` (`0x41f1c0`)

```
u32  length      sum of all run lengths (bytes of ADPCM; 2 samples each)
runs ...
```

Run-length coded so silence costs nothing:

* A flag byte is read whenever the previous eight flags are used up; its
  bits, **least significant first**, give the type of the next eight runs:
  `1` = silence, `0` = ADPCM.
* Each run starts with its length minus one: one byte `1nnnnnnn`, or two
  bytes `0nnnnnnn nnnnnnnn` (big-endian, 15 bits).
* Silence: `2 · length` zero samples; the decoder state resets.
* ADPCM: `length` bytes, each **XORed with a key** that starts at 0 and
  increases by one (wrapping) after every data byte of the file. The low
  nibble is the earlier sample.

### `.adps` (`0x41f892`, MMX build of the same loop)

```
u32  a           size of block 1 (intro)
u32  b           size of block 2 (loop)
block 1: u32 n = a − 4, then n bytes
block 2: u32 n = b − 4, then n bytes
```

`8 + a + b` is the file size. Block data is plain ADPCM (no runs, no XOR):
byte pairs `(left, right)`, low nibbles first, so each pair gives two
stereo frames. The engine plays block 1 once and then repeats block 2
(`0x41fb80`); 19 of the 29 tracks have an empty intro.

### Build 201 (Pleasure Box) ✅

`sound.dat` holds 100 `.ADPS` (stored) and 34 `.midd` (compressed);
`voice.dat` holds 5 926 `.adp4` (stored). Unlike Pure Mail, sound effects
(`se*`) are `.adps` too. The ADPCM files use the layouts above and decode
with the same code, but the output is opened at **22 050 Hz**: the
`waveOutOpen` call at `0x42bc8e` fills its `WAVEFORMATEX` with PCM, 2
channels, 22 050 Hz, 88 200 bytes/s, block align 4, 16 bits, and there is
no other format in the EXE. The files carry no rate, so the reader takes it
from the pack layout (`Layout::sample_rate`). The music confirms it: the
18 `mm*` tracks Pleasure Box shares with Pure Mail are half the size (to a
few bytes), and at 22 050 Hz `mm009` lasts as long as its MIDI version
(90 s).

143 voices are 4-byte stubs (length 0, no data); Pure Mail has 135.

The scripts name 114 voices that are not in `voice.dat` at all; the
engine plays nothing for them.

| Function | Address | Role |
|---|---|---|
| `PlayBgm` | `0x4067e0` | starts track `n` of the table at `0x449968` (24-byte entries: name `mm000`…, flags at `+0x14`). With MIDI selected (global `0x153ca76` = 1) and flag bit 1 set it plays `%s.MIDD`; otherwise it tries `%s.P16S`, then `%s.ADPS` |
| `PlayMidiBgm` | `0x4281a0` | writes the member unchanged to `PURECHAT%02d.MID` in a folder made with `GetTempFileNameA` (prefix `OFA21`) and plays it with the MCI `sequencer` |
| `PlayWaveBgm` | `0x42b640` | plays a `.P16S` (third argument 0) or `.ADPS` (1) through `waveOut` |

The install ships no `.P16S`.

#### `.midd`: MIDI music ✅

After LZSS decompression, a plain Standard MIDI File: format 0, one track,
480 ticks per quarter note, with a `composed by ZEL` track name. Each of
the 34 has an `.ADPS` recording of the same piece (`MM001.MIDD` and
`mm001.ADPS`); the MIDI versions of the long tracks run several loops
longer. `check_midd` checks the chunk structure; `vntools adv2 extract
--wav` writes them as `<name>.mid` and the ADPCM files as WAV at the pack's
rate. `vntools adv2 convert` takes the rate with `--rate` (default
44 100).

## Build 201 save state ✅ (Pleasure Box)

The engine keeps one global state in
`SAVE\` and writes it back at the start of the engine functions `54`,
`96` and `d5` (`title_menu`; all three then store a result in a variable)
and after the `IDD_DATASAVE` dialog (`DataSaveDialog`, `0x438050`;
`0x438100` also saves). `InitGamePaths`
(`0x41b3c0`) builds the paths. `overflow_adv2::save` reads and writes all
four files, and `vntools adv2 save <SAVE folder> --pack SCRIPT.DAT` shows
them.

| File | Engine buffer | Load / save | Content |
|---|---|---|---|
| `SAVEFL99.SAV` | `0x9d7158`, 0x4000 bytes | `LoadFlags` `0x417080` / `SaveFlags` `0x4170e0` | 4096 `u32` slots |
| `SAVERD99.SAV` | heap, count `0x4e0d14` | `LoadReadRecords` `0x404e10` / `SaveReadRecords` `0x404d90` | 5-byte records, count × 5 |
| `SAVESW99.SAV` | `0x4e0d1c`, count `0x4e2874` | `LoadSwitchRecords` `0x404eb0` / `SaveSwitchRecords` `0x404db0` | 7-byte records, count × 7 |
| `SAVETM99.SAV` | — | `InitGamePaths` | 8-byte script stamp |

**Flags.** `SetFlag` (`0x417180`) and `GetFlag` (`0x4171a0`) hold slots
0–0xFFF. The script reaches them as variables of class 5: `GetVariable`
(`0x4044b0`) and `SetVariable` (`0x404500`) send `0x5nnn` to slot `nnn`,
and `SetVariable` keeps the low 16 bits. `GetFlag` answers slots
0x00–0x23 and 0x25 from the engine's own state (settings, the time of day,
installed games), so those stored values are never read. Slot 0x24 is
stored; `LoadFlags` resets it to 0. `InitGamePaths` sets slot 0xC00 to 1
at every startup (Pure Mail's `unlock_scene` uses `0xC00 + n`; no build
201 script calls it). The other slots belong to the scripts: `start.obj`
uses 0x24 and 0x191 to show two introductions only once.

**Read records.** `AddReadRecord` (`0x4061d0`) appends `u16` script id,
`u16` string table entry, for every message shown (`ShowMessage`, the
mail and chat functions `a0`, `a2`, `b0`, `c0`), every label passed
(`sys 04`) and every choice picked. It skips a pair already present
(`HasReadRecord`, `0x406250`); the fifth byte is never written. When the
table is full the count starts again from 0. `CheckReadMessage`
(`0x424d80`) stops skipping at a message that has no record. The script id
is bytes 0–1 of the script's header: `0x0652` is `pm0831g.obj`, `0x0672`
is `start.obj`.

**Switch records.** `AddSwitchRecord` (`0x404ff0`), called by the choice
menu (`RunChoiceMenu`, `0x432560`) with flag 1, appends `u16` script id,
`u16` string entry of the option, `u8` flag, and `u16` length of the trace
list at that moment (`PushTraceRecord`, `0x4051a0`; 5-byte records, not
saved). Duplicates are skipped (`HasSwitchRecord`, `0x405140`) and the
list holds 1000 records. The choice menu marks options that already have
one.

**Stamp.** At startup the engine reads the first 8 bytes of
`PACK\SCRIPT.DAT`, then of `PACK\SUB.DAT` if that exists, and compares
the first byte with the first byte of `SAVETM99.SAV`. When they differ it
deletes `SAVESW99`, `SAVERD99`, `SAVETM99` and every
`SAVE<kind><nn>.SAV` (kinds `DB SY SC FM ML CT PS BK IF`, nn 00–99),
keeps `SAVEFL99`, and writes the new stamp. A first byte other than 0 is
a patch level (`'0' + n`), shown in the title as `[n]`. The shipped stamp
is `00 a8 cd 8c 0b 34 2e 09`, the start of `SCRIPT.DAT`.

**Other games' saves.** At startup `ReadPmailSave` (`0x419be0`) reads
`InstallDIR` under `HKCU\Software\Overflow\PUREMAIL`, opens the 40
`SAVE\SAVESY%02d.SAV` there (`ReadPmailSlotNames`, `0x419d20`) and copies
the two 22-byte strings at `+0x04` and `+0x624` of the newest slot. It
also writes `Software\Overflow\PMCHK`, the key that unlocks the Pure
Mail Checker's extra characters (see "Pleasure Box extras"). `ReadLponSave` (`0x419780`) is
meant to do the same for Large PonPon, but its body is unreachable in
this build.

Checked against a real `SAVE\` (`tests/pbox_game_data.rs`): every file
reads and writes back byte for byte, the stamp matches `SCRIPT.DAT`, and
all 66 read records name a script and a string entry that exist.

**Save slots.** `DataSaveDialog` (`0x438050`, `IDD_DATASAVE`) writes 20
slots, `SAVE\SAVESY%02d.SAV` with `SAVEIF%02d.SAV`, and then the four
files above. A slot holds the last *save point* (`0x437d90`, flag
`0xe2b258`), taken at the start of `ShowMessage` (`0x431e31`, only while
`0xe2b2f0` is 0, `0x437c00`), of `RunChoiceMenu` (`0x43256c`) and by
`sys 13` (`0x430a20`); `sys 14` (`0x430a30`) and leaving the game drop
it. `sys d8` sets `0xe2b2f0` (`0x437bf0`); `sys 11` and `d5` clear it.
The save entry is on while a point exists and `0xe2b2f0` is not 1
(`0x437c80`), the load entry while a `SAVESY` file exists and
`0xe2b2f0` is not 1 (`0x437c10`). `start.obj` calls `14` and `d8 1`
before its menus, so the menus and the minigames cannot be saved; the
stories begin with `sys 13`. The slot layout is not read here.

**Settings.** `0x41d4a0` reads a 0xac8-byte block (`0x153c0e6`) from
`OF_ADV21.INI`, and `0x41c590` writes it back at exit. Character *k*
(0–21) has a `Voice` word at `0x1b + 0x13k` (into `0x15696ce[k]`) and an
`Hr` word at `0x1c + 0x13k` (into `0x15697be[k]`), applied by `0x41be60`
and `0x439cc0`; slots 0x17–0x2d take character 21's. Words
0x29c–0x2a1 are `QuizLV`, `QuizCont`, `PonPonMode`, `CahterMode`,
`CahterLV` and `CahterCont`, the minigames' options (`0x153cb56`…
`0x153cb6a`, read with `atoi`).

**Flag 0x15.** `GetFlag` answers slot 0x15 from `0x153d42a`, which only
`CreateMainWindow` (`0x421880`) and the window mode switch
(`0x412710`) write: 1 when the window is the full-screen popup, 0 in a
window. The extras guide in the scripts reads it.

## Video ✅ (identified)

`MOVIE\PM01L_I5.AVI` and `PM01S_I5.AVI` are AVI files with Indeo 5 video
(FourCC `IV50`). The executable also knows `_I3` variants (Indeo 3). FFmpeg
decodes both.

Pleasure Box ships `movie\KN01L_I5.AVI` and `KN01S_I5.AVI` (Indeo 5) and
`KN01S_I3.AVI` (Indeo 3, FourCC `IV32`), the same movie as `KN01S_I5.AVI`.
`sys 35` plays the `L_I5` file. No Indeo 3 decoder is written: the Indeo 5
copy covers it.

## Pleasure Box extras ✅

| Folder | Content |
|---|---|
| `OMAKE\bmp\*.LZ` | wallpapers, see "Extras: `OMAKE\bmp\*.LZ`" above |
| `OMAKE\pmc\` | the Pure Mail Checker: `pmchk.exe` and 11 characters (`0001.pmc`–`0011.pmc`), below |
| `OMAKE\SCR\マヨせーばー.scr` | a standalone screensaver (PE executable); not read |
| `OMAKE\OMAKE.TXT` | the programmer's notes (Shift-JIS text) |
| `nazenani\` | a web page (HTML and JPEG) about the game; nothing to decode |

### Pure Mail Checker characters (`.pmc`) ✅

`pmchk.exe` (version 1.1, April 2001) is a desktop mascot that checks a POP3
mailbox, chimes the hour and runs an alarm clock and a timer. Each
character is one `.pmc` file. Addresses are in `pmchk.exe`; the names are in
`re/ghidra/PmchkNameFunctions.java`.

**Loading.** `InitChecker` (`0x401a80`) loads character 0 from the resource
`IDR_FILE1` (same format, built into the executable) and then lists the
files `%04d.PMC` next to the executable, numbers 1 to 63. Numbers 1–10 are
always offered. Number 11 and up are offered only if the value named after
the number (`%04d`) under `HKCU\Software\Overflow\PMCHK` is not empty.
`pleasure.exe` writes values with `%04d` names under that key, which is how
the game unlocks `0011.pmc` (マヨ（地声）). `LoadCharacter` (`0x401f70`) loads
the chosen character.

**Packing.** A `u32` with the unpacked size, then a `DecodeLz` stream
(`0x4052c0`, the same LZSS as the packs) that runs to the end of the file.

**Unpacked layout:**

| Offset | Size | Field |
|---|---|---|
| `0x000` | 16 | zero |
| `0x010` | 256 | character name, Shift-JIS (`美紀`, `マヨ（地声）`) |
| `0x110` | 8 | picture: `u32` offset, `u32` size |
| `0x118` | 8 | mask: offset, size |
| `0x120` | 80 × 264 | lines: text (256 bytes, Shift-JIS, may hold `\n` and `%d`), voice offset, voice size |
| `0x53A0` | | picture, mask, then the voices in table order, up to the end |

The picture is 360 × 460, uncompressed 24-bit `B, G, R`, bottom-up, drawn
with `SetDIBitsToDevice` (`PaintCharacter`, `0x403620`). The mask is one
byte per pixel, bottom-up. `BuildMaskRegion` (`0x402170`) makes the window
shape from it, so any non-zero byte is opaque (the files use 0 and 255).

`GetLine` (`0x4023b0`) copies the text of line *n*, and `PlayLineVoice`
(`0x4053f0`) plays its voice, a complete RIFF WAVE file (PCM, 22050 Hz,
16-bit mono), when the size is not 0. `GetLine` accepts *n* up to 80. That
is one past the table, because slot 80 would overlap the picture. The lines:

| Line | Use | Caller |
|---|---|---|
| 0 | quit prompt | `AskQuit` (`0x402400`) |
| 1–17 | mail-check errors, shown after `ERROR` | `ShowErrorLine` (`0x403920`) |
| 18 | check ended with an error | `ShowMailResult` (`0x402610`) |
| 19 | no new mail | `ShowMailResult` |
| 20 | new mail, `%d` = count | `ShowMailResult` |
| 21–44 | hourly chime, `21 + hour` | window procedure (`0x402d86`) |
| 45 | alarm clock, voice looped | window procedure |
| 46 | timer, voice looped | window procedure (`0x402e92`) |
| 47–79 | unused (zero) | |

All 11 files use lines 0–46. Most characters voice 30 of them (lines 0 and
18–46). リン voices 29, and both マヨ characters voice all 47. The blocks
follow one another with no gaps. All 363 voices decode in FFmpeg, and
`tests/pbox_game_data.rs` checks the layout. Implementation:
`src/pmc.rs`. `vntools adv2 pmc *.pmc -o out` writes one folder per file
with `picture.png` (the mask as alpha), `NN_<event>.wav` and `lines.txt`.
