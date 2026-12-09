# overflow-adv3

Readers for **OverflowADV3**, the engine of **Snow Radish Vacation** (2001).
It reuses the `.DAT` pack reader and the image and audio decoders of
[`overflow-adv2`](../overflow-adv2/), since the packs share one container.

| Format | Status |
|---|---|
| `.DAT` packs (`GRAPHIC`, `SCRIPT`, `SOUND`, `VOICE`) | ✅ read through `overflow_adv2::Pack` |
| Scripts (`.obj`) | ✅ parse (layout from the engine loader), ✅ instruction decoding and `disassemble`, 🟡 meaning of some variables |
| Images: `.evd`, `.img`, sprites (`.chd`), `.anm` | ✅ `.evd` and `.img` decode, 🟡 `.anm` and sprite placement |
| Text the player sees (`text.rs`) | ✅ dialogue, speakers and choices found by following `text` and `sys` 01/05/07/09/0b; 🟡 texts shown through `sys 34` and the text input dialogs are not followed yet |
| Expressions (string table entries, mode `05`) | ✅ grammar and evaluation (`expr::evaluate`), 🟡 values not checked in the game |
| Audio (`.adps`, `.adp4`) | ✅ decode with the ADV2 decoders, 🟡 quality not checked by ear |
| Saves (`SAVE\`) | ✅ sizes and paths, ❓ record contents |
| `sys` handler table | ✅ all 82 handlers named and verified in Ghidra (`script::sys_name`, `FORMATS.md`) |
| Command line (`vntools adv3`) | ✅ `info`, `list`, `extract`, `convert`, `disasm`, `text export` and `text check` (see the root README) |

Format details and the Ghidra findings: [FORMATS.md](FORMATS.md).

## Using the crate

```rust
let mut pack = overflow_adv3::Pack::open("PACK/SCRIPT.DAT")?;
let entry = pack.find("main.obj").unwrap().clone();
let bytes = pack.read(&entry)?;
let script = overflow_adv3::script::Script::parse(&bytes)?;
```

`overflow_adv3::Pack` is `overflow_adv2::Pack`, re-exported.

## Testing

The tests read the real install. Set `ADV3_GAME_DIR` to the folder that
contains `PACK\` and `SAVE\`:

```sh
ADV3_GAME_DIR="D:/Visual Novel/Overflow/SNOWRADISH" cargo test -p overflow-adv3
```

Without the variable, the game-data tests are skipped.

## Fuzzing

`fuzz/` has one target per reader: `pack`, `script`, `expr`, `graphic` and
`save`. It needs nightly and `cargo-fuzz`, and it is not part of the
workspace:

```sh
cd overflow-adv3/fuzz
cargo +nightly fuzz run pack -- -max_total_time=180
```

On Windows MSVC, the AddressSanitizer runtime (`clang_rt.asan_dynamic-x86_64.dll`,
shipped with Visual Studio) must be on `PATH`, or the target exits with
`STATUS_DLL_NOT_FOUND`.

Bugs found this way are fixed in the shared readers (`overflow-adv2`): sizes
from file headers are checked before they size an allocation or a product, and
an LZSS stream cannot allocate more than it can expand to. Each fix has a
regression test next to it.
