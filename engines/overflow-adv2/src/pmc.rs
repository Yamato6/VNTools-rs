//! Character files of the Pure Mail Checker (`OMAKE\pmc\NNNN.pmc`), the
//! desktop mail-checker mascot shipped in the extras folder of the build 201
//! game. `pmchk.exe` loads them as `%s%04d.PMC` (`LoadCharacter`,
//! `0x401f70`); character 0 is built into the executable as the resource
//! `IDR_FILE1`, in the same format.
//!
//! A file is a little-endian `u32` with the unpacked size followed by a
//! [`crate::lzss`] stream (`DecodeLz`, `0x4052c0`). Unpacked:
//!
//! | Offset | Size | Field |
//! |---|---|---|
//! | `0x000` | 16 | zero |
//! | `0x010` | 256 | character name, Shift-JIS, NUL-terminated |
//! | `0x110` | 8 | picture: offset, size |
//! | `0x118` | 8 | mask: offset, size |
//! | `0x120` | 264 × [`LINE_COUNT`] | lines: text (256 bytes), voice offset, voice size |
//! | `0x53A0` | | picture, mask and voices, at the offsets above |
//!
//! The picture is [`PICTURE_WIDTH`] × [`PICTURE_HEIGHT`] uncompressed
//! bottom-up `B, G, R` (`PaintCharacter`, `0x403620`); the mask has one byte
//! per pixel, also bottom-up, and any non-zero byte is part of the window
//! (`BuildMaskRegion`, `0x402170`). Voices are complete RIFF WAVE files; a
//! line without one has size 0. [`Event`] names what each line is for.

use thiserror::Error;

use crate::image::{self, Image, ImageError, PixelFormat};
use crate::lzss::{self, LzssError};

/// Width of the character picture.
pub const PICTURE_WIDTH: u32 = 360;
/// Height of the character picture.
pub const PICTURE_HEIGHT: u32 = 460;
/// Line slots in the table: the room between its start and `0x53A0`.
/// `GetLine` accepts indices up to 80, one past the table.
pub const LINE_COUNT: usize = 80;
/// Bytes of one line slot.
pub const LINE_SIZE: usize = 0x108;
/// Bytes of a text field (name, line text).
pub const TEXT_SIZE: usize = 0x100;

const NAME: usize = 0x10;
const PICTURE: usize = 0x110;
const MASK: usize = 0x118;
const LINES: usize = 0x120;
/// Bytes of the fixed header and line table.
pub const HEADER_SIZE: usize = LINES + LINE_COUNT * LINE_SIZE;

/// What a line is said for, by its index in the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// 0: the quit prompt (`AskQuit`, `0x402400`).
    Quit,
    /// 1–17: a mail-check error, shown after `ERROR` (`ShowErrorLine`,
    /// `0x403920`); the number is the index.
    Error(u8),
    /// 18: the mail check ended with an error (`ShowMailResult`, `0x402610`).
    CheckFailed,
    /// 19: no new mail.
    NoMail,
    /// 20: new mail; `%d` is the count.
    NewMail,
    /// 21–44: the hourly chime, `21 + hour`.
    Hour(u8),
    /// 45: the alarm clock; its voice loops.
    Alarm,
    /// 46: the timer; its voice loops.
    Timer,
    /// 47–79: not used by `pmchk.exe`.
    Unused(u8),
}

impl Event {
    /// The event of the line at `index` (below [`LINE_COUNT`]).
    pub fn of(index: usize) -> Self {
        let i = index as u8;
        match index {
            0 => Self::Quit,
            1..=17 => Self::Error(i),
            18 => Self::CheckFailed,
            19 => Self::NoMail,
            20 => Self::NewMail,
            21..=44 => Self::Hour(i - 21),
            45 => Self::Alarm,
            46 => Self::Timer,
            _ => Self::Unused(i),
        }
    }

