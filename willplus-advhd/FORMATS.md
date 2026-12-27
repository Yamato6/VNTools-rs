# WillPlus AdvHD engine data formats

The WillPlus edition of CROSS†CHANNEL (2012) runs on WillPlus' AdvHD
engine. It is a different release from the FlyingShine one, which runs on
the FS engine (`flyingshine-fs`). Its data is in `.arc` packs.

Legend: ✅ confirmed in the executable, 🔶 read from the shipped files and
from prior work (VNTools, the Python tools; arc_unpacker), not yet checked
in the executable.

Build: `CROSSCHANNEL.exe`, 1 284 608 bytes, dated 2012-10-19,
SHA-256 `f1ecaa413053c6b3a40fd5a4f55135149b2ab5e1e1821061823c37b068d06b7d`;
`CROSSCHANNEL.dll`, 699 904 bytes,
SHA-256 `250f819b901c184a4da81f4cc2021b7c545a53eada586cb1aab99dcd8daac953`.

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
| `ccop_a.dat`, `ccop_b.dat`, `ED.dat` | | opening and ending movies, MPEG program streams |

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
