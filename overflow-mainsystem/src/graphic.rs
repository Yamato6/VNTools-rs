//! Picture formats: `.BGD` backgrounds, `.CGD` event pictures, `.CHR`
//! sprites, `.TEXB` textures, `.ALP` wipe masks and `.MANP` sprite sets.
//!
//! Every format stores rows bottom-up (Windows DIB order) as BGR; the
//! decoders here return top-down RGBA. Header words are little-endian `u32`.
//!
//! | Format | Module             | Decoder        | Pixels                     |
//! |--------|--------------------|----------------|----------------------------|
//! | BGD    | `GObj_BGData.mod`  | `FUN_10001000` | 4-bit ADPCM per channel    |
//! | CGD    | `GObj_CGData.mod`  | `FUN_10001060` | 15-bit deltas, runs        |
//! | CHR    | `GObj_CHRData.mod` | `FUN_10001300` | per-row runs, 7-bit alpha  |
//! | TEXB   | `Texture.mod`      | `FUN_10001140` | raw BGRA                   |
//! | ALP    | `Wipe_AlphaFade.mod` | `FUN_10001070` | raw 8-bit, quarter size  |
//! | MANP   | `GObj_Manpu.mod`   | `FUN_10001680` | `CHR` frames, sequences    |
//!
//! `.CMAP` click maps ([`Cmap`]) are stored top-down.
//!
//! `.CGD` and `.CHR` may end with mouth animations ([`AnimPart`], read by
//! `GObj_SubAnime.mod`).

use thiserror::Error;

/// Errors produced while decoding a picture.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ImageError {
    #[error("data is too short for its header")]
    TooShort,
    #[error("picture of {width}x{height} is too large")]
    TooLarge { width: u32, height: u32 },
    #[error("pixel data ends early")]
    Truncated,
    #[error("row {row} holds more than {width} pixels")]
    RowOverflow { row: u32, width: u32 },
    #[error("pixel data runs past {pixels} pixels")]
    PixelOverflow { pixels: usize },
    #[error("offset {0:#x} is outside the file")]
    BadOffset(u32),
    #[error("missing \"PICT\" magic")]
    BadMagic,
    #[error("animation part at {offset:#x} has a size that does not match its frames")]
    BadPartSize { offset: usize },
}

/// A decoded picture: top-down rows of RGBA.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Largest side accepted (the game's screen is 800x600).
const MAX_SIDE: u32 = 8192;

fn word(data: &[u8], i: usize) -> Result<u32, ImageError> {
    data.get(i * 4..i * 4 + 4)
        .map(|w| u32::from_le_bytes(w.try_into().unwrap()))
        .ok_or(ImageError::TooShort)
}

fn check_size(width: u32, height: u32) -> Result<usize, ImageError> {
    if width > MAX_SIDE || height > MAX_SIDE {
        return Err(ImageError::TooLarge { width, height });
    }
    Ok(width as usize * height as usize)
}

/// Turns bottom-up BGR rows into a top-down RGBA image.
fn from_bgr_bottom_up(width: u32, height: u32, bgr: &[u8]) -> Image {
    let w = width as usize;
    let mut rgba = Vec::with_capacity(w * height as usize * 4);
    if w == 0 {
        return Image {
            width,
            height,
            rgba,
        };
    }
    for row in bgr.chunks_exact(w * 3).rev() {
        for p in row.chunks_exact(3) {
            rgba.extend_from_slice(&[p[2], p[1], p[0], 0xFF]);
        }
    }
    Image {
        width,
        height,
        rgba,
    }
}

/// `.BGD` background.
///
/// ```text
/// +0x00  u32  size of the pixel data (width * height * 3 / 2)
/// +0x04  u32  width
/// +0x08  u32  height
/// +0x0C  u32  0 (never read)
/// +0x10  ...  pixel data
/// ```
///
/// Each pair of pixels takes 3 bytes, one 4-bit code per channel. The three
/// channels (B, G, R) each run their own adaptive delta decoder across the
/// whole picture, starting at value 0 and state 1: `value += DELTA[state][code]`,
/// `state = NEXT[state][code]`, and the output byte is the value modulo 256.
/// Byte 0 holds B then G of the first pixel (low nibble first), byte 1 holds
/// R of the first then R of the second, byte 2 holds B then G of the second.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bgd {
    pub width: u32,
    pub height: u32,
    /// Header word 0.
    pub data_size: u32,
    /// Header word 3.
    pub reserved: u32,
}

