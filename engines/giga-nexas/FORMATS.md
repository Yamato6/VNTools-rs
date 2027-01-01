# NeXAS engine data formats

The packs, pictures, tables and scripts of NeXAS. The Python VNTools' NeXAS
Tools were made for this game's 2012 sequel, マジこい！S; the packs are the
same.

| | |
|---|---|
| **Engine** | NeXAS, of GIGA |
| **Game read** | マジこい！ (真剣で私に恋しなさい！！; Minato Soft, 2009) |
| **Program** | `まじこい.exe`, 1 566 208 bytes |
| **SHA-256** | `92bb353fcb4e5fb1af03caa1ede31ef764910d46b9251099c081a34db95d9d7f` |
| **Values** | little-endian; names and texts in Shift-JIS |

**What is where**

| Files | Format | Section | `vntools nexas` |
|---|---|---|---|
| `.pac` | packs | [`.pac` packs](#pac-packs), [Huffman coding](#huffman-coding), [LZSS](#lzss) | `list`, `extract`, `repack`, `pack` |
| `.fil` | masks | [`.fil` masks](#fil-masks) | PNG |
| `.spm` | sprites | [`.spm` sprites](#spm-sprites) | PNG, JSON |
| `.dat` | tables | [`.dat` tables](#dat-tables) | CSV, `text` |
| `.bin` | scripts | [`.bin` scripts](#bin-scripts-) | `disasm`, `text` |
| `.nmv` | animations | [`.nmv` animations](#nmv-animations-) | JPEG frames |

**Marks.** 🔶 read from the shipped files and from prior work (the Python
VNTools; GARbro for the pack and its Huffman coding), not checked in the
program, but for the functions named with their address. Their names are those
of `re/ghidra/NexasNameFunctions.java`.

* [Install layout](#install-layout)
* [`.pac` packs](#pac-packs)
* [`.fil` masks](#fil-masks)
* [`.spm` sprites](#spm-sprites)
* [`.dat` tables](#dat-tables)
* [`.bin` scripts](#bin-scripts-)
* [`.nmv` animations](#nmv-animations-)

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
| `Movie\*.mpg` | opening and six endings, MPEG-1, outside the packs: read by [`mpeg1`](../../codecs/mpeg1/FORMATS.md) | |

## `.pac` packs

| Offset | Size | Field |
|-------:|------|-------|
| 0x00 | 4 | `PAC\0` |
| 0x04 | u32 | member count |
| 0x08 | u32 | compression, for the whole pack |
| 0x0C | | members' data, in index order with no gaps |
| end − 4 − n | n | index, Huffman-coded, every byte inverted |
| end − 4 | u32 | n |

`Pack_Open` (0x528960) reads the header, takes n from the end, reads the n
bytes before it, inverts them and decodes them with `Huffman_Decode`
(0x4ff500) into count × 0x4C bytes. An index entry is 0x4C bytes: the name
(64 bytes, padded with NULs), then u32 offset, u32 size and u32 stored size.
Names may hold `\` folders (none in this game).

The pack's compression is given to each member, except 4, which goes by the
member's name. `Pack_ReadMember` (0x528330) then reads it:

| Compression | Members | Read by |
|---:|---|---|
| 0 | stored | |
| 1 | LZSS | `Lzss_Decode` (0x4ff6b0) |
| 2 | Huffman | `Huffman_Decode` (0x4ff500) |
| 3 | zlib | `Zlib_Decode` (0x4ff320) |
| 4 | `ogg`, `wav`, `png`, `fnt`, `mpg`, `mpeg` and `avi` stored, the rest zlib | |
| 5 | stored | |

For 4, `Path_Extension` (0x521900) takes what follows the last dot and
`lstrcmpiA` compares it, so upper and lower case are the same; a name
without a dot is zlib. The sizes play no part: a member of another kind that
zlib does not make smaller is still compressed. Only the English patch's
`Update3.pac` and `Update4.pac` use 4, with scripts and BMP only. No pack
uses 5. Any other value leaves the member unread.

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

The game loads the first (see below); the others are never used. The Python
tool keeps the last when extracting, and refuses to write such packs. Here the first keeps its
name on disk and the rest get a number, `day10.png` and `Day10#2.png`; the
number only depends on the index, so packing with the original at hand puts
each file back in its place.

**Order of the packs.** All packs share one list of names, without their
pack. `Pack_Open` (0x528960) adds a pack's members to it in index order, and
`MemberMap_Insert` (0x4992d0) leaves a name that is already there as it was,
comparing with `lstrcmpiA` (no upper and lower case). So the first pack
opened wins, and within a pack the first member. `Pack_OpenAll` (0x436d00)
opens them in this order:

1. the eight extra packs named in `System.dat`, last to first: `Voice4`,
   `Voice3`, `Voice2`, `Update5`, `Update4`, `Update3`, `Update2`, `Update`;
2. `Voice`, `Stand`, `Face`, `Thumbnail`, `System`, `Script`, `Bgm`,
   `Visual`, `Movie`, `Se`, `Config`.

A patch pack is therefore any free `Update.pac` to `Update5.pac`, the
highest number wins, and it can replace members of every pack but `Voice2`
to `Voice4`. A missing extra pack, `Face`, `Thumbnail` or `Movie` is
skipped; for the others the game asks for the disc. A pack that is not in
the game folder is also looked for on the disc labelled as `System.dat`
says. Loose files are not read, but for the folder `Movie`.

`Config_Load` (0x401fe0) runs before that. It reads `System.dat` from
`Config.pac` alone, opens the eight extra packs it names and `Config.pac`,
and reads `System.dat` and the other tables again from all of them: a patch
pack may replace tables too.

**Rewriting.** Taking the members as stored, all 14 packs are rebuilt byte
for byte, index included. The English patch's `Update2.pac` to
`Update4.pac`, made by another packer, come out alike but
for the Huffman tree of the index, which settles ties differently. Edited
members are compressed as the pack does; the zlib ones come out different
from what the game's packer would write.

### Huffman coding

`Huffman_ReadTree` (0x4ff490) reads the tree and `Huffman_Decode` (0x4ff500)
the codes. Bits are read from the highest of each byte; past the end, the
bytes read as 0xFF. The tree comes first, in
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

`Lzss_Decode` (0x4ff6b0) is the common one: a window of 4 096 bytes, all zeros, written from 0xFEE; a
flag byte before each 8 items, read from its lowest bit; 1 is a literal
byte, 0 is two bytes: position (low 8 bits, then 4 in the high half of the
second byte) and length − 3 in the low half.

The packer is the classic one with binary search trees (Okumura's), which
the encoder here follows: all 973 members of `Thumbnail.pac` begin with its
exact output. After it they carry up to 16 leftover bytes, which mean
nothing: decoding stops at the member's size.

## `.fil` masks

u32 width, u32 height, then one grey byte per pixel, rows from the top.
`Surface_LoadMask` (0x514360) reads no more than width × height bytes. All
19 of `System.pac` round trip.

**Transition masks**, `Rule01.fil` to `Rule17.fil` (800 × 600). The
transitions `RuleCrossFade_Construct` (0x496930) and `RuleFade_Construct`
(0x496c10) take a number n: its low 16 bits pick `Rule<n + 1>.fil`, two
digits. `Surface_LoadMaskMember` (0x514520) opens it and the bytes become the
opacity of a surface. Bit 16 of n mirrors the mask left to right, bit 17
turns it upside down and bit 18 inverts it (255 − v).

**Glyphs**, `Gaiji<character><width><height>.fil`: `Char_DrawGlyph`
(0x467540) loads one in place of the font for a character drawn with `@g`
([markup](#bin-scripts-)), width and height being those of the text as two
digits each; each byte is shifted right by 2, to the 0–64 levels of a font
glyph. `System.pac` has two, `Gaiji－1621.fil` and `Gaiji－2230.fil`: the
wide dash "－" as a straight line at 16 × 21 and 22 × 30, with levels 0 and
255 only. No script or table of the game or of the English patch uses `@g`,
so they are never drawn.

## `.spm` sprites

A sprite is a set of stills (patterns) put together from rectangles of PNG
members of the same pack, and the animations that play them. All 6 633 of
the game, and the 5 of the English patch, are read to their last byte.

`AnimeManager_Load` (0x52f1a0) makes a `CAnime` (`Anime_Construct`,
0x52a080) and fills it with `Spm_Load` (0x52d850), which reads the file in
this order:

| Size | Field |
|------|-------|
| 13 | `SPM VER-2.00\0`: read up to the NUL; `Spm_IsMagic` (0x49aab0) only checks that it starts with `SPM` |
| u32 | pattern count, then the patterns |
| u32 | picture count, then their names, each ending in NUL |
| | the animations |

**Pattern**, all i32: part count; width, height; bounds (left, top, right,
bottom) from the sprite's origin; a drawing word and two values, all 0 in
the game; the area slots; the areas; the parts.

- **Area slots**: bit n set means area n of 32 follows, in the order of the
  bits. Only 13 patterns have one, in slot 0, in the 13 `MCSD-*.spm` of
  `System.pac`: always `2, −120, −240, 120, 0, 0, 0`. What areas are for is
  not known.
- **Part**, 14 values: picture index; destination rectangle, from the
  sprite's origin; width, height; source rectangle in the picture; drawing
  word, opacity and a third value.

`Anime_DrawPattern` (0x52a330) draws a pattern's parts in order, each from
its source rectangle to its destination, placed at the sprite's position.
Neither the part's width and height nor its third value are used there:
`BGMName.spm` has widths that are not those of the rectangles, and source
and destination have the same size in the whole game. The drawing word, with
that of the pattern xored in, mirrors the part when bit 28 is set (left
becomes −right) and turns it upside down with bit 29; its other bits and the
opacity, out of 256, are used only when the caller gives no mode of its own,
and are otherwise replaced by the caller's. In the game the words are 0 but
for 3 parts of `System.pac` (0x80); the opacity is 256 in `System.pac` and
the patch (but for 2 parts) and 0 in `Stand.pac`, whose sprites are drawn
with the caller's.

**Animations**: i32 patterns per frame, 1 in the whole game; u32 animation
count; the animations. Each one: name ending in NUL (often empty; 怒る,
目パチ…); u32 frame count; two i32, 0 but for one animation with `7, 0`; the
frames, each an i32 duration (its unit is not known) and as many u32 pattern
indexes as each frame has. The last frame of `EF_02_B.spm` points one past
the last pattern.

The 126 sprites of `System.pac` and the 5 of the patch then repeat the
animations, patterns per frame included; the game reads no further than the
first.

The Python tool reads the area slots as a count: it refuses 12 of the
`MCSD-*.spm` files and misreads `MCSD-miyako.spm`. It also leaves the
animations undecoded.

To draw a pattern here, each part is blended in order over a transparent
canvas of the pattern's size, with the bounds' left and top at its corner;
the drawing words and the opacity are left aside. A few patterns name
pictures that are not in the pack (13 in `CharSelectChar.spm`, 2 in
`Interface.spm`). `Day.spm` and `EF_00_day.spm` name pictures that the pack
holds twice with different contents: the first is used here, as the game
does (see [`.pac` packs](#pac-packs)).

## `.dat` tables

The tables of `Config.pac`: u32 column count; a u32 type per column (1 text,
2 number, 3 byte); then the rows, to the end of the file. Text ends in NUL;
numbers are i32. No table of this game has bytes. 18 of the 19 round trip;
`TDM45.dat` is a leftover that is no table.

`Config_Load` (0x401fe0) reads them in the order `System.dat` names them,
each with its own reader: `Visual.dat`, the first, with `Table_LoadVisual`
(0x40d4e0) and `Visual_ReadTable` (0x40fbe0), which reads the three types.

Seven hold text to translate, 1 102 cells. `System.dat` mixes messages with
the game's registry key, window titles and font name, which should stay.
`FontColor.dat` (11 rows) and `Char.dat` name speakers as the scripts do, so
the game probably looks them up by name: translate a name the same way
everywhere.

**Event pictures.** `Visual.dat` has a row for each of the 961 pictures of
`Visual.pac`, kept in 0x60 bytes:

| Columns | Kept at | Field |
|---------|---------|-------|
| 0–2 | 0x00 | numbers, 255 in every row; `Visual_Construct` does not read them |
| 3, 4 | 0x0C | x and y of the picture on the screen, 0 in every row |
| 5, 6 | 0x14 | two numbers, 100 in every row; their use is not known |
| 7 | 0x1C | a number, 100 in every row; its use is not known |
| 8 | 0x20 | the picture |
| 9 | 0x3C | a second picture, or nothing |
| 10, 11 | 0x58 | where the second one goes on the first, from its top left |

`Visual_Construct` (0x423600) draws the picture with `Visual_DrawPicture`
(0x4245b0) at 0, 0, and the second one, if the row has it, at its x, y over
the first. The second (578 rows) is only the part of the first that changes,
a 24-bit BMP smaller than it. `Surface_FromBitmap` (0x512530) gives a pixel
of a 24-bit BMP an opacity of 255, and the pixel 0 (pure black) none; a
32-bit pixel with opacity 0 becomes 0. The part is drawn with
`Surface_DrawBlended` (0x512410) and `Pixels_BlendAlpha` (0x5082c0), which
keep what is under a pixel without opacity: black in the part is what stays as
it was. None of its 18 501 892 pixels that are not black is the same as the
one under it, and no part goes out of its picture nor is itself the first
picture of a row. The English patch's `Update2.pac` and `Update4.pac` replace
both kinds, so the first picture is looked up through all the packs, in the
game's order. They replace 196 parts, whole rectangles without black whose
original has a mosaic, with their base; an original part on a patched base
shows it again, broken. The 128 parts they keep over a patched base still fit
it.

Majikoi S (2012) has the same 12 columns, 2 243 rows, 1 920 of them with a
part, but its pictures are PNG: the bases RGB, the parts RGBA with an opacity
of 0 or 255. The opacity alone says what a part keeps: 422 of its 1 073 parts
have black pixels with opacity (29 704 in all), none the same as the pixel
under it, and taking them out leaves holes in the drawing. 906 parts and the
bases of their rows end in `_Z` (EV_001_01_00_Z.png); none of those are in
the install, which has the 1 073 others.

Majikoi A (2016) has no `Config.pac`: each episode has its own executable
and pack (`まじこいＡ－１.pac` to `－５`) with the tables, and its
`packlist.dat` (name, number) lists the packs it opens, those of the episode
numbered: `Update1`, `Update`, `Config`, `System`, `Script1`, `Voice1`,
`Stand`, `Face`, `Thumbnail`, `Bgm`, `Visual`, `Se`, `Effect`, `Movie`. The
`visual.dat` of the five is the same: 14 columns, the two more at the end −1
in every row, and 2 303 rows, 1 782 of them with a part, all PNG in
`Visual.pac`. Here the packs that are not in the order above are looked up
after it, by name, which is enough to find the table and the pictures.

## `.bin` scripts 🔶

| Size | Field |
|------|-------|
| u32 n, n × 8 | code: u32 operation, u32 argument |
| u32 n | strings, each ending in NUL |
| | symbols, to the end of the file |

All 27 of `Script.pac` are read to their last byte and round trip. The code
names strings by index, so a string can change length and nothing else
moves. Each is used exactly once.

The scripts of マジこい！S (from the Python tool, untested here) have another
code block before this one, for initialisation, and tables not known after
the strings. A file is taken as this game's layout when it reads as such to
its last byte. The other way round would not do: `EventMode.bin`, with no
strings, also reads as two blocks.

**Symbols**: u32 count and names, each ending in NUL, of the script's
variables (`nMonth`, `choices`…); u32 scene count; the scenes, 17 i32 each:
number, the variables that receive its 8 arguments (−1 for none) and their
8 default values. The Python tool copies them undecoded.

**Code**: a machine with registers 0 and 1, a stack and a list of arguments
for the next call. Every script begins with the same 1 370 or so loads of
constants. What is known, from how the scripts use it:

| Op | Argument | Meaning |
|---:|---|---|
| 0 | value | load a constant, a variable's number or a string's index into register 0 |
| 1 | block << 16 \| branch | go to that label |
| 2 | block << 16 \| branch | go to it if the condition is false |
| 3 | block << 16 \| branch | label; branch 0xFFFF closes the block |
| 4 | register | push it on the stack |
| 5 | 0 or 1 | register 0 is the next argument: a number (0) or a string (1) |
| 6 | register | pop the stack into it |
| 7 | count << 16 \| function | call an engine function |
| 8 | register | replace a variable's number by its value |
| 14 | variable | store register 0 in it |
| 27 | scene number | a scene begins, in the order of the symbols |
| 28 | 0 | it ends |
| 29 | n | statement, numbered from 0 without gaps |
| 44 | n | line in the source |

Blocks are numbered from 0 in each script. An `if` with no `else` jumps to a
branch that has no label: the block's end follows. An argument may be the
result of another call, so the arguments work as a stack, which no script
leaves unbalanced. The Python tool gives a string to the first call after
it, which is wrong for one sprite name of `CharSelect.bin`.

Operations 9 to 26 are arithmetic and comparisons (25 is `==`, 16 joins
conditions with "and"); 30 to 43 and 57 to 59, loops and `switch`. Their
exact meanings are not settled. マジこい！S also has 63 to 65, jumps to an
instruction's index.

Functions with text or file names (argument from 0):

| Function | マジこい！ |
|---|---|
| 0x159 | message: 0 speaker's row in `Char.dat`, 1 face's row in `Stand.dat` (−1 none), 2 name shown (93 415, empty in 16 819), 3 text |
| 0x15A | 0: text added to the message (140) |
| 0xA8 | 1: choice (452) |
| 0x21 | 0: scene title (27) |
| 0x16A | script file, some with Japanese names |
| 0x174, 0x175 | sound effect |
| 0x44, 0x45, 0x0E | picture, sprite, movie |

マジこい！S numbers them otherwise: 0x1A9 speaker; 0x1AA, 0x1AB, 0x5E and
0x5D (argument 3) text; 0x56 (1) choice; 0x6A, 0x62, 0x0F, 0x11 and 0x1D (1)
notices.

**Speakers.** The game never looks a speaker up by name: the row of
`Char.dat` says who speaks, and the name is only drawn (75 953 of the 93 415
messages show the name of that row, the others another one, such as
「？　？　？」, or none). Names can be translated freely. The second column of
`Char.dat` seems to be the row of `FontColor.dat` with the text's colour 🔶.

**Codes in messages.** `Text_Layout` (0x469CA0) reads them. This game's
93 555 messages only use `@v`, `@n`, `@h`, `@H`, `@s`, `@w`, `@k`, `@e` and
`@a`. A digit below is a decimal digit that must be there: the game does not
check.

| Code | Meaning |
|---|---|
| `@v` + name | play this voice (`@vA00010001` plays `A00010001.ogg`, or `.wav`) |
| `@h` + name | show this face in the message window, by its name in `Stand.dat`, and change the character's sprite to it |
| `@H` + name | the face only |
| `@n` | line break; ignored if the line was just broken for being full |
| `@k` | when the message ends the script goes on at once, without waiting for a click |
| `@e` | the script goes on when the voice ends or, without voice, when the text is all shown |
| `@a` | the message ends by itself after a while, as in auto mode |
| `@p` | wait for a click, then go on with the text |
| `@t` + 4 digits | wait until the voice gets to that time, in hundredths of a second |
| `@w` + 4 digits | pause that long, in hundredths of a second (at 60 frames per second) |
| `@s` + 4 digits | character size: two digits of width and two of height, in pixels; `@s00` + 2 digits, a size of `System.dat` |
| `@m` + 2 digits | text speed: a wide character takes (32 − n) ÷ 8 frames |
| `@f` + 2 digits | frames each character takes to appear: 10 × the first digit + 3⁄5 of the second |
| `@i` + 2 digits | text colour, that of a row of `Char.dat` |
| `@o` + 3 digits | a number given to the voices that follow, by its use their volume 🔶 |
| `@l` | the voices that follow are played with −1 in place of the speaker; effect not known |
| `@c` | centre the lines |
| `@d` | the text that follows takes its place but is not drawn |
| `@g` + character | draw it from the mask `Gaiji<character><width><height>.fil` ([`.fil` masks](#fil-masks); none in this game) |
| `@r` + text + `@` + reading + `@` | the text with its reading above |
| `@@` | an `@` |

Any other letter is text, `@` included.

A name goes on while there are ASCII letters, digits or `_`. A translation
must not put one of those right after it: `@v00250003Hello` looks for the
voice `00250003Hello`. A quote, a space or another code ends the name.

**Lines.** `Text_WrapLine` (0x46B7F0) breaks a line where the next character
does not fit. It knows the Japanese rules on what may not begin a line, but
nothing of words: a translation in a Latin script has to break its lines
with `@n`. With the sizes in `System.dat` a line of the window is 616 pixels
wide and a character 22, or 11 for the narrow ones: 56 narrow characters.

`ReplaySeen.bin` repeats scenes of the other scripts: their texts have to be
translated there too.

## `.nmv` animations 🔶

Not used by this game; from the Python tool, untested on real files.
u16 version, `GraF`, u32 width, u32 height, u8 bytes per pixel, then the
frames. The first has no header; the rest begin with `GraK` and a u32 time
in milliseconds. Each goes on with u32 size and its data. In version 4 the
data are u32 size and a grey JPEG with the transparency, then a JPEG with
the colour. Versions 0 and 3 use another codec, not known.