    /// A short name for file names: `quit`, `error01`, `hour13`, ...
    pub fn label(self) -> String {
        match self {
            Self::Quit => "quit".into(),
            Self::Error(n) => format!("error{n:02}"),
            Self::CheckFailed => "check_failed".into(),
            Self::NoMail => "no_mail".into(),
            Self::NewMail => "new_mail".into(),
            Self::Hour(h) => format!("hour{h:02}"),
            Self::Alarm => "alarm".into(),
            Self::Timer => "timer".into(),
            Self::Unused(n) => format!("unused{n:02}"),
        }
    }
}

/// Errors produced while reading a `.pmc` file.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PmcError {
    /// The file is shorter than its size field or its header.
    #[error("file ends early: {0}")]
    Truncated(&'static str),
    /// The LZSS stream is broken.
    #[error("data could not be decompressed: {0}")]
    Lzss(#[from] LzssError),
    /// A block points outside the unpacked data.
    #[error("{what} at {offset:#x} + {size:#x} is outside the {len:#x}-byte file")]
    OutOfRange {
        what: &'static str,
        offset: u32,
        size: u32,
        len: usize,
    },
    /// The picture or mask has the wrong size.
    #[error(transparent)]
    Image(#[from] ImageError),
}

/// One line the character says: a text and, for most, a voice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// Position in the table.
    pub index: usize,
    /// The text, decoded from Shift-JIS. It may hold `\n` and a `%d`.
    pub text: String,
    /// The voice, a complete WAV file, if the line has one.
    pub voice: Option<Vec<u8>>,
}

impl Line {
    /// What the line is said for.
    pub fn event(&self) -> Event {
        Event::of(self.index)
    }
}

/// A decoded character file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Character {
    /// Name shown in the settings.
    pub name: String,
    /// The picture with the mask as alpha (0 or 255), top-down `R, G, B, A`.
    pub picture: Image,
    /// Every line slot with a text or a voice, in table order.
    pub lines: Vec<Line>,
}

/// Unpacks a `.pmc` file: the size field, then the LZSS stream.
pub fn unpack(data: &[u8]) -> Result<Vec<u8>, PmcError> {
    let size = data.get(..4).ok_or(PmcError::Truncated("size field"))?;
    let size = u32::from_le_bytes([size[0], size[1], size[2], size[3]]);
    Ok(lzss::decompress(&data[4..], size as usize)?)
}

fn u32_at(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]])
}

fn text_at(data: &[u8], at: usize) -> String {
    let field = &data[at..at + TEXT_SIZE];
    let len = field.iter().position(|&b| b == 0).unwrap_or(TEXT_SIZE);
    encoding_rs::SHIFT_JIS.decode(&field[..len]).0.into_owned()
}

/// The `(offset, size)` block at `at`, checked against the data. The
/// engine only looks at the offset when the size is not 0.
fn block<'a>(data: &'a [u8], at: usize, what: &'static str) -> Result<&'a [u8], PmcError> {
    let (offset, size) = (u32_at(data, at), u32_at(data, at + 4));
    if size == 0 {
        return Ok(&[]);
    }
    let out = || PmcError::OutOfRange {
        what,
        offset,
        size,
        len: data.len(),
    };
    let end = (offset as usize)
        .checked_add(size as usize)
        .ok_or_else(out)?;
    data.get(offset as usize..end).ok_or_else(out)
}

impl Character {
    /// Reads a `.pmc` file.
    pub fn read(data: &[u8]) -> Result<Self, PmcError> {
        Self::parse(&unpack(data)?)
    }

