# MPEG-1 movies

What the `mpeg1` crate implements of ISO 11172, parts 1 to 3, and how it
compares with another decoder.

| | |
|---|---|
| **Test movie** | `TITLE.DAT` (48 MB), the opening of 果てしなく青い、この空の下で…。 |
| **Video** | 640×480 at 29.97 fps, 5531 pictures: 312 I, 1540 P and 3679 B, in 312 groups of `I B B P B B …` |
| **Sound** | Layer II, 44.1 kHz stereo at 192 kbit/s |

**What is where**

| Part | Section |
|---|---|
| the file: packs and packets | [Program stream](#program-stream-psrs-) |
| video, step by step | [Units](#units) → [Macroblocks](#macroblocks) → [Motion vectors](#motion-vectors) → [Coefficients](#coefficients) → [IDCT](#idct) → [Display order](#display-order) |
| sound, step by step | [Frame](#frame) → [Allocation](#allocation) → [Scale factors](#scale-factors) → [Samples and synthesis](#samples-and-synthesis) |
| results | [video](#compared-with-ffmpeg), [sound](#compared-with-ffmpeg-1), [Robustness](#robustness) |

* [Program stream (`ps.rs`)](#program-stream-psrs-)
* [Video (`video/`)](#video-video-)
* [Audio, Layer II (`audio/`)](#audio-layer-ii-audio-)
* [Robustness](#robustness)

## Program stream (`ps.rs`) ✅

A sequence of start codes `00 00 01 xx`:

| Code | Unit |
|---|---|
| `BA` | Pack header: `0010`, SCR (33 bits with markers), mux rate (22 bits, × 50 bytes/s) |
| `BB` | System header (skipped) |
| `BC`–`FF` | Packet: `u16` length, then for streams other than `BE` (padding) and `BF` (private 2): up to 16 `FF` stuffing bytes, an optional STD buffer field (`01…`, 2 bytes), then `0010` + PTS (5 bytes), `0011` + PTS + DTS (10 bytes) or `0F` |
| `B9` | End of the stream |

Audio streams are `C0`–`DF`, video `E0`–`EF`. The decoders take each
stream's payloads joined in file order.

## Video (`video/`) ✅

### Units

The stream is cut at picture (`00`), sequence header (`B3`), group of
pictures (`B8`) and sequence end (`B7`) start codes. Slices (`01`–`AF`)
and user data or extensions (`B2`, `B5`, ignored) belong to the picture
before them.

* **Sequence header**: width, height (12 bits each), aspect (4), frame
  rate code (4), bit rate (18, units of 400 bit/s), marker, VBV size
  (10), constrained flag, then optionally a 64-byte intra matrix and a
  non-intra matrix, in zigzag order. Default intra matrix as in the
  standard; non-intra is all 16.
* **GOP**: time code (25 bits), `closed_gop`, `broken_link`. With a
  broken link, B pictures are dropped until the next I or P.
* **Picture**: temporal reference (10), type (3: 1 I, 2 P, 3 B; D is
  rejected), VBV delay (16), and for P and B `full_pel_forward` +
  `forward_f_code` (3), for B the backward pair.
* **Slice**: the start code's last byte is the macroblock row + 1;
  quantizer scale (5), `extra_information` bytes while a 1 bit leads.

### Macroblocks

Address increment (table B.1, with stuffing and the escape for +33),
type (B.2a–c: quant, forward, backward, pattern, intra), quantizer scale
if *quant*, motion vectors, coded block pattern (B.3; intra macroblocks
code all six blocks). Blocks are 4 luma (8×8 in a 16×16 square) then
Cb, Cr. A slice ends when only zero bits are left before the next start
code.

* **Skipped** macroblocks (an increment above 1): in P, a copy of the
  reference at the same place, and the motion vector predictor is reset;
  in B, the previous macroblock's prediction (same directions and
  vectors) is repeated.
* **P without motion compensation**: zero vector, predictor reset.
* **Intra** resets both vector predictors; **non-intra** and skipped
  macroblocks reset the DC predictors to 128 (× 8 = 1024).

### Motion vectors

`motion_code` (B.4) with its sign bit, then `r_size = f_code − 1` bits
of `motion_r` when the code is not zero: `delta = ((|code| − 1) << r_size
| r) + 1`, signed. The vector is predictor + delta wrapped into
`[−16·2^r_size, 16·2^r_size − 1]`; with `full_pel` it counts whole
pixels and is doubled. Luma uses it in half pixels (`>> 1` whole, `& 1`
half); chroma uses `vector / 2` (rounded towards zero) in the same way.
Half-pixel positions average 2 samples `(a + b + 1) >> 1` or 4 samples
`(a + b + c + d + 2) >> 2`; bidirectional prediction averages the two
predictions `(f + b + 1) >> 1`. Positions outside the picture repeat its
edge.

### Coefficients

Intra DC: size (B.5a luma, B.5b chroma), then that many bits as a
difference (values below `2^(size−1)` are negative), added to the
predictor of its component; the coefficient is predictor × 8. The other
coefficients use table B.5c–f (`dct_coeff_next`; the first coefficient
of a non-intra block reads `1s` as run 0, level 1), `10` ends a block,
`000001` escapes to a 6-bit run and an 8-bit level (`00` + 8 bits for
128…255, `80` + 8 bits for −256…−129). Levels are placed in zigzag
order and dequantized:

* intra: `level × 2 × qscale × W / 16`
* non-intra: `(2·level + sign) × qscale × W / 16`

rounded towards zero, made odd towards zero when even (mismatch
control), and clamped to −2048…2047.

### IDCT

MPEG-1 only bounds the IDCT's error (IEEE 1180), so decoders differ in
the last bit. The crate uses the integer algorithm of the IJG's
`jrevdct.c` (Loeffler–Ligtenberg–Moschytz, 13-bit constants, rows first
with 2 extra bits kept in 16-bit values, columns with a final `/ 8`); a
unit test runs the IEEE 1180 accuracy loop on it. Output is clamped to
0…255 (intra) or added to the prediction and clamped.

### Display order

I and P pictures are held back: each one shows the previous I or P. B
pictures are shown at once. The last I or P comes out at the end of the
stream. B pictures without two references (the start of an open GOP)
are dropped.

### Compared with FFmpeg

FFmpeg 9.1 with `-idct int` (the same IDCT algorithm) gives the same
first 40 frames bit for bit. Over the whole movie, 790 192 of
2 548 684 800 samples (0.031 %) differ, by at most 2; the worst frame is
at 75.4 dB PSNR. The differences start as isolated ±1 pixels, the mark
of IDCT rounding, and P and B pictures carry them until the next I
picture. 🔶 Their likely source: FFmpeg's version of `jrevdct` has
separate paths for sparse blocks, and a product constant rounded on its
own can differ by one from the sum the full algorithm uses (for example
round(0.785694958 × 8192) = 6436, against 9633 − 3196 = 6437); FFmpeg's
code is not read here, only its output.

The opening of サマー・ラディッシュ・バケーション！！ Ver1.1
(`summer_op.mpg`, 129 MB, 3721 pictures at 8 Mbit/s) gives the same
picture: 631 071 of 1 714 636 800 samples (0.037 %) differ, by at most 2,
worst frame 76.4 dB.

The three movies of CROSS†CHANNEL, WillPlus edition (`ccop_a.dat`,
`ccop_b.dat`, `ED.dat`: 800×600 at 30 fps, 48 kHz stereo Layer II at
192 kbit/s), against FFmpeg 8.1.2 with the same options:

| Movie | Pictures | Samples that differ | Worst frame |
|---|---|---|---|
| `ccop_a.dat` | 2 579 (144 I, 717 P, 1 718 B) | 428 586 of 1 856 880 000 (0.023 %), by at most 2 | 81.4 dB |
| `ccop_b.dat` | 120 (8 I, 36 P, 76 B) | 11 329 of 86 400 000 (0.013 %), by at most 2 | 80.3 dB |
| `ED.dat` | 8 384 (466 I, 2 330 P, 5 588 B) | 1 037 115 of 6 036 480 000 (0.017 %), by at most 2 | 79.1 dB |

The seven movies of マジこい！ (`Movie\*.mpg`, 44.1 kHz stereo Layer II;
`Opening.mpg` is 1280×720 at 29.97 fps, the endings 800×600 at 30 fps),
in the same way:

| Movie | Pictures | Samples that differ | Worst frame |
|---|---|---|---|
| `Opening.mpg` | 2 730 (167 I, 779 P, 1 784 B) | 1 171 059 of 3 773 952 000 (0.031 %), by at most 2 | 78.8 dB |
| `Ending_01.mpg` | 4 361 (243 I, 1 212 P, 2 906 B) | 472 478 of 3 139 920 000 (0.015 %), by at most 2 | 81.5 dB |
| `Ending_02.mpg` | the same | 576 869 (0.018 %), by at most 2 | 81.4 dB |
| `Ending_03.mpg` | the same | 510 239 (0.016 %), by at most 2 | 82.7 dB |
| `Ending_04.mpg` | the same | 559 895 (0.018 %), by at most 2 | 81.9 dB |
| `Ending_05.mpg` | the same | 561 052 (0.018 %), by at most 2 | 81.1 dB |
| `Ending_06.mpg` | 3 786 (212 I, 1 058 P, 2 516 B) | 498 988 of 2 725 920 000 (0.018 %), by at most 2 | 81.1 dB |

The six `.mpg` of グリザイアの果実 (members of `movie.int`, 1024×576, stereo
Layer II at 192 kbit/s; `grisaia_pv.mpg` at 29.97 fps, the others at 30),
in the same way:

| Movie | Pictures | Samples that differ | Worst frame |
|---|---|---|---|
| `grisaia_pv.mpg` | 2 398 (142 I, 674 P, 1 582 B) | 552 659 of 2 121 596 928 (0.026 %), by at most 2 | 79.2 dB |
| `amane_cm.mpg` | 450 (25 I, 126 P, 299 B) | 126 805 of 398 131 200 (0.032 %), by at most 2 | 79.3 dB |
| `makina_cm.mpg` | 450 (27 I, 127 P, 296 B) | 139 964 (0.035 %), by at most 2 | 77.3 dB |
| `michiru_cm.mpg` | 450 (26 I, 126 P, 298 B) | 117 279 (0.029 %), by at most 2 | 79.7 dB |
| `sachi_cm.mpg` | 450 (26 I, 126 P, 298 B) | 153 998 (0.039 %), by at most 2 | 78.7 dB |
| `yumiko_cm.mpg` | 450 (29 I, 129 P, 292 B) | 123 427 (0.031 %), by at most 2 | 79.9 dB |

The two `.mpg` of 大図書館の羊飼い (members of `data02890.arc`, 1280×720 at
24 fps and 12 Mbit/s, stereo Layer II at 192 kbit/s), in the same way:

| Movie | Pictures | Samples that differ | Worst frame |
|---|---|---|---|
| `movie.mpg` | 2 640 (155 I, 744 P, 1 741 B) | 1 568 615 of 3 649 536 000 (0.043 %), by at most 2 | 77.4 dB |
| `mvop.mpg` | 2 479 (140 I, 693 P, 1 646 B) | 1 826 617 of 3 426 969 600 (0.053 %), by at most 2 | 73.1 dB |

## Audio, Layer II (`audio/`) ✅

### Frame

A 32-bit header (`FFF` sync, ID 1, layer, protection, bit rate index,
sample rate index, padding, private, mode, mode extension, copyright,
original, emphasis), a CRC (16 bits) if protected, then the audio data.
A frame is `144 × bit_rate / sample_rate` bytes, + 1 with padding, and
gives 1152 samples per channel. Free format (bit rate 0) is not
supported.

### Allocation

The table (3-B.2a–d) depends on the bit rate per channel and the sample
rate: a for 56–80 kbit/s (and up at 48 kHz), b for 96 kbit/s and up at
44.1 or 32 kHz, c for 32–48 kbit/s at 44.1 or 48 kHz, d for those at
32 kHz. Tables a and b cover 27 and 30 subbands, c and d 8 and 12. Each
subband reads `nbal` bits (4, 3 or 2) per channel, once for both above
the joint stereo bound (`(mode_extension + 1) × 4`). The value picks a
quantization class (3-B.4):

| Levels | 3 | 5 | 7 | 9 | 15 | 31 | … | 65535 |
|---|---|---|---|---|---|---|---|---|
| Bits | 5 (grouped) | 7 (grouped) | 3 | 10 (grouped) | 4 | 5 | … | 16 |

Grouped codes hold three samples in base *levels*.

### Scale factors

For each allocated subband and channel, a 2-bit selection, then 3, 2 or
1 six-bit indices (selection 0: three; 1: the first serves two thirds;
2: one for all; 3: the second serves two thirds). Index `i` is
`2^(1 − i/3)`; each serves four of the twelve granules.

### Samples and synthesis

Twelve granules of three samples per subband. A code `c` with `n` levels
is `(2c + 1 − n) / n` × its scale factor; above the joint stereo bound
both channels share the codes but use their own scale factors.

Synthesis (ISO 11172-3, figure 3-A.2), per channel and 32 subband
samples: shift `V` (1024 values) by 64, `V[i] = Σ N[i][k] S[k]` with
`N[i][k] = cos((16 + i)(2k + 1)π / 64)`, then
`out[j] = Σ_{i<8} V[128i + j] D[64i + j] + V[128i + 96 + j] D[64i + 32 + j]`.
The window `D` (table 3-B.3) is stored as integers `D[i] × 65536`; it
satisfies `D[512 − i] = −D[i]` except at multiples of 64, which a test
checks.

### Compared with FFmpeg

FFmpeg's `mp2float` decoder gives the same 16 277 760 samples (7065
frames); the largest difference is 7.6·10⁻⁶ (a quarter of a 16-bit
step), RMS 2.1·10⁻⁷.
For `summer_op.mpg`, 10 950 912 samples: at most 7.7·10⁻⁷, RMS 1.3·10⁻⁷.
For CROSS†CHANNEL's movies: `ccop_a.dat` 8 252 928 samples, at most
5.8·10⁻⁷, RMS 1.1·10⁻⁷; `ccop_b.dat` 384 768 samples, identical;
`ED.dat` 26 830 080 samples, at most 7.6·10⁻⁷, RMS 1.3·10⁻⁷.
For マジこい！'s: `Opening.mpg` (256 kbit/s) 8 036 352 samples, at most
8.3·10⁻⁷, RMS 1.6·10⁻⁷; `Ending_01` to `Ending_05` (128 kbit/s)
12 821 760 samples each, at most 7.8·10⁻⁷, RMS 1.2·10⁻⁷; `Ending_06`
(256 kbit/s) 11 132 928 samples, at most 8.7·10⁻⁷, RMS 1.5·10⁻⁷.
For グリザイアの果実's: `grisaia_pv` 7 681 536 samples, `amane_cm` and
`makina_cm` 1 440 000 (these three at 48 kHz), `michiru_cm`, `sachi_cm` and
`yumiko_cm` 1 324 800 (44.1 kHz); at most 8.7·10⁻⁷, RMS 1.4·10⁻⁷. The sound
of four of them goes past full scale (up to 1.13), so it is clipped in
16 bits; `mp2float` has to be asked for, as FFmpeg's default decoder gives
16-bit samples.
For 大図書館の羊飼い's (48 kHz): `movie.mpg` 10 561 536 samples, `mvop.mpg`
9 916 416; at most 8.3·10⁻⁷, RMS 1.4·10⁻⁷; both go past full scale (up to
1.27). FFmpeg gives two frames more (4 608 samples) at the end of `movie.mpg`:
the file has 14 332 bytes after its end code, a repeat of those 256 KiB
before, and FFmpeg reads them as well.

## Robustness

Damaged streams give errors, never panics: the bit reader returns zeros
past the end and flags it, macroblock and coefficient positions are
checked, and slices end at the first all-zero tail.
`tests/robustness.rs` and the cargo-fuzz targets (`demux`, `video`,
`audio`) found one crash, now fixed: a free-format audio header with
padding gave a 1-byte frame.
