//! Profiles: the UTF-16LE `*.INI` files of サマー・ラディッシュ・バケーション！！,
//! and the `StackWorkFile1.0` wrapper of `ENGINE.INI`.
//!
//! `LocalProfile.mod` reads and writes every profile (the members of
//! `INI.cmp`, `ENGINE.INI`, `SAVE\SMRADISH.INI`). Its parser
//! (`Profile_Parse` `0x10002820`) works on UTF-16LE text without a BOM:
//!
//! * lines end with CR LF, LF or a lone CR;
//! * a line starting with `#` is a comment (only in the first column);
//! * a line starting with `[` names a section: the name runs to the first
//!   `]` after its first character, or to the end of the line;
//! * any other line is `key = value`: the key is everything before the first
//!   `=`, the value everything after it with leading spaces and tabs skipped;
//!   tabs become spaces and trailing spaces are cut from both, leading spaces
//!   of the key are kept;
//! * names are compared exactly (`wcscmp`, case matters); a section named
//!   twice is one section, and a key set twice keeps its first place and its
//!   last value. Keys before the first section belong to the section `""`.
//!
//! A line that is neither a comment, a section nor has a `=` (an empty line
//! too) makes the engine read on into the following lines for the key; no
//! shipped profile has one, and [`Profile`] skips such lines.
//!
//! [`Profile`] keeps every line, so an unedited profile rebuilds byte for
//! byte ([`Profile::to_bytes`]); [`Profile::to_engine_bytes`] writes what the
//! engine's own writer (`Profile_Save` `0x100012d0`) writes, which is how
//! `SMRADISH.INI` is made.

use std::collections::HashMap;

use thiserror::Error;

use crate::lz;

/// First 16 bytes of a wrapped file such as `ENGINE.INI`.
pub const WORK_FILE_MAGIC: &[u8; 16] = b"StackWorkFile1.0";
/// Size of the fixed header before the size fields of a wrapped file.
pub const WORK_FILE_HEADER: usize = 0x104;
/// The method text at 0x50 that marks a compressed wrapped file:
/// 「かわら単純バイト圧縮」 in Shift-JIS with its NUL (`0x1000e230`).
pub const LZ_METHOD: &[u8; 21] =
    b"\x82\xa9\x82\xed\x82\xe7\x92\x50\x8f\x83\x83\x6f\x83\x43\x83\x67\x88\xb3\x8f\x6b\x00";

#[derive(Debug, Error, PartialEq, Eq)]
pub enum IniError {
    #[error("not a StackWorkFile1.0")]
    NotWorkFile,
    #[error("wrapped file ends early at offset {0:#x}")]
    Truncated(usize),
    #[error("compressed data: {0}")]
    Lz(#[from] lz::LzError),
    #[error("{0} bytes left after the wrapped data")]
    Trailing(usize),
}

/// How a line ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ending {
    CrLf,
    Lf,
    Cr,
    /// The last line, with nothing after it.
    None,
}

impl Ending {
    fn units(self) -> &'static [u16] {
        match self {
            Ending::CrLf => &[13, 10],
            Ending::Lf => &[10],
            Ending::Cr => &[13],
            Ending::None => &[],
        }
    }
}

/// What a line means to the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Kind {
    Comment,
    Section(String),
    Entry {
        key: String,
        value: String,
    },
    /// Neither: see the module docs.
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Line {
    text: Vec<u16>,
    ending: Ending,
}

impl Line {
    fn kind(&self) -> Kind {
        let text = &self.text;
        match text.first() {
            Some(&0x23) => Kind::Comment,
            Some(&0x5B) => {
                // The scan for `]` starts one character after the `[`.
                let end = text
                    .iter()
                    .skip(2)
                    .position(|&u| u == 0x5D)
                    .map_or(text.len(), |p| p + 2);
                Kind::Section(String::from_utf16_lossy(&text[1..end.max(1)]))
            }
            _ => match text.iter().position(|&u| u == 0x3D) {
                Some(eq) => {
                    let value = &text[eq + 1..];
                    let skip = value.iter().take_while(|&&u| u == 0x20 || u == 9).count();
                    Kind::Entry {
                        key: clean(&text[..eq]),
                        value: clean(&value[skip..]),
                    }
                }
                None => Kind::Other,
            },
        }
    }
}

