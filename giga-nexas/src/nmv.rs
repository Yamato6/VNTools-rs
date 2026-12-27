//! `.nmv` effect animations: timed frames. マジこい！ has none; this follows
//! the Python tool, which was made for its sequel.

use crate::reader::{FormatError, Reader};

/// The version whose frames are pairs of JPEG pictures.
pub const JPEG_VERSION: u16 = 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame<'a> {
    /// Milliseconds from the start.
    pub time: u32,
    pub data: &'a [u8],
}

impl<'a> Frame<'a> {
    /// The colour and the transparency (grey) JPEG of a frame of a
    /// [`JPEG_VERSION`] file.
    pub fn jpegs(&self) -> Result<(&'a [u8], &'a [u8]), FormatError> {
        let mut reader = Reader::new(self.data, 0);
        let len = reader.u32()? as usize;
        let alpha = reader.bytes(len)?;
        Ok((reader.rest(), alpha))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Nmv<'a> {
    /// Only 4 is understood; 0 and 3 use another codec.
    pub version: u16,
    pub width: u32,
    pub height: u32,
    pub pixel_bytes: u8,
    pub frames: Vec<Frame<'a>>,
}

impl<'a> Nmv<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Self, FormatError> {
        if data.get(2..6) != Some(b"GraF") {
            return Err(FormatError::BadMagic(".nmv"));
        }
        let version = u16::from_le_bytes([data[0], data[1]]);
        let mut reader = Reader::new(data, 6);
        let (width, height) = (reader.u32()?, reader.u32()?);
        let pixel_bytes = reader.bytes(1)?[0];
        let mut frames = Vec::new();
        while !reader.rest().is_empty() {
            let mut time = 0;
            if !frames.is_empty() {
                let at = reader.position;
                if reader.bytes(4)? != b"GraK" {
                    return Err(FormatError::Invalid(format!("no frame at {at:#x}")));
                }
                time = reader.u32()?;
            }
            let len = reader.u32()? as usize;
            let data = reader.bytes(len)?;
            frames.push(Frame { time, data });
        }
        Ok(Self {
            version,
            width,
            height,
            pixel_bytes,
            frames,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_and_their_jpegs() {
        let mut data = b"\x04\0GraF\x02\0\0\0\x03\0\0\0\x04".to_vec();
        data.extend(b"\x09\0\0\0\x02\0\0\0aaccc");
        data.extend(b"GraK\x21\0\0\0\x05\0\0\0\x00\0\0\0c");
        let nmv = Nmv::parse(&data).unwrap();
        assert_eq!((nmv.version, nmv.width, nmv.height), (4, 2, 3));
        assert_eq!(nmv.pixel_bytes, 4);
        assert_eq!(nmv.frames.len(), 2);
        assert_eq!(nmv.frames[0].jpegs().unwrap(), (&b"ccc"[..], &b"aa"[..]));
        assert_eq!(nmv.frames[1].time, 0x21);
        assert_eq!(nmv.frames[1].jpegs().unwrap(), (&b"c"[..], &b""[..]));
        assert!(Nmv::parse(&data[..data.len() - 1]).is_err());
        data[24 + 4] = b'X';
        assert!(Nmv::parse(&data).is_err());
        assert!(Nmv::parse(b"RIFF").is_err());
    }
}
