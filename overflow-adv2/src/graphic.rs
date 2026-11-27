//! Decoding a `GRAPHIC.DAT` member by its file name.
//!
//! The image formats carry no header, so the decoder and the dimensions
//! come from the extension (and, for `.img`, from the file size). The
//! sizes were taken from the blit calls in `PMAIL.EXE` and checked against
//! every file of the Pure Mail DVD.

use std::path::Path;

use crate::anim::{Anim, AnimLayout};
use crate::image::{self, Image, ImageError, SCREEN_HEIGHT, SCREEN_WIDTH};

/// How a graphics file is decoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphicKind {
    /// `.crgb`: full-screen opaque image.
    Crgb,
    /// `.char`: full-screen sprite with alpha.
    Char,
    /// `.anim`: animation frames.
    Anim,
    /// Uncompressed bottom-up `B, G, R`.
    Bgr { width: u32, height: u32 },
    /// Uncompressed bottom-up 8-bit values.
    Gray { width: u32, height: u32 },
}

/// `.img` files are raw `B, G, R` of many sizes; the engine hard-codes
/// each one. Keyed by file size.
const IMG_SIZES: &[(usize, u32, u32)] = &[
    (330, 11, 10),     // MNUM0..9: mail counter digits
    (588, 14, 14),     // n000..n109, n10s: digits
    (720, 24, 10),     // MNUM_A, MNUM_P: AM / PM
    (7857, 97, 27),    // pass_c, pass_o: buttons (not referenced by the EXE)
    (8232, 98, 28),    // ok, error: buttons (not referenced by the EXE)
    (9828, 273, 12),   // mailmes_c
    (14742, 273, 18),  // mailmes_d
    (40950, 273, 50),  // mailmes_u
    (57600, 160, 120), // cgd00..07: gallery thumbnails
    (69795, 423, 55),  // TITL01..03 (+a..g): title menu items
];

/// Rows of a variable-height image whose width is fixed.
fn rows(name: &str, size: usize, width: u32, bpp: usize) -> Result<GraphicKind, ImageError> {
    let row = width as usize * bpp;
    if size == 0 || size % row != 0 {
        return Err(ImageError::UnknownSize {
            name: name.to_owned(),
            size,
        });
    }
    let height = (size / row) as u32;
    Ok(if bpp == 3 {
        GraphicKind::Bgr { width, height }
    } else {
        GraphicKind::Gray { width, height }
    })
}

fn extension(name: &str) -> String {
    Path::new(name)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

/// Whether `name` has the extension of a graphics format this crate can
/// decode.
pub fn is_graphic(name: &str) -> bool {
    matches!(
        extension(name).as_str(),
        "crgb"
            | "char"
            | "anim"
            | "dib"
            | "edg"
            | "cgg"
            | "cgm"
            | "img"
            | "alpf"
            | "alpa"
            | "alpm"
            | "msk"
            | "map"
            | "rol"
    )
}

/// Works out how to decode a graphics file from its name and size.
pub fn kind(name: &str, size: usize) -> Result<GraphicKind, ImageError> {
    let screen_gray = GraphicKind::Gray {
        width: SCREEN_WIDTH,
        height: SCREEN_HEIGHT,
    };
    Ok(match extension(name).as_str() {
        "crgb" => GraphicKind::Crgb,
        "char" => GraphicKind::Char,
        "anim" => GraphicKind::Anim,
        // Reduced event CGs; the EXE loads `%s.EDG` in the ending and
        // staff roll code.
        "edg" => GraphicKind::Bgr {
            width: 460,
            height: 345,
        },
        // Gallery thumbnails (`cgg` is a darker copy of `cgm`).
        "cgg" | "cgm" => GraphicKind::Bgr {
            width: 160,
            height: 120,
        },
        "dib" => rows(name, size, SCREEN_WIDTH, 3)?,
        "img" => IMG_SIZES
            .iter()
            .find(|&&(s, _, _)| s == size)
            .map(|&(_, width, height)| GraphicKind::Bgr { width, height })
            .ok_or_else(|| ImageError::UnknownSize {
                name: name.to_owned(),
                size,
            })?,
        // Alpha maps for effects (flash, wipes).
        "alpf" => GraphicKind::Gray {
            width: 200,
            height: 150,
        },
        "alpa" => GraphicKind::Gray {
            width: 250,
            height: 200,
        },
        // Full-screen transition masks, masks and click maps.
        "alpm" | "msk" | "map" => screen_gray,
        // Staff roll: 608 pixels wide, as tall as needed.
        "rol" => rows(name, size, 608, 1)?,
        _ => return Err(ImageError::UnknownFormat(name.to_owned())),
    })
}

/// One decoded picture of a graphics file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    /// Empty for single images; `t<track>_<slot>` for overlay animation
    /// frames and `<frame>` for sequence frames (both zero-padded).
    pub label: String,
    /// Screen position of the picture's top-left corner, when the format
    /// defines one (raw overlay animation frames).
    pub position: Option<(u32, u32)>,
    pub image: Image,
}

