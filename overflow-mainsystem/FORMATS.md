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
| `ALP`  | `Wipe_AlphaFade.mod` | `FUN_10001070` | width, height                                 |
| `MANP` | `GObj_Manpu.mod`   | `FUN_10001680` | chunks "PICT", "SEQS", "ENDE" (tag, u32 size)    |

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
- `ALP`: one byte per pixel, bottom-up rows like the rest. `FUN_10001070`
  scales each byte to 0..128 (`v * 128 / 255`); `FUN_10001110` requires
  the screen to be 4 times the mask in both sides, and `FUN_100011e0` uses
  one byte for a 4x4 block, starting at the screen's bottom row (all 29
  masks are 200x150). During the wipe the old and new pictures are mixed
  with weights from `Wipe_ALPHA64.dll`'s tables at `(m + t) << s`: `t`
  rises from -128, `s` (0..2) sharpens the edge. The two clock masks
  (`0023`, `0028`) start at 12 o'clock only when read bottom-up.
- `MANP`: a list of chunks, each a 4-byte tag and a u32 data size, ended
  by `ENDE` (size 0). `PICT` holds an `(i32 id, u32 offset)` table ended by
  id -1, offsets from the chunk data, and one complete `CHR` per frame.
  `SEQS` holds the animations (below).

Checked on every picture of the game (`tests/game_data.rs`): 149 BGD, 379
CGD, 338 CHR, 55 MANP (all frames and sequences), 32 TEXB, 29 ALP.

### Mouth animation (`GObj_SubAnime.mod`)

The block after a `CGD`'s or `CHR`'s pixels is a list of parts ended by a
0 word:

```text
+0x00  u32  size of the part, this word included
+0x04  i16  character (chr_set's first argument: 1 麻由夏, 4 秋帆, 7 母 ...)
+0x06  i16  variant (always 0; scrth.dll asks for 0)
+0x08  i16  frame count (always 3)
+0x0A  i16  unused (0)
+0x0C  i16  x, i16 y, u16 width, u16 height
+0x14  frames of bottom-up BGRA rows, alpha 0 (clear) to 128 (opaque)
```

`x` and `y` are in the same coordinates as a `CHR`'s position (for a `CGD`,
its top left). `FUN_10002400` loads a part and premultiplies it by
`alpha / 128` (`FUN_10002290`, with an optional per-channel tint);
`FUN_10002530` copies pixels with alpha 128 and up, skips 0, and blends the
rest as `dst * (256 - 2a) / 256 + colour`, like `CHR`.

The parts are mouths. When a voice starts, `scrth.dll` attaches it to the
speaking character ("AttachVoiceAnimetion", `FUN_1001fda0`); each tick
(`FUN_1001b070`) it reads the voice's level and shows frame 0 when the level
is within ±0x40, otherwise the next step of the pattern at `DAT_10044a38`
(`2 1 2 0 1 2 1 0 2 1 2 0 1 0 1 0`, 16 steps), through the interface
`FUN_10001080` (character, variant, frame). In event pictures (239 parts in
222 pictures, up to 3 per picture) frame 0 is the picture's own pixels, the
closed mouth. Sprites (322 parts) leave the part's place clear, so the mouth
is always drawn; two of them (`STharuru04ac`, `STharuru04bc`) animate a
whole half body larger than the sprite.

### `MANP` animations (`SEQS`, `FUN_10001680`)

`(i32 id, u32 offset)` pairs ended by id -1, offsets in bytes from the chunk
data, then instruction words `op << 24 | argument`:

| Op | Meaning                                                              |
|----|----------------------------------------------------------------------|
| 00 | end of the sequence: return to the caller of `90`, or stop            |
| 10 | show frame `n` (a `PICT` id) at the next wait                         |
| 11 | show nothing                                                          |
| 20 | wait `n` ms                                                           |
| 21 | wait `n` ms at a resting point: marks the object idle (`+0x49`), and does not go on while it is held (`+0x4a`) |
| 80 | loop `n` times (0 forever) up to `81`                                 |
| 82 | loop until `n` ms have passed, up to `83`                             |
| 90 | run one of the next `n` words (sequence ids), picked with `rand`, then go on after them |

Waits count from the previous wait's end, so animations do not drift. The
game's 55 files use 00, 10, 11, 20, 21, 80 and 81, with waits of 41, 83, 125,
166, 250 and 333 ms; most loop three frames forever or play them once and
hide. `vntools ms extract --convert` writes them as `<name>.txt`.

### `.CMAP` click maps (`ClickableMap.mod`)

`u32 width`, `u32 height`, then one region id per pixel, 0 for none. Unlike
the pictures the rows are **top-down**: `FUN_100010e0` widens the ids to
u16, `FUN_10001130` places the map, and `FUN_10001040` answers a mouse
position with the id at `width * (y - top) + (x - left)`. `FUN_10001150`
can also fill a rectangle with an id, for maps built in code.

The one file, `SYSDAT/KaisouMap.CMAP` (800x114), is loaded by `scrth.dll`
for the recollection screen and placed at (0, 116) over `kaisou.BGD`; its
regions 1-5 (upper row) and 6-11 (lower row) are the 11 character buttons
and match the drawn buttons only when read top-down.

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
| `Setsel`  | text, option, [text, option ...]   | every text           |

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
replaces `*1` (239 uses) with the hero's family name (`CScrTh+0x57ce`, 吉住)
and `*2` (736) with his given name (`+0x57c0`, 久志), both saved with each
game; then the text goes through the ANSI code page
(Shift-JIS) and the engine wraps lines itself, so no script has a line
break. `vtext*.scr` hold what look like writer's notes (`・91ma_endへ`) as
messages; they are exported like the rest.

