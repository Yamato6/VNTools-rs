//! `.pd` packs: a fixed-size directory followed by the members' data, stored
//! as is (`PackOnly`) or with every byte inverted (`PackPlus`).

use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::path::Path;

use thiserror::Error;

/// Bytes before the first directory entry: mode tag, padding, count.
pub const HEADER_SIZE: u64 = 0x48;
/// Bytes per directory entry: name, offset, size.
pub const ENTRY_SIZE: u64 = 144;
/// Bytes of a name field; a name of exactly this length has no NUL.
pub const NAME_SIZE: usize = 128;
/// Directory entries the shipped packs reserve room for: their data always
/// starts at `0x240048`, whatever the member count.
pub const TABLE_CAPACITY: u64 = 16384;

/// How the members' bytes are stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mode {
    /// Stored as is.
    PackOnly,
    /// Every byte XORed with `0xFF`.
    PackPlus,
}

impl Mode {
    /// The tag at the start of the pack, as text.
    pub fn name(self) -> &'static str {
        match self {
            Mode::PackOnly => "PackOnly",
            Mode::PackPlus => "PackPlus",
        }
    }

    /// Parses a tag (`PackOnly` or `PackPlus`, exact case).
    pub fn from_name(name: &str) -> Option<Mode> {
        match name {
            "PackOnly" => Some(Mode::PackOnly),
            "PackPlus" => Some(Mode::PackPlus),
            _ => None,
        }
    }

    /// Turns stored bytes into the member's bytes, or back (the transform
    /// is its own inverse).
    pub fn apply(self, data: &mut [u8]) {
        if self == Mode::PackPlus {
            for b in data {
                *b = !*b;
            }
        }
    }
}

impl std::fmt::Display for Mode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

#[derive(Debug, Error)]
pub enum PackError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("not a .pd pack: unknown mode tag {0:02x?}")]
    BadMode([u8; 8]),
    #[error("directory of {count} entries does not fit in the file")]
    BadCount { count: u64 },
    #[error("member {name:?} (offset {offset:#x}, {size} bytes) lies outside the file")]
    OutOfRange {
        name: String,
        offset: u64,
        size: u64,
    },
    #[error("name {0:?} has a character outside Latin-1")]
    NameNotLatin1(String),
    #[error("name {0:?} is longer than 128 bytes")]
    NameTooLong(String),
    #[error("name {0:?} is empty or holds a NUL")]
    BadName(String),
    #[error("member {name:?} was announced with {expected} bytes but has {actual}")]
    SizeMismatch {
        name: String,
        expected: u64,
        actual: u64,
    },
    #[error("{written} of {expected} members were written")]
    MissingMembers { written: usize, expected: usize },
    #[error("all {0} members were already written")]
    ExtraMember(usize),
    #[error("members add up to more than 2^64 bytes")]
    TooLarge,
}

/// One directory entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Member name, decoded as Latin-1 (the shipped names are ASCII).
    pub name: String,
    /// Offset of the data from the start of the pack.
    pub offset: u64,
    /// Size of the data in bytes.
    pub size: u64,
}

/// An open `.pd` pack.
pub struct Pack<R> {
    reader: R,
    mode: Mode,
    entries: Vec<Entry>,
    padding_is_zero: bool,
}

impl Pack<BufReader<File>> {
    /// Opens a pack file.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, PackError> {
        Pack::from_reader(BufReader::new(File::open(path)?))
    }
}

impl<R: Read + Seek> Pack<R> {
    /// Reads the header and the directory, checking that every member lies
    /// inside the stream.
    pub fn from_reader(mut reader: R) -> Result<Self, PackError> {
        let len = reader.seek(SeekFrom::End(0))?;
        reader.seek(SeekFrom::Start(0))?;
        let mut header = [0u8; HEADER_SIZE as usize];
        reader.read_exact(&mut header)?;
        let tag: [u8; 8] = header[..8].try_into().unwrap();
        let mode = match &tag {
            b"PackOnly" => Mode::PackOnly,
            b"PackPlus" => Mode::PackPlus,
            _ => return Err(PackError::BadMode(tag)),
        };
        let padding_is_zero = header[8..64].iter().all(|&b| b == 0);
        let count = u64::from_le_bytes(header[64..72].try_into().unwrap());
        let table_len = count
            .checked_mul(ENTRY_SIZE)
            .filter(|&n| n <= len - HEADER_SIZE)
            .ok_or(PackError::BadCount { count })?;
        let mut table = vec![0u8; table_len as usize];
        reader.read_exact(&mut table)?;

        let entries = table
            .chunks_exact(ENTRY_SIZE as usize)
            .map(|raw| {
                let name_field = &raw[..NAME_SIZE];
                let end = name_field.iter().position(|&b| b == 0).unwrap_or(NAME_SIZE);
                let name: String = name_field[..end].iter().map(|&b| char::from(b)).collect();
                let offset = u64::from_le_bytes(raw[128..136].try_into().unwrap());
                let size = u64::from_le_bytes(raw[136..144].try_into().unwrap());
                if offset.checked_add(size).is_none_or(|end| end > len) {
                    return Err(PackError::OutOfRange { name, offset, size });
                }
                Ok(Entry { name, offset, size })
            })
            .collect::<Result<Vec<_>, _>>()?;

        Ok(Pack {
            reader,
            mode,
            entries,
            padding_is_zero,
        })
    }

