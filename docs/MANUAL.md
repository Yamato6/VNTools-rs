# VNTools-rs user manual

VNTools-rs opens the data of visual novels from **your own copy** of a
game: it shows the pictures, plays the sound, extracts everything to common
formats, puts edited files back and helps to translate the text.

* [Installing](#installing)
* [The window or the command line](#the-window-or-the-command-line)
* [Looking around](#looking-around)
* [Extracting](#extracting)
* [Putting edited files back](#putting-edited-files-back)
* [Translating a game](#translating-a-game)
* [Characters that the game lacks](#characters-that-the-game-lacks)
* [Engine by engine](#engine-by-engine)
* [Movies](#movies)
* [Keys of the window](#keys-of-the-window)
* [Where files are kept](#where-files-are-kept)
* [Problems](#problems)

> [!IMPORTANT]
> Nothing is ever written in the game's folder by the window. On the command
> line you choose where each file goes. Keep a copy of every file of the
> game before you replace it.

## Installing

Download the package for your system from the
[latest release](https://github.com/Yamato6/VNTools-rs/releases/latest). There
is nothing to install.

| System | Package | How to open it |
|---|---|---|
| Windows | `…-windows-x64.zip` | Extract it and open `vntools-gui.exe`. |
| macOS 11 or newer, Intel and Apple Silicon | `…-macos.dmg` | Open it and drag **VNTools** to *Applications*. |
| Linux, only the window | `…-linux-x64.AppImage` | Make it executable (`chmod +x VNTools-*.AppImage`) and open it. |
| Linux, both programs | `…-linux-x64.tar.gz` | Extract it and open `vntools-gui`. |

On Linux the packages need glibc 2.35 or newer: Ubuntu 22.04, Debian 12, or
later ones.

Keep the `fonts` folder beside the programs: it has the letters for the
Japanese names.

The packages are not signed, so the system may warn the first time:

* **Windows**: if SmartScreen stops it, click *More info* and *Run anyway*.
* **macOS**: open it, then go to *System Settings → Privacy & Security* and
  click *Open Anyway*. For the `vntools` command, run
  `xattr -d com.apple.quarantine vntools` in its folder.

There are two programs:

| Program | What it is |
|---|---|
| `vntools-gui` | the window (**VNTools** on macOS) |
| `vntools` | the command line, for a terminal. Put it in a folder of your `PATH` to use it from anywhere |

### Building them yourself

With [Rust](https://rustup.rs/) 1.95 or newer:

```sh
git clone https://github.com/Yamato6/VNTools-rs
cd VNTools-rs
cargo build --release
```

Both programs are then in `target/release`. On Linux, install ALSA's files
first (`libasound2-dev` in Debian and Ubuntu). Japanese names need a Japanese
font: one of the system's, or Noto Sans JP in a `fonts` folder beside the
program.

## The window or the command line

| | Window | Command line |
|---|:-:|:-:|
| See pictures, sprites and scripts; hear the sound | ✅ | |
| Extract, repack, translate | ✅ | ✅ |
| Movies to PNG and WAV | | ✅ |
| Saves and special files of each engine | | ✅ |
| Many games or files with a script | | ✅ |

The window has the same options as the command line for each task, and both
write the same files: you can begin with one and go on with the other.

In the examples of this manual `<game>` is the folder of the game. Put it
between quotes if it has spaces.

## Looking around

![The window with a game open: packs, files and the preview](images/window.png)

1. Click **Open game…** and choose the game's folder, or drop the folder on
   the window. **Open pack…** opens a single pack.
2. Choose a pack on the left, or **All packs**.
3. Choose a kind of file (pictures, sound, scripts…) or search by name.
4. Click a file to see it on the right.

What the preview does:

* **Pictures.** The wheel zooms and dragging moves. The arrows over the
  picture go through its frames, faces or dresses.
* **Sound.** Click the drawing of the sound to go to any part of it.
  **Repeat** goes back to the start, or to the mark of the loop if the music
  has one. **Play when chosen** plays each sound as you choose it.
* **Scripts and tables** are shown as text.

![Listening to a piece of music](images/sound.png)

A click only shows a file. To select files for a task, use their boxes; the
box over the list selects everything that is shown.

From a terminal, `list` shows what a pack has:

```sh
vntools cs2 list "<game>/image00.int" --filter bg
```

## Extracting

![The options to extract](images/extract.png)

1. Click **Extract…**.
2. Choose **what**: the whole game, the pack in sight or the selected files.
3. Choose the folder in **Save in**, and click **Start**.

You can go on using the window meanwhile, or stop the task. From a
terminal:

```sh
vntools cs2 extract "<game>" --output extracted                     # the whole game
vntools cs2 extract "<game>/image00.int" --output extracted         # one pack
vntools cs2 extract "<game>/image00.int" --output extracted -f bg   # names with "bg"
```

Options that several engines share:

| Option | What it does |
|---|---|
| `--filter TEXT` | only the files whose name has this text |
| `--members FILE` | only the files listed in a text file, one per line |
| `--resume` | go on with an extraction that was interrupted |
| `--raw` | keep the files as the game has them, without PNG |
| `--workers N` | how many files at the same time |

`vntools <engine> extract --help` tells which ones an engine has.

> [!TIP]
> Some folders have a file such as `_files.json` or `_images.json`. It is how
> VNTools knows later which files you edited. Do not delete it.

## Putting edited files back

```
 extract ──► edit the PNG, Ogg… ──► repack ──► copy to the game's folder
                                      │
                                      ├─► a whole new pack, to replace the original
                                      └─► a patch with only the changes
```

1. Extract the pack, and edit the files where they are, with the same name.
2. Click **Repack…**, or use the engine's command from the table below.
3. Copy the result to the game's folder. Keep the original.

| Engine | A new pack | Only the changes |
|---|---|---|
| AdvHD | `advhd pack`; for pictures, `advhd images-pack` | — |
| BGI | `bgi repack` | — |
| CatSystem2 | `cs2 repack` | `cs2 repack --patch`, as `update00.int` to `update99.int` |
| FS | `fs pack` | — |
| FVP | `fvp encode` for pictures, then `fvp pack` | — |
| KiriKiri 2 | `krkr pack` | `krkr patch`, as `patchN.xp3` with the next free number |
| NeXAS | `nexas repack` | `nexas repack --patch`, as `Update.pac` to `Update5.pac` |
| SiglusEngine | — | `siglus pack`: the edited files, to copy over the game's |
| Yeti | `yeti pack`; for pictures, `yeti images-pack` | — |

> [!NOTE]
> A picture has to keep its width and height, unless the engine has
> `--allow-resize`. Files in folders that start with `_` (`_composed`,
> `_sprites`, `_png`…) are only to look at: editing them changes nothing.

Overflow's engines and TOPCAT's have no repacking.

## Translating a game

The text goes out as **PO files**, the usual format for translations. You can
edit them with Poedit, Lokalize, OmegaT, Weblate, Crowdin or a text editor.

```
        1                  2                   3                  4
  ┌───────────┐     ┌─────────────┐     ┌────────────┐     ┌─────────────┐
  │  export   │ ──► │  translate  │ ──► │   check    │ ──► │    apply    │
  │  po/*.po  │     │ PO editor   │     │  problems, │     │ a new pack  │
  │           │     │             │ ◄── │  progress  │     │ or a patch  │
  └───────────┘     └─────────────┘     └────────────┘     └─────────────┘
```

![The options for the text](images/translate.png)

In the window, all the steps are in **Text…**. From a terminal, with
CatSystem2:

```sh
vntools cs2 text export "<game>/scene.int" --output po --lang es
vntools cs2 text check  "<game>/scene.int" po
vntools cs2 text apply  "<game>/scene.int" po --output scene.int
```

### 1. Export

One PO file is written for each script with text. `--lang` is the language
you translate to. Files that exist are not replaced unless you ask for it
(`--force`).

### 2. Translate

| In the PO file | What it is | Edit it? |
|---|---|:-:|
| `msgstr` | your translation | **yes** |
| `msgid` | the original text; tells if the game's text changes | no |
| `msgctxt` | where the text goes in the script | no |
| `#.` comments | who speaks, the voice, whether it is a choice… | no |

* Keep the codes of the game (`%K`, `@n`, `\@`, `$M0`, `{name 1}`…). They
  are pauses, line breaks, the hero's name. The page of each engine tells
  which ones may be moved or dropped.
* Messages that are empty or marked *fuzzy* are not used: the game shows the
  original.

### 3. Check

`check` tells how much of each script is translated, and what would go
wrong: characters that the game cannot write, codes that were lost, texts
that are too long, and messages whose original changed. In the window it
ends with a report.

### 4. Apply

What comes out depends on the engine:

| Engine | Text is in | `apply` writes |
|---|---|---|
| AdvHD | `Rio.arc` | a new `Rio.arc` |
| BGI | `data01000.arc` | a new pack, or loose scripts with `--loose` |
| CatSystem2 | `scene.int` | a new `scene.int`, or a patch with `--patch` |
| FS | `script.pd` | a new `script.pd` |
| FVP | the `.hcb` file | a new `.hcb` |
| KiriKiri 2 | the game's folder | a patch, `patchN.xp3` |
| NeXAS | `Script.pac`, `Config.pac` | a new pack, or a patch with `--patch` |
| SiglusEngine | `Scene.pck` | a new `Scene.pck` |
| Yeti | `data\sn.bin` | a new `sn.bin` |

A text with a problem that cannot be written keeps the original.

**Overflow's engines and TOPCAT's** have `export` and `check`, but nothing to
apply: [VNRevival](https://github.com/Yamato6/VNRevival) plays these games
and loads the PO files as a mod, without changing the game. Its manual tells
[how to install one](https://github.com/Yamato6/VNRevival/blob/main/docs/MANUAL.md#translations).

### Bringing an old translation

If you have the text files of the Python VNTools (every engine it had but
FS), `text import-txt` (**Text
files of the Python VNTools to PO** in the window) turns them into PO files
with your translation in place.

## Characters that the game lacks

Most of these games write their text in Shift-JIS, which has no `á`, `ñ` or
`ü`. This does not matter for KiriKiri 2 and SiglusEngine, if the game's
font has the letters, nor for VNRevival. For the others there are two ways:

**Without accents.** FS has `--fold`, which writes `á` as `a` and `ñ` as `n`.

**With a patched font.** A *character map* gives each letter a Japanese
character that the game does not use, and the font draws the letter in its
place:

```
 charmap.txt        the game's file       the patched font       on screen
 ┌─────────┐        ┌─────────────┐       ┌──────────────┐       ┌─────────┐
 │ á=ｱ     │ ─────► │  "ｱrbol"    │ ────► │ ｱ looks as á │ ────► │  árbol  │
 │ ñ=ｲ     │        └─────────────┘       └──────────────┘       └─────────┘
 └─────────┘
```

1. Write `charmap.txt`, with one `á=ｱ` per line.
2. Give it to `check` and `apply` with `--charmap charmap.txt`.
3. Make the font. `font-patch` does it from a TrueType or OpenType font:

```sh
vntools fvp font-patch font.ttf --charmap charmap.txt --output font-es.ttf --name "Font ES"
```

The game has to use that font: how depends on each game.

## Engine by engine

Which command each engine has, and the page with all its details:

| Engine | Command | You recognise it by | Details |
|---|---|---|---|
| AdvHD | `advhd` | `Rio.arc`, `Chip.arc` | [willplus-advhd](../engines/willplus-advhd/README.md) |
| BGI / Ethornell | `bgi` | `BGI.exe`, `data01000.arc` | [buriko-bgi](../engines/buriko-bgi/README.md) |
| CatSystem2 | `cs2` | `scene.int`, `image00.int` | [ares-cs2](../engines/ares-cs2/README.md) |
| FS | `fs` | `script.pd`, `cg.pd` | [flyingshine-fs](../engines/flyingshine-fs/README.md) |
| FVP | `fvp` | a `.hcb` file and `graph_bg.bin` | [favorite-fvp](../engines/favorite-fvp/README.md) |
| KiriKiri 2 | `krkr` | `data.xp3` | [kirikiri](../engines/kirikiri/README.md) |
| NeXAS | `nexas` | `Script.pac`, `System.pac` | [giga-nexas](../engines/giga-nexas/README.md) |
| SiglusEngine | `siglus` | `SiglusEngine.exe`, `Scene.pck` | [visualarts-siglus](../engines/visualarts-siglus/README.md) |
| Yeti / Regista | `yeti` | `data\sn.bin`, `data\bg.cpk` | [yeti-regista](../engines/yeti-regista/README.md) |
| Overflow's first engine | `lpp` | `MAINSYS.INI` | [overflow-lpp](../engines/overflow-lpp/README.md) |
| OverflowADV2 | `adv2` | `OF_ADV2.INI` or `OF_ADV21.INI` | [overflow-adv2](../engines/overflow-adv2/README.md) |
| OverflowADV3 | `adv3` | `OF_ADV3.EXE` | [overflow-adv3](../engines/overflow-adv3/README.md) |
| Overflow MainSystem | `ms` | `pack\*.CMP` and `module\` | [overflow-mainsystem](../engines/overflow-mainsystem/README.md) |
| TOPCAT TCD3 | `tcd3` | `DATA.TCD` | [topcat-tcd3](../engines/topcat-tcd3/README.md) |

The first steps with each one:

<details>
<summary><b>AdvHD</b></summary>

```sh
vntools advhd images  "<game>" --output png                       # every picture
vntools advhd images-pack "<game>/Chip_T.arc" png --output Chip_T.arc
vntools advhd audio   "<game>" --output sound
vntools advhd text export "<game>/Rio.arc" --output po --lang es
vntools advhd text apply  "<game>/Rio.arc" po --output Rio.arc
```

</details>

<details>
<summary><b>BGI / Ethornell</b></summary>

```sh
vntools bgi extract "<game>" --output extracted
vntools bgi repack  "<game>/data02400.arc" extracted --output data02400.arc
vntools bgi join-loops extracted/data05000 --output music         # whole tracks, to listen
vntools bgi text export "<game>/data01000.arc" --output po --lang es
vntools bgi text apply  "<game>/data01000.arc" po --loose --output scripts
```

If the game has a patch with loose scripts, use `--loose`: the game takes
loose files before those in the packs.

</details>

<details>
<summary><b>CatSystem2</b></summary>

```sh
vntools cs2 extract "<game>" --output extracted
vntools cs2 repack  "<game>/image00.int" extracted --patch --output update91.int
vntools cs2 text export "<game>/scene.int" --output po --lang es
vntools cs2 text apply  "<game>/scene.int" po --patch --output update91.int
```

The passphrase of the packs is found by itself in the game. The patch with
the highest number wins.

</details>

<details>
<summary><b>FS</b></summary>

```sh
vntools fs extract "<game>/cg.pd" --output extracted/cg
vntools fs pack    extracted/cg --output cg.pd
vntools fs text export "<game>/script.pd" --output po --lang es
vntools fs text apply  "<game>/script.pd" po --output script.pd --fold
```

</details>

<details>
<summary><b>FVP</b></summary>

```sh
vntools fvp extract "<game>/graph_bg.bin" --output extracted/bg
vntools fvp decode  extracted/bg --output png/bg                  # to PNG
vntools fvp encode  png/bg --output extracted/bg                  # edited, back
vntools fvp pack    extracted/bg --output graph_bg.bin
vntools fvp text export "<game>/Hoshimemo_HD.hcb" --output po --lang es
vntools fvp text apply  "<game>/Hoshimemo_HD.hcb" po --output Hoshimemo_HD.hcb
```

</details>

<details>
<summary><b>KiriKiri 2</b></summary>

```sh
vntools krkr extract "<game>" --output extracted
vntools krkr patch   extracted --output patch4.xp3
vntools krkr text export "<game>" --output po --lang es
vntools krkr text apply  "<game>" po --output patch4.xp3
```

The patch takes the next free number (`patch4.xp3` after `patch3.xp3`): the
game stops looking at the first one missing. Pictures and text can go in the
same patch.

</details>

<details>
<summary><b>NeXAS</b></summary>

```sh
vntools nexas extract "<game>" --output extracted
vntools nexas repack  "<game>/System.pac" extracted --output System.pac
vntools nexas text export "<game>/Script.pac" --output po --lang es
vntools nexas text apply  "<game>/Script.pac" po --output Script.pac
```

The game breaks a full line at any letter: break the lines yourself with
`@n`, at 56 narrow characters or fewer.

</details>

<details>
<summary><b>SiglusEngine</b></summary>

```sh
vntools siglus extract "<game>" --output extracted
vntools siglus pack    extracted "<game>" --output edited
vntools siglus text export "<game>" --output po --lang es
vntools siglus text apply  "<game>" po --output edited/Scene.pck
```

The key of the game is found by itself. Copy what is in `edited` over the
game's files.

</details>

<details>
<summary><b>Yeti / Regista</b></summary>

```sh
vntools yeti images  "<game>/data" --output png
vntools yeti images-pack "<game>/data/sys.cpk" png --output sys.cpk
vntools yeti audio   "<game>/data" --output audio
vntools yeti text export "<game>/data/sn.bin" --output po --lang es
vntools yeti text apply  "<game>/data/sn.bin" po --output sn.bin
```

The packs have no names, only numbers. The sound becomes WAV if
`vgmstream-cli` is on the `PATH` or beside `vntools`; without it, it stays
as `.hca`.

</details>

<details>
<summary><b>Overflow's engines and TOPCAT's</b></summary>

```sh
vntools lpp  extract "<game>/PACK/GRAPHIC.DAT" --output extracted --convert
vntools adv2 extract "<game>/PACK/GRAPHIC.DAT" --output extracted --png
vntools adv2 extract "<game>/PACK/SOUND.DAT"   --output extracted --wav
vntools adv3 extract "<game>/PACK/GRAPHIC.DAT" --output extracted --png
vntools ms   extract "<game>/PACK/GRAPHIC.cmp" --output extracted --convert
vntools tcd3 extract "<game>/DATA.TCD"         --output extracted --convert
vntools ms   stages  "<game>/module/M-UNITY.sdll"                    # マジカル★ユニティー's stages

vntools adv2 text export "<game>/PACK/SCRIPT.DAT" --output po --lang es
vntools adv2 text check  "<game>/PACK/SCRIPT.DAT" po
vntools ms   text export "<game>" --output po --lang es              # マジカル★ユニティー: the game folder
```

`--convert`, `--png` and `--wav` turn the files into common formats; without
them they are written as the game has them.

</details>

## Movies

Two commands read the movies of any game, by their format:

| Command | Movies |
|---|---|
| `vntools mpeg` | MPEG-1 (`.mpg`, and `.dat` or `.avi` files that are MPEG-1 inside) |
| `vntools avi` | AVI with Indeo Video 5 |

```sh
vntools mpeg info   "<game>/TITLE.DAT"
vntools mpeg frames "<game>/TITLE.DAT" --output frames --every 30
vntools mpeg audio  "<game>/TITLE.DAT" --output title.wav
```

WMV and Ogg movies are extracted as they are: any player opens them.

## Keys of the window

| Key | |
|---|---|
| ↑ ↓, Page Up, Page Down, Home, End | go through the files |
| ← → | go through the pictures or the voices of a file, or move 5 seconds in a sound |
| Enter | play the sound, or pause it |
| Space, Ctrl and a click | select the file, or leave it out |
| Shift and a click | select also every file up to it |
| Ctrl+A | select every file shown, or none |
| Wheel, drag | zoom and move the picture |

**About**, at the top, has the version of the program and the links to its
website and source code.

## Where files are kept

The window saves in a `VNTools` folder of yours unless you choose another
one, which it remembers. For a game called `Game`:

| Folder | What it has |
|---|---|
| `Game` | files extracted |
| `Game (raw)` | files extracted as they are in the pack |
| `Game (new)` | new packs and patches |
| `Game (text)` | PO files |
| `Game (listing)` | listings of the scripts |

The language, the volume and the recent games are in
`VNTools/settings.json`, in your user's configuration folder (`%APPDATA%` on
Windows).

## Problems

| What happens | What to do |
|---|---|
| The game's folder does not open | Choose the folder that has the packs, not the one above it. Check that its engine is in the [table](#engine-by-engine). |
| Some packs could not be read | They may be of another engine, or encrypted in a way that is not known. The rest can be used. |
| Japanese names are shown as squares | Keep the `fonts` folder of the package beside the program, or put `NotoSansJP-Regular.ttf` in one. |
| CatSystem2: the names are wrong | The passphrase was not found, as the pack is not beside the game. Give it with `--key`. |
| An extraction stopped halfway | Repeat it with `--resume`. |
| Repack does not see my changes | Edit the files where they were extracted, without changing their names, and keep `_files.json` or `_images.json`. |
| The game shows the original text | Look at the report of **Check**. With a patch, look at its number, and whether another patch has a higher one. |
| The game shows strange letters | The font lacks them: see [Characters that the game lacks](#characters-that-the-game-lacks). |
| MIDI music does not play | The window has no synthesizer. Extract it and open the `.mid` with a player. |

If something else fails, open an
[issue](https://github.com/Yamato6/VNTools-rs/issues) with the engine, the
command and the message. Do not attach files of the game.