/// `DAT_1000a040` in `GObj_BGData.mod`.
const BGD_DELTA: [[i32; 16]; 3] = [
    [
        1, 2, 4, 8, 16, 38, 80, 170, -1, -2, -4, -8, -16, -38, -80, -170,
    ],
    [
        2, 4, 6, 12, 24, 48, 96, 192, -2, -4, -6, -12, -24, -48, -96, -192,
    ],
    [
        5, 10, 20, 30, 50, 80, 130, 210, -5, -10, -20, -30, -50, -80, -130, -210,
    ],
];
/// `DAT_1000a100` in `GObj_BGData.mod`.
const BGD_NEXT: [[u8; 16]; 3] = [
    [0, 0, 0, 1, 1, 1, 1, 1, 0, 0, 0, 1, 1, 1, 1, 1],
    [0, 0, 1, 1, 2, 2, 1, 1, 0, 0, 1, 1, 2, 2, 1, 1],
    [1, 1, 2, 2, 2, 2, 1, 1, 1, 1, 2, 2, 2, 2, 1, 1],
];

impl Bgd {
    pub const HEADER_SIZE: usize = 16;

    pub fn parse(data: &[u8]) -> Result<Self, ImageError> {
        Ok(Self {
            data_size: word(data, 0)?,
            width: word(data, 1)?,
            height: word(data, 2)?,
            reserved: word(data, 3)?,
        })
    }

    /// Decodes a whole `.BGD` file.
    pub fn decode(data: &[u8]) -> Result<Image, ImageError> {
        let h = Self::parse(data)?;
        let pixels = check_size(h.width, h.height)?;
        // The engine decodes width * height / 2 pairs.
        let pairs = pixels / 2;
        let src = data[Self::HEADER_SIZE..]
            .get(..pairs * 3)
            .ok_or(ImageError::Truncated)?;
        let mut bgr = vec![0u8; pixels * 3];
        let mut state = [1usize; 3];
        let mut value = [0i32; 3];
        let mut step = |c: usize, code: u8| {
            let code = usize::from(code);
            value[c] = value[c].wrapping_add(BGD_DELTA[state[c]][code]);
            state[c] = usize::from(BGD_NEXT[state[c]][code]);
            value[c] as u8
        };
        for (s, o) in src.chunks_exact(3).zip(bgr.chunks_exact_mut(6)) {
            o[0] = step(0, s[0] & 15);
            o[1] = step(1, s[0] >> 4);
            o[2] = step(2, s[1] & 15);
            o[5] = step(2, s[1] >> 4);
            o[3] = step(0, s[2] & 15);
            o[4] = step(1, s[2] >> 4);
        }
        Ok(from_bgr_bottom_up(h.width, h.height, &bgr))
    }
}

/// `.CGD` event picture.
///
/// ```text
/// +0x00  u32  file size; without the 16-byte header when word 3 is 0
///             (never read by the engine)
/// +0x04  u32  width
/// +0x08  u32  height
/// +0x0C  u32  offset of an animation block, 0 if none (`FUN_100012a0`
///             hands it to GObj_SubAnime)
/// +0x10  ...  pixel stream, padded to 4 bytes, then the animation block
/// ```
///
/// The pixel stream predicts each pixel from the previous one (starting at
/// black) and runs over the whole picture:
///
/// ```text
/// 0x00..=0x7F  b1  w = b0 << 8 | b1; add to B, G, R the signed 5-bit fields
///                  w & 31, w >> 5 & 31, w >> 10 & 31 (bytes wrap)
/// 0x80..=0xBF      repeat the previous pixel b0 - 0x7F times
/// 0xC0..=0xFE  ... b0 - 0xBF literal BGR pixels; the last one becomes the
///                  previous pixel
/// 0xFF             end
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cgd {
    pub width: u32,
    pub height: u32,
    pub file_size: u32,
    /// Offset of the animation block (header word 3), 0 if none.
    pub anim_offset: u32,
}

fn signed5(v: u16) -> u8 {
    let v = (v & 31) as u8;
    if v > 15 { v.wrapping_sub(32) } else { v }
}

impl Cgd {
    pub const HEADER_SIZE: usize = 16;

    pub fn parse(data: &[u8]) -> Result<Self, ImageError> {
        Ok(Self {
            file_size: word(data, 0)?,
            width: word(data, 1)?,
            height: word(data, 2)?,
            anim_offset: word(data, 3)?,
        })
    }

