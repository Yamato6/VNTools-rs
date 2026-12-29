//! `.dbs` tables: a `u32` with the text's encoding (0 is Shift-JIS, any other
//! UTF-16) and an LZ block under a 4-byte key. What it unpacks to is under two
//! more keys, in a fixed order, and holds rows and columns of numbers and
//! text.

use encoding_rs::SHIFT_JIS;
use thiserror::Error;

use crate::crypto::xor;
use crate::lz::{self, LzError, Variant};
use crate::{u32_at, utf16_units};

const PACKED_KEY: [u8; 4] = [0x2D, 0x62, 0xF4, 0x89];
const KEYS: [[u8; 4]; 2] = [[0x0E, 0xC7, 0x90, 0x71], [0x35, 0xF1, 0x9B, 0x49]];
/// Which of [`KEYS`] each group of four bytes is under.
const KEY_ORDER: [u8; 80] = [
    0, 1, 1, 0, 0, 0, 1, 1, 0, 0, 0, 1, 1, 0, 0, 0, //
    1, 1, 0, 0, 1, 1, 1, 0, 0, 1, 1, 1, 0, 0, 1, 1, //
    0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, //
    1, 1, 0, 1, 1, 1, 1, 0, 1, 1, 1, 1, 0, 1, 1, 1, //
    1, 1, 1, 0, 0, 1, 1, 1, 0, 0, 1, 1, 1, 0, 0, 1, //
];

