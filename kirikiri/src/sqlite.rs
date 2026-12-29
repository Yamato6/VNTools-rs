//! SQLite databases, read whole and written anew.
//!
//! The games keep their text in small databases of plain tables. This reads
//! every row of them, and writes a database with the same tables and other
//! rows, following the [file format](https://www.sqlite.org/fileformat.html).
//! There are no queries. Rows are written as they are given: a text such as
//! `007` stays a text even in a column that SQLite would store it in as a
//! number, and it reads it back as a text.
//!
//! The journals of a database (`-journal`, `-wal`) are not looked at.
//! Databases with virtual tables, tables `WITHOUT ROWID` or `CREATE INDEX`
//! indexes cannot be written.

use std::cmp::Ordering;

use thiserror::Error;

pub const MAGIC: &[u8; 16] = b"SQLite format 3\0";

const HEADER: usize = 100;
/// The page with this byte is never used.
const LOCK_BYTE: usize = 1 << 30;
const MAX_DEPTH: usize = 32;

const INDEX_INTERIOR: u8 = 2;
const TABLE_INTERIOR: u8 = 5;
const INDEX_LEAF: u8 = 10;
const TABLE_LEAF: u8 = 13;

#[derive(Debug, Error)]
pub enum SqliteError {
    #[error("not an SQLite database")]
    NotSqlite,
    #[error("damaged database: {0}")]
    Damaged(&'static str),
    #[error("cannot write this database: {0}")]
    Unsupported(String),
}

use SqliteError::Damaged;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Encoding {
    Utf8,
    Utf16Le,
    Utf16Be,
}

impl Encoding {
    fn encode(self, text: &str) -> Vec<u8> {
        match self {
            Self::Utf8 => text.as_bytes().to_vec(),
            Self::Utf16Le => text.encode_utf16().flat_map(u16::to_le_bytes).collect(),
            Self::Utf16Be => text.encode_utf16().flat_map(u16::to_be_bytes).collect(),
        }
    }

    fn decode(self, bytes: &[u8]) -> Result<String, SqliteError> {
        let unit: fn([u8; 2]) -> u16 = match self {
            Self::Utf8 => {
                return String::from_utf8(bytes.to_vec()).map_err(|_| Damaged("bad text"));
            }
            Self::Utf16Le => u16::from_le_bytes,
            Self::Utf16Be => u16::from_be_bytes,
        };
        if bytes.len() % 2 != 0 {
            return Err(Damaged("bad text"));
        }
        let units: Vec<u16> = (bytes.chunks_exact(2))
            .map(|b| unit([b[0], b[1]]))
            .collect();
        String::from_utf16(&units).map_err(|_| Damaged("bad text"))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Integer(i64),
    Real(f64),
    Text(String),
    Blob(Vec<u8>),
}

impl Value {
    pub fn as_integer(&self) -> Option<i64> {
        match self {
            Value::Integer(n) => Some(*n),
            _ => None,
        }
    }

    /// The text, or a number as text; `None` for the rest.
    pub fn to_text(&self) -> Option<String> {
        match self {
            Value::Text(text) => Some(text.clone()),
            Value::Integer(n) => Some(n.to_string()),
            Value::Real(n) => Some(n.to_string()),
            Value::Null | Value::Blob(_) => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub id: i64,
    /// One per column. The table may have more columns than an old row has
    /// values: see [`Table::get`].
    pub values: Vec<Value>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub name: String,
    pub columns: Vec<String>,
    /// By [`Row::id`], ascending.
    pub rows: Vec<Row>,
    /// The `INTEGER PRIMARY KEY` column, which is the row's id.
    id_column: Option<usize>,
    /// Columns of each index that comes with the table; or why they are not
    /// known.
    keys: Result<Vec<Vec<usize>>, String>,
}

impl Table {
    /// The place of a column, by its name in any case.
    pub fn column(&self, name: &str) -> Option<usize> {
        (self.columns.iter()).position(|column| column.eq_ignore_ascii_case(name))
    }

    pub fn get<'a>(&self, row: &'a Row, column: usize) -> &'a Value {
        row.values.get(column).unwrap_or(&Value::Null)
    }

    /// Changes a value of a row. The column of the row's id cannot change.
    pub fn set(&mut self, row: usize, column: usize, value: Value) {
        assert_ne!(Some(column), self.id_column, "the row's id");
        let values = &mut self.rows[row].values;
        if values.len() <= column {
            values.resize(column + 1, Value::Null);
        }
        values[column] = value;
    }

