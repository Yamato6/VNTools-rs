//! `.SPD` images (signature `SPDC`).
//!
//! Reversed from `Spd_Load` (`0x432cf0`), `Spd_Decode` (`0x433a00`),
//! `Lz_Unpack` (`0x432210`) and `Spdc_Unpack` (`0x431f40`).
//!
//! ```text
//! header, 5 × u32, the first four obfuscated with the fifth (k):
//!   +0x00  "SPDC"     each byte + (k & 0xFF) + ((k >> 16) & 0xFF)
//!   +0x04  method     + ((k & 0xFFF) << 4)
//!                       bits 0-6 mode, bits 8-15 packing, bits 16-31 bpp (24)
//!   +0x08  width      + ((k & 0x4DF) << 2)
//!   +0x0C  height     + ((k >> 2) & 0xF731)
//!   +0x10  k          size of the unpacked payload (stored in clear)
//! then the payload
//! ```
//!
//! Packing 0 (`method >> 8 & 0xFF == 0`) means [`crate::lz`]; the mode then
//! says how the unpacked bytes are laid out ([`Layout`]). Packing 1 with
//! mode 1 is the predictive bit coder of [`unpack_spdc`]; packing 1 with
//! modes 0 and 2 (`0x432080`) is a second bit coder that no shipped image
//! uses.

use overflow_adv2::{Image, PixelFormat};
use thiserror::Error;

use crate::lz::{self, LzError};
use crate::pack::u32_at;

/// Size of the header.
pub const HEADER_SIZE: usize = 0x14;

/// Errors produced while decoding an image.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum SpdError {
    #[error("image of {0} bytes is shorter than its header")]
    TooShort(usize),
    #[error("not an SPD image (signature {0:02x?} after decryption)")]
    BadMagic([u8; 4]),
    #[error("unsupported method {0:#x}")]
    UnsupportedMethod(u32),
    #[error("unsupported bit depth {0}")]
    UnsupportedDepth(u32),
    #[error("image size {width}x{height} is not plausible")]
    BadSize { width: u32, height: u32 },
    #[error("unpacked size {got} does not match the {expected} bytes the image needs")]
    SizeMismatch { got: usize, expected: usize },
    #[error("LZ: {0}")]
    Lz(#[from] LzError),
    #[error("bit stream ends early at pixel {0}")]
    BitsTruncated(usize),
    #[error("pixel {0} predicts from outside the image")]
    BadPrediction(usize),
    #[error("run-length data is inconsistent at byte {0}")]
    BadRuns(usize),
}

/// The decrypted header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    /// Raw method word: mode, packing and bit depth.
    pub method: u32,
    pub width: u32,
    pub height: u32,
    /// Size of the unpacked payload; also the obfuscation key.
    pub unpacked_size: u32,
}

impl Header {
    /// Bits 0-6 of the method word.
    pub fn mode(&self) -> u32 {
        self.method & 0x7F
    }

    /// Bits 8-15: 0 = LZ, otherwise a bit coder.
    pub fn packing(&self) -> u32 {
        (self.method >> 8) & 0xFF
    }

    /// Bits 16-31: bits per pixel (always 24 in the shipped images).
    pub fn bpp(&self) -> u32 {
        self.method >> 16
    }

    /// How the pixels are stored.
    pub fn layout(&self) -> Option<Layout> {
        match (self.packing(), self.method & 0xFF) {
            (0, 0) => Some(Layout::Runs),
            (0, 1) => Some(Layout::Raw),
            (0, 2) => Some(Layout::AlphaRuns),
            (1, 1) => Some(Layout::Predictive),
            _ => None,
        }
    }
}

/// Pixel layouts, by method (counts are for 果てしなく青い's `DATA.TCD`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Layout {
    /// `0x000`, 135 images: LZ, then alternating transparent and opaque
    /// runs (system parts with holes).
    Runs,
    /// `0x001`, 10 images: LZ, then plain BGR.
    Raw,
    /// `0x002`, 801 images: LZ, then runs with per-pixel alpha
    /// (characters, effects).
    AlphaRuns,
    /// `0x101`, 521 images: predictive bit coder (backgrounds, CGs).
    Predictive,
}

