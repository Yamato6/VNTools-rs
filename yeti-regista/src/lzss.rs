//! Yeti's LZSS (`sn.bin`, the members of `sys.cpk`).
//!
//! ```text
//! u32 decompressed size
//! blocks: a flags byte, then 8 items, low bit first
//!   bit 1: one literal byte
//!   bit 0: u16 info; length 3 + ((info & 0x0F00) >> 8),
//!          position ((info & 0xF000) >> 4) | (info & 0xFF)
//! ```
//!
//! The position is in a 4 KiB ring that starts 18 bytes before the output:
//! a reference at output offset `op` copies from `op - ((op - 18 - pos) &
//! 0xFFF)`; bytes before the start of the output read as zero.

use std::collections::HashMap;

use thiserror::Error;

const WINDOW: usize = 0x1000;
const MIN_MATCH: usize = 3;
const MAX_MATCH: usize = 18;
/// Earlier positions tried per 3-byte prefix when compressing.
const CHAIN: usize = 8;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum LzssError {
    #[error("the LZSS data is truncated")]
    Truncated,
    #[error("LZSS claims {0} bytes, more than its size allows")]
    TooLarge(u32),
    #[error("data over 4 GiB cannot be compressed")]
    InputTooLarge,
}

/// Decompresses. Input that ends early leaves the rest of the output zero,
/// as the engine's decoder does; a reference cut in half is an error.
pub fn decode(data: &[u8]) -> Result<Vec<u8>, LzssError> {
    let head = data.get(..4).ok_or(LzssError::Truncated)?;
    let size = u32::from_le_bytes(head.try_into().unwrap());
    // A block of 17 bytes gives at most 8 * 18 = 144: no real stream grows
    // more than 9 times.
    if u64::from(size) > 9 * data.len() as u64 {
        return Err(LzssError::TooLarge(size));
    }
    let size = size as usize;
    let mut out = vec![0u8; size];
    let (mut ip, mut op) = (4, 0);
    while op < size && ip < data.len() {
        let mut flags = data[ip];
        ip += 1;
        for _ in 0..8 {
            if op >= size || ip >= data.len() {
                break;
            }
            if flags & 1 != 0 {
                out[op] = data[ip];
                ip += 1;
                op += 1;
            } else {
                let pair = data.get(ip..ip + 2).ok_or(LzssError::Truncated)?;
                let info = usize::from(u16::from_le_bytes([pair[0], pair[1]]));
                ip += 2;
                let length = MIN_MATCH + ((info & 0x0F00) >> 8);
                let position = ((info & 0xF000) >> 4) | (info & 0xFF);
                let distance = op.wrapping_sub(18).wrapping_sub(position) & (WINDOW - 1);
                for _ in 0..length {
                    // A distance of 0, or one before the start, reads zero.
                    out[op] = if distance > 0 && distance <= op {
                        out[op - distance]
                    } else {
                        0
                    };
                    op += 1;
                    if op >= size {
                        break;
                    }
                }
            }
            flags >>= 1;
        }
    }
    Ok(out)
}

/// Up to [`CHAIN`] recent positions of one 3-byte prefix, oldest first.
#[derive(Default)]
struct Chain {
    positions: [usize; CHAIN],
    len: usize,
}

impl Chain {
    fn push(&mut self, position: usize) {
        if self.len == CHAIN {
            self.positions.copy_within(1.., 0);
            self.positions[CHAIN - 1] = position;
        } else {
            self.positions[self.len] = position;
            self.len += 1;
        }
    }
}

fn prefix(data: &[u8], at: usize) -> u32 {
    u32::from(data[at]) | u32::from(data[at + 1]) << 8 | u32::from(data[at + 2]) << 16
}

/// Compresses: at each byte, the longest match among a run of the previous
/// byte and the last 8 places with the same 3 bytes (newest first, first
/// longest wins). This is the Python VNTools' encoder, so both give the
/// same bytes; the game's own files were made by another one.
pub fn encode(data: &[u8]) -> Result<Vec<u8>, LzssError> {
    let n = data.len();
    let size = u32::try_from(n).map_err(|_| LzssError::InputTooLarge)?;
    let mut out = Vec::with_capacity(n + n / 8 + 8);
    out.extend_from_slice(&size.to_le_bytes());
    let mut heads: HashMap<u32, Chain> = HashMap::new();
    let mut i = 0;
    while i < n {
        let flag_at = out.len();
        out.push(0);
        let mut flags = 0u8;
        for bit in 0..8 {
            if i >= n {
                break;
            }
            let mut best_len = 0;
            let mut best_pos = 0;
            let limit = MAX_MATCH.min(n - i);
            if limit >= MIN_MATCH {
                // A run of the previous byte (zero padding and the like).
                if i > 0 && data[i - 1] == data[i] {
                    let c = data[i];
                    best_len = data[i..i + limit].iter().take_while(|&&b| b == c).count();
                    best_pos = i - 1;
                }
                if let Some(chain) = heads.get(&prefix(data, i)) {
                    for &j in chain.positions[..chain.len].iter().rev() {
                        if i - j >= WINDOW || best_len == limit {
                            break;
                        }
                        let mut k = MIN_MATCH;
                        while k < limit && data[j + k] == data[i + k] {
                            k += 1;
                        }
                        if k > best_len {
                            best_len = k;
                            best_pos = j;
                        }
                    }
                }
            }
            let step = if best_len >= MIN_MATCH {
                let position = best_pos.wrapping_sub(18) & (WINDOW - 1);
                let info =
                    ((position & 0xF00) << 4) | ((best_len - MIN_MATCH) << 8) | (position & 0xFF);
                out.extend_from_slice(&(info as u16).to_le_bytes());
                best_len
            } else {
                flags |= 1 << bit;
                out.push(data[i]);
                1
            };
            for p in i..(i + step).min(n.saturating_sub(2)) {
                heads.entry(prefix(data, p)).or_default().push(p);
            }
            i += step;
        }
        out[flag_at] = flags;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn samples() -> Vec<Vec<u8>> {
        let mut text = Vec::new();
        for i in 0..2000u32 {
            text.extend_from_slice(format!("line {} of {}\n", i % 37, i % 11).as_bytes());
        }
        let noise: Vec<u8> = (0..5000u32)
            .map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8)
            .collect();
        vec![
            Vec::new(),
            b"a".to_vec(),
            b"ab".to_vec(),
            b"abc".to_vec(),
            vec![0; 10_000],
            text,
            noise,
        ]
    }

    #[test]
    fn round_trip() {
        for data in samples() {
            let packed = encode(&data).unwrap();
            assert_eq!(decode(&packed).unwrap(), data);
        }
    }

    #[test]
    fn references_before_the_start_read_zero() {
        // Flags 0: a reference first; position 0xFEE gives distance 0 at op 0.
        let data = [5, 0, 0, 0, 0x00, 0xEE, 0xF2];
        assert_eq!(decode(&data).unwrap(), vec![0; 5]);
    }

    #[test]
    fn bad_streams_are_errors() {
        assert_eq!(decode(&[1, 0]), Err(LzssError::Truncated));
        assert_eq!(decode(&[9, 0, 0, 0, 0x00, 0x01]), Err(LzssError::Truncated));
        assert!(matches!(
            decode(&[0xFF, 0xFF, 0xFF, 0x7F, 0]),
            Err(LzssError::TooLarge(_))
        ));
        // A stream that ends early leaves zeros.
        assert_eq!(decode(&[4, 0, 0, 0, 0xFF, b'x']).unwrap(), b"x\0\0\0");
    }
}
