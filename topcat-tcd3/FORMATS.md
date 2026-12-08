# TOPCAT TCD3 engine data formats

果てしなく青い、この空の下で…。[完全版] (TOPCAT, 2009) runs on TOPCAT's
in-house engine with `TCD3` packs. The same pack family (`TCD2`, `TCD3`)
is used by other TOPCAT titles; this document only covers what was checked
against this game.

Legend: ✅ confirmed in the executable, 🔶 inferred from the data or from
prior work (GARbro) and not yet confirmed in the executable.

Addresses are for `AO_VO.exe` 1.0.0.1 after the 2009-11-02 fix
(425 984 bytes,
SHA-256 `464d456ba44522e3560c2e01bfbce571f4bd9c3826759094e5bee1e8f3e64837`).
Prior work: GARbro's `ArcFormats/TopCat` (MIT) reads `TCD2`/`TCD3` and
`SPD`; it was used as a map, and every field below was checked in the
executable.

## Install layout

| Path | Contents |
|------|----------|
| `AO_VO.exe` | engine (MSVC, Win32, DirectDraw, DirectSound, Ogg Vorbis built in) |
| `AO_VO.TSD` | 49 bytes, obfuscated start-up data (not yet decoded) |
| `DATA.TCD` | 1467 `.SPD` images in `GD\` and `GD\SYS\` |
| `DATA2.TCD` | 660 `.TCT` compiled scripts in `TXT\`, and the label table |
| `DATA3.TCD` | 105 `.OGG` music and effects in `SE\` |
| `DATA4.TCD` | 8593 `.OGG` voices in `VO\` and 12 subfolders (`VO\AI`, `VO\AMA`, …) |
| `TITLE.DAT` | opening movie, MPEG-1 program stream, played by `Title_LogoAndMovie` (`0x433b60`) |
| `SAVE\SYSTEM.DAT` | global save, signature `TSD\0` |
| `SAVE\SAVEnnn.DAT` | save slots |

Resource names in the executable and the scripts are `DIR\NAME` without
extension (`GD\SYS\T_TCLOGO`, `SE\BG_TITLE`, `VO\AI_VP01`, `TXT\S0-R0-00-A`);
the kind of resource picks the section, hence the extension.

## Pack archives (`*.TCD`) ✅

Opened by `Tcd_OpenPacks` (`0x432340`), which reads the `0xA8`-byte header
and the index of each present section into tables at `0x4b8360` (stride
`0x24` per pack and section). Lookups go through `Tcd_FindEntry`
(`0x432b60`) and `Tcd_FindInDir` (`0x432a40`). `src/pack.rs` follows them.

```text
0x00  "TCD3"                        (checked against 0x45b878)
0x04  u32        member count of all sections
0x08  section[5] 0x20 bytes each, in this order: TCT, TSF, SPD, OGG, WAV
        +0x00 u32  data size (= index offset - 0xA8 in the shipped packs)
        +0x04 u32  index offset; 0 = section absent
        +0x08 u32  directory count          (engine limit 0xFF)
        +0x0C u32  directory name length    (limit 0x40)
        +0x10 u32  file count               (limit 0x27FF)
        +0x14 u32  file name length         (limit 0x40)
        +0x18 u32  TCT only: label count    (limit 0x27FFFF)
        +0x1C u32  TCT only: label length   (limit 0x20)
0xA8  member data, back to back
```

Past a limit the engine stops with error 3. Each section's index:

```text
dir names   dir_count  × dir_name_len  bytes, NUL-padded, each byte + key
dirs        dir_count  × 16 bytes: u32 files, u32 name offset (bytes into
            the file names), u32 first file index, u32 0
file names  file_count × file_name_len bytes, NUL-padded, each byte + key
offsets     (file_count + 1) × u32, absolute; size = next - this
TCT only    the label table (below)
```

Name keys, per section (table at `0x45b894`): TCT `0x40`, TSF `0x51`,
SPD `0x98`, OGG `0x13`, WAV `0x13`. Each directory's files are a contiguous
run of the file list; a lookup splits the wanted name at its last `\`,
compares the directory names, then the file names of that directory's run
(4 bytes at a time over the full padded length, so case and padding must
match).

Each shipped pack holds a single section. The member count, the tiling of
the members from `0xA8` up to the index, and the names were checked for all
four packs (`tests/game_data.rs`).

### Label table (TCT section) ✅ layout, 🔶 `extra`

Read right after the TCT offsets:

```text
first   (file_count + 1) × u32   index of each script's first label
offsets label_count × u32        label position inside its script
names   label_count × label_len  each byte + 0x7C when loaded (stored - 0x7C)
extra   (file_count + 1) × u32   per-script value; the engine checks the last
                                 one is ≤ 0x3FFFF
