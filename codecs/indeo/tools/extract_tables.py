"""Print the fixed Indeo Video 5 tables as Rust, read from Intel's codec.

Usage: python -I extract_tables.py ir50_32.dll > tables.txt

The offsets are those of ir50_32.dll version R.5.10.15.2.55 (Intel Indeo
video 5.10). The output is pasted into ../src/tables.rs; see FORMATS.md
for what each table means.
"""

import struct
import sys

# File offsets in ir50_32.dll R.5.10.15.2.55.
HUFF_MB = 0x8EAA0   # 8 descriptors: u32 rows, u8 xbits[16]
HUFF_BLK = 0x8EB40  # 8 more, same layout
QUANT_BASE = 0x8EBF8  # 6 pairs (inter, intra) of 64-byte matrices
QUANT_SCALE = 0x8EEF8  # 6 pairs (inter, intra) of 24 u32
RV_MAPS = 0x99B70   # 9 maps of 332 bytes

SIZES = (640, 480, 320, 240, 160, 120, 704, 480)


def u32(d, at):
    return struct.unpack_from("<I", d, at)[0]


def check_version(d):
    marker = "R.5.10.15.2.55".encode("utf-16-le")
    if marker not in d:
        sys.exit("not ir50_32.dll R.5.10.15.2.55: the offsets would be wrong")


def huffman(d, at):
    rows = []
    for k in range(8):
        o = at + k * 20
        n = u32(d, o)
        rows.append(list(d[o + 4:o + 4 + n]))
    return rows


def rv_map(d, at):
    """A map: number of runs, levels per run, then for each symbol its
    position when the (run, value) pairs are listed by run, values from
    -n to +n. Run 0 holds end of block (position 0) and escape (1)."""
    runs = u32(d, at)
    counts = list(d[at + 4:at + 4 + runs])
    perm = list(d[at + 76:at + 332])
    pairs = []
    for run, n in enumerate(counts):
        pairs += [(run, v) for v in range(-n, 0)]
        pairs += [(run, v) for v in range(1, n + 1)]
    assert len(pairs) == 256, len(pairs)
    assert sorted(perm) == list(range(256))
    run = [pairs[p][0] for p in perm]
    val = [pairs[p][1] if pairs[p][0] else 0 for p in perm]
    return perm.index(0), perm.index(1), run, val


def rust_list(values, per_line=16):
    lines = []
    for i in range(0, len(values), per_line):
        lines.append("        " + ", ".join(str(v) for v in values[i:i + per_line]) + ",")
    return "\n".join(lines)


def main():
    d = open(sys.argv[1], "rb").read()
    check_version(d)

    for name, at in (("MB_HUFF", HUFF_MB), ("BLK_HUFF", HUFF_BLK)):
        print(f"pub(crate) const {name}: [&[u8]; 8] = [")
        for rows in huffman(d, at):
            print(f"    &{rows},")
        print("];\n")

    print("pub(crate) static RV_MAPS: [RvMap; 9] = [")
    for k in range(9):
        eob, esc, run, val = rv_map(d, RV_MAPS + k * 332)
        print("    RvMap {")
        print(f"        eob: {eob},")
        print(f"        esc: {esc},")
        print("        run: [")
        print(rust_list(run).replace("        ", "            "))
        print("        ],")
        print("        val: [")
        print(rust_list(val).replace("        ", "            "))
        print("        ],")
        print("    },")
    print("];\n")

    names = ["8X8_0", "8X8_1", "8X8_2", "8X8_3", "8X8_4", "4X4"]
    for k, name in enumerate(names):
        size = 16 if name == "4X4" else 64
        for j, kind in enumerate(("INTER", "INTRA")):
            o = QUANT_BASE + (2 * k + j) * 64
            print(f"const BASE_{kind}_{name}: [u16; {size}] = [")
            print(rust_list(list(d[o:o + size]), 8))
            print("];")
            o = QUANT_SCALE + (2 * k + j) * 96
            scale = [u32(d, o + 4 * i) for i in range(24)]
            print(f"const SCALE_{kind}_{name}: [u8; 24] = [")
            print(rust_list(scale, 12))
            print("];")
    print()


if __name__ == "__main__":
    main()
