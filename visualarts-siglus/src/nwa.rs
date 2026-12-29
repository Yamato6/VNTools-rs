//! `.nwa` sound: a header, the place of each block, and the blocks, each with
//! the first sample of every channel and then differences of a few bits. The
//! ones of level -1 are plain samples.

use thiserror::Error;

use crate::u32_at;

const HEADER_SIZE: usize = 0x2C;
/// Two bytes per sample; what a block holds at most is far less.
const MAX_SIZE: usize = 1 << 30;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum NwaError {
    #[error("not a NWA sound")]
    NotNwa,
    #[error("the sound is cut short")]
    CutShort,
}

/// Interleaved samples, as in a WAV file: 8 bits without sign, or 16 with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sound {
    pub channels: u16,
    pub bits: u16,
    pub rate: u32,
    pub samples: Vec<u8>,
}

struct Bits<'a> {
    data: &'a [u8],
    cache: u32,
    count: u32,
}

impl Bits<'_> {
    /// The next bits, lowest first; 13 at most.
    fn take(&mut self, count: u32) -> Result<i32, NwaError> {
        while self.count < count {
            let (&byte, rest) = self.data.split_first().ok_or(NwaError::CutShort)?;
            self.data = rest;
            self.cache |= u32::from(byte) << self.count;
            self.count += 8;
        }
        let value = self.cache & ((1 << count) - 1);
        self.cache >>= count;
        self.count -= count;
        Ok(value as i32)
    }

    /// A difference: its size, moved `shift` bits, and its sign on top.
    fn difference(&mut self, count: u32, shift: u32) -> Result<i32, NwaError> {
        let value = self.take(count)?;
        let sign = 1 << (count - 1);
        let size = (value & (sign - 1)) << shift;
        Ok(if value & sign != 0 { -size } else { size })
    }
}