```

Shipped: 695 labels of 12 bytes; `INIT` holds `INIT_WORK` and
`INITIALIZE`. Each offset is the byte offset of the label's `SC` record in
the unpacked script (see [Labels and jumps](#labels-and-jumps-)); `extra`
is the cumulative last source line of each script.

## Images (`.SPD`) ✅

`Spd_Load` (`0x432cf0`) reads the header and checks the signature;
`Spd_Decode` (`0x433a00`) unpacks the payload into a buffer that starts
with `UNPK` and a copy of the header. `src/spd.rs` follows them.

```text
5 × u32; the first four are obfuscated with the fifth (k):
+0x00  "SPDC"   each byte + (k & 0xFF) + ((k >> 16) & 0xFF)
+0x04  method   + ((k & 0xFFF) << 4)   bits 0-6 mode, 8-15 packing, 16-31 bpp
+0x08  width    + ((k & 0x4DF) << 2)
+0x0C  height   + ((k >> 2) & 0xF731)
+0x10  k        size of the unpacked payload, in clear
```

All images are 24 bpp. Packing 0 is the LZ of `Lz_Unpack` (below), whose
output the drawing code reads according to the mode; packing 1 is a bit
coder. Counts in `DATA.TCD`:

| Method | Images | Layout |
|---|---:|---|
| `0x000` | 135 | LZ, then runs 🔶 (system parts with transparent holes) |
| `0x001` | 10 | LZ, then plain BGR, rows top-down ✅ |
| `0x002` | 801 | LZ, then runs with alpha 🔶 (characters, effects) |
| `0x101` | 521 | predictive bit coder ✅ (backgrounds, event CGs) |
| `0x100`, `0x102` | 0 | second bit coder (`0x432080`), not used |

### LZ (`Lz_Unpack`, `0x432210`) ✅

A flag byte covers the next eight items, least significant bit first: `1`
copies a literal byte; `0` reads a little-endian `u16` `w` and copies
`(w & 0xF) + 3` bytes from `w >> 4` bytes back (overlap allowed). It stops
when the output size is reached. Scripts use the same coder.

### Runs (mode 0) 🔶

```text
u32  offset of the BGR colours
u32  (not used by the decoder)
u32  first run kind: 0 = starts transparent
u32  run lengths, alternating transparent / opaque
```

### Runs with alpha (mode 2) 🔶

```text
u32  offset of the BGR colours
u32  (not used by the decoder)
u16  run words from offset 8: bits 14-15 kind, bits 0-13 length
       0 transparent, 1 opaque, 2-3 one alpha byte per pixel follows the word
