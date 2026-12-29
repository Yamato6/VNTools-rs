//! The pictures of the engines of Overflow and TOPCAT, which use a format for
//! each extension: what the commands write as PNG, and what other programs
//! show.

use std::fs;
use std::path::Path;

use overflow_adv2::graphic as adv2;
use overflow_adv2::{Image, PixelFormat};
use overflow_adv3::graphic as adv3;
use overflow_lpp::graphic::{
    ALPF_SIZE, ICON_SIZE, SCREEN_HEIGHT, SCREEN_WIDTH, decode_char, decode_gray, decode_prgb_frame,
    decode_screen_char, decode_screen_rgb,
};
use overflow_lpp::{Canm, FrameTable, P256};
use overflow_mainsystem::graphic::{decode_alp, decode_texb, parse_anim};
use overflow_mainsystem::{Bgd, Cgd, Chr, Cmap, Manp};

/// A picture, 8 bits per channel, from the top row down.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    /// Tells it from the others of its file; empty for a single one.
    pub label: String,
    pub width: u32,
    pub height: u32,
    /// Grey (1), RGB (3) or RGBA (4).
    pub channels: usize,
    pub pixels: Vec<u8>,
    /// Where the engine draws it, if the file tells.
    pub position: Option<(i64, i64)>,
}

impl From<Image> for Picture {
    fn from(image: Image) -> Self {
        Picture {
            label: String::new(),
            width: image.width,
            height: image.height,
            channels: match image.format {
                PixelFormat::Gray8 => 1,
                PixelFormat::Rgb8 => 3,
                PixelFormat::Rgba8 => 4,
            },
            pixels: image.pixels,
            position: None,
        }
    }
}

impl From<overflow_mainsystem::Image> for Picture {
    fn from(image: overflow_mainsystem::Image) -> Self {
        Picture {
            label: String::new(),
            width: image.width,
            height: image.height,
            channels: 4,
            pixels: image.rgba,
            position: None,
        }
    }
}

impl Picture {
    fn labelled(mut self, label: String) -> Self {
        self.label = label;
        self
    }

    fn at(mut self, x: impl Into<i64>, y: impl Into<i64>) -> Self {
        self.position = Some((x.into(), y.into()));
        self
    }

    /// Writes it as a PNG. A position goes in a `vntools:position` text
    /// chunk, as `x,y`.
    pub(crate) fn write(&self, path: &Path) -> Result<(), String> {
        let write = || -> Result<(), String> {
            let file = fs::File::create(path).map_err(text)?;
            let file = std::io::BufWriter::new(file);
            let mut encoder = png::Encoder::new(file, self.width, self.height);
            encoder.set_color(match self.channels {
                1 => png::ColorType::Grayscale,
                3 => png::ColorType::Rgb,
                _ => png::ColorType::Rgba,
            });
            encoder.set_depth(png::BitDepth::Eight);
            encoder.set_compression(png::Compression::Fast);
            if let Some((x, y)) = self.position {
                let chunk = encoder.add_text_chunk("vntools:position".into(), format!("{x},{y}"));
                chunk.map_err(text)?;
            }
            let mut writer = encoder.write_header().map_err(text)?;
            writer.write_image_data(&self.pixels).map_err(text)?;
            writer.finish().map_err(text)
        };
        write().map_err(|e| format!("{}: {e}", path.display()))
    }
}

/// Writes `<name>.png`, or `<name>.<label>.png` for each of several. The
/// extension stays in the name because files of several formats share the
/// rest (`HIRO03_1.cgg`, `HIRO03_1.cgm`, `HIRO03_1.CRGB`...).
pub(crate) fn write_all(output: &Path, name: &str, pictures: &[Picture]) -> Result<(), String> {
    for picture in pictures {
        let file = match &picture.label[..] {
            "" => format!("{name}.png"),
            label => format!("{name}.{label}.png"),
        };
        picture.write(&output.join(file))?;
    }
    Ok(())
}

