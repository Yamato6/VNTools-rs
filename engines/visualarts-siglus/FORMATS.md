# SiglusEngine data formats

The scenes, pictures, sound and tables of SiglusEngine, the engine of
VisualArt's after RealLive.

| | |
|---|---|
| **Engine** | SiglusEngine, of VisualArt's |
| **Game read** | 星織ユメミライ Perfect Edition (tone work's, 2017) |
| **Program** | `SiglusEngine.exe`, 9 574 912 bytes |
| **SHA-256** | `2ceb3e4f8082add8ef67499ffad5e8a0e73b5c4302a73fd1b54c3744bf0d3753` |
| **Values** | little-endian; texts in UTF-16, but where it says otherwise |

**What is where**

| Files | Format | Section | `vntools siglus` |
|---|---|---|---|
| `Scene.pck` | the scripts | [`Scene.pck`](#scenepck), [Keys](#keys), [LZ](#lz) | `list`, `findkey` |
| the scenes in it | bytecode and strings | [Scenes](#scenes), [Bytecode](#bytecode), [Text](#text) | `disasm`, `text` |
| `.g00` | pictures | [`.g00` pictures](#g00-pictures) | PNG |
| `.nwa` | music and effects | [`.nwa` sound](#nwa-sound) | WAV |
| `.ovk` | voices | [`.ovk` voices](#ovk-voices) | Ogg |
| `.omv` | movies | [`.omv` movies](#omv-movies) | Ogg |
| `Gameexe.dat` | configuration | [`Gameexe.dat`](#gameexedat) | text |
| `.dbs` | tables | [`.dbs` tables](#dbs-tables) | CSV |

**Source.** Everything was read from the shipped files and from prior work:
the Python VNTools' Siglus Tools and, through it, GARbro, siglus_rs and
hiroshil/SiglusEngine. Nothing was checked in the program, and no written file
was tried in the running game. 🔶 marks what no file at hand has.

* [Install layout](#install-layout)
* [Keys](#keys)
* [LZ](#lz)
* [`Scene.pck`](#scenepck)
* [Scenes](#scenes)
* [Text](#text)
* [`.g00` pictures](#g00-pictures)
* [`.nwa` sound](#nwa-sound)
* [`.ovk` voices](#ovk-voices)
* [`.omv` movies](#omv-movies)
* [`Gameexe.dat`](#gameexedat)
* [`.dbs` tables](#dbs-tables)
* [Differences with the Python tool](#differences-with-the-python-tool)

## Install layout

The game with the English patch by hanabiworks, which replaces `Scene.pck` and
`Gameexe.dat`: 5 181 files. The only pack is `Scene.pck`; the rest are loose.

| Folder | Contents | Files |
|--------|----------|-------|
| root | `Scene.pck` (510 scenes) and `Gameexe.dat` | 2 |
| `g00` | pictures | 3 896 `.g00`: 1 727 of kind 0, 13 of kind 1, 2 156 of kind 2 |
| `bgm`, `wav` | music and effects | 637 `.nwa`, 3 `.ogg` |
| `koe` | voices | 594 `.ovk` with 37 882 voices |
| `mov` | movies | 40 `.omv`, 2 `.wmv` |
| `dat` | tables, fonts and `tcdata.tcr` | 3 `.dbs`, 2 `.ttf`, 1 |
| `gan` | animations | 2 `.gan` |

`.gan` and `tcdata.tcr` were not looked at.

## Keys

All are XOR with bytes that repeat (`crypto.rs`):

| Key | Bytes | Over |
|-----|-------|------|
| scene table | 256, in every game | every scene of `Scene.pck` |
| configuration table | 256, in every game | `Gameexe.dat` |
| JPEG key | 256, in every game | `.g00` of kind 3 🔶 |
| game's key | 16, of each game | the scenes and, if it says so, `Gameexe.dat` 🔶 |

This game's key, with the English patch, is
`EA F6 59 37 AD 33 8B CD 67 32 71 E3 20 47 B3 38`.

### Finding the game's key

With the scene table taken off:

1. A scene starts with its own size in the pack, which gives bytes 0 to 3.
2. Most of the rest is UTF-16 text and small numbers, so 0 is the most common
   byte: at each place modulo 16, the most common byte is the key's.
3. The key is good only if every scene then has its size and starts with
   `84 00 00 00` once unpacked.

## LZ

| Offset | Type | Field |
|--------|------|-------|
| 0x00 | u32 | size of the block, with these 8 bytes |
| 0x04 | u32 | size of the data |
| 0x08 | | the items |

A byte has the flags of the next eight items, lowest bit first:

- 1: a unit as it is;
- 0: a u16 `v`, which copies `(v & 15) + shortest` units from `v >> 4` units
  back. It may copy what it is writing.

| Variant | Unit | Shortest copy | Used in |
|---------|------|---------------|---------|
| bytes | 1 byte | 2 | everything else |
| pixels | 3 bytes | 1 | `.g00` of kind 0 |

## `Scene.pck`

| Offset | Type | Field |
|--------|------|-------|
| 0x00 | u32 | size of the header, 92 |
| 0x04 | {u32, u32}[10] | offset and count of each table |
| 0x54 | u32 | whether the game's key is used |
| 0x58 | u32 | size of a header of the source; 1 638 here, its use is not known |

| Table | Contents | Count here |
|-------|----------|------------|
| 0 to 2 | global variables: 8 bytes each, places of the names, names | 358 |
| 3 to 5 | global commands: the same | 130 |
| 6 | places of the scenes' names: offset and length in characters | 510 |
| 7 | names of the scenes | |
| 8 | places of the scenes: offset and size in table 9 | 510 |
| 9 | the scenes | |

The tables follow one another, and the scenes too, with nothing after them.
Each scene is an LZ block under the scene table and the game's key.

An edited pack is written with the changed scenes as literals only, and all
the rest copied. That needs table 9 to be the last one, as it is here.

## Scenes

| Offset | Type | Field |
|--------|------|-------|
| 0x00 | u32 | size of the header, 0x84 |
| 0x04 | {u32, u32}[16] | offset and count of each table |

| Table | Contents |
|-------|----------|
| 0 | bytecode; the count is its size |
| 1 | places of the strings: offset and length in characters |
| 2 | the strings; the count is that of table 1 |
| 3 | labels: a place in the bytecode each |
| 4 | numbered labels (`#z0`…): the same, 0 if the scene does not have it |
| 9 | where each of the scene's own commands starts |
| 10, 11 | places of their names, and the names |
| 15 | read flags: the line of the source of each |

The others were not needed. The order of the tables in the file changes from
scene to scene; the strings are the last thing in most of them, but in 68 they
are near the start. In 63 the strings are not in the order of their numbers.

Each UTF-16 unit of the string `n` is under XOR with `n * 28807`, its low 16
bits. The bytecode uses the strings only by number, so a translation changes
tables 1 and 2 and nothing else. New strings that do not fit in the place of
the old ones go to the end of the scene.

### Bytecode

A stack machine: a byte for the instruction and then its values, i32 but the
operators, which are a byte. Types are 10 (integer), 20 (string), 0 (nothing)
or one of the engine's objects.

| Byte | Instruction | Values |
|------|-------------|--------|
| 0x01 | line of the source | line |
| 0x02 | push | type, value (a string's number for type 20) |
| 0x03 | pop | type |
| 0x04 | copy | type |
| 0x05 | property | |
| 0x06 | copy element | |
| 0x07 | declare property | type, number |
| 0x08 | element | |
| 0x09 | argument | |
| 0x10, 0x11, 0x12 | go to; if true; if false | label |
| 0x13, 0x14 | call a label, for an integer or a string | label, types |
| 0x15 | return | types |
| 0x16 | end | |
| 0x20 | assign | type, type, argument list |
| 0x21 | operator with one value | type, operator |
| 0x22 | operator with two | type, type, operator (0x10 equal, 0x11 not equal) |
| 0x30 | command | argument list, types, named arguments, type of the result, and maybe a read flag |
| 0x31 | show the string as a message | read flag |
| 0x32 | the string is the name of the next message's speaker | |
| 0x33, 0x34 | start and end of a block of choices | |

"Types" is a count and as many types; the type -1 is a list, followed by its
own types. "Named arguments" is a count and as many numbers.

**The read flag of a command.** Some commands, such as choices, have a flag
after them, and nothing in the bytecode says which. Flags are numbered in
order through the scene and table 15 has the line of each: a command has one
if the next number follows it and that flag's line is the current one. One
case is not a flag though it looks like one: `03 00 00 00 00` is a pop that
drops the command's result, and not flag 3. With this rule every scene of the
game uses all the flags that it declares, in order.

## Text

| Kind | What it is | Here |
|------|------------|------|
| message | the string pushed before 0x31 | 127 420, of which 33 534 empty or blank |
| name | the string pushed before 0x32 | 60 611 |
| other | a string given to a command: choices, titles, messages on the telephone | 2 771 |

The strings given to commands are mostly names of files. These are not text:
those in ASCII without spaces, but words of letters only with a capital
(`SR`, `Sora`); the names of scenes; and marks of a state, which end in `_st_`
and a number.

**Voices.** An integer pushed before a message, `archive * 100000 + number`,
is its voice: 60500026 is number 26 of `koe/z0605.ovk`. Other integers may
look like one, so the number has to be in the archive.

**Codes.** `％Ａ` and `％Ｂ` (full width) are the family and given name of the
main character; `#N` is a line break on the telephone, whose messages start
with the sender in `【】`. A sentence may take several strings around a name.
The English patch joins those and leaves the others empty.

`Gameexe.dat` uses the names too: `#CHRKOE.nnn` has the voice settings of each
character by its name, and `#NAMAE` changes the name that is shown.

## `.g00` pictures

| Offset | Type | Field |
|--------|------|-------|
| 0x00 | u8 | kind |
| 0x01 | u16, u16 | width, height |
| 0x05 | | contents, by kind |

**Kind 0.** An LZ block of pixels, BGR by rows. The size of the data in its
header is width × height × **4**, as if they had 32 bits, in all 1 727
pictures.

**Kind 1.** An LZ block: a u16 with the count of colours, the colours (BGRA)
and a byte for each pixel. An index past the last colour is the last one. The
13 pictures have 42, 51 or 239 colours.

**Kind 2.** Regions: the states of a button, the letters of a word, the faces
of a character.

| Type | Field |
|------|-------|
| u32 | count of regions |
| i32[6] each | first column and row, last column and row, and the point that the game places |
| | LZ block |

The block has the count again, a u32 offset and size for each region (size 0 if
there is nothing to draw), and the regions:

| Offset | Type | Field |
|--------|------|-------|
| 0x00 | u16, u16 | 1, and the count of parts |
| 0x04 | u32[4] | x, y, width and height of what can be seen |
| 0x14 | u32[2] | the point again |
| 0x1C | u32[2] | width and height of the region |
| 0x24 | | zeros, up to 0x74 |

| Offset | Type | Field of a part |
|--------|------|-----------------|
| 0x00 | u16, u16 | x and y in the region |
| 0x04 | u16 | 0 or 1, its use is not known |
| 0x06 | u16, u16 | width, height |
| 0x0A | | zeros, up to 0x5C |
| 0x5C | | pixels, BGRA |

No part of these pictures goes out of its region. In 1 622 pictures no region
is over another, and in 534 some are.

**Kind 3.** 🔶 A JPEG under its key.

**Faces.** `CG_XX_BASE___000` and the sprite `BS_AZ11_01B` have no face: it is
in `CG_XX_FACE` and `BS_AZ11_face`, with a region for each expression. Most dresses share the faces of their group, with an `x` for the
last digit (`BS_RK30_01B` has `BS_RK3x_face`), and some poses have their own
(`BS_MG10_04B` has `BS_MG1x_face_04`). 1 812 pictures have a file with faces by
their name. The face goes where its point is over that of the picture: this
moves the faces of 44 sprites (42 `BU_RK3…`, which have a smaller file, and the
two `…_SR20_50B`), and in the rest both points are the same. A `CG_XX_BASE` of
kind 0 has no point, and that of its faces is 0, 0.

## `.nwa` sound

| Offset | Type | Field |
|--------|------|-------|
| 0x00 | u16, u16 | channels, bits |
| 0x04 | u32 | samples per second |
| 0x08 | i32 | level: -1 plain samples, 0 to 5 |
| 0x0C | u32 | whether there are repeats |
| 0x10 | u32 | blocks |
| 0x14, 0x18 | u32, u32 | size of the samples, and in the file |
| 0x1C | u32 | samples, of all the channels |
| 0x20, 0x24 | u32, u32 | samples in a block, and in the last one |
| 0x28 | u32 | not known; 45 to 348 here |
| 0x2C | u32[] | offset of each block, not at level -1 |

A block starts with a sample for each channel. Then, for each sample, bits
from the lowest up. The first three choose:

| Bits | The sample is |
|------|---------------|
| 0 | the last one of its channel. With repeats, a bit follows; if it is 1, two more; if they are 3, eight more: so many samples are the same without any bits |
| 1 to 6 | the last one plus a difference: 5 - level bits, moved 2 + n + level (levels 0 to 2), or 3 + level bits, moved 1 + n |
| 7 | with a bit 1 after it, 0; with 0, plus a difference of 8 - level bits, moved 9 + level (levels 0 to 2), or 8 bits, moved 9 |

The highest bit of a difference is its sign, and the others its size.

All of this game's have 16 bits and no repeats; 635 are of level 0, with
blocks of 512 samples, and 2 of level -1. Levels 1 to 5, repeats and 8 bits 🔶.

## `.ovk` voices

A u32 count, and for each voice a u32 size, offset, number and count of
samples. Each voice is a whole Ogg Vorbis file. Here they follow one another
and are sorted by number, which has gaps.

## `.omv` movies

An Ogg Theora stream after a header and an index of its frames:

| Offset | Type | Field |
|--------|------|-------|
| 0x00 | u32 | size of the header, 0xA8 |
| 0x04 | u32 | version, 0x101 |
| 0x2C, 0x30 | u32, u32 | width, height |
| 0x3C | u32 | microseconds per frame, 33 333 |
| 0x4C, 0x50 | u32, u32 | packets, frames |

The index was not needed: from the first `OggS` on, it is an `.ogv` file.

## `Gameexe.dat`

A u32 0, a u32 that says whether the game's key is used (0 here), and an LZ
block under the configuration table and that key. It is a text with lines such
as `#SCREEN_SIZE = 1920, 1080`.

## `.dbs` tables

A u32 with the encoding of the texts (0 is Shift-JIS, as in the 3 tables here;
others UTF-16 🔶) and an LZ block under the key `2D 62 F4 89`. What it unpacks
to is under `0E C7 90 71` or `35 F1 9B 49`, changing every four bytes in a
fixed order of 80 (`KEY_ORDER` in `dbs.rs`):

| Offset | Type | Field |
|--------|------|-------|
| 0x00 | u32 | size of the table |
| 0x04, 0x08 | u32, u32 | rows, columns |
| 0x0C | u32 | offset of the numbers of the rows, i32 |
| 0x10 | u32 | offset of the columns: number and type (`V` integer, `S` text) |
| 0x14 | u32 | offset of the values, by rows |
| 0x18 | u32 | offset of the texts, each up to a 0; a value of a text is its place here |

`BGM_LIST` has the titles of the music, `CALENDAR` the days of the story and
`name_chg` changes of names.

## Differences with the Python tool

The files extracted are the same, and so is a `Scene.pck` with the same
translation. These are not:

- The Python tool stores edited pictures without compressing them, and says
  that kind 0 takes 3 bytes a pixel; here they are compressed and it says 4, as
  the game's own do.
- It converts the JPEG of kind 3 to PNG 🔶; here it stays as it is.
- It takes the pop after some commands for flag 3, and finds 79 instructions
  0x00 that do not exist. The texts found are the same.
- Its text files list empty strings; the PO files do not.
