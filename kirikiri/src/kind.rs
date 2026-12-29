//! What a member holds, by its first bytes.

/// Extensions of the engine's text files, which have no magic.
const TEXT: [&str; 7] = ["ks", "tjs", "txt", "csv", "ini", "func", "asd"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// A TLG0, TLG5 or TLG6 picture.
    Tlg,
    Png,
    Jpeg,
    Bmp,
    Ogg,
    Wave,
    /// PSB data, plain or in an `mdf` wrapper.
    Psb,
    /// An SQLite database (`.sdb`).
    Database,
    /// WMV, MPEG or MP4.
    Movie,
    /// A TrueType or OpenType font, or a prerendered one (`.tft`).
    Font,
    /// Loop points of a track (`.sli`).
    Loop,
    /// Scripts and tables, by their extension.
    Text,
    Other,
}

impl Kind {
    /// Bytes that [`Kind::detect`] looks at.
    pub const HEAD_SIZE: usize = 16;

    /// From the name and the first [`Kind::HEAD_SIZE`] bytes, or the whole
    /// member if it is shorter.
    pub fn detect(name: &str, head: &[u8]) -> Kind {
        let at = |offset: usize, magic: &[u8]| {
            head.get(offset..)
                .is_some_and(|rest| rest.starts_with(magic))
        };
        if at(0, b"TLG0.0\0sds\x1a") || at(0, b"TLG5.0\0raw\x1a") || at(0, b"TLG6.0\0raw\x1a") {
            Kind::Tlg
        } else if at(0, b"\x89PNG\r\n\x1a\n") {
            Kind::Png
        } else if at(0, b"\xff\xd8\xff") {
            Kind::Jpeg
        } else if at(0, b"BM") {
            Kind::Bmp
        } else if at(0, b"OggS") {
            Kind::Ogg
        } else if at(0, b"RIFF") && at(8, b"WAVE") {
            Kind::Wave
        } else if at(0, b"PSB\0") || at(0, b"mdf\0") {
            Kind::Psb
        } else if at(0, b"SQLite format 3\0") {
            Kind::Database
        } else if at(0, b"\x30\x26\xb2\x75")
            || at(0, b"\0\0\x01\xba")
            || at(0, b"\0\0\x01\xb3")
            || at(4, b"ftyp")
        {
            Kind::Movie
        } else if at(0, b"TVP ") || at(0, b"OTTO") || at(0, b"\0\x01\0\0") {
            Kind::Font
        } else if at(0, b"#2.") {
            Kind::Loop
        } else if name
            .rsplit_once('.')
            .is_some_and(|(_, ext)| TEXT.iter().any(|t| ext.eq_ignore_ascii_case(t)))
        {
            Kind::Text
        } else {
            Kind::Other
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Kind::Tlg => "tlg",
            Kind::Png => "png",
            Kind::Jpeg => "jpg",
            Kind::Bmp => "bmp",
            Kind::Ogg => "ogg",
            Kind::Wave => "wav",
            Kind::Psb => "psb",
            Kind::Database => "sdb",
            Kind::Movie => "video",
            Kind::Font => "font",
            Kind::Loop => "loop",
            Kind::Text => "text",
            Kind::Other => "data",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contents_go_before_the_extension() {
        assert_eq!(Kind::detect("a.txt", b"TLG5.0\0raw\x1a\x04"), Kind::Tlg);
        assert_eq!(Kind::detect("a.KS", b"*start"), Kind::Text);
        assert_eq!(Kind::detect("a.sfl", b"RIFF\0\0\0\0SFPL"), Kind::Other);
        assert_eq!(Kind::detect("ks", b""), Kind::Other);
    }
}
