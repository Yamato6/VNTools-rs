//! `.bin` packs: a count, a table of 12-byte entries, a block of
//! NUL-terminated Shift-JIS names, then the members' data.

use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::path::Path;

use encoding_rs::SHIFT_JIS;
use thiserror::Error;

/// Bytes before the first entry: member count, size of the name block.
pub const HEADER_SIZE: u64 = 8;
/// Bytes per entry: name offset, data offset, data size.
pub const ENTRY_SIZE: u64 = 12;

#[derive(Debug, Error)]
pub enum PackError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("table of {count} entries and {names} name bytes does not fit in the file")]
    BadTable { count: u32, names: u32 },
    #[error("entry {index}: name offset {offset:#x} lies outside the name block")]
    BadNameOffset { index: usize, offset: u32 },
    #[error("member {name:?} (offset {offset:#x}, {size} bytes) lies outside the file")]
    OutOfRange {
        name: String,
        offset: u64,
        size: u64,
    },
    #[error("name {0:?} is empty or holds a NUL")]
    BadName(String),
    #[error("name {0:?} has a character outside Shift-JIS")]
    NameNotShiftJis(String),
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
    #[error("the pack would pass 4 GiB, the limit of its 32-bit offsets")]
    TooLarge,
    #[error("the name order is not a permutation of the {0} members")]
    BadNameOrder(usize),
}

/// One table entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Member name, decoded from Shift-JIS.
    pub name: String,
    /// Offset of the name in the name block.
    pub name_offset: u32,
    /// Offset of the data from the start of the pack.
    pub offset: u64,
    /// Size of the data in bytes.
    pub size: u64,
}

/// An open `.bin` pack.
pub struct Pack<R> {
    reader: R,
    entries: Vec<Entry>,
}

impl Pack<BufReader<File>> {
    /// Opens a pack file.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, PackError> {
        Pack::from_reader(BufReader::new(File::open(path)?))
    }
}

impl<R: Read + Seek> Pack<R> {
    /// Reads the header, the table and the names, checking that every name
    /// and member lies inside the stream.
    pub fn from_reader(mut reader: R) -> Result<Self, PackError> {
        let len = reader.seek(SeekFrom::End(0))?;
        reader.seek(SeekFrom::Start(0))?;
        let mut header = [0u8; HEADER_SIZE as usize];
        reader.read_exact(&mut header)?;
        let count = u32::from_le_bytes(header[..4].try_into().unwrap());
        let names_size = u32::from_le_bytes(header[4..].try_into().unwrap());
        let table_len = u64::from(count) * ENTRY_SIZE;
        if HEADER_SIZE + table_len + u64::from(names_size) > len {
            return Err(PackError::BadTable {
                count,
                names: names_size,
            });
        }
        let mut table = vec![0u8; table_len as usize];
        reader.read_exact(&mut table)?;
        let mut names = vec![0u8; names_size as usize];
        reader.read_exact(&mut names)?;

        let entries = table
            .chunks_exact(ENTRY_SIZE as usize)
            .enumerate()
            .map(|(index, raw)| {
                let word = |i: usize| u32::from_le_bytes(raw[i..i + 4].try_into().unwrap());
                let name_offset = word(0);
                let rest = names
                    .get(name_offset as usize..)
                    .filter(|rest| !rest.is_empty())
                    .ok_or(PackError::BadNameOffset {
                        index,
                        offset: name_offset,
                    })?;
                let end = rest.iter().position(|&b| b == 0).unwrap_or(rest.len());
                let (name, _) = SHIFT_JIS.decode_without_bom_handling(&rest[..end]);
                let name = name.into_owned();
                let offset = u64::from(word(4));
                let size = u64::from(word(8));
                if offset + size > len {
                    return Err(PackError::OutOfRange { name, offset, size });
                }
                Ok(Entry {
                    name,
                    name_offset,
                    offset,
                    size,
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Pack { reader, entries })
    }

    /// The table, in stored order.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Table indices in the order their names are stored. Every shipped
    /// pack stores them in table order but `graph_bs.bin`, whose table is
    /// in the order of Windows' sort and whose names are in code point order.
    pub fn name_order(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.entries.len()).collect();
        order.sort_by_key(|&i| self.entries[i].name_offset);
        order
    }

    /// Reads a member's data.
    pub fn read(&mut self, entry: &Entry) -> Result<Vec<u8>, PackError> {
        self.read_prefix(entry, entry.size)
    }

    /// Reads at most `limit` bytes from the start of a member's data.
    pub fn read_prefix(&mut self, entry: &Entry, limit: u64) -> Result<Vec<u8>, PackError> {
        let want = entry.size.min(limit);
        self.reader.seek(SeekFrom::Start(entry.offset))?;
        let mut data = Vec::new();
        (&mut self.reader).take(want).read_to_end(&mut data)?;
        if data.len() as u64 != want {
            return Err(PackError::OutOfRange {
                name: entry.name.clone(),
                offset: entry.offset,
                size: entry.size,
            });
        }
        Ok(data)
    }
}

/// What a member holds, from its first bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Ogg,
    Wav,
    /// A `hzc1` container with an NVSG picture.
    Nvsg,
    Png,
    Jpeg,
}

impl Kind {
    /// Recognises a member by its signature.
    pub fn detect(data: &[u8]) -> Option<Kind> {
        [
            (&b"OggS"[..], Kind::Ogg),
            (b"RIFF", Kind::Wav),
            (b"hzc1", Kind::Nvsg),
            (b"\x89PNG", Kind::Png),
            (b"\xff\xd8\xff", Kind::Jpeg),
        ]
        .into_iter()
        .find_map(|(magic, kind)| data.starts_with(magic).then_some(kind))
    }

