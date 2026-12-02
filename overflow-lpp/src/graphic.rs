//! Graphics in `GRAPHIC.DAT`.
//!
//! The screen is 800 × 600, 24-bit, kept bottom-up like a DIB. Several codecs
//! are byte-for-byte the ones OverflowADV2 inherited, so they are reused from
//! `overflow-adv2`:
//!
//! * `.CRGB`, `.BGD`: [`decode_crgb`] (`MAIN.EXE` `0x411d20`, delta table
//!   built at `0x411c60`, identical to `LOCPU.DLL` in ADV2). `.BGD` is the
//!   background layer, `.CRGB` the event-CG layer; both are full screen.
//! * `.CHAR`: [`decode_char`] (`0x411df0` two-level, `0x411f30` five-level,
//!   `0x416a10` MMX blend; same commands and alpha as ADV2). Full screen.
//! * `.ALPF` (200 × 150) and `.ALPM` (800 × 600): raw 8-bit transition masks.
//!
//! Formats of this engine only:
//!
//! * `.PCHR`, `.ICON`: a [`FrameTable`] of `.CHAR` frames (full-screen for
//!   `.PCHR`, 32 × 32 for `.ICON`).
//! * `.CANM`: eye and mouth overlays, see [`Canm`].
//! * `.PRGB`: a [`FrameTable`] of raw `u16 w, u16 h, BGR` pictures, see
//!   [`decode_prgb_frame`].
//! * `.P256`: palettised CG-mode thumbnails, see [`P256`].

pub use overflow_adv2::image::{
    Image, ImageError, PixelFormat, SCREEN_HEIGHT, SCREEN_WIDTH, decode_char, decode_crgb,
    decode_gray,
};

/// Size of an `.ALPF` mask.
pub const ALPF_SIZE: (u32, u32) = (200, 150);
/// Size of an `.ICON` frame (`0x4072c0` decodes into 32 × 32).
pub const ICON_SIZE: (u32, u32) = (32, 32);

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    data.get(at..at + 2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    data.get(at..at + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn bad(what: impl Into<String>) -> ImageError {
    ImageError::BadAnim(what.into())
}

/// Decodes a full-screen `.CRGB` or `.BGD` picture.
pub fn decode_screen_rgb(data: &[u8]) -> Result<Image, ImageError> {
    decode_crgb(data, SCREEN_WIDTH, SCREEN_HEIGHT)
}

/// Decodes a full-screen `.CHAR` sprite (also the frames of `.PCHR`).
///
/// The engine draws it at an offset chosen by the script (`0x416b70`), but
/// the stream always covers 600 rows of 800 pixels.
pub fn decode_screen_char(data: &[u8]) -> Result<Image, ImageError> {
    decode_char(data, SCREEN_WIDTH, SCREEN_HEIGHT)
}

/// A table of frames: `u32 count`, then `count` `u32` offsets from the start
/// of the file. Used by `.PCHR` (`0x40a5d0`), `.ICON` (`0x407cd0`) and
/// `.PRGB` (`0x401bb0`). A frame ends where the next one starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameTable<'a> {
    /// The frames, each running to the next offset (the last to the end of
    /// the data).
    pub frames: Vec<&'a [u8]>,
}

impl<'a> FrameTable<'a> {
    /// Splits `data` into frames.
    pub fn parse(data: &'a [u8]) -> Result<Self, ImageError> {
        let count = u32_at(data, 0).ok_or_else(|| bad("frame table: no count"))? as usize;
        let table_end = 4 + count.checked_mul(4).ok_or_else(|| bad("frame count"))?;
        if table_end > data.len() {
            return Err(bad(format!("frame table of {count} entries does not fit")));
        }
        let offsets: Vec<usize> = (0..count)
            .map(|i| u32_at(data, 4 + i * 4).expect("inside the table") as usize)
            .collect();
        let mut frames = Vec::with_capacity(count);
        for (i, &start) in offsets.iter().enumerate() {
            let end = offsets.get(i + 1).copied().unwrap_or(data.len());
            if start < table_end || end < start || end > data.len() {
                return Err(bad(format!(
                    "frame {i} at {start:#x}..{end:#x} is out of order"
                )));
            }
            frames.push(&data[start..end]);
        }
        Ok(Self { frames })
    }
}

/// Decodes one `.PRGB` frame: `u16 width, u16 height`, then
/// `width * height` `B, G, R` pixels, rows **top-down** (`0x401c50` copies
/// them downwards on the bottom-up screen). Frames may carry padding.
pub fn decode_prgb_frame(frame: &[u8]) -> Result<Image, ImageError> {
    let width = u16_at(frame, 0).ok_or(ImageError::Truncated("PRGB size"))?;
    let height = u16_at(frame, 2).ok_or(ImageError::Truncated("PRGB size"))?;
    let len = usize::from(width) * usize::from(height) * 3;
    let raw = frame
        .get(4..4 + len)
        .ok_or(ImageError::Truncated("PRGB pixels"))?;
    let mut pixels = raw.to_vec();
    for px in pixels.chunks_exact_mut(3) {
        px.swap(0, 2);
    }
    Ok(Image {
        width: u32::from(width),
        height: u32::from(height),
        format: PixelFormat::Rgb8,
        pixels,
    })
}

/// `.P256` thumbnails for the CG gallery (`CGMODE01`–`05`, drawn by
/// `0x401da0`): back-to-back records of [`P256::RECORD_SIZE`] bytes.
///
/// ```text
/// +0x000  u8[256]      grey level for each index (locked / not hovered)
/// +0x100  u8[256][3]   B, G, R colour for each index
/// +0x400  u8[150*112]  indices, rows top-down
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct P256<'a> {
    pub records: Vec<&'a [u8]>,
}

