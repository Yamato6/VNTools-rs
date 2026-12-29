# vntools-gui

A window to browse the data of visual novels, whatever their engine, and see
their files before extracting them. It looks like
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
| KiriKiri 2 | `.xp3`, in the order that the game loads them | TLG pictures, scripts |
| NeXAS | `.pac` | masks, sprites, pictures, tables, scripts |
| SiglusEngine | `Scene.pck` and the folders of loose files | G00 pictures with all their parts, scenes, tables, lists of voices |
| Yeti / Regista | `.cpk` | XTX textures with all the parts of a member |

Any PNG, BMP, JPEG or text is shown too, and the first bytes of what has no
better view. Nothing is ever written in the game's folder.

## Keys

| Key | |
|---|---|
| ↑ ↓, Page Up, Page Down, Home, End | go through the files |
| ← → | go through the pictures of a file |
| Shift or Ctrl and a click | select several files |
| Ctrl+A | select every file shown |
| Wheel and drag on the picture | zoom and move |

## Notes

- The interface is in English, Spanish and Japanese. The language and the
  games opened are kept in `VNTools/settings.json` of the user's configuration
  folder.
- Japanese names need a Japanese font: Noto Sans JP in a `fonts` folder beside
  the program, or one of the system's.
- `VNTOOLS_SHOT_DIR=<folder> cargo test -p vntools-gui -- --ignored
  interface_tour` opens the window, goes through the games whose
  `*_GAME_DIR` variables are set and saves pictures of it.
