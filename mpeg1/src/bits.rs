//! Bit reader for MPEG streams: bits are taken from the most significant
//! end of each byte first.
//!
//! Reading past the end gives zero bits and sets [`Bits::overrun`]; the
//! decoders check it, so damaged data ends in an error instead of a panic
//! or an endless loop (zero bits never form a valid code for long).

pub(crate) struct Bits<'a> {
    data: &'a [u8],
    /// Position in bits.
    pos: usize,
}

impl<'a> Bits<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    /// The next `n` bits (at most 32) without moving.
    pub fn peek(&self, n: u32) -> u32 {
        debug_assert!(n <= 32);
        if n == 0 {
            return 0;
        }
        let byte = self.pos >> 3;
        let mut word = 0u64;
        for i in 0..5 {
            let b = self.data.get(byte + i).copied().unwrap_or(0);
            word = (word << 8) | u64::from(b);
        }
        let shift = 40 - (self.pos & 7) as u32 - n;
        ((word >> shift) & ((1u64 << n) - 1)) as u32
    }

    pub fn skip(&mut self, n: u32) {
        self.pos += n as usize;
    }

    pub fn read(&mut self, n: u32) -> u32 {
        let v = self.peek(n);
        self.skip(n);
        v
    }

    pub fn bit(&mut self) -> bool {
        self.read(1) == 1
    }

    /// Whether more bits were read than the data holds.
    pub fn overrun(&self) -> bool {
        self.pos > self.data.len() * 8
    }

    /// Bits left before the end of the data.
    pub fn left(&self) -> usize {
        (self.data.len() * 8).saturating_sub(self.pos)
    }
}

/// Positions of every start code (`00 00 01 xx`) in `data`: the offset of
/// the first zero byte and the code byte.
pub(crate) fn start_codes(data: &[u8]) -> impl Iterator<Item = (usize, u8)> + '_ {
    let mut i = 0;
    std::iter::from_fn(move || {
        while i + 4 <= data.len() {
            if data[i + 2] > 1 {
                i += 3;
            } else if data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 1 {
                let at = i;
                i += 4;
                return Some((at, data[at + 3]));
            } else {
                i += 1;
            }
        }
        None
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_from_the_most_significant_bit() {
        let mut b = Bits::new(&[0b1010_0000, 0xFF]);
        assert!(b.bit());
        assert_eq!(b.read(3), 0b010);
        assert_eq!(b.peek(8), 0b0000_1111);
        assert_eq!(b.read(12), 0xFF);
        assert!(!b.overrun());
        assert_eq!(b.read(4), 0);
        assert!(b.overrun());
    }

    #[test]
    fn finds_start_codes() {
        let data = [0, 0, 1, 0xB3, 9, 0, 0, 0, 1, 0x00, 0, 0, 1];
        let found: Vec<_> = start_codes(&data).collect();
        assert_eq!(found, [(0, 0xB3), (6, 0x00)]);
    }
}
