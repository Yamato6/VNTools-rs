//! NVSG pictures: a `hzc1` header, a 32-byte `NVSG` header and the pixels
//! compressed with zlib.

use std::io::{Read, Write};

use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::ZlibEncoder;
use thiserror::Error;

/// Bytes of the `hzc1` header: magic, unpacked size, size of the next header.
pub const HZC1_SIZE: usize = 12;
/// Bytes of the `NVSG` header.
pub const NVSG_SIZE: usize = 32;
/// Unpacked pictures larger than this are refused (the largest shipped one
/// is 25 MB).
pub const MAX_PIXELS: u64 = 1 << 30;

#[derive(Debug, Error)]
pub enum NvsgError {
    #[error("not an NVSG picture (no hzc1 and NVSG headers)")]
    NotNvsg,
    #[error("NVSG header size {0} is not 32")]
    BadHeaderSize(u32),
    #[error("unknown pixel format {0}")]
    BadFormat(u16),
    #[error("pixels are {actual} bytes, expected {expected}")]
    BadSize { expected: u64, actual: u64 },
    #[error("picture of {0} bytes is too large")]
    TooLarge(u64),
    #[error("zlib data: {0}")]
    Zlib(std::io::Error),
    #[error("compressed data is not a zlib stream, or ends early")]
    BadZlibHeader,
    #[error("damaged picture: {0}")]
    Damaged(Damage),
}

/// How the pixels are stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Format {
    /// 0: blue, green, red.
    Bgr,
    /// 1: blue, green, red, alpha.
    Bgra,
    /// 2: BGRA frames of `width`×`height`, one below the other.
    Frames,
    /// 3: one grey byte per pixel.
    Gray,
    /// 4: one byte per pixel, 0 or 1 (the emoji glyphs `graph\gaiji_*`).
    Mask,
}

impl Format {
    pub fn from_code(code: u16) -> Option<Format> {
        Some(match code {
            0 => Format::Bgr,
            1 => Format::Bgra,
            2 => Format::Frames,
            3 => Format::Gray,
            4 => Format::Mask,
            _ => return None,
        })
    }

    pub fn code(self) -> u16 {
        match self {
            Format::Bgr => 0,
            Format::Bgra => 1,
            Format::Frames => 2,
            Format::Gray => 3,
            Format::Mask => 4,
        }
    }

    /// Bytes per stored pixel.
    pub fn bytes_per_pixel(self) -> u64 {
        match self {
            Format::Bgr => 3,
            Format::Bgra | Format::Frames => 4,
            Format::Gray | Format::Mask => 1,
        }
    }

    /// Channels of the picture as a PNG: 3 (RGB), 4 (RGBA) or 1 (grey).
    pub fn channels(self) -> usize {
        match self {
            Format::Bgr => 3,
            Format::Bgra | Format::Frames => 4,
            Format::Gray | Format::Mask => 1,
        }
    }
}

/// The `NVSG` header. Every field the shipped pictures do not use is kept
/// so that a picture writes back with the header it had.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    /// Always 256 in the shipped pictures.
    pub version: u16,
    pub format: Format,
    /// Size of one frame.
    pub width: u16,
    pub height: u16,
    /// Where the picture is drawn.
    pub x: u16,
    pub y: u16,
    /// Always 0 in the shipped pictures.
    pub unknown1: u16,
    pub unknown2: u16,
    /// Frames of a [`Format::Frames`] picture; 0 in the others.
    pub image_count: u32,
    /// Always 0 in the shipped pictures.
    pub unknown3: u32,
    pub unknown4: u32,
}

impl Header {
    /// A header with the given format, size and position, and the other
    /// fields as in the shipped pictures.
    pub fn new(format: Format, width: u16, height: u16, x: u16, y: u16, image_count: u32) -> Self {
        Header {
            version: 256,
            format,
            width,
            height,
            x,
            y,
            unknown1: 0,
            unknown2: 0,
            image_count,
            unknown3: 0,
            unknown4: 0,
        }
    }

    /// Frames stored: `image_count`, or 1 when it is 0.
    pub fn frames(&self) -> u32 {
        self.image_count.max(1)
    }

    /// Height of all the frames together.
    pub fn total_height(&self) -> u64 {
        u64::from(self.height) * u64::from(self.frames())
    }