    /// The animation block, if the header points at one.
    pub fn anim_block<'a>(&self, data: &'a [u8]) -> Result<Option<&'a [u8]>, ImageError> {
        if self.anim_offset == 0 {
            return Ok(None);
        }
        data.get(self.anim_offset as usize..)
            .map(Some)
            .ok_or(ImageError::BadOffset(self.anim_offset))
    }

    /// Decodes a whole `.CGD` file. Returns the picture and the offset just
    /// past the `0xFF` end code.
    pub fn decode(data: &[u8]) -> Result<(Image, usize), ImageError> {
        let h = Self::parse(data)?;
        let pixels = check_size(h.width, h.height)?;
        let mut bgr = Vec::with_capacity(pixels * 3);
        let mut prev = [0u8; 3];
        let mut p = Self::HEADER_SIZE;
        let byte = |i: usize| data.get(i).copied().ok_or(ImageError::Truncated);
        loop {
            let b = byte(p)?;
            match b {
                0x00..=0x7F => {
                    let w = u16::from_be_bytes([b, byte(p + 1)?]);
                    p += 2;
                    prev[0] = prev[0].wrapping_add(signed5(w));
                    prev[1] = prev[1].wrapping_add(signed5(w >> 5));
                    prev[2] = prev[2].wrapping_add(signed5(w >> 10));
                    bgr.extend_from_slice(&prev);
                }
                0x80..=0xBF => {
                    p += 1;
                    for _ in 0..b - 0x7F {
                        bgr.extend_from_slice(&prev);
                    }
                }
                0xC0..=0xFE => {
                    let n = usize::from(b - 0xBF) * 3;
                    let run = data.get(p + 1..p + 1 + n).ok_or(ImageError::Truncated)?;
                    bgr.extend_from_slice(run);
                    prev.copy_from_slice(&run[n - 3..]);
                    p += 1 + n;
                }
                0xFF => {
                    p += 1;
                    break;
                }
            }
            if bgr.len() > pixels * 3 {
                return Err(ImageError::PixelOverflow { pixels });
            }
        }
        // The engine trusts the stream; a short one would leave pixels
        // unset, which no shipped picture does.
        if bgr.len() != pixels * 3 {
            return Err(ImageError::Truncated);
        }
        Ok((from_bgr_bottom_up(h.width, h.height, &bgr), p))
    }
}

/// `.CHR` sprite (also the frames of `.MANP`).
///
/// ```text
/// +0x00  u32  size of the whole sprite, animation block included
/// +0x04  u32  end of the row data = offset of the animation block
/// +0x08  u32  width
/// +0x0C  u32  height
/// +0x10  u32  x on the 800x600 screen
/// +0x14  u32  y
/// +0x18  u32  0
/// +0x1C  u32  0
/// +0x20  ...  rows, bottom-up, each ended by 0xFF
/// ```
///
/// Row codes (`FUN_10001300` draws them, `FUN_10001000` skips rows):
///
/// ```text
/// 0x00..=0x7E  B G R  one translucent pixel, straight colour; loading it
///                     (`FUN_10001050`) multiplies it by (b0 + 1) / 128, then
///                     dst = dst * (254 - 2 * b0) / 256 + colour
/// 0x7F..=0x9E  B G R  b0 - 0x7E opaque pixels of one colour
/// 0x9F..=0xFE         skip b0 - 0x9E transparent pixels
/// 0xFF                end of row; pixels left in the row are transparent
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chr {
    pub size: u32,
    /// Offset of the animation block (and end of the rows).
    pub rows_end: u32,
    pub width: u32,
    pub height: u32,
    pub x: i32,
    pub y: i32,
    pub reserved: [u32; 2],
}

/// A translucent `.CHR` pixel as straight RGBA: the colour is stored
/// straight, and the engine blends with coverage `(2 * code + 2) / 256`.
fn chr_translucent(code: u8, b: u8, g: u8, r: u8) -> [u8; 4] {
    let cover = 2 * u32::from(code) + 2;
    [r, g, b, (cover * 255 / 256) as u8]
}

impl Chr {
    pub const HEADER_SIZE: usize = 32;

    pub fn parse(data: &[u8]) -> Result<Self, ImageError> {
        Ok(Self {
            size: word(data, 0)?,
            rows_end: word(data, 1)?,
            width: word(data, 2)?,
            height: word(data, 3)?,
            x: word(data, 4)? as i32,
            y: word(data, 5)? as i32,
            reserved: [word(data, 6)?, word(data, 7)?],
        })
    }