impl<'a> P256<'a> {
    /// Size of one thumbnail record.
    pub const RECORD_SIZE: usize = 0x45A0;
    /// Thumbnail size.
    pub const SIZE: (u32, u32) = (150, 112);
    const PIXELS: usize = 0x400;

    /// Splits a `.P256` file into records; a trailing partial record (sector
    /// padding) is ignored.
    pub fn parse(data: &'a [u8]) -> Self {
        Self {
            records: data.chunks_exact(Self::RECORD_SIZE).collect(),
        }
    }

    /// Decodes record `record` in colour, or in grey when `grey` is set.
    pub fn decode(record: &[u8], grey: bool) -> Result<Image, ImageError> {
        if record.len() != Self::RECORD_SIZE {
            return Err(ImageError::BadSize {
                expected: Self::RECORD_SIZE,
                actual: record.len(),
            });
        }
        let (width, height) = Self::SIZE;
        let mut pixels = Vec::with_capacity((width * height * 3) as usize);
        for &index in &record[Self::PIXELS..] {
            let i = usize::from(index);
            if grey {
                let v = record[i];
                pixels.extend_from_slice(&[v, v, v]);
            } else {
                let bgr = &record[0x100 + i * 3..0x100 + i * 3 + 3];
                pixels.extend_from_slice(&[bgr[2], bgr[1], bgr[0]]);
            }
        }
        Ok(Image {
            width,
            height,
            format: PixelFormat::Rgb8,
            pixels,
        })
    }
}

/// One overlay track of a `.CANM` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanmTrack {
    /// Left edge on the screen.
    pub x: u16,
    /// Top edge on the screen.
    pub y: u16,
    pub width: u16,
    pub height: u16,
    /// Byte 8: 0 = unused, 1 = mouth (moved by lip sync), 3 = a
    /// single-frame pubic hair patch shown by the hair option. Scripts
    /// pick tracks by kind with `canm_frame`.
    pub kind: u8,
    /// Byte 9: the `voice_char` value (2–9) whose voice moves this
    /// track's mouth (`0x411640`).
    pub character: u8,
    /// Byte 10: number of frames.
    pub frame_count: u8,
    /// Offset of the first frame from the start of the file.
    pub offset: u32,
}

impl CanmTrack {
    /// Bytes per frame (`0x411090`: `width * height * 4`).
    pub fn frame_size(&self) -> usize {
        usize::from(self.width) * usize::from(self.height) * 4
    }
}

/// `.CANM`: mouth animation and patch overlays for a picture (`0x40a840`,
/// set up by `0x411090`, drawn by `0x4113c0` / `0x4112c0` / `0x411210`).
///
/// Four 16-byte track headers:
///
/// ```text
/// +0  u16 x, u16 y, u16 width, u16 height
/// +8  u8 kind (0 = unused), u8 character, u8 frame count, u8 pad
/// +12 u32 offset of the frames from the start of the file
/// ```
///
/// Each frame is `width * height` pixels of `A, B, G, R`, rows bottom-up.
/// The alpha weight is `A / 128` (`0x80` is opaque): the MMX path looks the
/// weight up one slot lower than for `.CHAR`, and the five-level path uses
/// the thresholds `0x1B, 0x35, 0x4E, 0x68`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Canm {
    pub tracks: Vec<CanmTrack>,
}

impl Canm {
    /// Number of track headers.
    pub const TRACKS: usize = 4;

