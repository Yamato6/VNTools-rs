# OverflowADV3 data formats

The files of OverflowADV3 and, beyond them, what a reimplementation of the
engine needs. Packs and several pictures are those of
[OverflowADV2](../overflow-adv2/FORMATS.md).

| | |
|---|---|
| **Engine** | OverflowADV3 |
| **Game read** | Snow Radish Vacation (`OF_ADV3.EXE`, data files from 2001) |
| **Checked** | against the shipped files, unless marked **unverified** or **unknown** |

**The files**

| Files | Format | Section | `vntools adv3` |
|---|---|---|---|
| `PACK\*.DAT` | packs | [Pack archives](#pack-archives-dat-), [Member lookup](#member-lookup-loose-files-and-subdat--ghidra-2026-12-23) | `info`, `list`, `extract` |
| `.evd`, `.img`, `.anm`, `.chd`, `.snw` | pictures and sprites | [Graphics](#graphics), [Sprites](#sprites-chd-248-files-and-anm-char-frames-) | `extract --png` |
| `.adps`, `.adp4` | sound | [Audio](#audio--container-and-decoders--quality) | `extract --wav` |
| `.obj` | scripts | [Scripts](#scripts-obj--layout-string-table-and-instruction-set--meaning-of-the-fields), [Expressions](#expressions-mode-05--checked-against-the-engines-evaluator) | `disasm` |
| the text in them | | [Text shown to the player](#text-shown-to-the-player-textrs--dialogue-speakers-choices-and-titles) | `text` |
| `SAVE\*.SAV` | saves | [Savegames](#savegames--sizes-paths-and-the-game-saves), [Script variables](#script-variables-saveflsav-) | |

**The engine**

| Part | Section |
|---|---|
| script machine | [Script VM](#script-vm-fun_00404694-), [VM details](#vm-details-that-matter-to-a-reimplementation--ghidra-2026-12-10), [`sys` handlers](#sys-handlers-82--names-and-roles-see-the-table) |
| text on screen | [Message window](#message-window--ghidra-2026-12-10) |
| sound | [Audio mixer and screen](#audio-mixer-and-screen-ghidra-of_adv3exe-) |
| effects | [Screen transitions](#screen-transitions-sys-40-and-the-cpu-module--ghidra-and-objdump-2026-12-10) |
| menus | [The game's screens](#the-games-screens--ghidra-2026-12-10) |
| functions and globals | [Ghidra findings](#ghidra-findings-of_adv3exe-2026-12-09) |

**Marks.** ✅ verified and implemented · 🟡 partly understood · ❓ unknown.

* [Install layout](#install-layout)
* [Pack archives (`*.DAT`)](#pack-archives-dat-)
* [Graphics](#graphics)
* [Audio](#audio--container-and-decoders--quality)
* [Scripts (`.obj`)](#scripts-obj--layout-string-table-and-instruction-set--meaning-of-the-fields)
* [Savegames](#savegames--sizes-paths-and-the-game-saves)
* [Script variables (`SAVEFL.SAV`)](#script-variables-saveflsav-)
* [`sys` handlers (82)](#sys-handlers-82--names-and-roles-see-the-table)
* [Message window](#message-window--ghidra-2026-12-10)
* [Audio mixer and screen (Ghidra, `OF_ADV3.EXE`)](#audio-mixer-and-screen-ghidra-of_adv3exe-)
* [Screen transitions (`sys 40`) and the CPU module](#screen-transitions-sys-40-and-the-cpu-module--ghidra-and-objdump-2026-12-10)
* [The game's screens](#the-games-screens--ghidra-2026-12-10)
* [Ghidra findings (`OF_ADV3.EXE`, 2026-12-09)](#ghidra-findings-of_adv3exe-2026-12-09)

## Install layout

```
OF_ADV3.EXE        engine (PE, 499 KB, 1123 functions)
OF_ADV3.INI        character names, fonts, colours (Shift-JIS)
PACK\GRAPHIC.DAT   108 MB, 669 members
PACK\SCRIPT.DAT    33 scripts (.obj)
PACK\SOUND.DAT     123 ADPS music
PACK\VOICE.DAT     4 428 ADP4 voices
SAVE\SAVEFL.SAV    16 KB save data (SAVERD.SAV, SAVESW.SAV are empty)
hicpu/locpu/mmx/sse(2).DLL   CPU helpers, as in OverflowADV2
```

`OF_ADV3.EXE` names `PACK\SUB.DAT` and `SAVE\SAVETM.SAV`. Neither is in the
install and the game never creates them: see "Member lookup" below and
"Savegames".

## Pack archives (`*.DAT`) ✅

The container is the one documented in `engines/overflow-adv2/FORMATS.md`: members
back to back, then an LZSS index, then a 12-byte trailer XORed with `0xF0`.
`overflow_adv2::Pack` reads all four packs. Checked by
`tests/game_data.rs`: the census of each pack matches, members sit back to
back from offset 0, and every member decompresses to its index size.

| Pack | Entries | Members |
|---|---|---|
| SCRIPT.DAT | 33 | `.obj` 33 |
| GRAPHIC.DAT | 669 | `.alpa` 1, `.alpf` 52, `.anm` 184, `.chd` 248, `.evd` 135, `.img` 46, `.snw` 3 |
| SOUND.DAT | 123 | `.adps` 123 |
| VOICE.DAT | 4 428 | `.adp4` 4 428 |

Member names are stored in mixed case (`ANM` and `anm` both occur), so
compare extensions case-insensitively.

### Member lookup: loose files and `SUB.DAT` ✅ (Ghidra, 2026-12-23)

Every member is loaded by `pack_member_load` (`0x41c9ea`, about 80 callers)
through `pack_member_load_from` (`0x41cb7a`), in this order:

1. **A loose file** named like the member in the pack's folder (drive and
   folder of the pack's path, `\`, the member name; `FUN_0041232e`,
   `FUN_004122d3`, `FUN_00412b37`). If it exists it is read whole instead of
   the member. So a file in `PACK\` overrides the member of the same name in
   any of the four packs.
2. **`SUB.DAT`**, searched by name (`lstrcmpiA`, 0x50-byte entries) in the
   index at `DAT_006c463e` with `DAT_006c4642` entries. If the entry's byte 3
   has bit 1 clear, that member is returned; if set, the original member is
   loaded too and merged with it (`sub_member_merge`, `0x41d4ba`).
3. The pack's own index.

Step 2 never runs in this build: the only writes to the count and the index
pointer set them to 0 (`sub_pack_check`, `0x41c8c0`). At start-up
`sub_pack_check` only tests that `PACK\SUB.DAT` exists and opens as a pack
(otherwise a debug message box), reads it whole, sums its bytes and throws
the sum away. `engine_startup_init` also reads the first 8 bytes of
`SCRIPT.DAT` and then of `SUB.DAT` (if present) as a version stamp: its
first byte, minus `'0'`, goes to `DAT_00bf8b5c`, which nothing reads, and it
picks the suffix of the About box's `Version %d.%0d%c%s` (`about_dialog_proc`,
`0x43cdee`), which is an empty string either way (`DAT_006c4664` and
`DAT_006c4665` are never written). So `SUB.DAT` has no visible effect.

## Graphics

### Shared with OverflowADV2 ✅

`.alpf` (200 × 150) and `.alpa` (250 × 200) are raw 8-bit pictures, decoded
by `overflow_adv2::graphic::decode`.

### `.evd` (135 files) ✅

A 12-byte header `(u32 3, u32 width, u32 height)`, then the `.crgb` command
stream (ADV2 `LoadRgb`, see `engines/overflow-adv2/FORMATS.md`). All 135 decode to
their header size with `decode_crgb` (`tests/graphics.rs`). Width and height
are 800 × 600 in the first files checked; the header is what sets them.

### `.img` (46 files) ✅

A 12-byte header `(u32 0, u32 width, u32 height)`, then raw bottom-up BGR24.
All 46 decode with `decode_bgr`. Example: `bg07b.IMG` is 275 × 224
(12 + 275 × 224 × 3 = 184 812 bytes).

### `.anm` (184 files) 🟡

Animation files in the ADV2 `.anim` layout. The first track's first frame
offset is 1 668, the ADV2 overlay header size. `overflow_adv2::Anim::parse`
reads them.

* Raw BGR frames (`FrameEncoding::Bgr`) decode with ADV2's `decode_frame`.
* `.char` frames (574 frames in total, 400 of them `.char`) do not decode with
  ADV2's decoder, which expects a bare stream at 800 × 600. They start with the
  sprite header below.

### Sprites: `.chd` (248 files) and `.anm` `.char` frames 🟡

A 20-byte header of five `u32` values, then an ADV2 `.char` stream of
**800 × 600** (`decode_sprite`; the screen size is what the EXE passes to the
draw routine, `FUN_004225ca`). The header:

| Offset | Field |
|---|---|
| 0 | `1` in all 648 sprites |
| 4 | ✅ `x`: left edge of the sprite (`.anm`) |
| 8 | ✅ `y`: top edge; 599 (the bottom row) in 108 standing sprites, see below |
| 12 | ✅ `w`: width |
| 16 | ✅ `h`: height |

Checked on the `.anm` frames (`tests/graphics.rs`):

* ✅ All 393 `.char` frames of the `.anm` files with tracks have `x` and `x + w`
  inside the track rectangle, and `y` inside the track's rows. The header
  uses the screen coordinates of the track.
* ✅ For 354 of 400 sprites (`snow_radish_anm_sprite_pixels_match_header`,
  diagnostic), the visible pixels lie in columns `x .. x + w − 1` and rows
  `y − h + 1 .. y`, where the rows are counted top-down. So `y` is the **bottom**
  edge there (`STKGR7d.ANM`: header `y = 365`, `h = 27`, pixels 339..365).
* ❓ The other 46 (`cursor01.anm`, for example) fit rows `y .. y + h − 1`
  instead, so `y` is the top edge there. The rule that decides between the two
  is not known yet.
* ❓ The `.chd` headers do not fit this layout. `(w, h, x, y)`-style readings
  give `x + w = 800` in most files (`548 + 252`, `463 + 337`), and `y + h = 600`
  in some (`127 + 473`). They are not verified against pixels yet.

Reading the header as `(w, h)` for the stride and rows overflows in 413 of 648
sprites, so those words are not the picture size.

Where the engine reads the header (Ghidra, `OF_ADV3.EXE`): the dispatcher
`FUN_004226ae(target, obj, x, y, flag)` switches on the first word of the
object:

* Type `1` (sprite): drawn only if word 3 (`w`, byte 12) and word 4 (`h`, byte
  16) are non-zero. The picture data starts at word 5 (byte 20) and goes to
  `FUN_0042291e(..., 800, 600)`, so the stream is always full screen and is
  placed at the caller's `x, y`. Words 1 and 2 (`x`, `y`, bytes 4 and 8) are
  not used by this path; the screens below read them through `chd_x`/`chd_y`.
* Type `2`: composite (words 5–8 hold a position and size, and a member name
  at word 15).

So `w` and `h` are confirmed as the sprite's size.

**Where the position really comes from (2026-12-09, Ghidra):** the engine
never reads header words 1 and 2 when it draws a sprite:

* `FUN_004226ae`, type 1: passes the stream (header + 20) and the **caller's**
  `x, y` to `FUN_0042291e` → `FUN_0040daec` → `FUN_0040e220`, which calls
  `LoadChr` through `this+0x164`. The header's `x` and `y` are not among these
  arguments.
* `FUN_0043d155` (the falling-line effect) and `FUN_0040b972`
  (`obj_anim_sprite_add`) also pass only the object's own positions.
* So drawing never uses the header's `x` and `y`: the position is the `sys`
  argument, or for an animation the object's `x, y` plus the track offset
  below. Interface screens do read the header, see "Who reads the `.chd`
  header" below.

Animation track (`.anm`, words 19–24, verified by `anm_track` and
`snow_radish_anm_track_size_matches_its_corners`):

| Word | Field |
|---|---|
| 19 | `x0`: track left, offset from the object's `x` |
| 20 | `y0`: track top, offset from the object's `y` |
| 21 | `x1`: right corner, inclusive |
| 22 | `y1`: bottom corner, inclusive |
| 23 | `w` = `x1 − x0 + 1` (182 files) |
| 24 | `h` = `y1 − y0 + 1` (182 files) |

`cursor01.anm` and `cursor02.anm` have all six words at 0 (no track). They are
the only exceptions. `FUN_0040b972` draws the object at `x + x0`, `y + y0`
with size `w × h`.

`.chd` headers (checked by `snow_radish_chd_header_is_the_visible_box`):
the header is the bounding box of the visible pixels. `x` is the left edge and
`w`, `h` the size. `y` is the **top** edge in 126 files. In 108 standing
sprites (`ST*`, all of them reaching the bottom row) it is **599**, the bottom
row, so their top is `y − h + 1`. Those are the only headers with
`y + h > 600`, which gives one rule for every file:

```
top = if y + h > 600 { y − h + 1 } else { y }
```

Both forms occur in one series (`STALC1a`/`e` hold 599, `STALC1b`/`c`/`z` the
top) and the `.char` streams are encoded the same way, so the choice is the
authoring tool's, not a format flag. 14 full-screen overlays (`cgmL`, `cgmR`)
have `(0, 0, 800, 600)`, the screen, not a box. Two kinds of header are one
pixel larger than the pixels: the six `STHTK1` sprites have no pixel in the
header's first column (header `x` 186, pixels from 187), and `map_h01` none in
its last row (header rows 17–26, pixels 17–25). The streams hold nothing there,
so the extra line is in the header only; neither picture's header is read.

**Who reads the `.chd` header (2026-12-23, Ghidra).** Four accessors, each
returning 0 for a null picture: `chd_x` (`0x4228c8`, word 1 if `w` ≠ 0),
`chd_y` (`0x4228f3`, word 2 if `h` ≠ 0), `chd_w` (`0x42288c`) and `chd_h`
(`0x4228aa`); `chd_rect_bytes` (`0x422864`) is `w · h · 3`. Every caller is an
interface screen and every picture it passes has `y` as the top edge:

* Dirty rectangles: `screen_copy_rect(dst, src, x, y, w, h)` (`0x4139c0`)
  copies the header box between 800 × 600 BGR buffers, and
  `window_blit_rows(hwnd, 0, y, 800, h)` (`0x410dbb`) sends rows `y .. y+h−1`
  to the window. Used for `BOT.CHD` and the message window (`0x427199`,
  `0x427ad0`, `0x427b0a`, `0x427baf`, `0x427c0e`), `BS.CHD` (`0x407485`, `0x4074de`, saved and
  restored through a `chd_rect_bytes` buffer), the gallery (`0x408eaf`), the
  uniform select (`stsel1a`–`3a`) and the map places (`map0001`–`0010`).
* Map (`select_screen_with_time`): a heroine's icon is drawn and hit-tested
  (`hitmap_add_sprite`, `0x4255bb`) at the place picture's
  (`x − 0x33`, `y − 6`), and her affection mark at (`x + 0x38`, `y + 0x45`).
  Moving a `map00nn.chd` header moves the icons.
* Staff roll (`ending_roll_run`): the rows to send are from `y` to
  `y + h − 1` of the current and the previous picture.

A bottom-anchored header in any of these places would point past row 599, so
standing sprites can hold `y` = 599 only because nothing reads theirs. A tool that
writes a `.chd` for an interface picture must store the top edge.

### `.snw` (3 files) ✅ decoded, 🟡 first word

The falling-line effect on the logo and credit screens (`sline01`–`sline03`,
2 492 bytes each, members of `GRAPHIC.DAT`, read as the decompressed data,
not `--raw`).

| Offset | Field |
|---|---|
| 0 | `6` in all three. Meaning ❓ |
| 4 | `0` in all three |
| 8 | `620`: number of rows |
| 12 | `u32` per row (620 entries): horizontal position of the line in that row |

The values are between 395 and 405, so the line sways about 5 px either side
of the centre. `overflow_adv3::snw::Snw` reads this; `tests/snw.rs` checks the
three files against the game.

How the engine uses it (`OF_ADV3.EXE`):

* `FUN_0043d013` builds one effect object (0x1c bytes per object, in the
  arrays at `DAT_006e3478` for the logo and `DAT_00bb2be0` for the credits).
  It picks `sline` by `rand() % 10` through a 10-entry table: `sline01` 4
  times, `sline02` 3 times, `sline03` 3 times. Word 0 is `rand() & 1` (kind 0 or 1),
  which also picks the `snow09.chd` or `snow11.chd` sprite. Word 2 is
  `rand() % 800 − 400`, the object's horizontal offset.
* `FUN_0043d155` draws one row per frame. For row `r`, `x = word2 + column[r]`,
  then −4 and `y = r − 14` for kind 0, or −5 and `y = r − 15` for kind 1. The
  row is drawn with `FUN_004226ae` only if `x < 800` and `y < 600`. It stops
  at row 620, which is the word at offset 8.
* Each object restarts when it finishes (`FUN_0043cfbe` then `FUN_0043d013`).

The engine reads only the row count (word at offset 8) and the table. `FUN_0043d155`
never reads the words at 0 and 4, so the `6` at offset 0 has no effect on the
screen. Its meaning is unknown, and it is not needed to draw the effect.

## Audio ✅ container and decoders, 🟡 quality

* `.adps` (`SOUND.DAT`, 123 members) and `.adp4` (`VOICE.DAT`, 4 428 members)
  decode with the ADV2 decoders (`overflow_adv2::audio`). Every member decodes to
  the sample count in its header, and every member is read (`tests/audio.rs`).
* The `.adps` header is the same in every file: `u32 4`, `u32 size − 12`,
  `u32 0`, `u32 size − 16`.
* Both play at **22 050 Hz**, not at Pure Mail's 44 100: `waveOut` is opened
  (`0x42e796`) as 16-bit stereo at `22050 × DAT_006cc648`, that factor is
  always 1 (`0x42e63a`), and the mixer takes one source sample per output
  sample. Played at 44 100 Hz, voices, music and effects run twice as fast.
* Smoothness (mean neighbour difference relative to amplitude, from the Pure Mail
  test): 35 of 123 `.adps` files are above 0.6, nearly all sound effects
  (`se018`–`se087`, `se201`–`se215`); 46 of 4 428 `.adp4` voices are above 0.6.
  The effects may be noise-like, as in Pure Mail, but that is not verified by
  ear. Treat them as unconfirmed until someone listens to them.

## Scripts (`.obj`) ✅ layout, string table and instruction set, 🟡 meaning of the fields

`overflow_adv3::script::Script::parse` reads all 33 scripts (`tests/scripts.rs`):
version 3 in every file, 39 functions and 109 532 instructions in total.
The layout follows the loader in `OF_ADV3.EXE` (see Ghidra findings below),
where the table offset is a **u32**. ADV2's `u16` reading fails on `srvtmr.obj`.

### File layout ✅

| Offset | Field |
|---|---|
| 0 | `u32` function table offset |
| 4 | `u16` string count (519 in `main.obj`, 4288 in `srvtmr.obj`) |
| 6 | `count` records of `u32` offset + `u16` length (the length includes the NUL) |
| after the records | the strings: Shift-JIS, NUL-terminated, contiguous, before the function table |
| table offset | `u32` table size, then 8-byte functions. The table starts at the next multiple of four after the last string (0–3 bytes of padding, checked in all 33 scripts) |

Function entry (8 bytes, from the table offset + 4):

| Offset | Size | Field |
|---|---|---|
| 0 | `u8` | Function number: global, unique across the scripts (39 functions, numbers 0–113). `usr` uses it |
| 1 | `u8` | Always 0 in all 39 functions. The loader does not read it, and it is not copied into the function slot the VM uses. Meaning ❓ |
| 2 | `i16` | `params`: the number of arguments. Every `usr` call (3 780 in all) is preceded by exactly `params` `push` instructions (`snow_radish_usr_pushes_match_function_params`) |
| 4 | `u16` | `entry`: instruction index. The instruction before it is `begin` (`07`) in all 39 |
| 6 | `u16` | `end`: one past the last instruction. The instruction at `end − 1` is `end` (`08`) in all 39 |

Checked by `snow_radish_function_entries_are_bracketed_by_markers`
(`tests/scripts.rs`). The `u16` at offset 4 is the string record count: the
records are contiguous from `6 + 6 n` in all 33 scripts (`srvetc.obj` has 0).
| then | the `u32` instructions |
| last 4 bytes | `u16` script id, `u16` version (3) |

The string table is the script's own: the loader (`script_string_table_get`,
`FUN_0040429a`) finds the script's `.obj` by id (`FUN_0041cf7e` matches the
pack entry's `u16` id), then takes the string offset from record `n`, at byte
`6 + 6 n`. The offsets are from the start of the file. The `.obj` data is the only table:
no other member of the four packs has an id.

Offsets, lengths and the NUL are checked for every string of the 33 scripts
by `Script::parse`.

Still open: the meaning of most script variables (see Script variables below).

### Script VM (`FUN_00404694`) ✅

The runner is `FUN_00436500`, which calls the VM once per instruction. Each
instruction word is `opcode << 24 | mode << 16 | value`. The VM has an
**accumulator** (`DAT_0047b7b4`): the value, a kind in bits 16–19 (0 number,
1 variable reference, 2 string) and the string table id in bits 20–31. That is
the form the `sys` arguments take (see `sys` handlers).

| Op | Mnemonic | Effect |
|---|---|---|
| `00` | `halt` | Ends the script; the runner returns to the engine |
| `01` | `jmp` | Jump by the mode operand (`10` forward, `11` backward) |
| `02` / `03` | `jt` / `jf` | Jump if the accumulator is non-zero / zero |
| `04` | `ret` | Returns from a `usr` call |
| `05` | `sys` | Calls `sys` handler `value` high byte with `value` low byte arguments |
| `06` | `usr` | Calls script function `n` (the function table, global numbers) |
| `07` / `08` | `begin` / `end` | No-ops: the dispatcher has no case for them. They bracket each function |
| `09` | `text` | Appends the accumulator to the text log, if it is a string |
| `0a` | `cleartext` | Clears the text log |
| `10` | `store` | Stores the accumulator in the variable the operand names |
| `11` | `load` | Loads the operand into the accumulator |
| `20` | `push` | Pushes the accumulator (8-byte entries, up to 0x10000) |
| `21` | `pop n` | Removes `n` entries; the last one becomes the accumulator |

Operand modes (bits 16–23):

| Mode | Operand | Meaning |
|---|---|---|
| `00` / `01` | `0` / `1` | Constants |
| `02` | high byte | Used by `usr` |
| `03` | `#n` | The 16-bit value |
| `04` | `id, argc` | `sys` handler id (high byte) and argument count (low byte) |
| `05` | `expr[n]` | String table entry `n` is an expression, evaluated by `FUN_004051e3` (see Expressions below) |
| `10` / `11` | `+n` / `-n` | Relative jump from the next instruction |
| `20` | `g[slot]` / `vN[slot]` | Variable. Bits 12–15 are the class; class `5` is the saved global (`SAVEFL.SAV`). Classes 6 and up are an engine error |
| `40`–`45` | `stack[±n]` | Stack slot: even modes count down from the top (`n` = 1 is the top, `FUN_00404fee`); odd modes read `n` entries **above** the top (`FUN_0040503f`: index `sp + n`), which is stale memory. No shipped script uses an odd mode |
| `80` | `str[n]` | String table entry `n` of the script's id (`script_string_table_get`) |

The string table is the script's own, see File layout above.

### Expressions (mode `05`) ✅ checked against the engine's evaluator

An expression is a string of space-separated tokens in **reverse Polish
order**, evaluated by `FUN_004051e3`. For every string the shipped scripts
use, this is the same as a stack machine: a token that is an operator pops
two values and pushes the result, any other token pushes a value, and at the
end one value is left, which is the result. Examples from the
scripts: `$12489 1 ==` is `variable 12489 == 1`; `V N == V N == &&` is
`(V == N) && (V == N)`.

Tokens that are values (`FUN_004058f4`):

| Token | Value |
|---|---|
| `$N` | the variable with operand `N` (decimal), `vm_operand_get`. Only the low 16 bits are used |
| `\xFF I n` | the low 16 bits of stack entry `n` from the top (`n` = 1 is the top, `FUN_00404fee`) |
| `\xFF F n` | the variable whose operand is the low 16 bits of stack entry `n` |
| `\xFF S` | not supported: error 10 |
| `@` | the absolute value of the engine's random number, `FUN_00412284` (below) |
| anything else | a decimal number read like C's `atoi` (`FUN_00443697`): optional sign, digits, then stop |

Random: `FUN_00412284` is a linear congruential step on a global 32-bit
state, `seed = seed * 0x41c64e6d + 0x3039`. The result is
`(seed + (seed < 0 ? 0xFFFF : 0)) >> 16`, keeping bits 0–14 and bit 31, read
as a 16-bit signed value. `@` takes its absolute value. The first seed is not
known; the crate takes it from the VM.

Errors do not stop the script. The engine prints `ERROR n` and uses 0:
division by zero is error 8, modulo by zero error 9, a stack reference past
the stack is error 5. A missing operand, a `(` or `)` (error 7), and a result
with other than one value are not recoverable: the string is malformed.

The operator table is read from the EXE's strings at `0x44d574`–`0x44d5b6`,
and the `switch` in `FUN_004051e3` uses these indices:

| Index | Token | Operation |
|---|---|---|
| 1–5 | `*` `/` `%` `+` `-` | multiply, divide, modulo, add, subtract (`/` and `%` by 0 give 0 and set error 8/9) |
| 6–9 | `>>` `<<` `>>>` `<<<` | arithmetic shift right, shift left, rotate right, rotate left |
| 10–15 | `>` `<` `>=` `<=` `==` `!=` | comparisons, 1 or 0 |
| 16–18 | `&` `^` `\|` | bitwise and, xor, or |
| 19–20 | `&&` `\|\|` | logical and, or |
| 21–22 | `(` `)` | not supported: the engine sets error 7 |

Checked on the 33 scripts: all 2 349 expression references are well-formed
(`tests/expressions.rs`) with a stub machine.
`overflow_adv3::expr::evaluate` implements this section; the VM supplies the
variables, the stack and the random seed through `expr::Machine`.

**How the engine really evaluates.** `FUN_004051e3` has no value stack. It
copies the string into a 1 024-byte buffer and repeats:

1. Read tokens from the start of the buffer (`FUN_00412d5e`) until one is an
   operator (`lstrcmpA` and equal `lstrlenA` against the table). If the
   buffer ends first, the **last token** read is the result
   (`FUN_004058f4`), even when other values were left before it.
2. From the position after the operator's token (after its trailing space,
   if there is one) walk back counting spaces. At the third space, the token
   after it is the right operand; at the fourth, or at the start of the
   buffer after three, the next token is the left operand. If either is
   missing, return −1.
3. Read both operands with `FUN_004058f4` (so `$N`, `\xFF` and `@` are
   read only here, once each) and apply the operator.
4. Cut the buffer at the left operand, append the result as `"%d "`
   (`wsprintfA`, format at `0x44d5b8`) and the rest after the operator, and
   start again at 1.

The return value is 0, 1 after a division or modulo by zero or a
parenthesis, and −1 for a malformed string. The VM (`FUN_00404694` at
`0x4047ec`) **ignores it**: it uses only the result, which the evaluator
sets to 0 before it starts, so a malformed string gives 0 and no `ERROR`.

Every shipped expression ends with a space, has single spaces and is at most
79 bytes, so the steps above give exactly the stack result. They differ only
on strings the scripts never use (`tests/expressions_engine.rs`,
`edge_cases_against_the_engine`):

| String | Engine | Stack model (crate) |
|---|---|---|
| no space after the last operator: `3 4 +`, `1 2 3 +` | `3 4 +` malformed (0); `1 2 3 +` gives `1 + 2` = 3 and drops the `3` | 7; malformed |
| two spaces in a row: `1  2 + ` | malformed (0) | 3 |
| values left over: `3 4 `, `3 4 + 5 ` | the last token: 4, 5 | malformed |
| `(` or `)` after two values: `3 4 ( ` | error 7, keeps the left value: 3 | error 7, fatal |
| `\xFF I 0` or a negative entry | the entry above the top, no error | error 5 |
| `\xFF I n` past the bottom | error 5, the value is uninitialised stack memory | error 5, 0 |
| `-2147483648 -1 /` | `IDIV` divide error: the game crashes | `i32::MIN` |
| a string over 1 023 bytes | overflows the buffer | evaluated |

**Check against the engine** (2026-12-23). `re/adv3_expr_oracle.py` loads
`OF_ADV3.EXE` into an x86 emulator (Python, `unicorn` and `pefile`) and runs
the engine's own `FUN_004051e3`, `FUN_00412d5e`, `FUN_004058f4`, `atoi`
(`FUN_00443722`), `abs`, the random step `FUN_00412284` and the stack reader
`FUN_00404fee`. Only the imported `lstrcpyA`, `lstrcatA`, `lstrlenA`,
`lstrcmpA` and `wsprintfA`, the debug log `FUN_0044016a` and the table read in
`vm_operand_get` (the operand is masked to 16 bits as the engine does) are
replaced. `tests/expressions_engine.rs` (set `ADV3_GAME_DIR` and `ADV3_EXE`)
runs the 1 092 distinct referenced expressions under five spread variable
sets and, for each constant in the expression, a set where every variable
and stack entry equals that constant (6 376 cases): the value, the last
error code and the random state after the call match the crate in every
case.

Other rules, confirmed on the 33 scripts:

* `sys` reads its arguments from the stack without removing them. The script
  removes them with `pop n` after the call (`main.obj`: `load #1`, `push`,
  `sys 0x1e store_scene_value, 1`, `pop #1`).
* A function's entry is the instruction **after** its `begin` marker.
* A jump may land on the instruction count, one past the last instruction.
  That is the trailer, whose top byte is 0, so it reads as `halt`. Two
  scripts jump there (`lib.obj` at 3740, `sub.obj` at 57).
* Every instruction in the shipped scripts decodes to a known opcode and
  operand, and every `sys` id they call has a name.

`overflow_adv3::script::disassemble` prints a listing. For example:

```text
0023  sys       0x03 transition_if_state1, 0
0024  load      #255
0025  push
```

### VM details that matter to a reimplementation ✅ (Ghidra, 2026-12-10)

Read from `FUN_00404694` and its helpers; VNRevival's `vnr-adv3` follows them
and walks every script from `start.obj` to the ending and back without an
`ERROR`.

* **Start-up** (`sys_init_handlers`): `sub.obj`, `lib.obj` and `start.obj` are
  loaded, in that order, each into its own context (`DAT_006d89a2`,
  `DAT_006d8984`, `DAT_006d89c0`). Loading a script (`FUN_0040438c`) copies its
  context into the slot of each function it exports, so a `usr` runs in the
  code of the script that defines it. Only `lib.obj` and `sub.obj` export
  functions. Loading also empties the text log.
* **Replacing the current script** (`script_load_named`, used by `sys 10`,
  `1c`, `1d`): the old script's function slots are cleared, a missing name
  falls back to `start.obj`, and the VM goes on at instruction 0 of the new one.
  A name without a `.` gets `.obj`.
* **Accumulator after `load`**: a constant or an expression gives its low 16
  bits with kind 0 (the expression's full result is cut). A variable (mode `20`)
  gives a **reference**, kind 1 with the operand, not its value. A string gives
  kind 2. A stack slot gives the entry's whole first word. The script id is put
  in bits 20–31 for every kind except stack slots.
* **`jt` / `jf`** test the low 16 bits of the accumulator, whatever its kind.
* **`store`** writes the low 16 bits of the accumulator (`vm_operand_set`),
  cut by the class of the target: class 0 keeps bit 0, 1 is a signed byte, 2 an
  unsigned byte, 3 a signed 16-bit value, 4 and 5 unsigned 16-bit values. Class
  5 also goes to the flag block. Every class is written to the 64 K-word
  variable table as well. Reading a class-5 variable goes through
  `var_get_special_or_flag`, so indices 1–7, `0x1e`–`0x23` and `0x28`–`0x47`
  read engine values instead of the block.
* **Stack entries** are 8 bytes: the value and a context pointer. `push` stores
  the accumulator with a null pointer. `sys` and `usr` push a **return entry**:
  kind 4 with the program counter after the call, and the calling context.
  `ret` pops one entry; if it is kind 4 it puts the program counter back in that
  context, and in every case the VM continues in the entry's context (a null
  one ends the run like `halt`). Arguments of a `usr` are below the return
  entry and the caller pops them after the call.
* **`sys` arguments** are the `argc` entries under the return entry, deepest
  first (`FUN_00404e60`). The VM pops only the return entry after the handler;
  the script pops the arguments. `sys 10` pops its arguments itself; `sys 1c`
  leaves them, and they are popped when `sys 1d` comes back to the caller.
* **`sys 1c` / `1d`** keep a 500-entry stack of (script id, program counter)
  pairs, from the return entry on top of the stack. `1d` loads the caller by
  id and sets its program counter.
* **`halt`** resets the program counter and the accumulator. The runner
  (`FUN_00436500`) then fades everything out, clears the stack and the text
  log (`FUN_00404156`), resets the stage and loads `start.obj`.
* **Choices**: the options are 1-based. `sys 07` stores the index. `sys 09`
  and `0b` store the number in the string that **follows** the chosen option
  in the string table (`atoi` of entry `index + 1`).
* **Random**: the seed (`DAT_004546d0`, 1 in the file) is set from the
  millisecond clock (`FUN_00441b21`) in `FUN_0041e8b9` at start-up.
* **Errors** (`DAT_0047b7b0`, printed as `ERROR n`): 2 `usr` of an empty slot,
  3 stack overflow (the index wraps to 0), 4 pop of an empty stack, 5 and 6
  stack slot out of range, `0xb` variable class 6 or more, `0xc` store to such
  a class, 7–10 expression errors.
* The getter and setter hooks (`FUN_0040f296`, `FUN_0040f2c0`) only serve the
  debugger's watch points and `PUREMAILCHKER100MAIN`; they change nothing.

Opcodes `00`–`21` and the mode numbers match OverflowADV2's (see
`engines/overflow-adv2/FORMATS.md`), but the VM is a different program. Do not
reuse ADV2's VM code for ADV3 without checking it against this section.

### Text shown to the player (`text.rs`) ✅ dialogue, speakers, choices and titles

The `text` instruction (`09`) logs the accumulator when it holds a string
table entry (`load str[n]` right before it). The log is emptied by `cleartext`
(`0a`) and shown by a `sys` handler:

| Handler | Shows | Role |
|---|---|---|
| `01` `text_show` | the logged strings as dialogue; the speaker set by the last `sys 05` is shown with them, and the speaker is then cleared | `dialogue` |
| `07` `text_layout0_then_call`, `09` `choice_menu_store`, `0b` `choice_menu_autosave` | the logged strings as choice options | `choice` |
| `05` `set_text_state_triple` | the second argument (a string) is the speaker name, shown with the next dialogue | `speaker` |

Checks against the game:

* In all 33 scripts, for every one of the 6 870 `text` instructions the nearest
  preceding `load` is a `load str[n]` (checked on the disassembly, ignoring
  `push` and `pop`). So no logged text comes from a variable or a parameter in
  these scripts. The walk is linear and does not enter `usr` calls.
* `main.obj` logs `はい` and `いいえ` before `sys 09`; `text.rs` finds 5
  choice options in that script.
* `srv1p.obj` opens with `はぁーあ`, said by `【神楽】` (speaker `sys 05`).
  Narration has an empty speaker string, which means no name is shown.
* The other `load str[n]` values (`se…` effect names, voice ids, file names)
  are loaded but not logged, so they are not counted as text.
* Result: 12 502 entries in the 33 scripts: 6 807 dialogue lines, 63 choice
  options, and 5 632 speaker names (a speaker name is also an entry of its
  own, with the `speaker` role; each dialogue line keeps a link to its speaker).

Checked 2026-12-09 (disassembly of the 33 scripts):

* **`sys f1`–`f3` (text input): never called.** No `sys` with id `f1`, `f2` or
  `f3` appears in any of the 33 scripts, so there is no text to export from them.
* **`sys 34` (text layers): three calls, all in `lib.obj`.** Each passes 9 numbers
  or stack values: a value from the stack, `0`, a string index (`0xf9`, `0x11b`,
  `0x13d`), and then `800`, `600`, `24`, `10`, `1`, `12`. The three strings are
  `$12524 36 >=`, `I2 0 ==` and `I2 4 ==`. They read like variable-condition
  labels, not dialogue, so they are not exported. They are in function 85,
  which no `usr` in the 33 scripts calls, and `call_script` (`sys 1c`) loads
  scripts by name only. So these calls are not reached in this install.

So the story text in the scripts is the `text` log plus the `sys` handlers above.
Nothing else in these scripts carries player-visible text.

**Text passed through `usr` functions (2026-12-10).** The linear walk above
misses speakers that a script passes to one of `lib.obj`'s functions, which
then hands them to `sys 05`: `lib` `usr 21` takes two names (parameters 2 and
3) and shows one of them depending on a flag, so 450 names were missing.
`text::Library::from_scripts` finds these roles by tracing every function's
body with a stack that starts as its parameters plus the return address: a
`sys` argument that comes from parameter *k* gives parameter *k* that role,
and the roles are followed through calls into other functions until nothing
changes. `analyze(script, &library)` then gives a string passed to such a
parameter the role of the `sys` argument it reaches.

Section titles are text too (`Role::Title`): `sys 12` and `sys 19` take the
title of the section that starts (`■…`, `☆マップ選択『…』`) as argument 0, and
`sys e4` (the scene save, see `SAVEAL%02d.SAV` below) takes the scene's name
as argument 1. Translating them translates the scene names a player sees in
a scene list.

Result (2026-12-10): 13 409 entries, 6 807 dialogue lines, 63 choice options,
6 082 speaker names and 457 titles. Left out: the 9 debug strings of `sys 15`
and the 4 script names of `sys 1c`.

**Translating.** `Translation` reads the PO files of a folder (`load_dir`),
checks them against the scripts (`check(…, &library)`) and applies them as
overrides on each script's string table (`Script::set_text`; `text()` returns
the override, `original_text()` the Japanese). An engine that shows the
translation must not run it through the original markup parser: that parser
(below, "Markup") treats every one-byte character as a command, so Latin
text would vanish. VNRevival draws translated text as plain text, with only
line breaks, wrapping between words.

## Savegames ✅ sizes, paths and the game saves

The engine keeps three state files in `SAVE\` (paths built at startup by
`engine_startup_init`, `FUN_0041dc4e`). Each is loaded whole into a buffer and saved from it:

| File | Engine buffer | Record | Install | Save |
|---|---|---|---|---|
| `SAVEFL.SAV` | `DAT_006adb28` | flat block | 16 384 bytes, all zero | `FUN_004185f7` writes `0x4000` bytes |
| `SAVERD.SAV` | `DAT_004cd328` | 5 bytes, count in `DAT_004cd32c` | 0 bytes | `FUN_00405d40` writes `count × 5` |
| `SAVESW.SAV` | `DAT_004cd334` | 7 bytes, count in `DAT_004cee8c` | 0 bytes | `FUN_00405d64` writes `count × 7` |

`SAVE\SAVETM.SAV` is named too, but the game never writes it (2026-12-23).
`engine_startup_init` loads it and compares its first byte with the version
stamp (the first byte of `SCRIPT.DAT`, or of `SUB.DAT`; see Member lookup),
then sets the result to 0 at `0x41e0f3` whatever it was. The block it skips
(`0x41e10a`–`0x41e1a8`) would delete `SAVESW.SAV`, `SAVERD.SAV` and
`SAVETM.SAV`, delete `SAVEAL00`–`99.SAV` (`saveal_delete`, `0x437070`), and
write the 8-byte stamp to `SAVETM.SAV` (`file_write_whole`, `0x412aab`): a
save wipe on a version change, switched off in this build.

Load functions: `FUN_00418570` (flags), `FUN_00405dd6` (read records),
`FUN_00405e96` (switch records). Records are allocated with a minimum of
0x20000 entries for read state when the file is missing (`FUN_00405dd6`).

**Record layouts.** The install's `SAVE\` has an empty `SAVERD.SAV` and
`SAVESW.SAV`, and an all-zero `SAVEFL.SAV`, so these layouts come from the
engine's writers. A played save set (49 `SAVEAL` slots, 10 345 `SAVERD`
records, 25 `SAVESW` records) fits them: whole records only, and no
`SAVERD` choice written twice (`snow_radish_save_files_have_engine_sizes`).
The `SAVESW` trace count is not in order across the file: `sys 18` clears it
on a new game, so it grows only within one play.

| File | Bytes | Field | Written by |
|---|---|---|---|
| `SAVERD.SAV` | 0–1 | `u16` script id | `saverd_append` (`sys 0b`, `sys_0b_choice_menu_autosave`) |
| | 2–3 | `u16` string table entry of the choice | same |
| | 4 | Never written or read by the game logic; it is only copied on save and load. The table is freed by `FUN_00405ff5`, and the duplicate check (`FUN_00407e01`) reads bytes 0–3 only | none |
| `SAVESW.SAV` | 0–1 | `u16` script id | `FUN_0040602e` (called with flag 1 by `sys 0b`) |
| | 2–3 | `u16` string table entry | same |
| | 4 | `u8` flag (1 from `sys 0b`) | same |
| | 5–6 | `u16` trace count (`DAT_004cb7c8`) at the time | same |

* `saverd_append` (`00407d76`) skips a record that is already there
  (`FUN_00407e01` compares bytes 0–3), and it stops at a capacity held in
  `DAT_004cd330` (the count is reset to 0 when full).
* `FUN_0040602e` also skips a record already present (`FUN_00406172`, bytes
  0–3). Its capacity is 1000: at 1000 the count is reset to 0 and a debug
  message is shown.
* The trace list (`trace_record_push`, `DAT_0047b7c8`) uses 5-byte records
  (`u16`, `u16`, `u8`), wraps at 0x10000 entries and is not saved as a file.
  `FUN_0040841e` restores it with the switch list from a scene snapshot.

`overflow_adv3::save::ReadRecord` and `SwitchRecord` decode these fields;
`read_all` checks the size first.

**Messages are read records too (2026-12-10).** `text_show_entries`
(`0x433505`) calls `skip_mode_set` and then `saverd_append` for every message
it shows, with the message's text-log key (script id, string entry). So
`SAVERD.SAV` holds the messages read as well as the choices; skipping stops at
a message not in it unless `NoReadSkip` is set. A `SAVERD.SAV` written by the
game (a complete play) has the same 5-byte records. `sys 04` also appends a
record, but only `lib.obj` calls it.

Not yet known: the meaning of most flag slots (see Script variables below).
The `savedata%02d.dat` slots belong to Large PonPon (see below).
`overflow_adv3::save` checks the sizes. The fifth byte of `SAVERD` and the flag
byte of `SAVESW` are never read by the game's logic (`SAVESW` is read only by
`FUN_0040602e` and the duplicate check `FUN_00406172`, bytes 0–3 and the stamp
at write time).

### Game saves: `SAVEAL%02d.SAV` ✅ layout, 🟡 parts 2 and 5

Written by `FUN_00436d7e`, read part by part by `FUN_00436ece(slot, part)`.
Checked against 22 saves of a complete play (slots 18–39) and backups from
slot 40 on.

| Offset | Size | Field |
|---|---|---|
| 0 | 4 | status, 0 |
| 4 | 4 | sum of the bytes after the header |
| 8 | 6 × 4 | offset of each part |
| 0x20 | 6 × 4 | size of each part |
| 0x38 | | the six parts |

| Part | Size | Content |
|---|---|---|
| 0 | 0x11c | the date as six `u32` (year, month, day, hour, minute, second), then at `0x1c` the save's name (Shift-JIS) |
| 1 | 0x1460 | the stage: chapter at `0x630`; the text key of the message on screen at `0xc58`/`0xc5c`; at `0x11a8` `u32` 1 and the fill colour; at `0x11b8` the background (16-byte name); at `0x11c8` five sprites of `0x28` bytes (name[16], layer, x, y, tint R, G, B); at `0x144c` the music track (−1 none) |
| 2 | | not decoded |
| 3 | 0xfbc | the text log; entries 1 and 2 hold the message's text key |
| 4 | 0x1402a | the machine: `u16` script id, `u32` pc + 1, `u32` (unknown), `u32` stack depth, `u32` call depth, `0x14000` bytes of `u32` variables (operands `0x0000`–`0x4fff`), then the calls and the stack, 8 bytes each (`u32` value, `u16` script) |
| 5 | 0x544 | not decoded |

`sys e3` jumps to a slot (runner `FUN_004375e9`). Slots from 40 on are the
backups of 一つ前の選択肢に戻る ("back to the previous choice").

**Scene recall.** The original has no scene list, but it saves scenes for
the player: at the start of some sections the scripts call `sys 13`
(`stage_subsystems_init`) and then `sys e4 (slot, name)`, which saves the game
into slot 20–39 under the scene's name (`FUN_00436cdd`), to be loaded from
the load screen. There are 20 such marks (`srvtmr.obj` 12; `srvpr`,
`srvend1`, `srvmeg`, `srvvide`, `srvasg`, `srvalc`, `srvhtk1`, `srvtme` one
each). Each scene ends with its section, at `sys 1d` (`return_script`). The
saved pc is that of `sys 13`, so a replay starts at pc + 1. Slots 18 and 19
(the baths of `srvofr0`/`srvofr1`) were saved by hand by the player, at the
start of their section's title.

### Large PonPon's saves: `savedata%02d.dat` and `MAINSYS.INI` (startup scan) ✅

These are **Large PonPon's** files, not Snow Radish's: the scan reads the
folder of the installed Large PonPon, whose `MAIN.EXE` writes them
(`engines/overflow-lpp/FORMATS.md`, `[SaveData]` and the save slots). That is why
Snow Radish never creates them. Checked against a Large PonPon install
(2026-12-23): `SAVEDATA\SAVEDATA00`–`19.DAT` and `99.DAT` are 1 568 bytes
(0x620, the block size below), and `MAINSYS.INI` `[SaveData]` has the
`SaveTimeNN` and `SaveName0NN`–`3NN` keys. The four names are the hero's
family and given names and their readings when the slot was saved. The
`SaveTime` offsets below are those of Large PonPon's label
(`%04d年%02d月%02d日%02d時%02d分%02d秒…`); the "second" is Large PonPon's
XOR check, so the ordering is only approximate. In that install every
`SaveTimeNN` is empty, so nothing is selected.

**The result is never used.** The five getters of the selected names and
their flags (`lponpon_name0_get` `0x41c723`, a duplicate at `0x41c73c`,
`lponpon_name2_get` `0x41c755`, `lponpon_name1_get` `0x41c76e`,
`lponpon_name3_get` `0x41c787`) have no caller
and no pointer anywhere in the EXE, and the slot blocks are referenced only
by the scan. It is a crossover feature left unconnected. (Flag slot 7 is
the other Large PonPon link; see Script variables.)

Read by `lponpon_save_scan` (`0x41b9c0`), called once from
`engine_startup_init` (`0041e75b`).

1. **Root.** `InstallDIR` under `HKCU\Software\Overflow\L_PONPON` (`FUN_00441c1a`).
   The value ends with `\`, because the code appends names to it directly. If
   the value is missing, the scan does nothing.
2. **Index.** `base + MAINSYS.INI`, section `[SaveData]`. For each slot `i` in
   `00`–`19`, the keys are `SaveTime%02d`, `SaveName0%02d`, `SaveName2%02d`,
   `SaveName1%02d` and `SaveName3%02d`. A name is read into a 30-byte entry.
   Missing keys fall back to a default string in the EXE (`0x45538c`–`0x4553a0`,
   Shift-JIS).
3. **Slot files.** `base + savedata\savedata%02d.dat` for `i` = `00`–`19`, and
   `savedata\savedata99.dat` for slot 99. Each file is read whole, but only its
   first **0x620 bytes** are used, with no header or compression. They are
   copied to the slot block: slot `i` at `DAT_006bbe78 + i*0x620` (21 blocks,
   zeroed first), and slot 99 at `DAT_006c38f8`, the block after slot 19. A file
   shorter than 0x620 bytes is read past its end: the copy is not clamped.
   The layout inside the 0x620 bytes is not decoded. The only code that
   references `DAT_006bbe78` or `DAT_006c38f8` is this function.
4. **`SaveTime` decoding.** The value is read at fixed offsets, not by
   separators: the year is at 0 (4 digits), then month at 6, day at 10, hour at
   14, minute at 18 and second at 22 (2 digits each). The bytes at 4, 8, 12, 16,
   20 and 24 are set to NUL after the read. An empty value gives 0. The timestamp
   is `sec + min*60 + hour*3600 + day*86400 + month*2678400 + (year-1999)*32140800`.
   That is 31-day months and 372-day years, so it only orders slots.
5. **Selection.** The slot with the largest timestamp (`>` strictly, so the first
   of equal slots wins) fills the globals `DAT_006c3f30` (`SaveName0`),
   `DAT_006c4130` (`SaveName1`), `DAT_006c4030` (`SaveName2`) and
   `DAT_006c4230` (`SaveName3`). `DAT_006c3f18`, `1c`, `20` and `24` are set to 1
   when the matching name equals its default, and to 0 otherwise. If no slot has
   a timestamp, nothing is selected.

No code in `OF_ADV3.EXE` writes these files (no `WritePrivateProfileStringA`
import, no writer of 0x620-byte blocks): their writer is Large PonPon.

## Script variables (`SAVEFL.SAV`) 🟡

The 16 KB flag block is an array of **4 096 `int32`** slots (`0x4000` bytes),
held in memory at `DAT_006adb28`. It is the whole of `SAVEFL.SAV`.

How scripts reach it (Ghidra, `OF_ADV3.EXE`):

* An operand is 16 bits. Bits 12–15 are its class (`FUN_00405095`). Class `5`
  is a global variable, and the low 12 bits are the slot (`global_slot`).
  Any other class reads a frame table (`DAT_00478998`, indexed by the whole
  operand) that is not saved.
* The getter is `FUN_004186dc` and the setter `FUN_004186b9`. They are
  registered with the VM by `FUN_00432043` (`FUN_0040400c`, `FUN_0040401b`).
* The getter (`var_get_special_or_flag`) returns engine values for a few
  indices and never reads the block for them. A script `store` to one of them
  still writes the block, but the block value is never read back:

  | Index | Value | Source |
  |---|---|---|
  | 1 | `DAT_00be68d8` | not used by the scripts |
  | 2 | 1 in full screen, 0 in a window (`DAT_00bb5b38`) | written by `main_window_create` (`0x4230da`, `0x423133`) and `window_mode_apply` (`0x411336`, `0x411443`) |
  | 3 | the clock as `HHMM` | `GetLocalTime` |
  | 4 | the date as `day + month × 31 + (year − 1999) × 372` | `GetLocalTime` |
  | 5 | always 0 | |
  | 6 | `DAT_00bf8b14` | not used by the scripts |
  | 7 | 1 when Large PonPon's install is registered but its `MAIN.EXE` is missing, else 0 (`DAT_00bb5ba4`) | `engine_startup_init` (`0x41e82d`): `lponpon_main_exe_path` reads `InstallDIR` under `HKCU\Software\Overflow\L_PONPON` and appends `main.exe`; the flag is set if that path is not empty and `file_exists` fails |
  | `0x1e` | INI `CahterMode` (default 0) | settings block `[0x3f5]` |
  | `0x1f` | INI `CahterCont` (default 3) | `[0x3f7]` |
  | `0x20` | INI `CahterLV` (default 2) | `[0x3f6]` |
  | `0x21` (33) | INI `PonPonMode` (default 1) | `[0x3f4]` = `DAT_00bb503a` |
  | `0x22` | INI `QuizCont` (default 3) | `[0x3f3]` |
  | `0x23` | INI `QuizLV` (default 1) | `[0x3f2]` |
  | `0x28 + n` | INI `CharNN_Cg` of character `n` (`n` < 20); `n` = 20–31 copy `Char01_Cg` (the loop fills 51 entries, the getter reaches 32) | table `DAT_00be1e34`, filled from the settings block by `display_init` (`FUN_0041e8b9`) and again by `settings_dialog_run` when the dialog is closed with OK |

  The settings block is `DAT_00bb406a`, filled from `OF_ADV3.INI` by
  `settings_ini_io` (`FUN_0041fceb`). The key table at `0x4556f0` gives each
  key's id, name and default, and a `switch` on the id picks the word it is
  stored in (for example id `0x4f` `PonPonMode` goes to `[0x3f4]`). The
  per-character keys `CharNN_*` take blocks of 0x1e words, and `CharNN_Cg`
  (ids `0x578 + n`) is word `0x19` of block `n`. The EXE's defaults for
  `CharNN_Cg` are 1 for characters 4, 5 and 6 (萌葱, 浅葱, 巴) and 0 for the others; the install's
  INI has the same values.

Slots inside the block that are known:

* `0x216 + row × 20 + column` (`row < 150`, `column < 20`) is the CG gallery
  table (`FUN_0040adb8` reads it, `FUN_0040ae32` writes it, `gallery_slot`).
  `FUN_0040ac42` sets a column when a named event (`EV01a`, `EV01a,EV01b`, …)
  has been seen, and `FUN_00408eaf` (the gallery screen) draws the thumbnails
  from these flags. Its names are in the table at `0x44d8e0`, 0x118 bytes per
  row, comma-separated per column. So the gallery state is saved here.

Who uses which slot (2026-12-09). Scripts reach the block in two ways: the
`load`/`store` operands (mode `20`, class 5) and `$N` operands inside expression
strings (`$N` is the decimal of the operand, so `$20690` is `0x50d2`, slot 210).
Engine code reaches it only through the setter `FUN_004186b9` and the getter
`var_get_special_or_flag` (no other accessor of `DAT_006adb28` exists).

| Slots | Meaning | Evidence |
|---|---|---|
| 203 (`0xcb`) | Game finished: set to 0, then 1, in `main.obj` (4920, 4947); the title menu (`FUN_0044090c`) reads it to swap its pictures | disassembly, Ghidra |
| 209 | Set to 1 in `main.obj` right after the scene `srv1p2` | `store` after `sys 1c` |
| 210 | Counter: `+1` in `main.obj` (4967), clamped to 10 (4973) | `expr` `$20690 1 +` and `>= 10` |
| 211 | Ending seen: 0 at the start of `start.obj` (57), 1 in `srvend2.obj` (5715), after the last line of the ending; `start.obj` reads it | `store` and `expr` `$20691` |
| 2, 7, 33 | Engine values, not the block (see the getter table): 2 full screen, 7 Large PonPon registered without its `MAIN.EXE`, 33 INI `PonPonMode`. `start.obj` waits 2 s before the title in full screen (`$20482 $12489 0 == &&`); `srvend1.obj` (5243) shows an extra epilogue passage (`■Ｊ１）ある`) when 7 is set; `sub.obj` and `lib.obj` pick the `stkgr5*` sprites over `stkgr1*` when 33 and variable 1001 are set (49 expressions) | `expr`, Ghidra |
| 42–48 | Engine values, not the block: INI `Char02_Cg`–`Char08_Cg`. `lib.obj` picks the `H` version of an event over the `N` one when the character's flag is set: 42 `EV03`, `EV14`, `EV17`, `EV18`, `EV22`; 44 `EV04`, `EV11`; 45 `EV07`; 47 `EV09`; 48 `EV10` (43 and 46 are not read) | `expr`, Ghidra |
| 0 | Set to 0 on load (`FUN_00418570` calls `FUN_004186b9(0, 0)`) | Ghidra |
| 384 + row (`0x180`–`0x215`) | Gallery event row seen. `FUN_0040ae7c` sets it from `gallery_mark_event` | Ghidra |
| 534+ (`0x216`) | Gallery table, see above | Ghidra |
| 3534 + k (`0xdce`–`0xe4d`) | "etc" event seen, by name, `k < 128`. `mark_etc_seen_by_name` | Ghidra |

No script `store` or engine code writes slots 2, 7, 33 or 42–48 of the
block (2026-12-09): the setter `FUN_004186b9` has four callers, the load
(slot 0), `FUN_0040ae7c` (slot `0x180 + row`), `FUN_0040ae32` (slot
`0x216 + row·20 + column`) and `mark_etc_seen_by_name` (slot `0xdce + k`),
and the 33 scripts store only to 203, 209, 210 and 211 (`tests/scripts.rs`).
That does not make them 0: the getter answers them from engine state, as in
the table above (2026-12-23). The played saves agree: their `SAVEFL.SAV` has
these slots at 0, and only 209 (1) and 210 (8) set below the gallery.

So with the default INI (`PonPonMode=1`, `Char04_Cg`–`Char06_Cg` = 1) the
original takes the `stkgr5*` branch in `sub.obj`/`lib.obj` when variable 1001
is set, and the `H` events of 萌葱 (44) and 浅葱 (45). A reimplementation has
to take these values from the INI and the window state, not from the block.

## `sys` handlers (82) ✅ names and roles, see the table

Registered in `sys_init_handlers` (`FUN_00432043`) by `sys_register_handler`
(`FUN_00404576`), which stores the function in `DAT_00478598[id]` for ids
`0x00`–`0xFF`. Each handler gets `(vm, argc, args)`. An argument is one
`u32`:

```
bits 0–15   value: immediate, operand (for class 1), or string index
bits 16–19  type: 0 = immediate, 1 = operand target (vm_operand_get/set),
            2 = string or object reference
bits 20–31  for type 2, the string table id (script_string_table_get)
```

`vm` is the script state. Its count of pending text entries is at `+0x2e0c`,
and the entries (8 bytes each: table id, index) are at `+0x2a0c`. The
handler's name is in Ghidra; the ✅/🟡 column says how sure the role is.

<details>
<summary><b><code>sys</code> handlers (82)</b>: the whole table, 82 rows</summary>

| id | Ghidra name | Role | |
|---|---|---|---|
| 01 | `sys_01_text_show` | Shows the queued text entries (`text_show_entries`) | ✅ |
| 02 | `sys_02_transition_if_state0` | If the screen is hidden, `screen_present_mode(…, 1)` | ✅ |
| 03 | `sys_03_transition_if_state1` | If the screen is shown, `screen_present_mode(…, 2)` | ✅ |
| 04 | `sys_04_mark_read_record` | `trace_record_push`, `skip_mode_set`, and `saverd_append` (5-byte SAVERD record) | ✅ |
| 05 | `sys_05_set_text_state_triple` | Sets the text mode `DAT_006d8978` (last immediate arg) and a pending speaker string `DAT_006d897c/8980` (last type-2 arg). `text_show_entries` shows the speaker as a header when the mode is not 1, then sets the mode back to 1 | ✅ |
| 07 | `sys_07_text_layout0_then_call` | Text layout 0, then `choice_menu_store_index` | ✅ |
| 08 | `sys_08_savesw_count_dec` | Decrements the SAVESW record count (`savesw_count_dec`) | ✅ |
| 09 | `sys_09_choice_menu_store` | Runs `choice_menu_run`; stores the chosen string | ✅ |
| 0a | `sys_0a_text_clear_state1` | Clears the text count, state 1 | ✅ |
| 0b | `sys_0b_choice_menu_autosave` | Stage init, fixed string `0x62`, `choice_menu_run` over the pending entries, result to the operand, `saverd_append`, `obj_queue_push(…, 3)`, then `savealt_copy_slot(99, 0x62)` (autosave slot 99) | ✅ |
| 10 | `sys_10_load_script_string` | Loads the script named by a string arg (`script_load_named`) | ✅ |
| 11 | `sys_11_reset_stage` | `vm_clear_operand_table`, `stage_reset_objects`, `set_stage_mode(0)` | ✅ |
| 12 | `sys_12_title_queue_push_mode0` | `set_window_title_info(0)`, `obj_queue_push(obj, 0)` | ✅ |
| 13 | `sys_13_stage_init` | `stage_subsystems_init` | ✅ |
| 14 | `sys_14_stage_release` | `stage_subsystems_shutdown` (releases the five subsystems) | ✅ |
| 15 | `sys_15_debug_messagebox_string` | `debug_messagebox` with a string (debug builds only) | ✅ |
| 16 | `sys_16_debug_messagebox_var` | `debug_messagebox("flagout %x %d")` (debug only) | ✅ |
| 17 | `sys_17_name_entry` | `cursor_show_inc`, `name_entry_dialog`, `cursor_hide_dec`, `name_entry_check_default` | ✅ |
| 18 | `sys_18_clear_flags` | Clears `DAT_004cd324` and `DAT_004cb7c8` | ✅ |
| 19 | `sys_19_title_queue_push_mode1` | `set_window_title_info(0)`, `obj_queue_push(obj, 1)` | ✅ |
| 1a | `sys_1a_destroy_window` | `DestroyWindow` (exit) | ✅ |
| 1b | `sys_1b_set_flag_bb5b4c_0` | `set_flag_bb5b4c(0)` | ✅ |
| 1c | `sys_1c_call_script` | Pushes the return point on a 500-entry stack, loads the named script | ✅ |
| 1d | `sys_1d_return_script` | Pops the stack and reloads the caller | ✅ |
| 1e | `sys_1e_store_scene_value` | Stores the last immediate arg in `DAT_00be6380`. The value is saved and restored with the scene (`scene_snapshot_build` / `scene_snapshot_restore`) | ✅ |
| 20 | `sys_20_menu_loop_run` | Runs `menu_loop_run(1, 1)`: the menu key loop, which posts `WM_COMMAND` | ✅ |
| 21 | `sys_21_wait_skippable` | Waits in 10 ms steps, skippable | ✅ |
| 22 | `sys_22_wait_scaled_skippable` | Waits, scaled by `DAT_00bb407e`, skippable | ✅ |
| 23 | `sys_23_wait_17ms_skippable` | Waits in 17 ms steps, skippable | ✅ |
| 30 | `sys_30_event_image_mark_seen` | `event_image_show(name)`, then `gallery_mark_event` | ✅ |
| 31 | `sys_31_sprite_anim_add` | `obj_anim_sprite_add`: an animated sprite object at x, y | ✅ |
| 33 | `sys_33_result_banner` | Shows the `youwin` / `youlose` banner | ✅ |
| 34 | `sys_34_text_layer_insert` | Fills the first free of 10 text layers (0x2c bytes each, `DAT_00be8f7c`) with the (table, index) pairs, then `draw_text_block`. If all 10 are in use, nothing is drawn | ✅ |
| 35 | `sys_35_mark_movie_event` | Marks `EVmov01a`/`02a`/`03a` as seen | ✅ |
| 36 | `sys_36_mark_event_seen` | `gallery_mark_event(name, 1)` | ✅ |
| 40 | `sys_40_screen_transition` | `screen_transition_effect(effect < 0x100, …)` | ✅ |
| 41 | `sys_41_copy_frame_buffer` | Copies the 800×600×3 frame buffer | ✅ |
| 42 | `sys_42_copy_frame_mode4` | `screen_copy_frame` (screen mode 4) | ✅ |
| 45 | `sys_45_event_release_screen_fx` | `event_image_release_all`, `event_image_free_buffers`, `screen_fx_3param` | ✅ |
| 60 | `sys_60_play_438ac6` | `audio_play_adps(name, loop)`: channel 2, appends `.ADPS`, stops the current audio | ✅ |
| 61 | `sys_61_audio_play_adps_vol` | `audio_play_adps_ch2_vol(name, loop, volume mode)` | ✅ |
| 62 | `sys_62_audio_play_adps_ch5_or_fade` | Channel 5, or a fade if the name is empty | ✅ |
| 63 | `sys_63_audio_stop_current` | `audio_stop_current` | ✅ |
| 64 | `sys_64_audio_fade_channel2` | `audio_fade_channel2(mode)` | ✅ |
| 65 | `sys_65_wait_sfx2_busy_skippable` | Waits while `sfx_channel2_busy`, skippable | ✅ |
| 66 | `sys_66_store_sfx2_busy` | Stores `sfx_channel2_busy` in a type-1 arg | ✅ |
| 70 | `sys_70_bgm_play_track` | `bgm_play_track(track, loop)`: BGM on channel 1 | ✅ |
| 73 | `sys_73_bgm_stop` | `bgm_stop` | ✅ |
| 74 | `sys_74_bgm_fade` | `bgm_fade(mode)`: fades channel 1 | ✅ |
| 75 | `sys_75_wait_bgm_busy_skippable` | Waits while `audio_bgm_busy`, skippable | ✅ |
| 80 | `sys_80_message_voice_line` | Shows a text line and plays its voice on channel 0 (`voice_play_adp4`) | ✅ |
| 83 | `sys_83_wait_voice_busy` | Stops the voice and waits while `voice_channel0_busy` | ✅ |
| 84 | `sys_84_voice_fade_channel0` | `voice_fade_channel0(mode)` | ✅ |
| 85 | `sys_85_wait_voice_busy_skippable` | Waits while `voice_channel0_busy`, skippable | ✅ |
| 88 | `sys_88_audio_request_reset` | `audio_request_reset`: sets a reset flag | ✅ |
| d0 | `sys_d0_music_room` | `music_room_screen`: plays the tracks from a 22-entry list | ✅ |
| d1 | `sys_d1_gallery_open` | Opens the CG gallery (`FUN_00408eaf`) | ✅ |
| d2 | `sys_d2_thumb_select` | `thumb_select_screen`; the selected index goes to the operand | ✅ |
| d3 | `sys_d3_ending_roll` | `ending_roll_run(a, b)`: loads the `*.evd` / `*.anm` staff roll and plays `b` | ✅ |
| d4 | `sys_d4_menu4_select_b` | `menu4_select_b`: four-item menu, result to the operand | ✅ |
| d5 | `sys_d5_menu4_select` | `menu4_select(imm)`: four-item menu, result to the operand | ✅ |
| d6 | `sys_d6_slot_queue_push` | Pushes two (string id, value) pairs into queue row `slot − 3` of `DAT_00be6398` (7 rows × 12 entries × 16 bytes). The oldest entry is dropped. The table is saved with the scene | ✅ |
| d7 | `sys_d7_mark_etc_seen` | `mark_etc_seen_by_name`: marks a name in the `etc00` table, flag `0xdce + index` | ✅ |
| d8 | `sys_d8_set_stage_mode` | `set_stage_mode(imm)`, and clears two flags if 0 | ✅ |
| d9 | `sys_d9_noop_loop` | Does nothing | ✅ |
| da | `sys_da_noop_loop` | Does nothing | ✅ |
| db | `sys_db_select_with_time` | `select_screen_with_time`: a 10-item select with a play-time display | ✅ |
| dc | `sys_dc_select3` | `select3_screen(default, mode)`: three-item select | ✅ |
| dd | `sys_dd_slideshow` | `slideshow_screen`: a timed viewer with a voice | ✅ |
| de | `sys_de_random_pick_unused` | Random 1–10 that is not one of the six `L237`–`L242` flags | ✅ |
| df | `sys_df_cg_grid` | `cg_grid_screen`: a CG thumbnail grid | ✅ |
| e0 | `sys_e0_open_popup_menu` | `PostMessageA(main, 0x806b, 1, 0)`. `main_wndproc` handles `0x806b` by opening a popup menu: `popup_menu_open_main` (`OFADVPOPUP`) or `popup_menu_open_back` (`OFADVBACKPOPUP`), depending on `DAT_00bb5b50`. `wParam = 1` skips the ESC key that `wParam = 0` would inject | ✅ |
| e1 | `sys_e1_call_0bba` | `post_wm_command(0xbba)` | ✅ |
| e2 | `sys_e2_call_0bbb` | `post_wm_command(0xbbb)` | ✅ |
| e3 | `sys_e3_stage_next_slot` | If the stage is active, `stage_set_fixed_string(0x61)`; `DAT_00be715c = n + 1` | ✅ |
| e4 | `sys_e4_stage_set_string_slot` | `stage_set_string_slot(operand, string)` | ✅ |
| f0 | `sys_f0_menu_list_select` | `menu_list_select`: a list dialog, result to the operand | ✅ |
| f1 | `sys_f1_text_input_to_operand` | `text_input_dialog(prompt, value)`, result to the operand | ✅ |
| f2 | `sys_f2_text_input_show_event` | `text_input_dialog`, then `event_image_show` and `gallery_mark_event` | ✅ |
| f3 | `sys_f3_text_input_sprite_add` | `text_input_dialog`, then `obj_anim_sprite_add` | ✅ |
| f4 | `sys_f4_open_display_settings` | Opens the Windows display settings (`Rundll32` / `Shell32`) | ✅ |
| f5 | `sys_f5_noop` | Does nothing | ✅ |

</details>

Shared helpers renamed on the way:

* `vm_operand_get` (`FUN_00405095`), `vm_operand_set` (`FUN_004050f5`): read
  and write an operand, see Script variables.
* `var_get_special_or_flag` (`FUN_004186dc`): the variable getter.
* `choice_menu_run` (`FUN_00425a70`): the choice screen. It returns the key
  pressed and the chosen index.
* `choice_menu_store_index` (`FUN_0043444a`): stores the chosen index.
* `script_string_table_get` (`FUN_0040429a`): resolves a (table, index) string.
* `audio_play_adps` (`FUN_00438ac6`), `audio_stop_current` (`FUN_00438bd0`),
  `audio_channel_free` (`FUN_0042dc85`), `sfx_channel2_busy` (`FUN_00438a70`),
  `voice_channel0_busy` (`FUN_00440b60`). The audio mixer is in the next section.
* `post_wm_command` (`FUN_0043f5e8`): `PostMessageA(main, WM_COMMAND, id)`.
* `savesw_count_dec` (`FUN_004061eb`), `text_show_entries` (`FUN_00433505`),
  `text_window_layout_set` (`FUN_00426848`), `screen_present_mode`
  (`FUN_004107d0`, modes 1–5).

Also renamed (stage, menus, saves, text input):

* `stage_subsystems_init` (`FUN_00436898`) and `stage_subsystems_release`
  (`FUN_004367df`): the five stage subsystems. `stage_active_check` (`FUN_0043677b`).
* `set_stage_mode` (`FUN_00436710`), `stage_reset_objects` (`FUN_0040f1da`),
  `stage_objects_any_active` (`FUN_0040f4ad`), `vm_clear_operand_table` (`FUN_00404131`).
* `obj_queue_push` (`FUN_0040ece1`): a 12-byte record into an object queue.
* `set_window_title_info` (`FUN_0043f51d`): the window title.
* `event_image_show` (`FUN_0040b16c`) and `event_image_release_all` /
  `event_image_free_buffers` (`FUN_0040b853`, `FUN_0040b693`): event image
  frames (`*.evd` and `*.anm`).
* `obj_anim_sprite_add` (`FUN_0040b972`): an animated sprite object (`*.anm` +
  `*.chd`, with a `dummy00.chd` fallback).
* `saverd_append` (`FUN_00407d76`): appends a 5-byte record to SAVERD. Only the
  first four bytes are written.
* `trace_record_push` (`FUN_004061ff`): a 5-byte record into a 0x10000-slot
  trace buffer; it is cleared by `clear_flag_4cb7c8`.
* `skip_mode_set` (`FUN_004272a9`), `set_flag_bb5b4c` (`FUN_00427176`).
* `debug_messagebox` (`FUN_004121fa`): `MessageBox` with a printf format. Shown
  only when `DAT_00bb5172` is set (debug).
* `gallery_mark_event` (`FUN_0040ac42`): finds the event name in the table at
  `0x44d8e0` (92 rows of 0x118 bytes) and sets its flag.
* `draw_text_block` (`FUN_0043ec90`): draws a text block (`DAT_006e4db8`
  table, 0x584c bytes per block, with centring flags).
* `text_input_dialog` (`FUN_0041031a`): an edit-box dialog. `menu_list_select`
  (`FUN_004102a3`): a list-box dialog.
* `stage_set_fixed_string` (`FUN_00437be4`), `stage_set_string_slot`
  (`FUN_00436792`): stage string slots.
* `savealt_copy_slot` (`FUN_004370d7`): copies `SAVE\SAVEAL%02d.SAV` between
  slots when the source exists. This is a second save naming scheme.
* Screens: `music_room_screen` (`FUN_0042bc93`), `thumb_select_screen`
  (`FUN_0043daaf`), `ending_roll_run` (`FUN_00418886`), `menu4_select`
  (`FUN_004403de`), `menu4_select_b` (`FUN_0042d566`), `select_screen_with_time`
  (`FUN_00401468`), `select3_screen` (`FUN_004027dd`), `slideshow_screen`
  (`FUN_0043d327`), `cg_grid_screen` (`FUN_0044295e`), `name_entry_dialog`
  (`FUN_0042c8b0`), `name_entry_check_default` (`FUN_0042d41c`),
  `mark_etc_seen_by_name` (`FUN_0043ec29`, the `etc00` table, flags from
  `0xdce`).
* Cursor: `cursor_show_inc` (`FUN_0040e440`), `cursor_hide_dec` (`FUN_0040e476`).

Scene state (the globals that the `sys` handlers write, saved with the scene):

* `scene_snapshot_build` (`FUN_00436908`): copies `DAT_00be6384`–`6390`,
  `DAT_00be6380`, the stage values `DAT_00be9324`–`932c`, the window title
  and the 0x540-byte queue table at `DAT_00be6398` into a 0x1460-byte block.
  It returns the block, and its size goes to the output pointer.
* `scene_snapshot_restore` (`FUN_004377fd`): the reverse. It clears the event
  images and sprites, restores the same globals, replays the stage strings
  (`draw_text_block`), starts the saved BGM and voice, and runs
  `screen_transition_effect(2, 0x215, 0)`.
* `engine_startup_init` (`FUN_0041dc4e`): the boot sequence. It sets
  `DAT_00be6384`–`6390` to −1, fills the 7 × 12 queue table with −1, builds the
  paths (`OF_ADV3.INI`, `SAVE\SAVERD.SAV`, `SAVESW.SAV`, `SAVEFL.SAV`,
  `SAVETM.SAV`, `PACK\*.DAT`), finds the pack files, and calls
  `sys_init_handlers`.

Queue table at `DAT_00be6398`: 7 rows of 12 entries, each 16 bytes
(`string id`, `value`, `string id`, `value`). `sys_d6` pushes into it, and
`scene_snapshot_build` saves it.

Main window: `FUN_00422f6d` registers `OverFlowADV_305_MAIN_WINDOW` with
`main_wndproc` (`FUN_00423907`, Ghidra name). `WinMain` is `FUN_00422be7`, and
the entry point (`0x443b34`) calls it. `main_wndproc` handles the popup
messages:

* `0x806b`: if `DAT_00bb504a` is 0, `wParam = 0` injects ESC (`0x1b`) and sets
  bit 2 of `DAT_00bb5b48`. Otherwise it sets bits 0 and 2 of `DAT_00bb5b48`
  and calls `popup_menu_track` (`FUN_004250e4`) with `popup_menu_open_main`
  (`FUN_004250c6`, `OFADVPOPUP`) or `popup_menu_open_back` (`FUN_004250d5`,
  `OFADVBACKPOPUP`).
* `0x806d`: toggles drag-and-drop and the window title.
* `0x806e`: `WinHelpA` if the help file exists.

Every `sys` handler is now named and its role verified. The `sys` table has no 🟡 rows left.
The rest of the table is verified by the callees listed above.

## Message window ✅ (Ghidra, 2026-12-10)

**Pictures** (`FUN_0041f20f`, loaded once): `WAKUH.CHD` is the window, white
at alpha ~126 over y 448–599 with a darker band at its top; it is tinted with
`MesWin_R/G/B` from `OF_ADV3.INI` (0, 0, 150 in the install) by
`FUN_0042294a`: each channel times value / 256 (`SubRgbChr`), and the part of
a value over 256 added (`AddRgbChr`). `WAKU.CHD` is the same picture untinted
and unused here. `BOT.CHD` is the button bar (x 760–780, y 515–564);
`BSC.CHD` (history) and `AUTO_OFF.CHD` (auto) are drawn over it under the mouse
and also make the hit map (`FUN_004255bb`: codes `0xfc` and `0xfd`, which post
commands `0xdae` history and `0xdac` auto). `AUTO_ON.CHD` stays on while auto
mode is on. Sprites decode to the whole 800 × 600 screen, already in place.

**Drawing** (`screen_present_mode` modes 1 and 3): the saved screen, then
`WAKUH`, then `BOT`, then `AUTO_ON` in auto mode. Mode 3 redraws only the
window band, which is how the text is cleared.

**Layout** (`text_window_layout_set`, `0x426848`), in window pixels (the
window's top is 600 − `0x98` = 448):

| Value | | |
|---|---|---|
| name | x `0x38` (56), y `0x14` (20) | style 0 (`Char00`, yellow) |
| text | x `0x38 + 0x1c` (84) | the speaker's style |
| glyph size | `0x1c` (28) | `P<n>` adds `n` |
| room at the right | `0x54` (84) | |
| room at the bottom, gap between lines | 4, 4 | lines 32 pixels apart |
| window | 800 × `0x98` (152) | |

**A message** (`text_show_entries`, `0x433505`, per text log entry): the
window is shown if hidden. If the text mode (`sys 05`) is not 1, the speaker
string is laid out first at the name position, at once and without a wait, and
the text starts on the next line; otherwise the text starts at y 20. The text
style is `CharNN` with `NN = FUN_00426760(mode)` (modes 2–`0x13` are
themselves, `0x15`–`0x1a` map to 2, 4, 5, 6, 7, 8, anything else to `0x14`).
Mode 21 (926 calls, narration) uses style 2, 神楽's. String `n + 1` is the
voice and `n + 2` an alternative voice (empty in all 6 870 texts); the voice
plays if the style's `Voice` is set. Then 100 ms pass (none while skipping), the
glyphs appear one by one, and the window waits for a click at each full page
and at the end. After the last click the voice stops and the band is redrawn
empty. The text mode goes back to 1.

**Markup** (`FUN_00428682`): only two-byte Shift-JIS characters are drawn.
A run of one-byte characters is a command, ended by the first character that
is not alphanumeric or `,`: `P<n>` size `28 + n`, `W<n>` per-glyph wait
`MessageWait + n`, `<` … `>` a group that is never split, `:` hides glyphs
until `>`, `\n` a new line, `$<c><n>` a name from the name entry tables, and
`X<a>,<b>` an icon. The scripts use only `P` (12 texts); a stray `1` in one text
is a command that does nothing.

**Line and page breaks** (`FUN_00427f65`, one line per call): glyph groups are
placed left to right. When the next three groups would reach `800 − 84`, a
group from the table at `0x45a980` (`‘“〝（〔［｛〈《「『【`, may not end a
line) starts the next line; when the next two would, the line ends unless the
group is from the table at `0x45a9a0` (small kana, `。、`, closing brackets,
`ー～`…), which may hang once past the edge. A glyph whose bottom would pass
`152 − 4` starts a new page at y 20. Glyphs are aligned to the bottom of the
line. A line broken before the end of the text (not by `\n`) is justified: the
room left up to `800 − 84` is spread over its glyphs. With full-width glyphs of
28 pixels a line holds 21, and a page four lines (three under a name).

**Glyphs** (`FUN_00429714`): a 4-level coverage mask from a GDI font
(`ＭＳ Ｐゴシック` or `ＭＳ Ｐ明朝` by style). With `FontShadow` the screen is first
darkened under the mask two pixels down and right (levels 1–4 keep 3/4, 1/2,
1/4, 0), then the glyph is blended in the style's colour.

**Waiting for a click** (`menu_loop_run`, `0x4273db`): the mark is a 32 × 32
square at (`0x2cb`, `0x22b`) = (715, 555), showing frames 0–2 of
`CURSOR01.ANM` in turn, or 0–3 of `CURSOR02.ANM` in auto mode, one every 10
steps of 17 ms. `.anm` here is a count, then (offset, size) pairs, each frame a
sprite from the screen's corner. Enter moves on when `ReturnMode` is set, Space
when `SpaceMode` is set (otherwise each posts command `0xdaf`, as Escape does;
its handler is not read yet), a left click always;
the wheel up, Backspace and Page Up open the history (`0xdae`). Auto mode
waits for the voice when `AutoMessageVoiceEnd` is set, then `AutoMessageWait`
milliseconds. Skipping (Ctrl) passes the wait when the text was read or
`NoReadSkip` is set.

**Typing** (`FUN_00427c97`): after each glyph the engine waits its `W` value
rounded down to 17 ms steps: `MessageWait=80` gives 68 ms a glyph. A click
during the typing shows the rest of the page at once.

## Audio mixer and screen (Ghidra, `OF_ADV3.EXE`) 🟡

The audio path is a software mixer on `waveOut`. It is not the ADV2 decoder
path, although the ADPS/ADP4 decoders are the same.

* Device: `DAT_006cb4f0` is the `HWAVEOUT`. Two `WAVEHDR`s (`DAT_006cb4f4`)
  are used as a double buffer. Stop and close run in `audio_channel_stop(-1)`.
* Six channel records, 0xa6 bytes each, from `DAT_006cb50c`. The state word is
  at `DAT_006cb52c + ch × 0xa6`: `0` idle, `1` playing, `2` stopping.
* Lock: `audio_lock` waits on `DAT_006cb4e8`, `audio_unlock` releases it.
* Channel roles, from the callers:
  * `0`: voice (`voice_play_adp4`, `.ADP4`, used by sys `80`, `84`, `83`, `85`).
  * `1`: BGM (`bgm_play_track`, `bgm_fade`, `bgm_stop`; names are built as
    `%s.ADPS` / `%s.P16S` from the track table at `0x44d728`, stride `0x18`).
  * `2`: sound effects (`audio_play_adps`, sys `60`, `61`, `64`).
  * `5`: second effect path (sys `62`, when the name is empty it fades instead).
  * `3`–`5` are the second bank for `0`–`2`; `audio_channel_play` picks one
    when the first is busy.
* `audio_channel_play(data, size, kind, volume, wait, channel, fade)`:
  * `kind` `1` reads an ADPS header (the `.adps` layout above); `0` is plain.
  * `volume` is clamped to `0`–`256`.
  * `wait` `0` blocks until the channel is free (`audio_channel_wait_free`),
    `1` returns at once.
  * `fade` is an optional `(start, step)` pair; `audio_channel_fade` sets
    `step = -step` and a target of `0x100`.
* MIDI-style BGM (`.MIDD`, `.P16S` track selection) is a set of stubs in this
  build (`audio_stub_midi_*`, all return 0). Only the `.ADPS` path is live.
* Helper `audio_scale_by_mode(value, mode)` scales a value by `1`, `1/2`, `2`,
  `1/4` or `4` (mode `0`–`4`). `bgm_fade` uses it before `audio_channel_fade`.
* `audio_heap_alloc` is `HeapAlloc` on a private heap (`DAT_006cc61c`), and it
  adds to a byte counter at `DAT_006d8970`.

Screen:

* Frame size is `0x15f900` = 800 × 600 × 3 = 1 440 000 bytes (BGR24). That size
  is the argument of every copy and effect below.
* `screen_copy_frame` (`FUN_004184ed`) copies the frame when `DAT_00bb4f3a` is 0
  (`FUN_0040da5c`), and otherwise calls `FUN_0040da9e` with a zero source.
  `screen_copy_frame_alt` (`FUN_00418529`) is the same with `FUN_0040da41`.
* `screen_fx_3param` (`FUN_004184c6`): `FUN_0040da77(buf, 800, 600, a, b, c)`.
* `screen_transition_effect` (`FUN_00413c69`): the effect id must be below
  `0x100`. When `DAT_00be6f28 == 3` it sets six slots (`0x6ad2d0`–`0x6ad2f8`)
  to the real effects; otherwise all six point to `FUN_00413e53`. It then calls
  `DAT_006ad2c8[id]`, so the table at `0x6ad2c8` is indexed by the effect id.
* `mem_move_overlap_safe` (`FUN_00443270`): `memmove` with the same contract.

## Screen transitions (`sys 40`) and the CPU module ✅ (Ghidra and objdump, 2026-12-10)

`sys 40` (handler `0x4358e0`) runs `screen_transition_effect` (`0x413c69`)
with an effect, a mode and a speed. Progress goes up by 4, 8, 2, 16 or 1
(speed 0–4) every `GrpWipeWait` milliseconds, as in OverflowADV2. When effects
are off (skipping, or `GrpWipeWait` 0, or `GrpWipeFlag` 0) the effect becomes
0, a cut, except effect 11, which runs at speed 5 (no animation; its figure is
still added).

**Graphics level.** `DAT_00be6f28` is 3 when the CPU module has MMX and the
INI's `GrpMix` is set (key 14, stored at `param[0x3b5]` = `DAT_00bb4f3e`; the
neighbours are `GrpWipeWait` `[0x3ae]` = `bb4f22`, `GrpWipeFlag` `[0x3af]` =
`bb4f26`, `Mmx` `[0x3b6]` = `bb4f42`). The install's INI has `GrpMix=1` and
`CpuModule=SSE2.DLL`. At level 3 the effect table points 2 → `0x4150ce`, 3 →
`0x41582b`, 4 → `0x415d74`, 5 → `0x4163eb`, 8 → `0x4167de`, 12 → `0x414aeb`;
at any other level every slot points to `0x413e53` with mode 0.

**`XFade`** (`LOCPU.DLL` `0x10001de0`, the same in the other modules) is not a
blend but an ordered 4 × 4 dissolve. The level runs from 0 to 256; a pixel
shows the new picture when its rank is below level / 16. Ranks in screen space
(the buffers are stored bottom-up):

```
15  7 13  5
 3 11  1  9
12  4 14  6
 0  8  2 10
```

Effect 1 is `XFade`. At level 3, its modes 1–5 call
`Effect(mode', 0, dst, a, b, 800, h, level, 0)` with `mode'` 5, 6, 6 (rows
250–349 only), 7 and 8. The scripts use mode 1 (5 times) and mode 5 (once).

**`Effect`** (`SSE2.DLL`, table at `0x1000b030`; `LOCPU` and `HICPU` have mode
0 only):

| Mode | Code | Does |
|---|---|---|
| 0–4 | | nothing |
| 5 | `0x1c60` | mosaic: `a` and `b` mixed with weights from the level (`w = (x − 64) · 256 / 192` past 64), then squares of `min(L, 256 − L) / 8 + 1` pixels (at most 16), each the colour of its top-left pixel |
| 6 | `0x1e00` | double image: `T(S, s)[x] = S[x + s] / 2 + S[x − s] / 2`, `a` with `s = L / 8`, `b` with `(256 − L) / 8`, mixed by `L` |
| 7 | `0x21b0` | not read |
| 8 | `0x2350` | slide: `b` shifted right by `256 − L` pixels (black at the left), mixed by `L` over `a` |
| 9 | `0x24f0` | subtract mask: picture minus a window of a mask, per channel, saturating at 0 |

**Effect 11: a figure walking in** (`0x4142c4`). Only `lib.obj`'s `usr 86`
uses it, and `usr 77` calls that in many scripts. The mode's low 12 bits pick
the figure (above `0x5f` → 0), one of 96 pictures `STKGR{1-8}{a-l}.CHD`
(800 × 600 character pictures with an `.anm` of mouths); bits 12–13 a tint
(1: 256, 256, 200; 2: 200, 200, 256). The figure is drawn over the new picture
`256 − level` pixels to the right and the result dissolved in by `XFade`.
Since `XFade` copies each rank once, rank *r* keeps the figure where it was
when the level passed 16 × (*r* + 1): at 240 − 16 *r*. The figure then stays
on the stage through `obj_anim_sprite_add(name, 0, 0, 1, tint)`.

**Effect 12: the welcome wipe** (`0x414aeb`), with `welcome2.img` and
`welcome3.img`, 2600 × 600 masks of lettering, and `Effect` mode 9. Progress
runs by 8 × the step from 0 to (2600 − 800) × 2: first the old picture minus
`welcome2` from column 1800 − progress, then the new picture minus `welcome3`
from column progress − 1800.

**Effect 2** is the patterned wipe with the `.ALPF` rules, as OverflowADV2's
type 2.

**Sound fades.** `audio_channel_fade` lowers the volume from 256 to 0 by one
every *period* calls of the mixer (`FUN_004302d0`), which runs every two frames
at 22 050 Hz. The period's base, `DAT_00be1bb8`, is 43, set by `FUN_004089d7`
only when `GrpWipeWait` is 15 (otherwise it stays 0: a step every call), and
`audio_scale_by_mode` scales it for modes 1–4. At mode 0 a fade lasts 0.998 s.

## The game's screens ✅ (Ghidra, 2026-12-10)

**Title** (`sys d5`, `menu4_select`, `0x4403de`). Two looks and two lengths:
saves on disk (`FUN_00436729` looks at the 40 slots) add "Load", and flag
`0xcb`, set once the game is finished, swaps the pictures (`FUN_0044090c`):
`T00b.EVD` + `T01b`–`T02b.IMG` (no saves), `T00c` + `T01c`–`T03c` (saves),
and after the ending `T00`/`T01`–`T02` and `T00a`/`T01a`–`T03a`. Each item is a
165 × 49 area at x 324 (`FUN_00425290`), rows `0x170`/`0x1b5` or
`0x159`/`0x19f`/`0x1e4`, drawn lit under the pointer. It returns 1 (start), 2
(load) or 4 (exit). `start.obj` also handles 3 (gallery), which this menu never
returns. It fades in at speed 2 after 500 ms the first time (argument 0), at
speed 1 later, and `sys_d5` writes the flags first.

**Uniform select** (`sys dc`, `select3_screen`, `0x4027dd`, "PLEASE SELECT
UNIFORM"): `selbase.evd` fades in (effect 1, speed 3); the uniform under the
pointer is drawn in colour (`stsel1a`–`3a.chd`, hit by their own pixels).

**Map** (`sys db`, `select_screen_with_time`, `0x401468`). Arguments: the five
heroines' places, one unused, the mask of places that can be picked (bit
*n* − 1 for place *n*), the time in minutes since the start of day 1, and the
target. Pictures (`FUN_0040237c`, 47): `mapbase.evd`; `map0001`–`map0010.chd`,
each place lit and its hit area; the heroines' icons `map_meg/alc/asg/tme/htk`
`0` (under the pointer) and `1`; `map_am`, `map_pm`; the day digits
`map_d0`–`d9` and the clock digits `map_t0`–`t9`; the affection marks
`map_h01`–`h04`, from variables 302, 305, 303, 304, 306. Each place has a
picture `bg%02d%s.img` (`FUN_00401156`). It fades in (effect 1, speed 1) and
the place picked stays lit on the screen.

**Choices** (`choice_menu_run`, `0x425a70`). The window is put away; each item
is a bar of `SELH.CHD` (an 8 × 38 strip) repeated every 8 pixels, 7 pixels
below the top of a 52-pixel row, rows 16 pixels apart (`FUN_00410cbf`), the
width `(widest text + 0x57) & !0x3f`, centred. Bars are tinted black, or under
the pointer teal (0, 150, 150) for `sys 09`, green (0, 150, 0) for an item
picked before (`SAVESW`, `FUN_00406172`), `MesWin_R/G/B` otherwise. The text,
style 1, is centred at row + `0xc`, half colour unless lit; an item picked
before has text colour `0xb8f8ff`. Keys a–i light an item, the arrows move
from the last one, the wheel up with none lit opens the history.

**History** (`FUN_004062a3`). The screen stays (`screen_present_mode` 4) with
the bar `BS.CHD` over it: five buttons on the right, lit by `BS_A`–`BS_E.CHD`
(hit codes `0xfa`–`0xfe`): four back, one back, the voice, one on, four on.
The current entry is centred (`(600 − height) / 2`), the others above and below
16 pixels apart; an entry is laid out as in the window (`FUN_00407550`), the
name at x `0x38` in style 0, the text at `0x54`. The others are drawn in half
colour (the second colour set of `FUN_00426bb4`). Keys and buttons go through
the codes of the input queue (`0x6c6674` holds how many wait): Up and `0x100`
one back, Down and `0x101` one on (past the last entry it closes the screen,
`0x4071a2`), Page Up and Left four back, Page Down and Right four on (stopping
at the last); Backspace, Space, Escape and `0x102` close it.

The middle button drags. Its press queues code 4 (`WM_MBUTTONDOWN`, `0x424643`,
when `0xbb4f76` is set); its release queues nothing. Code 4 (`0x4071db`) sets
the drag flag `0x6899bc` and keeps the pointer's place at `0x6899c0`/`c4`.
While the flag is set the loop (`0x406aed`) reads the pointer: 100 pixels or
more above that place acts as Page Up, 100 or more below as Page Down, 32 or
more below as Down, 32 or more above as Up, each with a pointer shape of its
own (`0x40e4bb`, shapes 6, 7, 5, 4; 1 otherwise); it acts on every pass, as
fast as the screen is drawn again. Over the screen, `anka01.CHD` is drawn at
the place less (15, 16), and over it `anka02` (still), `anka04` (moving back)
or `anka03` (moving on) (`0x4069cd`; the four are loaded by `FUN_0041f20f` into
`0xbe9304`–`0xbe931c`). Any queued input ends the drag (`0x42224c`), and the
queue is emptied (`0x43fbf4`), so that click or key does nothing else.

**Snow: the opening and the staff roll** (`sys dd`, `0x43d327`, and `sys df`,
`0x44295e`; their Ghidra names `slideshow_screen` and `cg_grid_screen` are
wrong). Over the screen the script left (`usr 56` with picture 81, white), two
groups of flakes fall: up to 20 two steps a tick and up to 40 one step
(`FUN_0043d240`, `FUN_00442830`), one more of each every period of 30 ticks.
A flake (`FUN_0043d013`) is `snow09.chd` or `snow11.chd`, at a random x in
−400…400, on a random path `sline01`–`03.snw` (see `.snw`), drawn at
x + offset, y = t − 14 (`snow09`) or t − 15 (`snow11`). Pictures fade in and
out by `XFade` (`FUN_0040d919`), the level going up by 2 × (256 / *n*) a tick.

- Opening: 48 ms ticks; `logo00.evd` fades in after 10 periods (*n* = 120,
  64 ticks), then voice `V0310000`; it fades out after 15; 20 periods in all.
- Staff roll: 52 ms ticks; `Credit00`–`14.evd`, 4 periods each, in at once
  and out after 3 (*n* = 50, 26 ticks); 60 periods.

Any key or click ends the snow.

**Out of reach.** The original's gallery (`sys d1`, table at `0x44d8c8`,
`0x118` bytes a row) names pictures the game does not have (`EV01a`,
`EV01a,EV01b`; the real ones are `EVnn{H,N}N{a,b,c}.EVD`, and `sys 30` marks
names like `EV01NNa` that never match), and the title never opens it. The music
room (`sys d0`) is never called. Nor are `sys 34` (`usr 85` only), `d2`, `d4`,
`de`, `e0` and `17`; `sys f0` is in a dead debug branch of `start.obj`.

## Ghidra findings (`OF_ADV3.EXE`, 2026-12-09)

Functions are named by Ghidra (`FUN_xxxxxxxx`); addresses are from the
loaded EXE (image base 0x400000). The renames (`sys_*`, `main_wndproc`,
`scene_snapshot_*`, `engine_startup_init`, and the others) are in
[`re/ghidra/Adv3NameFunctions.java`](../../re/ghidra/Adv3NameFunctions.java), which
names 188 functions when run from Ghidra's Script Manager. Library symbols
(imports and the C runtime) are not included.

### Script loader (`FUN_0040438c`) ✅

The loader reads the first word of the `.obj` as a **`u32`** (not `u16`) and
uses it as the offset of the function table:

```
u32  table_offset    function table; code starts at table_offset + table_size
u16  string_count    at offset 4: the string records (see File layout)
...
u32  table_size      at table_offset; 4 + 8 × functions
function × n        8 bytes: u8 number at +0, u8 at +1 (not read by the loader), i16 params at +2, entry u16 at +4, end u16 at +6
...  code           instructions, then u16 id at end−4 and u16 version at end−2
```

The loader's per-function loop (`FUN_0040438c`) stores, for each function number
`N`, a 0x2a-byte slot at `DAT_004789a4 + N × 0x2a`: a flag of 1, then the
`params`, `entry` and `end` fields, then a copy of the loader state. Reading
`+1` does not appear in this loop.

The optional `STACKFile:` 32-byte header is skipped when the file is longer
than 32 bytes and starts with that tag (same as ADV2).

Consequence: ADV2's `Script::parse` reads `pool_end` as `u16` at offset 0 and
`pool_count` at offset 2. In `srvtmr.obj` that gives a bogus table offset of
0x2d04; the real one is 0x12d04 (table size 4, no functions). `main.obj` only
matches because its high halfword is zero. The `u16` at 4 is the string count
(see File layout). No pool-reading code appears in this loader, so ADV2's pool
does not exist in ADV3 scripts.

### Sprite drawing 🟡

* `LOCPU.DLL`, `HICPU.DLL`, `MMX.DLL`, `SSE.DLL`, `SSE2.DLL` in this install
  are **different binaries** from the Pure Mail ones (md5 differs), but export
  the same names (`LoadChr`, `DecodeChr`, `LoadRgb`, `DecodeMapChr`, ...).
* `LoadChr` (RVA `0x1890`, stdcall, 7 arguments) reorders them and calls the
  clip routine at `0x10001190`, which skips rows (`0x10001220`, the same
  `0x9F`/`0xFF` rules as `.char`) and then calls `DecodeChr` (`0x100023f0`).
  The DLL does not parse the 20-byte sprite header; the clipping inputs come
  from the caller.
* The caller in `OF_ADV3.EXE` passes the screen as **800 × 600**
  (`FUN_004225ca` calls `FUN_0042291e(..., 800, 600)`), which matches the
  full-screen stream found above.
* The sprite path passes the stream and the caller's `x`, `y` to `LoadChr`; no
  function on that path reads the header's `x` or `y` (see "Where the position
  really comes from"). The EXE calls the DLL through function
  pointers stored in the object (`this+0x164`, `this+0x178`); the wrappers
  `FUN_0040e220` and `FUN_0040e350` forward to them.

### Loader and object list

* `FUN_0041cb7a`: member lookup by name in the pack index; entries are 0x50
  bytes, name at +4, as in ADV2.
* `FUN_00422606`: object dispatcher. Type `3` draws directly; type `4` loads
  a second member (name at object word 7) and draws it at word 0x17.
* `FUN_00409b6c` loads the gallery sprites `cgm00.evd`, `cgm01.chd`… and
  `SAM.IMG`; `FUN_0040237c` loads the map sprites (`mapbase.evd`,
  `map0001.chd`… `map_h04.chd`, 47 names); `FUN_00401156` formats
  `bg%02d%s.img`.

### Input and menu globals (`main_wndproc`, `FUN_00423907`) 🟡

All the writes to these globals are in `main_wndproc` (or the functions it
calls), read from the decompiled code.

`DAT_00bb5b48` is a bit field of input state:

| Bit | Value | Set by | Cleared by |
|---|---|---|---|
| 0 | 1 | `0x806b` with the popup menu opened (`|= 5`, with bit 2) | `WM_LBUTTONUP` / `WM_RBUTTONUP` (`&= ~5`), and the menu commands `0xe74`, `0xe75`, `0xe9c`, `0xda3`–`0xeb7` |
| 1 | 2 | `WM_LBUTTONDOWN` (`0x201`) | `WM_LBUTTONUP` (`0x202`, `&= ~3`) |
| 2 | 4 | `0x806b` when the menu key does not open a menu (cancel) | `WM_RBUTTONUP` (`&= ~5`) |
| 3 | 8 | `WM_MBUTTONDOWN` (`0x207`) | `WM_MBUTTONUP` (`0x208`, `&= ~9`) |

The meaning of bit 0 as "popup menu open" is inferred from where it is set and
cleared; it is not checked.

`DAT_00bb504a` is the INI key `PopUpMenu` (2026-12-09). The settings block is
at `DAT_00bb406a`: `engine_startup_init` calls `FUN_0041fceb(&DAT_00bb406a, 0)`,
which reads `OF_ADV3.INI` into it. The key table at `0x4556f0` (0x40 bytes per
entry: id, then name) gives `PopUpMenu` id 84 (`0x54`), and that case stores its
value at `param_1[0x3f8]`. `0xbb406a + 0x3f8 × 4 = 0xbb504a`. The install's INI
has `PopUpMenu=1`. It is only read, in the `0x806b` handler: zero makes the menu
key act as ESC (`FUN_0042230c(0x1b)`), and non-zero lets it open a popup menu.

`DAT_00bb5b50` chooses the popup variant: `0` opens `popup_menu_open_main`
(`OFADVPOPUP`), `1` opens `popup_menu_open_back` (`OFADVBACKPOPUP`). The
`0xdae` command sets it to 1 around `FUN_004062a3` when no other menu is open.

### Strings that identify the engine

`STACKFile:`, `sys[0x%x]`, `usr[0x%x]`, `OF_ADV2_BGM_SEMAPHORE`,
`%s.ADPS`, `%s.MIDD`, `%s.P16S`, `OverFlowADV_BGM_WINDOW`. The debug
formats (`drawtime`, `ERROR run obj`) show the same script trace that
ADV2 prints.

### Open

1. (Resolved 2026-12-23.) Drawing takes the position from the caller, and an
   animation's track is in the `.anm` header, words 19–24. The `.chd` header
   is the visible box, with `y` = 599 (bottom row) in 108 standing sprites and
   the top edge elsewhere: `top = y − h + 1` when `y + h > 600`. Interface
   screens read the header through `chd_x`/`chd_y`. See "Who reads the `.chd`
   header".
2. (Resolved 2026-12-09: entry fields, padding, string count, and `params` as the
   argument count, checked against the 33 scripts.) The byte at +1 (always 0)
   is not read by the loader and not copied into the VM's slot, so it has no
   effect that is visible in the code. Its meaning stays unknown.
3. Resolved (2026-12-09): the `sys` table is named and verified, all 82 entries.
   See `sys` handlers.

### Sprite dispatch (resolved, 2026-12-09)

* `FUN_004226ae` is the sprite/picture dispatcher; `FUN_00422606` is the
  object-list dispatcher that handles types 3 and 4 (`.evd` and menus).
* The DLL binding (`FUN_0040cea0`) stores the exports at the renderer object:
  `+0x164` `LoadChr`, `+0x168` `DecodeChr`, `+0x174` `SkipLineChr`,
  `+0x178` `LoadRgb`, `+0x180` `DecodeMapChr`, `+0x184` `DecodeLz`.
* Type `3` (`FUN_004225a0` → `FUN_0040e350`) calls `LoadRgb` with the data at
  byte 12. This is why `.evd` has a 12-byte header.
* Call chain for sprites: `FUN_004225ca` → `FUN_0042291e(…, 800, 600)` →
  `FUN_0040daec` → `FUN_0040e220` → `LoadChr` (`+0x164`).