    /// The animation block after the rows (its first word is 0 when empty).
    pub fn anim_block<'a>(&self, data: &'a [u8]) -> Result<&'a [u8], ImageError> {
        data.get(self.rows_end as usize..)
            .ok_or(ImageError::BadOffset(self.rows_end))
    }

    /// Decodes a sprite. Returns the picture and the offset after the last
    /// row's end code.
    pub fn decode(data: &[u8]) -> Result<(Image, usize), ImageError> {
        let h = Self::parse(data)?;
        let pixels = check_size(h.width, h.height)?;
        let w = h.width as usize;
        let mut rgba = vec![0u8; pixels * 4];
        let mut p = Self::HEADER_SIZE;
        let byte = |i: usize| data.get(i).copied().ok_or(ImageError::Truncated);
        let overflow = |row| ImageError::RowOverflow {
            row,
            width: h.width,
        };
        for row in 0..h.height {
            let line = (h.height - 1 - row) as usize * w * 4;
            let mut x = 0usize;
            loop {
                let b = byte(p)?;
                match b {
                    0x00..=0x9E => {
                        let c = data.get(p + 1..p + 4).ok_or(ImageError::Truncated)?;
                        p += 4;
                        let (px, n) = if b <= 0x7E {
                            (chr_translucent(b, c[0], c[1], c[2]), 1)
                        } else {
                            ([c[2], c[1], c[0], 0xFF], usize::from(b - 0x7E))
                        };
                        if x + n > w {
                            return Err(overflow(row));
                        }
                        for k in x..x + n {
                            rgba[line + k * 4..line + k * 4 + 4].copy_from_slice(&px);
                        }
                        x += n;
                    }
                    0x9F..=0xFE => {
                        p += 1;
                        x += usize::from(b - 0x9E);
                        if x > w {
                            return Err(overflow(row));
                        }
                    }
                    0xFF => {
                        p += 1;
                        break;
                    }
                }
            }
        }
        Ok((
            Image {
                width: h.width,
                height: h.height,
                rgba,
            },
            p,
        ))
    }
}

/// `.TEXB` texture: `u32 width`, `u32 height`, then bottom-up BGRA rows with
/// straight alpha. `Texture.mod` (`FUN_10001140`) premultiplies it into a
/// 7-bit alpha (`a * 128 / 255`) when loading.
pub fn decode_texb(data: &[u8]) -> Result<Image, ImageError> {
    let (width, height) = (word(data, 0)?, word(data, 1)?);
    let pixels = check_size(width, height)?;
    let src = data.get(8..8 + pixels * 4).ok_or(ImageError::Truncated)?;
    let mut rgba = Vec::with_capacity(pixels * 4);
    if width > 0 {
        for row in src.chunks_exact(width as usize * 4).rev() {
            for p in row.chunks_exact(4) {
                rgba.extend_from_slice(&[p[2], p[1], p[0], p[3]]);
            }
        }
    }
    Ok(Image {
        width,
        height,
        rgba,
    })
}

/// `.ALP` wipe mask (`Wipe_AlphaFade.mod`): `u32 width`, `u32 height`, then
/// one byte per pixel in bottom-up rows. Each byte covers 4x4 screen pixels
/// (the game's masks are 200x150). Returned as top-down grey RGBA.
pub fn decode_alp(data: &[u8]) -> Result<Image, ImageError> {
    let (width, height) = (word(data, 0)?, word(data, 1)?);
    let pixels = check_size(width, height)?;
    let src = data.get(8..8 + pixels).ok_or(ImageError::Truncated)?;
    let rgba = if width == 0 {
        Vec::new()
    } else {
        src.chunks_exact(width as usize)
            .rev()
            .flatten()
            .flat_map(|&v| [v, v, v, 0xFF])
            .collect()
    };
    Ok(Image {
        width,
        height,
        rgba,
    })
}

/// `.CMAP` click map (`ClickableMap.mod`): `u32 width`, `u32 height`, then
/// one region id per pixel in **top-down** rows, unlike the pictures; 0 is
/// no region. `FUN_100010e0` widens the ids to u16 and `FUN_10001040`
/// answers a mouse position with the id at `(x - left, y - top)`. The game's
/// one map, `KaisouMap.CMAP`, is placed at (0, 116) over `kaisou.BGD` and
/// holds the 11 character buttons of the recollection screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cmap {
    pub width: u32,
    pub height: u32,
    /// Region ids, top-down rows.
    pub ids: Vec<u8>,
}

impl Cmap {
    pub fn parse(data: &[u8]) -> Result<Self, ImageError> {
        let (width, height) = (word(data, 0)?, word(data, 1)?);
        let pixels = check_size(width, height)?;
        let ids = data.get(8..8 + pixels).ok_or(ImageError::Truncated)?;
        Ok(Self {
            width,
            height,
            ids: ids.to_vec(),
        })
    }

