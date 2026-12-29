//! What the preview shows of a member.

use std::io::Cursor;

use encoding_rs::{SHIFT_JIS, UTF_16BE, UTF_16LE};

use super::sound::{Coded, Track, detect};
use super::{Category, extension};

/// Characters of a text that are shown.
const MAX_TEXT: usize = 200_000;
/// Of a line: data inside a text would take the window long to draw.
const MAX_LINE: usize = 2000;
/// Bytes shown of what has no better view.
const DUMP_SIZE: usize = 1024;
/// Pixels of a picture that is not the engine's.
const MAX_PIXELS: u64 = 1 << 28;

/// A picture, 8 bits per channel, from the top row down.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    /// Tells it from the member's other pictures; may be empty.
    pub label: String,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Frame {
    /// From grey (1 channel), RGB (3) or RGBA (4) pixels.
    pub fn new(label: String, width: u32, height: u32, channels: usize, pixels: Vec<u8>) -> Self {
        let rgba = match channels {
            1 => pixels.iter().flat_map(|&v| [v, v, v, 255]).collect(),
            3 => (pixels.as_chunks::<3>().0.iter())
                .flat_map(|p| [p[0], p[1], p[2], 255])
                .collect(),
            _ => pixels,
        };
        Frame {
            label,
            width,
            height,
            rgba,
        }
    }

    pub fn set_alpha(&mut self, alpha: &[u8]) {
        for (pixel, &alpha) in self.rgba.as_chunks_mut::<4>().0.iter_mut().zip(alpha) {
            pixel[3] = alpha;
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub frames: Vec<Frame>,
    pub text: Option<String>,
    pub tracks: Vec<Track>,
    /// Remarks on the member, one a line.
    pub notes: Vec<String>,
}

impl View {
    pub fn pictures(frames: Vec<Frame>) -> Self {
        View {
            frames,
            ..View::default()
        }
    }

    pub fn text(mut text: String) -> Self {
        let mut notes = Vec::new();
        // No line has more characters than bytes.
        if text.lines().any(|line| line.len() > MAX_LINE) {
            let mut is_cut = false;
            let lines = text
                .lines()
                .map(|line| match line.char_indices().nth(MAX_LINE) {
                    Some((end, _)) => {
                        is_cut = true;
                        format!("{}…\n", &line[..end])
                    }
                    None => format!("{line}\n"),
                });
            text = lines.collect();
            if is_cut {
                notes.push(format!(
                    "only the first {MAX_LINE} characters of each line are shown"
                ));
            }
        }
        if let Some((cut, _)) = text.char_indices().nth(MAX_TEXT) {
            text.truncate(cut);
            notes.push(format!("only the first {MAX_TEXT} characters are shown"));
        }
        View {
            text: Some(text),
            notes,
            ..View::default()
        }
    }

    pub fn sound(coded: Coded, data: Vec<u8>) -> Result<Self, String> {
        Ok(View {
            tracks: vec![Track::new(String::new(), coded, data)?],
            ..View::default()
        })
    }

    pub fn note(note: &str) -> Self {
        View {
            notes: vec![note.to_owned()],
            ..View::default()
        }
    }

    /// Of a file in a format that is not the engine's own.
    pub fn of_file(name: &str, data: Vec<u8>) -> Result<View, String> {
        if let Some(format) = picture_format(&data) {
            let frame = decode(&data, format)?;
            return Ok(View::pictures(vec![frame]));
        }
        if let Some(coded) = detect(&data) {
            return View::sound(coded, data);
        }
        match Category::of_name(name) {
            Category::Sound => return Ok(View::note("a format of sound that is not known")),
            Category::Movie => return Ok(View::default()),
            _ => {}
        }
        if let Some(text) = text_of(name, &data) {
            return Ok(View::text(text));
        }
        Ok(View::text(dump(&data)))
    }
}

fn picture_format(data: &[u8]) -> Option<image::ImageFormat> {
    if data.starts_with(b"\x89PNG") {
        Some(image::ImageFormat::Png)
    } else if data.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(image::ImageFormat::Jpeg)
    } else if data.starts_with(b"BM") && data.get(6..10) == Some(&[0; 4]) {
        Some(image::ImageFormat::Bmp)
    } else {
        None
    }
}

fn decode(data: &[u8], format: image::ImageFormat) -> Result<Frame, String> {
    let mut reader = image::ImageReader::with_format(Cursor::new(data), format);
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MAX_PIXELS * 4);
    reader.limits(limits);
    let picture = reader.decode().map_err(|e| e.to_string())?.into_rgba8();
    let (width, height) = picture.dimensions();
    Ok(Frame::new(
        String::new(),
        width,
        height,
        4,
        picture.into_raw(),
    ))
}

