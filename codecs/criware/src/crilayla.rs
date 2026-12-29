//! CRILAYLA, CRIWARE's LZ compression for `.cpk` members.
//!
//! ```text
//! "CRILAYLA", u32 decompressed size, u32 offset of the stored prefix
//! compressed bitstream, read backwards from the end
//! 0x100 bytes stored as they are (at 0x10 + prefix offset)
//! ```
//!
//! The output is the 0x100 stored bytes followed by the decompressed data,
//! which the bitstream fills from its last byte to its first.

use thiserror::Error;

pub const MAGIC: &[u8; 8] = b"CRILAYLA";
const PREFIX: usize = 0x100;

#[derive(Debug, Error)]
pub enum CrilaylaError {
    #[error("not CRILAYLA data")]
    NotCrilayla,
    #[error("the CRILAYLA data is truncated")]
    Truncated,
    #[error("a CRILAYLA reference points outside the output")]
    BadReference,
    #[error("CRILAYLA claims {0} bytes, more than its size allows")]
    TooLarge(u32),
}

pub fn is_crilayla(data: &[u8]) -> bool {
    data.starts_with(MAGIC)
}

/// Reads bits from the end of the stream towards its start, high bit first.
struct Bits<'a> {
    data: &'a [u8],
    /// Index of the next byte to load (moves down); `None` past the start.
    next: Option<usize>,
    pool: u32,
    left: u32,
}

impl Bits<'_> {
    fn read(&mut self, n: u32) -> Result<u32, CrilaylaError> {
        let mut value = 0;
        let mut got = 0;
        while got < n {
            if self.left == 0 {
                let at = self.next.ok_or(CrilaylaError::Truncated)?;
                self.pool = u32::from(self.data[at]);
                self.next = at.checked_sub(1);
                self.left = 8;
            }
            let take = self.left.min(n - got);
            value = (value << take) | ((self.pool >> (self.left - take)) & ((1 << take) - 1));
            self.left -= take;
            got += take;
        }
        Ok(value)
    }
}

