# WillPlus AdvHD engine data formats

The packs, pictures and scripts of WillPlus' AdvHD engine. This edition of the
game is not the FlyingShine one, which runs on the
[FS engine](../flyingshine-fs/FORMATS.md).

| | |
|---|---|
| **Engine** | AdvHD, of WillPlus |
| **Game read** | CROSS†CHANNEL, WillPlus edition (2012) |
| **Program** | `CROSSCHANNEL.exe`, dated 2012-10-19, 1 284 608 bytes |
| **SHA-256** | `f1ecaa413053c6b3a40fd5a4f55135149b2ab5e1e1821061823c37b068d06b7d` |
| **Module** | `CROSSCHANNEL.dll`, 699 904 bytes |
| **SHA-256** | `250f819b901c184a4da81f4cc2021b7c545a53eada586cb1aab99dcd8daac953` |

**What is where**

| Files | Format | Section | `vntools advhd` |
|---|---|---|---|
| `.arc` | packs | [Packs](#packs-arc-) | `list`, `extract`, `pack` |
| `WIP`, `MSK`, `MOS` | WIPF pictures and masks | [Pictures](#pictures), [WIPF](#wipf-), [LZSS](#lzss-) | `images`, `images-pack` |
| `.wsc` | scripts | [Scripts](#scripts-wsc-), [Text](#text-) | `disasm`, `text` |

**Marks.** ✅ confirmed in the program · 🔶 read from the shipped files and
from prior work (the Python VNTools; arc_unpacker), not yet checked in the
program.

* [Install layout](#install-layout)
* [Packs (`.arc`)](#packs-arc-)
* [Pictures](#pictures)
* [Scripts (`.wsc`)](#scripts-wsc-)

## Install layout

| File | Members | Contents |
|------|--------:|----------|
| `Chip.arc` | 355 | event pictures `EVCC*` and the interface: 133 `PNG`, 134 `MSK`, 44 `WIP`, 25 `MOS`, 9 `ANM`, 9 `TBL`, 1 `TXT` |
| `Chip_B.arc` | 362 | backgrounds `BGCC*`: 181 `PNG` + 181 `MSK` |
| `Chip_T.arc` | 798 | character sprites `T*`: 399 `PNG` + 399 `MSK` |
| `Chip_S.arc` | 62 | special pictures `SGCC*`: 31 `PNG` + 31 `MSK` |
| `Chip_E.arc` | 20 | effects `EFCC*`: 10 `PNG` + 10 `MSK` |
| `Chip_I.arc` | 2 | `I0034`: `PNG` + `MSK` |
| `Effect.arc` | 19 | animated effects: 9 `WIP`, 9 `MAT`, 1 `MSK` |
| `Rio.arc` | 324 | scripts, `WSC` |
| `Bgm.arc`, `Se.arc`, `Voice.arc` | 26, 120, 8 704 | music, sound effects and voices, Ogg Vorbis |
| `ccop_a.dat`, `ccop_b.dat`, `ED.dat` | | opening and ending movies: MPEG-1 program streams, 800×600 at 30 fps, Layer II sound; read by the `mpeg1` crate |

Name suffixes: `A`/`B`/`C` are variants (pose or time of day), `S` is
sepia (memories). One name can appear under several types: `TBYM0000` is
a `PNG` and its `MSK` mask.

## Packs (`.arc`) 🔶

All integers little-endian. No compression or encryption at this level.

| Offset | Size | Field |
|-------:|-----:|-------|
| 0 | 4 | type count `t` (1 to 255) |
| 4 | 12·`t` | per type: extension (4 bytes, ASCII, NUL-padded), member count, offset of its entry table |
| | | per type, at its table offset: 21 bytes per member |
| | | data |

An entry is the name (13 bytes, Shift-JIS, ended by a NUL and padded
with NULs, so at most 12 bytes long), the data size and the data offset
from the start of the file. Offsets and sizes are 32-bit.

Every shipped pack has the same layout, and `ArcWriter` writes it: types
in ASCII order, the entry tables right after the type table and one after
the other, names sorted by their Shift-JIS bytes within a type, and the
data right after the last table in table order with no padding; nothing
follows the last member.

## Pictures

A picture can be several members with the same name:

| Members | What they are |
|---------|---------------|
| `PNG` + `MSK` | an ordinary PNG (RGB) and its opacity mask |
| `WIP` (+ `MSK`) | a 24-bit WIPF picture, one or more frames (button states, animations; up to 92), and a mask with as many frames |
| `MSK` alone | transition and button masks |
| `MOS` | the mosaic area of some event pictures (`EVCC*`) |
| `ANM`, `TBL`, `TXT`, `MAT` | animation, table, text and effect data next to the pictures (not decoded) |

Census of the install: 757 `MSK` (1 046 frames) and 25 `MOS` (25 frames),
all 8-bit; 53 `WIP` (741 frames), all 24-bit. The fifth word of every
frame record is 0.

Three masks (`CHATWND`, `RAIN`, `RAIN3`) have a palette other than the
grey ramp. `CHATWND`'s palette is all black, so the mask is fully
transparent: applied as opacity it would hide the whole chat window
picture.

### WIPF 🔶

All integers little-endian.

| Offset | Size | Field |
|-------:|-----:|-------|
| 0 | 4 | `WIPF` |
| 4 | 2 | frame count `n` |
| 6 | 2 | bits per pixel, 8 or 24 |
| 8 | 24·`n` | per frame: width, height, x, y, unknown, packed size |
| | | per frame, in order: the palette (8 bits only: 256 BGRA colours, 1 024 bytes), then the packed pixels |

Unpacked, an 8-bit frame is one palette index per pixel; a 24-bit frame
is planar, the whole blue plane, then green, then red. The first frame is
usually the whole picture and the others are drawn over it at their
`x, y`.

In a mask the palette is almost always the grey ramp (entry `i` is grey
level `i`), so the index is the opacity. Otherwise the opacity is the
palette colour's level.

### LZSS 🔶

A 4 096-byte window filled with zeros, written from position 1. Each flag
byte gives eight items, lowest bit first: 1 is a literal byte; 0 is a
match of two bytes `b0 b1`, window offset `b0 << 4 | b1 >> 4` and length
`(b1 & 15) + 2` (2 to 17). Every byte produced is also written to the
window. Unpacking stops at width × height × bytes per pixel.

`wipf::lzss_encode` packs byte for byte as the Python VNTools do (the
first longest match among a run of the previous byte and the last 16
places that started with the same two bytes), so pictures re-encoded by
either tool are identical. It is not the encoder the game's pictures were
made with: re-encoded, the install's pictures take 97.6 MB instead of
93.1 MB.

## Scripts (`.wsc`) 🔶

`Rio.arc` holds the 324 scripts. Each byte is rotated left by two bits;
rotating right gives the script. A script is a run of instructions, one
opcode byte and its arguments, ending with `0xFF` and a tail (8 bytes in
every shipped script). All integers little-endian; strings are Shift-JIS,
ending with a NUL.

Each opcode has one fixed layout, so a script can be read to its end
without knowing what the opcodes do. The table (`wsc::layout`) was found
by reading every script of the install: each one is read to its end and
every jump lands on the start of an instruction.

| Letter | Field |
|:------:|-------|
| `B`, `H`, `I` | integer of 1, 2, 4 bytes |
| `s` | string the player never sees (file names) |
| `m`, `n`, `t` | message, speaker's name, scene title |
| `J` | u32 absolute target (from the start of the script) |
| `K` | u32 size of the block that follows the instruction |
| `C` | choice menu: u16 `n`, then `n` × (u16 id, text, 11 bytes) |

| Opcode | Layout | Meaning |
|-------:|--------|---------|
| `01` | `BHHKB` | if: skips the block when the condition fails |
| `02` | `C` | choice menu |
| `06` | `JB` | jump |
| `41` | `HBBm` | message |
| `42` | `HBBBnm` | message with the speaker's name |
| `E0` | `t` | scene title |
| `FF` | | end; the rest of the file is the tail |
| the other 53 | see `wsc::layout` | not yet identified |

In the install: 118 346 instructions, 63 227 texts (messages, names,
titles, choices) in 295 scripts, 1 961 jumps and blocks.

When a text changes size, every `J` target and `K` size is moved to where
its instruction ends up (`Script::rebuild`). Unchanged, a script rebuilds
byte for byte; with every text one byte longer, 80 of the 1 961 move. The
listing of `vntools advhd disasm` is the same text as the Python tool's
`wsc-strings --listing`.

### Text 🔶

63 227 texts: 41 629 messages, 21 175 speakers' names, 295 scene titles,
128 choices. Every one is valid Shift-JIS; none is empty and none holds a
control character. Messages carry the engine's `%` codes: every message
ends in `%K%P`; a few have `%XS48`…`%XE`, `%FF`, `%LC`. Ruby is written
`{base:reading}` (`{欧羅巴:ヨーロッパ}`), and 140 messages break lines with
the two characters `\n` (rankings, a technique's name).

`vntools advhd text` exports each script's texts as a PO file
(`<script>:<n>`, `n` the text's number in the script, the `ID` of the
Python tool's text files; D6) and writes translations back by rebuilding
the script (D21): in Shift-JIS, through a character map if one is given,
the jumps relocated, or in fixed mode every text kept at its size (padded
with spaces or cut). Rebuilt from the same translation, `Rio.arc` is byte
for byte the Python tool's `wsc-rebuild` output in both modes.
