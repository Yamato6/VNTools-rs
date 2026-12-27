# Yeti/Regista engine data formats

CROSS†CHANNEL -Final Complete- (PC, 2014) runs on Yeti's engine (Regista).
The PC release is a port of the Xbox 360 one, so its textures keep the
Xbox 360 layout. It is a different release from the FlyingShine one
(`flyingshine-fs`) and the WillPlus one (`willplus-advhd`). Its data is in
CRIWARE `.cpk` packs, read by the `criware` crate.

Legend: 🔶 read from the shipped files and from prior work (the Python
VNTools' Yeti Tools; yetireg_tools and yet-cc-rs for the LZSS), not
checked in the executable.

Build: `cc.exe`, 1 751 040 bytes, dated 2014-09-09,
SHA-256 `d9b6405bceb2f12f57d24bb3e32825d8beec6903f499dc98b48cfacb9c17853e`;
`cc.dll`, 896 000 bytes,
SHA-256 `8388ff015c40528364569eb36c300bb9e76a26e680bf73d6d8a11e16f437a748`.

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
| `movie\CCOP.wmv`, `CCOP_B.wmv`, `ED.wmv` | opening and ending movies, Windows Media |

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