/// Tabs to spaces, trailing spaces cut.
fn clean(units: &[u16]) -> String {
    let mut units: Vec<u16> = units
        .iter()
        .map(|&u| if u == 9 { 0x20 } else { u })
        .collect();
    while units.last() == Some(&0x20) {
        units.pop();
    }
    String::from_utf16_lossy(&units)
}

/// One section as the engine sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub name: String,
    /// Keys in first-seen order, each with its last value.
    pub entries: Vec<(String, String)>,
}

/// A profile: its lines as written, and the sections the engine reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    lines: Vec<Line>,
    /// A last odd byte, which the engine ignores.
    odd: Option<u8>,
    sections: Vec<Section>,
    /// Per section and entry, the line that set its value.
    places: Vec<Vec<usize>>,
    /// Position of each section by name.
    section_at: HashMap<String, usize>,
}

impl Profile {
    /// Reads UTF-16LE text. Never fails: like the engine it takes any bytes.
    pub fn parse(data: &[u8]) -> Self {
        let units: Vec<u16> = data
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        let odd = (data.len() % 2 == 1).then(|| data[data.len() - 1]);
        let mut lines = Vec::new();
        let mut start = 0;
        let mut i = 0;
        while i < units.len() {
            let ending = match units[i] {
                13 if units.get(i + 1) == Some(&10) => Ending::CrLf,
                13 => Ending::Cr,
                10 => Ending::Lf,
                _ => {
                    i += 1;
                    continue;
                }
            };
            lines.push(Line {
                text: units[start..i].to_vec(),
                ending,
            });
            i += ending.units().len();
            start = i;
        }
        if start < units.len() {
            lines.push(Line {
                text: units[start..].to_vec(),
                ending: Ending::None,
            });
        }
        let mut profile = Self {
            lines,
            odd,
            sections: Vec::new(),
            places: Vec::new(),
            section_at: HashMap::new(),
        };
        profile.index();
        profile
    }

    fn index(&mut self) {
        self.sections.clear();
        self.places.clear();
        self.section_at.clear();
        // Positions by name, so that a file with many keys stays linear.
        let section_at = &mut self.section_at;
        let mut entry_at: Vec<HashMap<String, usize>> = Vec::new();
        let mut current = String::new();
        for (n, line) in self.lines.iter().enumerate() {
            match line.kind() {
                Kind::Section(name) => current = name,
                Kind::Entry { key, value } => {
                    let s = *section_at.entry(current.clone()).or_insert_with(|| {
                        self.sections.push(Section {
                            name: current.clone(),
                            entries: Vec::new(),
                        });
                        self.places.push(Vec::new());
                        entry_at.push(HashMap::new());
                        self.sections.len() - 1
                    });
                    let section = &mut self.sections[s];
                    match entry_at[s].get(&key) {
                        Some(&e) => {
                            section.entries[e].1 = value;
                            self.places[s][e] = n;
                        }
                        None => {
                            entry_at[s].insert(key.clone(), section.entries.len());
                            section.entries.push((key, value));
                            self.places[s].push(n);
                        }
                    }
                }
                Kind::Comment | Kind::Other => {}
            }
        }
    }

    /// Sections in the engine's order. A section appears once it has a key:
    /// the engine also keeps empty ones it was asked about, but never one
    /// that is only named in the file.
    pub fn sections(&self) -> &[Section] {
        &self.sections
    }

    /// Lines that are neither a comment, a section nor a `key = value`
    /// (see the module docs); the engine would misread each of them.
    pub fn odd_lines(&self) -> usize {
        self.lines
            .iter()
            .filter(|l| l.kind() == Kind::Other)
            .count()
    }

