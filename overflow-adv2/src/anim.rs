//! `.anim` animations.
//!
//! Two layouts exist, both with a fixed-size header followed by frame data:
//!
//! * **Overlay** (character eye and mouth animations, 1 668-byte header):
//!   up to 17 tracks, each a small rectangle on the screen with up to
//!   eight frame slots. Slot 0 is always empty (the base image shows
//!   through).
//! * **Sequence** (cursors, buttons, the boot screen; 8 324-byte header):
//!   a frame count followed by `(offset, size)` pairs.
//!
//! A frame is either uncompressed bottom-up `B, G, R` pixels covering
//! exactly the track's rectangle, or a full-screen `.char` sprite. Overlay
//! frames use both (the raw ones are exactly `width * height * 3` bytes);
//! sequence frames are always `.char`.

use crate::image::{self, Image, ImageError, SCREEN_HEIGHT, SCREEN_WIDTH};

/// Header size of the overlay layout.
pub const OVERLAY_HEADER_SIZE: usize = 1668;
/// Header size of the sequence layout.
pub const SEQUENCE_HEADER_SIZE: usize = 8324;
const TRACK_SIZE: usize = 0x60;
const SLOTS: usize = 8;
/// Most tracks that fit in an overlay header.
pub const MAX_TRACKS: usize = (OVERLAY_HEADER_SIZE - 4) / TRACK_SIZE;

/// Which header layout an animation uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimLayout {
    Overlay,
    Sequence,
}

/// A rectangle in screen coordinates (top-left origin).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// One track of an overlay animation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnimTrack {
    /// First word of the track record. Not understood yet (2..=9 in the
    /// shipped files; probably timing).
    pub unknown: u32,
    /// Where the track's frames go on the screen.
    pub rect: Rect,
}

/// How a frame's bytes are encoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameEncoding {
    /// Uncompressed bottom-up `B, G, R` covering the track's rectangle.
    Bgr,
    /// A full-screen `.char` sprite.
    Char,
}

/// One frame of an animation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnimFrame {
    /// Track index (always 0 for sequences).
    pub track: usize,
    /// Slot within the track (overlay: 1..=7) or frame number (sequence).
    pub slot: usize,
    pub offset: usize,
    pub size: usize,
    pub encoding: FrameEncoding,
}

/// A parsed `.anim` header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Anim {
    pub layout: AnimLayout,
    /// Overlay tracks; empty for sequences.
    pub tracks: Vec<AnimTrack>,
    pub frames: Vec<AnimFrame>,
}