/// Decodes every picture in a graphics file.
pub fn decode(name: &str, data: &[u8]) -> Result<Vec<Picture>, ImageError> {
    let single = |image| {
        Ok(vec![Picture {
            label: String::new(),
            position: None,
            image,
        }])
    };
    match kind(name, data.len())? {
        GraphicKind::Crgb => single(image::decode_crgb(data, SCREEN_WIDTH, SCREEN_HEIGHT)?),
        GraphicKind::Char => single(image::decode_char(data, SCREEN_WIDTH, SCREEN_HEIGHT)?),
        GraphicKind::Bgr { width, height } => single(image::decode_bgr(data, width, height)?),
        GraphicKind::Gray { width, height } => single(image::decode_gray(data, width, height)?),
        GraphicKind::Anim => {
            let anim = Anim::parse(data)?;
            anim.frames
                .iter()
                .map(|frame| {
                    let label = match anim.layout {
                        AnimLayout::Overlay => format!("t{:02}_{}", frame.track, frame.slot),
                        AnimLayout::Sequence => format!("{:03}", frame.slot),
                    };
                    let rect = anim.frame_rect(frame);
                    let position = (anim.layout == AnimLayout::Overlay
                        && frame.encoding == crate::anim::FrameEncoding::Bgr)
                        .then_some((rect.x, rect.y));
                    Ok(Picture {
                        label,
                        position,
                        image: anim.decode_frame(data, frame)?,
                    })
                })
                .collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_by_name() {
        assert_eq!(kind("BGEV00.CRGB", 1).unwrap(), GraphicKind::Crgb);
        assert_eq!(
            kind("hiro17.DIB", 800 * 970 * 3).unwrap(),
            GraphicKind::Bgr {
                width: 800,
                height: 970
            }
        );
        assert_eq!(
            kind("TITL01.IMG", 69795).unwrap(),
            GraphicKind::Bgr {
                width: 423,
                height: 55
            }
        );
        assert_eq!(
            kind("roll_11.ROL", 54112).unwrap(),
            GraphicKind::Gray {
                width: 608,
                height: 89
            }
        );
        assert!(matches!(
            kind("x.img", 3),
            Err(ImageError::UnknownSize { .. })
        ));
        assert!(matches!(
            kind("start.obj", 3),
            Err(ImageError::UnknownFormat(_))
        ));
        assert!(is_graphic("a.Crgb"));
        assert!(!is_graphic("a.adp4"));
    }

    #[test]
    fn decodes_a_single_image() {
        let pictures = decode("x.alpf", &[7; 200 * 150]).unwrap();
        assert_eq!(pictures.len(), 1);
        assert_eq!(pictures[0].label, "");
        assert_eq!(pictures[0].image.width, 200);
    }
}
