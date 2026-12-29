//! Variable-length codes of MPEG-1 video (ISO 11172-2, annex B), written
//! as bit strings and expanded into direct lookup tables.

use std::sync::OnceLock;

use crate::bits::Bits;

/// A lookup table indexed by the next `bits` bits.
pub(crate) struct Vlc {
    bits: u32,
    /// `(value, code length)`; length 0 marks an invalid code.
    table: Vec<(u16, u8)>,
}

impl Vlc {
    fn build(entries: &[(&str, u16)]) -> Self {
        let codes: Vec<(u32, u32, u16)> = entries
            .iter()
            .map(|&(code, value)| {
                let digits: Vec<u32> = code
                    .chars()
                    .filter(|c| !c.is_whitespace())
                    .map(|c| u32::from(c == '1'))
                    .collect();
                let bits = digits.iter().fold(0, |acc, d| acc << 1 | d);
                (bits, digits.len() as u32, value)
            })
            .collect();
        let max = codes.iter().map(|c| c.1).max().unwrap_or(1);
        let mut table = vec![(0, 0); 1 << max];
        for &(bits, len, value) in &codes {
            let shift = max - len;
            let first = (bits << shift) as usize;
            for slot in &mut table[first..first + (1 << shift)] {
                assert_eq!(slot.1, 0, "codes overlap");
                *slot = (value, len as u8);
            }
        }
        Self { bits: max, table }
    }

    /// Decodes one value, or `None` for a bit pattern with no code.
    pub fn decode(&self, b: &mut Bits) -> Option<u16> {
        let (value, len) = self.table[b.peek(self.bits) as usize];
        if len == 0 {
            return None;
        }
        b.skip(u32::from(len));
        Some(value)
    }

    #[cfg(test)]
    fn coverage(&self) -> f64 {
        self.table.iter().filter(|e| e.1 != 0).count() as f64 / self.table.len() as f64
    }
}

/// `macroblock_address_increment` values above 33.
pub(crate) const MB_STUFFING: u16 = 34;
pub(crate) const MB_ESCAPE: u16 = 35;

/// Table B.1.
pub(crate) fn mb_address_increment() -> &'static Vlc {
    static T: OnceLock<Vlc> = OnceLock::new();
    T.get_or_init(|| {
        Vlc::build(&[
            ("1", 1),
            ("011", 2),
            ("010", 3),
            ("0011", 4),
            ("0010", 5),
            ("00011", 6),
            ("00010", 7),
            ("0000111", 8),
            ("0000110", 9),
            ("00001011", 10),
            ("00001010", 11),
            ("00001001", 12),
            ("00001000", 13),
            ("00000111", 14),
            ("00000110", 15),
            ("0000010111", 16),
            ("0000010110", 17),
            ("0000010101", 18),
            ("0000010100", 19),
            ("0000010011", 20),
            ("0000010010", 21),
            ("00000100011", 22),
            ("00000100010", 23),
            ("00000100001", 24),
            ("00000100000", 25),
            ("00000011111", 26),
            ("00000011110", 27),
            ("00000011101", 28),
            ("00000011100", 29),
            ("00000011011", 30),
            ("00000011010", 31),
            ("00000011001", 32),
            ("00000011000", 33),
            ("00000001111", MB_STUFFING),
            ("00000001000", MB_ESCAPE),
        ])
    })
}

/// `macroblock_type` flags.
pub(crate) const QUANT: u16 = 1;
pub(crate) const FORWARD: u16 = 2;
pub(crate) const BACKWARD: u16 = 4;
pub(crate) const PATTERN: u16 = 8;
pub(crate) const INTRA: u16 = 16;