/// Largest width or height accepted (the game's largest image is
/// 1736×600), so a damaged header cannot ask for a huge buffer.
pub const MAX_SIDE: u32 = 4096;

/// Decrypts the 20-byte header.
pub fn parse_header(data: &[u8]) -> Result<Header, SpdError> {
    if data.len() < HEADER_SIZE {
        return Err(SpdError::TooShort(data.len()));
    }
    let key = u32_at(data, 0x10);
    let sig_key = (key as u8).wrapping_add((key >> 16) as u8);
    let magic: [u8; 4] = std::array::from_fn(|i| data[i].wrapping_sub(sig_key));
    if &magic != b"SPDC" {
        return Err(SpdError::BadMagic(magic));
    }
    Ok(Header {
        method: u32_at(data, 4).wrapping_sub((key & 0xFFF) << 4),
        width: u32_at(data, 8).wrapping_sub((key & 0x4DF) << 2),
        height: u32_at(data, 12).wrapping_sub((key >> 2) & 0xF731),
        unpacked_size: key,
    })
}

/// Decodes an image to RGB (opaque layouts) or RGBA, rows top-down.
pub fn decode(data: &[u8]) -> Result<Image, SpdError> {
    let header = parse_header(data)?;
    let layout = header
        .layout()
        .ok_or(SpdError::UnsupportedMethod(header.method))?;
    if header.bpp() != 24 {
        return Err(SpdError::UnsupportedDepth(header.bpp()));
    }
    let (width, height) = (header.width, header.height);
    if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
        return Err(SpdError::BadSize { width, height });
    }
    let pixels = width as usize * height as usize;
    let payload = &data[HEADER_SIZE..];
    let (format, mut bytes) = match layout {
        Layout::Predictive => {
            let expected = pixels * 3;
            if header.unpacked_size as usize != expected {
                return Err(SpdError::SizeMismatch {
                    got: header.unpacked_size as usize,
                    expected,
                });
            }
            (
                PixelFormat::Rgb8,
                unpack_spdc(payload, width as usize, height as usize)?,
            )
        }
        _ => {
            let unpacked = lz::unpack(payload, header.unpacked_size as usize)?;
            match layout {
                Layout::Raw => {
                    if unpacked.len() != pixels * 3 {
                        return Err(SpdError::SizeMismatch {
                            got: unpacked.len(),
                            expected: pixels * 3,
                        });
                    }
                    (PixelFormat::Rgb8, unpacked)
                }
                Layout::Runs => (PixelFormat::Rgba8, expand_runs(&unpacked, pixels)?),
                Layout::AlphaRuns => (PixelFormat::Rgba8, expand_alpha_runs(&unpacked, pixels)?),
                Layout::Predictive => unreachable!(),
            }
        }
    };
    let bpp = format.bytes_per_pixel();
    for pixel in bytes.chunks_exact_mut(bpp) {
        pixel.swap(0, 2); // BGR(A) -> RGB(A)
    }
    Ok(Image {
        width,
        height,
        format,
        pixels: bytes,
    })
}

/// Bits a prediction code (top 5 bits) occupies, doubled, plus 1 when a
/// colour difference follows (`0x45bdc8`).
const CODE_BITS: [u8; 28] = [
    4, 4, 4, 4, 4, 4, 4, 4, 5, 5, 5, 5, 5, 5, 5, 5, 6, 6, 6, 6, 7, 7, 7, 7, 10, 11, 10, 11,
];

/// Length in bits of each difference code, indexed by its next 8 bits
/// (`0x45b9c8`).
fn diff_bits(code: u8) -> u32 {
    match code {
        0x00..=0x0F => 8,
        0x10..=0x1F => 7,
        0x20..=0x3F => 5,
        0x40..=0x7F => 2,
        0x80..=0xFF => 3,
    }
}

