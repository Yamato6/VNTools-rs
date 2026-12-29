//! `.arc` packs: a table of member types (four-letter extensions), then for
//! each type a table of 21-byte entries, then the members' data. No
//! compression or encryption at this level.

use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::path::Path;

use encoding_rs::SHIFT_JIS;
use thiserror::Error;

/// Bytes of a type record: extension, member count, table offset.
pub const TYPE_SIZE: u64 = 12;
/// Bytes of an entry: name, size, offset.
pub const ENTRY_SIZE: u64 = 21;
/// Bytes of the name field, NUL included: names hold at most 12 bytes.
pub const NAME_SIZE: usize = 13;

#[derive(Debug, Error)]
pub enum ArcError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("not an AdvHD .arc pack: {0}")]
    NotArc(&'static str),
    #[error("the {ext} table ({count} entries at {offset:#x}) lies outside the file")]
    BadTable {
        ext: String,
        count: u32,
        offset: u32,
    },
    #[error("member {name:?} (offset {offset:#x}, {size} bytes) lies outside the file")]
    OutOfRange {
        name: String,
        offset: u64,
        size: u64,
    },
    #[error("name {0:?} is empty, holds a NUL or does not fit in 12 Shift-JIS bytes")]
    BadName(String),
    #[error("name {0:?} has a character outside Shift-JIS")]
    NameNotShiftJis(String),
    #[error("type {0:?} is not one to four ASCII letters or digits")]
    BadType(String),
    #[error("members of type {0} are not all together")]
    TypeNotContiguous(String),
    #[error("a pack holds 1 to 255 types, not {0}")]
    TypeCount(usize),
    #[error("member {name} was announced with {expected} bytes but has {actual}")]
    SizeMismatch {
        name: String,
        expected: u64,
        actual: u64,
    },
    #[error("{written} of {expected} members were written")]
    MissingMembers { written: usize, expected: usize },
    #[error("all {0} members were already written")]
    ExtraMember(usize),
    #[error("the pack would pass 4 GiB, the limit of its 32-bit offsets")]
    TooLarge,
}

/// One table entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Member name without its type, decoded from Shift-JIS.
    pub name: String,
    /// Member type, the extension (`PNG`, `MSK`, `WSC`…).
    pub ext: String,
    /// Offset of the data from the start of the pack.
    pub offset: u64,
    /// Size of the data in bytes.
    pub size: u64,
}

impl Entry {
    /// `NAME.ext`, the file name the member is extracted to.
    pub fn file_name(&self) -> String {
        format!("{}.{}", self.name, self.ext.to_ascii_lowercase())
    }
}

/// An open `.arc` pack.
pub struct Arc<R> {
    reader: R,
    entries: Vec<Entry>,
}

impl Arc<BufReader<File>> {
    /// Opens a pack file.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, ArcError> {
        Arc::from_reader(BufReader::new(File::open(path)?))
    }
}

