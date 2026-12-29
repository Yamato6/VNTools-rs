//! `.arc` packs: a header, a table and the members' data, one after the
//! other in table order.

use std::collections::HashSet;
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::path::Path;

use encoding_rs::SHIFT_JIS;
use thiserror::Error;

/// Magic and member count.
pub const HEADER_SIZE: usize = 16;
/// Bytes of a record after its name, offset and size, in either version;
/// version 1 has only the first 8.
const EXTRA_SIZE: usize = 0x18;

#[derive(Debug, Error)]
pub enum ArcError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("not a BGI .arc pack")]
    NotArc,
    #[error("the table is cut short")]
    TruncatedTable,
    #[error("member {0:?} is outside the pack")]
    OutOfBounds(String),
    #[error("name {name:?} is empty, has a NUL or takes more than {max} bytes")]
    BadName { name: String, max: usize },
    #[error("name {0:?} has a character outside Shift-JIS")]
    NameNotShiftJis(String),
    #[error("name {0:?} is repeated")]
    RepeatedName(String),
    #[error("member {name} should have {expected} bytes and has {actual}")]
    SizeMismatch {
        name: String,
        expected: u32,
        actual: String,
    },
    #[error("{written} of {expected} members were written")]
    MissingMembers { written: usize, expected: usize },
    #[error("all {0} members were already written")]
    ExtraMember(usize),
    #[error("the pack would pass 4 GiB, the limit of its 32-bit offsets")]
    TooLarge,
}

/// The two forms of the table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Version {
    /// `PackFile    `, with names of up to 15 bytes.
    #[default]
    V1,
    /// `BURIKO ARC20`, with names of up to 95 bytes.
    V2,
}

impl Version {
    pub fn magic(self) -> &'static [u8; 12] {
        match self {
            Version::V1 => b"PackFile    ",
            Version::V2 => b"BURIKO ARC20",
        }
    }

    /// Bytes of the name field; names are padded with NULs.
    pub fn name_size(self) -> usize {
        match self {
            Version::V1 => 0x10,
            Version::V2 => 0x60,
        }
    }

    pub fn record_size(self) -> usize {
        self.name_size() + 8 + self.extra_size()
    }

    fn extra_size(self) -> usize {
        match self {
            Version::V1 => 8,
            Version::V2 => EXTRA_SIZE,
        }
    }
}

/// One member of a pack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The name, decoded.
    pub name: String,
    /// The name's bytes, without padding.
    pub name_bytes: Vec<u8>,
    /// From the start of the file.
    pub offset: u64,
    pub size: u32,
    /// The rest of the record: zeros in every known pack.
    pub extra: [u8; EXTRA_SIZE],
}

/// A member to write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewMember {
    /// Shift-JIS bytes ([`encode_name`]).
    pub name_bytes: Vec<u8>,
    pub size: u32,
    /// Zeros for new members; else the ones of [`Entry::extra`].
    pub extra: [u8; EXTRA_SIZE],
}

impl From<&Entry> for NewMember {
    fn from(entry: &Entry) -> Self {
        NewMember {
            name_bytes: entry.name_bytes.clone(),
            size: entry.size,
            extra: entry.extra,
        }
    }
}

/// A pack open for reading.
pub struct Arc<R> {
    reader: R,
    version: Version,
    entries: Vec<Entry>,
}

impl Arc<BufReader<File>> {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, ArcError> {
        Self::new(BufReader::new(File::open(path)?))
    }
}

impl<R: Read + Seek> Arc<R> {
    pub fn new(mut reader: R) -> Result<Self, ArcError> {
        let len = reader.seek(SeekFrom::End(0))?;
        if len < HEADER_SIZE as u64 {
            return Err(ArcError::NotArc);
        }
        reader.seek(SeekFrom::Start(0))?;
        let mut header = [0; HEADER_SIZE];
        reader.read_exact(&mut header)?;
        let version = [Version::V1, Version::V2]
            .into_iter()
            .find(|version| header.starts_with(version.magic()))
            .ok_or(ArcError::NotArc)?;
        let table_size = u64::from(u32_at(&header, 12)) * version.record_size() as u64;
        let base = HEADER_SIZE as u64 + table_size;
        if base > len {
            return Err(ArcError::TruncatedTable);
        }
        let mut table = Vec::new();
        reader.by_ref().take(table_size).read_to_end(&mut table)?;
        let entries = table
            .chunks_exact(version.record_size())
            .map(|record| {
                let (field, numbers) = record.split_at(version.name_size());
                let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
                let mut extra = [0; EXTRA_SIZE];
                extra[..version.extra_size()].copy_from_slice(&numbers[8..]);
                let entry = Entry {
                    name: decode_name(&field[..end]),
                    name_bytes: field[..end].to_vec(),
                    offset: base + u64::from(u32_at(numbers, 0)),
                    size: u32_at(numbers, 4),
                    extra,
                };
                if entry.offset + u64::from(entry.size) > len {
                    return Err(ArcError::OutOfBounds(entry.name));
                }
                Ok(entry)
            })
            .collect::<Result<_, _>>()?;
        Ok(Arc {
            reader,
            version,
            entries,
        })
    }