    /// `Profile_GetString` (`0x10002a90`): the value, or `None`.
    pub fn get(&self, section: &str, key: &str) -> Option<&str> {
        self.sections[*self.section_at.get(section)?]
            .entries
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    /// `Profile_GetInt` (`0x10002ab0`): `_wtol` of the value, `default`
    /// when the key is missing.
    pub fn int(&self, section: &str, key: &str, default: i32) -> i32 {
        self.get(section, key).map_or(default, wtol)
    }

    /// `Profile_SetString` (`0x10002ae0`): sets a value. An existing key is
    /// changed on the line that set it, keeping everything up to the value;
    /// a new key is added after the last line of its section, a new section
    /// at the end.
    pub fn set(&mut self, section: &str, key: &str, value: &str) {
        let value: Vec<u16> = value.encode_utf16().collect();
        let s = self.section_at.get(section).copied();
        if let Some(s) = s
            && let Some(e) = self.sections[s].entries.iter().position(|(k, _)| k == key)
        {
            let line = &mut self.lines[self.places[s][e]];
            let eq = line.text.iter().position(|&u| u == 0x3D).unwrap_or(0);
            let skip = line.text[eq + 1..]
                .iter()
                .take_while(|&&u| u == 0x20 || u == 9)
                .count();
            line.text.truncate(eq + 1 + skip);
            line.text.extend(value);
            // Same line, same key: only this value changes, so the index
            // stays (rebuilding it on every edit is quadratic).
            if let Kind::Entry { value, .. } = line.kind() {
                self.sections[s].entries[e].1 = value;
                return;
            }
        } else {
            let ending = self.ending();
            let mut text: Vec<u16> = key.encode_utf16().collect();
            text.push(0x3D);
            text.extend(value);
            let line = Line { text, ending };
            match s {
                Some(s) => {
                    let after = self.places[s].iter().copied().max().unwrap_or(0);
                    self.lines.insert(after + 1, line);
                }
                None => {
                    if let Some(last) = self.lines.last_mut()
                        && last.ending == Ending::None
                    {
                        last.ending = ending;
                    }
                    let mut name = vec![0x5B];
                    name.extend(section.encode_utf16());
                    name.push(0x5D);
                    self.lines.push(Line { text: name, ending });
                    self.lines.push(line);
                }
            }
        }
        self.index();
    }

    /// `Profile_SetInt` (`0x10002b10`): the value as `%d`.
    pub fn set_int(&mut self, section: &str, key: &str, value: i32) {
        self.set(section, key, &value.to_string());
    }

    /// The ending of the first line, for added lines.
    fn ending(&self) -> Ending {
        match self.lines.first().map(|l| l.ending) {
            Some(Ending::None) | None => Ending::CrLf,
            Some(e) => e,
        }
    }

    /// The profile as read, with any edits: unedited, the input bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for line in &self.lines {
            for &u in line.text.iter().chain(line.ending.units()) {
                out.extend_from_slice(&u.to_le_bytes());
            }
        }
        out.extend(self.odd);
        out
    }

    /// What the engine writes when it saves the profile: for each section
    /// `[name]\n`, then `key=value\n` for each key, no comments, no BOM.
    pub fn to_engine_bytes(&self) -> Vec<u8> {
        let mut text = String::new();
        for section in &self.sections {
            text.push_str(&format!("[{}]\n", section.name));
            for (key, value) in &section.entries {
                text.push_str(&format!("{key}={value}\n"));
            }
        }
        text.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }
}

