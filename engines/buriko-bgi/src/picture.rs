//! The pictures of the engine: raw ones, with a header and their pixels, and
//! CompressedBG ones (`cbg.rs`).

use thiserror::Error;

use crate::cbg;

/// Size, depth, flag and 8 zeros.
const RAW_HEADER_SIZE: usize = 16;
/// Larger pictures are refused (the largest shipped ones have under 10
/// million pixels).
pub const MAX_PIXELS: u64 = 1 << 28;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum PictureError {
    #[error("not a BGI picture")]
    NotPicture,
    #[error("the picture is cut short")]
    Truncated,
    #[error("wrong checksum of the picture's table")]
    Checksum,
    #[error("the picture's data is not valid")]
    BadCode,
    #[error("{0} bits per pixel are not supported")]
    BadDepth(u32),
    #[error("scrambled pictures (flag 1) are not supported")]
    Scrambled,
    #[error("the picture is too large")]
    TooLarge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PictureInfo {
    pub width: u32,
    pub height: u32,
    /// Bits per pixel: 8, 24 or 32.
    pub bits: u32,
}

impl PictureInfo {
    /// From the start of a picture of either kind (0x18 bytes).
    pub fn read(data: &[u8]) -> Option<PictureInfo> {
        cbg::info(data).or_else(|| raw_header(data).map(|(info, _)| info))
    }
}

/// A picture's pixels, from the top line down.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    /// Bytes per pixel: 1 (grey), 3 (RGB) or 4 (RGBA).
    pub channels: usize,
    pub pixels: Vec<u8>,
}

impl Picture {
    /// Reads a picture of either kind, without its DSC layer.
    pub fn decode(data: &[u8]) -> Result<Picture, PictureError> {
        if data.starts_with(cbg::MAGIC) {
            return cbg::decode(data);
        }
        let (info, scrambled) = raw_header(data).ok_or(PictureError::NotPicture)?;
        if scrambled {
            return Err(PictureError::Scrambled);
        }
        let channels = info.bits as usize / 8;
        let size = info.width as usize * info.height as usize * channels;
        let pixels = data[RAW_HEADER_SIZE..]
            .get(..size)
            .ok_or(PictureError::Truncated)?;
        Ok(Picture {
            width: info.width,
            height: info.height,
            channels,
            pixels: swap_red_and_blue(pixels, channels),
        })
    }

    /// The picture as a raw one.
    ///
    /// # Panics
    ///
    /// If `pixels` or `channels` do not agree with the rest.
    pub fn to_raw(&self) -> Result<Vec<u8>, PictureError> {
        assert!(matches!(self.channels, 1 | 3 | 4));
        let size = self.width as usize * self.height as usize * self.channels;
        assert_eq!(self.pixels.len(), size);
        let side = |n: u32| match i16::try_from(n) {
            Ok(n) if n > 0 => Ok(n.to_le_bytes()),
            _ => Err(PictureError::TooLarge),
        };
        let mut out = Vec::with_capacity(RAW_HEADER_SIZE + size);
        out.extend(side(self.width)?);
        out.extend(side(self.height)?);
        out.extend([self.channels as u8 * 8, 0]);
        out.resize(RAW_HEADER_SIZE, 0);
        out.extend(swap_red_and_blue(&self.pixels, self.channels));
        Ok(out)
    }
}

fn swap_red_and_blue(pixels: &[u8], channels: usize) -> Vec<u8> {
    let mut pixels = pixels.to_vec();
    if channels >= 3 {
        pixels.chunks_exact_mut(channels).for_each(|p| p.swap(0, 2));
    }
    pixels
}

/// Raw pictures have no magic, only a header with few valid values. Also
/// returns the flag.
fn raw_header(data: &[u8]) -> Option<(PictureInfo, bool)> {
    let header = data.get(..RAW_HEADER_SIZE)?;
    let number = |at: usize| i16::from_le_bytes([header[at], header[at + 1]]);
    let side = |at: usize| u32::try_from(number(at)).ok().filter(|&n| n > 0);
    let info = PictureInfo {
        width: side(0)?,
        height: side(2)?,
        bits: u32::try_from(number(4)).ok()?,
    };
    let valid = matches!(info.bits, 8 | 24 | 32)
        && matches!(number(6), 0 | 1)
        && header[8..].iter().all(|&b| b == 0);
    valid.then_some((info, number(6) == 1))
}

/// Whether this looks like the start of a raw picture.
pub(crate) fn is_raw(data: &[u8]) -> bool {
    raw_header(data).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_pictures_read_back() {
        for channels in [1, 3, 4] {
            let picture = Picture {
                width: 3,
                height: 2,
                channels,
                pixels: (0..6 * channels as u8).collect(),
            };
            let mut raw = picture.to_raw().unwrap();
            let bits = channels as u32 * 8;
            let info = PictureInfo {
                width: 3,
                height: 2,
                bits,
            };
            assert_eq!(PictureInfo::read(&raw), Some(info));
            assert_eq!(Picture::decode(&raw), Ok(picture));
            let short = &raw[..raw.len() - 1];
            assert_eq!(Picture::decode(short), Err(PictureError::Truncated));
            raw[6] = 1;
            assert_eq!(Picture::decode(&raw), Err(PictureError::Scrambled));
        }
    }

    #[test]
    fn raw_pixels_are_bgr() {
        let picture = Picture {
            width: 1,
            height: 1,
            channels: 4,
            pixels: vec![1, 2, 3, 4],
        };
        let raw = picture.to_raw().unwrap();
        assert_eq!(raw[..8], [1, 0, 1, 0, 32, 0, 0, 0]);
        assert_eq!(raw[16..], [3, 2, 1, 4]);
    }

    #[test]
    fn sizes_must_fit_the_header() {
        let mut picture = Picture {
            width: 0x8000,
            height: 1,
            channels: 1,
            pixels: vec![0; 0x8000],
        };
        assert_eq!(picture.to_raw(), Err(PictureError::TooLarge));
        picture.width = 0;
        picture.pixels.clear();
        assert_eq!(picture.to_raw(), Err(PictureError::TooLarge));
    }
}