/// `S`; the other kind is `V`, a number.
const TEXT: u32 = 0x53;
/// Far more than any table; damaged ones that repeat a long text stop here.
const MAX_TEXT: usize = 1 << 28;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum DbsError {
    #[error("the table is cut short")]
    CutShort,
    #[error("the table's texts are too long")]
    TooLarge,
    #[error(transparent)]
    Lz(#[from] LzError),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Column {
    /// The number the scripts call it by.
    pub number: u32,
    pub is_text: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Number(i32),
    Text(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dbs {
    pub columns: Vec<Column>,
    /// The number the scripts call each row by, and a value for each column.
    pub rows: Vec<(i32, Vec<Value>)>,
}

impl Dbs {
    pub fn parse(file: &[u8]) -> Result<Self, DbsError> {
        let is_utf16 = u32_at(file, 0).ok_or(DbsError::CutShort)? != 0;
        let mut packed = file[4..].to_vec();
        xor(&mut packed, &PACKED_KEY);
        let mut table = lz::unpack(&packed, Variant::BYTES)?;
        scramble(&mut table);

        let read = |start: usize, i: usize| {
            let at = i.checked_mul(4).and_then(|n| n.checked_add(start));
            at.and_then(|at| u32_at(&table, at))
                .ok_or(DbsError::CutShort)
        };
        let header = |i| read(0, i).map(|v| v as usize);
        // The first field is the table's size.
        let (row_count, column_count) = (header(1)?, header(2)?);
        let (numbers, formats, values, texts) = (header(3)?, header(4)?, header(5)?, header(6)?);

        let mut columns = Vec::new();
        for i in 0..column_count {
            columns.push(Column {
                number: read(formats, 2 * i)?,
                is_text: read(formats, 2 * i + 1)? == TEXT,
            });
        }
        let mut rows = Vec::new();
        let mut text_size = 0;
        for i in 0..row_count {
            let number = read(numbers, i)? as i32;
            let mut row = Vec::new();
            for (j, column) in columns.iter().enumerate() {
                let value = read(values, i * columns.len() + j)?;
                row.push(if column.is_text {
                    let start = texts.checked_add(value as usize);
                    let bytes = start.and_then(|start| table.get(start..));
                    let text = decode(bytes.ok_or(DbsError::CutShort)?, is_utf16);
                    text_size += text.len();
                    if text_size > MAX_TEXT {
                        return Err(DbsError::TooLarge);
                    }
                    Value::Text(text)
                } else {
                    Value::Number(value as i32)
                });
            }
            rows.push((number, row));
        }
        Ok(Self { columns, rows })
    }

    /// The table as CSV, only to read. The first line has the columns'
    /// numbers and kinds; the first field of the others, the row's number.
    pub fn to_csv(&self) -> String {
        let mut out = String::from("#row");
        for column in &self.columns {
            let kind = if column.is_text { "text" } else { "int" };
            out += &format!(",{}:{kind}", column.number);
        }
        out.push('\n');
        for (number, values) in &self.rows {
            out += &number.to_string();
            for value in values {
                out.push(',');
                match value {
                    Value::Number(n) => out += &n.to_string(),
                    Value::Text(text) if text.contains([',', '"', '\r', '\n']) => {
                        out += &format!("\"{}\"", text.replace('"', "\"\""));
                    }
                    Value::Text(text) => out += text,
                }
            }
            out.push('\n');
        }
        out
    }
}

/// Puts on or takes off the two keys of the table.
fn scramble(table: &mut [u8]) {
    for (group, key) in table.chunks_mut(4).zip(KEY_ORDER.iter().cycle()) {
        xor(group, &KEYS[usize::from(*key)]);
    }
}

/// The text up to its 0, or to the end of the table.
fn decode(bytes: &[u8], is_utf16: bool) -> String {
    if is_utf16 {
        char::decode_utf16(utf16_units(bytes).take_while(|&unit| unit != 0))
            .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect()
    } else {
        let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        SHIFT_JIS
            .decode_without_bom_handling(&bytes[..end])
            .0
            .into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(encoding: u32, header: [u32; 7], rest: &[u8]) -> Vec<u8> {
        let mut table: Vec<u8> = header.iter().flat_map(|v| v.to_le_bytes()).collect();
        table.extend(rest);
        scramble(&mut table);
        let mut packed = lz::store(&table).unwrap();
        xor(&mut packed, &PACKED_KEY);
        [&encoding.to_le_bytes()[..], &packed].concat()
    }

    /// Two rows (10, 20) of a number and a text, "あ" and "a,\"b\"".
    fn sample(encoding: u32, first: &[u8], second: &[u8]) -> Vec<u8> {
        let mut rest = Vec::new();
        for v in [
            10,
            20,
            0,
            0x56,
            3,
            TEXT,
            -5i32 as u32,
            0,
            7,
            first.len() as u32,
        ] {
            rest.extend(v.to_le_bytes());
        }
        rest.extend(first);
        rest.extend(second);
        file(encoding, [0, 2, 2, 28, 36, 52, 68], &rest)
    }

    #[test]
    fn reads_both_encodings() {
        let utf16 = |text: &str| -> Vec<u8> {
            (text.encode_utf16().chain([0]))
                .flat_map(u16::to_le_bytes)
                .collect()
        };
        let files = [
            sample(0, b"\x82\xA0\0", b"a,\"b\"\0"),
            sample(1, &utf16("あ"), &utf16("a,\"b\"")),
        ];
        for file in files {
            let table = Dbs::parse(&file).unwrap();
            assert_eq!(table.rows[1].0, 20);
            assert_eq!(table.rows[1].1[0], Value::Number(7));
            assert_eq!(
                table.to_csv(),
                "#row,0:int,3:text\n10,-5,あ\n20,7,\"a,\"\"b\"\"\"\n"
            );
        }
    }

    #[test]
    fn damaged_tables_are_errors() {
        assert_eq!(Dbs::parse(&[0; 3]), Err(DbsError::CutShort));
        for header in [
            [0, u32::MAX, 0, 28, 28, 28, 28],
            [0, 1, u32::MAX, 28, 28, 28, 28],
            [0, 1, 0, u32::MAX, 28, 28, 28],
        ] {
            assert_eq!(Dbs::parse(&file(0, header, &[])), Err(DbsError::CutShort));
        }
    }
}