/// The engines whose pictures are told by their extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    Adv2,
    Adv3,
    Lpp,
    MainSystem,
    Tcd3,
}

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// The extension of a name, in lower case.
fn extension(name: &str) -> String {
    name.rsplit_once('.')
        .map_or_else(String::new, |(_, e)| e.to_ascii_lowercase())
}

impl Engine {
    /// Whether a file is one of its pictures.
    pub fn is_picture(self, name: &str) -> bool {
        let extension = extension(name);
        let has = |all: &[&str]| all.contains(&&extension[..]);
        match self {
            Engine::Adv2 => adv2::is_graphic(name),
            // The packs have formats of both.
            Engine::Adv3 => has(&["evd", "img", "chd"]) || adv2::is_graphic(name),
            Engine::Lpp => has(&[
                "crgb", "bgd", "char", "pchr", "icon", "prgb", "p256", "canm", "alpf", "alpm",
            ]),
            Engine::MainSystem => has(&["bgd", "cgd", "texb", "alp", "cmap", "chr", "manp"]),
            Engine::Tcd3 => has(&["spd"]),
        }
    }

    /// The pictures of a file, for which [`Engine::is_picture`] is true.
    pub fn decode(self, name: &str, data: &[u8]) -> Result<Vec<Picture>, String> {
        let extension = extension(name);
        match (self, &extension[..]) {
            (Engine::Adv3, "evd") => one(adv3::decode_evd(data)),
            (Engine::Adv3, "img") => one(adv3::decode_img(data)),
            (Engine::Adv3, "chd") => one(adv3::decode_sprite(data)),
            (Engine::Adv2 | Engine::Adv3, _) => {
                let pictures = adv2::decode(name, data).map_err(text)?;
                let pictures = pictures.into_iter().map(|p| {
                    let picture = Picture::from(p.image).labelled(p.label);
                    match p.position {
                        Some((x, y)) => picture.at(x, y),
                        None => picture,
                    }
                });
                Ok(pictures.collect())
            }
            (Engine::Lpp, extension) => lpp(extension, data),
            (Engine::MainSystem, extension) => mainsystem(extension, data),
            (Engine::Tcd3, _) => one(topcat_tcd3::spd::decode(data)),
        }
    }
}

fn one<I: Into<Picture>, E: std::fmt::Display>(
    image: Result<I, E>,
) -> Result<Vec<Picture>, String> {
    Ok(vec![image.map_err(text)?.into()])
}

fn lpp(extension: &str, data: &[u8]) -> Result<Vec<Picture>, String> {
    let table = |decode: &dyn Fn(&[u8]) -> Result<Image, overflow_lpp::ImageError>| {
        let table = FrameTable::parse(data).map_err(text)?;
        let frames = table.frames.iter().enumerate();
        frames
            .map(|(i, frame)| {
                let image = decode(frame).map_err(text)?;
                Ok(Picture::from(image).labelled(format!("{i:03}")))
            })
            .collect()
    };
    let mask = |(width, height): (u32, u32)| {
        let raw = data.get(..(width * height) as usize);
        one(decode_gray(raw.ok_or("mask too short")?, width, height))
    };
    match extension {
        "crgb" | "bgd" => one(decode_screen_rgb(data)),
        "char" => one(decode_screen_char(data)),
        "pchr" => table(&|frame| decode_screen_char(frame)),
        "icon" => table(&|frame| decode_char(frame, ICON_SIZE.0, ICON_SIZE.1)),
        "prgb" => table(&|frame| decode_prgb_frame(frame)),
        "p256" => {
            let mut pictures = Vec::new();
            for (i, record) in P256::parse(data).records.iter().enumerate() {
                for (grey, suffix) in [(false, ""), (true, "_grey")] {
                    let image = P256::decode(record, grey).map_err(text)?;
                    pictures.push(Picture::from(image).labelled(format!("{i:03}{suffix}")));
                }
            }
            Ok(pictures)
        }
        "canm" => {
            let canm = Canm::parse(data).map_err(text)?;
            let mut pictures = Vec::new();
            for (t, track) in canm.tracks.iter().enumerate().filter(|(_, t)| t.kind != 0) {
                for frame in 0..usize::from(track.frame_count) {
                    let image = Canm::decode_frame(data, track, frame).map_err(text)?;
                    let picture = Picture::from(image).labelled(format!("t{t}_{frame:02}"));
                    pictures.push(picture.at(track.x, track.y));
                }
            }
            Ok(pictures)
        }
        "alpf" => mask(ALPF_SIZE),
        "alpm" => mask((SCREEN_WIDTH, SCREEN_HEIGHT)),
        _ => Err("not a picture".to_owned()),
    }
}

