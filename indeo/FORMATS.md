# AVI, Indeo Video 5 and Microsoft ADPCM

Notes for the `indeo` crate. The video notes were checked on Pure Mail's
opening movie (`MOVIE/PM01S_I5.AVI`, 320 × 240, and `MOVIE/PM01L_I5.AVI`,
640 × 480): every frame of both decodes to exactly the same pixels as
FFmpeg's decoder.

## AVI

A RIFF file of type `AVI `. What the reader uses:

* `LIST hdrl` → one `LIST strl` per stream, each with `strh` (type
  `vids`/`auds`, `dwScale` at 20, `dwRate` at 24) and `strf`
  (`BITMAPINFOHEADER` for video: width at 4, height at 8, compression
  FourCC at 16; `WAVEFORMATEX` for sound).
* `LIST movi` → chunks `NNdc`/`NNdb` (video frame of stream `NN`) and
  `NNwb` (sound), possibly grouped in `LIST rec `. OpenDML files continue
  in further `RIFF AVIX` blocks with their own `movi`.

The `idx1` index is ignored: walking `movi` gives the same order and
copes with broken indexes. An empty video chunk means "show the previous
frame again".

Pure Mail's movies: `IV50` video at 15 fps (1351 frames, 90 s) and 16-bit
stereo PCM at 44 100 Hz, interleaved.

Imouto de Ikou's `OPEN.avi`: `IV50` video, 640 × 480 at 12 fps (1102
frames, 91.8 s), and Microsoft ADPCM sound (format 2), stereo at 44 100
Hz in blocks of 2048 bytes. Frames 1, 2 and 1099..1101 are inter frames
(types 3, 1, 3, 1, 3); every other frame is a key frame.

## Microsoft ADPCM (format 2)

`WAVEFORMATEX` is followed by `cbSize` (at 16) bytes of extension:
`wSamplesPerBlock` (2036 in `OPEN.avi`), `wNumCoef` (7) and that many
`(c1, c2)` predictor pairs, scaled by 256: (256, 0), (512, −256), (0, 0),
(192, 64), (240, 0), (460, −208), (392, −232).

The sound is a run of `nBlockAlign`-byte blocks; the last may be shorter.
A block holds, for each channel in turn: the predictor index (byte), then
the step, the newest sample and the oldest sample (`i16` each, one field
for every channel before the next field). The oldest sample is output
first, then the newest. Then the 4-bit codes follow, high nibble first,
alternating between the channels. For a code `n` (signed):

```
sample = clamp((s1 × c1 + s2 × c2) / 256 + n × step)   // division toward zero
s2 = s1; s1 = sample
step = max(16, step × ADAPT[n as unsigned] / 256)
ADAPT = 230 230 230 230 307 409 512 614 768 614 512 409 307 230 230 230
```

Dividing with a shift (rounding down) gives wrong samples from the first
negative prediction on. Decoded this way, `OPEN.avi`'s 8 099 208 samples
equal FFmpeg's (`adpcm_ms`).

## Indeo Video 5 (`IV50`)

### Bit reading

Bytes are read from their least significant bit. A field of *n* bits read
in one go has its first bit as bit 0 of the value. Several headers and
every tile are padded to a byte boundary.

Huffman codes are the exception: their bits are read one by one and form
the code from its most significant end (see *Codebooks*).

### Frame

```
start code      5   0x1F
frame type      3   0 key (intra), 1 inter, 2 inter scalable,
                    3 inter not used as reference, 4 null (repeat)
frame number    8
[GOP header]        key frames only
flags           8   (not on null frames)
  & 0x01  header size        24
  & 0x10  checksum           16
  & 0x20  extension          bytes: len 8, data, … until len = 0
  & 0x40  macroblock codebook (else the default)
unknown         3
align
bands: plane Y, then plane V, then plane U; each its band(s) in order
```

Flag `0x80` means every band header carries its size; flag `0x08` makes
the first band code a quantizer delta for every macroblock.

### GOP header

```
flags           8
  & 0x01  header size        16
  & 0x20  lock word          32
  & 0x40  tile size          2   → 64 << n (otherwise one tile per band)
luma bands      2   → n·3 + 1   (1, or 4 for a scalable plane)
chroma bands    1   → n·3 + 1
picture size    4   index into the size table; 15: height 13, width 13
                    (flag 0x02, YV12 pictures, is not supported)
per band of Y, then per band of the chroma planes:
  half-pel        1
  mb size         1   0: twice the block size, 1: same as the block
  block size      1   0: 8, 1: 4
  extended info   1   must be 0
  end marker      2   must be 0
[flags & 0x08: 3 zero bits, 1 bit, 24-bit transparency colour if set]
align, 23 unknown bits, 1 bit: extension (16-bit words while bit 15 set)
align
```