impl<R: Read + Seek> Arc<R> {
    /// Reads the type table and every entry table, checking that every
    /// table and member lies inside the stream.
    pub fn from_reader(mut reader: R) -> Result<Self, ArcError> {
        let len = reader.seek(SeekFrom::End(0))?;
        reader.seek(SeekFrom::Start(0))?;
        let mut word = [0u8; 4];
        reader
            .read_exact(&mut word)
            .map_err(|_| ArcError::NotArc("file too small"))?;
        let type_count = u32::from_le_bytes(word);
        if !(1..256).contains(&type_count) {
            return Err(ArcError::NotArc("type count not between 1 and 255"));
        }
        let mut types = vec![0u8; type_count as usize * TYPE_SIZE as usize];
        reader
            .read_exact(&mut types)
            .map_err(|_| ArcError::NotArc("type table cut short"))?;

        let mut entries = Vec::new();
        for raw in types.chunks_exact(TYPE_SIZE as usize) {
            let end = raw[..4].iter().position(|&b| b == 0).unwrap_or(4);
            let ext = &raw[..end];
            if ext.is_empty() || !ext.iter().all(u8::is_ascii_alphanumeric) {
                return Err(ArcError::NotArc("type is not ASCII letters or digits"));
            }
            let ext = String::from_utf8(ext.to_vec()).expect("checked ASCII");
            let count = u32::from_le_bytes(raw[4..8].try_into().unwrap());
            let offset = u32::from_le_bytes(raw[8..12].try_into().unwrap());
            let table_len = u64::from(count) * ENTRY_SIZE;
            if u64::from(offset) + table_len > len {
                return Err(ArcError::BadTable { ext, count, offset });
            }
            reader.seek(SeekFrom::Start(offset.into()))?;
            let mut table = vec![0u8; table_len as usize];
            reader.read_exact(&mut table)?;
            for raw in table.chunks_exact(ENTRY_SIZE as usize) {
                let end = raw[..NAME_SIZE]
                    .iter()
                    .position(|&b| b == 0)
                    .unwrap_or(NAME_SIZE);
                let (name, _) = SHIFT_JIS.decode_without_bom_handling(&raw[..end]);
                let name = name.into_owned();
                let size = u64::from(u32::from_le_bytes(raw[13..17].try_into().unwrap()));
                let offset = u64::from(u32::from_le_bytes(raw[17..21].try_into().unwrap()));
                if offset + size > len {
                    return Err(ArcError::OutOfRange { name, offset, size });
                }
                entries.push(Entry {
                    name,
                    ext: ext.clone(),
                    offset,
                    size,
                });
            }
        }
        Ok(Arc { reader, entries })
    }

    /// Every entry, type by type in stored order.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Reads a member's data.
    pub fn read(&mut self, entry: &Entry) -> Result<Vec<u8>, ArcError> {
        self.read_prefix(entry, entry.size)
    }

    /// Reads at most `limit` bytes from the start of a member's data.
    pub fn read_prefix(&mut self, entry: &Entry, limit: u64) -> Result<Vec<u8>, ArcError> {
        let want = entry.size.min(limit);
        self.reader.seek(SeekFrom::Start(entry.offset))?;
        let mut data = Vec::new();
        (&mut self.reader).take(want).read_to_end(&mut data)?;
        if data.len() as u64 != want {
            return Err(ArcError::OutOfRange {
                name: entry.file_name(),
                offset: entry.offset,
                size: entry.size,
            });
        }
        Ok(data)
    }
}

/// A member to write: its name, type and how many bytes it will have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewMember {
    pub name: String,
    pub ext: String,
    pub size: u64,
}

impl NewMember {
    fn file_name(&self) -> String {
        format!("{}.{}", self.name, self.ext.to_ascii_lowercase())
    }
}

/// Sorts members as the shipped packs store them: types in ASCII order,
/// names by their Shift-JIS bytes within each type. Names that Shift-JIS
/// cannot hold sort by their UTF-8 bytes (the writer refuses them anyway).
pub fn sort_members(members: &mut [NewMember]) {
    members.sort_by_cached_key(|m| {
        let name = encode_name(&m.name).unwrap_or_else(|_| m.name.as_bytes().to_vec());
        (m.ext.clone(), name)
    });
}

/// Writes a pack in the shipped layout: the type table, every entry table
/// in type order, then the data in member order with no padding.
///
/// The members of one type must be next to each other (see
/// [`sort_members`]). The sizes are given up front so the tables can be
/// written first and the data streamed after them: call
/// [`write_member`](Self::write_member) once per member, in order, then
/// [`finish`](Self::finish).
pub struct ArcWriter<W: Write> {
    out: W,
    members: Vec<NewMember>,
    written: usize,
}

