# vntools-cli

The `vntools` command: everything that the crates can do, from a terminal.

```sh
cargo install --path tools/vntools-cli
vntools --help                  # the engines
vntools <engine> --help         # what one of them can do
vntools <engine> extract --help # the options of a command
```

**How to use it is in the [user manual](../../docs/MANUAL.md)**, and the
commands of each engine in its page:

| Command | Engine | Commands |
|---|---|---|
| `advhd` | [AdvHD](../../engines/willplus-advhd/README.md#commands) | `list` `extract` `pack` `images` `images-pack` `audio` `disasm` `text` |
| `bgi` | [BGI / Ethornell](../../engines/buriko-bgi/README.md#commands) | `list` `extract` `repack` `pack` `join-loops` `disasm` `text` |
| `cs2` | [CatSystem2](../../engines/ares-cs2/README.md#commands) | `key` `list` `extract` `repack` `pack` `disasm` `text` |
| `fs` | [FS](../../engines/flyingshine-fs/README.md#commands) | `list` `extract` `pack` `disasm` `text` |
| `fvp` | [FVP](../../engines/favorite-fvp/README.md#commands) | `list` `extract` `pack` `decode` `encode` `disasm` `font-patch` `text` |
| `krkr` | [KiriKiri 2](../../engines/kirikiri/README.md#commands) | `list` `extract` `patch` `psb` `pack` `text` |
| `nexas` | [NeXAS](../../engines/giga-nexas/README.md#commands) | `list` `extract` `repack` `pack` `disasm` `text` |
| `siglus` | [SiglusEngine](../../engines/visualarts-siglus/README.md#commands) | `detect` `list` `extract` `pack` `findkey` `disasm` `text` |
| `yeti` | [Yeti / Regista](../../engines/yeti-regista/README.md#commands) | `list` `extract` `images` `images-pack` `bin-png` `xtx` `audio` `disasm` `text` `pack` |
| `lpp` | [Overflow's first engine](../../engines/overflow-lpp/README.md#commands) | `info` `list` `extract` `disasm` `census` `text` `save` |
| `adv2` | [OverflowADV2](../../engines/overflow-adv2/README.md#commands) | `info` `list` `extract` `disasm` `text` `convert` `save` `pmc` |
| `adv3` | [OverflowADV3](../../engines/overflow-adv3/README.md#commands) | `info` `list` `extract` `convert` `disasm` `text` |
| `mainsystem`, `ms` | [Overflow MainSystem](../../engines/overflow-mainsystem/README.md#commands) | `info` `list` `extract` `disasm` `text` `save` `ini` |
| `tcd3` | [TOPCAT TCD3](../../engines/topcat-tcd3/README.md#commands) | `info` `list` `extract` `disasm` `text` `save` `movie` `census` |
| `avi` | [AVI movies](../../codecs/indeo/README.md#commands) | `info` `frames` `audio` |
| `mpeg` | [MPEG-1 movies](../../codecs/mpeg1/README.md#commands) | `info` `frames` `audio` |

`text` has `export` and `check` in every engine. Those that can be repacked
also have `apply`, and all of them but FS have `import-txt`.

The command is also a library: the [window](../vntools-gui/) runs it for its
tasks.