    /// Bytes of the unpacked pixels (`u64::MAX` if they do not fit).
    pub fn pixel_bytes(&self) -> u64 {
        (u64::from(self.width) * self.total_height()).saturating_mul(self.format.bytes_per_pixel())
    }

    /// Reads the `hzc1` and `NVSG` headers from the start of a picture.
    /// Returns the header and the unpacked size the `hzc1` header announces.
    pub fn parse(data: &[u8]) -> Result<(Header, u32), NvsgError> {
        if data.len() < HZC1_SIZE + NVSG_SIZE
            || &data[..4] != b"hzc1"
            || &data[HZC1_SIZE..HZC1_SIZE + 4] != b"NVSG"
        {
            return Err(NvsgError::NotNvsg);
        }
        let u16_at = |i: usize| u16::from_le_bytes([data[i], data[i + 1]]);
        let u32_at = |i: usize| u32::from_le_bytes(data[i..i + 4].try_into().unwrap());
        let unpacked = u32_at(4);
        let header_size = u32_at(8);
        if header_size != NVSG_SIZE as u32 {
            return Err(NvsgError::BadHeaderSize(header_size));
        }
        let code = u16_at(18);
        let header = Header {
            version: u16_at(16),
            format: Format::from_code(code).ok_or(NvsgError::BadFormat(code))?,
            width: u16_at(20),
            height: u16_at(22),
            x: u16_at(24),
            y: u16_at(26),
            unknown1: u16_at(28),
            unknown2: u16_at(30),
            image_count: u32_at(32),
            unknown3: u32_at(36),
            unknown4: u32_at(40),
        };
        Ok((header, unpacked))
    }

    fn write(&self, unpacked: u32, out: &mut Vec<u8>) {
        out.extend_from_slice(b"hzc1");
        out.extend_from_slice(&unpacked.to_le_bytes());
        out.extend_from_slice(&(NVSG_SIZE as u32).to_le_bytes());
        out.extend_from_slice(b"NVSG");
        for half in [
            self.version,
            self.format.code(),
            self.width,
            self.height,
            self.x,
            self.y,
            self.unknown1,
            self.unknown2,
        ] {
            out.extend_from_slice(&half.to_le_bytes());
        }
        for word in [self.image_count, self.unknown3, self.unknown4] {
            out.extend_from_slice(&word.to_le_bytes());
        }
    }
}

/// A decoded picture: its header and its pixels as stored (BGR, BGRA or one
/// byte per pixel), rows top to bottom, frames one below the other.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub header: Header,
    pub pixels: Vec<u8>,
}

/// Whether `data` starts like an NVSG picture.
pub fn is_nvsg(data: &[u8]) -> bool {
    data.len() >= HZC1_SIZE + 4 && &data[..4] == b"hzc1" && &data[12..16] == b"NVSG"
}

/// How a picture's compressed data is damaged. Two shipped backgrounds
/// are: `BG019_000b` (wrong checksum) and `BG020_010b` (39 bytes short).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Damage {
    /// The zlib checksum (Adler-32) does not match the pixels.
    Checksum { stored: u32, actual: u32 },
    /// The compressed data ends this many bytes before the pixels do; they
    /// are filled with zeros.
    Missing(u64),
}

impl std::fmt::Display for Damage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Damage::Checksum { stored, actual } => {
                write!(
                    f,
                    "zlib checksum {stored:08x} does not match the pixels ({actual:08x})"
                )
            }
            Damage::Missing(n) => write!(f, "{n} bytes of pixels missing, filled with zeros"),
        }
    }
}

/// Decodes a picture, refusing damaged data.
pub fn decode(data: &[u8]) -> Result<Picture, NvsgError> {
    match decode_lenient(data)? {
        (picture, None) => Ok(picture),
        (_, Some(damage)) => Err(NvsgError::Damaged(damage)),
    }
}