    /// The region at `(x, y)` from the map's top left, 0 for none or
    /// outside.
    pub fn region_at(&self, x: i32, y: i32) -> u8 {
        if x < 0 || y < 0 || x as u32 >= self.width || y as u32 >= self.height {
            return 0;
        }
        self.ids[y as usize * self.width as usize + x as usize]
    }

    /// The map as a picture: each region in its own colour, no region
    /// transparent.
    pub fn to_image(&self) -> Image {
        let rgba = self
            .ids
            .iter()
            .flat_map(|&id| {
                if id == 0 {
                    [0; 4]
                } else {
                    let n = u32::from(id);
                    [
                        (n * 97 % 200 + 55) as u8,
                        (n * 57 % 200 + 55) as u8,
                        (n * 151 % 200 + 55) as u8,
                        0xFF,
                    ]
                }
            })
            .collect();
        Image {
            width: self.width,
            height: self.height,
            rgba,
        }
    }
}

/// One animated part of a `.CGD` or `.CHR` (`GObj_SubAnime.mod`): a
/// rectangle with a few frames drawn over the picture. Every part in the
/// game is a mouth with three frames, moved by `scrth.dll` while the voice
/// of character [`AnimPart::character`] plays.
///
/// ```text
/// +0x00  u32  size of the part, this word included
/// +0x04  i16  character (the first argument of `chr_set`)
/// +0x06  i16  variant (scrth.dll always asks for 0)
/// +0x08  i16  frame count
/// +0x0A  i16  unused
/// +0x0C  i16  x, i16 y (from the picture's top left), u16 width, u16 height
/// +0x14  frames: bottom-up rows of BGRA, alpha 0 (clear) to 128 (opaque)
/// ```
///
/// A block is a list of parts ended by a 0 size word. `FUN_10002400` loads a
/// part and premultiplies its colours by `alpha / 128`; `FUN_10002530`
/// copies pixels with alpha of 128 and more, skips 0, and blends the others
/// as `dst * (256 - 2 * alpha) / 256 + colour`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnimPart<'a> {
    pub character: i16,
    pub variant: i16,
    pub frame_count: u16,
    pub reserved: u16,
    pub x: i16,
    pub y: i16,
    pub width: u16,
    pub height: u16,
    /// `frame_count` frames of `width * height` BGRA pixels.
    pub pixels: &'a [u8],
}

impl AnimPart<'_> {
    pub const HEADER_SIZE: usize = 20;

    /// Frame `index`, top-down RGBA with straight alpha.
    pub fn frame(&self, index: usize) -> Option<Image> {
        let size = self.width as usize * self.height as usize * 4;
        if index >= self.frame_count as usize || size == 0 {
            return None;
        }
        let bgra = self.pixels.get(index * size..(index + 1) * size)?;
        let mut rgba = Vec::with_capacity(size);
        for row in bgra.chunks_exact(self.width as usize * 4).rev() {
            for p in row.chunks_exact(4) {
                let alpha = if p[3] >= 0x80 {
                    0xFF
                } else {
                    (u32::from(p[3]) * 255 / 128) as u8
                };
                rgba.extend_from_slice(&[p[2], p[1], p[0], alpha]);
            }
        }
        Some(Image {
            width: u32::from(self.width),
            height: u32::from(self.height),
            rgba,
        })
    }
}

/// Reads an animation block ([`Cgd::anim_block`], [`Chr::anim_block`]).
/// An empty block has no parts. Returns the parts and the offset just past
/// the ending 0 word.
pub fn parse_anim(block: &[u8]) -> Result<(Vec<AnimPart<'_>>, usize), ImageError> {
    let mut parts = Vec::new();
    if block.is_empty() {
        return Ok((parts, 0));
    }
    let mut p = 0;
    loop {
        let at = |i: usize| -> Result<[u8; 2], ImageError> {
            block
                .get(p + i..p + i + 2)
                .map(|w| [w[0], w[1]])
                .ok_or(ImageError::Truncated)
        };
        let size = block
            .get(p..p + 4)
            .map(|w| u32::from_le_bytes(w.try_into().unwrap()) as usize)
            .ok_or(ImageError::Truncated)?;
        if size == 0 {
            return Ok((parts, p + 4));
        }
        let (width, height) = (u16::from_le_bytes(at(16)?), u16::from_le_bytes(at(18)?));
        let frame_count = u16::from_le_bytes(at(8)?);
        check_size(u32::from(width), u32::from(height))?;
        let pixels = usize::from(frame_count) * usize::from(width) * usize::from(height) * 4;
        if size != AnimPart::HEADER_SIZE + pixels {
            return Err(ImageError::BadPartSize { offset: p });
        }
        let data = block
            .get(p + AnimPart::HEADER_SIZE..p + size)
            .ok_or(ImageError::Truncated)?;
        parts.push(AnimPart {
            character: i16::from_le_bytes(at(4)?),
            variant: i16::from_le_bytes(at(6)?),
            frame_count,
            reserved: u16::from_le_bytes(at(10)?),
            x: i16::from_le_bytes(at(12)?),
            y: i16::from_le_bytes(at(14)?),
            width,
            height,
            pixels: data,
        });
        p += size;
    }
}