/// Value of each difference code (`0x45b8c8`).
fn diff_value(code: u8) -> u8 {
    const LONG: [u8; 32] = [
        0x10, 0x0F, 0x0E, 0x0D, 0x0C, 0x0B, 0x0A, 0x09, 0xF7, 0xF6, 0xF5, 0xF4, 0xF3, 0xF2, 0xF1,
        0xF0, 0x08, 0x08, 0x07, 0x07, 0x06, 0x06, 0x05, 0x05, 0xFB, 0xFB, 0xFA, 0xFA, 0xF9, 0xF9,
        0xF8, 0xF8,
    ];
    match code {
        0x00..=0x1F => LONG[code as usize],
        0x20..=0x27 => 4,
        0x28..=0x2F => 3,
        0x30..=0x37 => 0xFD,
        0x38..=0x3F => 0xFC,
        0x40..=0x7F => 0,
        0x80..=0x9F => 2,
        0xA0..=0xBF => 1,
        0xC0..=0xDF => 0xFF,
        0xE0..=0xFF => 0xFE,
    }
}

/// A 32-bit big-endian window at any bit position (bytes past the end
/// read as zero, like the engine's over-allocated buffer).
fn window(data: &[u8], bit: usize) -> Option<u32> {
    let byte = bit / 8;
    if byte >= data.len() {
        return None;
    }
    let mut word = 0u64;
    for i in 0..5 {
        word = word << 8 | u64::from(*data.get(byte + i).unwrap_or(&0));
    }
    Some((word >> (8 - bit % 8)) as u32)
}

/// The predictive coder (`Spdc_Unpack`, `0x431f40`): BGR pixels, each
/// copied from a neighbour picked by a 5-bit code, plus an optional
/// colour difference, or given literally.
///
/// ```text
/// first pixel: 24 bits, B G R
/// code = next 5 bits
///   0x00-0x0F  left        0x10-0x17  above
///   0x18-0x19  above-left  0x1A-0x1B  above-right
///     consume CODE_BITS[code] >> 1 bits; if CODE_BITS[code] & 1, three
///     difference codes d1 d2 d3 follow (8-bit lookahead each) and
///     B += d1, G += d1 + d2, R += d1 + d3
///   0x1C-0x1F  literal: 3 bits 111, then R G B (27 bits in all)
/// ```
pub fn unpack_spdc(data: &[u8], width: usize, height: usize) -> Result<Vec<u8>, SpdError> {
    let total = width * height;
    let stride = width * 3;
    // Every pixel after the first takes at least 2 bits.
    if data.len() < 3 || total > data.len().saturating_mul(4) + 1 {
        return Err(SpdError::BitsTruncated(0));
    }
    let mut out = vec![0u8; total * 3];
    out[..3].copy_from_slice(&data[..3]);
    let mut bit = 24;
    for pixel in 1..total {
        let dst = pixel * 3;
        let w = window(data, bit).ok_or(SpdError::BitsTruncated(pixel))?;
        let code = (w >> 27) as usize;
        if code >= 0x1C {
            let rgb = w >> 5;
            out[dst] = rgb as u8;
            out[dst + 1] = (rgb >> 8) as u8;
            out[dst + 2] = (rgb >> 16) as u8;
            bit += 27;
            continue;
        }
        let back = match code {
            0x00..=0x0F => 3,
            0x10..=0x17 => stride,
            0x18..=0x19 => stride + 3,
            _ => stride - 3,
        };
        let src = dst
            .checked_sub(back)
            .ok_or(SpdError::BadPrediction(pixel))?;
        out.copy_within(src..src + 3, dst);
        let prefix = u32::from(CODE_BITS[code] >> 1);
        bit += prefix as usize;
        if CODE_BITS[code] & 1 != 0 {
            let mut shift = prefix + 8;
            let mut codes = [0u8; 3];
            let mut used = 0;
            for c in &mut codes {
                *c = w.rotate_left(shift) as u8;
                let len = diff_bits(*c);
                shift += len;
                used += len;
            }
            let [d1, d2, d3] = codes.map(diff_value);
            out[dst] = out[dst].wrapping_add(d1);
            out[dst + 1] = out[dst + 1].wrapping_add(d1.wrapping_add(d2));
            out[dst + 2] = out[dst + 2].wrapping_add(d1.wrapping_add(d3));
            bit += used as usize;
        }
    }
    Ok(out)
}