    /// Reads the track headers and checks that every frame fits.
    pub fn parse(data: &[u8]) -> Result<Self, ImageError> {
        let mut tracks = Vec::with_capacity(Self::TRACKS);
        for i in 0..Self::TRACKS {
            let at = i * 16;
            let head = data
                .get(at..at + 16)
                .ok_or(ImageError::Truncated("CANM header"))?;
            let track = CanmTrack {
                x: u16_at(head, 0).expect("16 bytes"),
                y: u16_at(head, 2).expect("16 bytes"),
                width: u16_at(head, 4).expect("16 bytes"),
                height: u16_at(head, 6).expect("16 bytes"),
                kind: head[8],
                character: head[9],
                frame_count: head[10],
                offset: u32_at(head, 12).expect("16 bytes"),
            };
            if track.kind != 0 {
                let end =
                    track.offset as usize + track.frame_size() * usize::from(track.frame_count);
                if end > data.len() {
                    return Err(bad(format!(
                        "CANM track {i} ends at {end:#x}, past the data"
                    )));
                }
            }
            tracks.push(track);
        }
        Ok(Self { tracks })
    }

    /// Decodes frame `frame` of `track` to RGBA (top-down).
    pub fn decode_frame(data: &[u8], track: &CanmTrack, frame: usize) -> Result<Image, ImageError> {
        if frame >= usize::from(track.frame_count) {
            return Err(bad(format!("CANM frame {frame} out of range")));
        }
        let size = track.frame_size();
        let start = track.offset as usize + frame * size;
        let raw = data
            .get(start..start + size)
            .ok_or(ImageError::Truncated("CANM frame"))?;
        let row_len = usize::from(track.width) * 4;
        let mut pixels = Vec::with_capacity(size);
        for row in raw.chunks_exact(row_len.max(1)).rev() {
            for px in row.chunks_exact(4) {
                let alpha = (u32::from(px[0]) * 255).div_ceil(128).min(255) as u8;
                pixels.extend_from_slice(&[px[3], px[2], px[1], alpha]);
            }
        }
        Ok(Image {
            width: u32::from(track.width),
            height: u32::from(track.height),
            format: PixelFormat::Rgba8,
            pixels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_table_splits_frames() {
        let mut data = vec![2, 0, 0, 0, 12, 0, 0, 0, 14, 0, 0, 0];
        data.extend_from_slice(&[0xAA, 0xBB, 0xCC]);
        let table = FrameTable::parse(&data).unwrap();
        assert_eq!(table.frames, vec![&[0xAA, 0xBB][..], &[0xCC][..]]);
    }

    #[test]
    fn frame_table_rejects_bad_offsets() {
        assert!(FrameTable::parse(&[5, 0, 0, 0]).is_err());
        let data = [1, 0, 0, 0, 2, 0, 0, 0];
        assert!(FrameTable::parse(&data).is_err());
        assert!(FrameTable::parse(&[]).is_err());
    }

    #[test]
    fn prgb_frame_is_top_down_bgr() {
        let frame = [2, 0, 1, 0, 1, 2, 3, 4, 5, 6, 0xEE];
        let image = decode_prgb_frame(&frame).unwrap();
        assert_eq!((image.width, image.height), (2, 1));
        assert_eq!(image.pixels, [3, 2, 1, 6, 5, 4]);
        assert!(decode_prgb_frame(&[9, 0, 9, 0, 1]).is_err());
    }

    #[test]
    fn p256_uses_palettes() {
        let mut record = vec![0u8; P256::RECORD_SIZE];
        record[7] = 0x55; // grey level of index 7
        record[0x100 + 7 * 3..0x100 + 7 * 3 + 3].copy_from_slice(&[1, 2, 3]);
        record[0x400] = 7;
        let colour = P256::decode(&record, false).unwrap();
        assert_eq!(&colour.pixels[..3], &[3, 2, 1]);
        let grey = P256::decode(&record, true).unwrap();
        assert_eq!(&grey.pixels[..3], &[0x55, 0x55, 0x55]);
        assert_eq!(P256::parse(&[0u8; P256::RECORD_SIZE + 5]).records.len(), 1);
    }

    #[test]
    fn canm_frames_flip_and_scale_alpha() {
        let mut data = vec![0u8; 64];
        // Track 0: 1 x 2 pixels, one frame at 64.
        data[4] = 1;
        data[6] = 2;
        data[8] = 1;
        data[10] = 1;
        data[12] = 64;
        data.extend_from_slice(&[0x80, 1, 2, 3, 0x40, 4, 5, 6]);
        let canm = Canm::parse(&data).unwrap();
        let track = &canm.tracks[0];
        assert_eq!(track.frame_size(), 8);
        let image = Canm::decode_frame(&data, track, 0).unwrap();
        // Bottom-up: the second stored row is the top one.
        assert_eq!(image.pixels, [6, 5, 4, 128, 3, 2, 1, 255]);
        assert!(Canm::decode_frame(&data, track, 1).is_err());
        data[10] = 2;
        assert!(Canm::parse(&data).is_err());
    }
}
