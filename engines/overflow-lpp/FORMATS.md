# Large PonPon data formats

The files, script machine and screens of Overflow's first game. Its engine is
the ancestor of [OverflowADV2](../overflow-adv2/FORMATS.md): the C++ classes
carry a `GC` prefix (`GCPackFile`, `GCPackFileIndex`, `GCFiles`, `GCMidi`) and
several asset extensions are shared (`.OBJ`, `.CRGB`, `.CHAR`, `.ALPF`,
`.ALPM`, `.ADP4`), but the packs are different and all the code is in
`MAIN.EXE`, without CPU helper DLLs.

| | |
|---|---|
| **Engine** | Overflow's first, without a name of its own |
| **Game read** | Large PonPon (らーじPonPon, 1999-11-26) |
| **Program** | `MAIN.EXE` 1.01I, 167 936 bytes; the addresses are of this build |
| **SHA-256** | `2eb0bcfd7d2a80868d17cada10c88a23b693b2a79f1d4eb7a2e945c8a66de7ba` |

**The files**

| Files | Format | Section | `vntools lpp` |
|---|---|---|---|
| `PACK\*.DAT` | packs | [Pack archives](#pack-archives-dat-) | `info`, `list`, `extract` |
| `.CRGB`, `.CHAR`, `.PCHR`, `.P256`, `.CANM`… | pictures | [Graphics](#graphics-) | `extract --convert` |
| `.ADP4`, `.SMFD` | voices, effects and MIDI music | [Audio](#audio) | `extract --convert` |
| `.OBJ` | scripts | [Scripts](#scripts-obj--bytecode-commands-command-meanings-partly-), [Commands](#commands--0x80) | `disasm`, `census` |
| the text in them | | [Translatable text and speakers](#translatable-text-and-speakers) | `text` |
| `MAINSYS.INI` | settings | [`MAINSYS.INI`](#mainsysini-) | |
| `SAVEDATA\*.DAT` | saves | [Save files](#save-files-savedatasavedatanndat) | `save` |

**The game on screen**: [title](#title-menu-title_menu-mode-fc-titlemenu_open-0x402990), [CG gallery](#cg-gallery-cg_mode-n-fb-0x4023a0), [map](#map-map-f4-map_open-0x404230),
[heart menu](#heart-menu-heart_menu-mode-fa-heartmenu_open-0x404580), [message window](#message-window-look),
[choices](#choices-choice_clear-choice_add-value-seen-text-choice_run-initial), [log](#message-log-msgwin_update-states-200000x4ee9) and [staff roll](#staff-roll-staff_roll-page-fd-staffroll_page-0x4029f0).

**Marks.** ✅ confirmed in the program · 🔶 inferred from the data only.

* [Install layout](#install-layout)
* [`MAINSYS.INI`](#mainsysini-)
* [Pack archives (`*.DAT`)](#pack-archives-dat-)
* [Graphics](#graphics-)
* [Audio](#audio)
* [Scripts (`.OBJ`)](#scripts-obj--bytecode-commands-command-meanings-partly-)
* [Screens](#screens)
* [Save files (`SAVEDATA\SAVEDATAnn.DAT`)](#save-files-savedatasavedatanndat)
* [Still to reverse](#still-to-reverse)

## Install layout

| Path | Contents |
|------|----------|
| `MAIN.EXE` | engine (MSVC, Win32) |
| `MAINSYS.INI` | config (`[ConfigData]` `ConfigNN`), player names, sound devices, save slot captions, 21 font slots (`FontNameNN`/`FontSizeNN`/`FontColorNN`) |
| `PACK\SCRIPT.DAT` | `.OBJ` scripts |
| `PACK\GRAPHIC.DAT` | images and animations |
| `PACK\SOUND.DAT` | `.ADP4` voice/effects, `.SMFD` MIDI music |
| `SAVEDATA\SAVEDATAnn.DAT` | save slots 00-19 and 99, 1568 bytes each |

The registry key `HKCU\Software\Overflow\L_PONPON` value `InstallTYPE`
selects where `GRAPHIC.DAT` and `SOUND.DAT` are read from (1 = hard disk,
2 = CD path) ✅ (`WinMainBody`, `0x413260`).

## `MAINSYS.INI` ✅

Read by `Ini_LoadMainSys` (`0x413a30`), Shift-JIS; `src/ini.rs` follows it.

* `[ConfigData]`: `ConfigNN` goes to `u16` slot NN of the config block
  (`*0x8ebea8`), which is also the scripts' `u` variables (`uNN` =
  `ConfigNN`). Only the slots of five groups are read: `BaseMax1`
  slots from 0, `BaseMax2` from 16, `BaseMax3` from 32, `BaseMax4` from 48,
  `BaseMax5` from 56. `Config33` is read on its own (default 1).
* `[NameData]` `Max`, `NameNN`: 32-byte buffers. Shipped: `伊能`, `歩`,
  `いのう`, `あゆむ` (the hero's family name, given name, and readings).
* `[FontData]` `Max`, `FontNameNN`, `FontSizeNN` (default 400; a GDI weight),
  `FontColorNN` (default `00FFFFFF`; hex digits 2–7, parsed without checks).
* `[SoundDevice]` `WaveDevice`, `MidiDevice`.
* `[SaveData]` `DataMax`, then per slot `SaveTimeNN`, `SaveTextNN`,
  `SaveName0NN`–`SaveName3NN` (the four names when saved), and
  `SaveTime99` for the automatic slot.
* `Max` and `DataMax` are not checked: the arrays hold 8 names
  (`0x8ec2bc`, 32 bytes each), 32 fonts (names `0x8ebeb8`, weights
  `0x8ec3bc`, colours `0x8c6d20`) and 20 save labels (times `0x8c6fd0` and
  texts `0x8c74d0`, 64 bytes each; `SaveName0`–`3` in `0x8c8470`,
  `0x8c7f70`, `0x8c81f0`, `0x8c7cf0`, 32 bytes each), and larger counts write past
  them. `src/ini.rs` stops at those sizes.

`ConfigNN` slots with a known effect (from the code that reads them; the
control of the settings dialog that sets each one is under Settings
dialog below):

| Slot | Shipped | Read by | Meaning |
|---|---|---|---|
| 00 | 8 | `0x414810` | text speed: the delay per glyph is `Config00` × 10 ms (80 ms shipped); 0 shows pages at once (`+0x744`) |
| 01 | 1 | `0x414810` | Ctrl skips only pages marked read by `read_flag` (`+0x746`); 0 skips everything |
| 02 | 4 | `0x414810` | auto mode: wait `Config02` × 250 ms after a page (`+0x74c`; half of it at a full page) |
| 03 | 1 | `MsgWin_Update` | auto mode waits for the voice to end (0 = do not wait) |
| 04 | 3 | `Cmd_Transition`, `0x4010f0`, `0x402ff0` | effect speed: durations use 3 − value steps; 0 skips effects |
| 05 | 0 | `0x414810`, `0x40e7c0`, `0x4147e0` | full screen (toggled with Alt+Enter): `0x414810` passes it to `Game_SetFullScreen` (`0x40c7f0`); forced to 0 when no 800 × 600 mode exists |
| 33 | 1 | `0x414810` | in full screen, switch to the colour depth the engine found (24, 32, 16 or 15 bit) instead of keeping the desktop's (see Settings dialog); forced to 1 when 800 × 600 at the desktop's depth is not available |
| 16–19 | 1 1 0 1 | `0x414810` | glyph drawing: the mode `0x8c7b58` is 0 when `Config16` is 0, else 1 (`Config17` = 0) or 2, and `0x4172d0` draws with `0x417090` (solid where coverage > 0x3f), `0x417100` or `0x417230`; `Config19` (`0x8c7b52`) adds a black shadow 2 px right and 1 px down |
| 17, 18 | 1 0 | `0x414810` | the message window's style `0x8c7b54` (see Message window look): `Config17` gives it a soft top edge, `Config18` darkens it to a quarter instead of a half; `Config18` also darkens the log and the icons' backgrounds |
| 24 | 1 | `0x407420`, `0x407860` | the log shows the darkened scene behind its pages (0 = black) |
| 17 | 1 | `Cmd_Transition`, screens, `0x406d00`, `0x4072c0` … | effects with masks and fades; 0 uses the 4 × 4 dither (code 99) instead |
| 20 | 1 | `MsgWin_Update` | move the mouse pointer onto the selected choice (`SetCursorPos`) |
| 21 | 192 | `MsgWin_Update` | voice volume (0 = off; × 0x101 for `waveOutSetVolume`) |
| 22 | 192 | `MsgWin_Update`, `Cmd_PlayAdp4`, `Cmd_PlayPchr` | volume of sounds: voices flagged by `voice`, `play_voice` and `.PCHR` sounds |
| 23 | 160 | `Cmd_PlaySmfd`, `0x408fb0` | music volume (0 = no music) |
| 25 | | `Cmd_PlayPchr` | `.PCHR` animations (0 = skip them) |
| 32 | 1 | scripts (`u32`), CG gallery | ＰｏｎＰｏｎモード: use the `_P` versions of the CGs that have one |
| 48–55 | 1 0 1 1 0 0 1 0 | scripts (`u48`–`u54`), CG gallery | アンダーヘアー (pubic hair) for heroine 2–9 (`w16`): `DEFINE.OBJ` sub 49 sets `w37` = 128, and sub 8 then shows the kind-3 `.CANM` patch (`canm_frame 1, 0, 3, 0`) |
| 56–63 | 1 | `MsgWin_Update` | voice on/off for characters 2–9 (`voice_char`) |

`0x414810` applies these slots to the engine after `MAINSYS.INI` is read
and after the settings dialog closes. The message window object is at
`0x425668`, so its fields are also globals: `+0x744` = `0x425dac`
(instant text), `+0x745` = `0x425dad` (page read), `+0x746` = `0x425dae`
(skip read pages only), `+0x747` = `0x425daf` (auto mode, toggled by
menu item `0x9c47`), `+0x749` = `0x425db1` (skip to unread text, menu
item `0x9c46`, cleared by an unread `read_flag`), `+0x74c` = `0x425db4`
(auto wait), `+0x750` = `0x425db8` (glyph delay, scaled by `03xx`).
Ctrl held is `0x4255d1`; a click or the confirm key is `0x4255cf`.

### Settings dialog

`Settings_DialogProc` (`0x40f250`) holds a tab control (item 1000) with
four pages, each a dialog resource handled by `Settings_PageProc`
(`0x40f470`). On open, `Settings_FillControls` (`0x40cd50`) copies
`Config00`–`63`, the font names, weights and colours into the object at
`0x428d80` (`Config00` at `+0xda8`) and sets the controls from them; on
OK, `Settings_ReadControls` (`0x40daf0`) reads the controls back, the
copies replace the live arrays, and `Config_Apply` (`0x414810`) runs.
Cancel and the close box drop the copies. Check boxes write 1 when
checked; a pair of radio buttons writes 0 for the first and 1 for the
second. Sliders write their position, volumes × 8.

| Page (resource) | Control | Label | Slot | Range |
|---|---|---|---|---|
| 基本 (111) | `0x3f0` | メッセージ表示速度 (速い … 遅い) | 00 | 0–15 |
| | `0x419` | 未読メッセージは飛ばせない | 01 | |
| | `0x41b` | 自動送り速度 | 02 | 0–8 |
| | `0x424` | 音声再生の終了を待つ | 03 | |
| | `0x40f` | ワイプ速度 | 04 | 0–5 |
| | `0x405` / `0x406` | 画面モード(Alt+Enter): ウィンドウモード / フルスクリーンモード | 05 | |
| | `0x45e` | フルスクリーン時、色数を変更する | 33 | |
| 基本２ (112) | `0x407` / `0x408` | 合成画質: 速度重視 / 画質重視 | 16 | |
| | `0x440` | MMXを利用する | 17 | |
| | `0x40a` / `0x40b` | メッセージ表示: 枠を明るく / 枠を暗く | 18 | |
| | `0x3fb` | 文字に影を付ける | 19 | |
| | `0x434` | 選択肢表示時にマウス位置を自動的に修正する | 20 | |
| | `0x441` | メッセージ読み直し時、背景に絵を表示する | 24 | |
| | `0x45b` | エフェクトアニメを再生する | 25 | |
| | `0x43a` | ボリューム: 音声 | 21 | 0–31, × 8 |
| | `0x436` | ボリューム: 効果音 | 22 | 0–31, × 8 |
| | `0x437` | ボリューム: ＢＧＭ | 23 | 0–31, × 8 |
| 詳細設定 (108) | `0x421` … `0x431` | メッセージフォント: 名前, フォント名, フォントの太さ, 色 R/G/B, 初期値 | `FontNameNN`, `FontSizeNN`, `FontColorNN` | weight 1–9 × 100, colour 0–255 each |
| | `0x442`, `0x443` / `0x444` | アンダーヘアー: 名前, ヘアーなし / ヘアーあり | 48–55 | |
| | `0x458`, `0x459` / `0x45a` | 音声再生: 名前, 音声なし / 音声あり | 56–63 | |
| | `0x445` | ＰｏｎＰｏｎモード | 32 | |
| システム情報 (107) | | CPU, graphics and sound information (read only) | | |

The 名前 lists pick the slot. The font list holds slots 8–15 (名前表示,
システム, 主人公, るり香, 美咲, ゆかり, 桃里, かおり), then 16 さつき, 17
キリシマ and 18 メルチナ, each only when the global flag `f4007`, `f4008`
or `f4009` is set (`Flags_Test`, `0x412930`). `SATUKI2.OBJ` sets `f4007`
and `TAITYOU1.OBJ` sets `f4008`; no script sets `f4009`, so メルチナ never
shows up in these lists. The アンダーヘアー and 音声再生 lists
hold the heroines from るり香 on, so slots 48–52 and 56–60, plus 53/61,
54/62 and 55/63 under the same flags. 初期値 (`Settings_ResetFont`,
`0x40e560`) asks first, then puts back the selected font's shipped values.

Some controls depend on the hardware, and `Config_ClampToHardware`
(`0x4147e0`) also forces their slots after `MAINSYS.INI` is read:

* `MMXを利用する` is disabled and `Config17` forced to 0 when the CPU has no
  MMX (CPUID bit 23, `0x8ec2b8`).
* The screen-mode buttons are disabled and `Config05` forced to 0 when no
  800 × 600 mode works (`0x8c9104`). `Display_ProbeModes` (`0x411740`)
  tests 800 × 600 at 24, 32, 16 and 15 bit, then at any depth, keeps the
  first that works (depth at `0x8c9100`, 0 for any), and also tests
  800 × 600 at the desktop's depth (`0x8c9106`).
* `フルスクリーン時、色数を変更する` is disabled and `Config33` forced to 1
  when that last mode fails. `Display_EnterFullScreen` (`0x4118f0`) uses
  the desktop's depth only when `Config33` is 0 and the mode exists.
* The 音声 and 効果音 sliders are disabled with no wave device
  (`0x8c7b74`), the ＢＧＭ slider with no MIDI device (`0x8c9d04`).

## Pack archives (`*.DAT`) ✅

`GCPackFileIndex::OpenPackFile` (`0x4178f0`) reads word 0, then loads
`word0 * 512` bytes as the index. `GCPackFile::Find` (`0x417440`) looks a name
up, and `GCPackFile::OpenFile` (`0x417680`, `0x417750` for a caller-owned
buffer) reads the member. All offsets are in 512-byte sectors.

```text
0x000  u32       index size in sectors (also the first data sector)
0x004  u32[255]  bucket table: word k = byte offset of the first entry whose
                 key byte 0 is >= k; Find scans entries from word k to word k+1
0x400  entry[]   sorted by key, 16 bytes each:
                   +0x0  key[12]
                   +0xC  u32 first sector of the member
       sentinel  key FF x 12, sector = end of the pack
```

Member size = next entry's sector − this sector, so members are padded to a
whole sector; the formats inside carry their own length. Members are stored
as is (no compression or encryption at pack level). Bytes after the sentinel
up to the end of the index are leftover garbage.

### Key encoding

Each character `c` becomes the 6-bit code `(c - 0x20) & 0x3F`. The base name
(up to the first `.`, max 12 characters) and the extension (max 4) are padded
with code 0 and packed four codes per 24-bit big-endian group: three groups
for the name, one for the extension. Matching is exact, so it is
case-sensitive; every shipped name is uppercase.

Example: `BGMMODE.OBJ` → `8a 7b 6d | be 49 40 | 00 00 00 | be 2a 80`.

### Large PonPon contents

| Pack | Members | By extension |
|------|---------|--------------|
| SCRIPT.DAT | 241 | `.OBJ` 241 |
| GRAPHIC.DAT | 703 | `.CANM` 251, `.CRGB` 232, `.CHAR` 111, `.BGD` 76, `.PCHR` 11, `.ALPF` 7, `.ALPM` 5, `.P256` 4, `.PRGB` 4, `.ICON` 2 |
| SOUND.DAT | 4400 | `.ADP4` 4385, `.SMFD` 15 |

## Graphics ✅

The screen is 800 × 600, 24-bit, bottom-up (a DIB section). Script
commands load each kind of picture into its own layer: `.BGD` background
(`Cmd_LoadBgd`, `0x40a2c0`), `.CRGB` event CG (`Cmd_LoadCrgb`, `0x409fb0`;
`0x40a100` appends `_H`, `_P` or `_HP` to the name for variants), up to two
`.CHAR` sprites (`Cmd_LoadChar`, `0x40a410`; the name `@` clears the slot),
and a `.CANM` overlay per layer (`Cmd_LoadCanm`, `0x40a840`).
`0x40a9c0` composes them.

| Extension | Count | Codec | Size |
|---|---|---|---|
| `.CRGB` | 232 | ADV2 `.crgb` (`0x411d20`) | 800 × 600 |
| `.BGD` | 76 | ADV2 `.crgb` (same routine) | 800 × 600 |
| `.CHAR` | 111 | ADV2 `.char` | 800 × 600 |
| `.PCHR` | 11 (50 frames) | frame table of `.char` | 800 × 600 |
| `.ICON` | 2 (16 frames) | frame table of `.char` | 32 × 32 |
| `.CANM` | 251 (785 frames) | own format, below | per track |
| `.PRGB` | 4 (190 frames) | frame table of raw BGR | per frame |
| `.P256` | 4 (324 records) | palettised, below | 150 × 112 |
| `.ALPF` | 7 | raw 8-bit | 200 × 150 |
| `.ALPM` | 5 | raw 8-bit | 800 × 600 |

All 1 796 pictures and frames decode (`tests/game_data.rs`).

### Codecs shared with ADV2

* `.CRGB`/`.BGD`: same command stream as ADV2 `LoadRgb`; the delta table
  is built at `0x411c60` with the same formula. Every file decodes to
  exactly 480 000 pixels.
* `.CHAR`: same commands as ADV2 `DecodeChr`. Three draw routines are
  picked by the display setting: `0x411df0` (alpha ≥ `0x40` drawn opaque,
  the rest skipped), `0x411f30` (five levels, thresholds `0x1A, 0x34,
  0x4D, 0x67`) and `0x416a10` (MMX, weight tables at `0x58b9c8`).
  `DrawChar` (`0x416b70`) places the sprite at a script-given (x, y):
  negative x clips columns, positive y skips rows of the stream. The
  stream always holds 600 rows of 800 pixels.

### Frame tables (`.PCHR`, `.ICON`, `.PRGB`)

```text
u32 count
u32 offset[count]   from the start of the file
frames ...          each runs to the next offset
```

* `.PCHR` (`Cmd_PlayPchr`, `0x40a5d0`): `.char` frames shown one after
  another at x, y (see PCHR playback below).
* `.ICON` (`0x407cd0`, drawn by `0x4072c0` / `0x407420`): the message
  window's 8-frame waiting icons, `.char` at 32 × 32 (stride 96 bytes).
* `.PRGB` (`FUN_00401bb0`, drawn by `DrawPrgbFrame` `0x401c50`): each frame
  is `u16 width, u16 height`, then `width × height` `B, G, R` pixels, rows
  **top-down**, sometimes followed by padding. Buttons and menu art
  (`TITLEPACK`, `PACKCGMD`, `PACKMAP`, `PACKHART`).

### `.P256` (`DrawP256Thumb`, `0x401da0`)

CG-gallery thumbnails, `CGMODE01`–`05` (the EXE asks for 05; the pack has
01–04). Back-to-back `0x45A0`-byte records, 81 per file (20 thumbnails × 4
states + 1):

```text
+0x000  u8[256]      grey level per index (drawn when not selected)
+0x100  u8[256][3]   B, G, R per index (drawn when selected)
+0x400  u8[112][150] indices, rows top-down
```

### `.CANM` (`Canm_SetupTracks`, `0x411090`)

Four 16-byte track headers, then frame data:

```text
+0x0  u16 x, u16 y, u16 width, u16 height   screen rectangle
+0x8  u8  kind        0 = unused; 1 = mouth (lip sync), 3 = pubic hair patch (one frame, mosaicked)
+0x9  u8  character   the `voice_char` value whose voice moves this track
+0xA  u8  frames
+0xC  u32 offset      first frame, from the start of the file
```

A frame is `width × height` pixels of `A, B, G, R`, rows bottom-up; frames
of a track follow each other (`width × height × 4` bytes apart). Opacity is
`A / 128` (`0x80` opaque): the MMX path (`0x411210`) indexes the weight
table one slot lower than for `.char`, and the five-level path (`0x4112c0`)
uses thresholds `0x1B, 0x35, 0x4E, 0x68`. When loaded, the engine blends
every frame against the layer underneath once, in place, turning it into
3-byte pixels; drawing then only copies.

Check: frame 0 of track 0 of `ATHR3AEV.CANM` equals the same rectangle of
`ATHR3A.CRGB` pixel for pixel.

A `.CANM` belongs to a layer (`load_canm layer, name`): layer 0 goes with
the background, 1 and 2 with the two character slots, and the track
rectangle is offset by the layer's position (`layer_pos`). `redraw`
(`0x40a9c0`) composes the scene from the flags at `0x4284b0`: `0x80` fill
colour, `1` CG, `2` background, then each `.CANM` of that layer, `0x100` /
`0x200` character slot 1 / 2. It draws over the back buffer without
clearing it: with no flag set, what is there stays. Every track with a kind other than 0 shows
frame 0. `canm_frame target, layer, kind, frame` draws one frame of the
layer's tracks of that kind (target 0 = the back buffer).

**Lip sync** (`0x402e60`, called every main-loop pass). While a voice plays
it runs every 125 ms: if the current 100 ms block of the voice is loud
(`0x418520`, see `.ADP4`), the frame is the next entry of the 16-byte
cycle at `0x421240`, `2 0 2 1 2 1 0 2 0 1 2 1 2 0 2 1`; otherwise 0. The
frame goes to every kind-1 track (of any layer) whose byte 9 equals the
current `voice_char` value (`0x4255d8`, `FUN_00411640`). When the voice
ends, those tracks go back to frame 0 and the cycle restarts. Replaying a
voice from the message log (`0x406572`) sets `voice_char` to 0, so no mouth
moves then.

### PCHR playback (`play_pchr`, update states `0xa500`–`0xa503`)

`play_pchr name, flags, x, y, repeat, sound` does nothing when `Config25`
(animations) is 0. Otherwise (`FUN_00408fb0`):

1. The scene without characters is composed (fill, CG, background); the
   `.ADP4` (`@` = none) starts at the flagged-voice volume (`Config22`).
2. Each frame: the composed scene, then the `.PCHR` frame at x, y and the
   character slots; flag bit 0 puts the frame **after** the characters
   (else before). The next frame comes 125 ms later.
3. After the last frame the animation restarts from frame 0 until it has
   played `repeat` times (0 counts as 1).
   The sound plays on the voice's wave player (`0x428d30`), so it stops
   a playing voice, and a voice started later stops it; the message
   window closes first.
4. The engine then waits for the sound to end. Flag bit `0x80` keeps the
   last frame on screen as the new scene (all layer flags are cleared);
   otherwise the scene is redrawn (`redraw`).

Skipping does not shorten it.

### Shake (`shake dx, dy, count`, states `0xa600`–`0xa607`)

The whole 800 × 600 picture is blitted at an offset (`0x4292bc`,
`0x4292c0`, used by the `WM_PAINT` `BitBlt`): −dx, −dy; 0, 0; +dx, +dy;
0, 0, each held 125 ms, `count` times. While skipping, the waits are
instant. The message window closes first.

## Audio

### `.ADP4` ✅

Same file format and decoder as ADV2 `.adp4` (`Adp4_DecodeRuns`,
`0x417ce0`): the delta and state tables at `0x422080` / `0x423680` are
byte-identical to `PMAIL.EXE` `0x44cff8` / `0x44e5f8`; run flags, lengths
(`0x417cb0`), XOR key and the −32 767 clamp match. Playback differs:
`GCWave_Open` (`0x418130`) opens `waveOut` as **22 050 Hz, 16-bit mono**.
Voices and effects both live in `SOUND.DAT` (4 385 files); all decode.

The player also flags each 2 205-sample block as loud (|sample| > 64) for
lip-sync (`0x418060`).

### `.SMFD` ✅

MIDI music for `GCMidi` (`GCMidi_Play`, `0x4159f0`; `Cmd_PlaySmfd`,
`0x40ac10`). `GCMidi_FillBuffer` (`0x415ed0`) converts the file into
`MIDIEVENT` records for `midiStreamOut`; the `MOM_DONE` callback
`GCMidi_OnBufferDone` (`0x415e50`) calls it. Both are reached only through
the callback pointer, so Ghidra's auto-analysis misses them
(`re/ghidra/LppDefineCommands.java` defines them and names the rest of
`GCMidi`).

```text
u16 division                 480 in every file
event:
  delta    0nnnnnnn, or 1nnnnnnn nnnnnnnn (15 bits, big-endian)
  status   always present (no running status)
  80..BF   channel message, 2 data bytes
  C0..DF   channel message, 1 data byte
  E0..EF   channel message, 2 data bytes
  F0       no data; its delta is added to the next event (never used)
  F1       tempo (MEVT_TEMPO): 1 high byte, then a little-endian u16
  F2..FF   end of track (the files use FF); sector padding follows
```

The tempo byte order gives round values in every file (135, 90, 152 BPM
…); reading it big-endian, as this crate did before, gave 150.8, 90.6,
133.9.

#### Playback (`GCMidi`, object at `0x8c9d00`)

`GCMidi_Open` (`0x415850`) opens the `MIDI Mapper` stream
(`midiStreamOpen`, `CALLBACK_FUNCTION`). Fields used below: `+0x38` the
stream handle, `+0x40`/`+0x41` playing, `+0x42` paused, `+0x43` loop,
`+0x44` events left to read, `+0x45` GM reset pending, `+0x5c` read
pointer, `+0x60` first event, `+0x74` the two 0x2000-byte buffers, `+0x7c`
their `MIDIHDR`s (0x40 bytes each).

`GCMidi_Play(data, loop)` (`0x4159f0`, called from the script state
machine at `0x409511` after `GCMidi_SetVolume`, `0x415c90`):

1. Prepares both headers (`dwBufferLength` 0x2000), pauses the stream,
   sets `MIDIPROP_TIMEDIV` from the first `u16` and `MIDIPROP_TEMPO` to
   500 000 µs.
2. Points `+0x5c` and `+0x60` at the first event, stores `loop`, sets the
   playing and "events left" flags and requests a GM reset
   (`GCMidi_RequestGmReset`, `0x4157d0`).
3. Queues header 0 **empty** (`dwBytesRecorded` 0) with
   `GCMidi_QueueBuffer` (`0x416150`), applies the volume
   (`GCMidi_ApplyVolume`, `0x4157e0`) and restarts the stream.

The empty buffer comes back at once; from then on `GCMidi_OnBufferDone`
refills the header that came back and queues it again, under the critical
section at `+0x100`. Header 1 is prepared but never queued, so only one
buffer circulates. If the object is no longer playing, the callback
unprepares the header instead.

`GCMidi_FillBuffer(index)`:

* Each record is three `u32`s (`dwDeltaTime`, `dwStreamID` 0, `dwEvent`).
  Channel messages become `MEVT_SHORTMSG` (status, data 1, data 2 in the
  low bytes); `F1` becomes `MEVT_TEMPO` with the tempo
  `byte << 16 | u16`.
* A pending GM reset goes first: a 5-`u32` `MEVT_LONGMSG` of
  `F0 7E 7F 09 01 F7` with delta 0. It is sent once per `GCMidi_Play`,
  not when a loop restarts.
* Deltas add up until an event is written, so an `F0` passes its delta on;
  the sum is cleared after each written event.
* At `F2..FF`: with the loop flag (`play_music`'s second argument)
  reading goes back to `+0x60` and the summed delta (the end's, and any
  `F0` before it) is dropped; without it "events left" is cleared and the
  buffer is sent as it is.
* The buffer is sent once more than 0x7FB `u32`s are written (at most
  0x7FE, 8 184 of the 8 192 bytes).
* With no events left, each later fill writes one `MEVT_NOP` with delta
  0x46500 (288 000 ticks). The callback still queues it, so after a
  non-looping track ends the stream keeps cycling silent buffers and the
  object stays "playing" until `GCMidi_Stop`.
* Nothing checks the read pointer against the file size, and a looping
  file with no events before its end marker would spin forever in the
  filler. Every shipped file has events.

`GCMidi_Stop` (`0x415b60`; `Cmd_PlaySmfd`, `Cmd_StopMusic`) clears the
flags, sets the volume to 0, calls `midiStreamStop` and unprepares both
headers. `GCMidi_Pause` (`0x415bf0`) and `GCMidi_Resume` (`0x415c40`) wrap
`midiStreamPause`/`midiStreamRestart`; their only caller, `0x40c7f0`
(from `0x414810` with `Config05` and from `0x413260`), pauses the music
while it changes the screen mode.

Other details:

* `play_music` with the name that is already playing does nothing; with
  music turned off in the settings (`+0x2e` of the config block) it does
  nothing either.
* Volume and fades use `midiOutSetVolume`. `GCMidi_StartFade` (`0x415cf0`)
  fades out over 1 000, 2 000, 4 000, 500 or 250 ms for codes 0, 1, 2, −1,
  −2; `GCMidi_StepFade` (`0x415da0`) lowers the volume linearly and stops
  at 0.

`vntools lpp extract --convert` writes them as format-0 Standard MIDI
Files.

## Scripts (`.OBJ`) ✅ (bytecode, commands; command meanings partly 🔶)

Byte-coded programs with no header; execution starts at offset 0. This VM
is unrelated to ADV2's `u32` instruction set. Interpreter: `Vm_Step`
(`0x412160`, one instruction per call). Implementation: `src/script.rs`;
all 241 scripts (124 132 instructions, 11 651 texts) parse
(`tests/game_data.rs`), and `vntools lpp disasm` prints them.

Since members are sector-padded, the code is found by following control
flow from offset 0; what no path reaches is padding. One jump leaves the
code: `COM_COM1.OBJ` `jf 0x918` targets the first padding byte (an opcode
with no handler); it should never be taken.

### Start-up and script calls

`DEFINE.OBJ` runs first in its own frame (`0x408d00`…`0x408ea5`) until its
`end`; it defines the 67 global subroutines the other scripts call with
`gosub`. Then `TITLE.OBJ` (or `START.OBJ` on later loads,
`Script_LoadTitleOrStart` `0x409710`) runs in frame 0. Frames are `0xCC`
bytes at `0x427d38` (`+0` code, `+4` pc, `+8` subroutine depth, `+0x8C`
return stack). `goto_script` (`F0`) replaces the current frame's code,
`call_script` (`F1`) pushes a frame, and `end` (`00`) pops it
(`0x409960`; at depth 0 it is a fatal error).

### Encodings

* **Number** (`Vm_ReadNumber`, `0x4128b0`): `0nnnnnnn` = 0–127, else
  `1sLLvvvv` + `LL` bytes (big-endian), `s` = negative.
* **Value argument** (`Vm_ReadValue`, `0x412bc0`): tag `44` + number, or
  tag `04` + expression; another tag reads as 0 (never used).
* **File name** (`Vm_ReadName`, `0x4096d0`): number *n*, then *n* bytes
  XORed with `0x5A, 0x59, 0x58…`; the pack lookup adds the extension.
* **Text** (`Vm_ReadText`, `0x409680`): number *n*, then *n*/2 `u16`
  words XORed with `0x5A5A, 0x5A5B…`. Words (`Text_Layout`, `0x4069d0`;
  *p* = low byte − 0x80; markup names as written by `vntools`):

| Word | Markup | Meaning |
|---|---|---|
| `0000`–`00FF` | | single-byte character |
| `01xx` | `{font p}` | ✅ colour: the glyph is drawn in `FontColorNN` *p* (byte 7, from `+0x700`) |
| `02xx` | `{spacing p}` | ✅ character size, the GDI font height (`+0x6f4`): 0 → 28 px; 1…50 → 28·(50+p)/50; > 50 → 28·p/25; −50…−1 → 28·(100+p)/100; < −50 → 700/−p |
| `03xx` | `{offset p}` | ✅ typing speed of the following glyphs (`+0xc`, from `+0x6fc`): delay per glyph = base · 100 / (100 − 9*p*) for *p* < 0, base · (100 + 9*p*) / 100 for *p* > 0 |
| `04xx` | `{pause p}` | ✅ writes *|p|* × 100 into the previous glyph's `+0xc`. *p* > 0 also sets bit 7 of its byte 15: a pause of *p* × 100 ms after it. *p* < 0 only changes that glyph's speed value (as `03xx` would) |
| `05xx` | `{effect p}` | ✅ font slot (`+0x704`): `MAINSYS.INI` `FontNameNN`, `FontSizeNN` (a weight) and `FontColorNN` |
| `06xx`–`10xx` | `{name p}` | ✅ insert name *p* (up to 16 characters; table `0x8c7bf0`, 16 `u16` per name); `{name 1}` is the hero |
| `11xx` *w* | `{namechar p w}` | ✅ character *w* of name *p* (nothing if it is 0) |
| `1200`+ | | Shift-JIS character, lead byte high |

  Each character becomes a 16-byte glyph record (`0x406740`): advance
  width (byte 4, from `0x416480`), size (byte 5), byte 7 (`01xx`), the
  character (`+8`), signed size (`+0xa`), `03xx` (`+0xc`), font slot
  (`+0xe`), flags (byte 15: bit 0 = last glyph, bit 1 = line end, bit 7 =
  pause). The font is recreated when the size or slot changes.

  The message window is a state machine, `MsgWin_Update` (`0x404a10`,
  state at `+8`):

  * State 0 (page start) stores the page's voice record: the `voice`
    name, its flag, and the current `voice_char` value. The voice is
    loaded and played when the flag is set, or when the `voice_char`
    value *k* is 2–9 and `Config(54+k)` (`Config56`–`Config63`) is on.
    Volume: `Config22` for flagged voices, `Config21` otherwise (× 0x101
    for `waveOutSetVolume`). So the `voice` flag means "always play" (the
    10 uses are sound effects such as `SE904`), and `voice_char` 0–1
    (narration, the hero) is never voiced without it.
  * State `0x5a` draws the speaker name: font slot 8, size 28, from
    x = 48, in `FontColor08`.
  * State 200 draws one glyph at (`+0`, `+2` + line y) in the colour of
    its byte 7, then waits the glyph's delay (`+0x750` base, scaled by
    `+0xc` as above) before the next one. Skipping (`0x4255cf`, `0x4255d1`
    with the read flag, a click) draws without waiting.
  * A glyph with bit 1 (line end) moves down by its line height + 4; if
    the next line would pass y = 128 the page is full: state 300 waits for
    a click (wait icon frame 3, or 7 in auto mode), then clears the area
    and continues.
  * Bit 0 (last glyph) leads to state 1000/`0x3e9`: the page-end wait,
    with the icon animated over frames 4, 3, 2, 1, 3 of `MESICON.ICON`
    (table `0x42134c`, 100 ms each; +4 in auto mode). Auto mode (`+0x747`)
    moves on after `+0x74c` ms (half of it for a full page), and with
    `Config03` only once the voice has ended. The wheel down moves on one
    page per notch; the wheel up opens the message log.
  * A glyph with bit 7 (`{pause p}`) waits its `+0xc` ms (state 900), or
    for a click when that is 0 (no script does it); a click, skipping or
    auto mode end the pause.
  * Leaving a page (state `0x3eb`) stops its voice, so a click cuts the
    voice short. A page without a voice leaves the previous one playing.

  `Msg_ShowPage` (`0x408000`) starts each page at size 28 and speed 0
  (the colour `+0x700` and the font slot `+0x704` carry over from the
  previous page: `DEFINE.OBJ` subroutine 4 sets both for each speaker,
  e.g. `{effect 11}{font 11}` for るり香, and `speaker` sets slot 8), lays
  out at most 0x200 glyphs and breaks lines at 656 px (advance = width + 1
  per glyph), moving up to three glyphs to the next line for kinsoku
  (`0x406820` checks characters that cannot start a line, `0x406930` those
  that cannot end one). A line is as tall as its largest glyph + 4 px.

### Expressions (`Vm_EvalExpr`, `0x412550`)

Postfix bytes ending with `00`: `40`–`43`, `08`, `09` + number push a
variable; `44` + number pushes a constant; operators `20 +`, `21 -`,
`22 *`, `23 /`, `24 &`, `25 |`, `26 ^`, `27 ||`, `28 &&`, `30 <`, `31 >`,
`32 <=`, `33 >=`, `34 ==`, `35 !=` (comparisons give −1 or 0). Other bytes
are skipped. The result is also written to `w0`.

### Variables (`Vars_Init`, `0x412be0`)

| Code | Prefix | Kind | Count | Saved |
|---|---|---|---|---|
| `40` | `f` | bit | 4 096 | yes |
| `41` | `c` | `i8` | 512 (shared with `b`) | yes |
| `42` | `b` | `u8` | 512 | yes |
| `43` | `w` | `i16`, clamped on store | 256 | yes |
| `08` | `t` | `u8` | 8 | no |
| `09` | `u` | `u16` | 64 | no |

`w0` holds the last expression result and `w1` the chosen option after
`choice_run`; `w2`–`w15` read engine values (`w2` from `0x4194ad`, others
−1). The first bytes of `b` hold the current script name (`0x40afe0`).

Variables with a known role in the scripts (usage; the map's are
described under Map):

| Variable | Role |
|---|---|
| `b0`–`b15`, `b16`–`b19` | script name and resume pc (see Save files) |
| `b21` / `c21` | playthroughs finished, kept by the automatic save (see Save files) |
| `w16`, `w17` | arguments of `DEFINE.OBJ`'s subroutines (`w16` = speaker for sub 4, CG for sub 12) |
| `w128` | half hours since the start of the day (map clock) |
| `w130`, `w132` | stamina, and its value when the map last showed it |
| `w131` | 🔶 day of the week, 1 on the first day (Saturday 11/27) |
| `f90`–`f96` | title and heart menu entries |
| `f199` | Yukari's phone number is known (the heart menu can call her) |
| `f470`–`f489`, `f554`, `f561`–`f565`, `f10` | the flags `EPI1`, `EPI2` and `ENDING` pick their blocks by |
| `f4000` | the game was finished once (unlocks the extras) |
| `f4007`, `f4008`, `f4009` | さつき, キリシマ and メルチナ appear in the settings dialog's lists (set by `SATUKI2.OBJ` and `TAITYOU1.OBJ`; `f4009` by no script) |

### Instructions (`< 0x80`)

| Op | Operands | Meaning |
|---|---|---|
| `00` | | `end`: return to the calling script |
| `01` | *n* | jump to op + 1 + *n* |
| `02` / `03` | *n*, expr | jump if non-zero / zero |
| `04` | expr | evaluate |
| `0A` | | return from a subroutine |
| `12`–`15` | *v* | store `w0` into `f`/`c`/`b`/`w` *v* |
| `52` | id, byte, *n* | define subroutine *id* at the next instruction; skip to op + 3 + *n*. The byte (always 1) is skipped |
| `53` | id | call subroutine *id* (global table `0x8c670c`) |
| `54` | kind, start, count | clear variables |
| `60`–`63` / `64`–`67` | *v* | set `f`/`c`/`b`/`w` *v* to 0 / 1 |

Other opcodes below `0x80` are ignored by the engine (none appear).

### Commands (`≥ 0x80`)

Registered by `Game_RegisterCommands` (`0x408850`) into `0x8c690c`. `i` is a
value, `n` a file name, `t` a text. Meanings come from the handlers;
"(usage)" marks what was confirmed only from how the scripts use them.

<details>
<summary><b>Commands (<code>≥ 0x80</code>)</b>: the whole table, 42 rows</summary>

| Op | Name | Args | Handler | Notes |
|---|---|---|---|---|
| `80` | text | t | `0x4099b0` | append to the page buffer |
| `81` | show_text | | `0x4099e0` | open the window if needed, lay out and show the page (`0x408000`) |
| `82` / `83` | window_on / window_off | | `0x409a50` / `0x409a90` | |
| `84` | speaker | t | `0x409aa0` | name plate (`0x4082a0`, 32 chars max); `" "` clears it |
| `85` | choice_clear | | `0x409b20` | window off, free the option list (`0x408340`) |
| `86` | choice_add | i i t | `0x409b40` | value, enabled, label (`0x408380`) |
| `87` | choice_run | i | `0x409b90` | initial value; the chosen value lands in `w1` (`MsgWin_Update` state `0x2788`) |
| `88` | read_flag | i | `0x409bb0` | the page was read before; enables skipping (`0x408750`) |
| `89` | voice | n i | `0x409ad0` | `.ADP4` voice for the next page; flag 1 = play even when the character's voice is off (`Msg_SetVoice` `0x4082f0`) |
| `A0` | transition | i i | `0x409bd0` | effect, speed: show the staged scene with an effect (see Transitions) |
| `A1` | load_cg | n | `0x409fb0` | `.CRGB` |
| `A2` | load_bg | n | `0x40a2c0` | `.BGD` |
| `A3` | load_char | i n | `0x40a410` | slot, `.CHAR` (`@` clears) |
| `A4` | fill | i | `0x40a590` | fill the screen with a `0xRRGGBB` colour |
| `A5` | play_pchr | n i i i i n | `0x40a5d0` | name, flags, x, y, repeat, `.ADP4` (`@` = none); closes the message window and stops the voice (see PCHR playback) |
| `A6` | shake | i i i | `0x40a800` | dx, dy, count (see Shake) |
| `A7` | load_cg_variant | n i i | `0x40a100` | adds `_H`/`_P`/`_HP` |
| `A8` | load_canm | i n | `0x40a840` | layer, `.CANM` |
| `A9` | redraw | | `0x40a9c0` | compose the layers |
| `AA` | canm_frame | i i i i | `0x40ab60` | target (0 = back buffer), layer, track kind, frame |
| `AB` | layer_pos | i i i | `0x40abe0` | layer, x, y |
| `C0` | play_music | n i | `0x40ac10` | `.SMFD`, loop |
| `C1` | stop_music | | `0x40ad70` | |
| `C2` | fade_music | i | `0x40ad90` | 0–4 → 1, 0.5, 2, 0.25, 4 s |
| `C4` | play_voice | n i | `0x40ae10` | `.ADP4` now, at the `Config22` volume; the playing voice stops first, and nothing plays while skipping (the second value is read and ignored) |
| `C5` | stop_voice | | `0x40af80` | |
| `C6` | wait_voice | i | `0x40afb0` | wait for the sound to end, skipping, or a click unless bit 0 is set; then the voice stops (states `0xc600`–`0xc602`) |
| `C7` | voice_char | i | `0x40afd0` | the speaking character for the next pages' voices: 2–9 are switched by `Config56`–`63`, 0–1 are never voiced (see the message window) |
| `F0` | goto_script | n | `0x40afe0` | |
| `F1` | call_script | n | `0x40b0e0` | |
| `F2` | wait | i i | `0x40b1f0` | milliseconds, flags (bit 0: no click skip, bit 7: until click) |
| `F3` | name_dialog | | `0x40b230` | dialog `0x71`: the four `[NameData]` names |
| `F4` | map | | `0x40b280` | map screen (`PACKMAP.PRGB`); choice in `w1` |
| `F5` | checkpoint | | `0x40b290` | stores the pc (from the script start) in `b16`–`b19`, then copies the variables to the snapshot that saves write |
| `F6` | allow_save | i | `0x40b2d0` | enables the save/load menu entries (dialogs `0x73`/`0x74`) |
| `F7` | has_saves | | `0x40b2f0` | `w1` = −1 if a save slot is in use |
| `F8` | load_dialog | | `0x40b320` | dialog `0x73` |
| `F9` | to_title | i | `0x40b370` | back to the title; 0 first writes the automatic save (slot 99), which keeps the global flags |
| `FA` | heart_menu | i | `0x40b3d0` | heroine screen (`PACKHART.PRGB`, flags `f90`–`f94`) |
| `FB` | cg_mode | i | `0x40b3f0` | CG gallery (`0x4023a0`) |
| `FC` | title_menu | i | `0x40b410` | `TITLEPACK.PRGB` |
| `FD` | staff_roll | i | `0x40b430` | staff roll page *n* (`SROLL.OBJ`) |

</details>

Loading a save (`0x4097b0`) reads the script name from `b0`–`b15` and the
pc from bytes 16–19 of `b`, and refuses it unless the byte before that pc
is `F5`: games always resume right after a `checkpoint`.

### Transitions ✅

`transition effect, speed` (`Cmd_Transition`, `0x409bd0`) shows the scene
staged by the drawing commands. It turns *effect* into an internal code,
and `0x40b860` (one step per frame) runs it on three 800×600 24-bit
buffers: the shown picture (`0x42a0b8`), the new scene (`0x766dd8`) and
the output (`0x6074d0`).

| `effect` | Code | Uses |
|---|---|---|
| 0 | none | instant |
| 1 | 0 | 8 |
| 2, 4/5, 8/9, 16/17, 20/21, 24/25, 28/29 | 4 (even), 5 (odd) | `SIMA200`, `SURI200`, `SURI200R`, `HART200`, `TAKO200`, `STAR200`, `MARU200` `.ALPF` (`SIMA` only even) |
| 7 | 100 | `SURI800.ALPM` |
| 0x40 / 0x41 / 0x42 / 0x43 | 0xC9 / 200 / 0xCB / 0xCA | 3 / 5 / 0 / 0 |

Other values do nothing. The scripts use 0, 1, 0x40, 0x41, 20 and one
computed value.

*speed*: 0, 1, 2, 3, 4 → 0, 1, −1, 2, −2, plus 3 − `Config04`, clamped to
−2…2 (`0x40c1b0`). The base duration is then 1 000 ms for 0, 500 for 1,
250 for 2, 2 000 for −1 and 4 000 for −2. With `Config04` = 0 or *effect*
0 the scene appears at once (0x41 and 0x43 then fill it with black and
white). With `Config17` = 0 the mask effects become code 99 and
0x40–0x43 become 0xD3/0xD2/0xD5/0xD4.

Codes, with *t* the time since the start and *D* the base duration:

* **0** (`0x410430`): crossfade, new weight *L*/128 with *L* = 128·*t*/*D*.
* **4** (`0x4105c0`): mask wipe. Each `.ALPF` byte *m* (200×150) covers a
  4×4 block; new weight = clamp(*m* + *L*, 0, 128)/128 with
  *L* = 384·*t*/*D* − 256, which reaches 128 at *t* = *D*.
* **5** (`0x4108b0`): the same with a harder edge: clamp(2(*m* + *L*), 0,
  128)/128, *L* = 320·*t*/*D* − 256, up to 64.
* **100** (`0x4103c0`): `.ALPM` (800×600) threshold: a pixel switches to the
  new scene once *m* ≥ 128 − *L*, *L* = 128·*t*/*D*.
* **200 / 0xC9 / 0xCA / 0xCB** (`0x410ed0`): the new scene minus (black)
  or plus (white) a value *v* on every channel, saturating: 200 fades out
  to black (*v* = 0…255 subtracted), 0xC9 fades in from black (255…0
  subtracted), 0xCA fades out to white, 0xCB fades in from white;
  *v* = 255·*t*/*D*. 200 and 0xCA then leave the scene black or white.
* **99** (`0x410260`): 16 steps of an ordered 4×4 dither (the order of
  the cells is the table at the top of the function), one step every 63,
  126 or 251 ms (speeds 0/2, ±1, −2).
* **0xD2–0xD5** (`0x410340`): four steps at the same pace, to or from
  black or white.

Blending weights come from the table built by `0x4100e0`: 0x400 entries
of (old 256, new 0), 129 of (256 − 2*i*, 2*i*), 0x400 of (0, 256); the
result is (old · w_old + new · w_new) >> 8 per channel (MMX).

### Translatable text and speakers

Texts are the `t` arguments of `text` (`80`), `speaker` (`84`) and
`choice_add` (`86`); 11 605 of them have characters (the rest are only
control codes, like the `{effect 10}{font 10}` that sets each
character's voice style). The speaker is chosen indirectly: a line is
preceded by `eval <n>`, `store w16`, `gosub 4`, and `DEFINE.OBJ`'s
subroutine 4 is a chain of `jf <next>, w16 <n> ==` blocks, each running
`speaker "【name】"`, a style `text` and `voice_char <k>`. `w16` = 1 is
narration (`speaker " "`), 10 the hero (`【{name 1}】`). Implementation:
`src/text.rs` (`Speakers`, `analyze`), used by `vntools lpp text`.

## Screens

The screen commands (`F4`, `FA`–`FD`) hand control to an engine object
until the player picks something; the result lands in `w1` (and `w16`).
They draw `.PRGB` frames from a pack file over the staged scene, show it
with a fade, and leave the last picture as the scene when they close.

**Fade in.** Screens use `0x40c1b0` (effect, speed): effect `0xFFFF`
(instant) when `Config04` = 0, else 99 (dither) when `Config17` = 0, else
0 (crossfade). The speed is clamped to ±2 like `transition`'s.

**Input** (`0x402d20`, polled each frame; the flags live at `0x4255c8`):

| Flag | Keys | Mouse | Use |
|---|---|---|---|
| confirm | Space, Enter | left button | `+0x27` = key or button |
| cancel | Esc, Applications | right button | `+0x28` |
| skip | Shift, Ctrl | middle button | `+0x29` |
| arrows | ←, ↑, →, ↓ | | |

The wheel (`WM_MOUSEWHEEL`, `0x42a0a4`) adds −10 per notch up and +10 per
notch down; menus move one item per 10 (20 at a time when 20 or more are
queued). The pointer only selects when it has moved more than 4 pixels.
Keys and the wheel move the pointer onto the new item (`SetCursorPos`, item
corner + 8). When a menu closes (`0x404480`, `0x402510`, no fade) the
screen with it is copied to the back buffer as well, so it stays under
whatever the scripts draw next.

### Title menu (`title_menu mode`, `FC`, `TitleMenu_Open` `0x402990`)

`TITLEPACK.PRGB`; update `0x4010f0`, states `10000`–`0x2a94`. Each item
has three frames: selected, normal, disabled. An item is enabled by an `f`
flag, and disabled items are skipped by the keys and the wheel.

| Mode | Item | Flag | Position | Frames | Hit box (x, y) |
|---|---|---|---|---|---|
| 0 | start | `f90` | 287, 353 | 0 1 2 | 287–505, 353–392 |
| 0 | load | `f91` | 287, 398 | 3 4 5 | 287–505, 398–437 |
| 0 | extras | `f92` | 287, 444 | 6 7 8 | 287–505, 444–483 |
| 1 | CG mode | `f93` | 260, 341 | 9 10 11 | 260–486, 341–379 |
| 1 | music mode | `f94` | 260, 388 | 12 13 14 | 260–486, 388–426 |
| 1 | H mode | `f95` | 260, 433 | 15 16 17 | 260–486, 433–471 |
| 1 | back | `f96` | 260, 478 | 18 19 20 | 260–486, 478–516 |

The first selection is `w1`. Up/down (and the wheel) wrap; confirm with the
pointer on the selection, or with Space/Enter, sets `w1` to the item and
closes once the button is released. There is no cancel. `START.OBJ` sets
the flags: `f90` always, `f91` from `has_saves`, `f92`–`f96` from
`f4000` (set by `ENDING.OBJ`: the game was finished once). The fade-in
speed is 5 − `Config04`.

### CG gallery (`cg_mode n`, `FB`, `0x4023a0`)

`PACKCGMD.PRGB` and `CGMODE01`–`04.P256` (one per page; the code names a
`CGMODE05` that the 4-page table never reaches). Same object and update as
the title menu, states 0–1000 and `0x5dc`–`0x5e6`.

Each page has 20 thumbnails, 5 × 4, at (24 + 150 × column, 26 + 112 × row),
150 × 112, drawn in colour when selected and in grey otherwise. The table
at `0x421090` gives per page and slot a heroine (`i16`, −1 = empty slot)
and a first flag: the CG is unlocked when any of the 10 flags from it is
set (`f1530`–`f1539` for the first). The `.P256` record is

* 80 ("now printing") when locked;
* slot × 4 for an empty slot;
* otherwise slot × 4 + (1 if the heroine's hair option `Config(46 + heroine)` is
  on) + (2 if `Config32` is on).

Below the grid, `PACKCGMD` frames (normal, selected): 0x14 previous page
(32, 487; frames 0/1), 0x15 slideshow (186, 487; 2/3), 0x17 back (513,
486; 4/5), 0x18 next page (653, 486; 6/7), and the page number (316, 487;
frame 8 + page). Hit boxes: thumbnails x 24–773, y 26–473; buttons y
487–587 (0x17 and 0x18 from 486), x 32–154, 186–270, 513–629, 653–777.
Arrows move in a 5 × 5 grid whose last row is the buttons.

* `cg_mode 0` opens page 0 (fade-in speed 3 − `Config04`). Confirming an
  unlocked thumbnail sets `w1` = page × 20 + slot and closes; previous /
  next page wrap over pages 0–3 and fade the new page in; back sets
  `w1` = −1. The slideshow button sets `w1` = 0 and starts the slideshow.
* `CGMODE.OBJ` shows CG `w1` (each of its variants in turn), then runs
  `cg_mode 1`: wait for confirm and set `w16` = 0 (show the next variant).
  In the slideshow it waits 4 s instead, or a click sets `w16` = −1 and
  ends the slideshow.
* `cg_mode 128` returns to the gallery on the same page; in the slideshow
  it sets `w1` to the next CG instead (up to 80) and closes at once.

### Map (`map`, `F4`, `Map_Open` `0x404230`)

`PACKMAP.PRGB` over the staged `MAPBG_0n` background; update `0x402ff0`,
states 0–400. The scripts set `w16` to the current place first; the choice
lands in `w1`.

Status, drawn once when the map opens:

| What | Variable | Frame | Position |
|---|---|---|---|
| day | `w128` | 10 + `w128` / 2 | 612, 497 |
| half of the day | `w128` | 34 + (`w128` & 1) | 691, 497 |
| 🔶 day of the week | `w131` | 36 + `w131` | 510, 498 |
| stamina gauge | `w130` | *n* − 1, *n* = clamp((`w130` + 5) × 10 / 100, 1, 10) | 60, 483 |

The gauge first shows the previous value (`w132`), then blinks between old
and new four times, 125 ms per frame, and ends on the new one; `w132` takes
the new value. If the new gauge is below 3 the map closes at once with `w1`
= −1 (the scripts then end the day).

Places (positions from `0x4212a8` / `0x4212d4`; hit box 113 × 67):

| `w1` | Position | Frames | Up / down / left / right |
|---|---|---|---|
| 0 | 573, 88 | 50 | 0 / 1 / 10 / 0 |
| 1 | 573, 182 | 48 | 0 / 1 / 10 / 1 |
| 10 | 424, 135 | 52 | 10 / 10 / 20 / 0 |
| 20 | 273, 88 | 66 | 20 / 22 / 21 / 10 |
| 21 | 106, 88 | 54 | 21 / 25 / 21 / 20 |
| 22 | 273, 182 | 58 | 20 / 23 / 25 / 10 |
| 23 | 273, 275 | 56 | 22 / 26 / 24 / 10 |
| 24 | 106, 275 | 46, or 64 when `f126` | 25 / 30 / 24 / 23 |
| 25 | 106, 182 | 62 | 21 / 24 / 25 / 22 |
| 26 | 273, 368 | 60 | 23 / 26 / 30 / 10 |
| 30 | 71, 391 | 68 | 24 / 30 / 30 / 26 |

A place's frame is the listed one, + 24 once its flag `f<w1>` is set
(visited; not for 30), + 1 when selected. The selected place's picture is
drawn at (505, 289): frame `0x5c`, `0x60`, `0x7d`, `0x74` (20, one
frame), `0x75`, `0x79`, `0x68`, `0x6c`, `0x70`, `0x64` for the places in
table order, plus the time of day (`w128` < 22 → 0, < 32 → 1, ≤ 35 → 2,
else 3); place 30 uses `0x85` when `f199` is set, else `0x81` + time. The
wheel cycles 0, 1, 10, 20, 22, 23, 26, 21, 25, 24, 30. Confirm sets `w1`
to the place; there is no cancel. The fade-in is code 0xC9 (from black;
0xD3 when `Config17` = 0) at speed 3 − `Config04`.

### Heart menu (`heart_menu mode`, `FA`, `HeartMenu_Open` `0x404580`)

`PACKHART.PRGB`; same update as the map, states 10000–13000. Mode 0 builds
the list: each heroine 0–4 whose flag `f90`–`f94` is set, with her level
`w16`–`w20`, then a back entry. Rows start at y = 48, 128, 208, 288, 368
(five heroines), 65, 161, 257, 353 (four) or 92, 212, 332 (fewer):

* heroine *k*: frame 11 + 2*k* (+ 1 selected) at (335, y), and her level
  as a frame number at (399, y + 30); hit box x 335–467, y to y + 61;
* back: frame 21 (+ 1 selected) at (246, y) on the row after the last
  heroine (the last row when they fill them: 332 for three, but 212 for
  one heroine and 332 for two), hit box x 246–306.

Up/down move through the heroines and wrap, left jumps to back, right back
to the last heroine; the wheel cycles through all. Confirm sets `w1` to
the heroine number, or −1 for back. Mode 0 fades in like the map and
starts on the first heroine; mode 1 reopens the same list, levels and
selection (the heroine last picked) without fading; mode 4 draws that list
into the back buffer and clears the layer flags (`0x4284b0` = 0), so the
`redraw` that `HEART_C.OBJ` runs next keeps it, and returns.

### Staff roll (`staff_roll page`, `FD`, `StaffRoll_Page` `0x4029f0`)

`SROLL.OBJ` stages each ending picture (`EDEnn` or `EDSnn`, `_P` with
`u32`) and calls `staff_roll` 0–15. Page *n* waits until *n* × 13.3 s after
page 0 started (`0x33f4` ms), then fades the picture in (code 99 when
`Config17` = 0, else crossfade; speed −1). A click skips: from then on
every page fades at speed 2 without waiting.

### Message window look

The window object at `0x8c7b50` (`0x416c60`; `+0` shown, `+4` style)
draws no picture: while it is shown, the screen is the work buffer with
its bottom rows darkened into `0x8ec508` (`0x416f50`). By style
(`0x414810`):

| Style | `Config17` | `Config18` | Rows | Function |
|---|---|---|---|---|
| 0 | 0 | 1 | y 464–599 at a quarter | `0x416d30` |
| 1 | 0 | 0 | y 464–599 at a half | `0x416d70` |
| 2 | 1 | 1 | y 480–599 at a quarter; y 448–479 fade | `0x416db0` |
| 3 | 1 | 0 | y 480–599 at a half; y 448–479 fade | `0x416e80` |

In the fade, row *i* above the band (y = 479 − *i*, *i* = 0–31) keeps
*f* / 128 of the scene, *f* = 32 + 96 (*i* + 1) / 33 for style 2 and 64 +
64 (*i* + 1) / 33 for style 3 (tables `0x8ec408` and `0x945608`).

Text is drawn into the bottom 128 rows (y 472–599, `0x4172d0` with height
0x80): the speaker's name from x = 48 on the first line, the page's lines
from x = 96. `Msg_ShowPage` justifies a line that wraps to 656 px (the
space left is shared among its glyphs); other lines advance width + 1.

The wait mark is a 32 × 32 frame of `MESICON.ICON` at (756, 564), composed
over the window (`0x4072c0`; frames pink, auto mode blue).
`0x4073c0` takes an index 0–8: 0 is the window without the mark, *n* is
frame *n* − 1. A page shows 0 while it is typed.

### Choices (`choice_clear`, `choice_add value, seen, text`, `choice_run initial`)

`Msg_AddChoice` (`0x408380`) lays out each text on one line; `seen` is
an expression, in practice a flag set the last time that option was taken.
`choice_run` (`0x408430`) centres a box: width = (widest text
+ 39) rounded down to 8, x = (800 − width) / 2, top y = (15 − *n*) × 20,
one 40-pixel row per option, text at row offset 4 and centred on its own
width. The selection starts on the option whose value equals `initial`
(else the first).

Each row is pre-drawn twice over the scene without the window:

* selected: the background darkened to a quarter plus a tint, blue
  (+0x80) for new options and green (+0x60) for seen ones, with text in
  colour 7 (new) or 5 (seen) of the `01xx` table;
* not selected: the background darkened to a quarter, text at half
  brightness.

Each 40-row band, counting rows *j* from its bottom (the picture is
bottom-up), keeps rows 0 and 39. Without `Config17` it darkens rows 1, 3,
5, 7, 9–31, 32, 34, 36 and 38 (`0x406f70` selected, `0x406d00` not);
with it, rows 9–30 are darkened and rows 1–8 and 38–31 fade, step *k* =
0–7 from the outside: the scene × (122 − 12*k*) / 128, plus 16*k* blue
(new) or 12*k* green (seen) when selected (tables at window `+0x2618`,
`+0x2658`, `+0x2668`, built in `0x4047e0`). The tint is added to the
darkened pixel without saturation. The text is centred on its own width
at row offset 4.
`Config20` moves the pointer onto the selection (right edge − 8, row
+ 32). The pointer, up/down and the wheel move the selection (wrapping);
a click on it or Space/Enter picks it: `w1` = its value, the window is
redrawn without the box. Here the wheel moves the selection; only the
menu's log item opens the message log.

### Message log (`MsgWin_Update` states 20000–0x4ee9)

The window keeps the last 64 pages in a ring (`+0x334` newest). Waiting
at a page, the wheel up opens the log (the wheel down skips to the next
page). The log (`0x407860`) draws over the scene without the window,
darkened to a half (a quarter with `Config18`; black when `Config24` is
0): the chosen page vertically centred, the pages before it above and
those after below, 16 px apart, laid out as in the window (name at x =
48, text at x = 96) and at half brightness except the chosen one. Four
32 × 32 `MESICON2.ICON` buttons sit at x 768: y 0 back 3 pages, 32 back
1, 536 forward 1, 568 forward 3 (frames 4–7, highlighted 0–3); moving
stops at the oldest and newest page.
Up/down move one page, left/right three, the wheel one per notch. Confirm
replays the page's voice when it has one whose character voice is on.
Cancel (right button, Esc) closes the log.

### Right-click menu and dialogs

Cancel at a page opens the Win32 popup menu 101 (`0x40c8e0`; items
greyed out as the state requires): ゲームに戻る (back to the game),
記録の読み込み Alt+L (load, dialog 115), 記録の保存 Alt+S (save, dialog
116), 環境設定 (settings, dialog 103 with tabs 111, 112 and the
per-character tab 108), 未読部分まで送る Alt+N (skip to unread text),
自動送り Alt+A (auto mode), メッセージを読み直す Alt+B (message log),
グラフィックのみ表示 Alt+G (hide the window), タイトルに戻る (to the
title), ゲームの終了 (quit). `name_dialog` is dialog 113 (family and given
name and their readings, full-width, up to 6 characters); `load_dialog`
is dialog 115. Dialog 125 is a flag debugger left in the build.

## Save files (`SAVEDATA\SAVEDATAnn.DAT`)

Written by `0x414f20`, read by `Save_ReadSlot` (`0x4150d0`); slot −1 is
file 99, the automatic save.

```text
+0x00  char[30]  "このFILEはSAVEデーターです。" + 2 NULs (Shift-JIS, 0x421eb8; not checked)
+0x1E  u16       sum of the block's bytes, kept to 16 bits
+0x20  u8[1536]  the variable snapshot (the last `checkpoint`)
```

The reader reads these three parts without checking the file size or the
text; bytes past 1 568 are not read.

The block is the saved variables in order: `f` bits (0x000–0x1FF, `fN`
is bit `N & 7`, lowest first, of byte `N >> 3`: mask table `0x421a48`),
`b` / `c` bytes (0x200–0x3FF), `w` words (0x400–0x5FF, little-endian
`i16`). The current script name is in `b0`–`b15` and the pc to resume at
in `b16`–`b19`, both set before the snapshot: `goto_script` (`0x40afe0`)
stores the name with `.OBJ` (`0x4214d4`) appended, NUL-padded to 16
bytes; `checkpoint` (`0x40b290`) stores the pc as a little-endian `u32`
and copies the variables to the snapshot. A slot never written is all
zeros after the header (the install ships 21 such files, sum 0). Check: `SAVEDATA99.DAT` as
shipped (1 568 bytes) holds `ENDING.OBJ`, and its sum matches.

The slot's label in `MAINSYS.INI` (`SaveTimeNN`) is
`%04d年%02d月%02d日%02d時%02d分%02d秒%05d:%02d`: date and time, then the
XOR of the block's bytes mod 60 posing as the seconds, the byte sum, and
`b20`, the chapter. `Save_CheckLabels` (`0x414a40`) reads every label back from
fixed byte offsets of its Shift-JIS text, without checking for digits
(`value = Σ (byte − '0') · 10^k`): year +0x00, month +0x06, day +0x0A,
hour +0x0E, minute +0x12, the XOR value +0x16, the sum +0x1A (5 digits),
`b20` +0x20. `Save_ReadSlot` then needs the header sum and the computed
sum to equal the label's sum, and the XOR mod 60 to equal its value;
if not, `0x414a40` clears a slot's label (byte 0 of `SaveTimeNN`'s buffer)
and the slot shows as empty; for file 99 it clears byte 0 of
`SaveTime99`'s buffer (`0x8c8bb8`, read by `0x413a30`). An empty label never matches (its sum reads as
−533 328). `SaveTextNN` and `SaveName0NN`–`3NN` hold the text and the four
`[NameData]` names when saved.

**Save dialog.** For each slot that loads, `0x414a40` also builds the
line the dialog lists (`0x8c8bf8`, 64 bytes per slot; format `0x421dfc`):
`%4d年%2d月%2d日%2d時%2d分【%s %s】「%s」`, the time with space-padded
fields, `SaveName0NN` and `SaveName1NN` (family and given name), and the
chapter named by `b20` (pointer table built in place, strings `0x421e7c`
down to `0x421e28`; the index is not checked):

| `b20` | 0 | 1 | 2–9 | 10 |
|---|---|---|---|---|
| Shown | プロローグ | 初日 | 二日目 … 九日目 | エピローグ |
| Set by | `PRO.OBJ` | `FIRST1.OBJ` | `FIRSTn.OBJ`, `FASAn.OBJ` (*n* = 2–7) | `EPI1.OBJ` |

八日目 and 九日目 are never set. A slot that does not load lists
`----未使用----` (`0x421dec`). The dialog's code (`0x40fbcf`, not a
function in the listing) adds the 20 lines to list box `0x44d`, selects
the slot used last (`0x42a0ac`) and shows its `SaveTextNN` in `0x44e`;
the automatic save is not listed.

**Global flags.** Bytes 0x80–0x1FF of the block (`f1024`–`f4095`: CG
unlocks, `f4000` "finished", …) are kept across saves: every slot read
ORs them into a global copy, and every load ORs that copy back.

**Playthroughs finished.** Byte 0x215 (`b21`, also read as `c21`) counts
the games finished: `ENDING.OBJ` ends with `jf …, c21 100 <`,
`c21 += 1`, `set f4000, 1`, `to_title 0`, so the count (up to 100) lands
in the automatic save. Reading file 99 takes its byte 0x215, and reading
any file puts it back into the variables (`0x4150d0`); the engine reads
every file at start-up, so a new game has it too. キリシマ's events need
it: `MOVE_C4.OBJ` and `P10_4.OBJ` test `w128 24 >= w128 31 <= && b21 1
>= && f462 0 ==`. A reimplementation must keep it with the global flags,
or her events never come up on a fresh install (VNRevival keeps both in
`global.json`).

## Still to reverse

Nothing: every member and setting above is confirmed in the executable
except where marked 🔶.