    /// Adds a row at the end, with an id after the last one. Its id column,
    /// if the table has one, gets that id.
    pub fn push(&mut self, mut values: Vec<Value>) {
        let id = self.rows.last().map_or(1, |row| row.id.saturating_add(1));
        if let Some(value) = self.id_column.and_then(|column| values.get_mut(column)) {
            *value = Value::Integer(id);
        }
        self.rows.push(Row { id, values });
    }
}

/// A line of the schema.
#[derive(Clone, Debug, PartialEq)]
struct Item {
    kind: String,
    name: String,
    table: String,
    sql: Value,
    /// Whether it has pages.
    has_root: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Database {
    header: [u8; HEADER],
    page_size: usize,
    encoding: Encoding,
    items: Vec<Item>,
    pub tables: Vec<Table>,
}

impl Database {
    /// A database as the games have them, with pages of 1024 bytes and texts
    /// in UTF-16, from the names of its tables and their `CREATE TABLE`.
    pub fn new(tables: &[(&str, &str)]) -> Result<Self, SqliteError> {
        let mut header = [0; HEADER];
        header[..16].copy_from_slice(MAGIC);
        header[16..18].copy_from_slice(&1024_u16.to_be_bytes());
        // Fixed values; the form of the schema; and the encoding.
        header[21..24].copy_from_slice(&[64, 32, 32]);
        header[47] = 1;
        header[59] = 2;
        let mut db = Self {
            header,
            page_size: 1024,
            encoding: Encoding::Utf16Le,
            items: Vec::new(),
            tables: Vec::new(),
        };
        for &(table, sql) in tables {
            let definition = Definition::parse(sql).ok_or(Damaged("bad table definition"))?;
            let mut add = |kind: &str, name: String, sql| {
                db.items.push(Item {
                    kind: kind.to_owned(),
                    name,
                    table: table.to_owned(),
                    sql,
                    has_root: true,
                });
            };
            add("table", table.to_owned(), Value::Text(sql.to_owned()));
            for number in 1..=definition.keys.as_ref().map_or(0, Vec::len) {
                let name = format!("sqlite_autoindex_{table}_{number}");
                add("index", name, Value::Null);
            }
            db.tables.push(Table {
                name: table.to_owned(),
                columns: definition.columns,
                rows: Vec::new(),
                id_column: definition.id_column,
                keys: definition.keys,
            });
        }
        Ok(db)
    }

    pub fn parse(data: &[u8]) -> Result<Self, SqliteError> {
        if !data.starts_with(MAGIC) {
            return Err(SqliteError::NotSqlite);
        }
        let header: [u8; HEADER] = (data.get(..HEADER))
            .and_then(|header| header.try_into().ok())
            .ok_or(Damaged("cut header"))?;
        let page_size = match u16::from_be_bytes([header[16], header[17]]) {
            1 => 65536,
            size => usize::from(size),
        };
        if !page_size.is_power_of_two() || page_size < 512 {
            return Err(Damaged("bad page size"));
        }
        let usable = page_size - usize::from(header[20]);
        if usable < 480 {
            return Err(Damaged("bad page size"));
        }
        let encoding = match u32::from_be_bytes([header[56], header[57], header[58], header[59]]) {
            // 0: a database with nothing in it.
            0 | 1 => Encoding::Utf8,
            2 => Encoding::Utf16Le,
            3 => Encoding::Utf16Be,
            _ => return Err(Damaged("unknown text encoding")),
        };
        let mut reader = Reader {
            data,
            page_size,
            usable,
            encoding,
            visited: vec![false; data.len() / page_size],
        };
        let (mut items, mut tables) = (Vec::new(), Vec::new());
        for row in reader.table(1)? {
            let mut values = row.values.into_iter();
            let mut next = || values.next().unwrap_or(Value::Null);
            let (kind, name, table, root, sql) = (next(), next(), next(), next(), next());
            let (Value::Text(kind), Value::Text(name), Value::Text(table)) = (kind, name, table)
            else {
                return Err(Damaged("bad schema"));
            };
            let root = root.as_integer().unwrap_or(0);
            if kind == "table" && root != 0 {
                let Value::Text(sql) = &sql else {
                    return Err(Damaged("bad schema"));
                };
                let definition = Definition::parse(sql).ok_or(Damaged("bad table definition"))?;
                let root = usize::try_from(root).map_err(|_| Damaged("bad schema"))?;
                let mut rows = reader.table(root)?;
                if let Some(column) = definition.id_column {
                    for row in &mut rows {
                        if let Some(value) = row.values.get_mut(column) {
                            *value = Value::Integer(row.id);
                        }
                    }
                }
                tables.push(Table {
                    name: name.clone(),
                    columns: definition.columns,
                    rows,
                    id_column: definition.id_column,
                    keys: definition.keys,
                });
            }
            items.push(Item {
                kind,
                name,
                table,
                sql,
                has_root: root != 0,
            });
        }
        Ok(Self {
            header,
            page_size,
            encoding,
            items,
            tables,
        })
    }

    /// A table by its name in any case.
    pub fn table(&self, name: &str) -> Option<&Table> {
        (self.tables.iter()).find(|table| table.name.eq_ignore_ascii_case(name))
    }

    pub fn table_mut(&mut self, name: &str) -> Option<&mut Table> {
        (self.tables.iter_mut()).find(|table| table.name.eq_ignore_ascii_case(name))
    }

    /// A database with the same tables, without rows.
    pub fn without_rows(&self) -> Self {
        let tables = self.tables.iter().map(|table| Table {
            name: table.name.clone(),
            columns: table.columns.clone(),
            rows: Vec::new(),
            id_column: table.id_column,
            keys: table.keys.clone(),
        });
        Self {
            header: self.header,
            page_size: self.page_size,
            encoding: self.encoding,
            items: self.items.clone(),
            tables: tables.collect(),
        }
    }

