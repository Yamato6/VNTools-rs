//! The LZSS variant shared by images (`Lz_Unpack`, `0x432210`) and
//! scripts.
//!
//! A flag byte covers the next eight items, least significant bit first:
//! `1` copies one literal byte, `0` reads a little-endian `u16` `w` and
//! copies `(w & 0xF) + 3` bytes from `w >> 4` bytes back in the output
//! (the copy may overlap). Decoding stops when the output is full.

use thiserror::Error;

/// Errors produced while unpacking.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum LzError {
    #[error("input ends after {produced} of {expected} bytes")]
    Truncated { produced: usize, expected: usize },
    #[error("back-reference of {distance} bytes at output position {position}")]
    BadDistance { distance: usize, position: usize },
}

/// Unpacks `input` into exactly `size` bytes.
pub fn unpack(input: &[u8], size: usize) -> Result<Vec<u8>, LzError> {
    // Each flag byte and its eight 2-byte references give at most 144
    // bytes, so a size beyond 9 × the input can only end in `Truncated`:
    // do not reserve it up front.
    let mut out = Vec::with_capacity(size.min(input.len().saturating_mul(9)));
    let mut src = 0;
    let truncated = |out: &Vec<u8>| LzError::Truncated {
        produced: out.len(),
        expected: size,
    };
    while out.len() < size {
        let &flags = input.get(src).ok_or_else(|| truncated(&out))?;
        src += 1;
        for bit in 0..8 {
            if out.len() >= size {
                break;
            }
            if flags & (1 << bit) != 0 {
                let &b = input.get(src).ok_or_else(|| truncated(&out))?;
                src += 1;
                out.push(b);
            } else {
                let pair = input.get(src..src + 2).ok_or_else(|| truncated(&out))?;
                src += 2;
                let word = u16::from_le_bytes([pair[0], pair[1]]) as usize;
                let distance = word >> 4;
                let length = ((word & 0xF) + 3).min(size - out.len());
                if distance == 0 || distance > out.len() {
                    return Err(LzError::BadDistance {
                        distance,
                        position: out.len(),
                    });
                }
                let start = out.len() - distance;
                for i in 0..length {
                    out.push(out[start + i]);
                }
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literals_and_overlapping_copy() {
        // 2 literals "ab", then copy 5 bytes from 2 back: "ababa".
        let word: u16 = (2 << 4) | (5 - 3);
        let input = [0b0000_0011, b'a', b'b', word as u8, (word >> 8) as u8];
        assert_eq!(unpack(&input, 7).unwrap(), b"abababa");
    }

    #[test]
    fn errors_instead_of_panics() {
        assert!(matches!(
            unpack(&[0x00, 0x10, 0x00], 4),
            Err(LzError::BadDistance { .. })
        ));
        assert!(matches!(
            unpack(&[0xFF, b'a'], 4),
            Err(LzError::Truncated { .. })
        ));
    }
}