/// Decompresses a CRILAYLA member: the result is 0x100 bytes longer than
/// the size in its header.
pub fn decompress(data: &[u8]) -> Result<Vec<u8>, CrilaylaError> {
    if !is_crilayla(data) {
        return Err(CrilaylaError::NotCrilayla);
    }
    if data.len() < 16 {
        return Err(CrilaylaError::Truncated);
    }
    let size = u32::from_le_bytes(data[8..12].try_into().unwrap());
    let prefix_at = u32::from_le_bytes(data[12..16].try_into().unwrap()) as usize;
    let stored = prefix_at
        .checked_add(0x10)
        .and_then(|start| data.get(start..start.checked_add(PREFIX)?))
        .ok_or(CrilaylaError::Truncated)?;
    // Each input bit gives at most about 32 output bytes (a run of 255s in
    // the length codes), so a larger size cannot be real.
    if u64::from(size) > (data.len() as u64) * 256 {
        return Err(CrilaylaError::TooLarge(size));
    }
    let size = size as usize;
    let mut out = vec![0u8; size + PREFIX];
    out[..PREFIX].copy_from_slice(stored);

    let mut bits = Bits {
        data,
        next: data.len().checked_sub(PREFIX + 1),
        pool: 0,
        left: 0,
    };
    // `cursor` is the next byte to write, going down from the last one.
    let mut cursor = PREFIX + size;
    while cursor > PREFIX {
        if bits.read(1)? == 1 {
            let mut from = cursor - 1 + bits.read(13)? as usize + 3;
            let mut length = 3usize;
            let mut more = true;
            for width in [2, 3, 5, 8] {
                let part = bits.read(width)?;
                length += part as usize;
                if part != (1 << width) - 1 {
                    more = false;
                    break;
                }
            }
            if more {
                loop {
                    let part = bits.read(8)?;
                    length += part as usize;
                    if part != 255 {
                        break;
                    }
                }
            }
            for _ in 0..length {
                if cursor == 0 || from >= out.len() {
                    return Err(CrilaylaError::BadReference);
                }
                cursor -= 1;
                out[cursor] = out[from];
                from = from.wrapping_sub(1);
            }
        } else {
            cursor -= 1;
            out[cursor] = bits.read(8)? as u8;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes bits the way the decompressor reads them: the stream is
    /// stored backwards, high bit first.
    #[derive(Default)]
    struct BitWriter {
        bytes: Vec<u8>,
        bits: u32,
        count: u32,
    }

    impl BitWriter {
        fn put(&mut self, value: u32, n: u32) {
            for i in (0..n).rev() {
                self.bits = (self.bits << 1) | ((value >> i) & 1);
                self.count += 1;
                if self.count == 8 {
                    self.bytes.push(self.bits as u8);
                    self.bits = 0;
                    self.count = 0;
                }
            }
        }

        fn finish(mut self) -> Vec<u8> {
            if self.count > 0 {
                self.bytes.push((self.bits << (8 - self.count)) as u8);
            }
            self.bytes.reverse();
            self.bytes
        }
    }

    fn pack(stream: Vec<u8>, size: u32, prefix: &[u8; PREFIX]) -> Vec<u8> {
        let mut data = MAGIC.to_vec();
        data.extend_from_slice(&size.to_le_bytes());
        data.extend_from_slice(&(stream.len() as u32).to_le_bytes());
        data.extend_from_slice(&stream);
        data.extend_from_slice(prefix);
        data
    }

    #[test]
    fn literals_and_a_reference() {
        // Output (after the prefix) is written from its end: "abcabcabcX"
        // read backwards is X, c, b, a, then a 6-byte copy of "abc" twice.
        let mut w = BitWriter::default();
        for &b in b"Xcba" {
            w.put(0, 1);
            w.put(u32::from(b), 8);
        }
        // Copy 6 bytes starting 3 above the cursor: offset field = 0.
        w.put(1, 1);
        w.put(0, 13);
        w.put(3, 2); // length 3 + 3 (the 2-bit field is full, so a 3-bit one follows)
        w.put(0, 3);
        let prefix = [7u8; PREFIX];
        let data = pack(w.finish(), 10, &prefix);
        let out = decompress(&data).unwrap();
        assert_eq!(&out[..PREFIX], &prefix[..]);
        assert_eq!(&out[PREFIX..], b"abcabcabcX");
    }

    #[test]
    fn long_lengths_use_the_255_runs() {
        let mut w = BitWriter::default();
        w.put(0, 1);
        w.put(u32::from(b'z'), 8);
        // Copy from the byte just written: offset field 0 means 3 above the
        // cursor, so write 3 literals first.
        w.put(0, 1);
        w.put(u32::from(b'z'), 8);
        w.put(0, 1);
        w.put(u32::from(b'z'), 8);
        let total = 3 + 3 + 3 + 7 + 31 + 255 + 255 + 10;
        w.put(1, 1);
        w.put(0, 13);
        w.put(3, 2);
        w.put(7, 3);
        w.put(31, 5);
        w.put(255, 8);
        w.put(255, 8);
        w.put(10, 8);
        let data = pack(w.finish(), total as u32, &[0; PREFIX]);
        let out = decompress(&data).unwrap();
        assert!(out[PREFIX..].iter().all(|&b| b == b'z'));
    }

    #[test]
    fn bad_data_is_an_error() {
        assert!(matches!(
            decompress(b"nope"),
            Err(CrilaylaError::NotCrilayla)
        ));
        let mut w = BitWriter::default();
        w.put(1, 1);
        w.put(0x1FFF, 13);
        w.put(0, 2);
        let data = pack(w.finish(), 4, &[0; PREFIX]);
        assert!(decompress(&data).is_err());
        let data = pack(vec![0; 4], 4, &[0; PREFIX]);
        for len in 0..data.len() {
            let _ = decompress(&data[..len]);
        }
        let mut huge = pack(vec![0; 4], 0, &[0; PREFIX]);
        huge[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(decompress(&huge), Err(CrilaylaError::TooLarge(_))));
    }
}
