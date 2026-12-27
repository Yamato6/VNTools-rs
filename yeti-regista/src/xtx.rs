//! XTX textures, the Xbox 360 release's pictures kept as they were:
//! `xtx\0`, a format byte and 3 padding bytes, then big-endian `u32`
//! aligned width and height and the real width and height. The pixels
//! start at 0x20, in the Xbox 360's tiled order, in one of three formats:
//! ARGB8888 (big-endian words), ARGB4444 (big-endian half-words) or DXT5
//! (BC3 blocks of 4×4 pixels whose bytes are swapped in pairs).

use thiserror::Error;

pub(crate) const MAGIC: &[u8; 4] = b"xtx\0";
/// Where the pixels start.
pub const HEADER: usize = 0x20;

/// The pixel formats, by the header's format byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// 0: 4 bytes per pixel (event pictures and sprites of `bg.cpk`).
    Argb8888,
    /// 1: 2 bytes per pixel (text windows, `font48.xtx`).
    Argb4444,
    /// 2: BC3 blocks, 1 byte per pixel (most of `sys.cpk`).
    Dxt5,
}

impl Format {
    fn from_byte(byte: u8) -> Option<Self> {
        match byte {
            0 => Some(Self::Argb8888),
            1 => Some(Self::Argb4444),
            2 => Some(Self::Dxt5),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum XtxError {
    #[error("not an XTX texture")]
    NotXtx,
    #[error("unsupported XTX format: {0}")]
    UnsupportedFormat(u8),
    #[error("the texture's {0} bytes of pixels are fewer than its size needs")]
    Truncated(usize),
    #[error("bad texture size: {0}")]
    BadSize(String),
}

/// An XTX header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    pub format: Format,
    /// The stored size, aligned (to 32 pixels in the game's textures).
    pub aligned_width: u32,
    pub aligned_height: u32,
    /// The picture's size, at most the aligned one.
    pub width: u32,
    pub height: u32,
}

impl Header {
    pub fn read(data: &[u8]) -> Result<Self, XtxError> {
        if !crate::is_xtx(data) || data.len() < 24 {
            return Err(XtxError::NotXtx);
        }
        let word = |at: usize| u32::from_be_bytes(data[at..at + 4].try_into().unwrap());
        let format = Format::from_byte(data[4]).ok_or(XtxError::UnsupportedFormat(data[4]))?;
        Ok(Self {
            format,
            aligned_width: word(8),
            aligned_height: word(12),
            width: word(16),
            height: word(20),
        })
    }
}

/// An RGBA picture, 4 bytes per pixel, rows top to bottom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rgba {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// Decodes a texture and crops it to its real size.
pub fn decode(data: &[u8]) -> Result<Rgba, XtxError> {
    let header = Header::read(data)?;
    let full = decode_full(data)?;
    let (w, h) = (header.width, header.height);
    if w == 0 || h == 0 || w > full.width || h > full.height {
        return Err(XtxError::BadSize(format!(
            "{w}x{h} in an aligned {}x{}",
            full.width, full.height
        )));
    }
    let row = full.width as usize * 4;
    let pixels = full
        .pixels
        .chunks_exact(row)
        .take(h as usize)
        .flat_map(|line| &line[..w as usize * 4])
        .copied()
        .collect();
    Ok(Rgba {
        width: w,
        height: h,
        pixels,
    })
}

/// Decodes a texture at its aligned size, the padding included.
pub fn decode_full(data: &[u8]) -> Result<Rgba, XtxError> {
    let header = Header::read(data)?;
    let (aw, ah) = (header.aligned_width, header.aligned_height);
    let body = &data[HEADER.min(data.len())..];
    let bad = || XtxError::BadSize(format!("aligned {aw}x{ah}"));
    if aw == 0 || ah == 0 {
        return Err(bad());
    }
    let units = u64::from(aw) * u64::from(ah);
    let pixels = match header.format {
        Format::Argb8888 => {
            let words = untile(take(body, units.saturating_mul(4))?, aw, ah, 4);
            words
                .chunks_exact(4)
                .flat_map(|v| [v[1], v[2], v[3], v[0]])
                .collect()
        }
        Format::Argb4444 => {
            let halves = untile(take(body, units.saturating_mul(2))?, aw, ah, 2);
            halves
                .chunks_exact(2)
                .flat_map(|v| {
                    let n = |x: u8| x * 17;
                    [n(v[0] & 15), n(v[1] >> 4), n(v[1] & 15), n(v[0] >> 4)]
                })
                .collect()
        }
        Format::Dxt5 => {
            if aw % 4 != 0 || ah % 4 != 0 {
                return Err(bad());
            }
            let (bw, bh) = (aw / 4, ah / 4);
            let mut swapped = take(body, units)?.to_vec();
            for pair in swapped.chunks_exact_mut(2) {
                pair.swap(0, 1);
            }
            let blocks = untile(&swapped, bw, bh, 16);
            decode_bc3(&blocks, aw as usize, ah as usize)
        }
    };
    Ok(Rgba {
        width: aw,
        height: ah,
        pixels,
    })
}

/// The first `len` bytes of the pixels.
fn take(body: &[u8], len: u64) -> Result<&[u8], XtxError> {
    usize::try_from(len)
        .ok()
        .and_then(|len| body.get(..len))
        .ok_or(XtxError::Truncated(body.len()))
}

/// Linear `(x, y)` of the unit at `offset` of a tiled surface `width`
/// units wide, `pitch` bytes per unit: XGAddress2DTiledX/Y of the Xbox 360
/// SDK, as the Python VNTools computes them.
pub fn tiled_xy(offset: u64, width: u32, pitch: u32) -> (u64, u64) {
    let (off, pitch) = (offset as i64, i64::from(pitch));
    let aligned = (i64::from(width) + 31) & !31;
    let lb = (pitch >> 2) + ((pitch >> 1) >> (pitch >> 2));
    let ob = off << lb;
    let ot = ((ob & !4095) >> 3) + ((ob & 1792) >> 2) + (ob & 63);
    let om = ot >> (7 + lb);
    let mx = (om % (aligned >> 5)) << 2;
    let tile = (((ot >> (5 + lb)) & 2) + (ob >> 6)) & 3;
    let x = ((mx + tile) << 3) + (((((ot >> 1) & !15) + (ot & 15)) & ((pitch << 3) - 1)) >> lb);
    let my = (om / (aligned >> 5)) << 2;
    let tile = ((ot >> (6 + lb)) & 1) + ((ob & 2048) >> 10);
    let y = ((my + tile) << 3)
        + ((((ot & (((pitch << 6) - 1) & !31)) + ((ot & 15) << 1)) >> (3 + lb)) & !1)
        + ((ot & 16) >> 4);
    (x as u64, y as u64)
}

/// Tiled units (`pitch` bytes each, `width`×`height` of them) in linear
/// order. Units that land outside stay zero, as do places no unit reaches.
fn untile(units: &[u8], width: u32, height: u32, pitch: u32) -> Vec<u8> {
    let p = pitch as usize;
    let mut out = vec![0u8; units.len()];
    for (i, unit) in units.chunks_exact(p).enumerate() {
        let (x, y) = tiled_xy(i as u64, width, pitch);
        if x < u64::from(width) && y < u64::from(height) {
            let at = (y as usize * width as usize + x as usize) * p;
            out[at..at + p].copy_from_slice(unit);
        }
    }
    out
}

/// Linear BC3 blocks to RGBA, with the arithmetic of Pillow's `bcn`
/// decoder (truncating divisions; the colour block always in 4-colour
/// mode, since the alpha is apart).
fn decode_bc3(blocks: &[u8], width: usize, height: usize) -> Vec<u8> {
    let mut out = vec![0u8; width * height * 4];
    let per_row = width / 4;
    for (b, block) in blocks.chunks_exact(16).enumerate() {
        let (bx, by) = ((b % per_row) * 4, (b / per_row) * 4);
        let alpha = bc3_alpha(&block[..8]);
        let colour = bc1_colour(&block[8..]);
        for n in 0..16 {
            let (x, y) = (bx + n % 4, by + n / 4);
            let at = (y * width + x) * 4;
            out[at..at + 3].copy_from_slice(&colour[n]);
            out[at + 3] = alpha[n];
        }
    }
    out
}

fn rgb565(c: u16) -> [u16; 3] {
    let r = ((c & 0xf800) >> 8) as u8;
    let g = ((c & 0x7e0) >> 3) as u8;
    let b = ((c & 0x1f) << 3) as u8;
    [r | r >> 5, g | g >> 6, b | b >> 5].map(u16::from)
}

fn bc1_colour(block: &[u8]) -> [[u8; 3]; 16] {
    let c0 = rgb565(u16::from_le_bytes([block[0], block[1]]));
    let c1 = rgb565(u16::from_le_bytes([block[2], block[3]]));
    let mix = |a: u16, b: u16| [0, 1, 2].map(|k| ((a * c0[k] + b * c1[k]) / 3) as u8);
    let palette = [mix(3, 0), mix(0, 3), mix(2, 1), mix(1, 2)];
    let lut = u32::from_le_bytes(block[4..8].try_into().unwrap());
    std::array::from_fn(|n| palette[(lut >> (2 * n) & 3) as usize])
}

fn bc3_alpha(block: &[u8]) -> [u8; 16] {
    let (a0, a1) = (u16::from(block[0]), u16::from(block[1]));
    let mut a = [block[0], block[1], 0, 0, 0, 0, 0, 0];
    if a0 > a1 {
        for k in 1..7 {
            a[k + 1] = (((7 - k as u16) * a0 + k as u16 * a1) / 7) as u8;
        }
    } else {
        for k in 1..5 {
            a[k + 1] = (((5 - k as u16) * a0 + k as u16 * a1) / 5) as u8;
        }
        a[7] = 255;
    }
    let bits = |at: usize| u32::from_le_bytes([block[at], block[at + 1], block[at + 2], 0]);
    let (lo, hi) = (bits(2), bits(5));
    std::array::from_fn(|n| {
        let lut = if n < 8 { lo } else { hi };
        a[(lut >> (3 * (n % 8)) & 7) as usize]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texture(format: u8, aw: u32, ah: u32, w: u32, h: u32, body: &[u8]) -> Vec<u8> {
        let mut data = vec![0u8; HEADER];
        data[..4].copy_from_slice(MAGIC);
        data[4] = format;
        for (k, v) in [aw, ah, w, h].into_iter().enumerate() {
            data[8 + 4 * k..12 + 4 * k].copy_from_slice(&v.to_be_bytes());
        }
        data.extend_from_slice(body);
        data
    }

    #[test]
    fn tiling_is_a_permutation_of_aligned_surfaces() {
        for (w, h, pitch) in [(32, 32, 4), (64, 32, 2), (32, 64, 16), (96, 64, 4)] {
            let mut seen = vec![false; (w * h) as usize];
            for i in 0..u64::from(w * h) {
                let (x, y) = tiled_xy(i, w, pitch);
                assert!(x < u64::from(w) && y < u64::from(h), "{w}x{h}/{pitch}: {i}");
                let at = (y * u64::from(w) + x) as usize;
                assert!(!seen[at]);
                seen[at] = true;
            }
        }
    }

    #[test]
    fn argb_words_become_rgba() {
        // A 32x32 surface of one colour reads the same in any order.
        let body: Vec<u8> = [0x80, 0x10, 0x20, 0x30].repeat(32 * 32);
        let picture = decode(&texture(0, 32, 32, 3, 2, &body)).unwrap();
        assert_eq!((picture.width, picture.height), (3, 2));
        assert_eq!(picture.pixels, [0x10, 0x20, 0x30, 0x80].repeat(6));
        let body: Vec<u8> = [0x8f, 0x3c].repeat(32 * 32);
        let picture = decode(&texture(1, 32, 32, 1, 1, &body)).unwrap();
        assert_eq!(picture.pixels, [0xff, 0x33, 0xcc, 0x88]);
    }

    #[test]
    fn bc3_blocks_follow_pillow() {
        // Alpha 0xff/0x00 with 8 levels, colours red/blue, every index 2.
        let mut block = [0u8; 16];
        block[..2].copy_from_slice(&[0xff, 0x00]);
        block[2..8].copy_from_slice(&[0b1001_0010, 0b0010_0100, 0b0100_1001, 0, 0, 0]);
        block[8..10].copy_from_slice(&0xf800u16.to_le_bytes());
        block[10..12].copy_from_slice(&0x001fu16.to_le_bytes());
        block[12..16].copy_from_slice(&[0xaa; 4]);
        let rgba = decode_bc3(&block, 4, 4);
        // Index 2 of the alpha: (6·255 + 0) / 7; of the colour: (2·255 + 0) / 3.
        assert_eq!(&rgba[..4], &[170, 0, 85, 218]);
        assert_eq!(&rgba[4 * 8..4 * 8 + 4], &[170, 0, 85, 255]);
        // a0 <= a1: 6 levels, then 0 and 255.
        assert_eq!(
            bc3_alpha(&[10, 20, 0xff, 0xff, 0xff, 0, 0, 0])[..8],
            [255; 8]
        );
    }

    #[test]
    fn bad_textures_are_refused() {
        assert_eq!(decode(b"xtx"), Err(XtxError::NotXtx));
        assert_eq!(
            decode(&texture(3, 32, 32, 1, 1, &[])),
            Err(XtxError::UnsupportedFormat(3))
        );
        assert_eq!(
            decode(&texture(0, 32, 32, 1, 1, &[0; 16])),
            Err(XtxError::Truncated(16))
        );
        assert!(matches!(
            decode(&texture(0, 1, 1, 2, 1, &[0; 4])),
            Err(XtxError::BadSize(_))
        ));
        assert!(matches!(
            decode(&texture(2, 6, 4, 6, 4, &[0; 24])),
            Err(XtxError::BadSize(_))
        ));
        assert!(matches!(
            decode(&texture(0, u32::MAX, u32::MAX, 1, 1, &[0; 4])),
            Err(XtxError::Truncated(4))
        ));
    }
}