    /// The extension an extracted member gets (with the dot). NVSG pictures
    /// get none: the engine looks them up by their bare name.
    pub fn extension(self) -> &'static str {
        match self {
            Kind::Ogg => ".ogg",
            Kind::Wav => ".wav",
            Kind::Nvsg => "",
            Kind::Png => ".png",
            Kind::Jpeg => ".jpg",
        }
    }

    /// Short name for listings.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Ogg => "OGG",
            Kind::Wav => "WAV",
            Kind::Nvsg => "NVSG",
            Kind::Png => "PNG",
            Kind::Jpeg => "JPG",
        }
    }
}

/// A member to write: its name and how many bytes it will have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewMember {
    pub name: String,
    pub size: u64,
}

/// Writes a pack in the shipped layout: header, table, the names in member
/// order, then the data in member order with no padding.
///
/// The sizes are given up front so the table can be written first and the
/// data streamed after it: call [`write_member`](Self::write_member) once
/// per member, in order, then [`finish`](Self::finish).
pub struct PackWriter<W: Write> {
    out: W,
    members: Vec<NewMember>,
    written: usize,
}

impl<W: Write> PackWriter<W> {
    /// Checks the names and writes the header, the table and the names, in
    /// table order.
    pub fn new(out: W, members: Vec<NewMember>) -> Result<Self, PackError> {
        let order: Vec<usize> = (0..members.len()).collect();
        Self::with_name_order(out, members, &order)
    }