    pub fn version(&self) -> Version {
        self.version
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The member's bytes as the pack stores them; [`crate::unpack`] takes
    /// off their layers.
    pub fn stored(&mut self, entry: &Entry) -> Result<impl Read + '_, ArcError> {
        self.reader.seek(SeekFrom::Start(entry.offset))?;
        Ok(self.reader.by_ref().take(entry.size.into()))
    }

    /// All of [`Arc::stored`].
    pub fn read_stored(&mut self, entry: &Entry) -> Result<Vec<u8>, ArcError> {
        self.read_head(entry, entry.size as usize)
    }

    /// Up to `size` of the member's first bytes, as stored.
    pub fn read_head(&mut self, entry: &Entry, size: usize) -> Result<Vec<u8>, ArcError> {
        let mut data = Vec::new();
        self.stored(entry)?
            .take(size as u64)
            .read_to_end(&mut data)?;
        Ok(data)
    }
}

fn u32_at(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]])
}

fn decode_name(bytes: &[u8]) -> String {
    let (name, _) = SHIFT_JIS.decode_without_bom_handling(bytes);
    name.into_owned()
}

/// A name's bytes for a pack: Shift-JIS, with room for a NUL after it.
pub fn encode_name(name: &str, version: Version) -> Result<Vec<u8>, ArcError> {
    let (bytes, _, lossy) = SHIFT_JIS.encode(name);
    if lossy {
        return Err(ArcError::NameNotShiftJis(name.to_owned()));
    }
    check_name(&bytes, version)?;
    Ok(bytes.into_owned())
}

fn check_name(bytes: &[u8], version: Version) -> Result<(), ArcError> {
    let max = version.name_size() - 1;
    if bytes.is_empty() || bytes.len() > max || bytes.contains(&0) {
        let name = decode_name(bytes);
        return Err(ArcError::BadName { name, max });
    }
    Ok(())
}

/// Writes a pack member by member. The table goes first, so the names and
/// sizes are needed from the start.
pub struct ArcWriter<W> {
    out: W,
    /// The members' names and sizes.
    members: Vec<(String, u32)>,
    written: usize,
}

impl<W: Write> ArcWriter<W> {
    /// The members of a pack in their order give the same file.
    pub fn new(mut out: W, version: Version, members: &[NewMember]) -> Result<Self, ArcError> {
        let count = u32::try_from(members.len()).map_err(|_| ArcError::TooLarge)?;
        let mut names = HashSet::new();
        let mut table = Vec::with_capacity(members.len() * version.record_size());
        let mut described = Vec::with_capacity(members.len());
        let mut offset = 0u32;
        for member in members {
            check_name(&member.name_bytes, version)?;
            let name = decode_name(&member.name_bytes);
            // On disk, names that differ only in case are one file.
            if !names.insert(name.to_lowercase()) {
                return Err(ArcError::RepeatedName(name));
            }
            table.extend_from_slice(&member.name_bytes);
            table.resize(
                table.len() + version.name_size() - member.name_bytes.len(),
                0,
            );
            table.extend_from_slice(&offset.to_le_bytes());
            table.extend_from_slice(&member.size.to_le_bytes());
            table.extend_from_slice(&member.extra[..version.extra_size()]);
            offset = offset.checked_add(member.size).ok_or(ArcError::TooLarge)?;
            described.push((name, member.size));
        }
        out.write_all(version.magic())?;
        out.write_all(&count.to_le_bytes())?;
        out.write_all(&table)?;
        Ok(ArcWriter {
            out,
            members: described,
            written: 0,
        })
    }