Size table: 640×480, 320×240, 160×120, 704×480, 352×240, 352×288,
176×144, 240×180, 640×240, 704×240, 80×60, 88×72.

Chroma planes are a quarter of the luma width and height (rounded up):
YUV 4:1:0. Pure Mail: one band per plane, luma blocks 8×8 in 16×16
macroblocks, chroma blocks 4×4 in 4×4 macroblocks, one tile, all frames
intra.

### Band

```
flags           8
  & 0x01  empty band
  & 0x02  inherit motion / macroblock type from the first band
  & 0x04  quantizer deltas present
  & 0x08  inherit the deltas from the first band
  & 0x10  run/value corrections: count 8, then count pairs of 8-bit symbols
  & 0x20  extension (aligned)
  & 0x40  run/value map 3 (otherwise map 8)
  & 0x80  block codebook (otherwise the default)
[band size 24, when frame flag 0x80: bytes from the band's first byte]
checksum flag 1, checksum 16
global quantizer 5
align
tiles
align
```

A correction swaps two symbols of the chosen map for this band only
(including which one is end of block or escape).

### Tile

```
empty           1   nothing coded: keep the previous picture
size            1 bit; if set 8 bits, 255 meaning 24 more; then align.
                    Bytes from the tile's first bit to its end.
macroblock info, align
blocks, align
```

Macroblock info, per macroblock in raster order (key frames):

```
empty           1   must be 0 in key frames
cbp             1 bit per block (4 blocks if mb ≠ block size, else 1)
quantizer delta when deltas are present and not inherited, and the
                macroblock has coded blocks (or frame flag 0x08 on the
                first band): a macroblock-codebook symbol mapped
                0, 1, 2, 3, 4 … → 0, +1, −1, +2, −2 …
```

Bands after the first take inherited values from the macroblock at the
same index of the first band's tile, so their grids must match.

Blocks of a macroblock are top left, top right, bottom left, bottom
right. Block *k* is coded when bit *k* of the cbp is set.

### Block

Symbols from the band's block codebook, until end of block:

* the map's **end of block** symbol ends the block;
* the **escape** symbol is followed by three more symbols: run − 1, low 6
  bits and high bits of the value (mapped like the quantizer delta);
* any other symbol gives (run, value) from the run/value map.

The position starts at −1 and advances by the run; it indexes the
zigzag scan (8×8 or 4×4). Each value is dequantized:

```
q   = base[coefficient] × scale[quantizer] >> 8
val = val × q + sign(val) × ((q ^ 1) − 1) / 2      when q > 1
```

with the quantizer `clamp(global + delta, 0, 23)`, and base and scale
picked for intra or inter blocks.

In intra blocks the DC coefficient is a difference: a running sum, reset
at the start of each tile, gives the real value. A block that is not
coded (in an intra macroblock) is filled with that running DC: every
pixel `(dc + 1) >> 1`.

### Inverse transform

Coded blocks go through a 2D inverse slant transform: first the columns
(without rounding; empty columns stay zero), then the rows, halving each
result with `(x + 1) >> 1`. The 8-point and 4-point slant transforms are
butterflies plus two fixed "reflections" computed with shifts; see
`src/transform.rs`.

The result is a signed value around 128: the pixel is
`clamp(value + 128, 0, 255)`.

### Tables

`src/tables.rs` holds the fixed tables, read from Intel's
`ir50_32.dll` 5.10 (R.5.10.15.2.55) with `tools/extract_tables.py`:

* 8 + 8 predefined Huffman codebooks (macroblock and block). A codebook is
  a list of rows: row *i* is *i* one bits, a zero (except on the last
  row) and `rows[i]` bits of index. Explicit codebooks in the stream are
  the same list: 4-bit row count, 4 bits per row.
* 9 run/value maps. In the DLL each is: number of runs, the number of
  levels of each run, and for each of the 256 symbols its position when
  the pairs are listed run by run with values from −n to +n. Run 0 has
  two entries: end of block, then escape.
* Dequantization: 5 pairs (inter, intra) of 8×8 base matrices (one for a
  single-band plane, four for the bands of a scalable plane) and a pair of
  4×4 ones, with a scale table of 24 entries for each.

### Not supported yet

Inter frames (motion compensation), scalable (multi-band) planes,
transparency. Pure Mail does not use them; Imouto de Ikou's `OPEN.avi`
has five inter frames (see *AVI* above), so its frame 1 stops the
decoder.
