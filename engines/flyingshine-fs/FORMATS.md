# FlyingShine FS engine data formats

The packs and scripts of FlyingShine's FS engine. Pictures, music and voices
are plain PNG and Ogg files inside the packs.

| | |
|---|---|
| **Engine** | FS, of FlyingShine |
| **Game read** | CROSS†CHANNEL (2003) |
| **Program** | `cc.exe`, dated 2003-09-15, 720 896 bytes |
| **SHA-256** | `12cdcfc78e2d37254f98d18cb3a25ede3942eacfc86ac8ead6c69100a05a59ba` |

**What is where**

| Files | Format | Section | `vntools fs` |
|---|---|---|---|
| `.pd` | packs | [Packs](#packs-pd-) | `list`, `extract`, `pack` |
| `_pdinfo.json` | what `extract` writes for `pack` | [Extracted folders](#extracted-folders-_pdinfojson) | |
| `.dsf`, `.def` | scripts, as text | [Scripts](#scripts-dsf-def-), [Dispatch](#dispatch) | `disasm` |
| the text in them | | [Text](#text), [Translations](#translations) | `text` |

**Marks.** ✅ confirmed in the program · 🔶 read from the shipped packs and
from prior work (the Python VNTools), not yet checked in the program.

* [Install layout](#install-layout)
* [Packs (`.pd`)](#packs-pd-)
* [Extracted folders (`_pdinfo.json`)](#extracted-folders-_pdinfojson)
* [Scripts (`.dsf`, `.def`)](#scripts-dsf-def-)

## Install layout

| Path | Mode | Members | Contents |
|------|------|--------:|----------|
| `bgm.pd` | `PackOnly` | 26 | music, Ogg Vorbis (`.ogg`) |
| `cg.pd` | `PackOnly` | 1 125 | pictures, PNG (`.png`, 23 named `.PNG`) |
| `script.pd` | `PackPlus` | 315 | scripts: 311 `.dsf`, 4 `.def` (`global`, `omake`, `player`, `system`); Shift-JIS text, one command per line |
| `se.pd` | `PackOnly` | 121 | sound effects, Ogg Vorbis |
| `voice.pd` | `PackOnly` | 8 999 | voices, Ogg Vorbis |
| `ccop_a.avi`, `ccop_b.avi`, `fs_logo.avi` | | | movies, outside the packs |
| `global.dat`, `omake.dat`, `system.dat` | | | files the game writes |

Every member is a whole file in a standard format: nothing needs
decoding past the pack.

`Pack_OpenMember` (`0x408b70`) opens a file by name: a `.dsf` or `.def`
is looked up in `script.pd` first (names compared without case), and only
a name the pack lacks is opened as a loose file, `script\<name>`. A loose
file therefore cannot replace a script of the pack: a changed script is
put into a rebuilt `script.pd`. The three `.avi` files are not AVI: they are
MPEG-1 program streams (320×240 video, Layer II sound at 44.1 kHz), read
by the [`mpeg1`](../../codecs/mpeg1/README.md) crate (`vntools mpeg`).

The function names below are applied to a Ghidra project by
`re/ghidra/FsNameFunctions.java`.

## Packs (`.pd`) 🔶

All integers little-endian.

| Offset | Size | Field |
|-------:|-----:|-------|
| `0x00` | 8 | mode tag, `PackOnly` or `PackPlus` (no NUL) |
| `0x08` | 56 | zero |
| `0x40` | 8 | member count (u64) |
| `0x48` | 144 × count | directory |

Directory entry:

| Offset | Size | Field |
|-------:|-----:|-------|
| `0x00` | 128 | name, NUL-padded; the shipped names are ASCII without folders |
| `0x80` | 8 | offset of the data from the start of the pack (u64) |
| `0x88` | 8 | size of the data (u64) |

In `PackPlus` packs every data byte is stored XORed with `0xFF`; the
header and the directory are not. `PackOnly` stores the data as is.

The directory has room for 16 384 entries in all five packs: the unused
entries are zero and the first member's data starts at `0x240048`
(`0x48 + 16 384 × 144`) whatever the count. The data follows in directory
order with no gaps and ends at the end of the file. The member order is
not sorted (`script.pd` starts with `CCD0022a.dsf`, then `cca0002.dsf`).

`PackWriter` writes this layout (more entries than 16 384 grow the
directory instead), so rebuilding a pack from its members in the stored
order gives the shipped file byte for byte. The Python VNTools wrote the
data right after the used entries; `Pack` reads both layouts, since it
only follows the offsets.

## Extracted folders (`_pdinfo.json`)

`vntools fs extract` writes `_pdinfo.json` next to the members, as the
Python VNTools did, so folders extracted by either tool can be packed
again by the other:

```json
{
 "mode": "PackPlus",
 "order": [
  "CCD0022a.dsf",
  "cca0002.dsf"
 ]
}
```

`order` is written by a full extraction only; a filtered extraction keeps
the order of an earlier full one in the same folder. `vntools fs pack`
takes the mode from `--mode`, then from this file, then `PackPlus`; files
named in `order` keep their place and any other file follows, sorted by
its `/`-separated path. `_pdinfo.json` is never packed.

## Scripts (`.dsf`, `.def`) ✅

Scripts are Shift-JIS text, one statement per line. The interpreter is a
global object at `0x4fec50`.

### Loading and lines

`Script_Load` (`0x414b30`) reads the whole member into a fixed buffer of
`0x40000` bytes (object `+0xc`) without checking its size, and undoes the
`PackPlus` transform itself: **a script may not exceed 262 144 bytes**.
`Script_Step` (`0x417b30`) reads one line from the position at `+0x4000c`:
a line ends at CR LF or at a lone LF, and a line longer than 1 027 bytes
stops the script. Empty lines and lines that start with `/` (comments) or
`:` (labels) are skipped; any other line goes to `Script_Dispatch`.

`Script_Step` also records, per script name, the furthest byte position
read (the already-read mark used by skipping): a rebuilt script with lines
of other lengths moves those marks.

`.def` files are read by `Script_ReadDefinitions` (`0x414cb0`) with the
same line rules; it only acts on `SYSTEMSET %d %d %d %d %d %d %d` and
`NUM $%s %d` (variable definitions).

### Dispatch

`Script_Dispatch` (`0x417a60`) asks `GetStringTypeExA` (`CT_CTYPE3`) about
the first character. If it is full-width (`C3_FULLWIDTH`) the line is text
(handler 0). Otherwise the line is compared, as a prefix of the name's
length, with the 58 names of the table at `0x49f20c`, in order; the first
match `n` (counted from 1) selects handler `n`. A line that matches no
name is text too (handler 59, the same function as handler 0). The
handlers are pushed in this order by `Script_Init` (`0x417d40`); the
handlers that parse arguments were checked against their `sscanf`
formats.

<details>
<summary><b>Dispatch</b>: the whole table, 47 rows</summary>

| # | Name | Handler | Arguments (`sscanf` format) |
|--:|------|---------|-----------------------------|
| 0 | (full-width text) | `Cmd_Text` `0x415490` | the whole line |
| 1 | `>` | `Cmd_TextGt` `0x415500` | the rest of the line is text, shown in another window style |
| 2 | `CSQ` | `0x415530` | `CSQ %d %d %d %d %d %d %d` |
| 3–7 | `TH`, `TL`, `TP`, `TC`, `TN` | `0x4155a0`, `0x4155e0`, `0x415620`, `0x415660`, `0x415680` | none |
| 8 | `TWS` | `0x4156a0` | `TWS %d` |
| 9 | `TWP` | `0x4156f0` | `TWP %d` |
| 10 | `TS ` | `0x415730` | `TS %d` |
| 11 | `FSZ ` | `0x415790` | `FSZ %d` |
| 12 | `FCO ` | `0x4157e0` | `FCO %d %d %d` |
| 13 | `SCL ` | `0x415840` | `SCL %s` |
| 14 | `SCM` | `0x4158a0` | |
| 15 | `BC` | `0x414e30` | `BC %d %d %d` |
| 16 | `GL` | `0x414e90` | `GL %d %s` |
| 17 | `GI` | `0x414f80` | `GI %d %d` |
| 18 | `GO` | `0x414ff0` | `GO %d %d` |
| 19 | `GP` | `0x4150f0` | `GP %d %d %d %d` |
| 20 | `GD` | `0x4150b0` | |
| 21 | `GS` | `0x415060` | `GS %d %d` |
| 22 | `CIN` | `0x4152b0` | `CIN %d %d %d %d %d` |
| 23 | `CR` | `0x415270` | `CR %d` |
| 24 | `CSI` | `0x415320` | |
| 25 | `CSO` | `0x415340` | |
| 26 | `CSC` | `0x415360` | `CSC %d %d %d` |
| 27 | `SEF` | `0x415420` | `SEF %d %d` |
| 28 | `CP` | `0x4153d0` | `CP %d %d` |
| 29 | `AL` | `0x415220` | `AL %d` |
| 30 | `WVP ` | `0x4158c0` | `WVP %d %s %d %d %d` |
| 31 | `WVS ` | `0x415990` | `WVS %d %d %d` |
| 32 | `MVP` | `0x4159f0` | `MVP %s %d` |
| 33 | `MVS` | `0x416ed0` | |
| 34 | `SWITCH` | `0x4165d0` | `SWITCH %s %d`, then case lines `%d %s` |
| 35–44 | `0` … `9` | `Cmd_Nop` `0x4165c0` | `SWITCH` case lines, skipped when reached |
| 45 | `IF` | `0x4162b0` | `IF %s %s %s %s` |
| 46 | `ELSE` | `Cmd_Nop` | |
| 47 | `$` | `0x415f90` | `$%s %s %d` or `$%s %s $%s` |
| 48 | `RD` | `Cmd_Nop` | |
| 49 | `JMP` | `0x415df0` | `JMP %s` |
| 50 | `JF` | `0x415cd0` | `JF %s` |
| 51 | `:` | `Cmd_Nop` | (labels never reach dispatch) |
| 52 | `CALL` | `0x415ae0` | `CALL %s` |
| 53 | `RET` | `0x415c50` | |
| 54 | `WT ` | `0x416840` | `WT %d %d` |
| 55 | `WOPEN ` | `0x416990` | `WOPEN %d %s %d %d %d %d` |
| 56 | `WCLOSE ` | `0x416a50` | `WCLOSE %d` |
| 57 | `DST` | `0x416a90` | |
| 58 | `GEF` | `0x415190` | `GEF %d %d %d` |
| 59 | (no match) | `Cmd_Text` | the whole line |

</details>

Names with a trailing space are listed with it: `TS 0` is a command but
`TS0` would be text.

Every name is ASCII and no ASCII character is full-width, so the
full-width test never changes the outcome: a line is text exactly when it
starts with no name. In the shipped scripts that is a line starting with a
Shift-JIS double-byte character, plus two lines of `CCD0004.dsf`
(`NAME　ななか～NANACA～`, `JOB 　次世代美少女`) that start with no name and
are shown as text.

`sscanf` stops at the first conversion that fails and the handlers do not
check the count, so lines often give fewer arguments than the format
(`CSQ 0 1 1`, `WVP 0 vfCCB2101fyu000` for a voice, `GP 5 0 0`). Words after
the last conversion are never read: four `GL` lines end in ` 1 0` and four
`WVS` lines carry a sound name (`WVS 2 se105 1 0`).

`IF` (`IF %s %s %s %s`) compares a variable (`$name`) with a number or
another variable; the operators are `==`, `!=`, `>` and `<`. When the
condition holds, the handler moves the read position back to the last
place in the line where the fourth word appears and returns, so the rest
of the line runs as a statement of its own: `IF $B == 1 JMP LA0005A`,
`IF $B == 1 $B = 2`. When it does not hold, the line is skipped, and if
the next line starts with `ELSE ` the read position moves 5 bytes into it,
so the rest of that line runs instead; an `ELSE` line reached any other
way is a no-op. No shipped script uses `ELSE` or `SWITCH`.

### Census

The 311 `.dsf` scripts of `script.pd` have 190 001 lines, all ending in
CR LF but the last of 182 scripts, which has no line break; none is longer
than 224 bytes: 41 948 text lines, 136 `>` lines, 73 846 commands, 284 labels,
7 comments and 73 780 blank lines. The commands, by count: `TP` 41 606,
`WVP` 11 758, `GL` 6 272, `GI` 4 083, `GS` 3 542, `SEF` 2 343, `GP` 918,
`WVS` 622, `WT` 582, `CALL` 413, `$` 403, `RET` 318, `GO` 275, `IF` 235
(every one runs a `JMP` or an assignment), `JMP` 179, `AL` 114, `CSQ` 55,
`TS` 42, `TL` 22, `TWS` 19, `WOPEN` 16, `WCLOSE` 12, `MVP` 5, `MVS` 5,
`JF` 4, `FSZ` 2, `TC` 1. The four `.def` files hold only comments and
`NUM` lines.

### Text

`Cmd_Text` and `Cmd_TextGt` pass the line to `Msg_AddText` (`0x40e420`).
It walks the text **two bytes at a time**: it cuts the line at the first
`/` found at an even byte offset (the rest is a note for the writers,
such as `/*`, `/#` or `/（★★★淡々と）`, never shown), draws every glyph
with `TextOutA` on two bytes, and wraps after a fixed number of two-byte
cells, with line-start and line-end rules for punctuation. The engine
therefore expects every character to take two bytes: a run of single-byte
characters (ASCII, half-width kana) of odd length shifts every following
character by one byte. Speaker names are part of the line
(`太一「……」`). `Cmd_TextGt` reaches `Msg_AddText` through
`Msg_ShowTextGt` (`0x42cde0`), which passes the line from after the `>`:
there the even offsets are counted from that byte.

Each script line starts a new row; the engine wraps a long line after a
fixed number of cells per row (`+0xb284` of the message object, set per
window style at run time, not a constant of the file). The note of a line
is never shown: 726 of the 42 084 shipped texts have one.

### Translations

`vntools fs text export` writes one PO message per text or `>` line, keyed
`<script>:<line>` (1-based, as `disasm` numbers lines); the note is a
comment. When a translation is written back, the text is encoded as
Shift-JIS with:

* every run of single-byte characters of odd length followed by a space,
  so ASCII is drawn two letters to a cell and every double-byte character
  still starts at an even offset;
* `/` turned into `／`, since it would cut the text at an even offset;
* in a text line, a first character that would make the line a command,
  a comment or a label (`GO`, `TP`, `$`, a digit, `>`, `:`, `/`) turned
  into its full-width form;
* the note put back after the text, at an even offset.

Shift-JIS has no accented Latin letters (`á`, `ñ`, `ü`), `¿` or `¡`; a
translation that uses them is reported and not written, unless it is
folded (`--fold`): each such character becomes its plain form (`á` → `a`,
`ñ` → `n`, `¿` and `¡` dropped, `«»“”` → `"`, `–—` → `-`).

`vntools fs text apply` writes a new `script.pd` with the translated
scripts in place of the originals (same mode and member order); with no
translation it rebuilds the original byte for byte. The engine's
already-read marks in `global.dat` are byte positions per script, so a
translated script moves them: start the translated game with its
original `global.dat` set aside. Translating every
text into itself rebuilds all 311 scripts byte for byte.