/// `_wtol`: leading white space, a sign, then digits; saturates.
fn wtol(text: &str) -> i32 {
    let text = text.trim_start_matches([' ', '\t', '\n', '\x0B', '\x0C', '\r']);
    let (negative, digits) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    let mut n: i64 = 0;
    for d in digits.bytes().take_while(u8::is_ascii_digit) {
        n = (n * 10 + i64::from(d - b'0')).min(1 << 31);
    }
    let n = if negative { -n } else { n };
    n.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

/// A file in the `StackWorkFile1.0` wrapper, opened by `FileSystem.mod`
/// (`FileSystem_OpenWorkFile` `0x100010b0`, given the path under
/// `WorkDirectory` by `0x10001270`) in place of a plain file.
///
/// ```text
/// 0x000  "StackWorkFile1.0"
/// 0x010  note, Shift-JIS, 64 bytes (「不明だけど圧縮した奴」)
/// 0x050  method, Shift-JIS, 176 bytes: LZ_METHOD means compressed
/// 0x100  u32 skip: extra bytes before the size fields (0)
/// compressed      0x104+skip  u32 stream size, u32 data size, LZ stream
/// not compressed  0x104+skip  u32 (unused), u32 data size, data
/// ```
///
/// The LZ is the one of the packs ([`lz`]). The engine reads only the
/// stated sizes; nothing follows the data in the shipped file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkFile {
    /// Bytes 0..0x104 plus the `skip` extra bytes, as read.
    pub header: Vec<u8>,
    pub compressed: bool,
    /// The unused field of an uncompressed file.
    pub unused: u32,
    /// The data, unpacked.
    pub data: Vec<u8>,
    /// The stream as read, reused while `data` is unchanged (the crate's
    /// encoder is not the original one).
    stream: Vec<u8>,
}

impl WorkFile {
    pub fn is_work_file(data: &[u8]) -> bool {
        data.starts_with(WORK_FILE_MAGIC)
    }

    pub fn parse(data: &[u8]) -> Result<Self, IniError> {
        if !Self::is_work_file(data) {
            return Err(IniError::NotWorkFile);
        }
        let u32_at = |at: usize| -> Result<u32, IniError> {
            data.get(at..at + 4)
                .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                .ok_or(IniError::Truncated(at))
        };
        let skip = u32_at(0x100)? as usize;
        let fields = WORK_FILE_HEADER
            .checked_add(skip)
            .ok_or(IniError::Truncated(0x100))?;
        let header = data
            .get(..fields)
            .ok_or(IniError::Truncated(data.len()))?
            .to_vec();
        let compressed = data[0x50..].starts_with(LZ_METHOD);
        let first = u32_at(fields)?;
        let size = u32_at(fields + 4)? as usize;
        let start = fields + 8;
        let (data_out, stream, end, unused) = if compressed {
            let end = start
                .checked_add(first as usize)
                .filter(|&e| e <= data.len())
                .ok_or(IniError::Truncated(data.len()))?;
            let stream = &data[start..end];
            let (out, _) = lz::decompress(stream, size)?;
            (out, stream.to_vec(), end, 0)
        } else {
            let end = start
                .checked_add(size)
                .filter(|&e| e <= data.len())
                .ok_or(IniError::Truncated(data.len()))?;
            (data[start..end].to_vec(), Vec::new(), end, first)
        };
        if end != data.len() {
            return Err(IniError::Trailing(data.len() - end));
        }
        Ok(Self {
            header,
            compressed,
            unused,
            data: data_out,
            stream,
        })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = self.header.clone();
        if self.compressed {
            let keep = lz::decompress(&self.stream, self.data.len())
                .is_ok_and(|(d, used)| d == self.data && used == self.stream.len());
            let stream = if keep {
                self.stream.clone()
            } else {
                lz::compress(&self.data)
            };
            out.extend_from_slice(&(stream.len() as u32).to_le_bytes());
            out.extend_from_slice(&(self.data.len() as u32).to_le_bytes());
            out.extend_from_slice(&stream);
        } else {
            out.extend_from_slice(&self.unused.to_le_bytes());
            out.extend_from_slice(&(self.data.len() as u32).to_le_bytes());
            out.extend_from_slice(&self.data);
        }
        out
    }
}

