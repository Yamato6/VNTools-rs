//! Pixel codecs used by the graphics in `GRAPHIC.DAT`.
//!
//! Apart from `.bmp` (and the 16-byte rectangle of build 201 `.sanm`,
//! handled in [`crate::graphic`]), none of the formats carries a header:
//! the engine knows every size up front. All of them store rows
//! **bottom-up** (like a BMP without its headers) and pixels as `B, G, R`.
//! Decoded [`Image`]s are always top-down and in `R, G, B(, A)` order.
//!
//! * [`decode_crgb`]: opaque 24-bit image, RLE plus delta coding
//!   (`LoadRgb` in the CPU DLLs).
//! * [`decode_char`]: 24-bit sprite with alpha, run-length coded per row
//!   (`DecodeChr`).
//! * [`decode_bgr`] / [`decode_gray`]: uncompressed 24-bit and 8-bit pixels.
//! * [`decode_map`]: uncompressed 8-bit click maps, stored top-down.
//! * [`decode_bmp`]: a plain 24-bit Windows bitmap.

use thiserror::Error;

/// Width of the game screen. Full-screen images (`.crgb`, `.char`, masks)
/// use it.
pub const SCREEN_WIDTH: u32 = 800;
/// Height of the game screen.
pub const SCREEN_HEIGHT: u32 = 600;

/// Errors produced while decoding an image.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ImageError {
    /// The data ended in the middle of the image.
    #[error("image data ended early ({0})")]
    Truncated(&'static str),
    /// The data decodes to more pixels than the image holds.
    #[error("image data overflows a {width}x{height} image")]
    Overflow { width: u32, height: u32 },
    /// The stream ended cleanly but did not fill the image.
    #[error("image data fills {pixels} of {expected} pixels")]
    Underflow { pixels: usize, expected: usize },
    /// An uncompressed image has the wrong number of bytes.
    #[error("expected {expected} bytes of pixels, found {actual}")]
    BadSize { expected: usize, actual: usize },
    /// The dimensions of the image cannot be worked out from its name and
    /// size.
    #[error("unknown image dimensions for {name:?} ({size} bytes)")]
    UnknownSize { name: String, size: usize },
    /// The file name does not belong to a known image format.
    #[error("{0:?} is not a known image format")]
    UnknownFormat(String),
    /// An `.anim` file is malformed.
    #[error("bad animation: {0}")]
    BadAnim(String),
    /// The header of a format that has one (`.sanm`, `.bmp`) is malformed
    /// or uses a variant this crate does not read.
    #[error("bad header: {0}")]
    BadHeader(&'static str),
}

/// Layout of the pixels of an [`Image`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelFormat {
    /// 8-bit `R, G, B`.
    Rgb8,
    /// 8-bit `R, G, B, A`, straight (not premultiplied) alpha.
    Rgba8,
    /// One 8-bit channel (masks, alpha maps, hit maps).
    Gray8,
}

impl PixelFormat {
    /// Bytes per pixel.
    pub fn bytes_per_pixel(self) -> usize {
        match self {
            Self::Rgb8 => 3,
            Self::Rgba8 => 4,
            Self::Gray8 => 1,
        }
    }
}

/// A decoded image, rows top-down.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub format: PixelFormat,
    /// `width * height * bytes_per_pixel` bytes, rows top-down.
    pub pixels: Vec<u8>,
}

impl Image {
    fn row_bytes(&self) -> usize {
        self.width as usize * self.format.bytes_per_pixel()
    }

    /// The pixel bytes of row `y` (0 = top).
    pub fn row(&self, y: u32) -> &[u8] {
        let len = self.row_bytes();
        let start = y as usize * len;
        &self.pixels[start..start + len]
    }
}

/// Pixels in a picture. The sizes come from file headers, so a product
/// that does not fit in `usize` is an error, not a wrap-around.
fn pixel_count(width: u32, height: u32) -> Result<usize, ImageError> {
    (width as usize)
        .checked_mul(height as usize)
        .ok_or(ImageError::Overflow { width, height })
}

