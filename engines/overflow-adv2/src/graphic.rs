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
    /// `.map`: uncompressed top-down 8-bit values (click maps).
    Map { width: u32, height: u32 },
    /// `.sanm` (build 201): a screen rectangle, then its `B, G, R` pixels.
    Sanm,
    /// `.bmp` (build 201): a Windows bitmap.
    Bmp,
}

/// Size of the rectangle in front of the pixels of a `.sanm` file.
pub const SANM_HEADER_SIZE: usize = 16;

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
            | "sanm"
            | "bmp"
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
        // Full-screen transition masks and masks.
        "alpm" | "msk" => screen_gray,
        // Click maps, read top-down (`0x419f80`).
        "map" => GraphicKind::Map {
            width: SCREEN_WIDTH,
            height: SCREEN_HEIGHT,
        },
        // Staff roll: 608 pixels wide, as tall as needed.
        "rol" => rows(name, size, 608, 1)?,
        "sanm" => GraphicKind::Sanm,
        "bmp" => GraphicKind::Bmp,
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
        GraphicKind::Map { width, height } => single(image::decode_map(data, width, height)?),
        GraphicKind::Sanm => Ok(vec![decode_sanm(data)?]),
        GraphicKind::Bmp => single(image::decode_bmp(data)?),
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

/// Decodes a `.sanm` file: one frame of the animated patches of the build
/// 201 mini game (`pleasure.exe` `0x401950` loads them, `0x4139d0` copies
/// them opaquely into the 800x600 back buffer).
///
/// The file starts with four little-endian `u32`: the inclusive screen
/// rectangle `x0, y0, x1, y1`. Then come `(x1 - x0 + 1) * (y1 - y0 + 1)`
/// uncompressed bottom-up `B, G, R` pixels.
pub fn decode_sanm(data: &[u8]) -> Result<Picture, ImageError> {
    let header = data
        .get(..SANM_HEADER_SIZE)
        .ok_or(ImageError::Truncated(".sanm rectangle"))?;
    let field = |i: usize| {
        let at = i * 4;
        u32::from_le_bytes([header[at], header[at + 1], header[at + 2], header[at + 3]])
    };
    let (x0, y0, x1, y1) = (field(0), field(1), field(2), field(3));
    let span = |lo: u32, hi: u32| {
        hi.checked_sub(lo)
            .and_then(|d| d.checked_add(1))
            .ok_or(ImageError::BadHeader(
                ".sanm rectangle ends before it starts",
            ))
    };
    let (width, height) = (span(x0, x1)?, span(y0, y1)?);
    Ok(Picture {
        label: String::new(),
        position: Some((x0, y0)),
        image: image::decode_bgr(&data[SANM_HEADER_SIZE..], width, height)?,
    })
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
        assert_eq!(
            kind("RIRE.MAP", 480_000).unwrap(),
            GraphicKind::Map {
                width: 800,
                height: 600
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
        assert_eq!(kind("dog0001.SANM", 1).unwrap(), GraphicKind::Sanm);
        assert_eq!(kind("PB17_800.BMP", 1).unwrap(), GraphicKind::Bmp);
    }

    #[test]
    fn decodes_a_sanm_patch() {
        // A 2x2 patch at (10, 20): bottom row first.
        let mut data = Vec::new();
        for v in [10u32, 20, 11, 21] {
            data.extend_from_slice(&v.to_le_bytes());
        }
        data.extend_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
        let pictures = decode("x.sanm", &data).unwrap();
        assert_eq!(pictures.len(), 1);
        let picture = &pictures[0];
        assert_eq!(picture.position, Some((10, 20)));
        assert_eq!((picture.image.width, picture.image.height), (2, 2));
        assert_eq!(picture.image.row(0), &[9, 8, 7, 12, 11, 10]);
        assert_eq!(picture.image.row(1), &[3, 2, 1, 6, 5, 4]);

        assert!(matches!(
            decode_sanm(&data[..8]),
            Err(ImageError::Truncated(_))
        ));
        assert!(matches!(
            decode_sanm(&data[..data.len() - 1]),
            Err(ImageError::BadSize { .. })
        ));
        let mut reversed = data.clone();
        reversed[8..12].copy_from_slice(&9u32.to_le_bytes());
        assert!(matches!(
            decode_sanm(&reversed),
            Err(ImageError::BadHeader(_))
        ));
    }

    #[test]
    fn decodes_a_single_image() {
        let pictures = decode("x.alpf", &[7; 200 * 150]).unwrap();
        assert_eq!(pictures.len(), 1);
        assert_eq!(pictures[0].label, "");
        assert_eq!(pictures[0].image.width, 200);
    }
}
