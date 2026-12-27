# NeXAS engine data formats

マジこい！ (Minato Soft, 2009; 真剣で私に恋しなさい！！) runs on NeXAS, GIGA's
engine. The Python VNTools' NeXAS Tools were made for its 2012 sequel,
マジこい！S; the packs are the same.

Legend: 🔶 read from the shipped files and from prior work (the Python
VNTools' NeXAS Tools; GARbro for the pack and its Huffman coding), not
checked in the executable.

Build: `まじこい.exe`, 1 566 208 bytes,
SHA-256 `92bb353fcb4e5fb1af03caa1ede31ef764910d46b9251099c081a34db95d9d7f`.

All values are little-endian; names and texts are Shift-JIS.

## Install layout

| File | Contents | Compression |
|------|----------|-------------|
| `Bgm.pac` | music: 116 Ogg Vorbis, 58 of them repeated | none |
| `Se.pac` | sound effects: 256 Ogg | none |
| `Voice.pac`, `Voice2`, `Voice3`, `Voice4` | voices: 12 454, 11 804, 17 330 and 14 811 Ogg | none |
| `Update.pac` | 5 Ogg voices | none |
| `Config.pac` | data tables: 19 `.dat` | zlib |
| `Script.pac` | scripts: 27 `.bin` | zlib |
| `Face.pac` | message window faces: 16 264 PNG | zlib |
| `Stand.pac` | character sprites: 16 558 PNG, 6 507 `.spm` | zlib |
| `System.pac` | interface and effects: 5 638 PNG, 153 Ogg, 126 `.spm`, 92 BMP, 19 `.fil`, 1 JPEG and 69 leftover `Thumbs.db` | zlib |
| `Visual.pac` | event pictures and backgrounds: 961 BMP | zlib |
| `Thumbnail.pac` | 973 BMP | LZSS |
| `Movie\*.mpg` | opening and six endings, MPEG-1, outside the packs | |

## `.pac` packs 🔶

| Offset | Size | Field |
|-------:|------|-------|
| 0x00 | 4 | `PAC\0` |
| 0x04 | u32 | member count |
| 0x08 | u32 | compression, for every member |
| 0x0C | | members' data, in index order with no gaps |
| end − 4 − n | n | index, Huffman-coded, every byte inverted |
| end − 4 | u32 | n |

An index entry is 0x4C bytes: the name (64 bytes, padded with NULs), then
u32 offset, u32 size and u32 stored size. Names may hold `\` folders (none
in this game).

| Compression | Members |
|---:|---|
| 0 | stored |
| 1 | LZSS |
| 2 | Huffman |
| 3 | zlib |
| 4 | zlib, stored when that is not smaller (sizes equal) |

Games before this one keep a plain index right after the header, with
names of 64 or 32 bytes (from GARbro; no such pack was at hand).

**Repeated names.** Some packs hold several members with one name (upper
and lower case taken as the same):

| Pack | Names repeated | of them, with different contents |
|---|---:|---:|
| `Bgm.pac` | 58 | 0 |
| `Face.pac` | 5 769 | 1 117 |
| `System.pac` | 461 | 33 |
| `Voice4.pac` | 7 | 0 |

Which one the game loads is not known yet. The Python tool keeps the last
when extracting, and refuses to write such packs. Here the first keeps its
name on disk and the rest get a number, `day10.png` and `Day10~2.png`; the
number only depends on the index, so packing with the original at hand puts
each file back in its place.

**Rewriting.** Taking the members as stored, all 14 packs are rebuilt byte
for byte, index included. Edited members are compressed as the pack does;
the zlib ones come out different from what the game's packer would write.

### Huffman coding

Bits are read from the highest of each byte. The tree comes first, in
preorder: bit 1 is an inner node, followed by its left and right children;
bit 0 is a leaf, followed by its 8-bit symbol. The codes follow: 0 goes
left, 1 goes right.

The shape of the tree depends on how ties are settled. The packer's way,
found by trying variants until all 14 indexes came out the same:

1. The symbols present, in ascending order, form an array that is made a
   binary min-heap by frequency, sifting down from the middle to the root.
2. Sifting down picks the right child only if it is less frequent than the
   left one, and stops when the node is no more frequent than that child.
3. While there are two nodes or more: take the root off (the last node
   takes its place and is sifted down), then replace the new root by a node
   with the first as its left child and the second as its right one, and
   sift it down.

### LZSS

The common one: a window of 4 096 bytes, all zeros, written from 0xFEE; a
flag byte before each 8 items, read from its lowest bit; 1 is a literal
byte, 0 is two bytes: position (low 8 bits, then 4 in the high half of the
second byte) and length − 3 in the low half.

The packer is the classic one with binary search trees (Okumura's), which
the encoder here follows: all 973 members of `Thumbnail.pac` begin with its
exact output. After it they carry up to 16 leftover bytes, which mean
nothing: decoding stops at the member's size.
