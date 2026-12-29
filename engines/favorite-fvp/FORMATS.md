# Favorite FVP engine data formats

The packs, pictures and script of Favorite's FVP engine (Favorite View Point
System). Its data is in `.bin` packs and one compiled script.

| | |
|---|---|
| **Engine** | FVP, of Favorite |
| **Game read** | 星空のメモリア -Wish upon a Shooting Star- HD (Steam release) |
| **Program** | `HoshiMemo_HD.exe`, dated 2023-05-08, 625 664 bytes |
| **SHA-256** | `81a156e0a76b140b7f1aa4d97e363882a3c1bd5699d297c9e21c807104a687bb` |

**What is where**

| Files | Format | Section | `vntools fvp` |
|---|---|---|---|
| `.bin` | packs | [Packs](#packs-bin-) | `list`, `extract`, `pack` |
| members with `hzc1` | NVSG pictures | [NVSG pictures](#nvsg-pictures-) | `decode`, `encode` |
| `.hcb` | the whole script | [Script](#script-hcb-), [Text](#text) | `disasm`, `text` |
| `mplus-1c-regular.ttf` | the text's font | [Font](#font) | `font-patch` |

**Marks.** ✅ confirmed in the program · 🔶 read from the shipped files and
from prior work (the Python VNTools), not yet checked in the program.

* [Install layout](#install-layout)
* [Packs (`.bin`)](#packs-bin-)
* [NVSG pictures](#nvsg-pictures-)
* [Script (`.hcb`)](#script-hcb-)
* [Font](#font)

## Install layout

| Path | Members | Contents |
|------|--------:|----------|
| `bgm.bin`, `bgm2.bin` | 47, 44 | music, Ogg Vorbis |
| `graph_bg.bin` | 480 | backgrounds, NVSG pictures |
| `graph_vis.bin`, `graph_vis1.bin`, `graph_vis2.bin` | 326, 332, 80 | pictures, NVSG |
| `se.bin`, `se_env.bin`, `se_sys.bin` | 222, 64, 13 | sound effects, RIFF WAVE |
| `voice.bin`, `voice2.bin` | 28 458, 24 | voices, Ogg Vorbis |
| `graph\` | 1 060 files | NVSG pictures as loose files |
| `graph_bs\` | 608 files + `graph_bs.bin` | NVSG pictures, loose and packed (same names) |
| `Hoshimemo_HD.hcb` | | the whole script: bytecode, text and system settings |
| `movie\01.wmv` | | opening movie |
| `fontfix\mplus-1c-regular.ttf` | | the text font, M+ 1c, with `FontReg.exe` to install it |

Members have no extension: the kind is in the first bytes (`OggS`,
`RIFF`, `hzc1` for NVSG pictures). `vntools fvp extract` adds `.ogg` and
`.wav`; NVSG pictures stay without one, as the engine names them.

## Packs (`.bin`) 🔶

All integers little-endian.

| Offset | Size | Field |
|-------:|-----:|-------|
| 0 | 4 | member count `n` |
| 4 | 4 | size of the name block in bytes |
| 8 | 12·`n` | table: per member, name offset (from the start of the name block), data offset (from the start of the file), data size |
| 8 + 12·`n` | | name block: names in Shift-JIS, each ended by a NUL |
| | | data |

Offsets and sizes are 32-bit, so a pack holds at most 4 GiB
(`graph_vis.bin`, the largest, is 1.9 GB).

Every shipped pack has the same layout, and `PackWriter` writes it: the
data starts right after the name block and follows the table order with
no padding, and nothing follows the last member. In 11 packs the table is
sorted by the names' bytes and the name block follows the table order.

`graph_bs\graph_bs.bin` is the exception: its names are Japanese
(`CHR_かーくん_基_乗り`…), and it stores two orders.
- The table (and the data) is in the order of Windows' sort, which ignores
  case and puts the full-width digit `２` before letters (`乗り_表情`
  before `乗りL`, `メイド服２_吹出L_表情` before `メイド服L`).
- The name block is in code point order.
`Pack::name_order` returns the name block's order and
`PackWriter::with_name_order` writes it back, so this pack also rebuilds
byte for byte. `vntools fvp pack` writes the names in table order, as the
Python tool does. The engine finds a name through its offset, so the
order of the block does not matter to it.

How the engine looks names up (a binary search over the table would need
it sorted) has not been checked in the executable; a rebuilt pack keeps
the original table order, which `extract` records in the `NNNN_` prefix of
each file.

## NVSG pictures 🔶

A picture is a `hzc1` header, an `NVSG` header and the pixels compressed
with zlib. All integers little-endian.

| Offset | Size | Field |
|-------:|-----:|-------|
| 0 | 4 | `hzc1` |
| 4 | 4 | size of the unpacked pixels |
| 8 | 4 | size of the next header: 32 |
| 12 | 4 | `NVSG` |
| 16 | 2 | 256 in every picture |
| 18 | 2 | pixel format (below) |
| 20 | 2 | width |
| 22 | 2 | height (of one frame) |
| 24 | 2 | x, where the picture is drawn |
| 26 | 2 | y |
| 28 | 2 | 0 in every picture |
| 30 | 2 | 0 in every picture |
| 32 | 4 | frame count for format 2, 0 otherwise |
| 36 | 4 | 0 in every picture |
| 40 | 4 | 0 in every picture |
| 44 | | zlib stream (`78 DA`, best compression) |

| Format | Pixels | Pictures |
|-------:|--------|---------:|
| 0 | blue, green, red | 1 345 |
| 1 | blue, green, red, alpha | 1 480 |
| 2 | BGRA frames, one below the other (5 to 32 frames) | 608 |
| 3 | one grey byte | 49 |
| 4 | one byte, 0 or 1: a mask | 12 |

The counts are over the 3 494 pictures of the install: those in the packs
and the loose ones in `graph\` and `graph_bs\` (the 608 pictures of
`graph_bs.bin` are counted twice, packed and loose). Rows run top to
bottom with no padding, and the unpacked size is always width × height ×
frames × bytes per pixel.

Format 4 is used only by the twelve emoji glyphs `graph\gaiji_ase`,
`gaiji_heart`, `gaiji_ikari` and `gaiji_shiru` (156, 234 and 102 pixels
square). The Python tool does not know it. `vntools fvp decode` writes it as
a grey PNG with 1 drawn as 255, and `encode` stores grey 128 and above as 1.

Two backgrounds of `graph_bg.bin` have damaged data:
- `BG019_000b`: the zlib checksum (Adler-32) is wrong, but the pixels are
  complete;
- `BG020_010b`: the stream ends 39 bytes before the 9 547 200 bytes of
  pixels.
`nvsg::decode` refuses both. `nvsg::decode_lenient`, which the command
line uses, ignores the checksum, fills the missing bytes with zeros, and
reports the damage. How the engine deals with them has not been checked.

The pictures `vntools fvp encode` writes are compressed with miniz_oxide
at its best level, so their bytes differ from the shipped ones (made with
zlib), but they decode to the same pixels.

## Script (`.hcb`) 🔶

The whole game is one script, `Hoshimemo_HD.hcb` (9 102 486 bytes): the
bytecode of a stack machine, then the `sysdesc`, its system description.

| Offset | Size | Field |
|--------|------|-------|
| 0 | 4 | offset of the sysdesc, which is the end of the code |
| 4 | | instructions, up to the sysdesc |
| | | sysdesc |

All values are little-endian. An instruction is one opcode byte and its
operand. A byte above `0x27` is not an opcode; the Python tool keeps it
as a raw byte, and so does `hcb::Hcb`, but the shipped script has none.

| Opcode | Name (Python tool) | Operand | Count |
|--------|--------------------|---------|------:|
| `00` | nop | | 0 |
| `01` | initstack | i8 arguments, i8 locals | 4 983 |
| `02` | call | u32 address of a function | 267 182 |
| `03` | syscall | i16 index in the syscall table | 4 978 |
| `04`, `05` | ret, ret2 | | 6 002, 199 |
| `06`, `07` | jmp, jmpcond | u32 address | 6 332, 9 371 |
| `08`, `09` | pushtrue, pushfalse | | 730 575, 4 446 |
| `0A`, `0B`, `0C` | pushint | i32, i16, i8 | 23 118, 40 218, 95 472 |
| `0D` | pushfloat | f32 | 51 |
| `0E` | pushstring | u8 length, then that many bytes ending in NUL | 115 344 |
| `0F`, `15` | pushglobal, popglobal | i16 global index | 11 795, 8 053 |
| `10`, `16` | pushstack, copystack | i8 | 48 293, 5 075 |
| `11`, `17` | unk_11, unk_17 | i16 (962–1 457) | 1 441, 158 |
| `12`, `18` | unk_12, unk_18 | i8 | 14, 30 |
| `13`, `14` | pushtop, pushtemp | | 0, 1 275 |
| `19`–`1E` | neg, add, sub, mul, div, mod | | |
| `1F`–`27` | test, logand, logor, eq, neq, gt, le, lt, ge | | |

Every function starts with `initstack`. `08` is pushed 730 575 times,
mostly as the two arguments before the message calls, so it is more likely
an empty value than `true`; the names stay those of the Python tool until
the executable is read. Strings are Shift-JIS; their length byte counts
the final NUL, so a string holds at most 254 bytes of text.

The sysdesc:

| Size | Field | 星空のメモリア HD |
|------|-------|-------------------|
| 4 | entry point: address of the first function to run | `0x368FB` |
| 2 | globals kept in saves | 1 613 |
| 2 | other globals | 1 456 |
| 2 | screen mode | 14 |
| 1 + n | window title, length with its NUL | `Hoshizora no Memoria -Wish upon a shooting star- HD Edition ` |
| 2 | syscall count | 148 |
| | per syscall: u8 arguments, u8 name length with its NUL, name | `AudioLoad` (2) … `WindowMode` (1) |
| 2 | second syscall table, same layout | 0 entries |

The two global counts add up to 3 069, one more than the highest global
index the code uses (3 068); which of the two is kept in saves is the
usual reading, not checked. The second table is read like the first; it
is empty here.

### Addresses in the code

`call`, `jmp` and `jmpcond` hold absolute file offsets; all 282 885 of
them land on the start of an instruction, and every `call` on an
`initstack`. The second argument of the `ThreadStart` syscall is also a
function address, pushed by the `pushint` (32-bit) just before it: 103 of
them. The entry point in the sysdesc is one more.

When a text changes length, `Hcb::to_bytes` moves the code after it and
rewrites those addresses, and refuses to write if any of them does not
point to an instruction. It does not touch other integers. The Python
tool also rewrites every 32-bit `pushint` whose value equals the address
of a function: there are 134 such values, but only the 103 before
`ThreadStart` are addresses. The other 31 are numbers that match an
address by chance, mostly the 7-digit voice and message numbers pushed
before the message calls (`pushint 106660` before `call FUNCTION_2`), and
the Python rebuild changes them when a text before them grows. With the
same texts lengthened, the two rebuilds differ only in those 31 values.

`vntools fvp disasm` writes the listing of the Python tool's
`hcb-decode` with the sysdesc at the top and syscall names in place of
their numbers. The instructions, numbers and texts are the same, line
for line. Unlike the Python tool, it does not add a `label_` line before
functions that are called before they are defined (402 of them), and the
entry point it shows is the sysdesc's (the Python footer shows the end
of the code under that name). With `--charmap`, strings show the
originals of the map's replacements, as the Python tool's `--charmap
--reverse` (same string lines on a script rebuilt through a map).

### Text

The 115 344 `pushstring` operands are all the text of the game, and
more: 105 are empty, and the rest include file and resource names
(`BG002_000`, `graph/`, `voice/0000010`), debug messages and the font
name. The function that takes a string tells them apart, but its number
is the game's own: in 星空のメモリア HD, 55 208 strings go to
`call FUNCTION_4339` and 55 199 to `call FUNCTION_4341`, which receive
most lines twice, as written and wrapped shorter for a narrower box:

```text
pushstring "A camera flash hit me right in the face."  ; [STR_20004]
pushtrue
pushtrue
pushtrue
call FUNCTION_4339
pushstring "A camera flash hit me right in~the face."  ; [STR_20005]
pushtrue
pushtrue
pushtrue
call FUNCTION_4341
```

No string holds a control character; `~` (53 017 strings) marks where
a line breaks. The Steam HD script already holds the English text.

`vntools fvp text export` writes every non-empty string as a PO message
keyed `<script>:<n>`, `n` being the string's number in file order (the
`[STR_n]` of the listing, D6), with the call or syscall that takes it as
a comment. `text apply` writes translations as Shift-JIS, cut at a
character boundary to 254 bytes like the Python tool, and refuses control
characters (the Python tool writes them). Translations that do not change
size move nothing; others go through the relocation above. With
`--fixed` each string keeps its size, padded with spaces or cut, as the
Python tool's fixed mode.

Shift-JIS has no accented Latin letters. As in the Python tool, a
character map (`--charmap`, `á=ｱ` per line, `#` comments, the first `=`
after the first character splitting the pair) writes each original as a
character Shift-JIS has, longer originals first, and a patched font draws
it as the original; `text export --charmap` turns the replacements back.

`text import-txt` reads the Python tool's text files (`ID|0xADDRESS|TEXT`,
`\n`, `\r` and `\\` escaped, lines starting with `#` or `<` skipped, so
the files of `hcb-split` can be given together) and writes a PO file,
matching lines by the address of the string in the original script. With
the same text file and character map, the Python rebuild and `text apply`
give the same file in fixed mode, and in relocating mode differ only in
the 31 numbers described above (tested with 921 strings lengthened,
shortened, cut, given accents and given a character Shift-JIS lacks).

## Font

The script names its font in a string, `syscall TextFontName` with
`"M+ 1c"`; the HD install has that font as
`fontfix/mplus-1c-regular.ttf`, with `FontReg.exe` to install it. It is a
plain TrueType font: a `cmap` with Unicode subtables of format 4 (BMP,
8 531 characters, shared by the records `0/3` and `3/1`) and 12 (8 559,
shared by `0/4` and `3/10`), variation sequences (format 14) and a
Macintosh table (format 6).

`vntools fvp font-patch` does what the Python tool's `font-patch` does
with fontTools: each replacement of a character map (one character each
side) is mapped in the Unicode format 4 and 12 subtables to the glyph of
its original, and with `--name` the family is renamed in the `name`
table (ids 1, 3, 4, 16 and 18: the old family replaced, or the whole name;
id 6: the family without spaces, `+` as `Plus`, then `-Regular`), so the
patched font can be installed next to the original. The script's
`"M+ 1c"` string then needs the new name as its translation. Every other
table is copied as it is; the table checksums and `head`'s checksum
adjustment are recomputed.

Compared with fontTools on the shipped font, eleven pairs and a new
name: every cmap subtable maps the same codes to the same glyphs, the
name records are the same, and every other table is byte for byte the
original. The format 4 subtable is written differently (one segment per
run of consecutive codes, by deltas or by a glyph array, whichever is
smaller), 136 bytes larger than fontTools'.
