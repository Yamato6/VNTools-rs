# BGI / Ethornell data formats

The packs, compression, pictures, sound and scripts of BGI, the Buriko General
Interpreter, also known as Ethornell.

| | |
|---|---|
| **Engine** | BGI / Ethornell |
| **Game read** | 大図書館の羊飼い (August, 2013) |
| **Program** | `BGI.exe`, version 1.566.3, 5 181 440 bytes |
| **SHA-256** | `7c405e4524245fde4b68cdbb49bb7c80dc8d24d0796e7a34880ac7eb50542c9d` |
| **Values** | little-endian; names in Shift-JIS |

**What is where**

| Files | Format | Section | `vntools bgi` |
|---|---|---|---|
| `.arc` | packs | [`.arc` packs](#arc-packs) | `list`, `extract`, `repack`, `pack` |
| compressed members | DSC, and BSE in later games | [DSC](#dsc), [BSE](#bse) | undone by `extract` |
| pictures | CompressedBG, or raw | [CompressedBG](#compressedbg), [Raw pictures](#raw-pictures) | PNG |
| sound | `bw` | [Sound](#sound) | Ogg |
| scripts | `BurikoCompiledScriptVer1.00` | [Scripts](#scripts), [Text](#text) | `disasm`, `text` |

**Source.** Everything was read from the shipped files and from prior work
(the Python VNTools' BGI Tools, and GARbro through it). Nothing was checked in
the program, which is packed.

* [Install layout](#install-layout)
* [`.arc` packs](#arc-packs)
* [Byte generator](#byte-generator)
* [DSC](#dsc)
* [BSE](#bse)
* [Raw pictures](#raw-pictures)
* [CompressedBG](#compressedbg)
* [Sound](#sound)
* [Scripts](#scripts)

## Install layout

64 `.arc` packs with 40 897 members, 7.1 GB.

| Pack | Contents |
|------|----------|
| `data01000` | scripts: 232 |
| `data02001` to `data02850`, `data02900` | pictures: CompressedBG |
| `data02890` | 24 `BF_Movie` animations (`.bmv`), not read; 2 `.mpg`, MPEG-1, read by [`mpeg1`](../../codecs/mpeg1/FORMATS.md) |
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

## Raw pictures

647 members of `sysgrp`, all in DSC, and the loose pictures of the English
patch: 638 of 32 bits, 3 of 24 and 6 of 8.

| Offset | Type | Field |
|--------|------|-------|
| 0x00 | i16, i16 | width, height |
| 0x04 | i16 | bits per pixel: 8 (grey), 24 (BGR) or 32 (BGRA) |
| 0x06 | i16 | 1 if the pixels are scrambled; no game at hand has them, and they are not read |
| 0x08 | u8[8] | zeros |
| 0x10 | u8[] | pixels, from the top line down, without padding |

Edited pictures are written in this form, in DSC, whatever the original was.

## CompressedBG

All the other pictures, 9 119.

| Offset | Type | Field |
|--------|------|-------|
| 0x00 | char[16] | `CompressedBG___\0` |
| 0x10 | u16, u16 | width, height |
| 0x14 | u32 | bits per pixel: 8, 24 or 32 |
| 0x18 | u8[8] | zeros |
| 0x20 | u32 | version 1: size of the runs; version 2: 0 |
| 0x24 | u32 | key of the generator, with `magic` 0 |
| 0x28 | u32 | size of the table |
| 0x2C | u8, u8 | sum and xor of the table's bytes |
| 0x2E | u16 | version: 1 or 2 |
| 0x30 | u8[] | table, each byte plus one of the generator |

| | 8 bits | 24 bits | 32 bits |
|---|---|---|---|
| version 1 | 69 | 668 | 43 |
| version 2 | none | 1 638 | 6 701 |

Numbers of variable size have seven bits per byte, the lowest first; the high
bit tells that more follow. Bits are read from the highest of each byte.

The Huffman codes are given by the weights of their symbols. Until one node
is left, the two lightest ones, the first ones among equals, become the
branches (0, then 1) of a new node at the end of the list. In version 2, if
node 0 is still free when the second is chosen, node 1 is not looked at.

### Version 1

The table has 256 weights, as numbers of variable size. The data are the
codes of as many bytes as 0x20 says: runs, each with its length as a number
of variable size. The first is of bytes, the next of zeros (with nothing
after the length), and so on. What is left of the picture is zeros.

Each byte is then added to the mean, rounded down, of the same channel of the
pixels at its left and above it, or to the only one there is.

### Version 2

Blocks of 8x8 pixels, as in JPEG, in planes Y, Cb and Cr, all of full size
(with 8 bits, only one). The table is two quantisation tables of 64 bytes,
line by line: that of Y and that of the colours. After it:

| Type | Field |
|------|-------|
| number[16] | weights of the code of the first coefficients |
| number[176] | weights of the code of the others |
| u32[rows] | offset of each row of blocks, from the first weight |
| u32 | offset of the alpha channel; only with 32 bits |

A row has a bit per block, all set in this game and not looked at, then the
number of coefficients (64 per block and plane) as a number of variable size,
and the coefficients of the blocks of each plane:

- The first of every block: the code of a size, and so many bits with the
  difference with that of the block before, also between planes. As in JPEG,
  a number that starts with a 0 bit is negative: `n - 2^size + 1`.
- From the next whole byte, the others of every block, in zigzag order. The
  code 0 ends the block and 0x0F skips 16 places; in the rest the low four
  bits are places to skip and the high four the size of the number.

Every row ends exactly with its last block, in all 8 339 pictures.

Coefficients are multiplied by the quantisation table and go through the
inverse DCT of Arai, Agui and Nakajima, first by columns and then by lines,
in 32-bit floats. A level is `128 + (v >> 3)`, with `v` cut to an integer;
below 0 it is 0, from 256 to 383 it is 255, and above it is 0. The colours:

```text
R = Y + 1.402 Cr - 178.956
G = Y - 0.34414 Cb - 0.71414 Cr + 135.95984
B = Y + 1.772 Cb - 226.316
```

The alpha channel starts with a u32, 1; with another value the picture has
none (all of this game's have it). Then it is packed, one byte per pixel of
the whole blocks. A control byte goes before every eight items, for them from
its lowest bit: 0 is a byte as it is and 1 a copy, in a u16:

| Bits | Field |
|------|-------|
| 0 to 5 | pixels to the right, signed |
| 6 to 8 | lines up, as a negative number of three bits; 0 is the same line |
| 9 to 15 | length minus 3 |

### Differences with the Python tool

Its pixels are the same but for two faults (it decodes version 2 as GARbro
does):

- It stops reading a row once its last byte is taken, and loses the
  coefficients that are left in it. About one picture in seven has a block
  that differs, by little.
- It takes the table of offsets for one longer than it is with 24 bits, so in
  pictures up to 192 pixels wide it starts the first row before the data. 28
  thumbnails of `data02810` come out with their first 8 lines grey or not at
  all.

## Sound

`bw`: all the voices, effects and music, 30 770 members, 23 of them (in
`system`) in DSC.

| Offset | Type | Field |
|--------|------|-------|
| 0x00 | u32 | size of the header, 0x40 |
| 0x04 | char[4] | `bw  ` |
| 0x08 | u32 | size of the Ogg file |
| 0x0C | u32 | samples: the position of its last page |
| 0x10 | u32 | sampling rate |
| 0x14 | u32 | channels |
| 0x18 | u8[0x28] | zeros, but for a 3 at 0x30 |
| 0x40 | u8[] | an Ogg Vorbis file |

The header made from each Ogg file is the game's in all of them. Music tracks
are in two members, `NAME_head`, which plays once, and `NAME_loop`, which
repeats.

## Scripts

`BurikoCompiledScriptVer1.00`: the 232 members of `data01000`, all in DSC.

| Offset | Type | Field |
|--------|------|-------|
| 0x00 | char[0x1C] | `BurikoCompiledScriptVer1.00\0` |
| 0x1C | u32 | size of the header, from here to the code |
| 0x20 | u32 | 0 |
| 0x24 | u32 | function count |
| 0x28 | | for each function, its name, a NUL and the u32 offset of its code |
| | u8[] | zeros up to the code |
| | u32[] | instructions |
| | | strings, Shift-JIS with a NUL each, in any order |

Offsets of code and strings are from the start of the code. An instruction is
the word of its operation and its operands:

| Operation | Operands | Use |
|-----------|----------|-----|
| 0x00 | 1 | pushes a number |
| 0x01 | 1 | pushes the offset of an instruction |
| 0x03 | 1 | pushes the string at an offset |
| 0x02, 0x08, 0x09, 0x0A, 0x19 | 1 | |
| 0x7E | 1 | the name of the function called next, for debugging |
| 0x7F | 2 | the name of the source file and the line, for debugging |
| 0x140 | 0 | shows a message |
| 0x17, 0x3F; 0x7B 🔶 | 1; 3 | from prior work, not in this game |
| others | 0 | |

Nothing tells where the instructions end: the strings start at the lowest
offset that an instruction uses. With this table every script's instructions
end exactly there, and so do those of the English patch's 218 loose scripts.
In 21 of those some 0x7E point past the end of the file, and they run anyway,
so only strings that are pushed have to be there.

Strings are numbered by the instructions that push them (0x03), from 0. A
translated script keeps the numbers.

### Text

| Instructions | Text |
|--------------|------|
| `03 text`, `140` | a message |
| `03 name`, `03 text`, `140` | a message and the name of its speaker |
| `03 text`, `09 2` | a choice, if it is not ASCII (else it is a file) |
| `7E PrintMultiMessage` and, for each speaker, `03 text`, `03 name`, `00 n` | a line said by several at once |
| `7E Voice`, `03 file` | the voice of the next message |

The game has 69 148 messages, 41 276 names and 125 choices, up to 140 bytes
long. The patch has texts of 171 bytes, so there is no limit there. Two marks
are in them: `<R reading>word</R>`, a reading over a word (55 messages; the
patch has none), and `&` as the last character of 41 messages, whose meaning
was not looked for; the patch leaves it out in 3 of them.

`vntools bgi text apply` adds the new strings at the end of the file and
changes the operands of their 0x03, as the Python tool does. If the first
string of all is no longer used, all the strings are written again, or the end
of the instructions would be lost.

With `--loose` it writes only the scripts that change, one file each and not
compressed, which is the form of the English patch. Since the game takes loose
files first, a translation inside `data01000.arc` is not seen where a patch
has a loose script of the same name.

### Differences with the Python tool

It looks for the word 3 instead of reading the instructions, so a number 3
before the right word passes for a string. In `tos30025` and `tos31205` it
takes one for the start of the strings and loses 482 of their messages; it
sees the text of the others whole, with the same numbers.