/// Bytes of a picture with `bpp` bytes per pixel, checked like [`pixel_count`].
fn byte_count(width: u32, height: u32, bpp: usize) -> Result<usize, ImageError> {
    pixel_count(width, height)?
        .checked_mul(bpp)
        .ok_or(ImageError::Overflow { width, height })
}

/// Turns rows of `bpp`-byte pixels stored bottom-up into top-down order.
fn flip_rows(pixels: &mut [u8], row_len: usize) {
    if row_len == 0 {
        return;
    }
    let rows = pixels.len() / row_len;
    for y in 0..rows / 2 {
        let (top, bottom) = pixels.split_at_mut((rows - 1 - y) * row_len);
        top[y * row_len..(y + 1) * row_len].swap_with_slice(&mut bottom[..row_len]);
    }
}

/// Swaps `B, G, R` into `R, G, B` in every pixel.
fn bgr_to_rgb(pixels: &mut [u8], bpp: usize) {
    for px in pixels.chunks_exact_mut(bpp) {
        px.swap(0, 2);
    }
}

/// Decodes an uncompressed bottom-up `B, G, R` image (`.dib`, `.edg`,
/// `.cgg`, `.cgm`, `.img` and the raw frames of `.anim` files).
pub fn decode_bgr(data: &[u8], width: u32, height: u32) -> Result<Image, ImageError> {
    let expected = byte_count(width, height, 3)?;
    if data.len() != expected {
        return Err(ImageError::BadSize {
            expected,
            actual: data.len(),
        });
    }
    let mut pixels = data.to_vec();
    bgr_to_rgb(&mut pixels, 3);
    flip_rows(&mut pixels, width as usize * 3);
    Ok(Image {
        width,
        height,
        format: PixelFormat::Rgb8,
        pixels,
    })
}

/// Decodes an uncompressed top-down 8-bit click map (`.map`). The engine
/// copies the file into its hit buffer as stored and reads the value of
/// `(x, y)` at `y * width + x` (`PMAIL.EXE` `0x419f80`), so the rows are
/// not turned over as in [`decode_gray`].
pub fn decode_map(data: &[u8], width: u32, height: u32) -> Result<Image, ImageError> {
    let mut image = decode_gray(data, width, height)?;
    flip_rows(&mut image.pixels, width as usize);
    Ok(image)
}

/// Decodes an uncompressed bottom-up 8-bit image (`.alpf`, `.alpa`,
/// `.alpm`, `.msk`, `.rol`).
pub fn decode_gray(data: &[u8], width: u32, height: u32) -> Result<Image, ImageError> {
    let expected = pixel_count(width, height)?;
    if data.len() != expected {
        return Err(ImageError::BadSize {
            expected,
            actual: data.len(),
        });
    }
    let mut pixels = data.to_vec();
    flip_rows(&mut pixels, width as usize);
    Ok(Image {
        width,
        height,
        format: PixelFormat::Gray8,
        pixels,
    })
}

/// Size of the `BITMAPFILEHEADER` of a `.bmp` file.
const BMP_FILE_HEADER: usize = 14;
/// Size of a `BITMAPINFOHEADER`, the smallest info header read here.
const BMP_INFO_HEADER: usize = 40;

