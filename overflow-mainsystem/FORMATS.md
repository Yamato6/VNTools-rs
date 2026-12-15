# Overflow MainSystem formats

Notes on the data of 妹でいこう！ (Imouto de Ikou!, Overflow / PlentyOfPretty,
2002). Each field gives its source: a function address in one of the
engine's modules, or "inferred" when it comes only from the data.

## Install layout

```text
MainSystem.exe   loader: reads PROPERTY.CNF, loads module\*.mod and *.dll
PROPERTY.CNF     Shift-JIS key = value file (title, window size, pack folders,
                 extra modules: Detail.dll, runscrmod.dll, scrth.dll)
GAME.INI         [INTEGER] user settings (text speed, font colours, volumes)
Splash.dll       splash screen; also holds the pack key (see below)
OPEN.avi         opening movie
SAVE\SYSTEM.BIN  system save
module\          one DLL per subsystem (FileSystem.mod, ScriptSystem.mod,
                 GObj_BGData.mod, GObj_CGData.mod, GObj_CHRData.mod, ...)
pack\*.CMP       data packs
```

Modules export `InitModule`, `ExitModule`, `GetModuleVersion` and one
obfuscated name with every character shifted up by one
(`_HfuNpevmfMjtu_m1` is `GetModuleList_l0`).

## `.CMP` packs (`FileSystem.mod`)

| Pack          | Members | Contents                                         |
|---------------|--------:|--------------------------------------------------|
| `BGDATA.CMP`  |     178 | 149 `.BGD` backgrounds, 29 `.ALP` wipe masks     |
| `BGMDATA.cmp` |      29 | `.ogg` music                                     |
| `CHRDATA.cmp` |     326 | `.CHR` sprites                                   |
| `EVDATA.cmp`  |     291 | `.CGD` event pictures                            |
| `SCRIPT.cmp`  |     166 | `.scr` compiled scripts                          |
| `SEDATA.cmp`  |     458 | `.ogg` sound effects                             |
| `SYSDAT.cmp`  |     193 | `.TEXB`, `.MANP`, `.CHR`, `.CGD`, `.CMAP`, `.ogg`|
| `VDATA.cmp`   |  22 711 | `.ogg` voices, plus a stray `makeogg.rb`         |

Every pack begins with the same UPX-packed Delphi DLL (`0x6400` bytes). The
engine never runs it: `FUN_100013d0` reads the pack from its end.

```text
0x6400   members, back to back, at absolute offsets
index    u32  unpacked size
         ...  LZ stream, each byte XORed with KEY[i % 16]
footer   u8[4] "PACK" XORed with KEY[0..4]         (FUN_100013d0)
         u32   offset of the index                  (FUN_100013d0)
```

`KEY` = `0f 25 3e 5c 2a 4b 77 90 05 8a 8e 46 eb 3d 11 43`, the first 16
bytes of a `"Binary"` resource of `Splash.dll` (file offset `0x17fa8`; its id
is word 6 of the table `GetResouceNo` returns). `MainSystem.exe` copies it
in `FUN_004010c0` to `DAT_0040ecec` and hands it to `FileSystem.mod` as
module message `0x19` (`FUN_004032e0`), before loading the other modules.
`FileSystem.mod` stores it in `DAT_10011cc0` (`FUN_100013a0`).

Unpacked index entries (walked by `FUN_10001a50`/`FUN_10001a90`, read by
`FUN_100016c0`):

| Offset | Type    | Meaning                                                   |
|--------|---------|-----------------------------------------------------------|
| +0     | u32     | member offset from the start of the pack                  |
| +4     | u8      | name length in UTF-16 units; 0 ends the list              |
| +5     | u8      | flags; bit 0 = compressed (`FUN_10004c00`)                |
| +6     | u32     | copied to the open file at `+0x218`, never read; always 0 |
| +10    | u16[n]  | name, UTF-16LE, no terminator                             |

A member's stored size is the next entry's offset minus its own
(`FUN_10001ab0`); the closing entry holds the index offset. A compressed
member is `u32 unpacked size` + LZ stream, without XOR (`FUN_10004b20`,
`FUN_10004ba0`, `FUN_10001080`).