    /// How the members are stored.
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// The directory, in stored order.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Whether the 56 bytes after the mode tag are zero, as in every
    /// shipped pack.
    pub fn padding_is_zero(&self) -> bool {
        self.padding_is_zero
    }

    /// Reads a member and undoes the mode's transform.
    pub fn read(&mut self, entry: &Entry) -> Result<Vec<u8>, PackError> {
        self.reader.seek(SeekFrom::Start(entry.offset))?;
        let mut data = Vec::new();
        (&mut self.reader).take(entry.size).read_to_end(&mut data)?;
        if data.len() as u64 != entry.size {
            return Err(PackError::OutOfRange {
                name: entry.name.clone(),
                offset: entry.offset,
                size: entry.size,
            });
        }
        self.mode.apply(&mut data);
        Ok(data)
    }
}

/// A member to write: its name and how many bytes it will have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewMember {
    pub name: String,
    pub size: u64,
}

/// Writes a pack in the shipped layout: header, a directory with room for
/// [`TABLE_CAPACITY`] entries (or exactly as many as there are members, if
/// more), then the data in directory order.
///
/// The sizes are given up front so the directory can be written first and
/// the data streamed after it: call [`write_member`](Self::write_member)
/// once per member, in order, then [`finish`](Self::finish).
pub struct PackWriter<W: Write> {
    out: W,
    mode: Mode,
    members: Vec<NewMember>,
    written: usize,
}

impl<W: Write> PackWriter<W> {
    /// Checks the names and writes the header and the directory.
    pub fn new(mut out: W, mode: Mode, members: Vec<NewMember>) -> Result<Self, PackError> {
        let names = members
            .iter()
            .map(|m| encode_name(&m.name))
            .collect::<Result<Vec<_>, _>>()?;
        let count = members.len() as u64;
        let capacity = count.max(TABLE_CAPACITY);
        let mut offset = HEADER_SIZE + capacity * ENTRY_SIZE;

        let mut header = [0u8; HEADER_SIZE as usize];
        header[..8].copy_from_slice(mode.name().as_bytes());
        header[64..72].copy_from_slice(&count.to_le_bytes());
        out.write_all(&header)?;
        for (member, name) in members.iter().zip(&names) {
            let mut raw = [0u8; ENTRY_SIZE as usize];
            raw[..name.len()].copy_from_slice(name);
            raw[128..136].copy_from_slice(&offset.to_le_bytes());
            raw[136..144].copy_from_slice(&member.size.to_le_bytes());
            out.write_all(&raw)?;
            offset = offset.checked_add(member.size).ok_or(PackError::TooLarge)?;
        }
        io::copy(
            &mut io::repeat(0).take((capacity - count) * ENTRY_SIZE),
            &mut out,
        )?;
        Ok(PackWriter {
            out,
            mode,
            members,
            written: 0,
        })
    }

    /// Writes the next member's bytes, which must have the size announced.
    pub fn write_member(&mut self, data: &[u8]) -> Result<(), PackError> {
        let member = self
            .members
            .get(self.written)
            .ok_or(PackError::ExtraMember(self.members.len()))?;
        if data.len() as u64 != member.size {
            return Err(PackError::SizeMismatch {
                name: member.name.clone(),
                expected: member.size,
                actual: data.len() as u64,
            });
        }
        if self.mode == Mode::PackOnly {
            self.out.write_all(data)?;
        } else {
            let mut buffer = [0u8; 1 << 16];
            for chunk in data.chunks(buffer.len()) {
                let part = &mut buffer[..chunk.len()];
                part.copy_from_slice(chunk);
                self.mode.apply(part);
                self.out.write_all(part)?;
            }
        }
        self.written += 1;
        Ok(())
    }

    /// Checks that every member was written, flushes and returns the writer.
    pub fn finish(mut self) -> Result<W, PackError> {
        if self.written != self.members.len() {
            return Err(PackError::MissingMembers {
                written: self.written,
                expected: self.members.len(),
            });
        }
        self.out.flush()?;
        Ok(self.out)
    }
}