fn mainsystem(extension: &str, data: &[u8]) -> Result<Vec<Picture>, String> {
    let sprite = |data: &[u8]| -> Result<Picture, String> {
        let header = Chr::parse(data).map_err(text)?;
        let (image, _) = Chr::decode(data).map_err(text)?;
        Ok(Picture::from(image).at(header.x, header.y))
    };
    match extension {
        "bgd" => one(Bgd::decode(data)),
        "texb" => one(decode_texb(data)),
        "alp" => one(decode_alp(data)),
        "cmap" => one(Cmap::parse(data).map(|map| map.to_image())),
        "cgd" => {
            let header = Cgd::parse(data).map_err(text)?;
            let mut pictures = one(Cgd::decode(data).map(|(image, _)| image))?;
            if let Some(block) = header.anim_block(data).map_err(text)? {
                pictures.extend(mouths(block)?);
            }
            Ok(pictures)
        }
        "chr" => {
            let header = Chr::parse(data).map_err(text)?;
            let mut pictures = vec![sprite(data)?];
            pictures.extend(mouths(header.anim_block(data).map_err(text)?)?);
            Ok(pictures)
        }
        "manp" => {
            let manp = Manp::parse(data).map_err(text)?;
            let frames = manp.frames.iter();
            frames
                .map(|&(id, frame)| Ok(sprite(frame)?.labelled(format!("{id:02}"))))
                .collect()
        }
        _ => Err("not a picture".to_owned()),
    }
}

/// The frames of the animated parts of a `.CGD` or `.CHR`, placed where the
/// engine draws them (the same coordinates as a sprite's position).
fn mouths(block: &[u8]) -> Result<Vec<Picture>, String> {
    let (parts, _) = parse_anim(block).map_err(text)?;
    let mut pictures = Vec::new();
    for (k, part) in parts.iter().enumerate() {
        for f in 0..usize::from(part.frame_count) {
            if let Some(image) = part.frame(f) {
                let picture = Picture::from(image).labelled(format!("mouth{k}_{f}"));
                pictures.push(picture.at(part.x, part.y));
            }
        }
    }
    Ok(pictures)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_told_by_the_extension() {
        assert!(Engine::Adv3.is_picture("a.EVD") && !Engine::Adv2.is_picture("a.EVD"));
        assert!(Engine::Adv3.is_picture("a.alpf") && !Engine::Adv3.is_picture("a.anm"));
        assert!(Engine::MainSystem.is_picture("MODE/CG.CGD"));
        assert!(!Engine::Lpp.is_picture("bgd") && !Engine::Tcd3.is_picture("A.TCT"));
    }

    #[test]
    fn damaged_pictures_are_errors() {
        for (engine, names) in [
            (Engine::Adv2, &["a.crgb", "a.anim", "a.sanm"][..]),
            (Engine::Adv3, &["a.evd", "a.img", "a.chd"]),
            (Engine::Lpp, &["a.bgd", "a.char", "a.alpf", "a.alpm"]),
            (Engine::MainSystem, &["a.bgd", "a.cgd", "a.chr", "a.texb"]),
            (Engine::Tcd3, &["a.spd"]),
        ] {
            for name in names {
                assert!(engine.is_picture(name), "{name}");
                assert!(engine.decode(name, &[1, 2, 3]).is_err(), "{name}");
            }
        }
    }
}
