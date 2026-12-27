# FlyingShine FS engine data formats

CROSS†CHANNEL (FlyingShine, 2003) keeps its data in `.pd` packs.

Legend: 🔶 read from the shipped packs and from prior work (VNTools, the
Python tools), not yet checked in the executable.

Build: `cc.exe`, 720 896 bytes, dated 2003-09-15,
SHA-256 `12cdcfc78e2d37254f98d18cb3a25ede3942eacfc86ac8ead6c69100a05a59ba`.

## Install layout

| Path | Mode | Members | Contents |
|------|------|--------:|----------|
| `bgm.pd` | `PackOnly` | 26 | music, Ogg Vorbis (`.ogg`) |
| `cg.pd` | `PackOnly` | 1 125 | pictures, PNG (`.png`, 23 named `.PNG`) |
| `script.pd` | `PackPlus` | 315 | scripts: 311 `.dsf`, 4 `.def` (`global`, `omake`, `player`, `system`); Shift-JIS text, one command per line |
| `se.pd` | `PackOnly` | 121 | sound effects, Ogg Vorbis |
| `voice.pd` | `PackOnly` | 8 999 | voices, Ogg Vorbis |
| `ccop_a.avi`, `ccop_b.avi`, `fs_logo.avi` | | | movies, outside the packs |
| `global.dat`, `omake.dat`, `system.dat` | | | files the game writes |

Every member is a whole file in a standard format: nothing needs
decoding past the pack.

## Packs (`.pd`) 🔶

All integers little-endian.

| Offset | Size | Field |
|-------:|-----:|-------|
| `0x00` | 8 | mode tag, `PackOnly` or `PackPlus` (no NUL) |
| `0x08` | 56 | zero |
| `0x40` | 8 | member count (u64) |
| `0x48` | 144 × count | directory |

Directory entry:

| Offset | Size | Field |
|-------:|-----:|-------|
| `0x00` | 128 | name, NUL-padded; the shipped names are ASCII without folders |
| `0x80` | 8 | offset of the data from the start of the pack (u64) |
| `0x88` | 8 | size of the data (u64) |

In `PackPlus` packs every data byte is stored XORed with `0xFF`; the
header and the directory are not. `PackOnly` stores the data as is.

The directory has room for 16 384 entries in all five packs: the unused
entries are zero and the first member's data starts at `0x240048`
(`0x48 + 16 384 × 144`) whatever the count. The data follows in directory
order with no gaps and ends at the end of the file. The member order is
not sorted (`script.pd` starts with `CCD0022a.dsf`, then `cca0002.dsf`).

`PackWriter` writes this layout (more entries than 16 384 grow the
directory instead), so rebuilding a pack from its members in the stored
order gives the shipped file byte for byte. The Python VNTools wrote the
data right after the used entries; `Pack` reads both layouts, since it
only follows the offsets.

## Extracted folders (`_pdinfo.json`)

`vntools fs extract` writes `_pdinfo.json` next to the members, as the
Python VNTools did, so folders extracted by either tool can be packed
again by the other:

```json
{
 "mode": "PackPlus",
 "order": [
  "CCD0022a.dsf",
  "cca0002.dsf"
 ]
}
```

`order` is written by a full extraction only; a filtered extraction keeps
the order of an earlier full one in the same folder. `vntools fs pack`
takes the mode from `--mode`, then from this file, then `PackPlus`; files
named in `order` keep their place and any other file follows, sorted by
its `/`-separated path. `_pdinfo.json` is never packed.