    /// Adds the next member, from the bytes to store.
    pub fn write(&mut self, stored: impl Read) -> Result<(), ArcError> {
        let (name, size) = self
            .members
            .get(self.written)
            .ok_or(ArcError::ExtraMember(self.members.len()))?;
        let mismatch = |actual| ArcError::SizeMismatch {
            name: name.clone(),
            expected: *size,
            actual,
        };
        let mut stored = stored.take(u64::from(*size) + 1);
        let copied = io::copy(&mut stored.by_ref().take((*size).into()), &mut self.out)?;
        if copied < u64::from(*size) {
            return Err(mismatch(copied.to_string()));
        }
        if io::copy(&mut stored, &mut io::sink())? > 0 {
            return Err(mismatch("more".to_owned()));
        }
        self.written += 1;
        Ok(())
    }

    /// Checks that nothing is missing and returns the output.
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

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    fn member(name: &str, size: usize, version: Version) -> NewMember {
        NewMember {
            name_bytes: encode_name(name, version).unwrap(),
            size: size as u32,
            extra: [0; EXTRA_SIZE],
        }
    }

    fn write(members: &[(&str, &[u8])], version: Version) -> Vec<u8> {
        let table: Vec<_> = members
            .iter()
            .map(|(name, data)| member(name, data.len(), version))
            .collect();
        let mut writer = ArcWriter::new(Vec::new(), version, &table).unwrap();
        for (_, data) in members {
            writer.write(*data).unwrap();
        }
        writer.finish().unwrap()
    }

    #[test]
    fn packs_round_trip() {
        let members: [(&str, &[u8]); 3] = [("tos00010", b"one"), ("empty", b""), ("絵", b"four")];
        for (version, record) in [(Version::V1, 0x20), (Version::V2, 0x80)] {
            let mut file = write(&members, version);
            assert_eq!(file.len(), HEADER_SIZE + 3 * record + 7);
            // The last bytes of the first record, which are kept.
            file[HEADER_SIZE + record - 1] = 9;
            let mut pack = Arc::new(Cursor::new(&file)).unwrap();
            assert_eq!(pack.version(), version);
            let entries = pack.entries().to_vec();
            let table: Vec<_> = entries.iter().map(NewMember::from).collect();
            let mut writer = ArcWriter::new(Vec::new(), version, &table).unwrap();
            for (entry, (name, data)) in entries.iter().zip(members) {
                assert_eq!(entry.name, name);
                assert_eq!(pack.read_stored(entry).unwrap(), data);
                assert_eq!(
                    pack.read_head(entry, 2).unwrap(),
                    &data[..data.len().min(2)]
                );
                writer.write(pack.stored(entry).unwrap()).unwrap();
            }
            assert_eq!(writer.finish().unwrap(), file);
        }
    }

    #[test]
    fn damaged_packs_are_errors() {
        for version in [Version::V1, Version::V2] {
            let file = write(&[("a", b"data"), ("b", b"more")], version);
            for len in 0..file.len() {
                assert!(Arc::new(Cursor::new(&file[..len])).is_err(), "{len}");
            }
        }
    }

    #[test]
    fn the_writer_checks_its_members() {
        let new = |members: &[NewMember]| ArcWriter::new(Vec::new(), Version::V1, members);
        let a = member("a", 4, Version::V1);
        let twice = [a.clone(), member("A", 4, Version::V1)];
        assert!(matches!(new(&twice), Err(ArcError::RepeatedName(_))));
        let name = |len: usize, version| encode_name(&"x".repeat(len), version);
        assert!(name(15, Version::V1).is_ok() && name(95, Version::V2).is_ok());
        for bad in [
            name(0, Version::V1),
            name(16, Version::V1),
            name(96, Version::V2),
        ] {
            assert!(matches!(bad, Err(ArcError::BadName { .. })));
        }
        let foreign = encode_name("ñ", Version::V1);
        assert!(matches!(foreign, Err(ArcError::NameNotShiftJis(_))));

        for data in [&b"abc"[..], b"abcde"] {
            let mut writer = new(std::slice::from_ref(&a)).unwrap();
            let result = writer.write(data);
            assert!(matches!(result, Err(ArcError::SizeMismatch { .. })));
            let result = writer.finish();
            assert!(matches!(result, Err(ArcError::MissingMembers { .. })));
        }
        let mut writer = new(std::slice::from_ref(&a)).unwrap();
        writer.write(&b"data"[..]).unwrap();
        let result = writer.write(&b"data"[..]);
        assert!(matches!(result, Err(ArcError::ExtraMember(1))));
        let huge = [member("b", u32::MAX as usize, Version::V1), a];
        assert!(matches!(new(&huge), Err(ArcError::TooLarge)));
    }
}
