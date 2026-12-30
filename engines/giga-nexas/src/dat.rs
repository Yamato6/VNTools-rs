//! `.dat` tables of `Config.pac`: typed columns, rows to the end of the file.

use crate::reader::{FormatError, Reader, decode_text};

const MAX_COLUMNS: u32 = 100_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    /// Code 1: Shift-JIS text up to a NUL.
    Text,
    /// Code 2: a signed 32-bit number.
    Number,
    /// Code 3: one byte. No table of マジこい！ has one.
    Byte,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cell {
    /// Shift-JIS, without the NUL.
    Text(Vec<u8>),
    Number(i32),
    Byte(u8),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    pub columns: Vec<Column>,
    /// Each row has one cell per column, of its type.
    pub rows: Vec<Vec<Cell>>,
}

impl Table {
    pub fn parse(data: &[u8]) -> Result<Self, FormatError> {
        let mut reader = Reader::new(data, 0);
        let count = reader.u32()?;
        if count == 0 || count >= MAX_COLUMNS {
            return Err(FormatError::BadMagic(".dat table"));
        }
        let mut columns = Vec::new();
        for _ in 0..count {
            columns.push(match reader.u32()? {
                1 => Column::Text,
                2 => Column::Number,
                3 => Column::Byte,
                code => {
                    return Err(FormatError::Invalid(format!("unknown column type {code}")));
                }
            });
        }
        let mut rows = Vec::new();
        while !reader.rest().is_empty() {
            let row = columns
                .iter()
                .map(|column| {
                    Ok(match column {
                        Column::Text => Cell::Text(reader.c_string()?.to_vec()),
                        Column::Number => Cell::Number(reader.i32()?),
                        Column::Byte => Cell::Byte(reader.bytes(1)?[0]),
                    })
                })
                .collect::<Result<_, FormatError>>()?;
            rows.push(row);
        }
        Ok(Self { columns, rows })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = (self.columns.len() as u32).to_le_bytes().to_vec();
        for column in &self.columns {
            let code: u32 = match column {
                Column::Text => 1,
                Column::Number => 2,
                Column::Byte => 3,
            };
            out.extend(code.to_le_bytes());
        }
        for cell in self.rows.iter().flatten() {
            match cell {
                Cell::Text(text) => {
                    out.extend(text);
                    out.push(0);
                }
                Cell::Number(n) => out.extend(n.to_le_bytes()),
                Cell::Byte(b) => out.push(*b),
            }
        }
        out
    }

    /// The table as CSV, with `col0:str`, `col1:int`… as its first line.
    pub fn to_csv(&self) -> String {
        let header: Vec<String> = self
            .columns
            .iter()
            .enumerate()
            .map(|(i, column)| match column {
                Column::Text => format!("col{i}:str"),
                Column::Number => format!("col{i}:int"),
                Column::Byte => format!("col{i}:byte"),
            })
            .collect();
        let mut out = header.join(",") + "\n";
        for row in &self.rows {
            let cells: Vec<String> = row
                .iter()
                .map(|cell| match cell {
                    Cell::Text(text) => quote(decode_text(text), row.len() == 1),
                    Cell::Number(n) => n.to_string(),
                    Cell::Byte(b) => b.to_string(),
                })
                .collect();
            out += &cells.join(",");
            out.push('\n');
        }
        out
    }
}

/// Quotes a field that needs it; an empty one does when it is `alone`, or
/// its line would be blank.
fn quote(field: String, alone: bool) -> String {
    if field.contains([',', '"', '\n', '\r']) || (alone && field.is_empty()) {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_round_trips_and_gives_csv() {
        let mut data = Vec::new();
        for n in [2u32, 1, 2] {
            data.extend(n.to_le_bytes());
        }
        data.extend(b"\x82\xa0,\"\0");
        data.extend((-5i32).to_le_bytes());
        data.extend(b"\0");
        data.extend(7i32.to_le_bytes());
        let table = Table::parse(&data).unwrap();
        assert_eq!(table.to_bytes(), data);
        assert_eq!(table.to_csv(), "col0:str,col1:int\n\"あ,\"\"\",-5\n,7\n");
        assert!(Table::parse(&data[..data.len() - 1]).is_err());
    }

    #[test]
    fn bytes_take_one_byte() {
        let data = [2, 0, 0, 0, 3, 0, 0, 0, 2, 0, 0, 0, 200, 9, 0, 0, 0];
        let table = Table::parse(&data).unwrap();
        assert_eq!(table.rows, vec![vec![Cell::Byte(200), Cell::Number(9)]]);
        assert_eq!(table.to_bytes(), data);
        assert_eq!(table.to_csv(), "col0:byte,col1:int\n200,9\n");
    }

    #[test]
    fn other_files_are_refused() {
        assert!(Table::parse(&[]).is_err());
        assert!(Table::parse(&[0; 8]).is_err());
        assert!(Table::parse(&[1, 0, 0, 0, 4, 0, 0, 0]).is_err());
        assert!(Table::parse(&[255; 8]).is_err());
    }
}