/// Decodes a Windows bitmap as the build 201 data ships them
/// (`PB17_800.BMP` and the `OMAKE\bmp\*.LZ` wallpapers): 24 bits per pixel,
/// uncompressed (`BI_RGB`), rows bottom-up (or top-down when the height is
/// negative) and padded to four bytes. Other bit depths and compressions
/// are rejected.
pub fn decode_bmp(data: &[u8]) -> Result<Image, ImageError> {
    let u16_at = |at: usize| u16::from_le_bytes([data[at], data[at + 1]]);
    let u32_at =
        |at: usize| u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]);
    if data.len() < BMP_FILE_HEADER + BMP_INFO_HEADER || !data.starts_with(b"BM") {
        return Err(ImageError::BadHeader("not a BMP file"));
    }
    let pixel_offset = u32_at(10) as usize;
    if (u32_at(14) as usize) < BMP_INFO_HEADER {
        return Err(ImageError::BadHeader("BMP info header is too small"));
    }
    let width = u32_at(18);
    let raw_height = u32_at(22) as i32;
    if u16_at(26) != 1 || u16_at(28) != 24 || u32_at(30) != 0 {
        return Err(ImageError::BadHeader(
            "only uncompressed 24-bit BMP files are supported",
        ));
    }
    let height = raw_height.unsigned_abs();
    if width == 0 || height == 0 {
        return Err(ImageError::BadHeader("BMP has no pixels"));
    }
    let row = byte_count(width, 1, 3)?;
    let stride = row
        .checked_next_multiple_of(4)
        .ok_or(ImageError::Overflow { width, height })?;
    // The last row needs no padding.
    let needed = stride
        .checked_mul(height as usize - 1)
        .and_then(|n| n.checked_add(row))
        .ok_or(ImageError::Overflow { width, height })?;
    let rows = data
        .get(pixel_offset..)
        .filter(|rows| rows.len() >= needed)
        .ok_or(ImageError::Truncated("BMP pixel rows"))?;
    let mut pixels = Vec::with_capacity(byte_count(width, height, 3)?);
    for y in 0..height as usize {
        pixels.extend_from_slice(&rows[y * stride..y * stride + row]);
    }
    bgr_to_rgb(&mut pixels, 3);
    if raw_height > 0 {
        flip_rows(&mut pixels, row);
    }
    Ok(Image {
        width,
        height,
        format: PixelFormat::Rgb8,
        pixels,
    })
}

/// The packed delta for a 15-bit `.crgb` index: three signed 5-bit
/// components (`-16..=15`) for red, green and blue, combined as
/// `((r * 256) + g) * 256 + b`. The engine precomputes these in a table
/// (`LOCPU.DLL` `0x10001140`).
fn crgb_delta(index: u16) -> u32 {
    let component = |shift: u16| {
        let v = i32::from((index >> shift) & 0x1F);
        if v > 15 { v - 32 } else { v }
    };
    let (r, g, b) = (component(10), component(5), component(0));
    (((r << 8) + g) << 8).wrapping_add(b) as u32
}

/// Decodes a `.crgb` image (`LoadRgb`, `LOCPU.DLL` `0x10001260`).
///
/// The stream is a sequence of commands; the current colour is a 32-bit
/// value whose low three bytes are `B, G, R`:
///
/// | First byte | Bytes | Meaning |
/// |---|---|---|
/// | `00..=7F` | 2 | big-endian 15-bit index: add `crgb_delta` to the colour (plain 32-bit add, so components borrow from each other), emit it |
/// | `80..=BF` | 1 | emit the colour `n - 0x7F` times (1..=64) |
/// | `C0..=FE` | 1 + 3·k | `k = n - 0xBF` literal `B, G, R` pixels (1..=63); the last one becomes the colour |
/// | `FF` | 1 | end of image |
pub fn decode_crgb(data: &[u8], width: u32, height: u32) -> Result<Image, ImageError> {
    let total = pixel_count(width, height)?;
    let expected_bytes = byte_count(width, height, 3)?;
    // Each command makes at most 64 pixels, so the data bounds the output;
    // the header only sets the limit, and must not drive the allocation.
    let mut out: Vec<u8> = Vec::with_capacity(total.min(data.len().saturating_mul(64)) * 3);
    let mut colour: u32 = 0;
    let mut pos = 0usize;
    let overflow = ImageError::Overflow { width, height };

    let emit = |out: &mut Vec<u8>, colour: u32, count: usize| {
        if out.len() / 3 + count > total {
            return false;
        }
        let bytes = colour.to_le_bytes();
        for _ in 0..count {
            out.extend_from_slice(&bytes[..3]);
        }
        true
    };

    loop {
        let &op = data
            .get(pos)
            .ok_or(ImageError::Truncated("missing end marker"))?;
        pos += 1;
        match op {
            0x00..=0x7F => {
                let &lo = data.get(pos).ok_or(ImageError::Truncated("delta"))?;
                pos += 1;
                colour = colour.wrapping_add(crgb_delta(u16::from_be_bytes([op, lo])));
                if !emit(&mut out, colour, 1) {
                    return Err(overflow);
                }
            }
            0x80..=0xBF => {
                if !emit(&mut out, colour, usize::from(op - 0x7F)) {
                    return Err(overflow);
                }
            }
            0xC0..=0xFE => {
                let count = usize::from(op - 0xBF);
                let raw = data
                    .get(pos..pos + count * 3)
                    .ok_or(ImageError::Truncated("literal pixels"))?;
                pos += count * 3;
                for px in raw.chunks_exact(3) {
                    colour = u32::from_le_bytes([px[0], px[1], px[2], 0]);
                    if !emit(&mut out, colour, 1) {
                        return Err(overflow);
                    }
                }
            }
            0xFF => break,
        }
    }

    if out.len() != expected_bytes {
        return Err(ImageError::Underflow {
            pixels: out.len() / 3,
            expected: total,
        });
    }
    bgr_to_rgb(&mut out, 3);
    flip_rows(&mut out, width as usize * 3);
    Ok(Image {
        width,
        height,
        format: PixelFormat::Rgb8,
        pixels: out,
    })
}

