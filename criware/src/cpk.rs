//! `.cpk` packs.
//!
//! ```text
//! "CPK ", u32 0xFF, u64 size, @UTF header table (one row)
//! "TOC " table (members with names) and/or "ITOC" table (members by ID)
//! member data, each aligned to `Align` from `ContentOffset`
//! ```
//!
//! An ITOC has one row with two blobs, `DataL` and `DataH`: tables of
//! `ID`, `FileSize` and `ExtractSize` for small (both under 0x10000) and
//! large members. Members follow each other in ID order from the content
//! offset. A member whose `ExtractSize` differs from `FileSize` is
//! compressed with CRILAYLA.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::path::Path;

use thiserror::Error;

use crate::crilayla::{self, CrilaylaError};
use crate::utf::{Table, UtfError, Value};

/// Offset meaning "no table".
const NONE_OFFSET: u64 = u64::MAX;
const PACKET_HEADER: usize = 16;
/// Members whose stored and real sizes are both under this go in `DataL`.
const SMALL_LIMIT: u64 = 0x10000;
const COPY_CHUNK: u64 = 1 << 20;
/// The largest `Align` a u16 column holds.
const MAX_ALIGN: u64 = 0xFFFF;

#[derive(Debug, Error)]
pub enum CpkError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Utf(#[from] UtfError),
    #[error(transparent)]
    Crilayla(#[from] CrilaylaError),
    #[error("expected {expected:?} at {offset:#x}")]
    BadMagic { expected: String, offset: u64 },
    #[error("the {0} table has no rows")]
    EmptyTable(&'static str),
    #[error("a member of the table lacks column {0}")]
    MissingColumn(&'static str),
    #[error("member {0} runs past the end of the pack")]
    Truncated(String),
    #[error("member offsets overflow")]
    Overflow,
    #[error("only packs with an ITOC and no TOC can be rewritten")]
    NotItoc,
    #[error("the new header does not fit before the ITOC")]
    HeaderTooLarge,
    #[error("no member has ID {0}")]
    UnknownId(u64),
    #[error("alignment {0:#x} is larger than a CRIWARE pack can hold")]
    BadAlign(u64),
}

/// One member of a pack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// `DirName/FileName` for TOC members, `NNNNN.bin` (the ID) for ITOC ones.
    pub path: String,
    pub offset: u64,
    /// Bytes stored in the pack.
    pub size: u64,
    /// Bytes once decompressed.
    pub extract_size: u64,
    pub id: Option<u64>,
}

impl Entry {
    pub fn compressed(&self) -> bool {
        self.extract_size != self.size
    }
}

/// (entry, stored size, real size) of a member being written.
type Sizes = (Entry, u64, u64);

pub struct Cpk<R> {
    reader: R,
    header: Table,
    entries: Vec<Entry>,
    align: u64,
    content_offset: u64,
    len: u64,
}

/// Reads a `magic, u32, u64 size` packet and the table in it.
fn read_packet<R: Read + Seek>(
    reader: &mut R,
    offset: u64,
    magic: &[u8; 4],
    len: u64,
) -> Result<Table, CpkError> {
    let bad = || CpkError::BadMagic {
        expected: String::from_utf8_lossy(magic).into_owned(),
        offset,
    };
    reader.seek(SeekFrom::Start(offset))?;
    let mut head = [0u8; PACKET_HEADER];
    reader.read_exact(&mut head).map_err(|_| bad())?;
    if &head[..4] != magic {
        return Err(bad());
    }
    let size = u64::from_le_bytes(head[8..16].try_into().unwrap());
    if size > len.saturating_sub(offset + PACKET_HEADER as u64) {
        return Err(CpkError::Truncated(
            String::from_utf8_lossy(magic).into_owned(),
        ));
    }
    let mut table = vec![0u8; size as usize];
    reader.read_exact(&mut table)?;
    Ok(Table::parse(&table)?)
}

fn table_offset(value: Option<u64>) -> Option<u64> {
    value.filter(|&v| v != 0 && v != NONE_OFFSET)
}

fn pad(size: u64, align: u64) -> u64 {
    (align - size % align) % align
}

fn required(table: &Table, row: usize, name: &'static str) -> Result<u64, CpkError> {
    table
        .get_u64(row, name)
        .ok_or(CpkError::MissingColumn(name))
}

impl Cpk<BufReader<File>> {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, CpkError> {
        Cpk::new(BufReader::new(File::open(path)?))
    }
}

impl<R: Read + Seek> Cpk<R> {
    pub fn new(mut reader: R) -> Result<Self, CpkError> {
        let len = reader.seek(SeekFrom::End(0))?;
        let header = read_packet(&mut reader, 0, b"CPK ", len)?;
        if header.rows.is_empty() {
            return Err(CpkError::EmptyTable("CPK"));
        }
        let align = header
            .get_u64(0, "Align")
            .filter(|&a| a != 0)
            .unwrap_or(0x800);
        // `Align` is a u16 column (2048 in every pack seen); a larger value
        // would pad each member with gigabytes of zeros on rewrite.
        if align > MAX_ALIGN {
            return Err(CpkError::BadAlign(align));
        }
        let content_offset = header.get_u64(0, "ContentOffset").unwrap_or(0);
        let mut cpk = Cpk {
            reader,
            header,
            entries: Vec::new(),
            align,
            content_offset,
            len,
        };
        if let Some(toc) = table_offset(cpk.header.get_u64(0, "TocOffset")) {
            cpk.read_toc(toc)?;
        } else if let Some(itoc) = table_offset(cpk.header.get_u64(0, "ItocOffset")) {
            cpk.read_itoc(itoc)?;
        }
        Ok(cpk)
    }

    fn read_toc(&mut self, toc: u64) -> Result<(), CpkError> {
        // TOC offsets count from the TOC or the content, whichever is first.
        let base = if self.content_offset != 0 {
            toc.min(self.content_offset)
        } else {
            toc
        };
        let table = read_packet(&mut self.reader, toc, b"TOC ", self.len)?;
        let text = |row: usize, name: &str| {
            table
                .get(row, name)
                .and_then(Value::as_bytes)
                .map(|b| String::from_utf8_lossy(b).into_owned())
                .unwrap_or_default()
        };
        for row in 0..table.rows.len() {
            let (dir, file) = (text(row, "DirName"), text(row, "FileName"));
            let path = if dir.is_empty() {
                file
            } else {
                format!("{dir}/{file}")
            };
            let size = required(&table, row, "FileSize")?;
            let offset = base
                .checked_add(required(&table, row, "FileOffset")?)
                .ok_or(CpkError::Overflow)?;
            let extract_size = table
                .get_u64(row, "ExtractSize")
                .filter(|&s| s != 0)
                .unwrap_or(size);
            self.entries.push(Entry {
                path,
                offset,
                size,
                extract_size,
                id: table.get_u64(row, "ID"),
            });
        }
        Ok(())
    }

    fn read_itoc(&mut self, itoc: u64) -> Result<(), CpkError> {
        let table = read_packet(&mut self.reader, itoc, b"ITOC", self.len)?;
        if table.rows.is_empty() {
            return Err(CpkError::EmptyTable("ITOC"));
        }
        let mut sizes = BTreeMap::new();
        for key in ["DataL", "DataH"] {
            let Some(blob) = table.get(0, key).and_then(Value::as_bytes) else {
                continue;
            };
            if blob.is_empty() {
                continue;
            }
            let data = Table::parse(blob)?;
            for row in 0..data.rows.len() {
                let size = required(&data, row, "FileSize")?;
                let extract_size = data
                    .get_u64(row, "ExtractSize")
                    .filter(|&s| s != 0)
                    .unwrap_or(size);
                sizes.insert(required(&data, row, "ID")?, (size, extract_size));
            }
        }
        let mut offset = self.content_offset;
        for (id, (size, extract_size)) in sizes {
            self.entries.push(Entry {
                path: format!("{id:05}.bin"),
                offset,
                size,
                extract_size,
                id: Some(id),
            });
            offset = offset
                .checked_add(size)
                .and_then(|o| o.checked_add(pad(size, self.align)))
                .ok_or(CpkError::Overflow)?;
        }
        Ok(())
    }

    /// The header table (one row).
    pub fn header(&self) -> &Table {
        &self.header
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// `CpkMode` of the header.
    pub fn mode(&self) -> Option<u64> {
        self.header.get_u64(0, "CpkMode")
    }

    pub fn align(&self) -> u64 {
        self.align
    }

    pub fn content_offset(&self) -> u64 {
        self.content_offset
    }

    /// The member's bytes as stored.
    pub fn read_stored(&mut self, entry: &Entry) -> Result<Vec<u8>, CpkError> {
        let end = entry.offset.checked_add(entry.size);
        if end.is_none_or(|end| end > self.len) {
            return Err(CpkError::Truncated(entry.path.clone()));
        }
        self.reader.seek(SeekFrom::Start(entry.offset))?;
        let mut data = vec![0u8; entry.size as usize];
        self.reader.read_exact(&mut data)?;
        Ok(data)
    }

    /// The member's bytes, decompressed if they are CRILAYLA.
    pub fn read(&mut self, entry: &Entry) -> Result<Vec<u8>, CpkError> {
        let data = self.read_stored(entry)?;
        if crilayla::is_crilayla(&data) {
            Ok(crilayla::decompress(&data)?)
        } else {
            Ok(data)
        }
    }

    /// Writes a copy of the pack with the members of `replace` (ID → bytes
    /// to store, uncompressed) in place of the originals: same header
    /// area, ITOC rebuilt, members in ID order. With nothing replaced the
    /// copy is byte for byte the original. Only ITOC packs without a TOC.
    pub fn write_itoc<W: Write>(
        &mut self,
        out: &mut W,
        replace: &BTreeMap<u64, Vec<u8>>,
    ) -> Result<(), CpkError> {
        if table_offset(self.header.get_u64(0, "TocOffset")).is_some() {
            return Err(CpkError::NotItoc);
        }
        let itoc_at = self
            .header
            .get_u64(0, "ItocOffset")
            .filter(|&v| v != 0)
            .ok_or(CpkError::NotItoc)?;
        let ids: BTreeSet<u64> = self.entries.iter().filter_map(|e| e.id).collect();
        if let Some(id) = replace.keys().find(|id| !ids.contains(id)) {
            return Err(CpkError::UnknownId(*id));
        }

        let mut itoc = read_packet(&mut self.reader, itoc_at, b"ITOC", self.len)?;
        if itoc.rows.is_empty() {
            return Err(CpkError::EmptyTable("ITOC"));
        }
        let mut lists = Vec::new();
        for key in ["DataL", "DataH"] {
            let blob = itoc
                .get(0, key)
                .and_then(Value::as_bytes)
                .ok_or(CpkError::MissingColumn(key))?;
            let mut table = Table::parse(blob)?;
            table.rows.clear();
            lists.push(table);
        }

        let sizes: Vec<Sizes> = self
            .entries
            .iter()
            .map(|e| match e.id.and_then(|id| replace.get(&id)) {
                Some(data) => (e.clone(), data.len() as u64, data.len() as u64),
                None => (e.clone(), e.size, e.extract_size),
            })
            .collect();
        for (entry, size, extract_size) in &sizes {
            let table = &mut lists[usize::from(size.max(extract_size) >= &SMALL_LIMIT)];
            let row = table
                .columns
                .iter()
                .map(|c| match c.name.as_slice() {
                    b"ID" => Value::Int(entry.id.unwrap_or(0)),
                    b"FileSize" => Value::Int(*size),
                    b"ExtractSize" => Value::Int(*extract_size),
                    _ => c.constant.clone().unwrap_or(Value::Int(0)),
                })
                .collect();
            table.rows.push(row);
        }
        itoc.set(0, "FilesL", Value::Int(lists[0].rows.len() as u64));
        itoc.set(0, "FilesH", Value::Int(lists[1].rows.len() as u64));
        itoc.set(0, "DataL", Value::Blob(lists[0].to_bytes()?));
        itoc.set(0, "DataH", Value::Blob(lists[1].to_bytes()?));
        let itoc_packet = packet(b"ITOC", &itoc.to_bytes()?);

        let align = self.align;
        let after_itoc = itoc_at + itoc_packet.len() as u64;
        let content_at = after_itoc + pad(after_itoc, align);
        let mut header = self.header.clone();
        // Real sizes come straight from the ITOC, so their sum may overflow.
        let sum = |f: &dyn Fn(&Sizes) -> Option<u64>| {
            sizes
                .iter()
                .try_fold(0u64, |total, s| total.checked_add(f(s)?))
                .ok_or(CpkError::Overflow)
        };
        header.set(0, "ItocSize", Value::Int(itoc_packet.len() as u64));
        header.set(0, "ContentOffset", Value::Int(content_at));
        header.set(
            0,
            "ContentSize",
            Value::Int(sum(&|s| s.1.checked_add(pad(s.1, align)))?),
        );
        header.set(0, "EnabledDataSize", Value::Int(sum(&|s| Some(s.1))?));
        header.set(0, "EnabledPackedSize", Value::Int(sum(&|s| Some(s.2))?));
        header.set(0, "Files", Value::Int(sizes.len() as u64));
        let header_packet = packet(b"CPK ", &header.to_bytes()?);

        // Whatever sits between the header and the ITOC ("(c)CRI") stays.
        if itoc_at > self.len {
            return Err(CpkError::Truncated("ITOC".to_owned()));
        }
        let mut head = vec![0u8; itoc_at as usize];
        self.reader.seek(SeekFrom::Start(0))?;
        self.reader.read_exact(&mut head)?;
        if header_packet.len() > head.len() {
            return Err(CpkError::HeaderTooLarge);
        }
        head[..header_packet.len()].copy_from_slice(&header_packet);
        out.write_all(&head)?;
        out.write_all(&itoc_packet)?;
        write_zeros(out, content_at - after_itoc)?;

        let mut position = content_at;
        for (entry, size, _) in &sizes {
            let gap = pad(position, align);
            write_zeros(out, gap)?;
            position += gap;
            match entry.id.and_then(|id| replace.get(&id)) {
                Some(data) => out.write_all(data)?,
                None => self.copy_stored(entry, out)?,
            }
            position += size;
        }
        Ok(())
    }

    fn copy_stored<W: Write>(&mut self, entry: &Entry, out: &mut W) -> Result<(), CpkError> {
        if entry
            .offset
            .checked_add(entry.size)
            .is_none_or(|end| end > self.len)
        {
            return Err(CpkError::Truncated(entry.path.clone()));
        }
        self.reader.seek(SeekFrom::Start(entry.offset))?;
        let mut left = entry.size;
        let mut buf = vec![0u8; COPY_CHUNK.min(left) as usize];
        while left > 0 {
            let n = COPY_CHUNK.min(left) as usize;
            self.reader.read_exact(&mut buf[..n])?;
            out.write_all(&buf[..n])?;
            left -= n as u64;
        }
        Ok(())
    }
}

fn packet(magic: &[u8; 4], table: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(PACKET_HEADER + table.len());
    out.extend_from_slice(magic);
    out.extend_from_slice(&0xFFu32.to_le_bytes());
    out.extend_from_slice(&(table.len() as u64).to_le_bytes());
    out.extend_from_slice(table);
    out
}

fn write_zeros<W: Write>(out: &mut W, mut n: u64) -> io::Result<()> {
    let zeros = [0u8; 4096];
    while n > 0 {
        let k = n.min(zeros.len() as u64) as usize;
        out.write_all(&zeros[..k])?;
        n -= k as u64;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;
    use crate::utf::{Column, STORAGE_PER_ROW, STORAGE_ZERO};

    fn column(name: &str, flags: u8) -> Column {
        Column {
            name: name.as_bytes().to_vec(),
            flags,
            constant: None,
        }
    }

    fn data_table(name: &str, wide: bool, rows: &[(u64, u64, u64)]) -> Vec<u8> {
        let kind = if wide { 4 } else { 2 };
        Table {
            name: name.as_bytes().to_vec(),
            columns: vec![
                column("ID", STORAGE_PER_ROW | 2),
                column("FileSize", STORAGE_PER_ROW | kind),
                column("ExtractSize", STORAGE_PER_ROW | kind),
            ],
            rows: rows
                .iter()
                .map(|&(id, s, e)| vec![Value::Int(id), Value::Int(s), Value::Int(e)])
                .collect(),
        }
        .to_bytes()
        .unwrap()
    }

    /// A small ITOC pack built by hand, laid out as CRIWARE lays them out.
    fn sample(members: &[&[u8]]) -> Vec<u8> {
        let align = 0x800u64;
        let small: Vec<_> = members
            .iter()
            .enumerate()
            .map(|(i, m)| (i as u64, m.len() as u64, m.len() as u64))
            .collect();
        let itoc = Table {
            name: b"CpkItocInfo".to_vec(),
            columns: vec![
                column("FilesL", STORAGE_PER_ROW | 4),
                column("FilesH", STORAGE_PER_ROW | 4),
                column("DataL", STORAGE_PER_ROW | 0xB),
                column("DataH", STORAGE_PER_ROW | 0xB),
            ],
            rows: vec![vec![
                Value::Int(small.len() as u64),
                Value::Int(0),
                Value::Blob(data_table("CpkItocL", false, &small)),
                Value::Blob(data_table("CpkItocH", true, &[])),
            ]],
        };
        let itoc_packet = packet(b"ITOC", &itoc.to_bytes().unwrap());
        let content = 0x800 + itoc_packet.len() as u64;
        let content = content + pad(content, align);
        let header = Table {
            name: b"CpkHeader".to_vec(),
            columns: vec![
                column("ContentOffset", STORAGE_PER_ROW | 6),
                column("TocOffset", STORAGE_ZERO | 6),
                column("ItocOffset", STORAGE_PER_ROW | 6),
                column("ItocSize", STORAGE_PER_ROW | 6),
                column("ContentSize", STORAGE_PER_ROW | 6),
                column("EnabledDataSize", STORAGE_PER_ROW | 6),
                column("EnabledPackedSize", STORAGE_PER_ROW | 6),
                column("Files", STORAGE_PER_ROW | 4),
                column("Align", STORAGE_PER_ROW | 2),
                column("CpkMode", STORAGE_PER_ROW | 4),
            ],
            rows: vec![vec![
                Value::Int(content),
                Value::Int(0),
                Value::Int(0x800),
                Value::Int(itoc_packet.len() as u64),
                Value::Int(
                    members
                        .iter()
                        .map(|m| m.len() as u64 + pad(m.len() as u64, align))
                        .sum(),
                ),
                Value::Int(members.iter().map(|m| m.len() as u64).sum()),
                Value::Int(members.iter().map(|m| m.len() as u64).sum()),
                Value::Int(members.len() as u64),
                Value::Int(align),
                Value::Int(0),
            ]],
        };
        let mut out = packet(b"CPK ", &header.to_bytes().unwrap());
        out.resize(0x800 - 6, 0);
        out.extend_from_slice(b"(c)CRI");
        out.extend_from_slice(&itoc_packet);
        out.resize(content as usize, 0);
        for m in members {
            out.resize(out.len() + pad(out.len() as u64, align) as usize, 0);
            out.extend_from_slice(m);
        }
        out
    }

    #[test]
    fn reads_members_by_id() {
        let bytes = sample(&[b"first", b"", b"third member"]);
        let mut cpk = Cpk::new(Cursor::new(bytes)).unwrap();
        let entries = cpk.entries().to_vec();
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[2].path, "00002.bin");
        assert_eq!(cpk.read(&entries[0]).unwrap(), b"first");
        assert_eq!(cpk.read(&entries[1]).unwrap(), b"");
        assert_eq!(cpk.read(&entries[2]).unwrap(), b"third member");
    }

    #[test]
    fn unchanged_rewrite_is_byte_for_byte() {
        let bytes = sample(&[b"first", b"second", b"third member"]);
        let mut cpk = Cpk::new(Cursor::new(bytes.clone())).unwrap();
        let mut out = Vec::new();
        cpk.write_itoc(&mut out, &BTreeMap::new()).unwrap();
        assert_eq!(out, bytes);
    }

    #[test]
    fn replaced_members_move_the_rest() {
        let bytes = sample(&[b"first", b"second", b"third member"]);
        let mut cpk = Cpk::new(Cursor::new(bytes)).unwrap();
        let big = vec![0x5A; 0x12345];
        let mut out = Vec::new();
        let replace = BTreeMap::from([(1, big.clone())]);
        cpk.write_itoc(&mut out, &replace).unwrap();
        let mut again = Cpk::new(Cursor::new(out)).unwrap();
        let entries = again.entries().to_vec();
        assert_eq!(again.read(&entries[0]).unwrap(), b"first");
        assert_eq!(again.read(&entries[1]).unwrap(), big);
        assert_eq!(again.read(&entries[2]).unwrap(), b"third member");
        assert_eq!(again.header().get_u64(0, "Files"), Some(3));
        assert!(matches!(
            cpk.write_itoc(&mut Vec::new(), &BTreeMap::from([(9, vec![])])),
            Err(CpkError::UnknownId(9))
        ));
    }

    #[test]
    fn bad_packs_are_errors() {
        let bytes = sample(&[b"first", b"second"]);
        for len in [0, 10, 100, 0x800, 0x900, bytes.len() - 1] {
            if let Ok(mut cpk) = Cpk::new(Cursor::new(bytes[..len].to_vec())) {
                for e in cpk.entries().to_vec() {
                    let _ = cpk.read(&e);
                }
            }
        }
        assert!(Cpk::new(Cursor::new(b"not a pack".to_vec())).is_err());
    }

    #[test]
    fn huge_alignment_is_an_error() {
        let mut bytes = sample(&[b"first"]);
        let mut header = Cpk::new(Cursor::new(bytes.clone())).unwrap().header;
        let i = header.column("Align").unwrap();
        header.columns[i].flags = STORAGE_PER_ROW | 6;
        header.set(0, "Align", Value::Int(0x8000_0000));
        let p = packet(b"CPK ", &header.to_bytes().unwrap());
        bytes[..p.len()].copy_from_slice(&p);
        assert!(matches!(
            Cpk::new(Cursor::new(bytes)),
            Err(CpkError::BadAlign(0x8000_0000))
        ));
    }
}