Open: what each command does (`scrth.dll`), the `system[]` slots.

## Saves (`SAVE\`, `scrth.dll`)

Layouts come from the code (`FUN_1000cd60` writes a game, `FUN_1000aec0`
reads it) and were checked on four real saves made in the prologue
(`pror1.scr`): each parses whole and rebuilds byte for byte, their system
bits are the `Setsysbit`s played (135, then 132..134 and 125), the flags
1475..1477 are the event pictures 451..453 (`mayuka01`, `01a`, `01b`) and
choice 246 is the option picked. `vntools ms save <file>` shows any of
them. Slot 99 is written along with a slot save (a copy of the latest).

| File            | Contents                                                    |
|-----------------|-------------------------------------------------------------|
| `SYSTEM.BIN`    | the 0x2300-byte flag buffer (`FUN_100070d0` / `FUN_10007160`) |
| `SISGO<nn>.BIN` | a saved game                                                |
| `<script>.BIT`  | 0x200 bytes of read-message bits of one script              |
| `SISGO<nn>.HIS` | `CURRENT.HIS` at the time, `u16 0`, size of the last record (`+0x1ecc`), its sequence number (`+0x1ed0 - 1`) |

### Flags

Bit `n % 8` of byte `n / 8` of a region:

| Bytes            | Bits                                         | Into `SYSTEM.BIN` |
|------------------|----------------------------------------------|-------------------|
| `0x000..0x080`   | system bits 0..0x3FF (`Setsysbit`, `Getsysbit`) | ORed |
| `0x080..`        | flags (`Setflag`, `Getflag`, `Resetflag`, up to 0x117FF) | kept per game |
| `0x100..0x180`   | event pictures seen: `Ldev name n` and `Setrcflag n` set flag 0x400 + n | ORed |
| `0x180..0x280`   | choice options picked, by `Setsel` option number (`FUN_10007bc0`) | ORed |
| `0x300..0x1300`  | not traced                                   | copied |

`FUN_10009390` merges a game's buffer into the system one when saving and
loading. The recollection screen reads system bits 100..110, one per
button (`FUN_10007ac0`).

### `SISGO<nn>.BIN`

Fields follow each other with no padding (`CScrTh` offsets):

```text
u16[3]      date from _strdate: month, day, year; u16[3] time
char[14]×4  given name (+0x57c0, *2), family name (+0x57ce, *1) and their
            readings (+0x57dc, +0x57ea), Shift-JIS: 久志 吉住 ひさし よしずみ
u32 n, u32 current (+0x570c), n × (i32 x, i32 y, wchar[64] file)   backgrounds, n ≤ 4
u32 n, u32 current (+0x5764), n × (same)                           second list, n ≤ 4
8 × (i32 x, i32 y), u32[8] running, u32[8] sequence, 8 × wchar[64] file   Manpu slots
u32 n, n × (i32 x, i32 y, wchar[64] file, u32 character)          sprites, n ≤ 8
wchar[64]×3 the running script (+0x904), +0x984, +0xa04
u32[7] +0xa84..+0xa9c, byte[0x100] +0xaa0, byte[0x100] +0xba0, u32 +0xca4,
byte[0x100] +0xca8, u32 +0x12f0
byte[0x2300] the flags; u32 +0x1304; u32 +0x1318
u32 n, n × 8 bytes  the script machine's values (+0x1310); value 31's second word is the ip
u32 n, n × (name bytes, 0, u32 value)   named values (std::map at +0x132c)
u8 0, u8 0
```

The `.BIT` saved with a game is named after the running script, its
directory and extension dropped. `message n` (opcode 21, `runscrmod.dll`
`FUN_10001f50`) sets bit `n % 8` of byte `n / 8`, and skips numbers past the
buffer: only the notes scripts (`vtext*.scr`, up to 7000) have any.

### `CURRENT.HIS` (message history)

`CURRENT.HIS` sits in the game folder. The engine appends one record per
message (`Putmes`, `FUN_1001fe20`) and per picked choice (`FUN_1000f4d0`).
The history object at `CScrTh+0x1ecc` writes records to disk
(`FUN_100124e0`). It keeps the last 0x200 in memory and reloads them by
walking back from the end of the file with each record's previous size
(`FUN_100126c0`). Records follow each other with no file header:

```text
u16 size, u16 size of the previous record (0 for the first)
u32 file offset of this record (-1 in memory until written)
u16 type, u16 0, u32 sequence number (+0x1ed0, from 0)
type 1, message:
  u32 voice 1 length, u32 voice 2 length, u32 speaker length (UTF-16 units)
  u16 character (global 0x10051a68: chr_set's number, 0 for none; it picks
      the voice volume slot), u16 0, u16 0
  at +0x22: voice 1, voice 2, speaker, text, as UTF-16 with no separators,
  then 4 zero bytes
type 2, picked choice:
  u16 0, u16 option index (from 0)
  at +0x14: the option text, then 16 zero bytes
```

Voices are ids such as `pror1_0016`. Some lines play two voices
(`pror1_0432` + `pror1_0434`). The speaker keeps its brackets
(`【久志】`), and the text is stored after substitution (`*1` reads 吉住). The
game's `current.his` (432 records) and the four saved histories rebuild
byte for byte. `vntools ms save` prints them.
