# Favorite FVP engine data formats

星空のメモリア -Wish upon a Shooting Star- HD (Favorite, Steam release)
runs on Favorite's FVP engine (Favorite View Point System). Its data is in
`.bin` packs and one compiled script, `Hoshimemo_HD.hcb`.

Legend: ✅ confirmed in the executable, 🔶 read from the shipped files and
from prior work (VNTools, the Python tools), not yet checked in the
executable.

Build: `HoshiMemo_HD.exe`, 625 664 bytes, dated 2023-05-08,
SHA-256 `81a156e0a76b140b7f1aa4d97e363882a3c1bd5699d297c9e21c807104a687bb`.

## Install layout

| Path | Members | Contents |
|------|--------:|----------|
| `bgm.bin`, `bgm2.bin` | 47, 44 | music, Ogg Vorbis |
| `graph_bg.bin` | 480 | backgrounds, NVSG pictures |
| `graph_vis.bin`, `graph_vis1.bin`, `graph_vis2.bin` | 326, 332, 80 | pictures, NVSG |
| `se.bin`, `se_env.bin`, `se_sys.bin` | 222, 64, 13 | sound effects, RIFF WAVE |
| `voice.bin`, `voice2.bin` | 28 458, 24 | voices, Ogg Vorbis |
| `graph\` | 1 060 files | NVSG pictures as loose files |
| `graph_bs\` | 608 files + `graph_bs.bin` | NVSG pictures, loose and packed (same names) |
| `Hoshimemo_HD.hcb` | | the whole script: bytecode, text and system settings |
| `movie\01.wmv` | | opening movie |

Members have no extension: the kind is in the first bytes (`OggS`,
`RIFF`, `hzc1` for NVSG pictures). `vntools fvp extract` adds `.ogg` and
`.wav`; NVSG pictures stay without one, as the engine names them.

## Packs (`.bin`) 🔶

All integers little-endian.

| Offset | Size | Field |
|-------:|-----:|-------|
| 0 | 4 | member count `n` |
| 4 | 4 | size of the name block in bytes |
| 8 | 12·`n` | table: per member, name offset (from the start of the name block), data offset (from the start of the file), data size |
| 8 + 12·`n` | | name block: names in Shift-JIS, each ended by a NUL |
| | | data |

Offsets and sizes are 32-bit, so a pack holds at most 4 GiB
(`graph_vis.bin`, the largest, is 1.9 GB).

Every shipped pack has the same layout, and `PackWriter` writes it: the
data starts right after the name block and follows the table order with
no padding, and nothing follows the last member. In 11 packs the table is
sorted by the names' bytes and the name block follows the table order.

`graph_bs\graph_bs.bin` is the exception: its names are Japanese
(`CHR_かーくん_基_乗り`…), and it stores two orders.
- The table (and the data) is in the order of Windows' sort, which ignores
  case and puts the full-width digit `２` before letters (`乗り_表情`
  before `乗りL`, `メイド服２_吹出L_表情` before `メイド服L`).
- The name block is in code point order.
`Pack::name_order` returns the name block's order and
`PackWriter::with_name_order` writes it back, so this pack also rebuilds
byte for byte. `vntools fvp pack` writes the names in table order, as the
Python tool does. The engine finds a name through its offset, so the
order of the block does not matter to it.

How the engine looks names up (a binary search over the table would need
it sorted) has not been checked in the executable; a rebuilt pack keeps
the original table order, which `extract` records in the `NNNN_` prefix of
each file.

## NVSG pictures 🔶

A picture is a `hzc1` header, an `NVSG` header and the pixels compressed
with zlib. All integers little-endian.

| Offset | Size | Field |
|-------:|-----:|-------|
| 0 | 4 | `hzc1` |
| 4 | 4 | size of the unpacked pixels |
| 8 | 4 | size of the next header: 32 |
| 12 | 4 | `NVSG` |
| 16 | 2 | 256 in every picture |
| 18 | 2 | pixel format (below) |
| 20 | 2 | width |
| 22 | 2 | height (of one frame) |
| 24 | 2 | x, where the picture is drawn |
| 26 | 2 | y |
| 28 | 2 | 0 in every picture |
| 30 | 2 | 0 in every picture |
| 32 | 4 | frame count for format 2, 0 otherwise |
| 36 | 4 | 0 in every picture |
| 40 | 4 | 0 in every picture |
| 44 | | zlib stream (`78 DA`, best compression) |

| Format | Pixels | Pictures |
|-------:|--------|---------:|
| 0 | blue, green, red | 1 345 |
| 1 | blue, green, red, alpha | 1 480 |
| 2 | BGRA frames, one below the other (5 to 32 frames) | 608 |
| 3 | one grey byte | 49 |
| 4 | one byte, 0 or 1: a mask | 12 |

The counts are over the 3 494 pictures of the install: those in the packs
and the loose ones in `graph\` and `graph_bs\` (the 608 pictures of
`graph_bs.bin` are counted twice, packed and loose). Rows run top to
bottom with no padding, and the unpacked size is always width × height ×
frames × bytes per pixel.

Format 4 is used only by the twelve emoji glyphs `graph\gaiji_ase`,
`gaiji_heart`, `gaiji_ikari` and `gaiji_shiru` (156, 234 and 102 pixels
square). The Python tool does not know it. `vntools fvp decode` writes it as
a grey PNG with 1 drawn as 255, and `encode` stores grey 128 and above as 1.

Two backgrounds of `graph_bg.bin` have damaged data:
- `BG019_000b`: the zlib checksum (Adler-32) is wrong, but the pixels are
  complete;
- `BG020_010b`: the stream ends 39 bytes before the 9 547 200 bytes of
  pixels.
`nvsg::decode` refuses both. `nvsg::decode_lenient`, which the command
line uses, ignores the checksum, fills the missing bytes with zeros, and
reports the damage. How the engine deals with them has not been checked.

The pictures `vntools fvp encode` writes are compressed with miniz_oxide
at its best level, so their bytes differ from the shipped ones (made with
zlib), but they decode to the same pixels.