    /// The database as a file. Its pages are full and in order, so it is not
    /// the file it was read from, even without changes.
    pub fn to_bytes(&self) -> Result<Vec<u8>, SqliteError> {
        let unsupported = |what: String| Err(SqliteError::Unsupported(what));
        let mut writer = Writer {
            pages: vec![Vec::new()],
            size: self.page_size,
        };
        let mut schema = Vec::new();
        for (number, item) in self.items.iter().enumerate() {
            let mut root = 0;
            if item.has_root {
                let Some(table) = self.table(&item.table) else {
                    return unsupported(format!("{} has no table", item.name));
                };
                root = writer.allocate();
                match item.kind.as_str() {
                    "table" => {
                        let cells = self.table_cells(table, &mut writer)?;
                        writer.tree(root, cells)?;
                    }
                    "index" => {
                        let key = match (&item.sql, &table.keys) {
                            (Value::Null, Ok(keys)) => automatic_index(&item.name, &table.name)
                                .and_then(|number| keys.get(number)),
                            (Value::Null, Err(why)) => {
                                return unsupported(format!("table {}: {why}", table.name));
                            }
                            _ => None,
                        };
                        let Some(key) = key else {
                            return unsupported(format!("it has the index {}", item.name));
                        };
                        let cells = self.index_cells(table, key, &mut writer);
                        writer.tree(root, cells)?;
                    }
                    kind => return unsupported(format!("it has a {kind}")),
                }
            }
            let values = [
                Value::Text(item.kind.clone()),
                Value::Text(item.name.clone()),
                Value::Text(item.table.clone()),
                Value::Integer(root as i64),
                item.sql.clone(),
            ];
            let record = record(&values, self.encoding);
            schema.push((number as i64 + 1, record));
        }
        let cells = writer.row_cells(schema);
        writer.tree(1, cells)?;

        if writer.pages.len() * self.page_size > LOCK_BYTE {
            return unsupported("it is larger than 1 GB".to_owned());
        }
        let count = (writer.pages.len() as u32).to_be_bytes();
        let mut out = writer.pages.concat();
        let mut header = self.header;
        let change = u32::from_be_bytes([header[24], header[25], header[26], header[27]]);
        let change = change.wrapping_add(1).to_be_bytes();
        // No write-ahead log, and no reserved bytes in the pages.
        header[18..21].copy_from_slice(&[1, 1, 0]);
        header[24..28].copy_from_slice(&change);
        header[28..32].copy_from_slice(&count);
        // No free pages.
        header[32..40].fill(0);
        // No automatic vacuum.
        header[52..56].fill(0);
        header[64..68].fill(0);
        header[92..96].copy_from_slice(&change);
        out[..HEADER].copy_from_slice(&header);
        Ok(out)
    }

    fn table_cells(&self, table: &Table, writer: &mut Writer) -> Result<Cells, SqliteError> {
        if table.rows.windows(2).any(|rows| rows[0].id >= rows[1].id) {
            let why = format!("the rows of {} are not in order", table.name);
            return Err(SqliteError::Unsupported(why));
        }
        let mut cells = Cells::table();
        for row in &table.rows {
            let record = match table.id_column {
                Some(column) if column < row.values.len() => {
                    let mut values = row.values.clone();
                    values[column] = Value::Null;
                    record(&values, self.encoding)
                }
                _ => record(&row.values, self.encoding),
            };
            writer.add_row(&mut cells, row.id, &record);
        }
        Ok(cells)
    }