pub fn decode(file: &[u8]) -> Result<Sound, NwaError> {
    let head = file.get(..HEADER_SIZE).ok_or(NwaError::NotNwa)?;
    let short = |at: usize| u16::from_le_bytes([head[at], head[at + 1]]);
    let field = |at: usize| u32_at(head, at).unwrap_or_default();
    let (channels, bits, rate) = (short(0), short(2), field(4));
    let level = field(8) as i32;
    let has_repeats = field(12) != 0;
    let (blocks, size) = (field(16) as usize, field(20) as usize);
    let (block_samples, last_samples) = (field(32), field(36));
    let is_known = matches!(channels, 1 | 2)
        && matches!(bits, 8 | 16)
        && (1..=192_000).contains(&rate)
        && (-1..=5).contains(&level)
        && size <= MAX_SIZE;
    if !is_known {
        return Err(NwaError::NotNwa);
    }
    let sound = |samples| Sound {
        channels,
        bits,
        rate,
        samples,
    };
    let body = &file[HEADER_SIZE..];
    if level == -1 {
        let samples = body.get(..size).ok_or(NwaError::CutShort)?;
        return Ok(sound(samples.to_vec()));
    }

    let level = level as u32;
    let mut out = Vec::new();
    for block in 0..blocks {
        let start = block.checked_mul(4).and_then(|at| u32_at(body, at));
        let start = start.ok_or(NwaError::CutShort)? as usize;
        let mut data = file.get(start..).ok_or(NwaError::CutShort)?;
        let mut values = [0i32; 2];
        for value in &mut values[..usize::from(channels)] {
            let (first, rest) = data
                .split_at_checked(usize::from(bits / 8))
                .ok_or(NwaError::CutShort)?;
            data = rest;
            *value = match *first {
                [low, high] => i32::from(i16::from_le_bytes([low, high])),
                _ => i32::from(first[0]),
            };
        }
        let mut stream = Bits {
            data,
            cache: 0,
            count: 0,
        };
        let count = if block + 1 == blocks && last_samples > 0 {
            last_samples
        } else {
            block_samples
        };
        let (mut channel, mut repeats) = (0, 0);
        for _ in 0..count {
            if out.len() >= size {
                break;
            }
            let value = &mut values[channel];
            if repeats > 0 {
                repeats -= 1;
            } else {
                match stream.take(3)? {
                    0 if has_repeats => {
                        repeats = stream.take(1)?;
                        if repeats == 1 {
                            repeats = stream.take(2)?;
                            if repeats == 3 {
                                repeats = stream.take(8)?;
                            }
                        }
                    }
                    0 => {}
                    7 if stream.take(1)? == 1 => *value = 0,
                    7 => {
                        *value += if level < 3 {
                            stream.difference(8 - level, 9 + level)?
                        } else {
                            stream.difference(8, 9)?
                        };
                    }
                    class => {
                        let class = class as u32;
                        *value += if level < 3 {
                            stream.difference(5 - level, 2 + class + level)?
                        } else {
                            stream.difference(3 + level, 1 + class)?
                        };
                    }
                }
                *value = i32::from(*value as i16);
            }
            let bytes = (*value as i16).to_le_bytes();
            out.extend_from_slice(&bytes[..usize::from(bits / 8)]);
            if channels == 2 {
                channel ^= 1;
            }
        }
    }
    if out.len() < size {
        return Err(NwaError::CutShort);
    }
    Ok(sound(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One block of `count` samples.
    fn file(
        channels: u16,
        bits: u16,
        level: i32,
        repeats: u32,
        count: u32,
        body: &[u8],
    ) -> Vec<u8> {
        let mut out = [channels.to_le_bytes(), bits.to_le_bytes()].concat();
        let size = count * u32::from(bits / 8);
        let blocks = u32::from(level >= 0);
        let packed = body.len() as u32;
        for field in [
            22050,
            level as u32,
            repeats,
            blocks,
            size,
            packed,
            count,
            512,
            count,
            99,
        ] {
            out.extend(u32::to_le_bytes(field));
        }
        assert_eq!(out.len(), HEADER_SIZE);
        if level >= 0 {
            out.extend((HEADER_SIZE as u32 + 4).to_le_bytes());
        }
        out.extend(body);
        out
    }

    /// Bits from (value, count), lowest first.
    fn bits(items: &[(u32, u32)]) -> Vec<u8> {
        let all = items
            .iter()
            .flat_map(|&(value, count)| (0..count).map(move |i| (value >> i) & 1));
        let all: Vec<u32> = all.collect();
        (all.chunks(8))
            .map(|byte| byte.iter().rev().fold(0, |v, bit| v << 1 | *bit as u8))
            .collect()
    }

    fn samples(sound: &Sound) -> Vec<i16> {
        (sound.samples.chunks_exact(2))
            .map(|b| i16::from_le_bytes([b[0], b[1]]))
            .collect()
    }

    #[test]
    fn plain_samples() {
        let sound = decode(&file(1, 16, -1, 0, 2, &[1, 0, 2, 0, 7])).unwrap();
        assert_eq!((sound.channels, sound.bits, sound.rate), (1, 16, 22050));
        assert_eq!(samples(&sound), [1, 2]);
    }

    #[test]
    fn differences_by_level() {
        // Level 0: none, +3 << 3, -1 << 9, and 0.
        let stream = bits(&[
            (0, 3),
            (1, 3),
            (3, 5),
            (7, 3),
            (0, 1),
            (0x81, 8),
            (7, 3),
            (1, 1),
        ]);
        let data = [&[100, 0][..], &stream].concat();
        let sound = decode(&file(1, 16, 0, 0, 4, &data)).unwrap();
        assert_eq!(samples(&sound), [100, 124, -388, 0]);

        // Level 5: 8 bits, moved 1 + 2.
        let stream = bits(&[(2, 3), (0x7F, 8)]);
        let data = [&[0, 0][..], &stream].concat();
        let sound = decode(&file(1, 16, 5, 0, 1, &data)).unwrap();
        assert_eq!(samples(&sound), [127 << 3]);
    }

    #[test]
    fn stereo_repeats_and_eight_bits() {
        // Four repeats after the one that reads them: three in the 2 bits
        // mean that 8 follow.
        let stream = bits(&[(0, 3), (1, 1), (3, 2), (4, 8), (1, 3), (1, 5)]);
        let data = [&[10, 20][..], &stream].concat();
        let sound = decode(&file(2, 8, 0, 1, 6, &data)).unwrap();
        assert_eq!(sound.samples, [10, 20, 10, 20, 10, 28]);
    }

    #[test]
    fn damaged_sounds_are_errors() {
        assert_eq!(decode(&[0; 20]), Err(NwaError::NotNwa));
        assert_eq!(decode(&[0; 60]), Err(NwaError::NotNwa));
        let good = file(1, 16, 0, 0, 4, &[0; 4]);
        assert!(decode(&good).is_ok());
        for end in HEADER_SIZE..good.len() {
            assert_eq!(decode(&good[..end]), Err(NwaError::CutShort), "{end}");
        }
        let plain = file(1, 16, -1, 0, 4, &[0; 7]);
        assert_eq!(decode(&plain), Err(NwaError::CutShort));
    }
}