impl<W: Write> ArcWriter<W> {
    /// Checks names and types and writes the tables.
    pub fn new(mut out: W, members: Vec<NewMember>) -> Result<Self, ArcError> {
        // (type, member count) in order of first appearance.
        let mut types: Vec<(&str, u32)> = Vec::new();
        for member in &members {
            let ext = member.ext.as_str();
            if ext.is_empty() || ext.len() > 4 || !ext.bytes().all(|b| b.is_ascii_alphanumeric()) {
                return Err(ArcError::BadType(ext.to_owned()));
            }
            if let Some((last, count)) = types.last_mut()
                && *last == ext
            {
                *count += 1;
            } else if types.iter().any(|&(t, _)| t == ext) {
                return Err(ArcError::TypeNotContiguous(ext.to_owned()));
            } else {
                types.push((ext, 1));
            }
        }
        if !(1..256).contains(&types.len()) {
            return Err(ArcError::TypeCount(types.len()));
        }
        let names = members
            .iter()
            .map(|m| encode_name(&m.name))
            .collect::<Result<Vec<_>, _>>()?;
        let to_u32 = |n: u64| u32::try_from(n).map_err(|_| ArcError::TooLarge);

        let mut head = Vec::new();
        head.extend_from_slice(&(types.len() as u32).to_le_bytes());
        let mut table = 4 + TYPE_SIZE * types.len() as u64;
        for &(ext, count) in &types {
            let mut field = [0u8; 4];
            field[..ext.len()].copy_from_slice(ext.as_bytes());
            head.extend_from_slice(&field);
            head.extend_from_slice(&count.to_le_bytes());
            head.extend_from_slice(&to_u32(table)?.to_le_bytes());
            table += ENTRY_SIZE * u64::from(count);
        }
        let mut offset = table;
        for (member, name) in members.iter().zip(&names) {
            let mut field = [0u8; NAME_SIZE];
            field[..name.len()].copy_from_slice(name);
            head.extend_from_slice(&field);
            head.extend_from_slice(&to_u32(member.size)?.to_le_bytes());
            head.extend_from_slice(&to_u32(offset)?.to_le_bytes());
            offset += member.size;
        }
        if offset > 1 << 32 {
            return Err(ArcError::TooLarge);
        }
        out.write_all(&head)?;
        Ok(ArcWriter {
            out,
            members,
            written: 0,
        })
    }

    /// Writes the next member's bytes, which must have the size announced.
    pub fn write_member(&mut self, data: &[u8]) -> Result<(), ArcError> {
        let member = self
            .members
            .get(self.written)
            .ok_or(ArcError::ExtraMember(self.members.len()))?;
        if data.len() as u64 != member.size {
            return Err(ArcError::SizeMismatch {
                name: member.file_name(),
                expected: member.size,
                actual: data.len() as u64,
            });
        }
        self.out.write_all(data)?;
        self.written += 1;
        Ok(())
    }

    /// Checks that every member was written, flushes and returns the writer.
    pub fn finish(mut self) -> Result<W, ArcError> {
        if self.written != self.members.len() {
            return Err(ArcError::MissingMembers {
                written: self.written,
                expected: self.members.len(),
            });
        }
        self.out.flush()?;
        Ok(self.out)
    }
}

/// Writes a whole pack held in memory: `(name, type, data)` in pack order.
pub fn write_arc<W: Write>(out: W, members: &[(String, String, Vec<u8>)]) -> Result<W, ArcError> {
    let list = members
        .iter()
        .map(|(name, ext, data)| NewMember {
            name: name.clone(),
            ext: ext.clone(),
            size: data.len() as u64,
        })
        .collect();
    let mut writer = ArcWriter::new(out, list)?;
    for (_, _, data) in members {
        writer.write_member(data)?;
    }
    writer.finish()
}