    fn index_cells(&self, table: &Table, key: &[usize], writer: &mut Writer) -> Cells {
        let mut entries: Vec<(Vec<Value>, i64)> = (table.rows.iter())
            .map(|row| {
                let values = key.iter().map(|&column| table.get(row, column).clone());
                (values.collect(), row.id)
            })
            .collect();
        entries.sort_by(|(a, id_a), (b, id_b)| {
            let orders = a.iter().zip(b).map(|(a, b)| compare(a, b, self.encoding));
            orders
                .fold(Ordering::Equal, Ordering::then)
                .then(id_a.cmp(id_b))
        });
        let mut cells = Cells::index();
        for (mut values, id) in entries {
            values.push(Value::Integer(id));
            let record = record(&values, self.encoding);
            let mut cell = varint(record.len() as u64);
            writer.add_payload(&mut cell, &record, false);
            cells.cells.push(cell);
        }
        cells
    }
}

/// The number, from 0, of an index that comes with the table.
fn automatic_index(name: &str, table: &str) -> Option<usize> {
    let number = name
        .strip_prefix("sqlite_autoindex_")?
        .strip_prefix(table)?
        .strip_prefix('_')?;
    number.parse::<usize>().ok()?.checked_sub(1)
}

/// The order of an index: NULL, numbers, texts by their bytes, blobs.
fn compare(a: &Value, b: &Value, encoding: Encoding) -> Ordering {
    let class = |value: &Value| match value {
        Value::Null => 0,
        Value::Integer(_) | Value::Real(_) => 1,
        Value::Text(_) => 2,
        Value::Blob(_) => 3,
    };
    match (a, b) {
        (Value::Integer(a), Value::Integer(b)) => a.cmp(b),
        (Value::Integer(a), Value::Real(b)) => (*a as f64).total_cmp(b),
        (Value::Real(a), Value::Integer(b)) => a.total_cmp(&(*b as f64)),
        (Value::Real(a), Value::Real(b)) => a.total_cmp(b),
        (Value::Text(a), Value::Text(b)) => encoding.encode(a).cmp(&encoding.encode(b)),
        (Value::Blob(a), Value::Blob(b)) => a.cmp(b),
        _ => class(a).cmp(&class(b)),
    }
}

fn varint(value: u64) -> Vec<u8> {
    if value >> 56 != 0 {
        // Nine bytes: the last one is whole.
        let mut out: Vec<u8> = (0..8)
            .map(|i| (value >> (57 - 7 * i)) as u8 | 0x80)
            .collect();
        out.push(value as u8);
        return out;
    }
    let mut out = vec![value as u8 & 0x7f];
    let mut rest = value >> 7;
    while rest != 0 {
        out.push(rest as u8 | 0x80);
        rest >>= 7;
    }
    out.reverse();
    out
}

fn read_varint(data: &[u8], at: &mut usize) -> Option<u64> {
    let mut value = 0;
    for i in 0..9 {
        let byte = *data.get(*at)?;
        *at += 1;
        if i == 8 {
            return Some(value << 8 | u64::from(byte));
        }
        value = value << 7 | u64::from(byte & 0x7f);
        if byte < 0x80 {
            break;
        }
    }
    Some(value)
}

fn record(values: &[Value], encoding: Encoding) -> Vec<u8> {
    let (mut types, mut body) = (Vec::new(), Vec::new());
    for value in values {
        let kind = match value {
            Value::Null => 0,
            Value::Integer(n) => {
                let sizes = [(1, 1), (2, 2), (3, 3), (4, 4), (5, 6)];
                let fits = |bytes: usize| n >> (bytes * 8 - 1) == 0 || n >> (bytes * 8 - 1) == -1;
                let (kind, size) = (sizes.into_iter())
                    .find(|&(_, bytes)| fits(bytes))
                    .unwrap_or((6, 8));
                body.extend(&n.to_be_bytes()[8 - size..]);
                kind
            }
            Value::Real(n) => {
                body.extend(n.to_be_bytes());
                7
            }
            Value::Text(text) => {
                let bytes = encoding.encode(text);
                body.extend(&bytes);
                bytes.len() as u64 * 2 + 13
            }
            Value::Blob(bytes) => {
                body.extend(bytes);
                bytes.len() as u64 * 2 + 12
            }
        };
        types.extend(varint(kind));
    }
    // The size of the header counts itself.
    let mut size = types.len() + 1;
    while varint(size as u64).len() + types.len() != size {
        size = varint(size as u64).len() + types.len();
    }
    let mut out = varint(size as u64);
    out.extend(types);
    out.extend(body);
    out
}

fn read_record(data: &[u8], encoding: Encoding) -> Result<Vec<Value>, SqliteError> {
    let cut = || Damaged("cut row");
    let mut at = 0;
    let header = read_varint(data, &mut at).ok_or_else(cut)?;
    let header = (usize::try_from(header).ok())
        .filter(|&size| size >= at && size <= data.len())
        .ok_or_else(cut)?;
    let mut body = &data[header..];
    let mut values = Vec::new();
    while at < header {
        let kind = read_varint(&data[..header], &mut at).ok_or_else(cut)?;
        let size = match kind {
            0 | 8 | 9 => 0,
            1..=4 => kind,
            5 => 6,
            6 | 7 => 8,
            10 | 11 => return Err(Damaged("unknown kind of value")),
            _ => (kind - 12) / 2,
        };
        let size = usize::try_from(size).map_err(|_| cut())?;
        let (bytes, rest) = body.split_at_checked(size).ok_or_else(cut)?;
        body = rest;
        values.push(match kind {
            0 => Value::Null,
            1..=6 => {
                let first = if bytes[0] >= 0x80 { -1 } else { 0 };
                let number = bytes.iter().fold(first, |n, &b| n << 8 | i64::from(b));
                Value::Integer(number)
            }
            7 => Value::Real(f64::from_be_bytes(bytes.try_into().expect("8 bytes"))),
            8 | 9 => Value::Integer(kind as i64 - 8),
            _ if kind % 2 == 0 => Value::Blob(bytes.to_vec()),
            _ => Value::Text(encoding.decode(bytes)?),
        });
    }
    Ok(values)
}

/// How much of a payload stays in the page, of pages with `usable` bytes.
fn local_size(size: usize, usable: usize, is_table: bool) -> usize {
    let max = if is_table {
        usable - 35
    } else {
        (usable - 12) * 64 / 255 - 23
    };
    if size <= max {
        return size;
    }
    let min = (usable - 12) * 32 / 255 - 23;
    let local = min + (size - min) % (usable - 4);
    if local <= max { local } else { min }
}

fn be16(data: &[u8], at: usize) -> usize {
    usize::from(u16::from_be_bytes([data[at], data[at + 1]]))
}

struct Reader<'a> {
    data: &'a [u8],
    page_size: usize,
    usable: usize,
    encoding: Encoding,
    visited: Vec<bool>,
}

impl<'a> Reader<'a> {
    /// A page by its number, from 1. Each is taken once.
    fn page(&mut self, number: usize) -> Result<&'a [u8], SqliteError> {
        let index = number.wrapping_sub(1);
        match self.visited.get_mut(index) {
            Some(visited) if !*visited => *visited = true,
            Some(_) => return Err(Damaged("a page is used twice")),
            None => return Err(Damaged("a page is missing")),
        }
        Ok(&self.data[index * self.page_size..][..self.usable])
    }

