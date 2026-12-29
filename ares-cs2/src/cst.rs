//! CatScene scripts (`.cst`): a list of lines, each a command, a text, a
//! speaker's name or a pause, packed with zlib.

use std::fmt::Write;

use encoding_rs::SHIFT_JIS;
use thiserror::Error;

use crate::zlib::{deflate, inflate};

pub const MAGIC: &[u8; 8] = b"CatScene";
/// Magic, packed size and size.
const HEADER_SIZE: usize = 16;
/// The four numbers before the blocks. Offsets count from their end.
const SCRIPT_HEADER_SIZE: usize = 16;
const BLOCK_SIZE: usize = 8;
/// Larger scripts are taken as damaged. The game's largest takes 264 KB.
const MAX_SIZE: usize = 1 << 28;

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum CstError {
    #[error("not a CatScene script")]
    NotCst,
    #[error("damaged script: {0}")]
    Damaged(&'static str),
}

/// What a line is, by its second byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// 0x02: waits for a click.
    Wait,
    /// 0x03: waits for a click and starts a new page.
    Page,
    /// 0x20: text to show.
    Text,
    /// 0x21: the name of who speaks the next text.
    Name,
    /// 0x30: a command, with its arguments after spaces.
    Command,
    Other(u8),
}

impl From<u8> for Kind {
    fn from(value: u8) -> Self {
        match value {
            0x02 => Self::Wait,
            0x03 => Self::Page,
            0x20 => Self::Text,
            0x21 => Self::Name,
            0x30 => Self::Command,
            other => Self::Other(other),
        }
    }
}