/// `.MANP` sprite set (`GObj_Manpu.mod`): chunks of a 4-byte tag and a u32
/// size, ending with `ENDE`.
///
/// ```text
/// "PICT" u32 size  (i32 id, u32 offset)[] ended by id -1, offsets from the
///                  chunk data; then one `.CHR` per frame
/// "SEQS" u32 size  animation programs, see [`Seqs`]
/// "ENDE" u32 0
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manp<'a> {
    /// `(id, data)` of each frame; the data is a complete `.CHR`.
    pub frames: Vec<(i32, &'a [u8])>,
    pub seqs: Seqs,
}

/// A `.MANP` chunk: its tag and data.
type Chunk<'a> = ([u8; 4], &'a [u8]);

/// Reads the chunks of a `.MANP` up to and without `ENDE`.
fn manp_chunks(data: &[u8]) -> Result<Vec<Chunk<'_>>, ImageError> {
    let mut chunks = Vec::new();
    let mut p = 0;
    loop {
        let head = data.get(p..p + 8).ok_or(ImageError::Truncated)?;
        let tag: [u8; 4] = head[..4].try_into().unwrap();
        let size = u32::from_le_bytes(head[4..].try_into().unwrap());
        if &tag == b"ENDE" {
            return Ok(chunks);
        }
        let body = data
            .get(p + 8..p + 8 + size as usize)
            .ok_or(ImageError::BadOffset(size))?;
        chunks.push((tag, body));
        p += 8 + size as usize;
    }
}

impl<'a> Manp<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Self, ImageError> {
        if data.get(..4) != Some(b"PICT".as_slice()) {
            return Err(ImageError::BadMagic);
        }
        let chunks = manp_chunks(data)?;
        let pict = chunks[0].1;
        let mut frames = Vec::new();
        let mut p = 0;
        loop {
            let id = word(pict.get(p..).unwrap_or(&[]), 0)? as i32;
            if id == -1 {
                break;
            }
            let off = word(pict.get(p..).unwrap_or(&[]), 1)?;
            let start = off as usize;
            let size = word(pict.get(start..).unwrap_or(&[]), 0)
                .map_err(|_| ImageError::BadOffset(off))?;
            let frame = pict
                .get(start..start + size as usize)
                .ok_or(ImageError::BadOffset(off))?;
            frames.push((id, frame));
            p += 8;
        }
        let seqs = match chunks.iter().find(|(tag, _)| tag == b"SEQS") {
            Some((_, body)) => Seqs::parse(body)?,
            None => Seqs::default(),
        };
        Ok(Self { frames, seqs })
    }
}

/// One instruction of a `.MANP` animation: `op << 24 | argument`
/// (`FUN_10001680`). Times are milliseconds of the engine's timer, counted
/// from the previous wait, so the animation does not drift.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeqOp {
    /// `00`: end of the sequence; returns to the caller of a `Random`, or
    /// stops.
    End,
    /// `10 n`: show frame `n` (a `PICT` id) at the next wait.
    Frame(u32),
    /// `11`: show nothing.
    Hide,
    /// `20 n`: wait `n` ms.
    Wait(u32),
    /// `21 n`: wait `n` ms at a resting point: the object reports itself as
    /// idle here, and does not go on while it is held.
    Rest(u32),
    /// `80 n`: start a loop run `n` times (0: forever).
    Loop(u32),
    /// `81`: end of a `Loop`.
    LoopEnd,
    /// `82 n`: start a loop that repeats until `n` ms have passed.
    TimedLoop(u32),
    /// `83`: end of a `TimedLoop`.
    TimedLoopEnd,
    /// `90 n`: run one of the `n` sequence ids that follow, picked at
    /// random, then go on after them.
    Random(u32),
    Unknown(u32),
}