/// Decodes a picture, also when its data is damaged: a wrong checksum is
/// ignored and missing pixels are zeros. Returns the damage found.
pub fn decode_lenient(data: &[u8]) -> Result<(Picture, Option<Damage>), NvsgError> {
    let (header, unpacked) = Header::parse(data)?;
    let expected = header.pixel_bytes();
    if expected > MAX_PIXELS {
        return Err(NvsgError::TooLarge(expected));
    }
    if u64::from(unpacked) != expected {
        return Err(NvsgError::BadSize {
            expected,
            actual: u64::from(unpacked),
        });
    }
    let stream = &data[HZC1_SIZE + NVSG_SIZE..];
    // Deflate expands at most 1032 times: refuse sizes the data cannot
    // hold before allocating them.
    if expected > stream.len() as u64 * 1032 + 1024 {
        return Err(NvsgError::BadSize {
            expected,
            actual: stream.len() as u64,
        });
    }
    let zlib_header = stream.get(..2).ok_or(NvsgError::BadZlibHeader)?;
    if zlib_header[0] & 0x0f != 8 || u16::from_be_bytes([zlib_header[0], zlib_header[1]]) % 31 != 0
    {
        return Err(NvsgError::BadZlibHeader);
    }
    let mut decoder = DeflateDecoder::new(&stream[2..]);
    let mut pixels = Vec::with_capacity(expected as usize);
    (&mut decoder)
        .take(expected + 1)
        .read_to_end(&mut pixels)
        .map_err(NvsgError::Zlib)?;
    let actual = pixels.len() as u64;
    if actual > expected {
        return Err(NvsgError::BadSize { expected, actual });
    }
    let trailer = 2 + decoder.total_in() as usize;
    let damage = if actual < expected {
        pixels.resize(expected as usize, 0);
        Some(Damage::Missing(expected - actual))
    } else {
        let stored = stream
            .get(trailer..trailer + 4)
            .ok_or(NvsgError::BadZlibHeader)?;
        let stored = u32::from_be_bytes(stored.try_into().unwrap());
        let actual = adler32(&pixels);
        (stored != actual).then_some(Damage::Checksum { stored, actual })
    };
    Ok((Picture { header, pixels }, damage))
}