    fn table(&mut self, root: usize) -> Result<Vec<Row>, SqliteError> {
        let mut rows: Vec<Row> = Vec::new();
        self.tree(root, 0, &mut rows)?;
        if rows.windows(2).any(|rows| rows[0].id >= rows[1].id) {
            return Err(Damaged("rows out of order"));
        }
        Ok(rows)
    }

    fn tree(
        &mut self,
        number: usize,
        depth: usize,
        rows: &mut Vec<Row>,
    ) -> Result<(), SqliteError> {
        if depth > MAX_DEPTH {
            return Err(Damaged("too many levels of pages"));
        }
        let page = self.page(number)?;
        let start = if number == 1 { HEADER } else { 0 };
        let is_leaf = match page[start] {
            TABLE_LEAF => true,
            TABLE_INTERIOR => false,
            INDEX_LEAF | INDEX_INTERIOR => return Err(Damaged("a table without row ids")),
            _ => return Err(Damaged("unknown kind of page")),
        };
        let count = be16(page, start + 3);
        let first = start + if is_leaf { 8 } else { 12 };
        let cells = (page.get(first..first + count * 2)).ok_or(Damaged("cut page"))?;
        let mut taken = 0;
        for cell in cells.chunks_exact(2) {
            let mut at = be16(cell, 0);
            if !is_leaf {
                let child = page.get(at..at + 4).ok_or(Damaged("cut page"))?;
                self.tree(be32(child), depth + 1, rows)?;
                continue;
            }
            let cut = || Damaged("cut row");
            let size = read_varint(page, &mut at).ok_or_else(cut)?;
            let id = read_varint(page, &mut at).ok_or_else(cut)? as i64;
            let size = (usize::try_from(size).ok())
                .filter(|&size| size <= self.data.len())
                .ok_or_else(cut)?;
            let local = local_size(size, self.usable, true);
            // Cells do not share bytes.
            taken += local;
            if taken > self.usable {
                return Err(Damaged("rows on top of others"));
            }
            let mut payload = page.get(at..at + local).ok_or_else(cut)?.to_vec();
            if local < size {
                let next = page.get(at + local..at + local + 4).ok_or_else(cut)?;
                let mut next = be32(next);
                while payload.len() < size {
                    let page = self.page(next)?;
                    next = be32(page);
                    let part = (size - payload.len()).min(self.usable - 4);
                    payload.extend(&page[4..4 + part]);
                }
            }
            let values = read_record(&payload, self.encoding)?;
            rows.push(Row { id, values });
        }
        if !is_leaf {
            self.tree(be32(&page[start + 8..]), depth + 1, rows)?;
        }
        Ok(())
    }
}

fn be32(data: &[u8]) -> usize {
    u32::from_be_bytes([data[0], data[1], data[2], data[3]]) as usize
}

/// The cells of the leaves of a tree, in order.
struct Cells {
    cells: Vec<Vec<u8>>,
    /// For a table: the id of each, as the pages above have it. The cells of
    /// an index go up themselves.
    ids: Option<Vec<Vec<u8>>>,
}

impl Cells {
    fn table() -> Self {
        Self {
            cells: Vec::new(),
            ids: Some(Vec::new()),
        }
    }

    fn index() -> Self {
        Self {
            cells: Vec::new(),
            ids: None,
        }
    }
}

struct Writer {
    pages: Vec<Vec<u8>>,
    size: usize,
}

impl Writer {
    /// The number of a new page.
    fn allocate(&mut self) -> usize {
        self.pages.push(Vec::new());
        self.pages.len()
    }

    /// Adds a payload to its cell, with the rest in pages of their own.
    fn add_payload(&mut self, cell: &mut Vec<u8>, payload: &[u8], is_table: bool) {
        let (local, rest) = payload.split_at(local_size(payload.len(), self.size, is_table));
        cell.extend(local);
        let mut parts = rest.chunks(self.size - 4).peekable();
        if parts.peek().is_some() {
            cell.extend((self.pages.len() as u32 + 1).to_be_bytes());
        }
        while let Some(part) = parts.next() {
            let number = self.allocate();
            let next = if parts.peek().is_some() {
                number + 1
            } else {
                0
            };
            let mut page = (next as u32).to_be_bytes().to_vec();
            page.extend(part);
            page.resize(self.size, 0);
            self.pages[number - 1] = page;
        }
        // The least a cell takes.
        if cell.len() < 4 {
            cell.resize(4, 0);
        }
    }

