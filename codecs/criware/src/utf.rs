//! `@UTF` tables: the typed, column-based tables of every CRIWARE container
//! (the `.cpk` header, TOC and ITOC are all one).
//!
//! Layout, big-endian, offsets relative to the byte after the table size:
//!
//! ```text
//! "@UTF", u32 size
//! u32 rows offset, u32 strings offset, u32 data offset, u32 name (string offset)
//! u16 columns, u16 row length, u32 rows
//! per column: u8 flags, u32 name (string offset), then the value if constant
//! rows, strings (null-terminated), blobs
//! ```
//!
//! The high nibble of the flags says where a column's value lives (`0x10`
//! zero, `0x30` constant, `0x50` in every row), the low nibble its type.

use std::collections::HashMap;

use thiserror::Error;

pub const STORAGE_MASK: u8 = 0xF0;
pub const STORAGE_ZERO: u8 = 0x10;
pub const STORAGE_CONSTANT: u8 = 0x30;
pub const STORAGE_PER_ROW: u8 = 0x50;
pub const TYPE_MASK: u8 = 0x0F;
pub const TYPE_STRING: u8 = 0x0A;
pub const TYPE_BLOB: u8 = 0x0B;
pub const TYPE_FLOAT: u8 = 0x08;

const MAGIC: &[u8; 4] = b"@UTF";
const HEADER_SIZE: usize = 32;
/// Offsets in the header count from here (after `@UTF` and the size).
const BASE: usize = 8;
/// Most values a table whose rows store nothing may hold (rows × columns).
const MAX_EMPTY_CELLS: usize = 1 << 20;

#[derive(Debug, Error)]
pub enum UtfError {
    #[error("not a @UTF table")]
    NotUtf,
    #[error("the @UTF table is truncated")]
    Truncated,
    #[error("a @UTF string has no terminating null")]
    UnterminatedString,
    #[error("unknown @UTF column type {0:#x}")]
    UnknownType(u8),
    #[error("@UTF table claims {0} rows, more than its size allows")]
    TooManyRows(u32),
    #[error("value of column {column:?} does not fit its type {kind:#x}")]
    BadValue { column: String, kind: u8 },
    #[error("the @UTF table is larger than 4 GiB")]
    TooLarge,
}

/// One value of a table. Integers keep the column's own width when written;
/// floats are kept as their bits, so they write back unchanged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Int(u64),
    Float(u32),
    /// Raw bytes of a string (CRIWARE writes UTF-8 or Shift-JIS).
    Str(Vec<u8>),
    Blob(Vec<u8>),
    /// A column of unknown storage: no value.
    None,
}