/// Table B.2a–c, by picture type (1 I, 2 P, 3 B).
pub(crate) fn mb_type(picture_type: u8) -> &'static Vlc {
    static I: OnceLock<Vlc> = OnceLock::new();
    static P: OnceLock<Vlc> = OnceLock::new();
    static B: OnceLock<Vlc> = OnceLock::new();
    match picture_type {
        1 => I.get_or_init(|| Vlc::build(&[("1", INTRA), ("01", INTRA | QUANT)])),
        2 => P.get_or_init(|| {
            Vlc::build(&[
                ("1", FORWARD | PATTERN),
                ("01", PATTERN),
                ("001", FORWARD),
                ("00011", INTRA),
                ("00010", QUANT | FORWARD | PATTERN),
                ("00001", QUANT | PATTERN),
                ("000001", QUANT | INTRA),
            ])
        }),
        _ => B.get_or_init(|| {
            Vlc::build(&[
                ("10", FORWARD | BACKWARD),
                ("11", FORWARD | BACKWARD | PATTERN),
                ("010", BACKWARD),
                ("011", BACKWARD | PATTERN),
                ("0010", FORWARD),
                ("0011", FORWARD | PATTERN),
                ("00011", INTRA),
                ("00010", QUANT | FORWARD | BACKWARD | PATTERN),
                ("000011", QUANT | FORWARD | PATTERN),
                ("000010", QUANT | BACKWARD | PATTERN),
                ("000001", QUANT | INTRA),
            ])
        }),
    }
}

/// Table B.3: `coded_block_pattern`.
pub(crate) fn coded_block_pattern() -> &'static Vlc {
    static T: OnceLock<Vlc> = OnceLock::new();
    T.get_or_init(|| {
        Vlc::build(&[
            ("111", 60),
            ("1101", 4),
            ("1100", 8),
            ("1011", 16),
            ("1010", 32),
            ("10011", 12),
            ("10010", 48),
            ("10001", 20),
            ("10000", 40),
            ("01111", 28),
            ("01110", 44),
            ("01101", 52),
            ("01100", 56),
            ("01011", 1),
            ("01010", 61),
            ("01001", 2),
            ("01000", 62),
            ("001111", 24),
            ("001110", 36),
            ("001101", 3),
            ("001100", 63),
            ("0010111", 5),
            ("0010110", 9),
            ("0010101", 17),
            ("0010100", 33),
            ("0010011", 6),
            ("0010010", 10),
            ("0010001", 18),
            ("0010000", 34),
            ("00011111", 7),
            ("00011110", 11),
            ("00011101", 19),
            ("00011100", 35),
            ("00011011", 13),
            ("00011010", 49),
            ("00011001", 21),
            ("00011000", 41),
            ("00010111", 14),
            ("00010110", 50),
            ("00010101", 22),
            ("00010100", 42),
            ("00010011", 15),
            ("00010010", 51),
            ("00010001", 23),
            ("00010000", 43),
            ("00001111", 25),
            ("00001110", 37),
            ("00001101", 26),
            ("00001100", 38),
            ("00001011", 29),
            ("00001010", 45),
            ("00001001", 53),
            ("00001000", 57),
            ("00000111", 30),
            ("00000110", 46),
            ("00000101", 54),
            ("00000100", 58),
            ("000000111", 31),
            ("000000110", 47),
            ("000000101", 55),
            ("000000100", 59),
            ("000000011", 27),
            ("000000010", 39),
        ])
    })
}

/// Table B.4: `motion_code` magnitude; the sign bit follows the code.
pub(crate) fn motion_code() -> &'static Vlc {
    static T: OnceLock<Vlc> = OnceLock::new();
    T.get_or_init(|| {
        Vlc::build(&[
            ("1", 0),
            ("01", 1),
            ("001", 2),
            ("0001", 3),
            ("000011", 4),
            ("0000101", 5),
            ("0000100", 6),
            ("0000011", 7),
            ("000001011", 8),
            ("000001010", 9),
            ("000001001", 10),
            ("0000010001", 11),
            ("0000010000", 12),
            ("0000001111", 13),
            ("0000001110", 14),
            ("0000001101", 15),
            ("0000001100", 16),
        ])
    })
}

/// Table B.5a: `dct_dc_size_luminance`.
pub(crate) fn dc_size_luma() -> &'static Vlc {
    static T: OnceLock<Vlc> = OnceLock::new();
    T.get_or_init(|| {
        Vlc::build(&[
            ("100", 0),
            ("00", 1),
            ("01", 2),
            ("101", 3),
            ("110", 4),
            ("1110", 5),
            ("11110", 6),
            ("111110", 7),
            ("1111110", 8),
        ])
    })
}

