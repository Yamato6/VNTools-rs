# flyingshine-fs

Reads and writes the `.pd` packs of FlyingShine's **FS engine**, and its
`.dsf` scripts.

| | |
|---|---|
| **Tried with** | CROSS†CHANNEL (2003) |
| **Command** | `vntools fs` |
| **Ported from** | the CrossChannel MultiTool of the Python [VNTools](https://github.com/Yamato6/VNTools) |

[Format notes](FORMATS.md) · [Commands](#commands) · [Translating](#translating) · [User manual](../../docs/MANUAL.md) · [All engines](../../README.md#supported-engines)

## What it reads

| Format | Status |
|---|---|
| `.pd` packs (`bgm`, `cg`, `script`, `se`, `voice`), `PackOnly` and `PackPlus` | ✅ read, list, extract, write; the shipped packs rebuild byte for byte |
| Pictures (`.png`), music, effects and voices (`.ogg`) | ✅ standard files, extracted as is |
| Scripts (`.dsf`, `.def`) | ✅ Shift-JIS text; every line classified as the engine does (text, command and arguments, label, comment), written back byte for byte |
| Text for translation | ✅ PO export, check and apply (rebuilds `script.pd`); a translation is encoded the way the engine draws text (two-byte cells) |

## Commands

```sh
vntools fs list    "<game>/script.pd" --filter cca
vntools fs extract "<game>/cg.pd" --output extracted/cg
vntools fs pack    extracted/cg --output cg.pd             # mode and order from _pdinfo.json
vntools fs pack    mod/script --output script.pd --mode PackPlus
vntools fs disasm  "<game>/script.pd" --output listing   # one <name>.txt per script
vntools fs text export "<game>/script.pd" --output po --lang en
vntools fs text check  "<game>/script.pd" po --fold
vntools fs text apply  "<game>/script.pd" po --output script.pd --fold
```

**`extract`** and **`pack`** are each other's opposite: `_pdinfo.json` keeps
the kind of pack and the order. A new pack is written to `<output>.tmp` and
renamed at the end, so a run that fails never replaces a good one.

**`disasm`** writes each script as a numbered listing, one line per line of
the script: `text`, `text>`, `label`, `comment`, or the command with its
arguments, the statement that an `IF` runs and any words the engine never
reads.

## Translating

`text` works on `script.pd`. The steps are in the
[manual](../../docs/MANUAL.md#translating-a-game); this is what this engine adds:

* **Messages.** One per line of text, with the key `<script>:<line>`: the line
  numbers are those of `disasm`.
* **Characters.** Shift-JIS has no accented Latin letters. `--fold`, in `check`
  and `apply`, writes them in their plain form (`á` → `a`, `ñ` → `n`, no
  `¿ ¡`).
* **`check`** reports texts whose original changed, characters that cannot be
  written, line breaks, and lines or scripts too long for the engine. Those
  lines keep the original in `apply`.
* **Installing it.** The game reads its scripts only from `script.pd`, so the
  new pack replaces the original: keep a copy. The marks of read text in
  `global.dat` do not match a translated script.

## Tests

```sh
cargo test -p flyingshine-fs                                     # without the game
FS_GAME_DIR="<game>" cargo test --release -p flyingshine-fs
```

With the game (the folder with `cc.exe`): every member of the five packs is
read and every pack is rebuilt byte for byte; every script is split into lines
and written back, also with every text translated into itself.

**Fuzz targets**: `pack`, `script` and `text`. How to run them: [Developing](../../docs/DEVELOPING.md#fuzzing).