impl SeqOp {
    pub fn decode(word: u32) -> Self {
        let arg = word & 0xFF_FFFF;
        match word >> 24 {
            0x00 => Self::End,
            0x10 => Self::Frame(arg),
            0x11 => Self::Hide,
            0x20 => Self::Wait(arg),
            0x21 => Self::Rest(arg),
            0x80 => Self::Loop(arg),
            0x81 => Self::LoopEnd,
            0x82 => Self::TimedLoop(arg),
            0x83 => Self::TimedLoopEnd,
            0x90 => Self::Random(arg),
            _ => Self::Unknown(word),
        }
    }
}

/// The `SEQS` chunk of a `.MANP`: `(i32 id, u32 offset)` pairs ended by id
/// -1, then the instruction words; offsets are bytes from the chunk data.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Seqs {
    /// `(id, offset)` of each sequence.
    pub sequences: Vec<(i32, u32)>,
    /// The whole chunk as words.
    pub words: Vec<u32>,
}

impl Seqs {
    pub fn parse(body: &[u8]) -> Result<Self, ImageError> {
        let words: Vec<u32> = body
            .chunks_exact(4)
            .map(|w| u32::from_le_bytes(w.try_into().unwrap()))
            .collect();
        let mut sequences = Vec::new();
        let mut i = 0;
        loop {
            let id = *words.get(i).ok_or(ImageError::Truncated)? as i32;
            if id == -1 {
                break;
            }
            let off = *words.get(i + 1).ok_or(ImageError::Truncated)?;
            if off % 4 != 0 || off as usize / 4 >= words.len() {
                return Err(ImageError::BadOffset(off));
            }
            sequences.push((id, off));
            i += 2;
        }
        Ok(Self { sequences, words })
    }

