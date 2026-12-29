//! The byte-oriented LZ used for pack indexes and compressed members.
//!
//! Reversed from `FileSystem.mod` `FUN_10001000` (the decoder) and
//! `FUN_10001080` (its caller for members, which reads a `u32` unpacked size
//! first). The stream is a sequence of tokens:
//!
//! ```text
//! 0x00..=0x7F  n        literal run: copy the next n + 1 bytes
//! 0x80..=0xFF  b0 b1    match: w = b0 << 8 | b1
//!                         length   = ((w >> 10) & 0x1E) + 2   (2..=32, even)
//!                         distance = (w & 0x7FF) + 1           (1..=2048)
//! ```
//!
//! Bit 10 of `w` is ignored by the mask, so a match length is always even.
//! Decoding stops as soon as the requested size is reached; the engine cuts
//! the last token short if it would overrun.

use thiserror::Error;

/// Errors produced while decoding a stream.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum LzError {
    #[error("stream ends after {produced} of {size} bytes")]
    Truncated { produced: usize, size: usize },
    #[error("match at output byte {at} reaches {distance} bytes back")]
    BadDistance { at: usize, distance: usize },
}

/// Decodes `size` bytes from `src`. Returns the output and the number of
/// input bytes consumed.
pub fn decompress(src: &[u8], size: usize) -> Result<(Vec<u8>, usize), LzError> {
    // A token makes at most 16 bytes per input byte (a 2-byte match of 32),
    // so a stated size beyond that is never reached: do not reserve it.
    let mut out = Vec::with_capacity(size.min(src.len().saturating_mul(16)));
    let mut i = 0;
    let truncated = |produced| LzError::Truncated { produced, size };
    while out.len() < size {
        let b0 = *src.get(i).ok_or_else(|| truncated(out.len()))?;
        if b0 & 0x80 != 0 {
            let b1 = *src.get(i + 1).ok_or_else(|| truncated(out.len()))?;
            i += 2;
            let w = u16::from_be_bytes([b0, b1]);
            let len = usize::from((w >> 10) & 0x1E) + 2;
            let distance = usize::from(w & 0x7FF) + 1;
            if distance > out.len() {
                return Err(LzError::BadDistance {
                    at: out.len(),
                    distance,
                });
            }
            let start = out.len() - distance;
            for k in 0..len.min(size - out.len()) {
                out.push(out[start + k]);
            }
        } else {
            let len = usize::from(b0) + 1;
            let run = src
                .get(i + 1..i + 1 + len)
                .ok_or_else(|| truncated(out.len()))?;
            i += 1 + len;
            out.extend_from_slice(&run[..len.min(size - out.len())]);
        }
    }
    Ok((out, i))
}

/// Encodes `data` so that [`decompress`] returns it. Greedy, with a hash
/// chain over the 2 KiB window; it does not try to match the engine's
/// original encoder byte for byte.
pub fn compress(data: &[u8]) -> Vec<u8> {
    const WINDOW: usize = 2048;
    const MAX_LEN: usize = 32;
    const MAX_CHAIN: usize = 64;
    let mut out = Vec::with_capacity(data.len() + data.len() / 64 + 2);
    let mut head = vec![usize::MAX; 1 << 16];
    let mut prev = vec![usize::MAX; data.len()];
    let hash = |p: usize| (usize::from(data[p]) << 8 | usize::from(data[p + 1])) & 0xFFFF;
    let mut literals: Vec<u8> = Vec::new();
    let flush = |out: &mut Vec<u8>, literals: &mut Vec<u8>| {
        for chunk in literals.chunks(128) {
            out.push((chunk.len() - 1) as u8);
            out.extend_from_slice(chunk);
        }
        literals.clear();
    };
    let mut pos = 0;
    let mut inserted = 0;
    while pos < data.len() {
        let mut best = (0, 0);
        if pos + 2 <= data.len() {
            let mut cand = head[hash(pos)];
            let mut chain = 0;
            while cand != usize::MAX && pos - cand <= WINDOW && chain < MAX_CHAIN {
                let limit = MAX_LEN.min(data.len() - pos);
                let mut n = 0;
                while n < limit && data[cand + n] == data[pos + n] {
                    n += 1;
                }
                let n = n & !1;
                if n > best.0 {
                    best = (n, pos - cand);
                    if n == limit {
                        break;
                    }
                }
                cand = prev[cand];
                chain += 1;
            }
        }
        // A match may run past the end of the data only if the decoder is
        // told the exact size, which it always is; keep matches inside.
        let step = if best.0 >= 2 {
            flush(&mut out, &mut literals);
            let w = 0x8000 | ((best.0 - 2) << 10) as u16 | (best.1 - 1) as u16;
            out.extend_from_slice(&w.to_be_bytes());
            best.0
        } else {
            literals.push(data[pos]);
            1
        };
        pos += step;
        while inserted < pos && inserted + 2 <= data.len() {
            let h = hash(inserted);
            prev[inserted] = head[h];
            head[h] = inserted;
            inserted += 1;
        }
    }
    flush(&mut out, &mut literals);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literal_and_match() {
        // "ab" literal, then a match of 4 bytes 2 back: "ababab".
        let src = [0x01, b'a', b'b', 0x88, 0x01];
        let (out, used) = decompress(&src, 6).unwrap();
        assert_eq!(out, b"ababab");
        assert_eq!(used, 5);
    }

    #[test]
    fn last_token_is_cut_short() {
        let src = [0x03, b'a', b'b', b'c', b'd'];
        assert_eq!(decompress(&src, 2).unwrap(), (b"ab".to_vec(), 5));
    }

    #[test]
    fn errors_instead_of_panics() {
        assert_eq!(
            decompress(&[0x80, 0x00], 2),
            Err(LzError::BadDistance { at: 0, distance: 1 })
        );
        assert_eq!(
            decompress(&[0x05, 1, 2], 6),
            Err(LzError::Truncated {
                produced: 0,
                size: 6
            })
        );
        // A huge stated size fails on the stream, without reserving it.
        assert_eq!(
            decompress(&[0x00, 7], u32::MAX as usize),
            Err(LzError::Truncated {
                produced: 1,
                size: u32::MAX as usize
            })
        );
    }

    #[test]
    fn round_trip() {
        let mut data = Vec::new();
        for i in 0..20_000u32 {
            data.push((i % 251) as u8 ^ (i / 97) as u8);
            if i % 7 == 0 {
                data.extend_from_slice(b"repeat repeat");
            }
        }
        for len in [0, 1, 2, 3, 33, data.len()] {
            let packed = compress(&data[..len]);
            let (out, used) = decompress(&packed, len).unwrap();
            assert_eq!(out, &data[..len]);
            assert_eq!(used, packed.len());
        }
    }
}