```

Both run layouts come from GARbro. For every shipped image the runs add up
to exactly `width × height` and the colours fit in the buffer, and the
results look right, but the drawing routine that reads them has not been
found yet.

### Predictive coder (`Spdc_Unpack`, `0x431f40`) ✅

Pixels are BGR, rows top-down. The first pixel is the first 3 bytes; the
bit reader then starts at bit 24 and reads most significant bit first.
For each further pixel, `code` = the next 5 bits:

| Code | Predictor | Bits used (`0x45bdc8` >> 1) | Difference follows |
|---|---|---|---|
| `0x00`–`0x07` | left | 2 | no |
| `0x08`–`0x0F` | left | 2 | yes |
| `0x10`–`0x13` | above | 3 | no |
| `0x14`–`0x17` | above | 3 | yes |
| `0x18`, `0x1A` | above-left, above-right | 5 | no |
| `0x19`, `0x1B` | above-left, above-right | 5 | yes |
| `0x1C`–`0x1F` | literal: `111`, then R, G, B | 27 | — |

A difference is three codes `d1 d2 d3`, each looked up from its next 8 bits
in a length table (`0x45b9c8`) and a value table (`0x45b8c8`); then
`B += d1`, `G += d1 + d2`, `R += d1 + d3`. The table contents are in
`spd.rs` (`diff_bits`, `diff_value`).

## Audio (`.OGG`) ✅ (container)

Members are plain Ogg Vorbis streams (`OggS` at offset 0 in all 8698),
decoded by the Vorbis code linked into the executable. GARbro rewrites the
page CRCs of TopCat's Ogg files; the files of this game need no repair to
be found by the signature check, but whether every CRC is valid has not
been tested.

## Scripts (`.TCT`) ✅ container and bytecode, 🔶 semantics

`Script_Load` (`0x433150`): a member is a `u32` unpacked size followed by
LZ data; every unpacked byte is then rotated right by one bit
(`Script_Decrypt`, `0x4321c0`). `src/tct.rs` follows it.

Without packs the engine reads a loose text `NAME.TCT` and compiles it
(`Script_Compile`, `0x405540`; one statement per line in
`Compile_Statement`, `0x405270`), so the bytecode is that compiler's output
and its grammar is read off the compiler. `src/script.rs` parses it and
`vntools tcd3 disasm` prints it back as source-like text. All 660 shipped
scripts parse with no unknown opcode (`tests/game_data.rs`).

### Records ✅

A script is a sequence of records, all little-endian
(`Vm_ReadRecordHeader`, `0x40bd10`):

```text
u16 opcode
u16 sub       sub-command, or the flag/variable assigned (FL, FW)
u16 size      whole record, header included
u16 line      source line number
...           body: text chunks (opcode 0) or arguments
```

The compiler ends every script with opcode 999, size 8.

### Opcodes ✅

Keywords come from the table at `0x454300` (0x20 bytes each, 69 entries),
their `(opcode, sub)` pairs from `0x4540d8`:

| op | sub → keyword |
|---:|---|
| 0 | text line |
| 1 | 0 GLB, 1 GLX, 2 GLG |
| 2 | 0 CLB, 1 CLX, 2 CLG |
| 3 | 0 CF |
| 4 | 0 SEL, 1 CASE, 2 ENDSEL |
| 5 | 0 END, 1 ENDST |
| 6 | 0 BGM, 1 SE, 2 TALK |
| 7 | 3 BGM_STOP, 4 SE_STOP, 5 TALK_STOP, 6 SND_STOP |
| 8 | 0 BGM_VOL, 1 SE_VOL, 2 TALK_VOL |
| 10 | 0 SC |
| 11 | FL (sub = scene flag) |
| 12 | FW (sub = variable); a bare `NAME = expr` also compiles to FW |
| 13 | 0 GO |
| 14 | 0 WAIT, 1 WAITM |
| 15 | 0 IF, 1 ENDIF, 2 ELSE, 3 ELSEIF |
| 16 | 0 EFFECT |
| 17 | 0 KEY |
| 19 | 0 ROLL_SET, 1 ROLL_START, 2 ROLL_END, 3 ROLL_WAIT |
| 20–23 | REQ, MODE, BREAK, TKCNR |
| 24 | 0 CALL, 1 RET |
| 25–33 | TRND, TITLE, AUTOSAVE, GTS/GTE (28.0/28.1), TM, MOVIE, GRA, SELTXT, LJUMP |
| 50–59 | SET_PIC, SET_TXT, SET_FONT, SET_LINE, SET_STR, SET_ANIM, SET_ANIT, DEF_GL, SET_NAME, FW_INIT |
| 60 | 0 SET_GM, 1 SET_GMD, 2 SET_MM, 3 SET_SM |
| 61 | 0 SET_FRAME |
| 999 | end of script |

### Arguments ✅

Commands other than text carry a list of arguments up to the record's end
(`Compile_Args`, `0x404160`), each one of:

```text
00 bytes 00     string (Shift-JIS)
63              omitted optional argument ("-" in the disassembly)
tokens… 02      expression in reverse Polish order; may be empty
```

Expression tokens (`Compile_ExprToRpn`, `0x4039a0`):

```text
01 i32          number
10 u32          variable
11 u32          scene flag, printed L(S12A)
05 + 06 - 07 * 08 / 09 < 0A > 0B == 0C ! 0D & 0E | 0F ,
12 <= 13 >= 14 != 15 unary + 16 unary -
```

Variables are numbered in the order `FW_INIT name, init, min, max` defines
them in `INIT` (`Cmd_FwInit_DefineVar`, `0x40f180`; lookup
`Var_FindByName`, `0x403fd0`); `0x8000 | n` is the system variable `SYSnn`.
Scene flags are `S<number><letter>` → `letter << 8 | number - 1` and
`Z<number>` → `0xFF00 | number - 1`; `FL` keeps the same value in `sub`.

### Text lines ✅ layout, 🔶 inline command meaning

Opcode 0 (`Compile_TextLine`, `0x404c90`) holds chunks, each
`u8 code, u16 length` and data:

```text
66 len text     Shift-JIS text; len counts only the text
64 00 00        end of a source line inside the message
00              end of the record
01-11, 32-34    inline command; len covers the whole chunk, the arguments
                (as above) follow
```

Inline command names: 1–17 `CR LF END FS FSE FC FCE FBC FBCE W SE ACR NC
NWE R S TALK` (table `0x457f60`), `0x32`–`0x34` `F B Q` (table
`0x4585c0`); in the source they are written `@NAME`. `[a,b]` compiles to
`R` (ruby: the shipped data has the reading first, e.g. `["あずみ","安曇"]`)
and `[a]` to `S`.

Each message is a group of text records, one per source line: the first is
the speaker (`ＭＥＳ` for narration), the last ends with `@LF`, and
messages are separated by blank source lines.

### Labels and jumps ✅

Each label of the pack's label table sits on an `SC` record whose byte
offset is the label's offset and whose first argument is the label's
global number (695 of 695). `GO` and `CALL` carry `(label number, script
number)`, both resolved by the compiler from the label name, followed by an
empty expression (🔶). The disassembly prints labels as `*NAME` lines and
jumps as `GO *NAME`. The label table's `extra` column is the cumulative
last source line of each script (global line numbering, 🔶 purpose).

## Still to reverse

* The interpreter: what each command does, its arguments and timing; the
  empty last argument of `GO`, `CALL` and `SC`.
* The routine that draws run-length images (modes 0 and 2).
* `AO_VO.TSD`, `SAVE\SYSTEM.DAT`, `SAVE\SAVEnnn.DAT`.
* The names `GD\SAKURA060`/`GD\SAKURA120` (with `_2`, `_3`) the executable
  uses are not `.SPD` members; how they are resolved is open.
* `TITLE.DAT`: identified as MPEG-1; how it is played (DirectShow) and
  its streams are not documented yet.
