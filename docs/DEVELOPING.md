# Developing VNTools-rs

How the repository is put together, and how to build, test and extend it.

* [Layout](#layout)
* [Building](#building)
* [Tests](#tests)
* [Fuzzing](#fuzzing)
* [Adding an engine](#adding-an-engine)
* [Working with VNRevival](#working-with-vnrevival)
* [Pictures and icon](#pictures-and-icon)
* [Release packages](#release-packages)

## Layout

```
engines/<engine>/    one library crate per engine
  README.md          what it reads and writes, its commands
  FORMATS.md         the notes on its formats
  src/               readers and, for some, writers
  tests/             tests with a real game (skipped without one)
  fuzz/              fuzz targets, a workspace of their own
codecs/              formats that are not of one engine
  criware/  indeo/  mpeg1/
tools/
  vntools-cli/       the `vntools` command, one subcommand per engine
  vntools-gui/       the window
  vntools-po/        PO files, character maps, text files of the Python VNTools
packaging/           what makes the packages of each system
docs/                this guide, the manual, the roadmap and the decisions
re/                  scripts for Ghidra and other reverse-engineering helpers
```

The parts build on one another:

```
   codecs ───►  engines  ◄─── vntools-po
                   │
        ┌──────────┴──────────┐
        ▼                     ▼
   vntools-cli  ◄────────  vntools-gui     shows files through the crates,
   the commands            the window      runs the commands for its tasks
```

Most engine crates have the same modules: `pack` (packs), `graphic` or
`image` (pictures), `script` (parser and listing), `text` (translation)
and, where the engine has them, `save` and `audio`.

## Building

| Part | Rust |
|---|---|
| engines, codecs and the `vntools` command | 1.85 or newer |
| the window (`vntools-gui`) | 1.95 or newer |

```sh
cargo build --release                       # everything
cargo build --release -p vntools-cli        # only the command
```

On Linux the window needs ALSA's files: `libasound2-dev` in Debian and
Ubuntu.

Before sending a change, run what the CI runs on Windows, macOS and Linux:

```sh
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
```

## Tests

`cargo test` needs no game. The tests that do are skipped unless a variable
says where the game is:

| Variable | Folder of | It holds |
|---|---|---|
| `ADVHD_GAME_DIR` | CROSS†CHANNEL, WillPlus edition | `CROSSCHANNEL.exe` |
| `BGI_GAME_DIR` | 大図書館の羊飼い | `BGI.exe` |
| `CS2_GAME_DIR` | グリザイアの果実 | `Grisaia.exe` |
| `FS_GAME_DIR` | CROSS†CHANNEL, FlyingShine | `cc.exe` and `script.pd` |
| `FVP_GAME_DIR` | 星空のメモリア HD | `HoshiMemo_HD.exe` |
| `KRKR_GAME_DIR` | ノーブル☆ワークス | `nobleworks.exe` |
| `NEXAS_GAME_DIR` | マジこい！ | `まじこい.exe` |
| `SIGLUS_GAME_DIR` | 星織ユメミライ Perfect Edition | `SiglusEngine.exe` |
| `YETI_GAME_DIR` | CROSS†CHANNEL -Final Complete- | `cc.exe` and `data\` |
| `LPP_GAME_DIR` | Large PonPon | `PACK\` |
| `ADV2_GAME_DIR` | Pure Mail | `PACK\` |
| `PBOX_GAME_DIR` | ぷれじゃ〜ボックス | `pack\` |
| `ADV3_GAME_DIR` | Snow Radish Vacation | `PACK\` and `SAVE\` |
| `MAINSYSTEM_GAME_DIR` | 妹でいこう！ | `pack\` and `SAVE\` |
| `SUMMER_RADISH_GAME_DIR` | サマー・ラディッシュ・バケーション！！ | `PACK\` |
| `TCD3_GAME_DIR` | 果てしなく青い、この空の下で…。 | `AO_VO.exe` |

They read every file of the game, so run them in release, one crate at a
time:

```sh
CS2_GAME_DIR="<game>" cargo test --release -p ares-cs2 --test game_data
```

What they check: every member of every pack is read; where there is a
writer, the original is written again byte for byte; and every text is
exported, changed and applied.

A few tests compare with another program, and need more:

| Test | Compares | Needs |
|---|---|---|
| `overflow-adv3`, `expressions_engine` | the expressions with the engine's own code, in an emulator | `ADV3_EXE` (`OF_ADV3.EXE`), and Python with `unicorn` and `pefile` |
| `indeo`, `reference` | every frame with another decoder | `INDEO_MOVIE`; the file tells the rest |
| `mpeg1`, `reference` | every frame and sample with another decoder | `TCD3_GAME_DIR` or `MPEG1_MOVIE`; the file tells the rest |

## Fuzzing

Every reader gets damaged files and must return an error, never panic. The
targets are in the `fuzz/` folder of each crate, outside the workspace, for
[cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz), which needs a
nightly toolchain:

```sh
cd engines/ares-cs2/fuzz
cargo +nightly fuzz list
cargo +nightly fuzz run hg3 -- -max_total_time=300 -max_len=16384
```

* `-max_len=16384` lets the fuzzer make whole files. The crate's README
  says when a target needs another value.
* In many targets the first byte of the input chooses between a whole file
  and its parts, as a fuzzer hardly gets a checksum or a compressed stream
  right.
* Seeds go in `fuzz/corpus/<target>/`. Git ignores them, as they come from
  the games.
* **On Windows** the targets are built with AddressSanitizer and end with
  `STATUS_DLL_NOT_FOUND` unless `clang_rt.asan_dynamic-x86_64.dll` is on
  the `PATH`. It comes with Visual Studio, in
  `VC\Tools\MSVC\<version>\bin\Hostx64\x64`.

## Adding an engine

```
 study ──► packs ──► pictures ──► scripts ──► text ──► fuzz ──► notes
           list      to PNG       listing     PO       5 min    FORMATS.md
           extract   and back     rebuild     apply    each     README.md
```

1. **Study.** Look for prior work, then read the game's own loaders where
   that is possible. Names given in Ghidra go to a script in `re/ghidra/`.
2. **Read everything.** A format is done when every member of every pack is
   read by a test, not when one file looks right.
3. **Write it back** where the game allows it, byte for byte.
4. **Compare** with another program that reads the format, if there is one.
   It is only used to compare: its code is never copied.
5. **Write the notes**: where each field comes from, and what is only
   guessed.

Never add files of a game, codecs or DLLs to the repository. The choices
that apply to every engine are in [DECISIONS.md](DECISIONS.md), and the
state of each one in [ROADMAP.md](ROADMAP.md).

## Working with VNRevival

[VNRevival](https://github.com/Yamato6/VNRevival) takes these crates from
git, at the commit in its `Cargo.lock`. A change that it needs is pushed
here first. Its developer guide tells
[how to use a local copy](https://github.com/Yamato6/VNRevival/blob/main/docs/DEVELOPING.md#working-on-vntools-rs-at-the-same-time)
of this repository.

## Pictures and icon

* [`make_icon.py`](../tools/vntools-gui/assets/make_icon.py) draws the icon
  and the banner of the README.
* The pictures of the window come from its tour, a test that opens it, goes
  through the games whose variables are set and saves what it shows:

```sh
VNTOOLS_SHOT_DIR=shots CS2_GAME_DIR="<game>" \
  cargo test --release -p vntools-gui --bins -- --ignored interface_tour
```

## Release packages

Pushing a tag `vX.Y.Z` that matches the version in `Cargo.toml` runs
[`release.yml`](../.github/workflows/release.yml): it builds the window and the
command on each system, packs them with
[`packaging/package.sh`](../packaging/package.sh) and creates a **draft**
release, to be checked and published by hand. Run by hand (*Actions → Release →
Run workflow*), or in a pull request that changes the packaging, it only builds
the packages, as artifacts of the run.

To make the package of your own system, in Git Bash on Windows:

```sh
cargo build --release -p vntools-gui -p vntools-cli
packaging/package.sh windows target/release      # or linux, or macos
```

The packages are in `dist/`. The script downloads Noto Sans JP once, at a fixed
commit, and checks it.