/// Encodes a name as Shift-JIS, without its NUL: 1 to 12 bytes.
pub fn encode_name(name: &str) -> Result<Vec<u8>, ArcError> {
    let (bytes, _, bad) = SHIFT_JIS.encode(name);
    if bad {
        return Err(ArcError::NameNotShiftJis(name.to_owned()));
    }
    if bytes.is_empty() || bytes.len() >= NAME_SIZE || bytes.contains(&0) {
        return Err(ArcError::BadName(name.to_owned()));
    }
    Ok(bytes.into_owned())
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    fn member(name: &str, ext: &str, data: &[u8]) -> (String, String, Vec<u8>) {
        (name.to_owned(), ext.to_owned(), data.to_vec())
    }

    #[test]
    fn writes_and_reads_back() {
        let members = vec![
            member("TBYM0000", "MSK", b"mask"),
            member("TBYM0000", "PNG", b"\x89PNG..."),
            member("最古", "PNG", b""),
        ];
        let bytes = write_arc(Vec::new(), &members).unwrap();
        // Two types, then 3 entries, then the data.
        assert_eq!(&bytes[..4], &2u32.to_le_bytes());
        assert_eq!(&bytes[4..8], b"MSK\0");
        let data_start = 4 + 2 * 12 + 3 * 21;
        assert_eq!(&bytes[data_start..data_start + 4], b"mask");
        assert_eq!(bytes.len(), data_start + 4 + 7);

        let mut arc = Arc::from_reader(Cursor::new(bytes)).unwrap();
        let entries = arc.entries().to_vec();
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].file_name(), "TBYM0000.msk");
        assert_eq!(entries[2].name, "最古");
        assert_eq!(entries[2].ext, "PNG");
        assert_eq!(arc.read(&entries[1]).unwrap(), b"\x89PNG...");
        assert_eq!(arc.read(&entries[2]).unwrap(), b"");
    }

    #[test]
    fn sorts_like_the_shipped_packs() {
        let mut members: Vec<NewMember> = [("b", "PNG"), ("a", "PNG"), ("c", "MSK"), ("A", "PNG")]
            .iter()
            .map(|&(name, ext)| NewMember {
                name: name.to_owned(),
                ext: ext.to_owned(),
                size: 0,
            })
            .collect();
        sort_members(&mut members);
        let order: Vec<String> = members.iter().map(NewMember::file_name).collect();
        assert_eq!(order, ["c.msk", "A.png", "a.png", "b.png"]);
    }

    #[test]
    fn refuses_bad_members() {
        let long = member("ABCDEFGHIJKLM", "PNG", b"");
        assert!(matches!(
            write_arc(Vec::new(), &[long]),
            Err(ArcError::BadName(_))
        ));
        let twelve = member("ABCDEFGHIJKL", "PNG", b"");
        assert!(write_arc(Vec::new(), &[twelve]).is_ok());
        assert!(matches!(
            write_arc(Vec::new(), &[member("ñ", "PNG", b"")]),
            Err(ArcError::NameNotShiftJis(_))
        ));
        assert!(matches!(
            write_arc(Vec::new(), &[member("a", "PNGXX", b"")]),
            Err(ArcError::BadType(_))
        ));
        let split = [
            member("a", "PNG", b""),
            member("a", "MSK", b""),
            member("b", "PNG", b""),
        ];
        assert!(matches!(
            write_arc(Vec::new(), &split),
            Err(ArcError::TypeNotContiguous(_))
        ));
        assert!(matches!(
            write_arc(Vec::new(), &[]),
            Err(ArcError::TypeCount(0))
        ));
    }

    #[test]
    fn rejects_broken_packs() {
        assert!(matches!(
            Arc::from_reader(Cursor::new(b"\0\0".to_vec())),
            Err(ArcError::NotArc(_))
        ));
        assert!(matches!(
            Arc::from_reader(Cursor::new(0u32.to_le_bytes().to_vec())),
            Err(ArcError::NotArc(_))
        ));
        let mut bytes = write_arc(Vec::new(), &[member("a", "PNG", b"data")]).unwrap();
        // Member size past the end.
        bytes[4 + 12 + 13] = 99;
        assert!(matches!(
            Arc::from_reader(Cursor::new(bytes.clone())),
            Err(ArcError::OutOfRange { .. })
        ));
        // Table offset past the end.
        bytes[4 + 8] = 200;
        assert!(matches!(
            Arc::from_reader(Cursor::new(bytes)),
            Err(ArcError::BadTable { .. })
        ));
    }
}