/// Table B.5b: `dct_dc_size_chrominance`.
pub(crate) fn dc_size_chroma() -> &'static Vlc {
    static T: OnceLock<Vlc> = OnceLock::new();
    T.get_or_init(|| {
        Vlc::build(&[
            ("00", 0),
            ("01", 1),
            ("10", 2),
            ("110", 3),
            ("1110", 4),
            ("11110", 5),
            ("111110", 6),
            ("1111110", 7),
            ("11111110", 8),
        ])
    })
}

/// Values of [`dct_coefficient`] that are not `run << 8 | level`.
pub(crate) const DCT_EOB: u16 = 0xFFFF;
pub(crate) const DCT_ESCAPE: u16 = 0xFFFE;

const fn rl(run: u16, level: u16) -> u16 {
    run << 8 | level
}

/// Tables B.5c–f: `dct_coeff_next` as `run << 8 | level`, without the sign
/// bit that follows. `dct_coeff_first` differs only in reading `1s` as
/// run 0, level 1, which the caller handles.
pub(crate) fn dct_coefficient() -> &'static Vlc {
    static T: OnceLock<Vlc> = OnceLock::new();
    T.get_or_init(|| {
        Vlc::build(&[
            ("10", DCT_EOB),
            ("11", rl(0, 1)),
            ("011", rl(1, 1)),
            ("0100", rl(0, 2)),
            ("0101", rl(2, 1)),
            ("00101", rl(0, 3)),
            ("00111", rl(3, 1)),
            ("00110", rl(4, 1)),
            ("000110", rl(1, 2)),
            ("000111", rl(5, 1)),
            ("000101", rl(6, 1)),
            ("000100", rl(7, 1)),
            ("0000110", rl(0, 4)),
            ("0000100", rl(2, 2)),
            ("0000111", rl(8, 1)),
            ("0000101", rl(9, 1)),
            ("000001", DCT_ESCAPE),
            ("00100110", rl(0, 5)),
            ("00100001", rl(0, 6)),
            ("00100101", rl(1, 3)),
            ("00100100", rl(3, 2)),
            ("00100111", rl(10, 1)),
            ("00100011", rl(11, 1)),
            ("00100010", rl(12, 1)),
            ("00100000", rl(13, 1)),
            ("0000001010", rl(0, 7)),
            ("0000001100", rl(1, 4)),
            ("0000001011", rl(2, 3)),
            ("0000001111", rl(4, 2)),
            ("0000001001", rl(5, 2)),
            ("0000001110", rl(14, 1)),
            ("0000001101", rl(15, 1)),
            ("0000001000", rl(16, 1)),
            ("000000011101", rl(0, 8)),
            ("000000011000", rl(0, 9)),
            ("000000010011", rl(0, 10)),
            ("000000010000", rl(0, 11)),
            ("000000011011", rl(1, 5)),
            ("000000010100", rl(2, 4)),
            ("000000011100", rl(3, 3)),
            ("000000010010", rl(4, 3)),
            ("000000011110", rl(6, 2)),
            ("000000010101", rl(7, 2)),
            ("000000010001", rl(8, 2)),
            ("000000011111", rl(17, 1)),
            ("000000011010", rl(18, 1)),
            ("000000011001", rl(19, 1)),
            ("000000010111", rl(20, 1)),
            ("000000010110", rl(21, 1)),
            ("0000000011010", rl(0, 12)),
            ("0000000011001", rl(0, 13)),
            ("0000000011000", rl(0, 14)),
            ("0000000010111", rl(0, 15)),
            ("0000000010110", rl(1, 6)),
            ("0000000010101", rl(1, 7)),
            ("0000000010100", rl(2, 5)),
            ("0000000010011", rl(3, 4)),
            ("0000000010010", rl(5, 3)),
            ("0000000010001", rl(9, 2)),
            ("0000000010000", rl(10, 2)),
            ("0000000011111", rl(22, 1)),
            ("0000000011110", rl(23, 1)),
            ("0000000011101", rl(24, 1)),
            ("0000000011100", rl(25, 1)),
            ("0000000011011", rl(26, 1)),
            ("00000000011111", rl(0, 16)),
            ("00000000011110", rl(0, 17)),
            ("00000000011101", rl(0, 18)),
            ("00000000011100", rl(0, 19)),
            ("00000000011011", rl(0, 20)),
            ("00000000011010", rl(0, 21)),
            ("00000000011001", rl(0, 22)),
            ("00000000011000", rl(0, 23)),
            ("00000000010111", rl(0, 24)),
            ("00000000010110", rl(0, 25)),
            ("00000000010101", rl(0, 26)),
            ("00000000010100", rl(0, 27)),
            ("00000000010011", rl(0, 28)),
            ("00000000010010", rl(0, 29)),
            ("00000000010001", rl(0, 30)),
            ("00000000010000", rl(0, 31)),
            ("000000000011000", rl(0, 32)),
            ("000000000010111", rl(0, 33)),
            ("000000000010110", rl(0, 34)),
            ("000000000010101", rl(0, 35)),
            ("000000000010100", rl(0, 36)),
            ("000000000010011", rl(0, 37)),
            ("000000000010010", rl(0, 38)),
            ("000000000010001", rl(0, 39)),
            ("000000000010000", rl(0, 40)),
            ("000000000011111", rl(1, 8)),
            ("000000000011110", rl(1, 9)),
            ("000000000011101", rl(1, 10)),
            ("000000000011100", rl(1, 11)),
            ("000000000011011", rl(1, 12)),
            ("000000000011010", rl(1, 13)),
            ("000000000011001", rl(1, 14)),
            ("0000000000010011", rl(1, 15)),
            ("0000000000010010", rl(1, 16)),
            ("0000000000010001", rl(1, 17)),
            ("0000000000010000", rl(1, 18)),
            ("0000000000010100", rl(6, 3)),
            ("0000000000011010", rl(11, 2)),
            ("0000000000011001", rl(12, 2)),
            ("0000000000011000", rl(13, 2)),
            ("0000000000010111", rl(14, 2)),
            ("0000000000010110", rl(15, 2)),
            ("0000000000010101", rl(16, 2)),
            ("0000000000011111", rl(27, 1)),
            ("0000000000011110", rl(28, 1)),
            ("0000000000011101", rl(29, 1)),
            ("0000000000011100", rl(30, 1)),
            ("0000000000011011", rl(31, 1)),
        ])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_are_prefix_free_and_complete() {
        // Building asserts that no two codes overlap. The fill shows how
        // much of the code space each table uses: the only gaps are the
        // all-zero prefixes that would imitate a start code.
        let fill = |v: &Vlc| v.coverage();
        assert_eq!(fill(mb_type(1)), 0.75);
        assert_eq!(fill(mb_type(2)), 1.0 - 1.0 / 64.0);
        assert_eq!(fill(mb_type(3)), 1.0 - 1.0 / 64.0);
        assert_eq!(fill(dc_size_luma()), 1.0 - 1.0 / 128.0);
        assert_eq!(fill(dc_size_chroma()), 1.0 - 1.0 / 256.0);
        assert_eq!(fill(coded_block_pattern()), 1.0 - 1.0 / 256.0);
        // 2^-16 is the free all-zero prefix; the rest are reserved codes.
        assert!(fill(dct_coefficient()) > 0.999);
        // Every cbp from 1 to 63 appears once.
        let mut seen = [false; 64];
        for &(v, len) in &coded_block_pattern().table {
            if len != 0 {
                seen[v as usize] = true;
            }
        }
        assert!(seen[1..].iter().all(|&s| s) && !seen[0]);
    }

    #[test]
    fn decodes_a_motion_code() {
        let mut b = Bits::new(&[0b0000_0111, 0b0000_0000]);
        assert_eq!(motion_code().decode(&mut b), Some(7));
        assert!(b.bit()); // the sign
    }
}