    /// The instructions of sequence `id`, up to and with its `End`. The
    /// words after a `Random` are sequence ids, not instructions.
    pub fn sequence(&self, id: i32) -> Option<Vec<SeqOp>> {
        let &(_, off) = self.sequences.iter().find(|(i, _)| *i == id)?;
        let mut ops = Vec::new();
        let mut i = off as usize / 4;
        while let Some(&w) = self.words.get(i) {
            let op = SeqOp::decode(w);
            ops.push(op);
            i += 1;
            match op {
                SeqOp::End => return Some(ops),
                SeqOp::Random(n) => i += n as usize,
                _ => {}
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(words: &[u32]) -> Vec<u8> {
        words.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    #[test]
    fn cgd_codes() {
        let mut d = header(&[0, 2, 2, 0]);
        // literal (1, 2, 3); delta +1 B, -1 G, 0 R; run of 2; end.
        d.extend_from_slice(&[0xC0, 1, 2, 3]);
        let w: u16 = 1 | (31 << 5);
        d.extend_from_slice(&w.to_be_bytes());
        d.extend_from_slice(&[0x81, 0xFF]);
        let (img, end) = Cgd::decode(&d).unwrap();
        assert_eq!(end, d.len());
        // Bottom-up: first two pixels are the bottom row.
        assert_eq!(&img.rgba[8..16], &[3, 2, 1, 255, 3, 1, 2, 255]);
        assert_eq!(&img.rgba[0..8], &[3, 1, 2, 255, 3, 1, 2, 255]);
    }

    #[test]
    fn chr_codes() {
        let mut d = header(&[0, 0, 3, 1, 0, 0, 0, 0]);
        // skip 1, opaque run of 1, translucent code 0x3F (coverage 128/256).
        d.extend_from_slice(&[0x9F, 0x7F, 10, 20, 30, 0x3F, 50, 50, 50, 0xFF]);
        let (img, end) = Chr::decode(&d).unwrap();
        assert_eq!(end, d.len());
        assert_eq!(&img.rgba[0..4], &[0, 0, 0, 0]);
        assert_eq!(&img.rgba[4..8], &[30, 20, 10, 255]);
        assert_eq!(&img.rgba[8..12], &[50, 50, 50, 127]);
        let mut bad = header(&[0, 0, 1, 1, 0, 0, 0, 0]);
        bad.extend_from_slice(&[0x80, 0, 0, 0, 0xFF]);
        assert_eq!(
            Chr::decode(&bad),
            Err(ImageError::RowOverflow { row: 0, width: 1 })
        );
    }

    #[test]
    fn bgd_first_codes() {
        // Code 0 in state 1 adds 2 to every channel.
        let mut d = header(&[3, 2, 1, 0]);
        d.extend_from_slice(&[0, 0, 0]);
        let img = Bgd::decode(&d).unwrap();
        assert_eq!(img.rgba, [2, 2, 2, 255, 3, 3, 3, 255]);
    }

    #[test]
    fn zero_width_is_an_empty_picture() {
        let img = Bgd::decode(&header(&[0, 0, 5, 0])).unwrap();
        assert!(img.rgba.is_empty());
        let mut d = header(&[0, 0, 3, 0]);
        d.extend_from_slice(&[0xFF]);
        let _ = Cgd::decode(&d);
    }

    #[test]
    fn short_data_is_an_error() {
        assert_eq!(Bgd::decode(&[0; 8]), Err(ImageError::TooShort));
        assert_eq!(
            Cgd::decode(&header(&[0, 1, 1, 0])),
            Err(ImageError::Truncated)
        );
    }

    #[test]
    fn cmap_rows_are_top_down() {
        let mut d = header(&[2, 2]);
        d.extend_from_slice(&[0, 1, 2, 0]);
        let map = Cmap::parse(&d).unwrap();
        assert_eq!(map.region_at(1, 0), 1);
        assert_eq!(map.region_at(0, 1), 2);
        assert_eq!(map.region_at(2, 0), 0);
        assert_eq!(map.region_at(-1, 0), 0);
        let img = map.to_image();
        assert_eq!(img.rgba[3], 0);
        assert_eq!(img.rgba[7], 255);
        assert_eq!(Cmap::parse(&header(&[2, 2])), Err(ImageError::Truncated));
    }

    #[test]
    fn alp_rows_are_bottom_up() {
        let mut d = header(&[2, 2]);
        d.extend_from_slice(&[1, 2, 3, 4]);
        let img = decode_alp(&d).unwrap();
        let grey: Vec<u8> = img.rgba.chunks(4).map(|p| p[0]).collect();
        assert_eq!(grey, [3, 4, 1, 2]);
    }

    #[test]
    fn anim_parts() {
        // One part: character 3, 2 frames of 1x2.
        let mut d = 36u32.to_le_bytes().to_vec();
        for v in [3u16, 0, 2, 0, 10, 20, 1, 2] {
            d.extend_from_slice(&v.to_le_bytes());
        }
        // Frame 0: bottom row opaque, top row half covered.
        d.extend_from_slice(&[1, 2, 3, 0x80, 4, 5, 6, 0x40]);
        d.extend_from_slice(&[0, 0, 0, 0, 7, 7, 7, 0x90]);
        d.extend_from_slice(&[0; 4]);
        let (parts, end) = parse_anim(&d).unwrap();
        assert_eq!(end, d.len());
        assert_eq!(parts.len(), 1);
        let part = &parts[0];
        assert_eq!((part.character, part.x, part.y), (3, 10, 20));
        let f = part.frame(0).unwrap();
        assert_eq!(f.rgba, [6, 5, 4, 127, 3, 2, 1, 255]);
        assert_eq!(part.frame(1).unwrap().rgba, [7, 7, 7, 255, 0, 0, 0, 0]);
        assert_eq!(part.frame(2), None);
        assert_eq!(parse_anim(&[]).unwrap().0.len(), 0);
        d[0] = 40;
        assert_eq!(parse_anim(&d), Err(ImageError::BadPartSize { offset: 0 }));
    }

    #[test]
    fn manp_sequences() {
        // One frame (an empty 0x0 CHR), one sequence: frame 0, wait 83,
        // loop 2 { hide, rest 41 }, end.
        let mut pict = header(&[0, 12, u32::MAX]);
        pict.extend_from_slice(&header(&[32, 32, 0, 0, 0, 0, 0, 0]));
        let seqs = header(&[
            0,
            12,
            u32::MAX,
            0x1000_0000,
            0x2000_0053,
            0x8000_0002,
            0x1100_0000,
            0x2100_0029,
            0x8100_0000,
            0,
        ]);
        let mut d = b"PICT".to_vec();
        d.extend_from_slice(&(pict.len() as u32).to_le_bytes());
        d.extend_from_slice(&pict);
        d.extend_from_slice(b"SEQS");
        d.extend_from_slice(&(seqs.len() as u32).to_le_bytes());
        d.extend_from_slice(&seqs);
        d.extend_from_slice(b"ENDE\0\0\0\0");
        let m = Manp::parse(&d).unwrap();
        assert_eq!(m.frames.len(), 1);
        assert_eq!(m.frames[0].1.len(), 32);
        assert_eq!(
            m.seqs.sequence(0).unwrap(),
            [
                SeqOp::Frame(0),
                SeqOp::Wait(83),
                SeqOp::Loop(2),
                SeqOp::Hide,
                SeqOp::Rest(41),
                SeqOp::LoopEnd,
                SeqOp::End
            ]
        );
        assert_eq!(m.seqs.sequence(1), None);
    }
}