Names are compared after folding `a..=z` to uppercase (`FUN_10001ac0`; the
pack object is built with folding on by `FUN_10001340(this, 1)`, which also
folds the stored names, `FUN_10001a60`).

`FUN_100043e0` opens a pack by name. It first looks for patch packs
`<name>099.CMP` down to `<name>000.CMP` (or `.COM`), then `<name>.CMP` (or
`.COM`), first in `WorkDirectory` + `PackFolder`, then in `CurrentDirectory` +
`CurrentPackFolder` (the disc). No patch pack ships with this install.

Checked on all 24 669 members (`tests/game_data.rs`): members are contiguous
from `0x6400` to the index, flags are 0 or 1, the `+6` word is always 0, and
every LZ stream ends exactly at its member's end.

### LZ (`FUN_10001000`)

```text
0x00..=0x7F  n       literal run of n + 1 bytes
0x80..=0xFF  b0 b1   w = b0 << 8 | b1
                     length   = ((w >> 10) & 0x1E) + 2   (even, 2..=32)
                     distance = (w & 0x7FF) + 1           (1..=2048)
```

The decoder stops at the requested size and cuts the last token short.

## Pictures

Rows are bottom-up (DIB order) and pixels BGR in every format. Field-level
layouts are in the rustdoc of `src/graphic.rs`; this is the summary.

| Ext    | Module             | Decoder        | Header (u32 words)                              |
|--------|--------------------|----------------|-------------------------------------------------|
| `BGD`  | `GObj_BGData.mod`  | `FUN_10001000` | data size, width, height, 0                     |
| `CGD`  | `GObj_CGData.mod`  | `FUN_10001060` | size, width, height, animation block offset     |
| `CHR`  | `GObj_CHRData.mod` | `FUN_10001300` | size, rows end, width, height, x, y, 0, 0       |
| `TEXB` | `Texture.mod`      | `FUN_10001140` | width, height                                   |
| `ALP`  | `WipeBase.mod`     | not traced     | width, height                                   |
| `MANP` | `GObj_Manpu.mod`   | not traced     | "PICT", size, (id, offset) table                |

- `BGD`: 3 bytes per pixel pair; each channel is an adaptive 4-bit delta
  coder with three states (`DAT_1000a040` deltas, `DAT_1000a100` next state),
  running across the whole picture from value 0, state 1.
- `CGD`: byte codes with the previous pixel as predictor: `00..7F` a
  big-endian word of three signed 5-bit deltas, `80..BF` repeat, `C0..FE`
  literal BGR pixels, `FF` end. The stream is padded to 4 bytes; the
  animation block (if any) follows. When the block offset is 0 (34 of 379
  pictures), word 0 counts the size without the 16-byte header.
- `CHR`: per row, `00..7E` one translucent premultiplied pixel (the engine
  blends `dst * (254 - 2c) / 256 + colour`), `7F..9E` an opaque run,
  `9F..FE` a transparent skip, `FF` end of row (the rest of the row is
  transparent). Rows end at word 1 rounded up to 4; the animation block
  starts there (first word 0 when empty).
- `TEXB`: straight BGRA; `Texture.mod` premultiplies it into 7-bit alpha.
- `MANP`: the table's offsets count from `+8`; each frame is a complete
  `CHR`; a `SEQS` block follows the frames. Word 1 is not the file size
  (167 120 for a 167 248-byte file); unexplained.

Checked on every picture of the game (`tests/game_data.rs`): 149 BGD, 379
CGD, 338 CHR, 55 MANP (all frames), 32 TEXB, 29 ALP.

Open: the animation block of `CGD`/`CHR` (read by `GObj_SubAnime.mod`, not
yet decompiled), `SEQS`, `ALP` row order, `.CMAP` (`ClickableMap.mod`; the
one file is `u32 width`, `u32 height` and one byte per pixel, region ids).

## Scripts (`.scr`)

Run by `runscrmod.dll` (`FUN_10004df0`); the commands live in `scrth.dll`
(`CScrTh`). `ScriptSystem.mod` has a different, unused u16-opcode VM.

