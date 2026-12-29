//! `.fil` transition masks: a size and one grey byte per pixel.

use crate::reader::{FormatError, Reader};

/// A grey picture, one byte per pixel, rows from the top.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mask {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl Mask {
    pub fn parse(data: &[u8]) -> Result<Self, FormatError> {
        let mut reader = Reader::new(data, 0);
        let (width, height) = (reader.u32()?, reader.u32()?);
        let pixels = reader.rest();
        if u64::from(width) * u64::from(height) != pixels.len() as u64 {
            return Err(FormatError::Invalid(format!(
                "a {width}x{height} mask with {} pixels",
                pixels.len()
            )));
        }
        Ok(Self {
            width,
            height,
            pixels: pixels.to_vec(),
        })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(8 + self.pixels.len());
        out.extend(self.width.to_le_bytes());
        out.extend(self.height.to_le_bytes());
        out.extend(&self.pixels);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mask_round_trips() {
        let data = [2, 0, 0, 0, 1, 0, 0, 0, 7, 255];
        let mask = Mask::parse(&data).unwrap();
        assert_eq!((mask.width, mask.height), (2, 1));
        assert_eq!(mask.pixels, [7, 255]);
        assert_eq!(mask.to_bytes(), data);
    }

    #[test]
    fn wrong_sizes_are_refused() {
        assert!(Mask::parse(&[1, 0, 0, 0]).is_err());
        assert!(Mask::parse(&[2, 0, 0, 0, 1, 0, 0, 0, 7]).is_err());
        assert!(Mask::parse(&[255; 16]).is_err());
    }
}