fn word(data: &[u8], at: usize) -> Result<u32, ImageError> {
    data.get(at..at + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .ok_or_else(|| ImageError::BadAnim(format!("header ends before offset {at:#x}")))
}

fn check_range(data: &[u8], offset: u32, size: u32, header: usize) -> Result<(), ImageError> {
    let (offset, size) = (offset as usize, size as usize);
    if offset < header || offset.checked_add(size).is_none_or(|end| end > data.len()) {
        return Err(ImageError::BadAnim(format!(
            "frame at {offset:#x} (+{size}) is outside the data area"
        )));
    }
    Ok(())
}

impl Anim {
    /// Parses the header of an `.anim` file.
    pub fn parse(data: &[u8]) -> Result<Self, ImageError> {
        let count = word(data, 0)? as usize;
        if count > 0 && word(data, 4)? as usize == SEQUENCE_HEADER_SIZE {
            Self::parse_sequence(data, count)
        } else {
            Self::parse_overlay(data, count)
        }
    }

    fn parse_sequence(data: &[u8], count: usize) -> Result<Self, ImageError> {
        if 4 + count * 8 > SEQUENCE_HEADER_SIZE {
            return Err(ImageError::BadAnim(format!("{count} frames do not fit")));
        }
        let mut frames = Vec::with_capacity(count);
        for slot in 0..count {
            let offset = word(data, 4 + slot * 8)?;
            let size = word(data, 8 + slot * 8)?;
            check_range(data, offset, size, SEQUENCE_HEADER_SIZE)?;
            frames.push(AnimFrame {
                track: 0,
                slot,
                offset: offset as usize,
                size: size as usize,
                encoding: FrameEncoding::Char,
            });
        }
        Ok(Self {
            layout: AnimLayout::Sequence,
            tracks: Vec::new(),
            frames,
        })
    }

    fn parse_overlay(data: &[u8], count: usize) -> Result<Self, ImageError> {
        if count > MAX_TRACKS {
            return Err(ImageError::BadAnim(format!("{count} tracks do not fit")));
        }
        let mut tracks = Vec::with_capacity(count);
        let mut frames = Vec::new();
        for track in 0..count {
            let base = 4 + track * TRACK_SIZE;
            let mut fields = [0u32; 6];
            for (i, field) in fields.iter_mut().enumerate() {
                *field = word(data, base + 0x48 + i * 4)?;
            }
            let [left, top, right, bottom, width, height] = fields;
            let span = |lo: u32, hi: u32| hi.checked_sub(lo).and_then(|d| d.checked_add(1));
            if span(left, right) != Some(width) || span(top, bottom) != Some(height) {
                return Err(ImageError::BadAnim(format!(
                    "track {track}: rectangle ({left},{top})-({right},{bottom}) is not {width}x{height}"
                )));
            }
            let rect = Rect {
                x: left,
                y: top,
                width,
                height,
            };
            tracks.push(AnimTrack {
                unknown: word(data, base)?,
                rect,
            });
            let raw_size = (width as usize)
                .checked_mul(height as usize)
                .and_then(|n| n.checked_mul(3));
            for slot in 0..SLOTS {
                let offset = word(data, base + 4 + slot * 4)?;
                let size = word(data, base + 0x24 + slot * 4)?;
                if offset == 0 {
                    continue;
                }
                check_range(data, offset, size, OVERLAY_HEADER_SIZE)?;
                let size = size as usize;
                frames.push(AnimFrame {
                    track,
                    slot,
                    offset: offset as usize,
                    size,
                    encoding: if Some(size) == raw_size {
                        FrameEncoding::Bgr
                    } else {
                        FrameEncoding::Char
                    },
                });
            }
        }
        Ok(Self {
            layout: AnimLayout::Overlay,
            tracks,
            frames,
        })
    }

    /// Where a frame goes on the screen: the track rectangle for raw
    /// frames, the whole screen for `.char` frames.
    pub fn frame_rect(&self, frame: &AnimFrame) -> Rect {
        match frame.encoding {
            FrameEncoding::Bgr => self.tracks[frame.track].rect,
            FrameEncoding::Char => Rect {
                x: 0,
                y: 0,
                width: SCREEN_WIDTH,
                height: SCREEN_HEIGHT,
            },
        }
    }

    /// Decodes one frame. `data` is the whole `.anim` file.
    pub fn decode_frame(&self, data: &[u8], frame: &AnimFrame) -> Result<Image, ImageError> {
        let bytes = data
            .get(frame.offset..frame.offset + frame.size)
            .ok_or(ImageError::Truncated("animation frame"))?;
        let rect = self.frame_rect(frame);
        match frame.encoding {
            FrameEncoding::Bgr => image::decode_bgr(bytes, rect.width, rect.height),
            FrameEncoding::Char => image::decode_char(bytes, rect.width, rect.height),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(data: &mut [u8], at: usize, value: u32) {
        data[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }

    #[test]
    fn overlay_with_raw_frames() {
        // One 2x1 track at (10,20) with frames in slots 1 and 2.
        let mut data = vec![0u8; OVERLAY_HEADER_SIZE + 12];
        put(&mut data, 0, 1);
        put(&mut data, 4, 3);
        for (slot, offset) in [(1, OVERLAY_HEADER_SIZE), (2, OVERLAY_HEADER_SIZE + 6)] {
            put(&mut data, 4 + 4 + slot * 4, offset as u32);
            put(&mut data, 4 + 0x24 + slot * 4, 6);
        }
        for (i, v) in [10, 20, 11, 20, 2, 1].into_iter().enumerate() {
            put(&mut data, 4 + 0x48 + i * 4, v);
        }
        data[OVERLAY_HEADER_SIZE..].copy_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);

        let anim = Anim::parse(&data).unwrap();
        assert_eq!(anim.layout, AnimLayout::Overlay);
        assert_eq!(anim.tracks[0].unknown, 3);
        assert_eq!(
            anim.tracks[0].rect,
            Rect {
                x: 10,
                y: 20,
                width: 2,
                height: 1
            }
        );
        assert_eq!(anim.frames.len(), 2);
        assert_eq!(anim.frames[1].slot, 2);
        assert_eq!(anim.frames[1].encoding, FrameEncoding::Bgr);
        let img = anim.decode_frame(&data, &anim.frames[1]).unwrap();
        assert_eq!(img.pixels, [9, 8, 7, 12, 11, 10]);
    }

    #[test]
    fn overlay_rectangle_at_u32_limits() {
        // A rectangle reaching u32::MAX must be rejected or accepted, never
        // overflow while it is checked or sized.
        let track = |fields: [u32; 6]| {
            let mut data = vec![0u8; OVERLAY_HEADER_SIZE];
            put(&mut data, 0, 1);
            for (i, v) in fields.into_iter().enumerate() {
                put(&mut data, 4 + 0x48 + i * 4, v);
            }
            Anim::parse(&data)
        };
        assert!(track([0, 0, u32::MAX, 0, 0, 1]).is_err());
        let max = u32::MAX;
        let anim = track([0, 0, max - 1, max - 1, max, max]).unwrap();
        assert_eq!(anim.tracks[0].rect.width, max);
        assert!(anim.frames.is_empty());
    }

    #[test]
    fn sequence_of_char_frames() {
        let frame: Vec<u8> = std::iter::repeat_n(0xFF, SCREEN_HEIGHT as usize).collect();
        let mut data = vec![0u8; SEQUENCE_HEADER_SIZE];
        put(&mut data, 0, 2);
        for i in 0..2 {
            put(
                &mut data,
                4 + i * 8,
                (SEQUENCE_HEADER_SIZE + i * frame.len()) as u32,
            );
            put(&mut data, 8 + i * 8, frame.len() as u32);
        }
        data.extend_from_slice(&frame);
        data.extend_from_slice(&frame);

        let anim = Anim::parse(&data).unwrap();
        assert_eq!(anim.layout, AnimLayout::Sequence);
        assert_eq!(anim.frames.len(), 2);
        let img = anim.decode_frame(&data, &anim.frames[1]).unwrap();
        assert_eq!((img.width, img.height), (SCREEN_WIDTH, SCREEN_HEIGHT));
        assert!(img.pixels.iter().all(|&b| b == 0));
    }

    #[test]
    fn rejects_frames_outside_the_file() {
        let mut data = vec![0u8; SEQUENCE_HEADER_SIZE];
        put(&mut data, 0, 1);
        put(&mut data, 4, SEQUENCE_HEADER_SIZE as u32);
        put(&mut data, 8, 1);
        assert!(matches!(Anim::parse(&data), Err(ImageError::BadAnim(_))));
    }
}
