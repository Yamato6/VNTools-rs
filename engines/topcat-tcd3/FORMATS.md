# TOPCAT TCD3 engine data formats

The files and the interpreter of TOPCAT's in-house engine. The same family of
packs (`TCD2`, `TCD3`) is used by other TOPCAT titles; this document only
covers what was checked against this game.

| | |
|---|---|
| **Engine** | TOPCAT's, with `TCD3` packs |
| **Game read** | 果てしなく青い、この空の下で…。[完全版] (2009) |
| **Program** | `AO_VO.exe` 1.0.0.1 after the 2009-11-02 fix, 425 984 bytes; the addresses are of this build |
| **SHA-256** | `464d456ba44522e3560c2e01bfbce571f4bd9c3826759094e5bee1e8f3e64837` |

**The files**

| Files | Format | Section | `vntools tcd3` |
|---|---|---|---|
| `DATA*.TCD` | packs | [Pack archives](#pack-archives-tcd-) | `info`, `list`, `extract` |
| `.SPD` | pictures | [Images](#images-spd-) | `extract --convert` |
| `.OGG` | sound | [Audio](#audio-ogg--container) | |
| `.TCT` | scripts | [Scripts](#scripts-tct--container-and-bytecode--semantics), [Opcodes](#opcodes-), [Messages](#messages-) | `disasm`, `census`, `text` |
| `AO_VO.TSD` | start-up list | [Start-up list](#start-up-list-ao_votsd-) | `save` |
| `SAVE\*.DAT` | saves | [Save files](#save-files--layout--some-fields) | `save` |
| `TITLE.DAT` | movie | [Opening movie](#opening-movie-titledat-) | `movie`, `vntools mpeg` |

**The engine**: [Interpreter](#interpreter), [Messages on screen](#messages-on-screen-) and
[System screens](#system-screens--layout).

**Marks.** ✅ confirmed in the program · 🔶 inferred from the data or from
prior work and not yet confirmed in the program.

> **Check the hash before using the addresses.** The build before the fix
> (dated 2009-10-07, same size, SHA-256
> `50d468bf1f98ebd1ff2f8f13e2abb5f096a6cc6fe572d86fd0ebb609bc255dd1`) has the
> same data addresses but different code: most functions after `Vm_Jump` sit
> 0x60 higher, and from `Cmd_Sound` on 0x50 higher.

The function names are applied to a Ghidra project by
`re/ghidra/Tcd3NameFunctions.java`. Prior work: GARbro's `ArcFormats/TopCat`
(MIT) reads `TCD2`/`TCD3` and `SPD`; it was used as a map, and every field
below was checked in the program.

* [Install layout](#install-layout)
* [Pack archives (`*.TCD`)](#pack-archives-tcd-)
* [Images (`.SPD`)](#images-spd-)
* [Audio (`.OGG`)](#audio-ogg--container)
* [Scripts (`.TCT`)](#scripts-tct--container-and-bytecode--semantics)
* [Interpreter](#interpreter)
* [Messages on screen](#messages-on-screen-)
* [System screens](#system-screens--layout)
* [Start-up list (`AO_VO.TSD`)](#start-up-list-ao_votsd-)
* [Save files](#save-files--layout--some-fields)
* [Opening movie (`TITLE.DAT`)](#opening-movie-titledat-)
* [Files the scripts name](#files-the-scripts-name-)
* [Still to reverse](#still-to-reverse)

## Install layout

| Path | Contents |
|------|----------|
| `AO_VO.exe` | engine (MSVC, Win32, DirectDraw, DirectSound, Ogg Vorbis built in) |
| `AO_VO.TSD` | 49 bytes, start-up list: packs to open and folder names (see [Start-up list](#start-up-list-ao_votsd-)) |
| `DATA.TCD` | 1467 `.SPD` images in `GD\` and `GD\SYS\` |
| `DATA2.TCD` | 660 `.TCT` compiled scripts in `TXT\`, and the label table |
| `DATA3.TCD` | 105 `.OGG` music and effects in `SE\` |
| `DATA4.TCD` | 8593 `.OGG` voices in `VO\` and 12 subfolders (`VO\AI`, `VO\AMA`, …) |
| `TITLE.DAT` | opening movie, MPEG-1 program stream (see [Opening movie](#opening-movie-titledat-)) |
| `SAVE\SYSTEM.DAT` | settings, read lines, seen CGs, `SYS` variables (see [Save files](#save-files--layout--some-fields)) |
| `SAVE\SAVEnnn.DAT` | save slots, written when the player saves |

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

`pack::PackBuilder` writes a single-section pack in the same layout: the
header, the members from `0xA8` in order, then the index, with
`data_size = index offset - 0xA8` and names padded with zero bytes (stored
as the key). It rebuilds the header and index of all four shipped packs
byte for byte, and the whole of `DATA2.TCD`.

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
| `0x000` | 135 | LZ, then runs ✅ (system parts with transparent holes) |
| `0x001` | 10 | LZ, then plain BGR, rows top-down ✅ |
| `0x002` | 801 | LZ, then runs with alpha ✅ (characters, effects) |
| `0x101` | 521 | predictive bit coder ✅ (backgrounds, event CGs) |
| `0x100`, `0x102` | 0 | second bit coder (`0x432080`), not used |

### LZ (`Lz_Unpack`, `0x432210`) ✅

A flag byte covers the next eight items, least significant bit first: `1`
copies a literal byte; `0` reads a little-endian `u16` `w` and copies
`(w & 0xF) + 3` bytes from `w >> 4` bytes back (overlap allowed). It stops
when the output size is reached. Scripts use the same coder.

### Runs (mode 0) ✅

```text
u32  offset of the BGR colours
u32  (not read)
u32  first run kind: 0 = transparent, otherwise opaque
u32  run lengths, alternating transparent / opaque
```

### Runs with alpha (mode 2) ✅

```text
u32  offset of the BGR colours
u32  (not read)
u16  run words from offset 8: bits 14-15 kind, bits 0-13 length
       0 transparent
       1 opaque
       2 one alpha byte per pixel follows the word
       3 opaque, like 1 (not used by the game)
```

Both layouts are read straight from the `UNPK` buffer by the blitter:
`Gfx_DrawImage` (`0x424160`, image, x, y, alpha) clips to 800×600, and
`Spd_BlitSetup` (`0x431150`) picks the routine in `Spd_Blit` (`0x431880`)
from `method & 0x3F`. The runs go through the image as one line
(`y × width + x`), not row by row: the set-up skips runs up to the first
visible pixel, and each row skips `width − visible width` pixels the same
way. Opaque pixels are copied; mode 2 blends kind 2 as
`dst + ((src − dst) × a >> 8)`. The alpha bytes in the shipped images are
all 1–254 (kind 2 is never fully clear or fully solid), so writing `a` as
straight alpha in a PNG is off by at most one step. With a layer alpha
other than 255 the same runs are drawn with an extra blend.

In the shipped images the runs add up to exactly `width × height` and the
colours fit in the buffer. Mode 2 uses 344 215 transparent, 353 415 opaque
and 687 368 alpha runs.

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
decoded by the Vorbis code linked into the executable. The second
page (the comments) has a wrong CRC in all 8698, and every other page a right
one: decoders that check it need it computed again.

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

### Text lines ✅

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
`R` and `[a]` to `S`.

### Messages ✅

`Msg_Build` (`0x41a6f0`) turns a run of consecutive text records into one
message buffer (0x800 bytes; inline commands become `'I' code args`) and
`Msg_DrawStep` (`0x41bf70`) types it out:

* A text record whose first chunk is a `SET_NAME` name (`ＭＥＳ` for
  narration) starts a message; the name's colours are applied. The message
  runs over the following text records (one per source line) up to the next
  name record or the first record that is not text. Text right after
  `@LF` or `END` is an error; another command in between (one message has
  `@LF`, then `@CR`, then text) makes it a page break inside the message.
  Repeated `@LF`s fold into one. If the last chunk is not `@CR`/`@LF`, the
  engine appends `END`.
* In the game every name record holds the name alone, every run of text
  starts with one, and there are 27517 messages over 93 names
  (`tests/game_data.rs`).
* `@CR` breaks the line, `@LF` waits for a click and starts a new page,
  `END` waits for a click (and keeps the page in windows with flag `0x20`).
* `@TALK("VO\DIR\NAME")` plays a voice on sound channel 0 (not while
  skipping). In the game it is always the first chunk after the name.
* `@FS(n)` sets the font size until `@FSE`; `@FC(r,g,b)`/`@FCE` and
  `@FBC(r,g,b)`/`@FBCE` set and reset the text and shadow colours.
* `[reading,text]` is ruby: the reading is drawn small and spread above the
  base text (`Msg_DrawStep` case `0x0F`). `[text]` draws an emphasis dot
  `・` (SJIS `81 45`) above each character (case `0x10`).

The shipped scripts use only `@LF` (14166), `@TALK` (9134), `@CR` (1413),
`@FS`/`@FSE` (once) and ruby.

### Labels and jumps ✅

Each label of the pack's label table sits on an `SC` record whose byte
offset is the label's offset and whose first argument is the label's
global number (695 of 695). `GO` and `CALL` carry `(label number, script
number)`, both resolved by the compiler from the label name; a third,
empty argument follows and is not read. The disassembly prints labels as
`*NAME` lines and jumps as `GO *NAME`. The label table's `extra` column is
the cumulative last source line of each script: the base of the script's
lines in the global line numbering of the read-text bits (see [Messages on
screen](#messages-on-screen-)).

## Interpreter

### Main loop ✅

`Vm_Run` (`0x416090`) reads the next record (`Vm_NextRecord`,
`0x40ca50`), evaluates its arguments into a table of 16-byte slots at
`0x531fe0` (`Vm_ReadArgs`, `0x40c220`: type 0 string with offset and
length, 1 number, 99 omitted) and switches on the opcode. Commands that
only change state (SC, FL, FW, GO, IF, MODE, BREAK, CALL, TRND, AUTOSAVE,
the `SET_*` group, FW_INIT, DEF_GL) run on in the same frame; the others
return and let `Vm_Frame` (`0x416b50`) wait in a state (`0x520210`):

| State | Waits for |
|---:|---|
| 1, 3, 5, 7 | the message: typing, click, auto-mode timer |
| 8, 9, 10, 0x1c | a GL*/CF transition to finish |
| 0xC, 0xD | a timed `EFFECT` |
| 0xE | the choice screen of `SEL` |
| 0xF | a click (`KEY`) |
| 0x11 | the title screen (`TITLE`) |
| 0x12 | the backlog (REC) |
| 0x18 | the `WAIT`/`WAITM` timer (skipping ends it) |
| 0x1A | a sound started with `NW` to end |
| 0x1D | the scene-jump screen (`GD\SYS\S_SJUMP`) |

The window loop (`0x436be0`) runs one frame every 16 ms (`0x435450`; no
wait while skipping). Each frame goes to the frame driver (`0x40c990`),
which switches on a mode at `0x45956c`: 10 the title, `0x14` `Vm_Run`,
`0x1E` `Vm_Frame`, `0x28` the end of the program.

Script errors go to `Fatal_ScriptError` (`0x403900`). Opcode 100 is a
no-op and opcode 101 has a handler (`0x40ec20`); neither is produced by the
compiler.

### Expressions ✅

`Vm_EvalExpr` (`0x40b3c0`) is a 32-bit integer stack machine. `<` `>`
`<=` `>=` `/` are signed; `&` and `|` are logical (result 0 or 1); `!` is
logical not; unary `-` negates. Unary `+` (0x15) and `,` (0x0F) are not
handled at run time (script error). An empty expression yields 0.

Variables (`Var_Access`, `0x403730`): the n-th `FW_INIT` variable is kept
at `0x531100 + 4n` and every write is clamped to its `[min, max]`; `SYSnn`
lives at `0x5302e0 + 4nn` with no limits.

Flags (`Flag_Access`, `0x403810`): `S<n><L>` is bit `L & 31` of word
`n - 1` at `0x531e20` (so 256 words of letters `A`–`Z`); `Z<n>` is bit
`(n-1) & 31` of word `(n-1) >> 5` at `0x5303c0` (256 flags).

### Commands

✅ = read in the handler; 🔶 = name or meaning inferred. Arguments are
listed in order; `-` marks the usual omitted ones.

| Command | Handler | Arguments and behaviour |
|---|---|---|
| `SC n` | `0x413380` | Scene start: `n` is the label number. Sets the current scene name; for names like `S1-R0-01-A` it records the previous scene as read and enables skip only if this scene was read before (`SysButtons_Update`, `0x4107a0`). ✅ |
| `FL flag = e` | `0x40df20` | Set (`e ≠ 0`) or clear a flag. ✅ |
| `FW var = e` | `0x40df50` | Assign a variable (clamped). ✅ |
| `IF e` / `ELSEIF e` / `ELSE` / `ENDIF` | `0x40e0f0` | Nested blocks: a false `IF` scans forward to the matching `ELSEIF`/`ELSE`/`ENDIF`; reaching `ELSE`/`ELSEIF` from a taken branch skips to `ENDIF`. ✅ |
| `GO *label` | `0x40df70` | Jump to a label, in another script if the script number is given. ✅ |
| `CALL *label` / `RET` | `0x40e850` | Call with a 3-deep stack; the return point is stored as (script, source line of the next record) and `RET` finds that line again (`Vm_Jump`, `0x40b720`, mode 2). ✅ |
| `SEL [e]` / `CASE "text", [cond]` / `BREAK` / `ENDSEL` | `0x40dae0`, `0x40dca0` | `SEL` collects up to 6 `CASE`s up to its `ENDSEL` (nested `SEL`s skipped); a `CASE` is shown if `cond` is omitted or non-zero. The choice continues after its `CASE`; `BREAK` jumps to the matching `ENDSEL`. `SEL`'s own argument is stored (0x51eb80) but unused in the game (always `-`). ✅ |
| `SELTXT` | `0x4143b0` | Marks the following text as the text after a choice in the system-button state (bit 0 of `0x4f87b8`). 🔶 |
| `WAIT n` / `WAITM n` | `0x40e0b0` | Wait `n` seconds / milliseconds; skip ends it. ✅ |
| `KEY [n]` | `0x40e670` | Wait for a click. ✅ |
| `MODE "NOR"\|"EVENT"` | `0x414020` | Message window: `NOR` uses window 1 or 2 (chosen by a setting at `0x4e8520`, 🔶), `EVENT` window 3 (the wide bottom one, `NOR3`). ✅ |
| `GLB file, tr, [speed]` | `0x4155a0` | Background (must be ≥ 800×600). ✅ |
| `GLX`/`GLG slot, file, tr, [speed], [x], [y], [z]` | `0x4155a0` | Picture in slot 1–32 (`GLX` 1–4); `z` is 20–90 (default 50; 50–59 is reserved) and decides the order against the message window (🔶). Shown by `Gfx_ShowLayer` (`0x4115f0`), at most 31 layers. ✅ |
| `CLB tr, [speed]` / `CLX`/`CLG [slot], tr, [speed]` | `0x412550` | Remove the background / a slot (slot defaults to 1). ✅ |
| `CF tr, [speed], [file]` | `0x412750` | Clear everything to black (or white with `WO`), or to the image `file` (≥ 800×600). ✅ |
| `EFFECT code, …` | `0x413520` | Screen effect, see below. ✅ layout, 🔶 looks |
| `BGM ch, file, mode, [a], [b], [vol]` | `0x412f80` | `ch` is `"A"` (alternates channels 6 and 7 for cross-fading) or `"0"`–`"7"`, slots 8–15. A looping (`LP`) file already playing on its channel is not restarted. ✅ |
| `SE ch, file, mode, [a], [b], [vol]` / `TALK …` | `0x412f80` | `ch` 1–7: SE on slots 16–23, TALK on slots 0–7. ✅ |
| `BGM_STOP ch, [ms]` / `SE_STOP ch, [ms]` / `TALK_STOP ch, [ms]` / `SND_STOP [ms]` | `0x413220` | Stop with a fade (`SND_STOP` stops everything). ✅ |
| `BGM_VOL` / `SE_VOL` / `TALK_VOL` | `0x413300` | Not used by the game. |
| `END n` | `0x412e20` | `0`: nothing. `1`, `3`: an ending — records the `HnED` variables and endings seen into the system data (`Ending_Record`, `0x407870`) and returns to the title; `2`: the extra ending (records `EX_SC`). `1` and `2` also set `0x52ffd4 = 0xBE` (🔶). `10`: back to the start of the season (stops sound, sets flag `S55H`, jumps to `INIT` at a stored line). `998`–`999`, `9999`: back to the title. ✅ |
| `ENDST` | `0x412e20` | Sets the end-of-story flag used by the system buttons. 🔶 |
| `TITLE` | `0x40ebb0` | Shows the title screen when `0x4f8810` is set. ✅ |
| `REQ` | `0x415830` | Carries out what the title menu chose: 1 new game, 2 the scene list, 3 start at a stored label, 4 load (jump to a saved script and offset). 🔶 numbers |
| `SET_NAME name, -, r, g, b, [r, g, b]` | `0x40ef10` | Up to 96 speaker names (32 bytes) with a text and a shadow colour. ✅ |
| `FW_INIT name, init, min, max` | `0x40f180` | Define a variable. ✅ |
| `SET_PIC`, `SET_TXT`, `SET_FONT`, `SET_LINE`, `SET_STR`, `SET_FRAME`, `SET_ANIM`, `SET_ANIT` | `0x40f9d0`…`0x410220` | Message window and UI set-up, only in `INIT`. See [UI set-up](#ui-set-up-init). ✅ |
| `SET_GM`/`SET_GMD`/`SET_MM`/`SET_SM` | `0x40f3d0` | Gallery tables, only in `OMAKE`. See [UI set-up](#ui-set-up-init). ✅ |
| `ROLL_*`, `TKCNR`, `TRND`, `AUTOSAVE`, `GTS`/`GTE`, `TM`, `MOVIE`, `GRA`, `LJUMP`, `DEF_GL` | `0x413d80`, `0x414100`, `0x40eb10`, `0x40eb50`, `0x414120`, `0x414340`, `0x40eb70`, `0x412d80`, `0x40ebd0`, `0x4143e0` | Used once (`ROLL_SET`/`ROLL_END` in the credits) or never. |

Sound `mode` (table `0x459ca8`): `NM` play once, `LP` loop, `NW` play once
and wait for the end. `vol` is 0–100 (default 100). `a` (fade time in the
data, e.g. 2400) and `b` (0–100) are passed on but `Snd_Play` (`0x42c970`)
only uses the volume. 🔶

Transitions `tr` (a trailing `#` reverses the direction):

| Table | Codes |
|---|---|
| GL* (`0x459cd0`) | `NM` cut, `ZI`, `FA` cross-fade (speed default 8), `WI` wipe |
| CL* (`0x459d18`) | `NM`, `ZI`, `FA` fade (default 8), `NC`, `WI` |
| CF, CLB (`0x459d70`) | `NM` cut to black, `ZI`, `FA` fade to black (default 8), `WO` fade to white, `OO` (default 16), `WI` |

The names become numbers before use: `GL*` `NM` 1, `ZI` 4, `FA` 6, `WI`
`0x22`; `CL*` `NC` 0, `NM` 2, `ZI` 5, `FA` 7; CF also `WO` 8 and `OO`
`0x1D`. A `FA` speed is the number of alpha steps, one per frame (the
interval table at `0x454030` is 0 for this kind), so `FA` 8 takes eight
frames. Fades are done per layer by the sprite effects (`0x422880`,
`0x423840`), not on the whole screen. `GLB`, `CF` and `MODE` close the
message window first (see [Messages on screen](#messages-on-screen-)).

While skipping (flags `0x52f0d4`, `0x52f0c8`, and the setting `0x4e8500`,
🔶) every transition becomes a cut and every timed fade is 0.

`EFFECT` codes (table `0x459dc8`, kind at `0x459ee0`):

| Kind | Codes | Arguments |
|---|---|---|
| timed | `WF` white flash, `BF` black flash, `QU` quake, `CR`, `NE`, `SE`, `MN` | `QU ms, [x], [y]` (amplitude default 16; the game uses `QU 200, 32, 32`); `WF`/`BF ms`; `NE`/`SE`/`MN` colour filters (negative, sepia, mono 🔶); `CR 1|2` |
| gradual | `SP`, `MO`, `CL`, `BL`, `FB`, `FW`, `FR` | `from, [to], [time], [step], [layer]` 🔶 |
| lasting | `WA`, `RA`, `NO`, `SW`, `IL`, `QP`, `CP`, `MP` | stay on until `EFFECT "END"` |

The game uses only `WF` (118), `QU` (34), `BF` (7) and `NE` (6): `WF`
and `BF` always for 100 ms, `QU` always as `200, 32, 32`, and `NE` in
on/off pairs (each one flips the negative filter). `QU` and `NE` close the
message window first; `WF` and `BF` do not.

### UI set-up (`INIT`)

`INIT` builds the message windows once, from small numbered tables that
refer to each other: a font (`SET_FONT`) and a layout (`SET_LINE`) make a
style (`SET_STR`); a style makes a text window (`SET_TXT`); a text window
and a picture (`SET_PIC`) make a frame (`SET_FRAME`). Ids out of range, or
that name an entry not defined yet, are a fatal script error. Colours are
written as the decimal number `RRRGGGBBB` (`255255255` is white).

| Command | Handler | Arguments |
|---|---|---|
| `SET_PIC id, flags, file, x, y, z, alpha` | `0x40f9d0` | `id` 1–31. `flags` are decimal digits: hundreds ≠ 0 forces the position to 0,0; tens ≠ 0 draws it as a sprite (flag `0x100`); ones ≠ 0 decodes the image up front (`Spd_Decode` mode 2). `alpha` 0–255. ✅ |
| `SET_FONT id, flag, shadow, size, weight, colour, shadow colour` | `0x4100d0` | `id` 1–15. `shadow` 0–3 is the shadow mode (🔶 looks). `size` up to 128 (outside 8–64 it becomes 24). `weight` 0–10, ×100 (default 700). Colours default to white and black. ✅ |
| `SET_LINE id, a, b, c, d, e, f` | `0x410050` | `id` 1–15. `a` character direction and `b` line direction: 0 +x, 1 −x, 2 +y, 3 −y (0 and 1 are horizontal writing). `c` character pitch and `d` line pitch: negative is an absolute pitch in pixels, otherwise font size + value. `e`, `f`: text origin inside the window (set up by `0x425620` and `0x425990`). ✅ |
| `SET_STR id, font, line, flag, digits, keep, anim1, anim2` | `0x40fee0` | `id` 1–15; `font` a `SET_FONT` id, `line` a `SET_LINE` id. `flag` ≠ 0 sets bit 0. `digits` is `ABCD` in decimal: a zero digit sets a bit (A → 2, B → 4, C → 8, D → `0x10`; 🔶 what each turns off). `keep` = 0 sets `0x20`, which makes `END` keep the page. `anim1`, `anim2` are `SET_ANIM` ids, 0–31 (the click-wait icons, 🔶). ✅ layout |
| `SET_TXT window, style, x, y, w, h, n, name` | `0x40fc20` | `window` 1–15, `style` a `SET_STR` id. Makes a 32-bit `w`×`h` surface and a sprite at z 150 (`0x428350`). `n` is stored at `0x51c7bc` (110 in the data, 🔶). `name` is a label (`NOR1`). ✅ |
| `SET_FRAME frame, window, picture, name window, name picture, n` | `0x410220` | `frame` 1–7. Frames 1–3 are the message windows chosen by the window mode, 4–6 the backlog windows. For frames below 4 the picture's alpha comes from the window opacity setting (`0x4e850c`, percent). Fills the current window (`0x52f0e8`) and name window (`0x52f0e4`) pointers; `n` ≥ 0 (🔶). ✅ |
| `SET_ANIT 0, ms, a, b, file` / `SET_ANIT 1, op, p1, p2, "0"` | `0x40f740` | Adds a step (up to 127) to the animation being built: an image shown for `ms`, or a control step `op` 0–3. The animation runner (`0x426ad0`) hides the image for the step's time on `op` 3 and starts again from the first step on `op` 1; the game's icons are image 300 ms, `op` 3 300 ms, `op` 1, so they blink (🔶 `op` 0 and 2). ✅ layout |
| `SET_ANIM id, mode, link, x, y, z` | `0x40f850` | `id` 1–31; `mode` 1–3 (mode 2 needs `link`, another animation). Turns the pending steps into an animation at `x`,`y`,`z` (`0x426df0`). ✅ layout |
| `SET_GM file` / `SET_GMD file` | `0x40f3d0` | A CG gallery entry, and a variant of the previous one (up to 512 images; `SET_GMD` is not used). ✅ |
| `SET_MM label, title, thumbnail, [n]` | `0x40f3d0` | A scene for the scene list (up to 128): `label` to jump to, `title` up to 32 bytes, `n` 1–99. `SET_MM "S3-R1-03-C", "MEM", "TH_HGRP06B", 61`. ✅ |
| `SET_SM file, title` | `0x40f3d0` | A music room entry (up to 64): `SET_SM "BG_TITLE", "０１"`. ✅ |

The text window table is at `0x4be380` (`0xa8` bytes per window): flags,
`w`, `h`, the font's size, colour, shadow colour and shadow mode, the
surface, the weight and the six `SET_LINE` values.

What `INIT` sets up:

| Frame | Window | Picture | Look |
|---|---|---|---|
| 1 | 1 `NOR1` at 362,46, 410×416 | 1 `COCKPIT_MES_BG` at 336,14, alpha 178 | Horizontal: characters +x every 22 px, lines +y every 30 px, origin 10,10 |
| 2 | 2 `NOR2` at 362,46, 432×416 | 1 | Vertical writing: characters +y every 22 px, lines −x every 30 px, origin 383,10 |
| 3 | 3 `NOR3` at 78,457, 664×102 | 2 `COCKPIT_EVENT_MESBG` at 28,453 | The wide window at the bottom, used for events |
| 4–6 | 4–6 `REC1`–`REC3` | 3 `REC_BACK` at 0,0 | The backlog versions of 1–3, in grey (`200200200`, shadow `100100100`) |

All six windows use 22-pixel text, white with a black shadow for frames
1–3. Which of frames 1 and 2 is used comes from the setting `0x4e8520`.
Animations 1 and 2 (`COCKPIT_TR00`, `COCKPIT_TR01`, at 692,536, z 200) are
given to every style as `anim1`/`anim2`: the click-wait icons, `anim1`
at an `END` that keeps the page and `anim2` at an `@LF` (`0x419750`).

`SET_LINE` keeps the directions at `+0x34` (character) and `+0x38` (line)
of the window entry, and a flag at `+0x54` set when the characters run
along x. With vertical writing on (setting 16) `MODE "NOR"` uses frame 2
and the backlog frame 5 (`0x410dc0`: `(vertical ≠ 0) + 4`).

## Messages on screen ✅

**Building a page.** `Msg_Build` turns a message's records into the text
of the current window. The window's page is kept for the next message
when the style has flag `0x20` (`keep` = 0: `NOR1` and `NOR2`) and the
message ended with `END`; otherwise the page starts empty. The code
`0x12` marks where a speaker starts: it breaks the line between two
messages, except between two messages of `ＭＥＳ` (the narration). When
the window has no name window and the speaker is not `ＭＥＳ`, the name
is copied into the text, followed by a line break. Codes `0x69` and
`0x6A` select the speaker's `SET_NAME` colours (🔶 which is which). A
message's final `@LF` ends the page (`messages()` gives it as
`DialogueMessage::page_break`).

**Line breaks and overflow.** A character goes on the current line when
there is room for it and for one more character; characters of the
`HALF` table (`0x44d06c`, closing punctuation) need room only for
themselves (`0x419a70`). In `NOR1` that gives 17 characters a line, which
matches the breaks the scripts make themselves. Text that runs past the
window's last line is a fatal error (`Msg_DrawStep` calls `0x403900` with
code `0x27`), and so is an `END` that keeps the page without room for
three more lines (`0x419d80`); the shipped scripts never do either (a
side page holds at most 13 lines).

**Window modes.** `0x41a130` changes the message window: 1 open, 2 close
and empty the page, 3 hide, 4 clear the surface, 5 empty the page (no
callers). `GLB`, `CF`, `MODE`, `EFFECT "QU"` and `EFFECT "NE"` use mode
2.

**Timing.** Typing shows one character per text-speed interval (ms, at
`0x4e8504`). Auto mode waits `characters × a + b` ms, or for the voice to end;
`a` and `b` (`0x459564`, `0x459568`) come from setting 10 and are 100 and
500 at its default.

**Choices.** `SEL` draws its `CASE`s (`0x4147e0`) as text sprites inside
the message window: white, red under the pointer, in rows 30 pixels high
and 416 wide. In `NOR` they come after one empty line below the text
(at the origin if the page is empty); in `EVENT` there is no empty line.
With vertical writing the rows are two line pitches apart.

**Read text.** `Vm_NextRecord` sets the read bit of every record it reads
(`ReadFlag_MarkLine`, `0x40bbc0`): bit `extra[script] + line` of the read
lines in `SYSTEM.DAT`, so the label table's `extra` column is each
script's base in the global line numbering. Of a message only the first
record is marked; `Msg_Build` reads the rest without marking them.

## System screens ✅ layout

Every screen is drawn from tables in the executable: a picture per
button, shown only under the pointer, and its hit box. Pictures are in
`GD\SYS`. Confirmations are a `KAKUNIN_*_BASE` picture at 296,246 with
`KAKUNIN_YES_ON` (313,315) and `KAKUNIN_NO_ON` (407,315), each 82×25.

### Title and save books (`Vm_Frame` state `0x11`, `0x408d80`)

The tables are at `0x458ee4`–`0x459788`. Three books (栞, `SHIORI_*`) at
8,71, 145,247 and 247,422 each hold one play-through. A book shows its
bookmark (`SHIORI_<WHITE|BLUE|PINK>0n`), its play time in
`SHIORI_DEGITnn` digits (`0x458ff0`) and a mark per heroine whose winter
it finished (`0x458fa0`), drawn by `0x407590`. Its buttons, from its
corner, are 最初から (72,52), 続きから (72,76) and 初期化 (72,100), each
188×23; the screen's own are ETURAN (CGs), KAISOU (memories), KANSYOU
(music), CONFIG and GAMEEND. Before any book has finished winter the
title is `SHIORI_BASE2` and the music room is closed.

最初から opens the season select (`KISETU`, state 200): `MODORU` at
636,16 and six rows of 690×82 from 70,68, 96 pixels apart (`0x459048`):
始業式, spring, summer, autumn, winter and the extra story. A book may
start a season up to one after the last it finished, and the extra story
only once it has `H6ED` ≠ 0. Each of rows 1–5 shows one of 16 texts
(`0x4591e8`, placed by `0x459118` at 146, 96 + 96 × (row − 1)), chosen by
the book's season flags.

What a book keeps is in the settings block, one value per book (index
`i`, `i + 1`, `i + 2`):

| Index | Address | Value |
|---:|---|---|
| 24 | `0x4e8540` | `H6ED` as the extra story left it |
| 27 | `0x4e854c` | the bookmark: 0 white, 1 blue (a bad ending, `H0ED` 1), 2 pink (`H6ED` 2) |
| 30 | `0x4e8558` | play time, ms |
| 33 | `0x4e8564` | the heroines' winter endings, two bits each for `H1ED`–`H5ED` (雨音, 悠夏, 藍, 明日菜, 文乃; 2 true, 1 bad) |
| 36 | `0x4e8570` | the last season finished, 0–5 |
| 39 | `0x4e857c` | `EX_SC` as the extra story left it |

and in twenty `Z` flags per book, `Z(20·book + 1)`–`Z(20·book + 20)`,
copies of the season flags (`0x459228`): `S01D S02G S02H S02I S03K S03L
S03M S03N S04I S04J S04K S04L S04V S04X S04W S14A S15M S15N S16A S16B`.

* `END 1` and `END 3` call `Ending_Record` (`0x407870`): the bookmark
  turns blue on `H0ED` 1 (unless it is pink) and pink on `H6ED` 2; a
  non-zero `H6ED` is kept unless the book already has 2; winter keeps the
  `HnED` values; the season's flags (`0x4591b0`: 始業式 flag 0, spring
  1–3, summer 4–7, autumn 8–19) are copied into the book; progress and
  play time go up. `END 2` keeps only `EX_SC`.
* Starting a season (`0x407b20`) sets the season flags back from the
  book (`0x459140`, two ranges per season); winter also sets `H0ED` and
  `H1ED`–`H5ED`, the extra story `EX_SC` and `H6ED`.
* 初期化 (state 500, after `KAKUNIN_SHOKIKA_BASE`) zeroes the book's six
  values and its first 18 flags.

### Cockpit buttons (`0x414c20`)

Ten buttons under the message window, `SA L QS QL SY J SK A R W` (save,
load, quick save, quick load, settings, jump to the next choice, skip,
auto, history, hide the window), in two sets: `COCKPIT_MES_*` under the
side window (`COCKPIT_MES` at 346,518, boxes `0x459790`) and
`COCKPIT_EV_*` under the bottom one (`COCKPIT_EVENT_MES` at 37,570,
`0x459b60`). A button shows `*_ON` under the pointer and `*OFF` when it
cannot be used; `AON` and `SKON` mark auto and skip while they run.
`SysButtons_Update` (`0x4107a0`, table `0x459880`) decides which work:
only `SK` while skipping, only `A` in auto mode, no saving or `J` while a
memory replays, `J` only in a scene finished before (`Cmd_SC` keeps them
at `0x4e74ac`) and not at a choice. `J` asks first (`S_SJUMP` at
252,279) and skips to the next `SEL`. Input is read by `0x4164e0`.

### Settings (`CONF`, state `0x14`, `0x417e90`)

Tables `0x45a1f8`–`0x45a8b4`: 36 buttons (`0x45a1f8`), their pictures
`CONF_SELnn` and places (`0x45a558`, `0x45a438`), 16 row captions
`CONF_TSELn` (`0x45a788`, `0x45a708`) and the caption each button lights
(`0x45a7c8`). The chosen value of each row stays lit. Buttons 0–20 are
ten rows of choices, 21–26 six sliders (`CONF_BAR` cut to the value with
the knob `CONF_SLIDE`, 200 pixels for 100 %; starts at `0x45a860`,
`0x45a878`), 27–28 the effect and voice tests (`SE\SE_03`, and one of
five voices such as `VO\AI_VP01`; `0x45a890`, `0x45a894`), 29–31 the mutes, then
初期化, ゲーム終了, タイトル and 戻る (`0x45a8a8` their confirmations).
From the title the screen is `CONF_MAIN2`, where ゲーム終了 and タイトル
are off. The rows and sliders set these settings:

| Row | Setting |
|---|---|
| スクリーンモード | 7 |
| 画面エフェクト | 8 (1: transitions are cuts) |
| 文章の表示形式 | 16 (1: vertical writing) |
| 早送りモード | 14 (0: skipping stops at unread text) |
| 音声再生時にBGM音量を落とす | 17 (0: music and effects drop to 70 % under a voice, `0x42baf0`) |
| クリックでの音声停止 | 18 (0: a click stops the voice) |
| 選択肢後の早送り | 19 (1: skipping goes on after a choice) |
| 選択肢後の自動送り | 20 (1: auto mode goes on after a choice) |
| 自動送り中のクリックで自動送り解除 | 21 (0: a click ends auto mode) |
| 自動送り中の音声待機時間 | 22 (three choices) |
| sliders | 9 text speed, 10 auto wait, 11 window opacity, 1–3 volumes |

### History (`REC`, state `0x12`, `0x414e50`)

One page of the message window at a time, rebuilt from the messages'
records in the backlog frames (`0x410dc0`): 4 for the side window, 5 for
the vertical one, 6 for the bottom one, over `REC_BACK`. The bar
`REC_BAR` at 685,137 (`0x459730`) has five buttons `REC_BT_01`–`05`
(`0x4596e0`): five pages back, one back, one on, five on, close. One on
from the last page, the wheel down or a right click closes it. A voiced
message is framed under the pointer (400 pixels in the side window, 640
in the bottom one) and a click plays its voice again.

### Save and load (`SaveLoad_Screen`, `0x40a5e0`)

A notebook in the colour of the book's bookmark (`SAVE_WHITE|BLUE|RED`,
`LOAD_*`, `0x4593dc`, `0x4593e8`) at 80,184 in the game, or by the book
on the title. Ten pages of ten rows (`0x4593f8`: 192×16 at 304, 30 +
16 × row from the corner), and on the load screen an eleventh row at 194
for the quick save. A row is a line of digit pictures (`FUN_00407f20`,
`0x4594a8`: `SHIORI_ANK_0`–`9`, `_100`, `SL_QUICK`, colon, slash, the
seasons `SHIORI_KAN_*` and `SHIORI_ANK_NO` for an empty slot): the number,
the season and the date and time of the save; the row last saved or
loaded uses the red `_R` digits. The row under the pointer is lit
(`SL_DATA_SEL`) and its thumbnail shows at 78,55 (`0x4083d0`). The arrows
`SL_PREV`/`SL_NEXT` (`0x459524`, `0x459554`) and the wheel turn the pages
(`SL_PAGE_nn` at 499,104); a click asks first (`KAKUNIN_SAVE_BASE`,
`KAKUNIN_LOAD_BASE`, `0x45955c`). The game behind is darkened
(`0x402ee0`, `0x80`).

### Extras (`ETURAN`, `KAISOU`, `KANSYOU`, `0x405ce0`)

`OMAKE` fills the tables with `SET_GM`, `SET_MM` and `SET_SM`
(`Cmd_SET_GM`, `0x40f3d0`).

* CGs: 127 `SET_GM` images on ten pages, one per part of the year
  (`0x4587c0`; first and count at `0x458830`, `0x458808`). A CG counts as
  seen once `Gfx_ShowLayer`, `CF` or `ROLL` shows it (`CgSeen_Mark`,
  `0x4105b0`); the page shows `TH_<name>` (`Gallery_ShowPage`,
  `0x4058c0`).
* Memories: 27 `SET_MM` scenes on six pages by heroine (`0x458860`; first
  and count at `0x458890`, `0x458878`): 悠夏, 雨音, 藍, 明日菜, 文乃,
  英里子. Each opens once its `Z` flag (`Z61`–`Z87`) is set (`KAISOU`,
  `0x405b40`). Replaying one sets `S55H` and jumps to the label (`MEM`) in
  the scene's script; the scene then ends at `IF L(S55H)` `END 10`, and
  played normally goes on to its `FL Z…`.
* Music: 37 `SET_SM` tracks; the room opens once a book has finished
  winter.

## Start-up list (`AO_VO.TSD`) ✅

`Tsd_LoadStartup` (`0x431910`) opens the executable's own name with the
extension `TSD`. Every byte is rotated right by one bit; the result is a
list of records `key: u8, name: NUL-terminated` ended by a zero key:

| Key | Name in the game | Use |
|---|---|---|
| 1 | `TXT` | folder put in front of a script name |
| 2 | `SYSTEM` | folder 1 (no caller found) |
| 3 | `GD` | folder put in front of an image name |
| 4 | `SE` | folder put in front of a sound name |
| 10 | `DATA2`, `DATA`, `DATA3`, `DATA4` | packs, opened in this order with `.TCD` appended (`Tcd_OpenPacks`) |

`Path_WithFolder` (`0x435bb0`) adds `folder\` only to names that have no
`\` yet; callers pass the folder (0 scripts, 2 images, 3 sound).

## Save files ✅ layout, 🔶 some fields

All in `SAVE\`, read and written whole with plain `ReadFile`/`WriteFile`
(`File_Open` `0x431ae0`, `File_Transfer` `0x431c80`). A few fields are
hidden by adding a constant times their index; `src/save.rs` reads them
and writes them back byte for byte.

### `SYSTEM.DAT`

Created by `SystemData_CreateDefault` (`0x41d5d0`) when missing or when
its version is not 100 (`SystemData_Open`, `0x41e100`); saved and loaded
by `SystemData_Transfer` (`0x41d090`), after endings and on exit. 46 472
bytes: a 28-byte header, then the block `0x4dcf40`…`0x4e84ac`.

```text
header
+0x00  "TSD\0"
+0x04  u32  100     version
+0x08  u32  302     🔶 build
+0x0C  u32  0xB56C  size of the block below
+0x10  u32  0x2ACC  size of a slot without thumbnail (0x40 + state)
+0x14  u32  0x2A8C  size of a save state
+0x18  u32  0       bytes between the state and the thumbnail

block (offsets from 0x1C)
+0x000   3 × u32    last slot saved per save book: slot << 16 | index, -1 none (🔶 book)
+0x00C   100 × u32  settings (0x4e84e0), below
+0x19C   50 × u32   SYS variables (0x5302e0), stored as value − 0x25E61AC × i
+0x264   10 × u32   Z flag words (0x5303c0), stored as value − 0x1E5A2907 × i
+0x28C   32 × u32   one bit per SET_GM entry, set when that CG is shown (CgSeen_Mark 0x4105b0)
+0x30C   0x8000     one bit per global source line, set once read (ReadFlag_MarkLine 0x40bbc0)
+0x830C  200 × 44   records: 3 × u32, 32-byte name + 0x25 × record index (no other code uses them)
+0xA56C  1024 × u32  scenes visited (0x4e74ac), count in setting 23, below
```

A record whose name is empty in memory is stored as zeros only after a
default file is loaded once (the load subtracts `0x25 × index`, the save
adds it back).

Scenes visited: the `SC` handler (`Cmd_SC`, `0x413380`) turns a label such as
`S1-R0-01-A` into a scene number, the digits at 1, 4, 6 and 7 read as one
number, times 100, plus the letter at 9 minus `'A'` (100100 here), and
keeps it in state word `0x52f100`. Labels whose places are not digits
(`INIT_WORK`) give −2; `INITIALIZE` is skipped. On each new label the
scene being left is appended to the list when it is not there yet (and
`0x4f87bc` is 0), and entering a scene that is not listed sets bit 2 of
`0x4f87b8` (cleared otherwise). The count is not checked against the 1024
entries. A real file after a new game read `0, 100000`: the prologue
`S0-R0-00-A` and `S1-R0-00-A`, in the order they were left.

Settings (`Config_Defaults`, `0x417ca0`, resets them; the load keeps the
flags to 0/1 and the percentages to 0–100):

| Index | Default | Meaning |
|---:|---:|---|
| 0 | 0 | the opening movie has played; later starts show only the logo (`Title_LogoAndMovie`) |
| 1, 2, 3 | 100 | music, voice and effect volume (`Snd_SetVolume`, `0x40c120`: slots 8–15, 0–7, 16–23) |
| 4, 5, 6 | 0 | music, voice and effect muted |
| 7 | 0 | screen mode (スクリーンモード) |
| 8 | 0 | 1: no transition effects (画面エフェクト) |
| 9 | 30 | text delay; the config slider shows `100 − value` |
| 10 | 50 | auto mode wait: two waits, 100 and 500 ms at 50, 0 and 0 at 0, 300 and 1500 at 100 (`0x417520`) |
| 11 | 70 | message window opacity, % |
| 12, 13, 15 | 0 | 🔶 not on the settings screen |
| 14 | 0 | 0: skipping stops at an unread line |
| 16 | 0 | 1: vertical writing window (`NOR2`) |
| 17–22 | 1, 0, 1, 1, 0, 0 | the other rows of the settings screen, see [Settings](#settings-conf-state-0x14-0x417e90) |
| 23 | 0 | number of scenes visited (list at block `+0xA56C`) |
| 24–41 | 0 | the save books, three values each, see [Title and save books](#title-and-save-books-vm_frame-state-0x11-0x408d80) |

### `SAVEnnn.DAT`

`SaveSlot_Transfer` (`0x41dcf0`). Slot `n − 1` is
`index + (page + book × 10) × 10`; slot `300 + book` is the quick save.

```text
+0x00  16 × u32  header (0x4f5b40): 100 once written, then year, month,
                 day, weekday, hour, minute, second (SaveSlot_StampTime
                 0x41d4c0), season (0x52fbfc − 1); word 11 is the
                 thumbnail's unpacked size
+0x40  state     0x2A8C bytes, below
then   "TCTH", u32 packed size, u32 unpacked size, LZ data
```

The season word is 0 始業式, 1 spring, 2 summer, 3 autumn, 4 winter or 5
the extra story, the save row's season picture. `0x52fbfc` is the season
plus one: the title's season select stores the row chosen (`0x409a24`), a
load sets it from this word (`SaveLoad_Screen`), and `Ending_Record` and
the season start (`0x407b20`) index their tables with it.

The thumbnail is a 160×120 BGR picture (rows top-down) packed with the
same LZ as the images (`Thumb_Pack` `0x41d7a0`, `Thumb_Unpack`
`0x41dbb0`); the engine shows it as an `UNPK` image with method
`0x180001` (`SaveSlot_LoadThumbnail`, `0x41dfb0`).

The state (`State_Snapshot` `0x408690`, `State_Restore` `0x408ac0`):

```text
+0x0000  u32          size (0x2A8C)
+0x0004  9 × u32      position and mode words, below
+0x0028  32 bytes     current script "folder\name", + 0x11 × byte index
+0x0048  256 × u32    variables (0x531100), stored as value − 0x62A93E55 × i
+0x0448  99 × u32     S flag words (0x531e20), stored as value + 0x46FDCA10 × i
+0x05D4  32 × 116     picture layers (0x51dc80): 13 × u32, 64-byte file name + 0x25 × byte index
+0x1454  4 × 40       CALL frames (0x4f5f00): 2 × u32, 32-byte script name + 0x11 × frame
+0x14F4  0xC08 bytes  u32 1, u32 records walked, 0xC00 bytes of message history
+0x20FC  32 × 64      sound channels (0x4b9b60): 8 × u32, 32-byte file name + 0x3D × byte index
+0x28FC  100 × u32    words from 0x52f100, stored as value − 0x62A93E55 × i;
                       word 0 is the current scene; the others are only
                       cleared, saved and loaded, so always 0
```

`State_Restore` does not write the live globals: it fills staging copies
(`0x520110`–`0x520184`, `0x52f0b4`, the name at `0x520160`, the layers at
`0x51cd80`, the sound channels at `0x4b9360`, the history in a new
`0xC28`-byte block), and `0x4144e0` applies them.

| Word | Saved from | Meaning on load |
|---:|---|---|
| 1 | — | always 0; staged at `0x52f0b0`, never read |
| 2 | `0x5322f0` | byte offset of the current statement in the script; staged, never read |
| 3 | `0x52ffd8` | line of the current statement: `Vm_Jump(1, 2)` opens the script and seeks the statement whose line field (header `+6`) matches |
| 4 | `0x52ffdc` | first line of the message page on screen; when it differs from word 3, `0x411130` runs the message blocks of the last history record again to fill the window |
| 5 | `0x52f0b8` | picture layers in use; layers past it hold −1 in their word 2 |
| 6 | `0x52f0dc` | session without the cockpit, always 0 in the game: staged in `0x520184`, and only a 1 there makes the game start (`Game_Start`, `0x40c330`) set it, keep the sound playing, set `SYS00` to 0 (so `INIT` skips building the windows) and not build the cockpit buttons; while set the shortcut keys do nothing (`0x4164e0`). Only a load sets `0x520184` to 1, so the game's own saves hold 0 |
| 7 | `0x4f8814` | `CALL` depth, 0–3 (`0x40e850`) |
| 8 | `0x52f0ec` | message window: 3 is kept, anything else becomes 1 or 2 from setting 16 |
| 9 | `0x532320` | `IF` nesting depth (`0x40e0f0`) |

A `CALL` frame holds the line to return to, the pack's script index or
−1 for a script named by path, and the script name; `RET` resets it to
−1, −1 and zeros.

The message history is copied from the engine's record chain
(`0x5200ac`, blocks of 0x10020 bytes), the newest records that fit in
0xC00 bytes. `History_AddMessage` (`0x40bd70`) writes a record per page:
`link, window, n, script, n words`, `link` being the word index of the
record before, `window` 1 for the `NOR` windows and 2 for the `EVENT` one
(`0x52f0ec` = 3), `script` the pack index of the script (`0x520204`), and
the words the byte offsets of the page's message blocks (their name
records). On a load `0x411130` opens the record's script if it is not the
current one. The last record ends at the offset in word 2.

Checked on a real slot (`SAVE001.DAT`, saved on 2026-12-23 at line 176 of
`S1-R0-01-A`): the header (100, date, weekday 3, thumbnail size 57 600 in
word 11), every name and table decode, the thumbnail matches the screen,
and the file writes back byte for byte. The words read 4334, 176, 166, 2,
0, 0, 1, 0, which matches the screen: the window shows lines 166–178,
with background `GRP39B`, sprite `YUKA03` and school ambience
`SE\BG_GAKKOU`. The last history record holds three offsets, one per
speaker on the page (4027, 4130, 4334, the name records of lines 166, 170
and 176), the last being word 2. The first five records are pages of
script 3 (`S0-R0-00-A`, the prologue) in the `EVENT` window, the rest of
script 4 (`S1-R0-01-A`) in a `NOR` window; the season word is 0.

## Opening movie (`TITLE.DAT`) ✅

A plain MPEG-1 program stream. The [`mpeg1`](../../codecs/mpeg1/README.md) crate
decodes its pictures and sound (`vntools mpeg info|frames|audio`; see
[its notes](../../codecs/mpeg1/FORMATS.md)), and `src/movie.rs` summarises it on
top of that crate. FFmpeg, used as an oracle, agrees on the stream
values and gives 184.555 s for the container:

| | |
|---|---|
| Container | 23 651 packs, mux rate 258 600 bytes/s, ends with `00 00 01 B9` |
| Video (`0xE0`) | MPEG-1, 640×480, aspect code 1 (square pixels), 29.97 fps, 5531 pictures, bit rate field `0x3FFFF` (variable) |
| Audio (`0xC0`) | MPEG-1 Layer II, 44.1 kHz, stereo, 192 kbit/s |
| Length | 184.551 s of video (5531 pictures) |

`Movie_Play` (`0x42b3c0`) does not read the file itself: it builds a
DirectShow filter graph (`CLSID_FilterGraph`), calls `RenderFile`, makes
the video window a child of the game window (style `0x46000000`) at
0,0, 800×600 (the 640×480 picture is stretched), sets the volume through
`IBasicAudio` and runs the graph. It returns when the graph signals the
end (`IMediaEventEx` notification `0x8001`) or on a click or a skip key
(input mask `0x1018`); `Movie_Release` (`0x42ac90`) frees the graph.

The volume is the music volume × 10, turned into hundredths of a dB with
a table built at sound start-up (`0x42bef0`: entry `i` from
`20 × log10(i / 1000)`, entry 0 = −10000; 🔶 exact scaling). When the
music is muted the caller passes −10000 itself, which indexes outside
that table (a bug in the engine; without the table, any value other than
0 plays at full volume).

It is played by `Title_LogoAndMovie` the first time the game starts
(setting 0, see [Save files](#save-files--layout--some-fields)), and by
the `MOVIE file` command (`Cmd_MOVIE`, `0x40eb70`, which first stops all
sound), which the game never uses.

## Files the scripts name ✅

`Script::asset_refs` lists every file a script names, and `vntools tcd3
census` checks them against the packs. Names without a `\` go inside the
folder of their kind ([Start-up list](#start-up-list-ao_votsd-)):

| Folder | Arguments |
|---|---|
| images (`GD`) | `GLB` #0, `GLX`/`GLG` #1, `CF` #2, `SET_PIC` #2, `SET_ANIT` #4 (not the `"0"` of control steps), `SET_GM`/`SET_GMD` #0, `SET_MM` #2, `ROLL_SET` #0 |
| sound (`SE`) | `BGM`/`SE`/`TALK` #1, `SET_SM` #0, inline `@SE` and `@TALK` (voices are written in full, `VO\YUU\YUU_S1-R0-01_001`) |

The 660 scripts name files 16687 times; every name is a member. The
engine opens more by itself:

* the CG gallery shows `TH_<name>` for each `SET_GM` image, `TH_` going
  after the last `\` (`Gallery_ShowPage`, `0x4058c0`);
* paths written in the executable, e.g. `GD\SYS\SHIORI_ANK_0`; the
  save/load screen also loads each digit's `_R` variant (`SaveLoad_Screen`,
  `0x40a5e0`), and paths ending in two digits (`GD\SYS\SUJI_01`) get the
  digits rewritten before use, so the other numbers are used too.

Counted that way (265 members named by the executable), what is left are
members nothing seems to name: 449 images in `GD` (mostly `_E`/`_N`
variants of character sprites; nothing in the executable appends those
suffixes), 61 in `GD\SYS`, 3 sounds and 167 voices. They are probably
leftovers: the tables of the [system screens](#system-screens--layout) do
not name them either (🔶).

## Still to reverse

* A few `SET_*` details: the `SET_STR` digit bits, the `SET_ANIT` control
  steps 0 and 2, the `SET_TXT` and `SET_FRAME` numbers left marked 🔶.
* Which of the codes `0x69` and `0x6A` is the text colour and which the
  shadow.
* The cockpit's enable table (`0x459880`) in full; the rules above cover
  what the game reaches.
* Settings 12, 13 and 15, which the settings screen does not show.
* The unused commands, and the looks of the effects that the game never
  uses.
* Save files: the settings and state words marked 🔶, and checking the
  slot layout against a real `SAVEnnn.DAT` (none was available).
* The names `GD\SAKURA060`/`GD\SAKURA120` (with `_2`, `_3`) the executable
  uses are not `.SPD` members; how they are resolved is open.
