# Yeti/Regista engine data formats

The compression, textures and scripts of Yeti's engine (Regista). The PC
release is a port of the Xbox 360 one, so its textures keep that console's
layout. Its packs are CRIWARE's, read by [`criware`](../../codecs/criware/FORMATS.md).

| | |
|---|---|
| **Engine** | Yeti / Regista |
| **Game read** | CROSS†CHANNEL -Final Complete- (PC, 2014) |
| **Program** | `cc.exe`, dated 2014-09-09, 1 751 040 bytes |
| **SHA-256** | `d9b6405bceb2f12f57d24bb3e32825d8beec6903f499dc98b48cfacb9c17853e` |
| **Module** | `cc.dll`, 896 000 bytes |
| **SHA-256** | `8388ff015c40528364569eb36c300bb9e76a26e680bf73d6d8a11e16f437a748` |

**What is where**

| Files | Format | Section | `vntools yeti` |
|---|---|---|---|
| `.cpk` | CRIWARE packs | [CRIWARE's notes](../../codecs/criware/FORMATS.md) | `list`, `extract`, `pack` |
| members of `sys.cpk`, `sn.bin` | compressed | [Yeti LZSS](#yeti-lzss-) | undone by `extract` |
| members with several files | paks | [Pak containers](#pak-containers-) | undone by `images` |
| `.xtx` | textures | [XTX textures](#xtx-textures-) | `images`, `images-pack` |
| `sn.bin` | scripts | [sn.bin scripts](#snbin-scripts-) | `disasm`, `text` |

This is a different release from the [FlyingShine](../flyingshine-fs/FORMATS.md)
and [WillPlus](../willplus-advhd/FORMATS.md) ones.

**Marks.** 🔶 read from the shipped files and from prior work (the Python
VNTools' Yeti Tools; yetireg_tools and yet-cc-rs for the LZSS), not checked in
the program.

* [Install layout](#install-layout)
* [Yeti LZSS](#yeti-lzss-)
* [Pak containers](#pak-containers-)
* [XTX textures](#xtx-textures-)
* [sn.bin scripts](#snbin-scripts-)

## Install layout

Everything is under `data\`.

| File | Contents |
|------|----------|
| `bg.cpk` | CG, backgrounds and sprites: 3 437 members, CRILAYLA, each a pak of XTX textures |
| `bgs.cpk` | the same pictures at 320×240: 3 437 members, uncompressed paks |
| `sys.cpk` | interface, buttons, gallery thumbnails: 12 paks, 11 of them Yeti LZSS (member 1 is stored plain) |
| `bgm.cpk`, `se.cpk`, `vo.cpk` | music, sound effects and voices: 27, 241 and 15 050 HCA files |
| `sn.bin` | the scripts: Yeti LZSS, a pak of 353 entries |
| `font48.xtx` | the font texture (ARGB4444, 1536×3072) |
| `movie\CCOP.wmv`, `CCOP_B.wmv`, `ED.wmv` | opening and ending movies: plain Windows Media files outside the packs, played by any player; not handled here (nor by the Python tool) |

## Yeti LZSS 🔶

| Offset | Type | Field |
|-------:|------|-------|
| 0x00 | u32 | decompressed size |
| 0x04 | | blocks |

Each block is a flags byte and eight items, low bit first. A set bit is
one literal byte; a clear bit is a little-endian u16 `info`: length
`3 + ((info & 0x0F00) >> 8)`, ring position `((info & 0xF000) >> 4) |
(info & 0xFF)`. The ring is 4 KiB and starts 18 bytes before the output,
so at output offset `op` the copy starts `(op - 18 - position) & 0xFFF`
bytes back; bytes before the output's start read as zero. Input that ends
early leaves the rest of the output zero.

Nothing marks a member as LZSS. Members without CRILAYLA count as LZSS
when their first u32 is between 1 and 2^30 and decompressing them gives
a pak or an XTX texture; XTX textures and HCA sound never do.

The compressor in `lzss::encode` is the Python tool's: at each byte, the
longest match among a run of the previous byte and the last eight places
that start with the same three bytes (newest first, the first longest
wins), at most 18 bytes. Its output is byte for byte the Python tool's
(`sn.bin` and an edited `sys.cpk` member checked), but not the shipped
files', which another compressor made.

## Pak containers 🔶

A table of 16-byte entries, little-endian: u32 offset, u32 size, u32 0,
u32 0. The first offset is the table's size, so the entry count is
`first / 16`. Entries with offset and size 0 are empty. A table counts as
a pak when its size is a non-zero multiple of 16 inside the data and every
non-empty entry lies after the table and inside the data. Entries may be
paks themselves.

Walking a pak gives its leaves in table order, named by the entry's index
with three digits and `_` between the levels: member 12 → `00012_003`,
`00012_003_001`. Empty entries are skipped; an entry is walked into when
it is a pak and not an XTX texture. A member that is not a pak is one
leaf named by its ID (`00012`). In the shipped packs the paks of `bg.cpk`
give 8 860 textures, those of `bgs.cpk` 3 437, those of `sys.cpk` 529
textures and 50 other leaves. Entries may overlap, so the walk stops
after 65 536 members (leaves and nested paks) instead of naming the same
bytes an exponential number of times.

**Rebuilding.** A pak whose leaves change is laid out again: the table,
then each non-empty entry in table order at the next multiple of 16, the
gaps and the last two words of each entry zero, empty entries all zeros.
Paks on the way to a changed leaf are rebuilt the same way; the others
keep their bytes. Every pak of the shipped packs is laid out like this
(rebuilt with its own leaves it gives its bytes back). A pak whose first
entry is empty would not read back, since its first offset would be 0
(none in the game; the Python tool lays paks out the same way).

## XTX textures 🔶

The Xbox 360 textures, kept as they were. Header of 0x20 bytes:

| Offset | Size | Field |
|--------|------|-------|
| 0x00 | 4 | `xtx\0` |
| 0x04 | 1 | format: 0 ARGB8888, 1 ARGB4444, 2 DXT5 |
| 0x05 | 3 | padding |
| 0x08 | 4 | aligned width, big-endian |
| 0x0C | 4 | aligned height, big-endian |
| 0x10 | 4 | width, big-endian |
| 0x14 | 4 | height, big-endian |
| 0x18 | 8 | zero |

The pixels follow at 0x20 at the aligned size (a multiple of 32 in the
game), in the Xbox 360's tiled order; the picture is the top-left
width×height of it. Bytes after the pixels, if any, are kept.

| Format | Unit | Pixels | Count in the packs |
|--------|------|--------|--------------------|
| 0 ARGB8888 | 4 bytes | a big-endian word `A<<24 \| R<<16 \| G<<8 \| B` | 8 420 (`bg`, `bgs`, part of `sys`) |
| 1 ARGB4444 | 2 bytes | a big-endian half-word `A<<12 \| R<<8 \| G<<4 \| B`, each nibble ×17 | 1 in `sys`, and `font48.xtx` |
| 2 DXT5 | 16 bytes, 4×4 pixels | a BC3 block with its bytes swapped in pairs (big-endian half-words) | 4 405 (most of `sys`) |

**Untiling.** Unit `i` of a surface `W` units wide (pixels, or blocks
for DXT5) of `P` bytes each lands at the `(x, y)` that the Xbox 360 SDK's
XGAddress2DTiledX/Y give:

```text
AW = (W + 31) & ~31
lb = (P >> 2) + ((P >> 1) >> (P >> 2))         log2 of P for 2, 4 and 16
ob = i << lb
ot = ((ob & ~4095) >> 3) + ((ob & 1792) >> 2) + (ob & 63)
om = ot >> (7 + lb)

mx = (om % (AW >> 5)) << 2
tx = (((ot >> (5 + lb)) & 2) + (ob >> 6)) & 3
x  = ((mx + tx) << 3) + (((((ot >> 1) & ~15) + (ot & 15)) & ((P << 3) - 1)) >> lb)

my = (om / (AW >> 5)) << 2
ty = ((ot >> (6 + lb)) & 1) + ((ob & 2048) >> 10)
y  = ((my + ty) << 3)
   + ((((ot & (((P << 6) - 1) & ~31)) + ((ot & 15) << 1)) >> (3 + lb)) & ~1)
   + ((ot & 16) >> 4)
```

Units landing outside the surface are dropped and places no unit
reaches stay zero. The mapping is a permutation when the surface is a
multiple of 32 units wide and, for 16-byte units, high; for DXT5 the
surface is `AW/4` by `AH/4` blocks, which the formula does not round up.
Every texture of the game keeps all its units (each encodes back to its
own bytes).

**BC3 decoding.** The pixels match Pillow's `bcn` decoder, which the
Python tool uses: colours from RGB565 with the top bits repeated
(`r | r >> 5`, `g | g >> 6`), the two middle colours `(2·c0 + c1) / 3`
and `(c0 + 2·c1) / 3` with truncating division, always in 4-colour mode
(the alpha is apart); alpha with 6 middle levels `((7−k)·a0 + k·a1) / 7`
when `a0 > a1`, else 4 middle levels `/ 5` and then 0 and 255.

The decoder refuses textures with pixels missing, a DXT5 size not a
multiple of 4, or a real size of zero or larger than the aligned one
(none in the game; Pillow would pad with zeros there).

**Encoding.** An edited picture is written back in its texture's format
and size: it is pasted over the decoded aligned texture (so the padding
keeps its pixels), tiled again and put between the original header and
whatever followed the pixels. ARGB4444 rounds each channel to
`(c·15 + 127) / 255`. DXT5 keeps the bytes of every 4×4 block whose
pixels did not change and encodes the others as Pillow's BC3 encoder
does, which the Python tool uses, so both give the same bytes:

- alpha: the block's lowest alpha `a0` then the highest `a1` (so the
  6-level mode, with exact 0 and 255); pixels of alpha 0 take index 6,
  of 255 index 7, the rest `d = (a − a0) / (a1 − a0) · 10` in `f32`
  (0 when `a0 = a1`): index 2 below 3, 3 below 5, 4 below 7, else 5.
- colour: each pixel's RGB565 (`r>>3, g>>2, b>>3`); the highest value as
  `c0` and the lowest as `c1` (equal ends give a 3-colour block to a
  decoder that follows the BC1 rule). Both are expanded as when decoding;
  for each channel whose ends differ the pixel adds
  `|p − c1| / |c0 − c1|` in `f32`; the sum is scaled by the integer
  `6 / channels` (6, 3 or 2): index 1 (`c1`) below 1, 3 below 3, 2 below
  5, else 0 (`c0`). A block whose ends are equal in every channel has
  every index 0.

An unchanged picture therefore encodes to its texture's own bytes in all
three formats.

## sn.bin scripts 🔶

`sn.bin` is Yeti LZSS around a pak of 353 entries laid out one after
another with no gaps: 352 scripts (`000` to `351`) and a table of their
tails, 16 bytes per script in script order. The Python tool writes it the
same way (table, then each entry right after the previous one).

A script:

| Offset | Size | Field |
|-------:|------|-------|
| 0x00 | u32 | code start (4 in 323 scripts; up to 0x168) |
| 0x04 | | header, up to the code start |
| code start | | instructions, the last one `0x05` (return) |
| code end | 16 | tail, the script's row of the tail table |
| | | zeros up to a multiple of 16 |

Each instruction is an opcode byte and its little-endian arguments. Their
sizes come from the Python tool, which walks all 352 scripts with them
(every jump lands on an instruction); the opcodes' meanings are not known.

| Opcodes | Arguments after the opcode |
|---|---|
| 00 05 1B 1C 2A 2B 2E 33 37 59 5A 5F 70 87 8D FF | none |
| 2C 2F 3B 3C 48 4A 53 66 69 6B 82 84 8A | 2 bytes |
| 36 | 3 bytes |
| 02 04 10–18 1A 22 25 2D 39 3A 43 49 4B 4F 56 6A 6E 72 75 7B 80 83 8B | 4 bytes |
| 1D 20 21 24 4C 51 6F 71 74 81 8F | 6 bytes |
| 19 23 42 | 8 bytes |
| 1E 30 34 68 8E | 10 bytes |
| 1F 8C | 12 bytes |
| 6C | 16 bytes |
| 01 03 | u32 target |
| 06–0B | 4 bytes, u32 target |
| 0C 0D | 2 bytes, u32 target |
| 0E (switch) | u16, u16 n, then n × (u16, u32 target) |
| 31 32 (choices) | u8, u8, u8 n, 3 bytes, then n × (6 bytes, u32 target, text) |
| 44 (voice) | u16, u16 v, and one more byte when v is `0xFFFF` |
| 45 86 (message) | 4 bytes, text |
| 47 (name) | u16 k, 2 more bytes unless k is `0x0D`, text |
| 85 | 4 bytes, a string that is not shown as text |
| 90 (name) | 2 bytes, text |

Strings are Shift-JIS, ended by a NUL. Targets are absolute offsets in the
script; 0 means none.

**Where the code ends.** The last instruction is `0x05`, but some scripts
end with `05 05` and a tail may start with `05`, so the code end is the
offset, among the last 16 before the tail and the padding, where the
script's row of the tail table follows (and only zeros after it). Without
the table it is the last such offset with a tail and zeros after it.

**Header.** In 29 scripts the code starts after 4. The rest of the header
holds data whose meaning is not known, code of its own in a few scripts
(script 000, the debug menu, and 087, 320), and in 12 scripts u32 entry
points into the code: from offset 4, words below the code start (they
point into the header) are followed by words that are each the start of
an instruction, which always follows a `0x05` or a jump. Those are
000 (offset 28), 078, 149 (two), 158, 195, 256 (three), 281, 318, 325
(two), 342, 344 and 345. The list ends at the first word that is neither.

**Rebuilding.** A script with texts of another length is written again:
the header, each instruction with its new text, the tail, zeros up to a
multiple of 16. Every jump target, and every header entry point, is moved
to where its instruction ends up; a target that is not the start of an
instruction is an error. Unchanged, every script rebuilds to its bytes.
With every text one byte longer the scripts are the Python tool's
(`script-rebuild`, relocating mode) except the header entry points, which
the Python tool leaves where they were. Script 000 keeps data in its
header that would not move, so its texts are only rewritten in place (the
Python tool does the same).

**Text.** Messages (`0x45`, `0x86`), names (`0x47`, `0x90`) and choices
are the player's text: 83 317 in 323 scripts. The only control code in
them is `%N`, a line break (162 times). A name is its own instruction
before the message it introduces.