```text
sources    UTF-16LE NUL-terminated strings, ended by an empty string
variables  same; variable 0x400 + i is name i (below 0x400: system[n])
strings    same; constants pushed by id
code       (u32 op, u32 a, u32 b) instructions, right after the strings
tail       u16 0
```

| Op | Meaning                                                             |
|----|---------------------------------------------------------------------|
| 0  | push variable `a` (`b`: 1 direct, 2 `a + pop()`, else array)        |
| 1  | push a reference to variable `a` (same modes)                       |
| 2  | push: `a = 1` integer `b`, `a = 2` string `b`                       |
| 3  | drop                                                                |
| 4  | store: pop value, pop reference, push value                         |
| 5–10 | add, sub, mul, div, mod, neg                                      |
| 11 | compare, `a`: 0x21 `==`, 0x22 `!=`, 0x23 `<`, 0x24 `<=`, 0x25 `>`, 0x26 `>=` |
| 12 | end                                                                 |
| 13 | jump to instruction `a`                                             |
| 14/15 | pop, jump to `a` if zero / not zero (push 0 / 1 first if `b`)    |
| 16 | call a command with `a` arguments; the first pushed is its name     |
| 17 | call through `FUN_100020e0` (unused)                                |
| 19 | source line `a` (debug output; unused)                              |
| 20 | sets `+0x40b0`, runs `FUN_100047f0` (unused)                        |
| 21 | message `a` starts (`FUN_10001f50`)                                 |

All 166 scripts parse and rebuild byte for byte; they hold 366 114 calls
to 28 commands (`Script::call_heads` finds each call's name by tracking the
stack): `chr_set`, `Setmes`, `Putmes` (about 113 880 each), `Fade`, `Ldbg`,
`Cch`, `Ldchr`, `Playbgm`, `Playse`, `Ccc`, `Rch`, `Lch`, `RLdchr`,
`LLdchr`, `Manpu`, `Ldev`, `BgdXY`, `Change`, `Setsel`, `Wait`, `Getflag`,
`Setflag`, `Setsysbit`, `Setrcflag`, `Ending`, `Getsysbit`, `EVScr`,
`Movie`. One call in `729ka.scr` (instruction 5705) has no name: the
compiler turned an undefined identifier into an array reference that pops
the pushed "Ldchr".

### Text

Text is passed to commands as string constants, and the compiler gives
every pushed string its own table entry (checked on all scripts), so
`text.rs` keys a translation by script and string index and applies it by
replacing that entry.

| Command   | Arguments after the name           | Text                 |
|-----------|------------------------------------|----------------------|
| `chr_set` | face, [name, [mode]]               | name (`【久志】`)    |
| `Setmes`  | text, [voice, [voice]]             | text                 |
| `Setsel`  | text, target, [text, target ...]   | every text           |

A `Setmes` follows `message N` (op 21), which numbers the message, and the
last `chr_set`; a `chr_set` with no name makes the message narration. A
typical line:

```text
push "chr_set" / push 1 / push "【麻由夏】" / call 3 / pop
message 0
push "Setmes" / push "ＯＫ。目を覚ましたから、解凍成功" / push "711fu_0000" / call 3 / pop
push "Putmes" / call 1 / pop
```

The scripts show 113 884 messages, 87 946 speaker names and 290 options
(202 120 strings). `func_Setmes` hands the text to `FUN_10008b00`, which
replaces `*1` (239 uses) and `*2` (736) with names the engine keeps at
`CScrTh+0x57ce` and `+0x57ea` (defaults from `PTR_DAT_1004177c` and
`PTR_DAT_10041784`); then the text goes through the ANSI code page
(Shift-JIS) and the engine wraps lines itself, so no script has a line
break. `vtext*.scr` hold what look like writer's notes (`・91ma_endへ`) as
messages; they are exported like the rest.

Open: what each command does (`scrth.dll`), the `system[]` slots, saves
(`SAVE\SYSTEM.BIN`, `.BIT`), the history file `CURRENT.HIS`.