impl Value {
    pub fn as_u64(&self) -> Option<u64> {
        match self {
            Value::Int(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_bytes(&self) -> Option<&[u8]> {
        match self {
            Value::Str(v) | Value::Blob(v) => Some(v),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Column {
    pub name: Vec<u8>,
    pub flags: u8,
    /// The value of a constant column.
    pub constant: Option<Value>,
}

impl Column {
    pub fn storage(&self) -> u8 {
        self.flags & STORAGE_MASK
    }

    pub fn kind(&self) -> u8 {
        self.flags & TYPE_MASK
    }
}

/// A parsed table. Every row has one value per column, as the reader sees
/// it: per-row values, the constant of constant columns, `Int(0)` for zero
/// columns and `None` for unknown storage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    pub name: Vec<u8>,
    pub columns: Vec<Column>,
    pub rows: Vec<Vec<Value>>,
}

/// The XOR stream that hides encrypted tables (`m = 0x655F`, times `0x4115`
/// after each byte). Applying it twice gives the input back.
pub fn decrypt(data: &[u8]) -> Vec<u8> {
    let mut m: u32 = 0x655F;
    data.iter()
        .map(|&b| {
            let out = b ^ (m as u8);
            m = m.wrapping_mul(0x4115);
            out
        })
        .collect()
}

fn type_size(kind: u8) -> Option<usize> {
    Some(match kind {
        0 | 1 => 1,
        2 | 3 => 2,
        4 | 5 | TYPE_FLOAT | TYPE_STRING => 4,
        6 | 7 | TYPE_BLOB => 8,
        _ => return None,
    })
}

struct Reader<'a> {
    buf: &'a [u8],
    strings: usize,
    data: usize,
}

impl Reader<'_> {
    fn bytes(&self, pos: usize, len: usize) -> Result<&[u8], UtfError> {
        self.buf
            .get(pos..pos.checked_add(len).ok_or(UtfError::Truncated)?)
            .ok_or(UtfError::Truncated)
    }

    fn uint(&self, pos: usize, len: usize) -> Result<u64, UtfError> {
        Ok(self
            .bytes(pos, len)?
            .iter()
            .fold(0, |v, &b| (v << 8) | u64::from(b)))
    }

    fn string(&self, offset: u64) -> Result<Vec<u8>, UtfError> {
        let start = usize::try_from(offset)
            .ok()
            .and_then(|o| self.strings.checked_add(o))
            .ok_or(UtfError::Truncated)?;
        let rest = self.buf.get(start..).ok_or(UtfError::Truncated)?;
        let end = rest
            .iter()
            .position(|&b| b == 0)
            .ok_or(UtfError::UnterminatedString)?;
        Ok(rest[..end].to_vec())
    }

    /// Reads a value of type `kind` at `pos`; returns it and the next position.
    fn value(&self, kind: u8, pos: usize) -> Result<(Value, usize), UtfError> {
        let size = type_size(kind).ok_or(UtfError::UnknownType(kind))?;
        let value = match kind {
            TYPE_FLOAT => Value::Float(self.uint(pos, 4)? as u32),
            TYPE_STRING => Value::Str(self.string(self.uint(pos, 4)?)?),
            TYPE_BLOB => {
                let offset = self.uint(pos, 4)? as usize;
                let len = self.uint(pos + 4, 4)? as usize;
                let start = self.data.checked_add(offset).ok_or(UtfError::Truncated)?;
                Value::Blob(self.bytes(start, len)?.to_vec())
            }
            _ => Value::Int(self.uint(pos, size)?),
        };
        Ok((value, pos + size))
    }
}

impl Table {
    /// Parses a table, decrypting it first if it does not start with `@UTF`.
    pub fn parse(buf: &[u8]) -> Result<Table, UtfError> {
        if buf.starts_with(MAGIC) {
            Self::parse_plain(buf)
        } else {
            let plain = decrypt(buf);
            if !plain.starts_with(MAGIC) {
                return Err(UtfError::NotUtf);
            }
            Self::parse_plain(&plain)
        }
    }

    fn parse_plain(buf: &[u8]) -> Result<Table, UtfError> {
        if buf.len() < HEADER_SIZE {
            return Err(UtfError::Truncated);
        }
        let head = Reader {
            buf,
            strings: 0,
            data: 0,
        };
        let rows_at = head.uint(8, 4)? as usize + BASE;
        let strings = head.uint(12, 4)? as usize + BASE;
        let data = head.uint(16, 4)? as usize + BASE;
        let name_at = head.uint(20, 4)?;
        let column_count = head.uint(24, 2)? as usize;
        let row_len = head.uint(26, 2)? as usize;
        let row_count = head.uint(28, 4)? as u32;
        let r = Reader { buf, strings, data };
        let name = r.string(name_at)?;

        let mut pos = HEADER_SIZE;
        let mut columns = Vec::with_capacity(column_count.min(buf.len()));
        for _ in 0..column_count {
            let mut flags = r.uint(pos, 1)? as u8;
            pos += 1;
            if flags == 0 {
                // Padding some tables have before a column.
                pos += 3;
                flags = r.uint(pos, 1)? as u8;
                pos += 1;
            }
            let column_name = r.string(r.uint(pos, 4)?)?;
            pos += 4;
            let constant = if flags & STORAGE_MASK == STORAGE_CONSTANT {
                let (value, next) = r.value(flags & TYPE_MASK, pos)?;
                pos = next;
                Some(value)
            } else {
                None
            };
            columns.push(Column {
                name: column_name,
                flags,
                constant,
            });
        }

        // Rows with per-row values stop at the end of the buffer. Rows of a
        // table without them take no bytes, so the count alone could ask for
        // any amount of memory: those are capped at MAX_EMPTY_CELLS values.
        let stored = columns.iter().any(|c| c.storage() == STORAGE_PER_ROW);
        let too_many = if stored {
            // A row length of 0 would read every row from the same place.
            (row_count as usize).saturating_mul(row_len.max(1)) > buf.len()
        } else {
            (row_count as usize).saturating_mul(columns.len().max(1)) > MAX_EMPTY_CELLS
        };
        if too_many {
            return Err(UtfError::TooManyRows(row_count));
        }
        let mut rows = Vec::with_capacity((row_count as usize).min(buf.len()));
        for index in 0..row_count as usize {
            let mut p = index
                .checked_mul(row_len)
                .and_then(|o| o.checked_add(rows_at))
                .ok_or(UtfError::Truncated)?;
            let mut row = Vec::with_capacity(columns.len());
            for column in &columns {
                row.push(match column.storage() {
                    STORAGE_PER_ROW => {
                        let (value, next) = r.value(column.kind(), p)?;
                        p = next;
                        value
                    }
                    STORAGE_CONSTANT => column.constant.clone().unwrap_or(Value::None),
                    STORAGE_ZERO => Value::Int(0),
                    _ => Value::None,
                });
            }
            rows.push(row);
        }
        Ok(Table {
            name,
            columns,
            rows,
        })
    }

    /// The index of the column called `name`.
    pub fn column(&self, name: &str) -> Option<usize> {
        self.columns.iter().position(|c| c.name == name.as_bytes())
    }

    /// The value of column `name` in row `row`.
    pub fn get(&self, row: usize, name: &str) -> Option<&Value> {
        self.rows.get(row)?.get(self.column(name)?)
    }

    /// Integer value of column `name` in row `row`.
    pub fn get_u64(&self, row: usize, name: &str) -> Option<u64> {
        self.get(row, name)?.as_u64()
    }

    /// Sets column `name` of row `row`, if the table has that column.
    pub fn set(&mut self, row: usize, name: &str, value: Value) {
        if let (Some(column), Some(values)) = (self.column(name), self.rows.get_mut(row)) {
            values[column] = value;
        }
    }

    /// Writes the table back in CRIWARE's order: strings `<NULL>`, the table
    /// name, column names and values; then the blobs; each part aligned to 8
    /// bytes. An unchanged table gives the bytes it was parsed from.
    ///
    /// A zero or constant column whose rows hold another value is written
    /// per row instead, so no value is lost.
    pub fn to_bytes(&self) -> Result<Vec<u8>, UtfError> {
        let columns: Vec<Column> = self
            .columns
            .iter()
            .enumerate()
            .map(|(i, column)| {
                let expected = match column.storage() {
                    STORAGE_ZERO => Some(Value::Int(0)),
                    STORAGE_CONSTANT => column.constant.clone(),
                    _ => return column.clone(),
                };
                if self
                    .rows
                    .iter()
                    .all(|row| Some(&row[i]) == expected.as_ref())
                {
                    column.clone()
                } else {
                    Column {
                        name: column.name.clone(),
                        flags: STORAGE_PER_ROW | column.kind(),
                        constant: None,
                    }
                }
            })
            .collect();

        let mut w = Writer::default();
        w.strings.extend_from_slice(b"<NULL>\0");
        w.offsets.insert(b"<NULL>".to_vec(), 0);
        let name_at = w.string(&self.name);
        let mut column_defs = Vec::new();
        for column in &columns {
            if column.flags == 0 {
                // A lone 0 reads as padding: write the padding too, so the
                // column reads back.
                column_defs.extend_from_slice(&[0; 4]);
            }
            column_defs.push(column.flags);
            let at = w.string(&column.name);
            column_defs.extend_from_slice(&at.to_be_bytes());
            if column.storage() == STORAGE_CONSTANT {
                let value = column.constant.as_ref().unwrap_or(&Value::None);
                w.value(&mut column_defs, column, value)?;
            }
        }
        let mut row_data = Vec::new();
        for row in &self.rows {
            for (column, value) in columns.iter().zip(row) {
                if column.storage() == STORAGE_PER_ROW {
                    w.value(&mut row_data, column, value)?;
                }
            }
        }
        let row_len: usize = columns
            .iter()
            .filter(|c| c.storage() == STORAGE_PER_ROW)
            .map(|c| type_size(c.kind()).unwrap_or(0))
            .sum();

        let rows_at = HEADER_SIZE + column_defs.len();
        let strings_at = rows_at + row_data.len();
        let mut strings = w.strings;
        strings.resize(strings.len() + pad8(strings_at + strings.len()), 0);
        let data_at = strings_at + strings.len();
        let mut body = column_defs;
        body.extend_from_slice(&row_data);
        body.extend_from_slice(&strings);
        body.extend_from_slice(&w.blobs);
        body.resize(body.len() + pad8(HEADER_SIZE + body.len()), 0);

        let u32_of = |v: usize| u32::try_from(v).map_err(|_| UtfError::TooLarge);
        let mut out = Vec::with_capacity(HEADER_SIZE + body.len());
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&u32_of(24 + body.len())?.to_be_bytes());
        out.extend_from_slice(&u32_of(rows_at - BASE)?.to_be_bytes());
        out.extend_from_slice(&u32_of(strings_at - BASE)?.to_be_bytes());
        out.extend_from_slice(&u32_of(data_at - BASE)?.to_be_bytes());
        out.extend_from_slice(&name_at.to_be_bytes());
        let u16_of = |v: usize| u16::try_from(v).map_err(|_| UtfError::TooLarge);
        out.extend_from_slice(&u16_of(columns.len())?.to_be_bytes());
        out.extend_from_slice(&u16_of(row_len)?.to_be_bytes());
        out.extend_from_slice(&u32_of(self.rows.len())?.to_be_bytes());
        out.extend_from_slice(&body);
        Ok(out)
    }
}

fn pad8(len: usize) -> usize {
    (8 - len % 8) % 8
}

#[derive(Default)]
struct Writer {
    strings: Vec<u8>,
    /// Strings already written and their offsets.
    offsets: HashMap<Vec<u8>, u32>,
    blobs: Vec<u8>,
}

impl Writer {
    fn string(&mut self, s: &[u8]) -> u32 {
        if let Some(at) = self.offsets.get(s) {
            return *at;
        }
        let at = self.strings.len() as u32;
        self.offsets.insert(s.to_vec(), at);
        self.strings.extend_from_slice(s);
        self.strings.push(0);
        at
    }

    fn value(&mut self, out: &mut Vec<u8>, column: &Column, value: &Value) -> Result<(), UtfError> {
        let kind = column.kind();
        let bad = || UtfError::BadValue {
            column: String::from_utf8_lossy(&column.name).into_owned(),
            kind,
        };
        match (kind, value) {
            (TYPE_FLOAT, Value::Float(bits)) => out.extend_from_slice(&bits.to_be_bytes()),
            (TYPE_STRING, Value::Str(s)) => {
                let at = self.string(s);
                out.extend_from_slice(&at.to_be_bytes());
            }
            (TYPE_BLOB, Value::Blob(b)) => {
                let at = u32::try_from(self.blobs.len()).map_err(|_| UtfError::TooLarge)?;
                let len = u32::try_from(b.len()).map_err(|_| UtfError::TooLarge)?;
                self.blobs.extend_from_slice(b);
                out.extend_from_slice(&at.to_be_bytes());
                out.extend_from_slice(&len.to_be_bytes());
            }
            (0..=7, Value::Int(v)) => {
                let size = type_size(kind).unwrap_or(8);
                if size < 8 && *v >> (size * 8) != 0 {
                    return Err(bad());
                }
                out.extend_from_slice(&v.to_be_bytes()[8 - size..]);
            }
            _ => return Err(bad()),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Table {
        let column = |name: &str, flags, constant| Column {
            name: name.as_bytes().to_vec(),
            flags,
            constant,
        };
        Table {
            name: b"Sample".to_vec(),
            columns: vec![
                column("ID", STORAGE_PER_ROW | 2, None),
                column("Size", STORAGE_PER_ROW | 4, None),
                column("Big", STORAGE_PER_ROW | 6, None),
                column("Name", STORAGE_PER_ROW | TYPE_STRING, None),
                column("Data", STORAGE_PER_ROW | TYPE_BLOB, None),
                column(
                    "Ratio",
                    STORAGE_CONSTANT | TYPE_FLOAT,
                    Some(Value::Float(0x3F80_0000)),
                ),
                column(
                    "Tool",
                    STORAGE_CONSTANT | TYPE_STRING,
                    Some(Value::Str(b"T".to_vec())),
                ),
                column("Unused", STORAGE_ZERO | 4, None),
            ],
            rows: vec![
                vec![
                    Value::Int(1),
                    Value::Int(0x1234_5678),
                    Value::Int(u64::MAX),
                    Value::Str(b"one".to_vec()),
                    Value::Blob(vec![1, 2, 3]),
                    Value::Float(0x3F80_0000),
                    Value::Str(b"T".to_vec()),
                    Value::Int(0),
                ],
                vec![
                    Value::Int(2),
                    Value::Int(7),
                    Value::Int(0),
                    Value::Str(b"one".to_vec()),
                    Value::Blob(vec![]),
                    Value::Float(0x3F80_0000),
                    Value::Str(b"T".to_vec()),
                    Value::Int(0),
                ],
            ],
        }
    }

    #[test]
    fn written_table_reads_back_and_writes_the_same_bytes() {
        let table = sample();
        let bytes = table.to_bytes().unwrap();
        assert_eq!(bytes.len() % 8, 0);
        let parsed = Table::parse(&bytes).unwrap();
        assert_eq!(parsed, table);
        assert_eq!(parsed.to_bytes().unwrap(), bytes);
        assert_eq!(parsed.get_u64(1, "Size"), Some(7));
        assert_eq!(
            parsed.get(0, "Name").and_then(Value::as_bytes),
            Some(&b"one"[..])
        );
    }

    #[test]
    fn encrypted_tables_are_decrypted() {
        let bytes = sample().to_bytes().unwrap();
        assert_eq!(decrypt(&decrypt(&bytes)), bytes);
        assert_eq!(Table::parse(&decrypt(&bytes)).unwrap(), sample());
    }

    #[test]
    fn changed_zero_or_constant_columns_become_per_row() {
        let mut table = sample();
        table.set(1, "Unused", Value::Int(9));
        table.set(0, "Tool", Value::Str(b"U".to_vec()));
        let parsed = Table::parse(&table.to_bytes().unwrap()).unwrap();
        assert_eq!(parsed.get_u64(1, "Unused"), Some(9));
        assert_eq!(parsed.get_u64(0, "Unused"), Some(0));
        assert_eq!(parsed.get(0, "Tool"), Some(&Value::Str(b"U".to_vec())));
        assert_eq!(parsed.get(1, "Tool"), Some(&Value::Str(b"T".to_vec())));
    }

    #[test]
    fn rows_that_store_nothing_need_no_bytes() {
        let table = Table {
            name: b"Empty".to_vec(),
            columns: vec![Column {
                name: b"Zero".to_vec(),
                flags: STORAGE_ZERO | 4,
                constant: None,
            }],
            rows: vec![vec![Value::Int(0)]; 500],
        };
        let bytes = table.to_bytes().unwrap();
        assert!(bytes.len() < 500);
        assert_eq!(Table::parse(&bytes).unwrap(), table);
    }

    #[test]
    fn columns_with_zero_flags_keep_their_padding() {
        let mut table = sample();
        table.columns.push(Column {
            name: b"Padded".to_vec(),
            flags: 0,
            constant: None,
        });
        for row in &mut table.rows {
            row.push(Value::None);
        }
        let bytes = table.to_bytes().unwrap();
        let parsed = Table::parse(&bytes).unwrap();
        assert_eq!(parsed, table);
        assert_eq!(parsed.to_bytes().unwrap(), bytes);
    }

    #[test]
    fn values_that_do_not_fit_are_refused() {
        let mut table = sample();
        table.set(0, "ID", Value::Int(0x1_0000));
        assert!(matches!(table.to_bytes(), Err(UtfError::BadValue { .. })));
        let mut table = sample();
        table.set(0, "Size", Value::Str(b"x".to_vec()));
        assert!(matches!(table.to_bytes(), Err(UtfError::BadValue { .. })));
    }

    #[test]
    fn bad_tables_are_errors() {
        assert!(matches!(Table::parse(b"nothing"), Err(UtfError::NotUtf)));
        let bytes = sample().to_bytes().unwrap();
        for len in 0..bytes.len() {
            let _ = Table::parse(&bytes[..len]);
        }
        let mut huge = bytes.clone();
        huge[28..32].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(Table::parse(&huge).is_err());
    }
}