    /// As [`new`](Self::new), with the names stored in another order: the
    /// table indices as [`Pack::name_order`] gives them.
    pub fn with_name_order(
        mut out: W,
        members: Vec<NewMember>,
        name_order: &[usize],
    ) -> Result<Self, PackError> {
        let mut seen = vec![false; members.len()];
        for &i in name_order {
            if !seen.get(i).is_some_and(|s| !s) {
                return Err(PackError::BadNameOrder(members.len()));
            }
            seen[i] = true;
        }
        if name_order.len() != members.len() {
            return Err(PackError::BadNameOrder(members.len()));
        }
        let names = members
            .iter()
            .map(|m| encode_name(&m.name))
            .collect::<Result<Vec<_>, _>>()?;
        let count = u32::try_from(members.len()).map_err(|_| PackError::TooLarge)?;
        let names_size: usize = names.iter().map(|n| n.len() + 1).sum();
        let names_size = u32::try_from(names_size).map_err(|_| PackError::TooLarge)?;
        let to_u32 = |n: u64| u32::try_from(n).map_err(|_| PackError::TooLarge);

        let mut head = Vec::with_capacity(8 + members.len() * 12);
        head.extend_from_slice(&count.to_le_bytes());
        head.extend_from_slice(&names_size.to_le_bytes());
        let mut name_offsets = vec![0u32; members.len()];
        let mut block = Vec::with_capacity(names_size as usize);
        for &i in name_order {
            name_offsets[i] = block.len() as u32;
            block.extend_from_slice(&names[i]);
            block.push(0);
        }
        let mut offset = HEADER_SIZE + u64::from(count) * ENTRY_SIZE + u64::from(names_size);
        for (member, name_offset) in members.iter().zip(name_offsets) {
            head.extend_from_slice(&name_offset.to_le_bytes());
            head.extend_from_slice(&to_u32(offset)?.to_le_bytes());
            head.extend_from_slice(&to_u32(member.size)?.to_le_bytes());
            offset += member.size;
        }
        if offset > 1 << 32 {
            return Err(PackError::TooLarge);
        }
        head.extend_from_slice(&block);
        out.write_all(&head)?;
        Ok(PackWriter {
            out,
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
        self.out.write_all(data)?;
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

/// Encodes a name as Shift-JIS, without its NUL.
fn encode_name(name: &str) -> Result<Vec<u8>, PackError> {
    if name.is_empty() || name.contains('\0') {
        return Err(PackError::BadName(name.to_owned()));
    }
    let (bytes, _, unmappable) = SHIFT_JIS.encode(name);
    if unmappable {
        return Err(PackError::NameNotShiftJis(name.to_owned()));
    }
    Ok(bytes.into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn build(members: &[(&str, &[u8])]) -> Vec<u8> {
        let list = members
            .iter()
            .map(|(name, data)| NewMember {
                name: (*name).to_owned(),
                size: data.len() as u64,
            })
            .collect();
        let mut writer = PackWriter::new(Vec::new(), list).unwrap();
        for (_, data) in members {
            writer.write_member(data).unwrap();
        }
        writer.finish().unwrap()
    }

    #[test]
    fn round_trip() {
        let members: &[(&str, &[u8])] = &[
            ("01", b"OggS data"),
            ("empty", b""),
            ("CHR_かーくん_基", &[0, 1, 0xfe, 0xff]),
        ];
        let bytes = build(members);
        // 8 header + 36 table + names "01\0", "empty\0" and 15 bytes of
        // Shift-JIS and a NUL.
        let names = 3 + 6 + 16;
        assert_eq!(&bytes[4..8], &(names as u32).to_le_bytes());
        assert_eq!(bytes.len(), 8 + 36 + names + 9 + 4);
        let mut pack = Pack::from_reader(Cursor::new(&bytes)).unwrap();
        let entries = pack.entries().to_vec();
        assert_eq!(entries[0].offset, (8 + 36 + names) as u64);
        for (entry, (name, data)) in entries.iter().zip(members) {
            assert_eq!(entry.name, *name);
            assert_eq!(pack.read(entry).unwrap(), *data);
        }
        assert_eq!(pack.read_prefix(&entries[0], 4).unwrap(), b"OggS");
        assert_eq!(pack.name_order(), [0, 1, 2]);

        // Names stored in another order than the table.
        let list: Vec<NewMember> = entries
            .iter()
            .map(|e| NewMember {
                name: e.name.clone(),
                size: e.size,
            })
            .collect();
        let mut writer = PackWriter::with_name_order(Vec::new(), list.clone(), &[2, 0, 1]).unwrap();
        for (_, data) in members {
            writer.write_member(data).unwrap();
        }
        let other = writer.finish().unwrap();
        assert_eq!(other.len(), bytes.len());
        let mut pack = Pack::from_reader(Cursor::new(&other)).unwrap();
        assert_eq!(pack.name_order(), [2, 0, 1]);
        assert_eq!(pack.entries()[2].name_offset, 0);
        let e = pack.entries()[2].clone();
        assert_eq!(
            (e.name.as_str(), pack.read(&e).unwrap()),
            (members[2].0, members[2].1.to_vec())
        );
        for bad in [&[0, 1][..], &[0, 1, 1], &[0, 1, 3]] {
            assert!(matches!(
                PackWriter::with_name_order(Vec::new(), list.clone(), bad),
                Err(PackError::BadNameOrder(3))
            ));
        }
        assert_eq!(Kind::detect(b"OggS data"), Some(Kind::Ogg));
        assert_eq!(Kind::detect(b"hzc1"), Some(Kind::Nvsg));
        assert_eq!(Kind::detect(b"xx"), None);
    }

    #[test]
    fn rejects_bad_input() {
        let mut bytes = 1u32.to_le_bytes().to_vec();
        bytes.extend_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(
            Pack::from_reader(Cursor::new(&bytes)),
            Err(PackError::BadTable { .. })
        ));
        // One entry whose name offset is past the 2-byte name block.
        let mut bytes = 1u32.to_le_bytes().to_vec();
        bytes.extend_from_slice(&2u32.to_le_bytes());
        for word in [2u32, 22, 0] {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        bytes.extend_from_slice(b"a\0");
        assert!(matches!(
            Pack::from_reader(Cursor::new(&bytes)),
            Err(PackError::BadNameOffset { index: 0, .. })
        ));
        // Data past the end.
        bytes[8..12].copy_from_slice(&0u32.to_le_bytes());
        bytes[16..20].copy_from_slice(&1u32.to_le_bytes());
        assert!(matches!(
            Pack::from_reader(Cursor::new(&bytes)),
            Err(PackError::OutOfRange { .. })
        ));
        assert!(Pack::from_reader(Cursor::new(b"bin")).is_err());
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
            ("caf\u{e9}", "NameNotShiftJis"),
        ] {
            let err = PackWriter::new(Vec::new(), vec![new(name, 1)])
                .err()
                .unwrap();
            assert!(format!("{err:?}").starts_with(bad), "{name:?}: {err:?}");
        }
        assert!(matches!(
            PackWriter::new(Vec::new(), vec![new("a", 1 << 32)]),
            Err(PackError::TooLarge)
        ));
        let mut writer = PackWriter::new(Vec::new(), vec![new("a", 2), new("b", 1)]).unwrap();
        assert!(matches!(
            writer.write_member(b"abc"),
            Err(PackError::SizeMismatch { .. })
        ));
        writer.write_member(b"ab").unwrap();
        assert!(matches!(
            writer.finish(),
            Err(PackError::MissingMembers { written: 1, .. })
        ));
        let mut writer = PackWriter::new(Vec::new(), vec![]).unwrap();
        assert!(matches!(
            writer.write_member(b""),
            Err(PackError::ExtraMember(0))
        ));
    }
}