/// The zlib checksum.
fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    // 5552 bytes is the most that can be summed before b passes 2^32.
    for chunk in data.chunks(5552) {
        for &byte in chunk {
            a += u32::from(byte);
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    (b << 16) | a
}

/// Encodes a picture, compressing at zlib's best level as the shipped
/// pictures are.
pub fn encode(picture: &Picture) -> Result<Vec<u8>, NvsgError> {
    let expected = picture.header.pixel_bytes();
    if picture.pixels.len() as u64 != expected {
        return Err(NvsgError::BadSize {
            expected,
            actual: picture.pixels.len() as u64,
        });
    }
    let unpacked = u32::try_from(expected).map_err(|_| NvsgError::TooLarge(expected))?;
    let mut out = Vec::with_capacity(HZC1_SIZE + NVSG_SIZE + picture.pixels.len() / 2);
    picture.header.write(unpacked, &mut out);
    let mut encoder = ZlibEncoder::new(out, Compression::best());
    encoder
        .write_all(&picture.pixels)
        .map_err(NvsgError::Zlib)?;
    encoder.finish().map_err(NvsgError::Zlib)
}

impl Picture {
    /// The pixels as a PNG wants them: RGB, RGBA or grey, with a mask's 1
    /// drawn as 255. Frames stay one below the other.
    pub fn to_png_pixels(&self) -> Vec<u8> {
        match self.header.format {
            Format::Bgr | Format::Bgra | Format::Frames => {
                let n = self.header.format.channels();
                let mut out = self.pixels.clone();
                for px in out.chunks_exact_mut(n) {
                    px.swap(0, 2);
                }
                out
            }
            Format::Gray => self.pixels.clone(),
            Format::Mask => self
                .pixels
                .iter()
                .map(|&b| if b != 0 { 255 } else { 0 })
                .collect(),
        }
    }

    /// The reverse of [`to_png_pixels`](Self::to_png_pixels): `pixels` has
    /// [`Format::channels`] bytes per pixel, in RGB order. A mask stores
    /// grey 128 and above as 1.
    pub fn from_png_pixels(header: Header, mut pixels: Vec<u8>) -> Result<Picture, NvsgError> {
        let expected = header.pixel_bytes();
        if pixels.len() as u64 != expected {
            return Err(NvsgError::BadSize {
                expected,
                actual: pixels.len() as u64,
            });
        }
        match header.format {
            Format::Bgr | Format::Bgra | Format::Frames => {
                for px in pixels.chunks_exact_mut(header.format.channels()) {
                    px.swap(0, 2);
                }
            }
            Format::Gray => {}
            Format::Mask => {
                for b in &mut pixels {
                    *b = u8::from(*b >= 128);
                }
            }
        }
        Ok(Picture { header, pixels })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_every_format() {
        for (format, count) in [
            (Format::Bgr, 0),
            (Format::Bgra, 0),
            (Format::Frames, 3),
            (Format::Gray, 0),
            (Format::Mask, 0),
        ] {
            let mut header = Header::new(format, 3, 2, 10, 20, count);
            header.unknown4 = 7;
            let len = header.pixel_bytes() as usize;
            let pixels: Vec<u8> = (0..len)
                .map(|i| {
                    if format == Format::Mask {
                        (i % 2) as u8
                    } else {
                        i as u8
                    }
                })
                .collect();
            let picture = Picture {
                header,
                pixels: pixels.clone(),
            };
            let bytes = encode(&picture).unwrap();
            assert!(is_nvsg(&bytes));
            assert_eq!(&bytes[44..46], b"\x78\xda", "best level, as shipped");
            let back = decode(&bytes).unwrap();
            assert_eq!(back, picture);
            let png = back.to_png_pixels();
            assert_eq!(
                Picture::from_png_pixels(header, png.clone()).unwrap(),
                picture
            );
            match format {
                Format::Bgr => assert_eq!(&png[..3], &[2, 1, 0]),
                Format::Mask => assert_eq!(&png[..2], &[0, 255]),
                _ => {}
            }
        }
    }

    #[test]
    fn rejects_bad_input() {
        assert!(matches!(decode(b"hzc1"), Err(NvsgError::NotNvsg)));
        let picture = Picture {
            header: Header::new(Format::Gray, 2, 2, 0, 0, 0),
            pixels: vec![1, 2, 3, 4],
        };
        let good = encode(&picture).unwrap();
        let mut bad = good.clone();
        bad[18] = 9;
        assert!(matches!(decode(&bad), Err(NvsgError::BadFormat(9))));
        let mut bad = good.clone();
        bad[8] = 31;
        assert!(matches!(decode(&bad), Err(NvsgError::BadHeaderSize(31))));
        let mut bad = good.clone();
        bad[20] = 3; // width 3: more pixels announced than stored
        assert!(matches!(decode(&bad), Err(NvsgError::BadSize { .. })));
        let mut bad = good.clone();
        bad.truncate(50);
        assert!(decode(&bad).is_err());
        let mut bad = good;
        bad[20..24].copy_from_slice(&[0xff, 0xff, 0xff, 0xff]);
        bad[32..36].copy_from_slice(&[0xff; 4]);
        bad[18] = 2; // frames: width × height × 2^32 × 4 overflows
        assert!(matches!(decode(&bad), Err(NvsgError::TooLarge(_))));
        // A wrong checksum, then data cut inside the stream.
        let picture4 = Picture {
            header: Header::new(Format::Gray, 64, 64, 0, 0, 0),
            pixels: (0..4096u32).map(|i| (i * 7 % 251) as u8).collect(),
        };
        let mut bytes = encode(&picture4).unwrap();
        let n = bytes.len();
        bytes[n - 1] ^= 1;
        assert!(matches!(
            decode(&bytes),
            Err(NvsgError::Damaged(Damage::Checksum { .. }))
        ));
        let (back, damage) = decode_lenient(&bytes).unwrap();
        assert_eq!(back, picture4);
        assert!(matches!(damage, Some(Damage::Checksum { .. })));
        let mut raw = Vec::new();
        let mut zero = flate2::write::DeflateEncoder::new(&mut raw, Compression::best());
        zero.write_all(&picture4.pixels[..4000]).unwrap();
        zero.finish().unwrap();
        let mut short_stream = bytes[..46].to_vec();
        short_stream.extend_from_slice(&raw);
        short_stream.extend_from_slice(&[0; 4]);
        let (back, damage) = decode_lenient(&short_stream).unwrap();
        assert_eq!(damage, Some(Damage::Missing(96)));
        assert_eq!(back.pixels[..4000], picture4.pixels[..4000]);
        assert!(back.pixels[4000..].iter().all(|&b| b == 0));
        assert_eq!(adler32(b"Wikipedia"), 0x11e6_0398);

        let short = Picture {
            pixels: vec![1],
            ..picture
        };
        assert!(matches!(encode(&short), Err(NvsgError::BadSize { .. })));
    }
}
