# CatSystem2 engine data formats

The packs, pictures and scripts of CatSystem2, as グリザイアの果実 has them.

| | |
|---|---|
| **Engine** | CatSystem2, of Ares inc. |
| **Game read** | グリザイアの果実 (Frontwing; the 2024 Full HD edition) |
| **Program** | `Grisaia.exe`, version 2.6.1.92, 6 036 992 bytes |
| **SHA-256** | `c315f0d9c183995c0b81d1f353d2c7313a73c6cfad749e5d7d44ae62fedcbd03` |
| **Values** | little-endian; names in Shift-JIS |

**What is where**

| Files | Format | Section | `vntools cs2` |
|---|---|---|---|
| `.int` | packs, most of them encrypted | [`.int` packs](#int-packs-), [Encrypted packs](#encrypted-packs-), [Game key](#game-key-) | `list`, `extract`, `repack`, `key` |
| `update??.int` | patches | [Patch packs](#patch-packs) | `repack --patch` |
| `.hg3` | pictures | [HG-3 pictures](#hg-3-pictures-hg3-) | PNG |
| `.cst` | scripts | [CatScene scripts](#catscene-scripts-cst-) | `disasm`, `text` |

**Marks.** 🔶 read from the shipped files and from prior work (the Python
VNTools' CatSystem2 Tools; GARbro for the packs' encryption and the
pictures), not checked in the program. The rest was read in the program; its
functions have the names of `re/ghidra/Cs2NameFunctions.java`.

* [Install layout](#install-layout)
* [`.int` packs](#int-packs-)
* [HG-3 pictures (`.hg3`)](#hg-3-pictures-hg3-)
* [CatScene scripts (`.cst`)](#catscene-scripts-cst-)

## Install layout

| File | Contents |
|------|----------|
| `scene.int` | scripts: 278 `.cst` |
| `image00.int` to `image07.int` | pictures: 77 773 `.hg3`; `image00` also has 205 `.anm` |
| `bgm.int`, `se.int` | music and sound effects: 41 and 1 172 Ogg Vorbis |
| `pcm_a.int` to `pcm_i.int` | voices: 29 317 Ogg |
| `movie.int` | 6 `.mpg`, MPEG-1, read by [`mpeg1`](../../codecs/mpeg1/FORMATS.md); 7 `.wmv`, plain Windows Media |
| `config.int` | settings: 6 XML, 1 CSV, 1 `.dat` |
| `export.int` | 81 `.zt` |
| `kcs.int`, `mot.int`, `ptcl.int` | 18, 55 and 13 `.kcs` |
| `fes.int`, `kx2.int` | 40 `.fes`, 3 `.kx2` |
| `update??.int` | none shipped; [patch packs](#patch-packs) (the uninstaller deletes them) |

All 28 shipped packs are encrypted. The English patch adds `update90.int`,
which is not, with changed members of `scene`, `image01` to `image04`, `fes`
and `config` under their own names.

Seven names are in two neighbouring picture packs, with the same contents.
`jb_yum_008_010.ogg` (`pcm_a`, `pcm_g`) and `kaz_ama_old_007_020.ogg`
(`pcm_b`, `pcm_h`) are in two voice packs with different contents; which one
the game plays is not known.

## `.int` packs 🔶

| Offset | Type | Field |
|--------|------|-------|
| 0x00 | char[4] | `KIF\0` |
| 0x04 | u32 | record count |
| 0x08 | record[count] | table |

Table record, 0x48 bytes:

| Offset | Type | Field |
|--------|------|-------|
| 0x00 | char[0x40] | name, padded with NULs |
| 0x40 | u32 | offset in the file |
| 0x44 | u32 | size |

Members follow in table order, without compression or padding.

### Encrypted packs 🔶

The first record is named `__key__.dat`. It is not a member: its size field
is the pack's seed, and its offset field has a value of unknown use. Before
each member's data goes a copy of the record **before** the member's own, as
stored in the table (the `__key__.dat` one for the first member).

- **Pack key**: `random(seed)` as 4 little-endian bytes, the key of Blowfish
  in ECB mode. Blocks are two little-endian u32. The last `size % 8` bytes of
  a member are not encrypted.
- **Offset and size** of record `i` (from 1): add `i` to the stored offset,
  then decipher the pair as one block.
- **Name** of record `i`: only its Latin letters change. With
  `shift = sum of the bytes of random(game key + i)`, modulo 256, and the
  letters in the order `zyx…aZYX…A` numbered 0 to 51, the letter `n` at
  position `p` of the name is stored as letter `51 - n + shift + p`, modulo
  52. The position counts every byte.
- **`random(seed)`**: first number of the Mersenne Twister MT19937 with its
  1998 seeding: each state word is the high half of `s`, then the high half
  of the next `s`, with `s = 69069 * s + 1`.

A wrong game key only spoils the names: contents depend on the seed alone.

### Game key 🔶

A CRC-32 of the passphrase (Shift-JIS): polynomial 0x04C11DB7, high bit
first, starting at 0xFFFFFFFF, with the whole value inverted after each byte.
This game's passphrase is `FW-XGHSGKCJ`, key 0xFFE695D1. It is in:

- the program's resource `V_CODE2/DATA`, encrypted with the Blowfish above.
  The key is the resource `KEY_CODE/KEY` with every byte XOR 0xCD, or
  `windmill` without it;
- `config\startup.xml`, element `<v_code>`.

### Patch packs

At startup, `App_Run` (0x43c2b0) opens the packs that the settings name and
then every `update??.INT` of the game folder (`Files_OpenUpdate`, 0x4dbbc0).
The two characters are a number: 90 for `update90.int`, and 0 if the first
one is not a digit. The list is kept sorted, the highest number first.

`Files_Open` (0x4dc450) looks in the patch packs (`Files_FindUpdate`,
0x4dcd60) before any other pack or folder, and takes the first one with a
member of that name. So:

- a patch pack may have members of any pack, and only the changed ones;
- it replaces the name in every pack: the two voices whose name is in two
  packs with different contents cannot be told apart in it;
- it may be encrypted or not: `Int_Open` (0x4de8e0) looks at the first
  record, as with any pack.

## HG-3 pictures (`.hg3`) 🔶

77 989 pictures with 85 142 frames in this game and its English patch. Most
have one frame, 38 have two and 278 have more.

| Offset | Type | Field |
|--------|------|-------|
| 0x00 | char[4] | `HG-3` |
| 0x04 | u32 | header size, 0x0C |
| 0x08 | u32 | version, 0x300 |
| 0x0C | | frames |

- **Frame**: u32 size (0 in the last one, which goes to the end of the
  file), u32 number, sections.
- **Section**: char[8] name, u32 size with these 16 bytes (0 in the frame's
  last one), u32 body size, body. The name ends at its NUL; what follows may
  be junk (`cptype\0\x01`), so compare only up to it.

The sections come in this order:

| Name | Body |
|------|------|
| `stdinfo` | u32 width, height, bits per pixel, x, y, canvas width, canvas height, and more words of unknown use |
| `img0000` | the pixels |
| `ats0001`… | 20 bytes, unknown |
| `cptype`, `imgmode` | empty, unknown |

Every picture of this game has 32 bits per pixel. Other games are known to
have `img_jpg` (a JPEG) and `img_al` (its transparency: u32 packed size,
u32 size, zlib) instead of `img0000`. They are not decoded here, as there are
none to try, but new pixels can take their place.

### `img0000` 🔶

| Offset | Type | Field |
|--------|------|-------|
| 0x00 | u32 | first row, 0 |
| 0x04 | u32 | rows, the picture's height |
| 0x08 | u32 | packed size of the data stream |
| 0x0C | u32 | its size |
| 0x10 | u32 | packed size of the control stream |
| 0x14 | u32 | its size |
| 0x18 | | data stream, then control stream, both zlib |

The control stream is read bit by bit, lowest bit first. Its numbers are in
Elias gamma code: `n` zeros, a one, and the `n` bits below the number's
highest one, from high to low. It holds:

1. one bit: whether the first run is of data;
2. the size of the four planes together;
3. the length of each run, by turns of data (copied from the data stream) and
   of zeros, until the planes are full.

The planes take as many bytes as the pixels, up to a multiple of 4, and
**never less than 1024**: small pictures are filled up with zeros. To get the
pixels back:

1. Split the bytes in four equal planes. Byte `i` of the planes gives the
   bytes `4i` to `4i + 3`: its bits 0–1 go to the first, 2–3 to the second and
   so on. The first plane has bits 6–7 of each, the second 4–5, the third 2–3
   and the fourth 0–1.
2. Each byte `v` is `v >> 1`, inverted if `v` is odd.
3. In the first row, add to each byte the one of the pixel before. In the
   others, the one of the row before. Both modulo 256.

Pixels are B, G, R, A (or B, G, R) and rows go from the bottom up.

Encoding the decoded pixels this way gives the same two streams for every
frame of the game; only the zlib bytes differ.

## CatScene scripts (`.cst`) 🔶

278 scripts in `scene.int`, and as many in the English patch.

| Offset | Type | Field |
|--------|------|-------|
| 0x00 | char[8] | `CatScene` |
| 0x08 | u32 | packed size |
| 0x0C | u32 | size |
| 0x10 | | the script, zlib |

The script:

| Offset | Type | Field |
|--------|------|-------|
| 0x00 | u32 | size without these 16 bytes |
| 0x04 | u32 | block count |
| 0x08 | u32 | offset of the line table, from 0x10 |
| 0x0C | u32 | offset of the lines, from 0x10 |
| 0x10 | | blocks: u32 line count, u32 first line |
| | u32[] | line table: offset of each line, from the first one |
| | | lines |

- **Line**: u8 mark, always 1; u8 kind; Shift-JIS text that ends in a NUL.
  Lines follow one another in table order, with nothing between or after.
- **Blocks** follow one another and cover every line. Each ends in a pause
  (0x02 or 0x03), but for the last one, which ends in a command in all
  scripts but two.
- The script refers to its lines by number, so a text may take any length.

Writing the parsed scripts gives the same bytes before zlib for all 556.

| Kind | Lines in `scene.int` | Meaning |
|------|------|---------|
| 0x02 | 58 663 | wait for a click; no text |
| 0x03 | 2 795 | the same, then a new page; no text |
| 0x20 | 67 771 | text, empty in 1 862 |
| 0x21 | 40 279 | name of who speaks the next text |
| 0x30 | 361 056 | command, with its arguments after spaces |

### Commands with text 🔶

| Command | Meaning |
|---------|---------|
| `scene <title>` | title of the scene |
| `str <n> <text>` | keeps a text: 155 the title again, 60 a nickname, 50 a background's file name |
| `fselect`, `select` | the lines that follow are choices: `<number> <script> <text>` |
| `pcm <file>`, `pcm <n> <file>` | voice of the next text; the second form is in one line of the game, and `pcm 0` alone names no file |

Conditional choices exist too: `if <condition> <number> <script> <text>`.
No script of the game has one, and the reader does not know them.

### How the game reads a line

The program has none of these commands. They are in `sscript.kcs`, in
`kcs.int`: a compiled script (`KCS`, zlib at 0x34) that the program runs in a
stack machine (`Vm_Run`, 0x841e80) and that calls the program's functions by
their number in a table (0x9940e8, 1087 entries).

- `Scene_GetText` (0x639c10) gives a line, converted from Shift-JIS to UTF-8
  by `Text_SjisToUtf8` (0x5aeb60). That one has room for 0x104 characters
  with the NUL, so a line of any kind holds up to **259 characters**. The
  longest text of the English patch has 252.
- In commands, `$str60` and the like are replaced first
  (`Kcs_ExpandVariables`, 0x550350); then any `$` left becomes `0x`.
- `Kcs_GetArgument` (0x556070) gives one argument. `Arg_Split` (0x5af4d0)
  splits the line:
  - at spaces only, not at tabs or full-width spaces;
  - a group in parentheses is copied whole, with its spaces, up to the one
    that closes it;
  - `(:The text)` is copied without the `(:` and the `)`;
  - a parenthesis right after an ASCII letter starts another argument:
    `Howl(First)` is two, `Howl_(First)` one;
  - quotes mean nothing here. In the `.fes` files they do
    (`Arg_SplitQuoted`, 0x5af610).

Each command takes the argument it needs and ignores the others, so **a title
or choice with spaces is cut at the first one unless it is written as
`(:The text)`**. That happens in the original too: `com16.cst` shows
`大魔神幸` of `大魔神幸 ～わたしがクラス委員になったわけ～`. The argument is copied
to a buffer without checking its size:

| Command | In `sscript.kcs` | Argument | Buffer, UTF-8 with its NUL |
|---------|------------------|----------|------|
| `scene` | 0x79587 | 1 | 0x40 |
| `str` | 0x76ecd | 2 | 0x100 |
| `select` | 0x769b0 | 2 of each choice | 0x80 |
| `fselect` | 0x7f6c7 | 2 of each choice; 3 is another text, if any | 0x80 |

Addresses in `sscript.kcs` are offsets in its unpacked data. A Japanese
character takes three bytes in UTF-8, so a `scene` title has room for 21.

The English patch writes `_` for each space of its titles (`scene
Paper_Tiger`) and the choices with spaces as `(:Help Sachi)`. Neither `scene`
nor `str` changes the `_`; whether it is drawn as a space was not traced. The
save screen (`saveload.fes`) splits its own line before it replaces `$str155`,
so a title with spaces reaches it whole.

### Codes in texts 🔶

What they do is taken from how the scripts use them.

| Code | Meaning |
|------|---------|
| `\n` | line break |
| `\@` | no pause: the next text goes on with this one |
| `\r` | like `\@`; mostly in a line of its own |
| `\w0;` | a wait, by its number |
| `\fss`, `\fl`, `\fn` | font: small, large, normal |
| `\f54;`, `\f+20;`, `\f-20;` | font size, given or changed |
| `\pc` | only in the patch: centred, it seems |
| `$str60` | the text that `str 60` keeps |
| `[text/reading]` | reading above the text |
| `[text]` | seems to keep a word in one line: the patch has nearly every word in them |

The English patch starts most texts with `\fn`.