/// Encodes a name as Latin-1 for the 128-byte name field.
fn encode_name(name: &str) -> Result<Vec<u8>, PackError> {
    if name.is_empty() || name.contains('\0') {
        return Err(PackError::BadName(name.to_owned()));
    }
    let bytes = name
        .chars()
        .map(|c| u8::try_from(u32::from(c)).ok())
        .collect::<Option<Vec<u8>>>()
        .ok_or_else(|| PackError::NameNotLatin1(name.to_owned()))?;
    if bytes.len() > NAME_SIZE {
        return Err(PackError::NameTooLong(name.to_owned()));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn build(mode: Mode, members: &[(&str, &[u8])]) -> Vec<u8> {
        let list = members
            .iter()
            .map(|(name, data)| NewMember {
                name: (*name).to_owned(),
                size: data.len() as u64,
            })
            .collect();
        let mut writer = PackWriter::new(Vec::new(), mode, list).unwrap();
        for (_, data) in members {
            writer.write_member(data).unwrap();
        }
        writer.finish().unwrap()
    }

    #[test]
    fn round_trip_in_both_modes() {
        let long = "n".repeat(NAME_SIZE);
        let members: &[(&str, &[u8])] = &[
            ("a.ogg", b"OggS data"),
            ("empty.txt", b""),
            ("caf\u{e9}.dsf", &[0, 1, 0xfe, 0xff]),
            (&long, b"x"),
        ];
        for mode in [Mode::PackOnly, Mode::PackPlus] {
            let bytes = build(mode, members);
            let start = HEADER_SIZE + TABLE_CAPACITY * ENTRY_SIZE;
            assert_eq!(bytes.len() as u64, start + 9 + 4 + 1);
            let mut pack = Pack::from_reader(Cursor::new(&bytes)).unwrap();
            assert_eq!(pack.mode(), mode);
            assert!(pack.padding_is_zero());
            assert_eq!(pack.entries()[0].offset, start);
            let entries = pack.entries().to_vec();
            for (entry, (name, data)) in entries.iter().zip(members) {
                assert_eq!(entry.name, *name);
                assert_eq!(pack.read(entry).unwrap(), *data);
            }
            let stored = &bytes[start as usize..start as usize + 9];
            assert_eq!(stored == b"OggS data", mode == Mode::PackOnly);
        }
    }

    #[test]
    fn reads_compact_directories() {
        // Packs written with the data right after the used entries.
        let mut bytes = b"PackPlus".to_vec();
        bytes.resize(64, 0);
        bytes.extend_from_slice(&1u64.to_le_bytes());
        let mut entry = [0u8; 144];
        entry[..3].copy_from_slice(b"a.b");
        entry[128..136].copy_from_slice(&(HEADER_SIZE + ENTRY_SIZE).to_le_bytes());
        entry[136..144].copy_from_slice(&2u64.to_le_bytes());
        bytes.extend_from_slice(&entry);
        bytes.extend_from_slice(&[!b'h', !b'i']);
        let mut pack = Pack::from_reader(Cursor::new(bytes)).unwrap();
        let e = pack.entries()[0].clone();
        assert_eq!(pack.read(&e).unwrap(), b"hi");
    }

    #[test]
    fn rejects_bad_input() {
        assert!(matches!(
            Pack::from_reader(Cursor::new(b"PackNone".repeat(9))),
            Err(PackError::BadMode(_))
        ));
        let mut bytes = b"PackOnly".to_vec();
        bytes.resize(64, 0);
        bytes.extend_from_slice(&u64::MAX.to_le_bytes());
        assert!(matches!(
            Pack::from_reader(Cursor::new(&bytes)),
            Err(PackError::BadCount { .. })
        ));
        bytes.truncate(64);
        bytes.extend_from_slice(&1u64.to_le_bytes());
        let mut entry = [0u8; 144];
        entry[128..136].copy_from_slice(&u64::MAX.to_le_bytes());
        entry[136..144].copy_from_slice(&2u64.to_le_bytes());
        bytes.extend_from_slice(&entry);
        assert!(matches!(
            Pack::from_reader(Cursor::new(&bytes)),
            Err(PackError::OutOfRange { .. })
        ));
        assert!(Pack::from_reader(Cursor::new(b"Pack")).is_err());
    }

    #[test]
    fn writer_checks_names_and_sizes() {
        let new = |name: &str, size| NewMember {
            name: name.to_owned(),
            size,
        };
        for (name, bad) in [
            ("", "BadName"),
            ("a\0b", "BadName"),
            ("日本.png", "NameNotLatin1"),
            (&"n".repeat(NAME_SIZE + 1), "NameTooLong"),
        ] {
            let err = PackWriter::new(Vec::new(), Mode::PackOnly, vec![new(name, 1)])
                .err()
                .unwrap();
            assert!(format!("{err:?}").starts_with(bad), "{name:?}: {err:?}");
        }
        let mut writer =
            PackWriter::new(Vec::new(), Mode::PackPlus, vec![new("a", 2), new("b", 1)]).unwrap();
        assert!(matches!(
            writer.write_member(b"abc"),
            Err(PackError::SizeMismatch { .. })
        ));
        writer.write_member(b"ab").unwrap();
        assert!(matches!(
            writer.finish(),
            Err(PackError::MissingMembers { written: 1, .. })
        ));
        let mut writer = PackWriter::new(Vec::new(), Mode::PackOnly, vec![]).unwrap();
        assert!(matches!(
            writer.write_member(b""),
            Err(PackError::ExtraMember(0))
        ));
    }
}
