# overflow-adv3

Reads the data of **OverflowADV3**. Packs, pictures and sound share their
formats with [`overflow-adv2`](../overflow-adv2/), whose decoders it uses.

| | |
|---|---|
| **Tried with** | Snow Radish Vacation (2001) |
| **Command** | `vntools adv3` |
| **Played by** | [VNRevival](https://github.com/Yamato6/VNRevival), whose `vnr-adv3` follows these notes |

[Format notes](FORMATS.md) · [Commands](#commands) · [Translating](#translating) · [Library](#library) · [User manual](../../docs/MANUAL.md) · [All engines](../../README.md#supported-engines)

## What it reads

| Format | Status |
|---|---|
| `.DAT` packs (`GRAPHIC`, `SCRIPT`, `SOUND`, `VOICE`) | ✅ read through `overflow_adv2::Pack` |
| Scripts (`.obj`) | ✅ parse (layout from the engine loader), ✅ instruction decoding and `disassemble`, 🟡 meaning of some variables |
| Images: `.evd`, `.img`, sprites (`.chd`), `.anm` | ✅ `.evd` and `.img` decode, 🟡 `.anm` and sprite placement |
| Text the player sees (`text.rs`) | ✅ dialogue, speakers, choices and section titles, found by following `text` and the `sys` handlers, also through the parameters of `usr` functions (`text::Library`); `sys 34` and the text input dialogs are never reached by the scripts |
| Translations (`text::Translation`) | ✅ PO files read from a folder, checked against the scripts and applied as overrides of the string tables (`Script::set_text`) |
| Expressions (string table entries, mode `05`) | ✅ grammar and evaluation (`expr::evaluate`), 🟡 values not checked in the game |
| Audio (`.adps`, `.adp4`) | ✅ decode with the ADV2 decoders, played at 22 050 Hz (`SAMPLE_RATE`), 🟡 quality not checked by ear |
| Saves (`SAVE\`) | ✅ sizes and paths, read and choice records, the layout of the game saves `SAVEALnn.SAV` and the scene saves; 🟡 two of their six parts |
| `sys` handler table | ✅ all 82 handlers named and verified in Ghidra (`script::sys_name`, `FORMATS.md`) |
| Command line (`vntools adv3`) | ✅ `info`, `list`, `extract`, `convert`, `disasm`, `text export` and `text check` |

✅ done · 🟡 partly understood

Beyond the files, the [format notes](FORMATS.md) document what a
reimplementation needs: the script machine, the message window, the transitions
and the CPU module's effects, the sound fades and the game's own screens.

## Commands

```sh
vntools adv3 info    "<game>/PACK/SCRIPT.DAT"
vntools adv3 list    "<game>/PACK/GRAPHIC.DAT" --filter evd
vntools adv3 extract "<game>/PACK/GRAPHIC.DAT" --output extracted/graphic --png
vntools adv3 extract "<game>/PACK/SOUND.DAT" --output extracted/sound --wav
vntools adv3 disasm  "<game>/PACK/SCRIPT.DAT" --output disasm
vntools adv3 text export "<game>/PACK/SCRIPT.DAT" --output po --lang es
vntools adv3 text check  "<game>/PACK/SCRIPT.DAT" po
```

They work as those of [`adv2`](../overflow-adv2/README.md#commands). Sound is
written at 22 050 Hz.

## Translating

As in Pure Mail: the PO files are for VNRevival, and are never written back
into the game. The steps and rules are in
[overflow-adv2](../overflow-adv2/README.md#translating).

## Library

```rust
let mut pack = overflow_adv3::Pack::open("PACK/SCRIPT.DAT")?;
let entry = pack.find("main.obj").unwrap().clone();
let bytes = pack.read(&entry)?;
let script = overflow_adv3::script::Script::parse(&bytes)?;
```

`overflow_adv3::Pack` is `overflow_adv2::Pack`, re-exported.

## Tests

```sh
cargo test -p overflow-adv3                                     # without the game
ADV3_GAME_DIR="<game>" cargo test --release -p overflow-adv3
```

With the game (the folder with `PACK\` and `SAVE\`) they read the real install.
One more test compares the expressions with the engine's own code: see
[Developing](../../docs/DEVELOPING.md#tests).

**Fuzz targets**: `pack`, `script`, `expr`, `graphic` and `save`. Faults found in
the shared readers are fixed in `overflow-adv2`, with a test for each one.
How to run them: [Developing](../../docs/DEVELOPING.md#fuzzing).
