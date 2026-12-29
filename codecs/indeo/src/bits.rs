//! Bit reader for Indeo streams: bits are taken from the least
//! significant end of each byte first, and a value read in one go keeps
//! its first bit as its lowest bit.

use crate::indeo5::DecodeError;

pub(crate) struct Bits<'a> {
    data: &'a [u8],
    /// Position in bits.
    pos: usize,
}

impl<'a> Bits<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    pub fn bit(&mut self) -> Result<u32, DecodeError> {
        let byte = *self.data.get(self.pos >> 3).ok_or(DecodeError::Truncated)?;
        let bit = (byte >> (self.pos & 7)) & 1;
        self.pos += 1;
        Ok(u32::from(bit))
    }

    /// Reads `n` bits (at most 32), the first one as the lowest.
    pub fn read(&mut self, n: u32) -> Result<u32, DecodeError> {
        let mut value = 0u32;
        let mut done = 0;
        while done < n {
            let byte = *self.data.get(self.pos >> 3).ok_or(DecodeError::Truncated)?;
            let offset = (self.pos & 7) as u32;
            let take = (8 - offset).min(n - done);
            let chunk = (u32::from(byte) >> offset) & ((1 << take) - 1);
            value |= chunk << done;
            done += take;
            self.pos += take as usize;
        }
        Ok(value)
    }

    pub fn skip(&mut self, n: usize) -> Result<(), DecodeError> {
        if self.pos + n > self.data.len() * 8 {
            return Err(DecodeError::Truncated);
        }
        self.pos += n;
        Ok(())
    }

    /// Moves to the next byte boundary.
    pub fn align(&mut self) {
        self.pos = (self.pos + 7) & !7;
    }

    pub fn position(&self) -> usize {
        self.pos
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_low_bits_first() {
        // 0x1f: start code 0x1f in the low five bits, then 0b000.
        let mut b = Bits::new(&[0x1f, 0x81, 0x09, 0x00]);
        assert_eq!(b.read(5).unwrap(), 0x1f);
        assert_eq!(b.read(3).unwrap(), 0);
        assert_eq!(b.read(8).unwrap(), 0x81);
        assert_eq!(b.read(16).unwrap(), 0x0009);
        assert!(b.bit().is_err());
    }

    #[test]
    fn values_span_bytes() {
        let mut b = Bits::new(&[0b1010_0000, 0b0000_0111]);
        b.skip(5).unwrap();
        // bits 5..=10: 1,0,1 then 1,1,1
        assert_eq!(b.read(6).unwrap(), 0b111_101);
        b.align();
        assert_eq!(b.position(), 16);
        assert!(b.bit().is_err());
    }
}