/// Reads a profile that may be wrapped (`ENGINE.INI`) or plain.
pub fn read_profile(data: &[u8]) -> Result<Profile, IniError> {
    if WorkFile::is_work_file(data) {
        Ok(Profile::parse(&WorkFile::parse(data)?.data))
    } else {
        Ok(Profile::parse(data))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(text: &str) -> Vec<u8> {
        text.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }

    #[test]
    fn parses_like_the_engine() {
        let text = "##\r\nfree = 1\r\n[A]\nKey\t = a\tb  \r\n  Pad=x\r#=c\n[B]junk]\nK=1\n[A]\nKey=last\nk=2\n[]]\nZ=3\nno equals\n[";
        let p = Profile::parse(&utf16(text));
        let names: Vec<_> = p.sections().iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["", "A", "B", "]"]);
        assert_eq!(p.get("", "free"), Some("1"));
        assert_eq!(p.get("A", "Key"), Some("last"));
        assert_eq!(p.sections()[1].entries[0].0, "Key");
        assert_eq!(p.get("A", "  Pad"), Some("x"));
        assert_eq!(p.get("A", "k"), Some("2"));
        assert_eq!(p.get("a", "k"), None);
        assert_eq!(p.get("B", "K"), Some("1"));
        assert_eq!(p.get("]", "Z"), Some("3"));
        assert_eq!(p.odd_lines(), 1);
        assert_eq!(p.to_bytes(), utf16(text));
    }

    #[test]
    fn values_keep_inner_text() {
        let p = Profile::parse(&utf16("[S]\nA = x = y \t\nB =\nC=\t-12abc\n"));
        assert_eq!(p.get("S", "A"), Some("x = y"));
        assert_eq!(p.get("S", "B"), Some(""));
        assert_eq!(p.int("S", "C", 7), -12);
        assert_eq!(p.int("S", "B", 7), 0);
        assert_eq!(p.int("S", "D", 7), 7);
        assert_eq!(wtol("99999999999"), i32::MAX);
        assert_eq!(wtol("-99999999999"), i32::MIN);
    }

    #[test]
    fn set_edits_in_place() {
        let mut p = Profile::parse(&utf16("#c\r\n[S]\r\nA   = 1\r\nB = 2\r\n[T]\r\nC = 3"));
        p.set("S", "A", "10");
        p.set_int("S", "N", -4);
        p.set("U", "D", "x");
        assert_eq!(
            p.to_bytes(),
            utf16("#c\r\n[S]\r\nA   = 10\r\nB = 2\r\nN=-4\r\n[T]\r\nC = 3\r\n[U]\r\nD=x\r\n")
        );
        assert_eq!(
            p.to_engine_bytes(),
            utf16("[S]\nA=10\nB=2\nN=-4\n[T]\nC=3\n[U]\nD=x\n")
        );
    }

    #[test]
    fn odd_byte_survives() {
        let mut data = utf16("[S]\nA=1");
        data.push(0x41);
        let p = Profile::parse(&data);
        assert_eq!(p.get("S", "A"), Some("1"));
        assert_eq!(p.to_bytes(), data);
    }

    #[test]
    fn work_file_round_trip() {
        let payload = utf16("[Window]\r\nWidth = 800\r\n");
        let mut file = WORK_FILE_MAGIC.to_vec();
        file.resize(0x50, 0);
        file.extend_from_slice(LZ_METHOD);
        file.resize(WORK_FILE_HEADER, 0);
        let stream = lz::compress(&payload);
        file.extend_from_slice(&(stream.len() as u32).to_le_bytes());
        file.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        file.extend_from_slice(&stream);
        let w = WorkFile::parse(&file).unwrap();
        assert!(w.compressed);
        assert_eq!(w.data, payload);
        assert_eq!(w.to_bytes(), file);
        assert_eq!(read_profile(&file).unwrap().int("Window", "Width", 0), 800);

        let mut plain = WORK_FILE_MAGIC.to_vec();
        plain.resize(WORK_FILE_HEADER, 0);
        plain.extend_from_slice(&5u32.to_le_bytes());
        plain.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        plain.extend_from_slice(&payload);
        let w = WorkFile::parse(&plain).unwrap();
        assert!(!w.compressed);
        assert_eq!(w.unused, 5);
        assert_eq!(w.to_bytes(), plain);

        assert_eq!(
            WorkFile::parse(&plain[..0x108]),
            Err(IniError::Truncated(0x108))
        );
        plain.push(0);
        assert_eq!(WorkFile::parse(&plain), Err(IniError::Trailing(1)));
    }
}
