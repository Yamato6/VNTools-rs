# KiriKiri 2 data formats

The packs, pictures, sprites and scene databases of KiriKiri 2 with the KAGEX
scripts.

| | |
|---|---|
| **Engine** | KiriKiri 2.31.2010.425, with KAGEX |
| **Game read** | ノーブル☆ワークス (Yuzusoft, 2010) |
| **Program** | `nobleworks.exe`, 3 495 936 bytes |
| **SHA-256** | `cc7467ab9da57ccdb40c6a73b2dd3038f60378f8fd7c48d52a4d3f1c5f19da34` |
| **Values** | little-endian, but those of SQLite; text files in Shift-JIS |

**What is where**

| Files | Format | Section | `vntools krkr` |
|---|---|---|---|
| `.xp3` | packs, and the order they load in | [`.xp3` packs](#xp3-packs), [Load order](#load-order) | `list`, `extract`, `patch`, `pack` |
| `.tlg` | pictures | [TLG pictures](#tlg-pictures) | PNG |
| `NAME_1.txt` | tables of layers | [Layered sprites](#layered-sprites) | composed PNG |
| `.psb` | data | [PSB](#psb) | JSON |
| `.sdb` | scene databases, with the text | [Text](#text), [Databases](#databases) | `text` |

**Source.** Everything was read from the shipped files, from the engine's own
scripts in `data.xp3` (`Initialize.tjs`, `KAGEnvSceneDB.tjs`) and from prior
work (the Python VNTools' KiriKiri Tools, and GARbro and FreeMote through it).
Nothing was checked in the program. 🔶 marks what no file at hand has.

* [Install layout](#install-layout)
* [`.xp3` packs](#xp3-packs)
* [TLG pictures](#tlg-pictures)
* [Layered sprites](#layered-sprites)
* [PSB](#psb)
* [Text](#text)

## Install layout

The game with its patches 1.01 and 1.02 and an English patch: 13 `.xp3` packs
with 45 194 members, not counting the notices.

| Pack | Contents | Members |
|------|----------|---------|
| `main`, `data` | startup, settings, system scripts, interface pictures, prerendered fonts (`.tft`) | 49, 621 |
| `scenario` | 28 scripts, the three scene databases and a list | 32 |
| `bgimage`, `evimage` | backgrounds and event pictures, PNG | 90, 1 796 |
| `fgimage` | layered sprites: 1 899 TLG5 pictures and their tables | 1 998 |
| `bgm`, `sound`, `voice` | Ogg Vorbis and `.sli` files | 64, 392, 39 932 |
| `video` | 13 WMV movies, 21 PSB | 34 |
| `patch`, `patch2` | patches 1.01 and 1.02 | 97, 7 |
| `patch3` | English patch: pictures, scripts and databases | 82 |

A `.sli` is a text file that starts with `#2.00` and has the loops (`Link`)
and marks (`Label`) of the track it is named after, in samples.

### Load order

`Initialize.tjs` adds the packs it knows by name (`video`, `sound`, `bgm`,
`fgimage`…), then `patch.xp3`, and then `patch2.xp3`, `patch3.xp3`… **up to the
first number that is missing**. A file is looked for by its name, and the last
pack that has it wins. The folders of each of the game's packs are added one
by one, but those of the patches are not: **a patch has no folders**.

The patches replace 107 files here. No name is repeated among the game's own
packs.

## `.xp3` packs

| Offset | Type | Field |
|--------|------|-------|
| 0x00 | u8[11] | `XP3\r\n \n\x1A\x8Bg\x01` |
| 0x0B | u64 | offset of the index |

The index:

| Type | Field |
|------|-------|
| u8 | flags: 0 to 2, how it is stored (0 as it is, 1 zlib); 7 (0x80), another index follows |
| u64 | size in the file |
| u64 | size of the contents, only with zlib |
| u8[] | contents |
| u64 | offset of the next index, only with 0x80 |

Since version 2.30 the offset in the header is 0x17, where a u32 1 (the minor
version, at 0x13) is followed by an empty index with 0x80, and the real index
comes at the end of the file. All 13 packs are so; a pack without it is read
too, and new packs are written without it.

The contents are chunks: a signature of four bytes, a u64 size and the data.
A `File` chunk per member has others inside:

| Chunk | Type | Field |
|-------|------|-------|
| `info` | u32 | flags; 0x80000000 asks other tools not to extract it |
| | u64, u64 | size, and size in the pack |
| | u16, char16[] | length and name, UTF-16, with `/` between folders |
| `segm` | record[] | the pieces of the data, 28 bytes each |
| `adlr` | u32 | Adler-32 of the data |

| Type | Field of a piece |
|------|------------------|
| u32 | flags: 0 to 2, how it is stored (0 as it is, 1 zlib) |
| u64 | offset from the start of the file |
| u64, u64 | size, and size in the pack |

In this game the chunks are always in that order, there is one piece per
member, and nothing is encrypted. Other games have more chunks, which are
skipped, and encrypted members, which are not supported: their Adler-32 does
not match.

Members are not sorted. Equal contents are stored once and share their offset
(5 472 members of `voice`).

### The authors' notice

All the packs but `patch3` start, at 0x28, with a PNG picture of one pixel
(without the `\r` of its signature) and a notice in a `tEXt` chunk. The first
member, whose name is a long text with `This is a protected archive`, has its
data inside that picture, at 0x58. The rest of the picture belongs to no
member. The makers ask in it not to extract the pack: use the files only with
your own copy of the game, and do not share them. The member is left out of
listings and extractions.

### Writing

`Xp3Writer::like` keeps the start of the original up to its first member, the
stored bytes of the members that did not change, and the index if it is the
same: the makers' zlib gives other bytes than ours for many of them. All 13
packs come out byte for byte. What is new is compressed only if it gets
smaller.

## TLG pictures

| Offset | Type | Field |
|--------|------|-------|
| 0x00 | u8[11] | `TLG5.0\0raw\x1A` or `TLG6.0\0raw\x1A` |
| 0x0B | u8 | colours: 3, 4 or, in TLG6, 1 (grey) |
| | u8[3] | zeros, only in TLG6 |
| | u32, u32 | width, height |

This game has 1 900, all TLG5 with four colours. TLG6 🔶 and TLG0 🔶 are read
as the Python tool does, and were only tested with made-up pictures.

`TLG0.0\0sds\x1A` 🔶 is a wrapper: a u32 with the size of the picture, the
picture, and chunks with tags, which are not read.

### LZSS

Both versions use it. A byte of flags, from its lowest bit, goes before every
eight items:

- 0: a byte as it is.
- 1: a copy from a window of 4 096 bytes. The low 12 bits of two bytes are the
  place in the window, and the high four the length minus 3. A length of 18
  has one more byte to add to it.

Everything that comes out is also written in the window, from its place 0.
The window is not cleared between pieces of data.

### TLG5

| Type | Field |
|------|-------|
| u32 | rows per block; 4 in this game |
| u32[] | size of each block |
| | blocks |

A block has a plane per colour, in the order blue, green, red, alpha: a u8 (0
LZSS, else as it is), a u32 size and the data, a byte per pixel. The window of
the LZSS starts with zeros and goes on through the whole picture. Of 1 182 524
planes only 5 are not compressed.

Blue and red are stored less green. Each value is then the difference with the
pixel to its left, and that with the row above:

```text
left  += plane[x]          (blue and red: plane[x] + green[x])
pixel  = left + above[x]
```

Pictures are written in this form with the planes as they are, since zlib
makes them smaller than this LZSS in the pack.

### TLG6 🔶

| Type | Field |
|------|-------|
| u32 | the most bits of a colour in a row of blocks |
| u32, u8[] | size and data of the filters, a byte per block, in LZSS |
| | for each row of blocks and colour: u32 size in bits, and the codes |

Blocks are of 8x8 pixels. The window of the filters' LZSS starts with, for
each i from 0 to 31 and each j from 0 to 15, four bytes i and four bytes j.
The two high bits of a size tell the coding; only 0 is known.

The bits are read from the lowest of each byte. The first tells whether the
first run is of zeros (0) or of other values (1), and then they go by turns.
The length of a run is a gamma code: `n` zeros, a one, and `n` bits, for
`2^n + bits`. In a run of values each has a Golomb code: `q` zeros, a one, and
`k` bits, for `m = (q << k) + bits`. If `q` does not fit, there are zeros
instead and `q` is a whole byte, the fifth from the one the code starts in.
An even `m` is `-(m/2 + 1)` and an odd one `m/2 + 1`.

`k` comes from a table, by the place of the value in its group of four and by
the sum of `m/2` of the values before, halved after each group.

Values go block by block. The rows of a block go down in even blocks and up in
odd ones; within them, even rows of the picture go right and odd ones left.
The high bits of the filter choose one of 16 ways to add the colours to each
other, and its lowest bit how the pixel is guessed: 0 the median of LOCO-I and
1 the mean, rounded up, of the left and the one above. `tlg.rs` has the
tables.

## Layered sprites

In `fgimage`, a folder per character. Each pose comes in three sizes:

| File | Contents |
|------|----------|
| `POSE_1.txt`, `_5`, `_9` | table of layers in a size; the lowest number is the smallest |
| `POSE_1_<id>.tlg` | picture of a layer |
| `POSE_info.txt` | layers of every dress and face |

There are 72 tables: 24 poses. A table has fields split by tabs, after a line
of titles with `#`:

| Field | Use |
|-------|-----|
| `layer_type`, `name` | 0, and the name of the layer |
| `left`, `top`, `width`, `height` | place in the canvas |
| `type` | 13 normal, 16 multiply (54 layers) |
| `opacity` | 0 to 255; 255 but in 15 layers |
| `visible` | not used here: dresses and faces choose |
| `layer_id` | number of the picture |

The line with an empty first field has the size of the canvas. Layers go from
the top one to the bottom one. 57 of them have no picture.

The lines of `POSE_info.txt`:

```text
dress <TAB> name <TAB> diff <TAB> number <TAB> layer
face  <TAB> name <TAB> base <TAB> layer
```

A dress or a face has a line per layer. A sprite is the layers of one dress
and one face, drawn in the order of the table. `extract` composes every dress
with the first face, in the smallest size.

## PSB

M2's packaged structures: motion data in `video`, and the state of the game at
each line in the databases. Version 2 here.

| Offset | Type | Field |
|--------|------|-------|
| 0x00 | char[4] | `PSB\0` |
| 0x04 | u16 | version |
| 0x06 | u16 | 1 if it is encrypted 🔶, which is not supported |
| 0x08 | u32 | size of the header |
| 0x0C | u32 | names of the keys |
| 0x10, 0x14 | u32, u32 | places of the texts, and the texts |
| 0x18, 0x1C, 0x20 | u32, u32, u32 | places, sizes and data of the resources |
| 0x24 | u32 | the root value |
| 0x2C, 0x30, 0x34 | u32, u32, u32 | the same for a second table of resources, since version 4 🔶 |

`mdf\0`, a u32 size and zlib data is a compressed PSB; those of the databases
are so.

Each value starts with a byte that tells what it is:

| Byte | Value |
|------|-------|
| 0x00, 0x01 | null |
| 0x02, 0x03 | false, true |
| 0x04 to 0x0C | integer of 0 to 8 bytes, signed |
| 0x0D to 0x14 | array of numbers |
| 0x15 to 0x18 | text, by its number in 1 to 4 bytes |
| 0x19 to 0x1C | resource, by its number |
| 0x1D, 0x1E, 0x1F | 0.0, f32, f64 |
| 0x20 | list: an array of offsets, from its end, and the values |
| 0x21 | object: an array of keys, one of offsets, and the values |
| 0x22 to 0x25 | resource of the second table 🔶 |

An array is a byte `0x0C + n`, its count in `n` bytes, a byte `0x0C + m` and
the numbers in `m` bytes each.

The names are a trie in three arrays: bases, parents and leaves. The name `i`
starts at `node = parents[leaves[i]]`; until the node is 0, its last byte is
`node - bases[parents[node]]`, and the node becomes `parents[node]`.

## Text

The text is not in the `.ks` scripts but in three SQLite databases, which
`KAGEnvSceneDB.tjs` reads:

| Database | Tables |
|----------|--------|
| `scene.sdb` | `name(id, name)`, `storage(id, name…)`, `scene(id, storage, label, title, state, laststate, data…)` |
| `scenedata.sdb` | `text(scene, idx, name, disp, text, voice, flag, state)`, `next(scene, idx, next, eval, exp, type, text, tag, onceflag)`, `eval(scene, type, idx, exp)` |
| `scenepatch.sdb` | the tables of `scenedata.sdb` |

- `storage` has the `.ks` scripts; `next` the choices.
- A line shows the character `name`, or `disp` instead if it has one.
- `voice` is the file of the voice, or a blob with those of several.
- **For each table, a scene that is in `scenepatch.sdb` is read whole from
  it** (`WHERE scene not in (select distinct scene from patchdb.text)`). Any
  row of the scene there is enough to hide those of `scenedata.sdb`.

With the three patches the game takes `scene.sdb` and `scenepatch.sdb` from
`patch3` and `scenedata.sdb` from `patch`. It has 57 690 lines in 443 scenes
of 116 scripts, 107 choices, 78 characters, and 525 lines with another name.
The longest line of the English patch has 242 characters.

| In the text | Use |
|-------------|-----|
| a line break | line break, in 107 lines of the original |
| `%` and a number | size of the letters; `%0` goes back to the usual one |
| `[reading]` | reading over the next letter |
| `%N` | another code; what it does was not looked for |
| `\` | starts a code too, but no text has it |

The names of `name` are also keys of `envinit.tjs`, where the game finds the
voice and the sprites of a character, and of `charinit.csv` and
`charlevel.csv`. With a name that is not there the character loses them, so
`check` warns. `nameAlias` in `envinit.tjs` changes only the name shown.

### Databases

They are plain SQLite files with pages of 1 024 bytes and UTF-16 texts.
`sqlite.rs` follows the [file format](https://www.sqlite.org/fileformat.html):
it reads every row and writes the file anew with full pages, so the bytes are
others. The tables must be plain ones: those `WITHOUT ROWID`, virtual ones and
indexes of `CREATE INDEX` are not written.

### Translating

`text apply` writes `scene.sdb` (names and titles) and `scenepatch.sdb` (lines
and choices) in a patch with the next free number. A scene with a change goes
whole to `scenepatch.sdb`, as the game reads it. The other files of the patch
are kept.

### Differences with the Python tool

The same translation gives the same rows in every table, but for texts that
look like numbers: SQLite stores a `007` in these columns as the number 7, and
here it stays a text.
