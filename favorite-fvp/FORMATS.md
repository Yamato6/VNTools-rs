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