impl From<Kind> for u8 {
    fn from(kind: Kind) -> Self {
        match kind {
            Kind::Wait => 0x02,
            Kind::Page => 0x03,
            Kind::Text => 0x20,
            Kind::Name => 0x21,
            Kind::Command => 0x30,
            Kind::Other(other) => other,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// 1 in every line of the known games.
    pub mark: u8,
    pub kind: Kind,
    /// Shift-JIS, without the NUL that ends it.
    pub text: Vec<u8>,
}

/// A run of lines. In the known games each ends in a pause.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Block {
    pub count: u32,
    pub first: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cst {
    pub blocks: Vec<Block>,
    pub lines: Vec<Line>,
}

/// The number at `at`, or an error if the data ends before.
fn u32_at(data: &[u8], at: usize) -> Result<u32, CstError> {
    data.get(at..)
        .and_then(|rest| rest.first_chunk())
        .map(|bytes| u32::from_le_bytes(*bytes))
        .ok_or(CstError::Damaged("it is cut short"))
}

/// A script's contents before zlib.
pub fn unpack(data: &[u8]) -> Result<Vec<u8>, CstError> {
    if !data.starts_with(MAGIC) {
        return Err(CstError::NotCst);
    }
    let (packed_size, size) = (u32_at(data, 8)?, u32_at(data, 12)?);
    let packed = data[HEADER_SIZE..]
        .get(..packed_size as usize)
        .ok_or(CstError::Damaged("it is cut short"))?;
    inflate(packed, size, MAX_SIZE).map_err(CstError::Damaged)
}

impl Cst {
    /// Reads a script. Lines must follow one another as the known games have
    /// them, so nothing of the file is left out.
    pub fn parse(data: &[u8]) -> Result<Self, CstError> {
        Self::parse_unpacked(&unpack(data)?)
    }

    /// Reads what [`unpack`] gives.
    pub fn parse_unpacked(data: &[u8]) -> Result<Self, CstError> {
        let numbers = [0, 4, 8, 12].map(|at| u32_at(data, at));
        let [size, blocks, table, strings] = numbers;
        let (size, blocks) = (size? as usize, blocks? as usize);
        let (table, strings) = (table? as usize, strings? as usize);
        let data = &data[SCRIPT_HEADER_SIZE..];
        if size != data.len() {
            return Err(CstError::Damaged("its size is wrong"));
        }
        if table > strings || strings > size || (strings - table) % 4 != 0 {
            return Err(CstError::Damaged("its tables are out of place"));
        }
        if table % BLOCK_SIZE != 0 || table / BLOCK_SIZE != blocks {
            return Err(CstError::Damaged("the number of blocks is wrong"));
        }
        let blocks = (0..table)
            .step_by(BLOCK_SIZE)
            .map(|at| {
                Ok(Block {
                    count: u32_at(data, at)?,
                    first: u32_at(data, at + 4)?,
                })
            })
            .collect::<Result<_, CstError>>()?;

        let mut lines = Vec::with_capacity((strings - table) / 4);
        let mut rest = &data[strings..];
        for at in (table..strings).step_by(4) {
            let position = size - strings - rest.len();
            if u32_at(data, at)? as usize != position {
                return Err(CstError::Damaged("its lines are not in sequence"));
            }
            let [mark, kind, text @ ..] = rest else {
                return Err(CstError::Damaged("a line is cut short"));
            };
            let end = text
                .iter()
                .position(|&b| b == 0)
                .ok_or(CstError::Damaged("a line is cut short"))?;
            lines.push(Line {
                mark: *mark,
                kind: (*kind).into(),
                text: text[..end].to_vec(),
            });
            rest = &text[end + 1..];
        }
        if !rest.is_empty() {
            return Err(CstError::Damaged("there is data after its lines"));
        }
        Ok(Cst { blocks, lines })
    }

    /// The script before zlib: what [`unpack`] gives.
    pub fn to_unpacked(&self) -> Vec<u8> {
        let table = self.blocks.len() * BLOCK_SIZE;
        let strings = table + self.lines.len() * 4;
        let mut offsets = Vec::with_capacity(strings - table);
        let mut body = Vec::new();
        for line in &self.lines {
            offsets.extend_from_slice(&(body.len() as u32).to_le_bytes());
            body.extend_from_slice(&[line.mark, line.kind.into()]);
            body.extend_from_slice(&line.text);
            body.push(0);
        }
        let mut out = Vec::with_capacity(SCRIPT_HEADER_SIZE + strings + body.len());
        for number in [strings + body.len(), self.blocks.len(), table, strings] {
            out.extend_from_slice(&(number as u32).to_le_bytes());
        }
        for block in &self.blocks {
            out.extend_from_slice(&block.count.to_le_bytes());
            out.extend_from_slice(&block.first.to_le_bytes());
        }
        out.extend(offsets);
        out.extend(body);
        out
    }

    /// The file. Its contents are the game's, but zlib may pack them in
    /// other bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        let unpacked = self.to_unpacked();
        let packed = deflate(&unpacked);
        let mut out = MAGIC.to_vec();
        out.extend_from_slice(&(packed.len() as u32).to_le_bytes());
        out.extend_from_slice(&(unpacked.len() as u32).to_le_bytes());
        out.extend(packed);
        out
    }

    /// The script as text: the number, kind and text of each line, with a
    /// `[block]` before those that start one.
    pub fn listing(&self) -> String {
        let mut starts: Vec<(u32, usize)> = (self.blocks.iter().zip(0..))
            .map(|(b, i)| (b.first, i))
            .collect();
        starts.sort_unstable();
        let mut starts = starts.into_iter().peekable();
        let mut out = format!(
            "; {} blocks, {} lines\n",
            self.blocks.len(),
            self.lines.len()
        );
        let list_block = |out: &mut String, index: usize| {
            let Block { count, first } = self.blocks[index];
            let _ = writeln!(out, "\n[block {index}: {count} lines from {first}]");
        };
        for (i, line) in self.lines.iter().enumerate() {
            while let Some((_, index)) = starts.next_if(|&(first, _)| first as usize <= i) {
                list_block(&mut out, index);
            }
            let _ = write!(out, "{i:05} ");
            if line.mark != 1 {
                let _ = write!(out, "(mark {}) ", line.mark);
            }
            match line.kind {
                Kind::Wait => out += "wait",
                Kind::Page => out += "page",
                Kind::Text => out += "text",
                Kind::Name => out += "name",
                Kind::Command => out += "    ",
                Kind::Other(kind) => {
                    let _ = write!(out, "{kind:#04x}");
                }
            }
            if !line.text.is_empty() {
                out.push(' ');
                out += &decode_text(&line.text);
            }
            out.push('\n');
        }
        for (_, index) in starts {
            list_block(&mut out, index);
        }
        out
    }
}

pub(crate) fn decode_text(bytes: &[u8]) -> String {
    let (text, _) = SHIFT_JIS.decode_without_bom_handling(bytes);
    text.into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn script() -> Cst {
        let line = |kind, text: &str| Line {
            mark: 1,
            kind,
            text: SHIFT_JIS.encode(text).0.into_owned(),
        };
        Cst {
            blocks: vec![Block { count: 3, first: 0 }, Block { count: 1, first: 3 }],
            lines: vec![
                line(Kind::Name, "雄二"),
                line(Kind::Text, "「…これは…」"),
                line(Kind::Wait, ""),
                line(Kind::Command, "bg 0 BG11n 0 0 0"),
            ],
        }
    }

    #[test]
    fn scripts_round_trip() {
        for script in [script(), Cst::default()] {
            let bytes = script.to_bytes();
            assert_eq!(Cst::parse(&bytes).unwrap(), script);
            assert_eq!(unpack(&bytes).unwrap(), script.to_unpacked());
        }
    }

    #[test]
    fn scripts_are_listed() {
        assert_eq!(
            script().listing(),
            "; 2 blocks, 4 lines\n\n[block 0: 3 lines from 0]\n00000 name 雄二\n\
             00001 text 「…これは…」\n00002 wait\n\n[block 1: 1 lines from 3]\n\
             00003      bg 0 BG11n 0 0 0\n"
        );
        let mut odd = script();
        odd.blocks[1].first = 9;
        odd.lines[2].kind = Kind::Other(0x21 + 1);
        odd.lines[2].mark = 2;
        let listing = odd.listing();
        assert!(listing.contains("00002 (mark 2) 0x22\n"));
        assert!(listing.ends_with("\n[block 1: 1 lines from 9]\n"));
    }

    #[test]
    fn damaged_scripts_are_refused() {
        assert_eq!(Cst::parse(b"CatSystem"), Err(CstError::NotCst));
        let bytes = script().to_bytes();
        assert!(Cst::parse(&bytes[..12]).is_err());
        assert!(Cst::parse(&bytes[..bytes.len() - 1]).is_err());
        let good = script().to_unpacked();
        for len in 0..good.len() {
            assert!(Cst::parse_unpacked(&good[..len]).is_err());
        }
        // Size, blocks, table, strings, and the offset of the second line.
        for at in [0, 4, 8, 12, 36] {
            let mut bad = good.clone();
            bad[at] ^= 1;
            assert!(Cst::parse_unpacked(&bad).is_err(), "{at}");
        }
        let mut longer = good;
        longer.push(0);
        longer[0] += 1;
        assert!(Cst::parse_unpacked(&longer).is_err());
    }
}