/// [`Layout::Runs`], as the blitter (`Spd_Blit`, `0x431880`) reads it: `u32`
/// colour offset, `u32` (not read), `u32` first run kind (0 = starts
/// transparent), then `u32` run lengths alternating transparent / opaque.
/// Runs go through the image as one line, not row by row; opaque runs take
/// BGR triples from the colour offset. Output is BGRA.
fn expand_runs(data: &[u8], pixels: usize) -> Result<Vec<u8>, SpdError> {
    let word = |at: usize| -> Result<usize, SpdError> {
        data.get(at..at + 4)
            .map(|b| u32_at(b, 0) as usize)
            .ok_or(SpdError::BadRuns(at))
    };
    let mut colour = word(0)?;
    let mut opaque = word(8)? != 0;
    let mut ctl = 12;
    let mut out = vec![0u8; pixels * 4];
    let mut done = 0;
    while done < pixels {
        let run = word(ctl)?;
        ctl += 4;
        if run > pixels - done {
            return Err(SpdError::BadRuns(ctl - 4));
        }
        if opaque {
            let src = data
                .get(colour..colour + run * 3)
                .ok_or(SpdError::BadRuns(colour))?;
            for (i, bgr) in src.chunks_exact(3).enumerate() {
                let at = (done + i) * 4;
                out[at..at + 3].copy_from_slice(bgr);
                out[at + 3] = 0xFF;
            }
            colour += run * 3;
        }
        done += run;
        opaque = !opaque;
    }
    Ok(out)
}

/// [`Layout::AlphaRuns`], as the blitter reads it: `u32` colour offset,
/// `u32` (not read), then `u16` run words from offset 8: bits 14-15 kind,
/// bits 0-13 length. Kind 0 is transparent; 2 carries one alpha byte per
/// pixel right after the word; 1 and 3 are opaque (the game never uses 3).
/// Colours are BGR triples from the colour offset. Output is BGRA.
///
/// The engine blends kind 2 as `dst + ((src - dst) * a >> 8)`, so `a` is
/// close to, not exactly, straight alpha `a / 255`; the shipped alpha bytes
/// are all 1-254.
fn expand_alpha_runs(data: &[u8], pixels: usize) -> Result<Vec<u8>, SpdError> {
    let mut colour = data
        .get(0..4)
        .map(|b| u32_at(b, 0) as usize)
        .ok_or(SpdError::BadRuns(0))?;
    let mut ctl = 8;
    let mut out = vec![0u8; pixels * 4];
    let mut done = 0;
    while done < pixels {
        let pair = data.get(ctl..ctl + 2).ok_or(SpdError::BadRuns(ctl))?;
        let word = u16::from_le_bytes([pair[0], pair[1]]) as usize;
        ctl += 2;
        let kind = word >> 14;
        let run = word & 0x3FFF;
        if run > pixels - done {
            return Err(SpdError::BadRuns(ctl - 2));
        }
        if kind != 0 {
            let src = data
                .get(colour..colour + run * 3)
                .ok_or(SpdError::BadRuns(colour))?;
            for (i, bgr) in src.chunks_exact(3).enumerate() {
                let at = (done + i) * 4;
                out[at..at + 3].copy_from_slice(bgr);
                out[at + 3] = if kind == 2 {
                    let &alpha = data.get(ctl).ok_or(SpdError::BadRuns(ctl))?;
                    ctl += 1;
                    alpha
                } else {
                    0xFF
                };
            }
            colour += run * 3;
        }
        done += run;
    }
    Ok(out)
}
