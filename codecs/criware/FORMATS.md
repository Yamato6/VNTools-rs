# CRIWARE container formats

CRI Middleware's packs, the tables that describe them and their compression.

| | |
|---|---|
| **Used by** | many games; read here in CROSS†CHANNEL -Final Complete- (PC, 2014; see [`yeti-regista`](../../engines/yeti-regista/FORMATS.md)) |
| **Values** | big-endian in the tables |

**What is where**

| Part | Section |
|---|---|
| `@UTF`, the tables that everything is made of | [`@UTF` tables](#utf-tables-) |
| `.cpk`, the packs, and how to write one again | [`.cpk` packs](#cpk-packs-), [Rewriting](#rewriting) |
| CRILAYLA, the compression of the members | [CRILAYLA](#crilayla-) |
| HCA, the sound | [HCA](#hca-) |

**Marks.** 🔶 read from the shipped files and from prior work (the Python
VNTools' Yeti Tools; cripaktools, CriPakTools, the PyCriCodecs notes and The VG
Resource Wiki for the CPK modes), not checked in a program. None of it comes
from CRI's own code.

* [`@UTF` tables](#utf-tables-)
* [`.cpk` packs](#cpk-packs-)
* [CRILAYLA](#crilayla-)
* [HCA](#hca-)

## `@UTF` tables 🔶

Every table of a pack is one. Big-endian; the four offsets count from the
byte after the size (offset 8).

| Offset | Type | Field |
|-------:|------|-------|
| 0x00 | `@UTF` | signature |
| 0x04 | u32 | size of the rest of the table |
| 0x08 | u32 | rows offset |
| 0x0C | u32 | strings offset |
| 0x10 | u32 | data (blobs) offset |
| 0x14 | u32 | table name (string offset) |
| 0x18 | u16 | columns |
| 0x1A | u16 | row length |
| 0x1C | u32 | rows |
| 0x20 | | column definitions |

A column is a flags byte and a u32 string offset with its name; a
constant column is followed by its value. A flags byte of 0 is padding
seen in some tables: three more bytes are skipped and the flags follow.

| Flags high nibble | Storage |
|---|---|
| `0x10` | zero: every row reads 0, nothing stored |
| `0x30` | constant: the value follows the column definition |
| `0x50` | per row: each row stores the value |

| Flags low nibble | Type | Bytes |
|---|---|---:|
| 0, 1 | u8 (signed and unsigned) | 1 |
| 2, 3 | u16 | 2 |
| 4, 5 | u32 | 4 |
| 6, 7 | u64 | 8 |
| 8 | f32 | 4 |
| 0xA | string: u32 offset into the strings | 4 |
| 0xB | blob: u32 offset into the data, u32 size | 8 |

Rows follow each other, `row length` bytes apart, each with its per-row
values in column order. Strings are null-terminated (UTF-8 here).

CRIWARE writes the strings in this order: `<NULL>`, the table name, the
column names (each followed by its constant's string, if any), then the
row strings; each string once. The strings are padded so the blobs start
on a multiple of 8, and the table ends on one. Writing a table this way
gives back every table of the install byte for byte.

Encrypted tables do not start with `@UTF`: each byte is XORed with the low
byte of `m`, which starts at `0x655F` and is multiplied by `0x4115` after
each byte. The tables of this game are not encrypted.

## `.cpk` packs 🔶

Each table sits in a packet: a 4-byte signature, u32 `0xFF`, u64 size of
the table (little-endian), then the table.

| Packet | Offset | Table |
|---|---|---|
| `CPK ` | 0 | `CpkHeader`, one row: `ContentOffset`, `ContentSize`, `TocOffset`, `ItocOffset`, `ItocSize`, `EnabledPackedSize`, `EnabledDataSize`, `Files`, `Align`, `CpkMode`, `Tvers`… |
| `TOC ` | `TocOffset` | one row per member: `DirName`, `FileName`, `FileSize`, `ExtractSize`, `FileOffset`, `ID` |
| `ITOC` | `ItocOffset` | `CpkItocInfo`, one row: `FilesL`, `FilesH`, `DataL`, `DataH` |

An offset of 0 or all ones means the table is absent. With a TOC, a
member's offset is `FileOffset` plus the smaller of `TocOffset` and
`ContentOffset`.

With only an ITOC (`CpkMode` 0) members have no names. `DataL` and `DataH`
are blobs holding `CpkItocL` and `CpkItocH` tables of `ID`, `FileSize`,
`ExtractSize`: `DataL` for members whose stored and real sizes are both
under 0x10000 (u16 sizes), `DataH` for the rest (u32 sizes). Members are
laid out in ID order from `ContentOffset`, each starting on a multiple of
`Align`. The string `(c)CRI` ends the area before the ITOC. `Align` is a
u16 column; a pack giving a larger value is refused (the Python tool takes
any value, which lets a damaged header ask for gigabytes of padding).

A member whose `ExtractSize` differs from `FileSize` is CRILAYLA. The
header's `EnabledDataSize` is the sum of the stored sizes and
`EnabledPackedSize` the sum of the real ones; `ContentSize` sums the
stored sizes rounded up to `Align`. The file ends right after the last
member.

All six packs of CROSS†CHANNEL -Final Complete- are `CpkMode` 0 with only
an ITOC, `Align` 2048, tool `CPKMC2.30.07, DLL3.00.07`:

| Pack | Members | ContentOffset | Compression |
|---|---:|---:|---|
| `bg.cpk` | 3 437 | 0x9000 | all CRILAYLA |
| `bgs.cpk` | 3 437 | 0x9000 | none |
| `sys.cpk` | 12 | 0x1000 | none (Yeti LZSS inside, see `yeti-regista`) |
| `bgm.cpk` | 27 | 0x1000 | none (HCA) |
| `se.cpk` | 241 | 0x1800 | none (HCA) |
| `vo.cpk` | 15 050 | 0x1E000 | none (HCA) |

In `bg.cpk` every member is large, so `DataL` has no rows and its columns
are zero-storage. When a rewrite needs rows there, such columns are
written per row (the Python tool kept them zero, which turned every
member it put there into ID 0 of size 0).

### Rewriting

`Cpk::write_itoc` keeps the header area up to the ITOC, rebuilds the ITOC
with the new sizes (moving members between `DataL` and `DataH` as their
sizes require), updates `ItocSize`, `ContentOffset`, `ContentSize`,
`EnabledDataSize`, `EnabledPackedSize` and `Files`, and lays the members
out again. Replaced members are stored uncompressed (the game reads
both). With nothing replaced, each of the six packs comes back byte for
byte.

## CRILAYLA 🔶

| Offset | Type | Field |
|-------:|------|-------|
| 0x00 | `CRILAYLA` | signature |
| 0x08 | u32 | decompressed size, without the prefix |
| 0x0C | u32 | where the stored prefix starts, minus 0x10 |
| 0x10 | | bitstream |
| 0x10 + prefix | 0x100 bytes | the first 0x100 bytes of the output, stored |

The output is the stored 0x100 bytes followed by the decompressed data.
The bitstream is read from its last byte towards its first, each byte from
its high bit, and fills the output from its last byte towards its first:

- bit 0: an 8-bit literal;
- bit 1: a 13-bit offset `d` and a length: copy from `d + 3` bytes above
  the byte being written. The length is 3 plus fields of 2, 3, 5 and 8
  bits, each read only while the previous one was all ones, then 8-bit
  fields while they are 255.

`ExtractSize` in the ITOC counts the prefix too.

## HCA 🔶

Sound members (`bgm`, `se`, `vo`) start with `HCA\0`; encrypted HCA sets
the high bit of those four bytes. They are copied out as they are.
All those looked at (over 100 of the three packs) are version 2.0 at 48 000 Hz,
without encryption (`ciph` 0). `vntools-gui` plays them; its decoder gives the
same samples as FFmpeg with the opposite sign, and leaves out the encoder's
delay and padding that the header tells.
