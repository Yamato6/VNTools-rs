<p align="center">
  <img src="docs/images/banner.png" alt="VNTools-rs: open, extract and translate old visual novels" width="720">
</p>

<p align="center">
  <a href="https://yamato6.github.io/VNRevival-web/vntools/"><img alt="Website" src="https://img.shields.io/badge/website-VNTools--rs-e85c42"></a>
  <a href="https://github.com/Yamato6/VNTools-rs/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/Yamato6/VNTools-rs/actions/workflows/ci.yml/badge.svg"></a>
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-blue"></a>
</p>

<p align="center">
  <b>See, extract, repack and translate the data of Japanese visual novels.</b><br>
  <a href="https://github.com/Yamato6/VNTools-rs/releases/latest">Download</a> ·
  <a href="docs/MANUAL.md">User manual</a> ·
  <a href="#supported-engines">Supported engines</a> ·
  <a href="#get-started">Get started</a> ·
  <a href="docs/DEVELOPING.md">Developing</a>
</p>

Every visual novel engine keeps its pictures, voices and scripts in
formats of its own. **VNTools-rs** reads those of 14 engines from **your
own copy** of a game, with a window to look around and a command line for
everything else. It is written in Rust and is the successor of the Python
[VNTools](https://github.com/Yamato6/VNTools).

> **Note.** VNTools-rs does not come with any game data. You need a legal copy of the
> game, and what you extract from it is for your own use.

<p align="center">
  <img src="docs/images/window.png" alt="The window of VNTools: packs, files and a preview" width="820">
</p>

## How it works

```
   your game folder                  VNTools-rs                      you get
 ┌──────────────────┐   ┌──────────────────────────────┐   ┌────────────────────┐
 │ .arc .xp3 .int   │   │  find the engine             │   │ PNG   pictures     │
 │ .pac .cpk .pck   │   │        │                     │   │ Ogg   voices       │
 │ .DAT .TCD .CMP   │──►│        ▼                     │──►│ WAV   music        │
 │ .bin .pd ...     │   │  packs ─► pictures, sound,   │   │ TXT   script lists │
 └──────────────────┘   │           scripts, tables    │   │ PO    translations │
     only read,         └──────────────┬───────────────┘   └─────────┬──────────┘
     never changed                     │                             │
                                       │  new pack or patch          │ edit
                                       └─────────────◄───────────────┘
```

* **Look first.** Pictures, sprites put together, scripts and sound can be
  seen and heard before anything is extracted.
* **Common formats.** Files come out as PNG, Ogg, WAV, JSON, CSV and text.
* **And back.** Nine engines can be repacked: only what you edited changes,
  and an untouched pack is written again byte for byte.
* **Translations as PO files**, the format of Poedit, Weblate and other
  translation tools, with checks for what a game cannot show.
* **Documented.** Each format has its [notes](#format-notes).

## Supported engines

| Engine | Tried with | Extract | Repack | Translate |
|---|---|:-:|:-:|:-:|
| [AdvHD](engines/willplus-advhd/) (WillPlus) | CROSS†CHANNEL, 2012 | ✅ | ✅ | ✅ |
| [BGI / Ethornell](engines/buriko-bgi/) | 大図書館の羊飼い, 2013 | ✅ | ✅ | ✅ |
| [CatSystem2](engines/ares-cs2/) (Ares) | グリザイアの果実, 2024 edition | ✅ | ✅ | ✅ |
| [FS](engines/flyingshine-fs/) (FlyingShine) | CROSS†CHANNEL, 2003 | ✅ | ✅ | ✅ |
| [FVP](engines/favorite-fvp/) (Favorite) | 星空のメモリア, HD edition | ✅ | ✅ | ✅ |
| [KiriKiri 2](engines/kirikiri/) | ノーブル☆ワークス, 2010 | ✅ | ✅ | ✅ |
| [NeXAS](engines/giga-nexas/) (GIGA) | マジこい！, 2009 | ✅ | ✅ | ✅ |
| [SiglusEngine](engines/visualarts-siglus/) (VisualArt's) | 星織ユメミライ Perfect Edition, 2017 | ✅ | ✅ | ✅ |
| [Yeti / Regista](engines/yeti-regista/) | CROSS†CHANNEL -Final Complete-, 2014 | ✅ | ✅ | ✅ |
| [Overflow's first engine](engines/overflow-lpp/) | [Large PonPon](https://yamato6.github.io/VNRevival-web/games/large-ponpon/), 1999 | ✅ | — | 🎮 |
| [OverflowADV2](engines/overflow-adv2/) | [Pure Mail](https://yamato6.github.io/VNRevival-web/games/pure-mail/) and [ぷれじゃ〜ボックス](https://yamato6.github.io/VNRevival-web/games/pleasure-box/), 2001 | ✅ | — | 🎮 |
| [OverflowADV3](engines/overflow-adv3/) | [Snow Radish Vacation](https://yamato6.github.io/VNRevival-web/games/snow-radish/), 2001 | ✅ | — | 🎮 |
| [Overflow MainSystem](engines/overflow-mainsystem/) | [妹でいこう！](https://yamato6.github.io/VNRevival-web/games/imouto-de-ikou/), 2002; [マジカル★ユニティー](https://yamato6.github.io/VNRevival-web/games/magical-unity/), 2003; [サマー・ラディッシュ・バケーション！！](https://yamato6.github.io/VNRevival-web/games/summer-radish/), [サマーラディッシュ２](https://yamato6.github.io/VNRevival-web/games/summer-radish2/) and ＬＯＳＴ−Ｍ, 2004 | ✅ | — | 🎮 |
| [TOPCAT TCD3](engines/topcat-tcd3/) | [果てしなく青い、この空の下で…。](https://yamato6.github.io/VNRevival-web/games/hateshinaku-aoi/)[完全版], 2009 | ✅ | — | 🎮 |

✅ written back into the game's files · 🎮 played by
VNRevival, which loads the PO files without changing the game · — not available

Other games of these engines may work too, but only the ones in the table
were tried. Each engine's page tells what is read, format by format.

<details>
<summary><b>Movies and shared formats</b></summary>

| Crate | Reads |
|---|---|
| [`mpeg1`](codecs/mpeg1/) | MPEG-1 movies: video to PNG, Layer II sound to WAV |
| [`indeo`](codecs/indeo/) | AVI movies: Indeo Video 5 to PNG, PCM and Microsoft ADPCM sound to WAV |
| [`criware`](codecs/criware/) | CRIWARE's `.cpk` packs, `@UTF` tables and CRILAYLA compression |
| [`vntools-po`](tools/vntools-po/) | PO files, character maps and the text files of the Python VNTools |

</details>

## Get started

Download the package for Windows, macOS or Linux from the
[latest release](https://github.com/Yamato6/VNTools-rs/releases/latest): it has
the window and the `vntools` command, and nothing has to be installed. The
manual tells [how to open each one](docs/MANUAL.md#installing).

Or build them with [Rust](https://rustup.rs/) 1.95 or newer:

```sh
git clone https://github.com/Yamato6/VNTools-rs
cd VNTools-rs
cargo run --release -p vntools-gui          # the window
cargo install --path tools/vntools-cli      # the `vntools` command
```

```
 1. Open               2. Look                3. Extract             4. Change
 ┌────────────────┐    ┌────────────────┐    ┌────────────────┐    ┌────────────────┐
 │ drop the game's│    │ choose a pack  │    │ all of it, a   │    │ edit the files,│
 │ folder on the  │───►│ and a file:    │───►│ pack, or the   │───►│ then Repack… or│
 │ window         │    │ see or hear it │    │ files selected │    │ Text…          │
 └────────────────┘    └────────────────┘    └────────────────┘    └────────────────┘
```

The same from a terminal, with KiriKiri 2 as the example:

```sh
vntools krkr extract "<game>" --output extracted               # everything, as PNG, Ogg…
vntools krkr patch   extracted --output patch4.xp3             # the files you edited
vntools krkr text export "<game>" --output po --lang es        # the text, to translate
vntools krkr text apply  "<game>" po --output patch4.xp3       # the translation, as a patch
```

`vntools --help` lists the engines and `vntools <engine> --help` what each
one can do. The **[user manual](docs/MANUAL.md)** goes through everything
step by step, engine by engine.

## Documentation

| If you want to… | Read |
|---|---|
| use the window or the command line | [User manual](docs/MANUAL.md) |
| translate a game | [Translating](docs/MANUAL.md#translating-a-game), in the manual |
| know what an engine's crate can do | its README: [`engines/`](engines/) |
| understand a file format | [Format notes](#format-notes) |
| build, test or change the code | [Developing](docs/DEVELOPING.md) |
| see what is done and what is next | [Roadmap](docs/ROADMAP.md) |
| know why something is the way it is | [Decisions](docs/DECISIONS.md) |

### Format notes

What is known of each format, with the tables to read it and, where the
program was studied, the addresses it comes from:

| Engines | Codecs |
|---|---|
| [AdvHD](engines/willplus-advhd/FORMATS.md) · [BGI](engines/buriko-bgi/FORMATS.md) · [CatSystem2](engines/ares-cs2/FORMATS.md) · [FS](engines/flyingshine-fs/FORMATS.md) · [FVP](engines/favorite-fvp/FORMATS.md) · [KiriKiri 2](engines/kirikiri/FORMATS.md) · [NeXAS](engines/giga-nexas/FORMATS.md) · [SiglusEngine](engines/visualarts-siglus/FORMATS.md) · [Yeti](engines/yeti-regista/FORMATS.md) | [MPEG-1](codecs/mpeg1/FORMATS.md) · [AVI and Indeo 5](codecs/indeo/FORMATS.md) · [CRIWARE](codecs/criware/FORMATS.md) |
| [Large PonPon](engines/overflow-lpp/FORMATS.md) · [OverflowADV2](engines/overflow-adv2/FORMATS.md) · [OverflowADV3](engines/overflow-adv3/FORMATS.md) · [MainSystem](engines/overflow-mainsystem/FORMATS.md) · [TOPCAT TCD3](engines/topcat-tcd3/FORMATS.md) | |

## With VNRevival

These crates are also the data layer of
[VNRevival](https://github.com/Yamato6/VNRevival), which plays the games
marked 🎮 on today's computers.

```
 VNTools-rs                                          VNRevival
 ┌─────────────────────────────────────────┐        ┌──────────────────┐
 │ engines/   one crate per engine         │        │ one backend per  │
 │ codecs/    movies, CRIWARE              │ ─────► │ engine, playing  │
 │ tools/     window, command line, PO     │        │ the scripts      │
 └─────────────────────────────────────────┘        └──────────────────┘
```

To use a crate in your own project:

```toml
[dependencies]
overflow-adv2 = { git = "https://github.com/Yamato6/VNTools-rs" }
```

```rust
let mut pack = overflow_adv2::Pack::open("PACK/SCRIPT.DAT")?;
let entry = pack.find("start.obj").unwrap().clone();
let script = pack.read(&entry)?; // decompressed bytes
```

## License

[MIT](LICENSE). The packages include Noto Sans JP, under the SIL Open Font
License. Game names, pictures and trademarks belong to their owners.
This project is not affiliated with them.