/// The PNG, BMP or JPEG in `data`.
pub fn decode_picture(data: &[u8]) -> Result<Frame, String> {
    let format = picture_format(data).ok_or("not a PNG, BMP or JPEG picture")?;
    decode(data, format)
}

/// The text of a file, if it is one: with a byte order mark, UTF-8 or
/// Shift-JIS.
fn text_of(name: &str, data: &[u8]) -> Option<String> {
    if let Some(rest) = data.strip_prefix(&[0xFF, 0xFE]) {
        return Some(UTF_16LE.decode_without_bom_handling(rest).0.into_owned());
    }
    if let Some(rest) = data.strip_prefix(&[0xFE, 0xFF]) {
        return Some(UTF_16BE.decode_without_bom_handling(rest).0.into_owned());
    }
    let is_binary = |b: &u8| *b < 0x20 && !matches!(b, b'\t' | b'\n' | b'\r' | 0x0C | 0x1A);
    if data.is_empty() || data.iter().any(is_binary) {
        return None;
    }
    let data = data.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(data);
    if let Ok(text) = std::str::from_utf8(data) {
        return Some(text.to_owned());
    }
    let (text, errors) = SHIFT_JIS.decode_without_bom_handling(data);
    // Files that say they are text may have a few wrong bytes.
    let says_text = matches!(
        extension(name).as_str(),
        "txt" | "csv" | "dsf" | "ini" | "ks" | "tjs" | "xml" | "lst" | "dfn"
    );
    (!errors || says_text).then(|| text.into_owned())
}

/// The first bytes in hexadecimal, and as ASCII.
fn dump(data: &[u8]) -> String {
    let mut out = String::new();
    for (row, bytes) in data[..data.len().min(DUMP_SIZE)].chunks(16).enumerate() {
        let mut hex: String = bytes.iter().map(|b| format!("{b:02X} ")).collect();
        while hex.len() < 48 {
            hex.push(' ');
        }
        let ascii: String = (bytes.iter())
            .map(|&b| {
                if (0x20..0x7F).contains(&b) {
                    char::from(b)
                } else {
                    '.'
                }
            })
            .collect();
        out.push_str(&format!("{:04X}  {hex} {ascii}\n", row * 16));
    }
    if data.len() > DUMP_SIZE {
        out.push_str("…\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channels_become_rgba() {
        let grey = Frame::new(String::new(), 2, 1, 1, vec![7, 9]);
        assert_eq!(grey.rgba, [7, 7, 7, 255, 9, 9, 9, 255]);
        let mut rgb = Frame::new(String::new(), 1, 1, 3, vec![1, 2, 3]);
        assert_eq!(rgb.rgba, [1, 2, 3, 255]);
        rgb.set_alpha(&[4]);
        assert_eq!(rgb.rgba, [1, 2, 3, 4]);
    }

    #[test]
    fn texts_are_told_from_data() {
        let text = |name: &str, data: &[u8]| text_of(name, data);
        assert_eq!(text("a", "añ".as_bytes()).as_deref(), Some("añ"));
        assert_eq!(text("a", b"\x82\xA0\r\n").as_deref(), Some("あ\r\n"));
        assert_eq!(text("a", b"\xFF\xFEa\0").as_deref(), Some("a"));
        assert_eq!(text("a", b"a\0b"), None);
        assert_eq!(text("a", b"\xFFabc"), None);
        assert!(text("a.txt", b"\xFFabc").is_some());
    }

    #[test]
    fn long_texts_are_cut() {
        let view = View::text("あ\n".repeat(MAX_TEXT));
        assert_eq!(view.text.unwrap().chars().count(), MAX_TEXT);
        assert_eq!(view.notes.len(), 1);
        let long = "あ".repeat(MAX_LINE);
        let view = View::text(format!("a\n{long}い\nb"));
        assert_eq!(view.text.unwrap(), format!("a\n{long}…\nb\n"));
        assert_eq!(view.notes.len(), 1);
        let view = View::text(long.clone());
        assert_eq!(view.text.unwrap().trim_end(), long);
        assert!(view.notes.is_empty());
    }

    #[test]
    fn data_is_dumped() {
        let view = View::of_file("a.dat", b"AB\0".to_vec()).unwrap();
        let text = view.text.unwrap();
        assert!(text.starts_with("0000  41 42 00 "), "{text}");
        assert!(text.ends_with(" AB.\n"), "{text}");
    }

    #[test]
    fn damaged_pictures_are_errors() {
        assert!(View::of_file("a.png", b"\x89PNG\r\n\x1a\n".to_vec()).is_err());
    }
}