    fn add_row(&mut self, cells: &mut Cells, id: i64, record: &[u8]) {
        let id = varint(id as u64);
        let mut cell = varint(record.len() as u64);
        cell.extend(&id);
        self.add_payload(&mut cell, record, true);
        cells.cells.push(cell);
        cells.ids.get_or_insert_default().push(id);
    }

    fn row_cells(&mut self, rows: Vec<(i64, Vec<u8>)>) -> Cells {
        let mut cells = Cells::table();
        for (id, record) in rows {
            self.add_row(&mut cells, id, &record);
        }
        cells
    }

    /// Writes a tree whose first page is `root`, already allocated.
    fn tree(&mut self, root: usize, cells: Cells) -> Result<(), SqliteError> {
        let Cells { cells, ids } = cells;
        let is_table = ids.is_some();
        let (leaf, interior) = if is_table {
            (TABLE_LEAF, TABLE_INTERIOR)
        } else {
            (INDEX_LEAF, INDEX_INTERIOR)
        };
        let root_space = self.size - if root == 1 { HEADER } else { 0 };
        let space = |cells: &[Vec<u8>]| cells.iter().map(|cell| cell.len() + 2).sum::<usize>();
        if 8 + space(&cells) <= root_space {
            self.write_page(root, leaf, &cells, None);
            return Ok(());
        }

        // The pages of a level, and what goes between each and the next.
        let (mut children, mut between) = (Vec::new(), Vec::new());
        let mut start = 0;
        while start < cells.len() {
            let mut end = start;
            let mut used = 8;
            while end < cells.len() && used + cells[end].len() + 2 <= self.size {
                used += cells[end].len() + 2;
                end += 1;
            }
            // In an index the next cell goes up, and others have to follow.
            if !is_table && end + 1 == cells.len() {
                end -= 1;
            }
            let number = self.allocate();
            self.write_page(number, leaf, &cells[start..end], None);
            children.push(number);
            start = end;
            if let Some(ids) = &ids {
                between.push(ids[end - 1].clone());
            } else if end < cells.len() {
                between.push(cells[end].clone());
                start += 1;
            }
        }
        between.truncate(children.len() - 1);

        loop {
            let cells: Vec<Vec<u8>> = (children.iter().zip(&between))
                .map(|(&child, between)| {
                    let mut cell = (child as u32).to_be_bytes().to_vec();
                    cell.extend(between);
                    cell
                })
                .collect();
            if 12 + space(&cells) <= root_space {
                let last = children.last().copied();
                self.write_page(root, interior, &cells, last);
                return Ok(());
            }
            let (mut above, mut above_between) = (Vec::new(), Vec::new());
            let mut start = 0;
            // The child at `end` is the last of its page, and what follows
            // it goes up.
            while start < children.len() {
                let mut end = start;
                let mut used = 12;
                while end < cells.len() && used + cells[end].len() + 2 <= self.size {
                    used += cells[end].len() + 2;
                    end += 1;
                }
                // Do not leave a page with a single child.
                if end + 2 == children.len() && end > start + 1 {
                    end -= 1;
                }
                let number = self.allocate();
                self.write_page(number, interior, &cells[start..end], Some(children[end]));
                above.push(number);
                if let Some(between) = between.get(end) {
                    above_between.push(between.clone());
                }
                start = end + 1;
            }
            (children, between) = (above, above_between);
        }
    }

    fn write_page(&mut self, number: usize, kind: u8, cells: &[Vec<u8>], last: Option<usize>) {
        let start = if number == 1 { HEADER } else { 0 };
        let mut page = vec![0; self.size];
        let mut table = start + if last.is_some() { 12 } else { 8 };
        let mut content = self.size;
        for cell in cells {
            content -= cell.len();
            page[content..][..cell.len()].copy_from_slice(cell);
            page[table..table + 2].copy_from_slice(&(content as u16).to_be_bytes());
            table += 2;
        }
        debug_assert!(table <= content);
        page[start] = kind;
        page[start + 3..start + 5].copy_from_slice(&(cells.len() as u16).to_be_bytes());
        // 65536 is written as 0.
        page[start + 5..start + 7].copy_from_slice(&(content as u16).to_be_bytes());
        if let Some(last) = last {
            page[start + 8..start + 12].copy_from_slice(&(last as u32).to_be_bytes());
        }
        self.pages[number - 1] = page;
    }
}

/// What a `CREATE TABLE` says of the table's columns and indexes.
struct Definition {
    columns: Vec<String>,
    id_column: Option<usize>,
    keys: Result<Vec<Vec<usize>>, String>,
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Word(String),
    /// A name or text in quotes.
    Quoted(String),
    Symbol(char),
}

impl Token {
    fn is(&self, word: &str) -> bool {
        matches!(self, Token::Word(w) if w.eq_ignore_ascii_case(word))
    }

