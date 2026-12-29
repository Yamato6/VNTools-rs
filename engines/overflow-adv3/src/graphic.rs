//! Graphic members of `GRAPHIC.DAT` that OverflowADV3 adds to the OverflowADV2
//! set. Notes and sources are in `FORMATS.md`.

use overflow_adv2::image::{self, Image, ImageError};

/// Bytes of the header in front of an `.evd` or `.img` picture: a `u32`
/// (type for `.evd`, zero for `.img`), then the width and the height.
pub const PICTURE_HEADER: usize = 12;

/// Bytes of the header in front of a sprite (`.chd`, and the `.char` frames
/// of `.anm`): five `u32` values. The first is 1; the meaning of the others
/// is not known yet (see `FORMATS.md`).
pub const SPRITE_HEADER: usize = 20;

/// Sprites are streams for the whole screen, whatever part of it they show.
const SCREEN: (u32, u32) = (800, 600);

/// Byte offset of the track rectangle in an `.anm` file (`u32` words 19–24).
pub const ANM_TRACK: usize = 76;

/// The track rectangle of an `.anm` animation, as the engine reads it
/// (`obj_anim_sprite_add`, `FUN_0040b972`). `x` and `y` are offsets from the
/// position the object is drawn at, and `x1`/`y1` are the inclusive far corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Track {
    pub x: u32,
    pub y: u32,
    pub x1: u32,
    pub y1: u32,
    pub w: u32,
    pub h: u32,
}

/// Reads the track rectangle of an `.anm` file. Returns `None` if the file is
/// too short to hold it.
pub fn anm_track(data: &[u8]) -> Option<Track> {
    let word = |i: usize| -> Option<u32> {
        let at = ANM_TRACK + 4 * i;
        data.get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    Some(Track {
        x: word(0)?,
        y: word(1)?,
        x1: word(2)?,
        y1: word(3)?,
        w: word(4)?,
        h: word(5)?,
    })
}

/// Reads the `u32` at `at`, or fails if the header is cut short.
fn word(data: &[u8], at: usize) -> Result<u32, ImageError> {
    data.get(at..at + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .ok_or(ImageError::Truncated("picture header"))
}

/// Decodes an `.evd` event picture: a 12-byte header `(3, width, height)`,
/// then the command stream that `.crgb` uses (ADV2 `LoadRgb`).
pub fn decode_evd(data: &[u8]) -> Result<Image, ImageError> {
    let width = word(data, 4)?;
    let height = word(data, 8)?;
    image::decode_crgb(&data[PICTURE_HEADER..], width, height)
}

/// Decodes an `.img` picture: a 12-byte header `(0, width, height)`, then raw
/// bottom-up BGR24 pixels.
pub fn decode_img(data: &[u8]) -> Result<Image, ImageError> {
    let width = word(data, 4)?;
    let height = word(data, 8)?;
    image::decode_bgr(&data[PICTURE_HEADER..], width, height)
}

/// Decodes a sprite (`.chd`, or a `.char` frame of `.anm`) to the full screen.
///
/// The stream after the 20-byte header is an ADV2 `.char` stream, but it
/// covers 800 × 600 rather than the sprite's own size. The picture returned
/// is the whole screen, with the sprite's transparent surroundings; cropping
/// to the sprite's rectangle waits on the header fields.
pub fn decode_sprite(data: &[u8]) -> Result<Image, ImageError> {
    if data.len() < SPRITE_HEADER {
        return Err(ImageError::Truncated("sprite header"));
    }
    image::decode_char(&data[SPRITE_HEADER..], SCREEN.0, SCREEN.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Found by fuzzing: a sprite shorter than its header used to panic
    /// when sliced.
    #[test]
    fn short_sprites_are_errors_not_panics() {
        for len in 0..SPRITE_HEADER {
            assert!(decode_sprite(&vec![1u8; len]).is_err(), "{len} bytes");
        }
    }
}
