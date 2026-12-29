# vntools-gui

The window of VNTools-rs: browse the data of a game, whatever its engine, see
and hear its files before extracting them, extract and repack them, and
translate their text. It looks like
[VNRevival](https://github.com/Yamato6/VNRevival)'s interface.

![The window with a game open](../../docs/images/window.png)

```sh
cargo run --release -p vntools-gui                 # then open a game's folder
cargo run --release -p vntools-gui -- "<game>"     # or give it, or one pack
```

**How to use it is in the [user manual](../../docs/MANUAL.md).** This page has
what it shows of each engine, and how it works inside.

## What it shows

| Engine | Packs | Preview |
|---|---|---|
| AdvHD | `.arc` | WIPF pictures and PNG with the opacity of their mask, scripts |
| BGI / Ethornell | `.arc` | CompressedBG and raw pictures, scripts |
| CatSystem2 | `.int`, the passphrase is read from the game | HG-3 pictures with all their frames, scripts |
| FS | `.pd` | pictures, scripts |
| FVP | `.bin` | NVSG pictures with all their frames |
| KiriKiri 2 | `.xp3`, in the order that the game loads them | TLG pictures, sprites put together from their layers, PSB data as JSON, scripts |
| Large PonPon | `.DAT` | every picture format with its frames, scripts |
| NeXAS | `.pac` | masks, sprites, pictures, tables, scripts |
| Overflow MainSystem | `.cmp` | pictures with their mouths and frames, both kinds of scripts, profiles |
| OverflowADV2 | `.DAT`, also of build 201 (Pleasure Box) | every picture format with its frames, scripts |
| OverflowADV3 | `.DAT` | `.evd`, `.img`, `.chd` and ADV2's pictures, scripts |
| SiglusEngine | `Scene.pck` and the folders of loose files | G00 pictures with all their parts, complete with their face, scenes, tables |
| TOPCAT TCD3 | `.TCD` | SPD pictures, scripts |
| Yeti / Regista | `.cpk` | XTX textures with all the parts of a member |

* **Any engine**: PNG, BMP and JPEG pictures, text, and the first bytes of what
  has no better view.
* **Sound**: Ogg Vorbis (also inside BGI's sounds and SiglusEngine's `.ovk`),
  WAV without compression, `.nwa`, HCA without encryption, `.adp4` and
  `.adps`. MIDI music is only told: it needs a synthesizer.
* **Put together**: KiriKiri 2's sprites, on their tables of layers
  (`NAME_1.txt`): every dress with the first face, as `vntools krkr extract`
  makes them. SiglusEngine's pictures that come without a face are shown first
  with the first of theirs.
* **Loose files**: those that some games have beside the packs, such as the
  scripts and pictures of a patch, extras and movies (only their size). They
  are files already, so a selection of them is not extracted; those of BGI are,
  with the whole game.

The engine is found from the packs. When several share an extension, it is the
one that can read the most of them.

## How it works

```
                  ┌── browse/     reads packs through the engine crates
   app.rs ────────┼── preview.rs  pictures, text   player.rs  sound
   the window     ├── dialog.rs   the options of a task
                  └── job.rs      runs itself as `vntools` for the task,
                                  and follows its lines of progress
```

* **Tasks are those of [`vntools`](../vntools-cli/)**, run apart by the same
  program, so the window goes on and they can be stopped.
* **Nothing is written in the game's folder**, and a test checks that each task
  offers the options that the command has.
* The interface is in English, Spanish and Japanese (`texts.rs`).
* The colours, panels and seal are in `theme.rs`. The icon is drawn by
  [`assets/make_icon.py`](assets/make_icon.py).
* Japanese names need a Japanese font: Noto Sans JP in a `fonts` folder beside
  the program, or one of the system's.

The choices behind it are [D47 to D53](../../docs/DECISIONS.md#the-window).

## Tests

```sh
cargo test -p vntools-gui
```

* With the `*_GAME_DIR` variables of the games, they also read some files of
  each one.
* With `VNTOOLS_GUI_PROGRAM=<the built program>` too, they extract some files of
  every pack, make a pack of each game again and translate a line of its text.
  FVP's pack takes over a minute.
* `interface_tour` takes [pictures of the window](../../docs/DEVELOPING.md#pictures-and-icon).
