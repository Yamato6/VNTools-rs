//! Members have no extension: what they are is in their first bytes.

use crate::picture::is_raw;

/// What a member holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// A `CompressedBG___` picture.
    CompressedBg,
    /// A raw BGI picture.
    Picture,
    /// A compiled scenario script.
    Script,
    /// Sound: a `bw  ` header and an Ogg Vorbis file.
    Sound,
    /// Bytecode of the engine's own programs (`._bp`).
    Program,
    /// A `BF_Movie` animation.
    Animation,
    Mpeg,
    Mp4,
    Ogg,
    Png,
    Bmp,
    OpenType,
    TrueType,
    Other,
}

impl Kind {
    /// From the first 32 bytes, or the whole member if it is shorter,
    /// without the BSE and DSC layers ([`crate::unpack_head`]).
    pub fn detect(data: &[u8]) -> Kind {
        let at = |offset: usize, magic: &[u8]| {
            data.get(offset..)
                .is_some_and(|rest| rest.starts_with(magic))
        };
        if at(0, b"CompressedBG___") {
            Kind::CompressedBg
        } else if at(0, b"BurikoCompiledScriptVer1.00\0") {
            Kind::Script
        } else if at(4, b"bw  ") {
            Kind::Sound
        } else if at(0, b"OTTO") {
            Kind::OpenType
        } else if at(0, b"\0\x01\0\0") {
            Kind::TrueType
        } else if at(0, b"\x89PNG\r\n\x1a\n") {
            Kind::Png
        } else if at(0, b"BM") {
            Kind::Bmp
        } else if at(0, b"OggS") {
            Kind::Ogg
        } else if at(0, b"BF_Movie") {
            Kind::Animation
        } else if at(0, b"\0\0\x01\xba") {
            Kind::Mpeg
        } else if at(4, b"ftyp") {
            Kind::Mp4
        } else if is_raw(data) {
            Kind::Picture
        } else if data.len() >= 8 && at(0, b"\x10\0\0\0") {
            Kind::Program
        } else {
            Kind::Other
        }
    }

    /// Whether [`crate::Picture`] reads it.
    pub fn is_picture(self) -> bool {
        matches!(self, Kind::CompressedBg | Kind::Picture)
    }

    /// The usual extension, for the kinds that other programs open. The
    /// members themselves seldom have it in their names.
    pub fn extension(self) -> Option<&'static str> {
        match self {
            Kind::Animation
            | Kind::Mpeg
            | Kind::Mp4
            | Kind::Ogg
            | Kind::Png
            | Kind::Bmp
            | Kind::OpenType
            | Kind::TrueType => Some(self.name()),
            _ => None,
        }
    }

    /// A short name for listings.
    pub fn name(self) -> &'static str {
        match self {
            Kind::CompressedBg => "cbg",
            Kind::Picture => "bgi",
            Kind::Script => "script",
            Kind::Sound => "bw",
            Kind::Program => "bp",
            Kind::Animation => "bmv",
            Kind::Mpeg => "mpg",
            Kind::Mp4 => "mp4",
            Kind::Ogg => "ogg",
            Kind::Png => "png",
            Kind::Bmp => "bmp",
            Kind::OpenType => "otf",
            Kind::TrueType => "ttf",
            Kind::Other => "data",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_come_from_the_contents() {
        let cases: [(&[u8], Kind); 9] = [
            (b"CompressedBG___\0", Kind::CompressedBg),
            (b"@\0\0\0bw  ", Kind::Sound),
            (b"\x20\0\x10\0\x20\0\0\0\0\0\0\0\0\0\0\0", Kind::Picture),
            (b"\x20\0\x10\0\x10\0\0\0\0\0\0\0\0\0\0\0", Kind::Other),
            (b"\x10\0\0\0\x30\x01\0\0", Kind::Program),
            (b"\x10\0\0\0", Kind::Other),
            (b"\0\0\x01\xba", Kind::Mpeg),
            (b"BurikoCompiledScriptVer1.00", Kind::Other),
            (b"", Kind::Other),
        ];
        for (data, kind) in cases {
            assert_eq!(Kind::detect(data), kind, "{data:?}");
        }
    }
}