/// Converts a `.char` alpha byte (`0..=0x7E`) to 8-bit alpha.
///
/// The SIMD builds of `DecodeChr` blend with weights from a table
/// (`MMX.DLL` `0x100024b0`): source weight `2 * (a + 1)` out of 256, so the
/// opacity is `(a + 1) / 128`.
pub fn char_alpha(a: u8) -> u8 {
    ((u32::from(a) + 1) * 255).div_ceil(128).min(255) as u8
}

/// Decodes a `.char` sprite (`DecodeChr`, `LOCPU.DLL` `0x100023f0`).
///
/// Each row (bottom-up) is a list of commands ending in `FF`:
///
/// | First byte | Bytes | Meaning |
/// |---|---|---|
/// | `00..=7E` | 1 + 3 | one pixel `B, G, R` with alpha [`char_alpha`]`(n)` |
/// | `7F..=9E` | 1 + 3 | `n - 0x7E` opaque pixels (1..=32) of one `B, G, R` colour |
/// | `9F..=FE` | 1 | skip `n - 0x9E` transparent pixels (1..=96) |
/// | `FF` | 1 | end of row; the rest of the row is transparent |
///
/// After the last row the file may hold up to three zero bytes of padding.
pub fn decode_char(data: &[u8], width: u32, height: u32) -> Result<Image, ImageError> {
    let row_len = width as usize * 4;
    let mut pixels = vec![0u8; byte_count(width, height, 4)?];
    let mut pos = 0usize;
    let overflow = ImageError::Overflow { width, height };

    for row in pixels
        .chunks_exact_mut(row_len.max(1))
        .take(height as usize)
    {
        let mut x = 0usize;
        loop {
            let &op = data.get(pos).ok_or(ImageError::Truncated("row"))?;
            pos += 1;
            let (count, alpha) = match op {
                0xFF => break,
                0x9F..=0xFE => {
                    x += usize::from(op - 0x9E);
                    if x > width as usize {
                        return Err(overflow);
                    }
                    continue;
                }
                0x7F..=0x9E => (usize::from(op - 0x7E), 0xFF),
                0x00..=0x7E => (1, char_alpha(op)),
            };
            let bgr = data
                .get(pos..pos + 3)
                .ok_or(ImageError::Truncated("pixel colour"))?;
            pos += 3;
            if x + count > width as usize {
                return Err(overflow);
            }
            for px in row[x * 4..(x + count) * 4].chunks_exact_mut(4) {
                px.copy_from_slice(&[bgr[2], bgr[1], bgr[0], alpha]);
            }
            x += count;
        }
    }
    flip_rows(&mut pixels, row_len);
    Ok(Image {
        width,
        height,
        format: PixelFormat::Rgba8,
        pixels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 24-bit BMP of `width` x `height` with the given rows as stored.
    fn bmp(width: u32, height: i32, stored_rows: &[&[u8]]) -> Vec<u8> {
        let pixels: Vec<u8> = stored_rows.concat();
        let mut data = Vec::new();
        data.extend_from_slice(b"BM");
        data.extend_from_slice(&(54 + pixels.len() as u32).to_le_bytes());
        data.extend_from_slice(&[0; 4]);
        data.extend_from_slice(&54u32.to_le_bytes());
        data.extend_from_slice(&40u32.to_le_bytes());
        data.extend_from_slice(&width.to_le_bytes());
        data.extend_from_slice(&height.to_le_bytes());
        data.extend_from_slice(&1u16.to_le_bytes());
        data.extend_from_slice(&24u16.to_le_bytes());
        data.extend_from_slice(&[0; 24]);
        data.extend_from_slice(&pixels);
        data
    }

    #[test]
    fn bmp_rows_are_padded_and_flipped() {
        // 1 pixel wide: 3 bytes of pixel and 1 of padding per row.
        let data = bmp(1, 2, &[&[1, 2, 3, 0], &[4, 5, 6, 0]]);
        let image = decode_bmp(&data).unwrap();
        assert_eq!((image.width, image.height), (1, 2));
        assert_eq!(image.pixels, [6, 5, 4, 3, 2, 1]);
        // A negative height means top-down rows; the last row may omit
        // its padding.
        let data = bmp(1, -2, &[&[1, 2, 3, 0], &[4, 5, 6]]);
        assert_eq!(decode_bmp(&data).unwrap().pixels, [3, 2, 1, 6, 5, 4]);
    }

    #[test]
    fn bmp_rejects_what_it_cannot_read() {
        let good = bmp(1, 1, &[&[1, 2, 3, 0]]);
        assert!(matches!(
            decode_bmp(&good[..40]),
            Err(ImageError::BadHeader(_))
        ));
        let mut eight_bit = good.clone();
        eight_bit[28] = 8;
        assert!(matches!(
            decode_bmp(&eight_bit),
            Err(ImageError::BadHeader(_))
        ));
        assert!(matches!(
            decode_bmp(&good[..56]),
            Err(ImageError::Truncated(_))
        ));
        let mut far = good.clone();
        far[10..14].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(decode_bmp(&far), Err(ImageError::Truncated(_))));
    }

    #[test]
    fn crgb_delta_components() {
        assert_eq!(crgb_delta(0), 0);
        // +1 blue, +1 green, +1 red.
        assert_eq!(crgb_delta(0b00001_00001_00001), 0x0001_0101);
        // -1 blue only: a plain 32-bit add of -1.
        assert_eq!(crgb_delta(0b00000_00000_11111), u32::MAX);
        // -16 red, +15 green, -16 blue.
        assert_eq!(
            crgb_delta(0b10000_01111_10000),
            ((-16i32 << 16) + (15 << 8) - 16) as u32
        );
    }

    #[test]
    fn crgb_commands() {
        // 2x2 image, bottom row first.
        let data = [
            0xC0, 10, 20, 30, // literal (B,G,R) = (10,20,30)
            0x04, 0x21, // delta +1/+1/+1 -> (11,21,31)
            0x81, // repeat twice
            0xFF,
        ];
        let img = decode_crgb(&data, 2, 2).unwrap();
        assert_eq!(img.format, PixelFormat::Rgb8);
        // Top row is the second stored row: two repeats of (11,21,31).
        assert_eq!(img.row(0), &[31, 21, 11, 31, 21, 11]);
        assert_eq!(img.row(1), &[30, 20, 10, 31, 21, 11]);
    }

    #[test]
    fn crgb_delta_borrows_between_components() {
        // Blue 0 minus 1 borrows from green, as the engine's 32-bit add does.
        let data = [0xC0, 0, 5, 0, 0x00, 0x1F, 0xFF];
        let img = decode_crgb(&data, 2, 1).unwrap();
        assert_eq!(img.pixels, [0, 5, 0, 0, 4, 0xFF]);
    }

    #[test]
    fn crgb_size_errors() {
        assert_eq!(
            decode_crgb(&[0x81, 0xFF], 1, 1),
            Err(ImageError::Overflow {
                width: 1,
                height: 1
            })
        );
        assert_eq!(
            decode_crgb(&[0xFF], 1, 1),
            Err(ImageError::Underflow {
                pixels: 0,
                expected: 1
            })
        );
        assert!(matches!(
            decode_crgb(&[0x80], 1, 1),
            Err(ImageError::Truncated(_))
        ));
    }

    #[test]
    fn char_rows() {
        // 4x2 sprite, bottom row first.
        let data = [
            0xA0, // skip 2
            0x80, 1, 2, 3,    // 2 opaque pixels (B,G,R) = (1,2,3)
            0xFF, // end of bottom row
            0x7E, 4, 5, 6,    // one pixel, alpha 0x7E
            0xFF, // end of top row; rest transparent
            0, 0, // padding
        ];
        let img = decode_char(&data, 4, 2).unwrap();
        assert_eq!(img.format, PixelFormat::Rgba8);
        assert_eq!(
            img.row(0),
            &[6, 5, 4, 254, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
        );
        assert_eq!(
            img.row(1),
            &[0, 0, 0, 0, 0, 0, 0, 0, 3, 2, 1, 255, 3, 2, 1, 255]
        );
    }

    #[test]
    fn char_alpha_scale() {
        assert_eq!(char_alpha(0), 2);
        assert_eq!(char_alpha(0x3F), 128);
        assert_eq!(char_alpha(0x7E), 254);
    }

    #[test]
    fn char_errors() {
        assert_eq!(
            decode_char(&[0x80, 0, 0, 0, 0xFF], 1, 1),
            Err(ImageError::Overflow {
                width: 1,
                height: 1
            })
        );
        assert!(matches!(
            decode_char(&[0xFF], 1, 2),
            Err(ImageError::Truncated(_))
        ));
    }

    #[test]
    fn raw_images_flip_and_swap() {
        let img = decode_bgr(&[1, 2, 3, 4, 5, 6], 1, 2).unwrap();
        assert_eq!(img.pixels, [6, 5, 4, 3, 2, 1]);
        let img = decode_gray(&[1, 2, 3, 4, 5, 6], 3, 2).unwrap();
        assert_eq!(img.pixels, [4, 5, 6, 1, 2, 3]);
        let img = decode_map(&[1, 2, 3, 4, 5, 6], 3, 2).unwrap();
        assert_eq!(img.pixels, [1, 2, 3, 4, 5, 6]);
        assert_eq!(img.format, PixelFormat::Gray8);
        assert_eq!(
            decode_gray(&[0; 5], 3, 2),
            Err(ImageError::BadSize {
                expected: 6,
                actual: 5
            })
        );
    }

    /// Found by fuzzing: header sizes whose byte count overflows used to
    /// panic (or allocate without limit). They are errors now.
    #[test]
    fn huge_sizes_are_errors_not_panics() {
        let (w, h) = (u32::MAX, u32::MAX);
        let overflow = Err(ImageError::Overflow {
            width: w,
            height: h,
        });
        assert_eq!(decode_crgb(&[0xFF], w, h).map(drop), overflow);
        assert_eq!(decode_char(&[0xFF], w, h).map(drop), overflow);
        assert_eq!(decode_bgr(&[], w, h).map(drop), overflow);
        // One byte per pixel fits in usize, so this is a size mismatch.
        assert!(decode_gray(&[], w, h).is_err());
    }
}
