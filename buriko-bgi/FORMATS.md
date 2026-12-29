# BGI / Ethornell data formats

大図書館の羊飼い (August, 2013) runs on BGI, the Buriko General Interpreter,
also known as Ethornell.

Everything here was read from the shipped files and from prior work (the
Python VNTools' BGI Tools, and GARbro through it). Nothing was checked in the
executable, which is packed.

Build: `BGI.exe`, 5 181 440 bytes, version 1.566.3,
SHA-256 `7c405e4524245fde4b68cdbb49bb7c80dc8d24d0796e7a34880ac7eb50542c9d`.

All values are little-endian; names are Shift-JIS.

## Install layout

64 `.arc` packs with 40 897 members, 7.1 GB.

| Pack | Contents |
|------|----------|
| `data01000` | scripts: 232 |
| `data02001` to `data02850`, `data02900` | pictures: CompressedBG |
| `data02890` | 24 `BF_Movie` animations and 2 MPEG-1 movies |
| `data03000` to `data05010` | sound: `bw` |
| `data10001` to `data10005` | interface themes: 8 pictures, 8 sounds and a text file each |
| `sysgrp` | interface pictures: 647 raw BGI |
| `sysprg` | the engine's own programs: 95 `._bp` |
| `system` | 25 sounds, 1 `._bp` and 2 OpenType fonts |

Files beside the packs replace the members of the same name; the English
patch comes in that form.

## `.arc` packs

| Offset | Type | Field |
|--------|------|-------|
| 0x00 | char[12] | `PackFile    ` (version 1) or `BURIKO ARC20` (version 2) |
| 0x0C | u32 | member count |
| 0x10 | record[count] | table |

Table record, 0x20 bytes in version 1 and 0x80 in version 2:

| Version 1 | Version 2 | Type | Field |
|-----------|-----------|------|-------|
| 0x00 | 0x00 | char[0x10], char[0x60] | name, padded with NULs |
| 0x10 | 0x60 | u32 | offset from the end of the table |
| 0x14 | 0x64 | u32 | size |
| 0x18 | 0x68 | u8[8], u8[0x18] | zeros |

Members follow in table order, without gaps. Most tables are sorted by name;
those of `data02890`, `data1000x`, `sysprg` and `system` are not. No game at
hand has version 2.

Names have no extension: what a member is shows in its first bytes, once the
layers below are off.

| First bytes | Kind |
|-------------|------|
| `CompressedBG___` | picture |
| i16 width, height, bits per pixel (8, 24, 32), flag (0, 1), then 8 zeros | raw picture |
| `BurikoCompiledScriptVer1.00\0` | script |
| `bw  ` at 4 | sound |
| u32 0x10 | the engine's bytecode (`._bp`) |
| `BF_Movie` | animation |

## Byte generator

It hides the code tables of DSC and CompressedBG. The state is a u32 key;
`magic` is a constant of the format (0x53440000 in DSC). Each step gives a
byte:

```text
low  = 20021 * (key & 0xFFFF)
high = ((magic | key >> 16) * 20021 + key * 346 + (low >> 16)) & 0xFFFF
key  = (high << 16 | low & 0xFFFF) + 1
byte = high & 0xFF
```

## DSC

A compressed layer over the whole member. Here it is on every script, `sysgrp`
picture and `._bp`, and on 23 sounds of `system`: 998 members.

| Offset | Type | Field |
|--------|------|-------|
| 0x00 | char[16] | `DSC FORMAT 1.00\0` |
| 0x10 | u32 | key of the generator |
| 0x14 | u32 | size of the data |
| 0x18 | u32 | number of symbols |
| 0x1C | u32 | 0 |
| 0x20 | u8[512] | code depth of each symbol plus a byte of the generator; 0 is no code |
| 0x220 | bits | symbols, from the highest bit of each byte |

The code is a canonical Huffman one: at each depth the lowest codes are the
symbols of that depth, in order. The game's codes are up to 20 bits deep.

- Symbols 0 to 255 are literal bytes.
- Symbol `256 + n` is followed by 12 bits, `d`: copy `n + 2` bytes from
  `d + 2` back. A copy may run into its own output. The byte just before
  cannot be the start of a copy.

`dsc::pack` does not give the bytes of the game's tool, but its output is 1 to
8 % smaller on this game's members. It keeps codes to 15 bits.

## BSE

An encrypted layer of later games, which may have DSC under it. No game at
hand has it; the reader follows the Python tool, and there is no writer.

| Offset | Type | Field |
|--------|------|-------|
| 0x00 | char[8] | `BSE 1.` and the rest of the version |
| 0x08 | u16 | version: 0x100 or 0x101 |
| 0x0A | u16 | checksum, not verified |
| 0x0C | i32 | key |
| 0x10 | u8[0x40] | encrypted bytes |
| 0x50 | u8[] | the rest, as it is |

A generator with signed 32-bit arithmetic, where the new key is also the
number it gives:

```text
0x100: key = swap(((key * 257 >> 8) + key * 97 + 23) ^ 0xA6CD9B75)
0x101: key = swap(((key * 127 >> 7) + key * 83 + 53) ^ 0xB97A7E5C)
```

`swap` exchanges the two halves. Each of 64 rounds takes four numbers: the
place (modulo 64, moving on to the next one not yet done), the shift (modulo
8), the direction (right if even) and the byte to subtract before rotating.