    fn name(&self) -> Option<&str> {
        match self {
            Token::Word(name) | Token::Quoted(name) => Some(name),
            Token::Symbol(_) => None,
        }
    }
}

fn tokens(sql: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut chars = sql.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '-' if chars.peek() == Some(&'-') => {
                chars.by_ref().find(|&c| c == '\n');
            }
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut before = ' ';
                for c in chars.by_ref() {
                    if before == '*' && c == '/' {
                        break;
                    }
                    before = c;
                }
            }
            '"' | '\'' | '`' | '[' => {
                let end = if c == '[' { ']' } else { c };
                let mut name = String::new();
                while let Some(c) = chars.next() {
                    if c == end {
                        // Twice is the quote itself.
                        if end == ']' || chars.peek() != Some(&end) {
                            break;
                        }
                        chars.next();
                    }
                    name.push(c);
                }
                tokens.push(Token::Quoted(name));
            }
            c if c.is_alphanumeric() || c == '_' || c == '$' => {
                let mut word = c.to_string();
                while let Some(c) = chars.next_if(|&c| c.is_alphanumeric() || c == '_' || c == '$')
                {
                    word.push(c);
                }
                tokens.push(Token::Word(word));
            }
            c if c.is_whitespace() => {}
            c => tokens.push(Token::Symbol(c)),
        }
    }
    tokens
}

