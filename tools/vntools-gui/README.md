# vntools-gui

A window to browse the data of visual novels, whatever their engine, see
their files before extracting them, extract and repack them, and translate
their text. It looks like
[VNRevival](https://github.com/Yamato6/VNRevival)'s interface.

```sh
cargo run --release -p vntools-gui                 # then open a game's folder
cargo run --release -p vntools-gui -- "<game>"     # or give it, or one pack
```

A game's folder or a pack can also be dropped on the window. The engine is
found from the packs: when several share an extension, it is the one that can
read the most of them.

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

Any PNG, BMP, JPEG or text is shown too, and the first bytes of what has no
better view.

Sounds are heard, with their drawing to go to any part of them, repeated if
that is asked for (music that marks its loop goes back to the mark), and as
soon as they are chosen with "Play when chosen". They start while they are
still being decoded. Ogg Vorbis, also inside BGI's sounds and the `.ovk` voices
of the SiglusEngine, WAV without compression, `.nwa`, HCA without encryption,
`.adp4` and `.adps` can be; MIDI music cannot, as it needs a synthesizer.

KiriKiri 2's sprites are seen on their tables of layers (`NAME_1.txt`): every
dress with the first face, as `vntools krkr extract` composes them. Of the
largest sizes only some are drawn. A picture of the SiglusEngine that comes
without a face is shown first with the first of its faces.

After the packs come the files that some games have beside them: the scripts,
pictures and sound of a patch (BGI), the script (`.hcb` of FVP, `sn.bin` of
Yeti with each of its scripts), the font of Yeti, the extras of Pure Mail and
Pleasure Box (`.LZ` pictures, `.pmc` characters), and movies, of which only
the size is told. They are already files, so a selection of them is not
extracted; BGI's are, with the whole game.

A click on a file only shows it: the selection stays, also when searching or
going to another pack.

## Tasks

The buttons under the packs open a task, with the options that
[`vntools`](../vntools-cli/) has for the engine (its name is shown over each
one). A task goes on while the window is used for something else, and can be
stopped.

- **Extract** takes the whole game, the pack in sight or the files selected.
  Those of a selection are added to what was extracted before to the folder.
- **Repack** writes a new pack from the folder of an extraction: with the files
  edited since then, or with a whole folder of files as they are. For the
  engines that load patches, it can write only the changes, with the next name
  that the game looks for. SiglusEngine's files go to a folder, to copy over
  the game's.
- FVP's edited pictures take two steps: the PNG back to pictures of the game,
  and then the folder to a pack.
- Overflow's engines and TOPCAT's have no repacking, nor a translation to
  apply: VNRevival reads their translations as PO files.
- **Text** exports the text of the scripts as PO files, checks and applies a
  translation, turns the text files of the Python VNTools into PO files, and
  writes the scripts as listings (not KiriKiri's). The pack or file with the
  text is found, and another one can be given.

Checking or applying a translation ends with a report: the problems with their
place, how much of each script is translated (FVP and KiriKiri are told as
one), and the output of the command. A folder of PO files chosen for one of
these tasks is proposed for the others until the program is closed. PO files
that exist are only replaced if that is asked for.

Files go to a `VNTools` folder of the user's, or wherever is chosen, which is
remembered. Files kept as they are in the pack get a folder apart (`(raw)`), as
do new packs (`(new)`), PO files (`(text)`) and listings (`(listing)`). Nothing is ever written in the game's folder.

## Keys

| Key | |
|---|---|
| ↑ ↓, Page Up, Page Down, Home, End | go through the files |
| ← → | go through the pictures or the voices of a file, or move 5 seconds in a sound |
| Enter | play the sound, or pause it |
| The box of a file, Ctrl and a click, Space | select it, or leave it out |
| Shift and a click | select also every file up to it |
| The box over the list, Ctrl+A | select every file shown, or none |
| Wheel and drag on the picture | zoom and move |

## Notes

- The icon is drawn by [`assets/make_icon.py`](assets/make_icon.py).
- To build it on Linux, ALSA's files are needed (`libasound2-dev` in Debian and
  Ubuntu).
- The interface is in English, Spanish and Japanese. The language, the volume
  and the games opened are kept in `VNTools/settings.json` of the user's configuration
  folder.
- Japanese names need a Japanese font: Noto Sans JP in a `fonts` folder beside
  the program, or one of the system's.
- `VNTOOLS_SHOT_DIR=<folder> cargo test -p vntools-gui -- --ignored
  interface_tour` opens the window, goes through the games whose
  `*_GAME_DIR` variables are set and saves pictures of it.
- With `VNTOOLS_GUI_PROGRAM=<the built program>` too, the tests extract some
  files of every pack, make a pack of each game again, and translate a line of
  its text. FVP's pack takes over a minute.