    /// Reads unpacked `.pmc` data.
    pub fn parse(data: &[u8]) -> Result<Self, PmcError> {
        if data.len() < HEADER_SIZE {
            return Err(PmcError::Truncated("header"));
        }
        let color = image::decode_bgr(
            block(data, PICTURE, "picture")?,
            PICTURE_WIDTH,
            PICTURE_HEIGHT,
        )?;
        let mask = image::decode_gray(block(data, MASK, "mask")?, PICTURE_WIDTH, PICTURE_HEIGHT)?;
        let pixels = color
            .pixels
            .chunks_exact(3)
            .zip(&mask.pixels)
            .flat_map(|(rgb, &m)| [rgb[0], rgb[1], rgb[2], if m == 0 { 0 } else { 255 }])
            .collect();
        let picture = Image {
            width: PICTURE_WIDTH,
            height: PICTURE_HEIGHT,
            format: PixelFormat::Rgba8,
            pixels,
        };
        let mut lines = Vec::new();
        for index in 0..LINE_COUNT {
            let at = LINES + index * LINE_SIZE;
            let text = text_at(data, at);
            let voice = block(data, at + TEXT_SIZE, "voice")?;
            if text.is_empty() && voice.is_empty() {
                continue;
            }
            lines.push(Line {
                index,
                text,
                voice: (!voice.is_empty()).then(|| voice.to_vec()),
            });
        }
        Ok(Self {
            name: text_at(data, NAME),
            picture,
            lines,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds an unpacked file with a black picture (one opaque top-right
    /// pixel), a voiced quit line and a silent hour line.
    fn sample() -> Vec<u8> {
        let pixels = (PICTURE_WIDTH * PICTURE_HEIGHT) as usize;
        let mut data = vec![0u8; HEADER_SIZE];
        data[NAME..NAME + 4].copy_from_slice(b"\x94\xfc\x8bI");
        let put = |data: &mut Vec<u8>, at: usize, bytes: &[u8]| {
            let offset = data.len() as u32;
            data[at..at + 4].copy_from_slice(&offset.to_le_bytes());
            data[at + 4..at + 8].copy_from_slice(&(bytes.len() as u32).to_le_bytes());
            data.extend_from_slice(bytes);
        };
        // Bottom row first: the last stored pixel is the top-right one.
        let mut color = vec![0u8; pixels * 3];
        color[pixels * 3 - 3..].copy_from_slice(&[1, 2, 3]);
        put(&mut data, PICTURE, &color);
        let mut mask = vec![0u8; pixels];
        mask[pixels - 1] = 1;
        put(&mut data, MASK, &mask);
        data[LINES..LINES + 3].copy_from_slice(b"bye");
        put(&mut data, LINES + TEXT_SIZE, b"RIFF....WAVE");
        let hour = LINES + 34 * LINE_SIZE;
        data[hour..hour + 3].copy_from_slice(b"1pm");
        data
    }

    #[test]
    fn reads_a_character() {
        let data = sample();
        let mut packed = (data.len() as u32).to_le_bytes().to_vec();
        packed.extend_from_slice(&lzss::encode_literals(&data));
        let ch = Character::read(&packed).unwrap();
        assert_eq!(ch.name, "美紀");
        let top_right = &ch.picture.row(0)[(PICTURE_WIDTH as usize - 1) * 4..];
        assert_eq!(top_right, [3, 2, 1, 255]);
        assert_eq!(&ch.picture.row(0)[..4], [0, 0, 0, 0]);
        assert_eq!(ch.lines.len(), 2);
        assert_eq!(
            (ch.lines[0].text.as_str(), ch.lines[0].event()),
            ("bye", Event::Quit)
        );
        assert_eq!(ch.lines[0].voice.as_deref(), Some(&b"RIFF....WAVE"[..]));
        assert_eq!(ch.lines[1].event(), Event::Hour(13));
        assert!(ch.lines[1].voice.is_none());
    }

    #[test]
    fn names_events() {
        assert_eq!(Event::of(1), Event::Error(1));
        assert_eq!(Event::of(21).label(), "hour00");
        assert_eq!(Event::of(44), Event::Hour(23));
        assert_eq!(Event::of(45), Event::Alarm);
        assert_eq!(Event::of(46), Event::Timer);
        assert_eq!(Event::of(79), Event::Unused(79));
    }

    #[test]
    fn rejects_damaged_files() {
        assert!(matches!(
            Character::read(&[1, 0]),
            Err(PmcError::Truncated(_))
        ));
        let data = sample();
        assert!(matches!(
            Character::parse(&data[..HEADER_SIZE - 1]),
            Err(PmcError::Truncated(_))
        ));
        let mut bad = data.clone();
        let voice = LINES + TEXT_SIZE;
        bad[voice..voice + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(
            Character::parse(&bad),
            Err(PmcError::OutOfRange { what: "voice", .. })
        ));
        let mut short = data;
        short[MASK + 4] = 7;
        assert!(Character::parse(&short).is_err());
    }
}
