# yeti-regista

Reader and writer for the data of the **Yeti/Regista engine**, used by
**CROSS†CHANNEL -Final Complete-** (PC, 2014, a port of the Xbox 360
release): its LZSS, pak containers, XTX textures and `sn.bin` scripts. The `.cpk`
packs that hold them are read by [`criware`](../../codecs/criware/). Ported from the Yeti Tools of the
Python [VNTools](https://github.com/Yamato6/VNTools).

| Format | Status |
|---|---|
| `.cpk` packs (pictures, interface, music, sound effects, voices) | ✅ through `criware`: list, extract (CRILAYLA and LZSS undone), repack edited members; the six packs rebuild byte for byte; same files and packs as the Python tool |
| Yeti LZSS (`sys.cpk`, `sn.bin`) | ✅ decompress and compress; same compressed bytes as the Python tool |
| Pak containers | ✅ walked, nested paks included, and rebuilt with leaves replaced; every pak of the game rebuilds to its bytes |
| XTX textures (ARGB8888, ARGB4444, DXT5, Xbox 360 tiling) | ✅ to PNG and back; every texture of the game gives the same pixels as the Python tool, and edited pictures are written in their own format (DXT5 the same bytes as the Python tool) |
| HCA sound (`bgm`, `se`, `vo`) | ✅ extracted as is, as WAV through vgmstream-cli when it is at hand |
| `sn.bin` scripts | ✅ parsed, disassembled (the same listing as the Python tool) and rebuilt with jumps and the headers' entry points moved |
| Movies (`movie\*.wmv`) | — plain Windows Media files outside the packs; not handled |
| Script text for translation | ✅ PO export, check, apply (relocating, or fixed size; script 000 always fixed), character map, import of the Python tool's `.txt` files; applied `sn.bin` byte for byte the Python tool's, apart from the headers' entry points (D26) |

Format details: [FORMATS.md](FORMATS.md).

## Tests and fuzzing

`cargo test -p yeti-regista` runs the unit tests. Set `YETI_GAME_DIR` to
the game folder (the one with `cc.exe` and `data\`) and run in release to
add `tests/game_data.rs`: each of the six packs has the expected member
count and is rebuilt and compared with the original byte for byte; every
member reads (3.5 GB), with the expected CRILAYLA and LZSS members, every
picture member is a pak or texture and every sound member HCA, and every
LZSS member compresses and decompresses back to itself; `sn.bin`
decompresses to a pak of 353 entries and round trips; every script parses,
every jump lands on an instruction, the header entry points are the
expected ones, every script rebuilds unchanged to its bytes and with every
text one byte longer to the same instructions with jumps and entry points
moved; every text exports to PO and, translated with itself, applies
without issues to the same script; every texture of
`bg`, `bgs` and `sys.cpk` and `font48.xtx` decodes, with the expected
counts of textures, other leaves and formats, and encodes back to its own
bytes; every pak rebuilt with its own leaves gives its bytes back.

```sh
YETI_GAME_DIR="<game>" cargo test --release -p yeti-regista --test game_data
```

The ignored test `reloc_matches_the_reference` compares that grown
`sn.bin` with the Python tool's: set `YETI_RELOC_REF` to its
`script-rebuild` output (every line of `script-strings` with `x`
appended), decompressed.

`fuzz/` has `lzss`, `xtx` (pak walk and rebuild, texture decoding
and encoding), `script` (parse, listing, rebuild) and `text` (export, translate, apply
in both modes) targets for [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz)
(needs a nightly toolchain); see [`criware`](../../codecs/criware/) for the pack
targets and the AddressSanitizer DLL on Windows.

## Command line

```sh
vntools yeti list    "<game>/data/sys.cpk"
vntools yeti extract "<game>/data/sys.cpk" --output extracted/sys
vntools yeti extract "<game>/data/bg.cpk"  --output extracted/bg --ids 0-40,100
vntools yeti pack    "<game>/data/sys.cpk" extracted/sys --output sys.cpk
vntools yeti images  "<game>/data" --output png
vntools yeti images-pack "<game>/data/sys.cpk" png --output sys.cpk
vntools yeti extract "<game>/data/sys.cpk" --output extracted/sys --png
vntools yeti bin-png extracted/sys --output png/sys
vntools yeti xtx     "<game>/data/font48.xtx" --output font48.png --split
vntools yeti audio   "<game>/data" --output audio
vntools yeti disasm  "<game>/data/sn.bin" --output listing
vntools yeti text export     "<game>/data/sn.bin" --output po --lang es
vntools yeti text import-txt "<game>/data/sn.bin" python-text --output po --lang es
vntools yeti text check      "<game>/data/sn.bin" po --charmap charmap.txt
vntools yeti text apply      "<game>/data/sn.bin" po --charmap charmap.txt --output sn.bin
```

`extract` writes each member decompressed as `<id>.bin` (the packs have
no names). `pack` takes the original pack and a folder of `<id>.bin` or
`<id>.hca` files and replaces the members that differ, compressing again
with LZSS those that had it.

`images` writes every texture of `bg`, `bgs` and `sys.cpk` (or of one
pack) as PNG in `<output>/<pack>/`, named after the member and its pak
entries (`00012_003.png`; other leaves as `.bin`), with several members
at a time (`--workers`), `--resume` after an interruption and `--ids` to
add some members to an earlier run. `_images.json` records whether each
member was LZSS and the SHA-1 of each PNG, as the Python tool writes it.
`images-pack` takes the original pack and that folder (or the whole
output folder) and writes a copy with the textures whose PNG changed,
each in its original format and size: DXT5 re-encodes only the 4×4
blocks that changed, the same bytes as the Python tool. Nothing is
written if a PNG has the wrong size or cannot be read.
`extract --png` writes members holding textures as their leaves instead,
and `bin-png` converts `.bin` files already extracted. `xtx --split`
writes each channel of `font48.xtx` (a glyph sheet in each) as a grey
picture. `disasm` writes a listing of each script of `sn.bin` as
`<NNN>.txt`, the same text as the Python tool's `script-strings --listing`.
`text export` writes one PO file per script with text (323), `<NNN>.po`,
each message keyed `<NNN>:<n>` with the original as `msgid`: messages,
speakers' names and choices, and the speaker of each message.
`text apply` writes `sn.bin` again, compressed with Yeti LZSS, with the
translations in Shift-JIS (through a character map of a patched font if
one is given): texts may grow, and the jumps after them and the headers'
entry points are moved; with `--fixed` every text keeps its size instead,
padded with spaces or cut. Script 000 (the debug menu) is always written
that way. Stale translations, characters Shift-JIS lacks, cut texts and
changed `%` codes (`%N` breaks lines) are reported by `text check` and
`text apply`; the first two keep the original. `text import-txt` turns
the Python tool's text folder (`<NNN>.txt`, `ID|0xADDRESS|TEXT`) into PO
files with its texts as translations.
`audio` copies the HCA files and converts them to WAV when
vgmstream-cli is on the PATH or next to `vntools` (`--no-wav` to skip).