/// Splits at the commas that are not inside parentheses, up to the
/// parenthesis that closes.
fn split_list(tokens: &[Token]) -> Option<Vec<&[Token]>> {
    let mut parts = Vec::new();
    let (mut depth, mut start) = (0, 0);
    for (i, token) in tokens.iter().enumerate() {
        match token {
            Token::Symbol('(') => depth += 1,
            Token::Symbol(')') if depth > 0 => depth -= 1,
            Token::Symbol(')') => {
                parts.push(&tokens[start..i]);
                return Some(parts);
            }
            Token::Symbol(',') if depth == 0 => {
                parts.push(&tokens[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    None
}

impl Definition {
    fn parse(sql: &str) -> Option<Self> {
        let tokens = tokens(sql);
        let open = tokens.iter().position(|t| *t == Token::Symbol('('))?;
        let parts = split_list(&tokens[open + 1..])?;
        let mut columns = Vec::new();
        let mut integers = Vec::new();
        // The columns of each key, by name.
        let mut keys: Vec<(bool, Vec<String>)> = Vec::new();
        let mut plain = true;
        for part in parts {
            let first = part.first()?;
            let has = |word: &str| part.iter().any(|token| token.is(word));
            if ["CONSTRAINT", "PRIMARY", "UNIQUE", "CHECK", "FOREIGN"]
                .iter()
                .any(|word| first.is(word))
            {
                let key = (part.iter()).position(|t| t.is("PRIMARY") || t.is("UNIQUE"));
                let Some(key) = key else { continue };
                let open = key + (part[key..].iter()).position(|t| *t == Token::Symbol('('))?;
                let mut names = Vec::new();
                for item in split_list(&part[open + 1..])? {
                    names.push(item.first()?.name()?.to_owned());
                    plain &= item.len() == 1 || item.len() == 2 && item[1].is("ASC");
                }
                keys.push((part[key].is("PRIMARY"), names));
                continue;
            }
            let name = first.name()?.to_owned();
            integers.push(
                part.get(1).is_some_and(|t| t.is("INTEGER"))
                    && part.get(2).is_none_or(|t| {
                        ["CONSTRAINT", "PRIMARY", "NOT", "NULL", "UNIQUE", "CHECK"]
                            .iter()
                            .chain(&["DEFAULT", "COLLATE", "REFERENCES", "GENERATED", "AS"])
                            .any(|word| t.is(word))
                    }),
            );
            plain &= !has("COLLATE");
            for (word, is_primary) in [("PRIMARY", true), ("UNIQUE", false)] {
                if has(word) {
                    plain &= !has("DESC");
                    keys.push((is_primary, vec![name.clone()]));
                }
            }
            columns.push(name);
        }

        let place = |name: &String| {
            (columns.iter()).position(|column: &String| column.eq_ignore_ascii_case(name))
        };
        let mut id_column = None;
        let mut indexes: Vec<Vec<usize>> = Vec::new();
        for (is_primary, names) in &keys {
            let key: Vec<usize> = names.iter().map(place).collect::<Option<_>>()?;
            if *is_primary && plain && key.len() == 1 && integers[key[0]] {
                id_column = Some(key[0]);
            } else if !indexes.contains(&key) {
                indexes.push(key);
            }
        }
        let keys = if plain {
            Ok(indexes)
        } else {
            Err("its keys have an order of their own".to_owned())
        };
        Some(Self {
            columns,
            id_column,
            keys,
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A database with these tables, without rows.
    pub(crate) fn database(page_size: usize, encoding: u8, tables: &[(&str, &str)]) -> Database {
        let mut db = Database::new(tables).unwrap();
        db.header[16..18].copy_from_slice(&((page_size % 65535) as u16).to_be_bytes());
        db.header[59] = encoding;
        db.page_size = page_size;
        db.encoding =
            [Encoding::Utf8, Encoding::Utf16Le, Encoding::Utf16Be][usize::from(encoding) - 1];
        db
    }

    fn assert_same(written: &Database, read: &Database) {
        assert_eq!(written.items, read.items);
        assert!(written.tables == read.tables);
    }

    #[test]
    fn numbers_of_any_size() {
        for n in [
            0,
            1,
            127,
            128,
            16383,
            16384,
            u64::MAX >> 8,
            1 << 56,
            u64::MAX,
        ] {
            let bytes = varint(n);
            let mut at = 0;
            assert_eq!(read_varint(&bytes, &mut at), Some(n));
            assert_eq!(at, bytes.len());
        }
        assert_eq!(varint(0x81), [0x81, 0x01]);
        assert_eq!(varint(u64::MAX), [0xff; 9]);
        let numbers = [0, -1, 127, -128, 128, -129, 1 << 23, 1 << 31, 1 << 47];
        let mut values: Vec<Value> = (numbers.into_iter().chain([i64::MIN, i64::MAX]))
            .map(Value::Integer)
            .collect();
        values.push(Value::Real(-0.5));
        let record = record(&values, Encoding::Utf8);
        assert_eq!(read_record(&record, Encoding::Utf8).unwrap(), values);
    }

    #[test]
    fn rows_of_every_kind_and_size_come_back() {
        for (page_size, encoding) in [(512, 1), (1024, 2), (4096, 3), (65536, 2)] {
            let mut db = database(
                page_size,
                encoding,
                &[
                    ("one", "CREATE TABLE one (id INTEGER PRIMARY KEY, a STRING)"),
                    (
                        "two",
                        "CREATE TABLE two (a, b TEXT, c, PRIMARY KEY (a, b), UNIQUE (c))",
                    ),
                    ("empty", "CREATE TABLE empty (a)"),
                ],
            );
            for i in 0..3000_i64 {
                let one = db.table_mut("ONE").unwrap();
                one.push(vec![Value::Null, Value::Text("007".to_owned())]);
                let text = "あé".repeat((i % 97) as usize * usize::from(i % 7 == 0));
                let blob = vec![i as u8; if i % 500 == 0 { 9000 } else { 3 }];
                db.table_mut("two").unwrap().push(vec![
                    Value::Integer(i * 7919 % 3001),
                    Value::Text(text),
                    Value::Blob(blob),
                ]);
            }
            let bytes = db.to_bytes().unwrap();
            assert_eq!(bytes.len() % page_size, 0);
            let read = Database::parse(&bytes).unwrap();
            assert_same(&db, &read);
            assert_eq!(
                read.table("one").unwrap().rows[4].values[0].as_integer(),
                Some(5)
            );
            assert_same(&db.without_rows(), &read.without_rows());
        }
    }

    /// Every number of rows around the ones that fill a page.
    #[test]
    fn any_number_of_rows() {
        let sql = "CREATE TABLE t (a, PRIMARY KEY (a))";
        let mut db = database(512, 1, &[("t", sql)]);
        for i in 0..400 {
            db.table_mut("t")
                .unwrap()
                .push(vec![Value::Text(format!("{i:060}"))]);
            assert_same(&db, &Database::parse(&db.to_bytes().unwrap()).unwrap());
        }
    }

    /// The first page has room for less than the others.
    #[test]
    fn a_schema_that_does_not_fit_in_the_first_page() {
        for length in 300..480 {
            let sql = format!("CREATE TABLE t (a /*{}*/)", "x".repeat(length));
            let db = database(512, 1, &[("t", &sql)]);
            assert_same(&db, &Database::parse(&db.to_bytes().unwrap()).unwrap());
        }
    }

    #[test]
    fn table_definitions() {
        let parse = |sql| Definition::parse(sql).unwrap();
        let table = parse(
            "CREATE TABLE \"a (b\" (id INTEGER PRIMARY KEY, -- (\n [x, y] DECIMAL(1, 2) NOT NULL \
             UNIQUE, `q``r`, CONSTRAINT k UNIQUE (id, \"x, y\"), CHECK (id > 0))",
        );
        assert_eq!(table.columns, ["id", "x, y", "q`r"]);
        assert_eq!(table.id_column, Some(0));
        assert_eq!(table.keys, Ok(vec![vec![1], vec![0, 1]]));
        let table = parse("CREATE TABLE t (a INTEGER, b INT PRIMARY KEY)");
        assert_eq!((table.id_column, table.keys), (None, Ok(vec![vec![1]])));
        let table = parse("CREATE TABLE t (a INTEGER, PRIMARY KEY (A))");
        assert_eq!((table.id_column, table.keys), (Some(0), Ok(vec![])));
        assert!(parse("CREATE TABLE t (a, UNIQUE (a DESC))").keys.is_err());
        assert!(Definition::parse("CREATE TABLE t (a, b").is_none());
    }

    #[test]
    fn damaged_databases_are_errors() {
        let sql = "CREATE TABLE t (a, PRIMARY KEY (a))";
        let mut db = database(512, 1, &[("t", sql)]);
        for i in 0..200 {
            db.table_mut("t").unwrap().push(vec![Value::Integer(i)]);
        }
        let bytes = db.to_bytes().unwrap();
        assert!(matches!(
            Database::parse(b"SQLite"),
            Err(SqliteError::NotSqlite)
        ));
        assert!(Database::parse(&bytes[..60]).is_err());
        assert!(Database::parse(&bytes[..512 * 4]).is_err());
        for i in 0..bytes.len() {
            let mut damaged = bytes.clone();
            damaged[i] ^= 0xff;
            let _ = Database::parse(&damaged);
        }
    }
}
