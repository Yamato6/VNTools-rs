//! `.CMP` pack archives (`SCRIPT.cmp`, `BGDATA.CMP`, `VDATA.cmp`, ...).
//!
//! Reversed from `FileSystem.mod`: `FUN_100013d0` opens a pack and reads its
//! index, `FUN_100016c0` looks a member up, `FUN_10004c00`/`FUN_10004cb0`
//! read one. Each pack starts with a small UPX-packed Win32 DLL (a Delphi
//! stub the engine never runs; the data always starts at `0x6400` in the
//! shipped packs). The engine reads only from the end:
//!
//! ```text
//! members    stored back to back, at absolute offsets
//! index      u32  unpacked size of the index
//!            ...  LZ stream (see `lz`) XORed with KEY[i % 16]
//! footer     4    "PACK" XORed with KEY[0..4]
//!            u32  offset of the index
//! ```
//!
//! The unpacked index is a list of variable-size entries:
//!
//! ```text
//! +0  u32   offset of the member from the start of the pack
//! +4  u8    name length in UTF-16 units (0 ends the list)
//! +5  u8    flags; bit 0 = compressed
//! +6  u32   version of a script of Summer Radish Vacation!!; 0 in every
//!           other entry, where nothing reads it
//! +10 u16[] name, UTF-16LE, no terminator
//! ```
//!
//! The closing entry (length 0) holds the index offset, which is the end of
//! the last member, so a member's stored size is the distance to the next
//! entry. A compressed member is a `u32` unpacked size followed by an LZ
//! stream (no XOR).
//!
//! The engine opens packs with case folding on (`FUN_10001340(this, 1)`), so
//! names compare after mapping `a..=z` to uppercase. It also looks for patch
//! packs `<NAME>000.CMP` to `<NAME>099.CMP` (or `.COM`) next to the main one
//! and searches them first; none ship with this game.

use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::path::Path;

use thiserror::Error;

use crate::lz::{self, LzError};

/// The 16-byte XOR key of indexes and footers: a `"Binary"` resource of
/// `Splash.dll` (file offset `0x17fa8`), which `MainSystem.exe` reads in
/// `FUN_004010c0` and sends to `FileSystem.mod` (`FUN_004032e0`, message
/// `0x19`; stored by `FUN_100013a0`).
pub const KEY: [u8; 16] = [
    0x0f, 0x25, 0x3e, 0x5c, 0x2a, 0x4b, 0x77, 0x90, 0x05, 0x8a, 0x8e, 0x46, 0xeb, 0x3d, 0x11, 0x43,
];
/// Footer magic once the key is removed.
pub const MAGIC: [u8; 4] = *b"PACK";
/// Size of the footer.
pub const FOOTER_SIZE: u64 = 8;
/// Size of an entry without its name.
pub const ENTRY_HEADER_SIZE: usize = 10;
/// Entry flag: the member is LZ-compressed.
pub const FLAG_COMPRESSED: u8 = 1;
/// Where the data starts in every shipped pack (after the DLL stub).
pub const DATA_OFFSET: u64 = 0x6400;
/// Upper bound for an unpacked index (VDATA.cmp's is 880 248 bytes).
const MAX_INDEX_SIZE: u32 = 64 << 20;
/// Upper bound for an unpacked member (the largest is far below this).
const MAX_MEMBER_SIZE: u32 = 256 << 20;

/// Errors produced while reading a pack.
#[derive(Debug, Error)]
pub enum PackError {
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("file is too small to hold a footer")]
    TooSmall,
    #[error("footer magic {0:02x?} is not \"PACK\"")]
    BadMagic([u8; 4]),
    #[error("index offset {offset:#x} is outside a {file_size}-byte file")]
    IndexOutOfBounds { offset: u32, file_size: u64 },
    #[error("unpacked size {0} is too large")]
    TooLarge(u32),
    #[error("LZ stream: {0}")]
    Lz(#[from] LzError),
    #[error("index entry at {0:#x} is cut short")]
    TruncatedEntry(usize),
    #[error("index has no closing entry")]
    NoEnd,
    #[error("entry {index} ({name:?}) starts after the next entry")]
    BadEntryOrder { index: usize, name: String },
    #[error("member {name:?} is too short to hold its unpacked size")]
    TruncatedMember { name: String },
}

/// One member of a pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// File name as stored, e.g. `718se.scr`.
    pub name: String,
    /// Offset of the stored member from the start of the pack.
    pub offset: u64,
    /// Stored size (compressed size for compressed members).
    pub size: u64,
    /// Raw flags byte; bit 0 is [`FLAG_COMPRESSED`].
    pub flags: u8,
    /// The word at entry `+6`: 0 in 妹でいこう！, the version `0x0200000n`
    /// (n = 0..=3), which its saves repeat, on every script of Summer
    /// Radish Vacation!!.
    pub reserved: u32,
}

impl Entry {
    /// Whether the member is LZ-compressed.
    pub fn is_compressed(&self) -> bool {
        self.flags & FLAG_COMPRESSED != 0
    }
}

/// Uppercases `a..=z` only, as the engine's lookups do.
fn fold(name: &str) -> String {
    name.chars().map(|c| c.to_ascii_uppercase()).collect()
}

/// An open pack archive.
#[derive(Debug)]
pub struct Pack<R> {
    reader: R,
    index_offset: u64,
    entries: Vec<Entry>,
}

impl Pack<BufReader<File>> {
    /// Opens the pack at `path`.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, PackError> {
        Self::from_reader(BufReader::new(File::open(path)?))
    }
}

fn xor_key(data: &mut [u8]) {
    for (i, b) in data.iter_mut().enumerate() {
        *b ^= KEY[i % KEY.len()];
    }
}

/// Parses an unpacked index. `end` is the index offset, which closes the
/// last member.
pub fn parse_index(raw: &[u8], end: u64) -> Result<Vec<Entry>, PackError> {
    let mut entries: Vec<Entry> = Vec::new();
    let mut p = 0;
    loop {
        let head = raw.get(p..p + ENTRY_HEADER_SIZE).ok_or(if p >= raw.len() {
            PackError::NoEnd
        } else {
            PackError::TruncatedEntry(p)
        })?;
        let offset = u64::from(u32::from_le_bytes(head[0..4].try_into().unwrap()));
        let len = usize::from(head[4]);
        let flags = head[5];
        let reserved = u32::from_le_bytes(head[6..10].try_into().unwrap());
        // Close the previous member.
        let count = entries.len();
        if let Some(prev) = entries.last_mut() {
            if offset < prev.offset {
                return Err(PackError::BadEntryOrder {
                    index: count - 1,
                    name: prev.name.clone(),
                });
            }
            prev.size = offset - prev.offset;
        }
        if len == 0 {
            // The engine sizes members from the next entry's offset
            // (`FUN_10001ab0`), so only check that the end fits.
            if offset > end {
                return Err(PackError::BadEntryOrder {
                    index: entries.len(),
                    name: String::new(),
                });
            }
            return Ok(entries);
        }
        let name_bytes = raw
            .get(p + ENTRY_HEADER_SIZE..p + ENTRY_HEADER_SIZE + 2 * len)
            .ok_or(PackError::TruncatedEntry(p))?;
        let units: Vec<u16> = name_bytes
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        entries.push(Entry {
            name: String::from_utf16_lossy(&units),
            offset,
            size: 0,
            flags,
            reserved,
        });
        p += ENTRY_HEADER_SIZE + 2 * len;
    }
}

impl<R: Read + Seek> Pack<R> {
    /// Reads the footer and index from `reader`.
    pub fn from_reader(mut reader: R) -> Result<Self, PackError> {
        let file_size = reader.seek(SeekFrom::End(0))?;
        if file_size < FOOTER_SIZE {
            return Err(PackError::TooSmall);
        }
        let mut footer = [0u8; FOOTER_SIZE as usize];
        reader.seek(SeekFrom::Start(file_size - FOOTER_SIZE))?;
        reader.read_exact(&mut footer)?;
        let mut magic: [u8; 4] = footer[..4].try_into().unwrap();
        xor_key(&mut magic);
        if magic != MAGIC {
            return Err(PackError::BadMagic(magic));
        }
        let index_offset = u32::from_le_bytes(footer[4..].try_into().unwrap());
        let index_start = u64::from(index_offset);
        if index_start + 4 > file_size - FOOTER_SIZE {
            return Err(PackError::IndexOutOfBounds {
                offset: index_offset,
                file_size,
            });
        }

        reader.seek(SeekFrom::Start(index_start))?;
        let mut word = [0u8; 4];
        reader.read_exact(&mut word)?;
        let size = u32::from_le_bytes(word);
        if size > MAX_INDEX_SIZE {
            return Err(PackError::TooLarge(size));
        }
        let mut packed = vec![0u8; (file_size - FOOTER_SIZE - index_start - 4) as usize];
        reader.read_exact(&mut packed)?;
        xor_key(&mut packed);
        let (raw, _) = lz::decompress(&packed, size as usize)?;
        let entries = parse_index(&raw, index_start)?;

        Ok(Self {
            reader,
            index_offset: index_start,
            entries,
        })
    }

    /// Offset of the index, which is also the end of the member data.
    pub fn index_offset(&self) -> u64 {
        self.index_offset
    }

    /// All members, in index order.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Finds a member by name, ignoring ASCII case like the engine.
    pub fn find(&self, name: &str) -> Option<&Entry> {
        let key = fold(name);
        self.entries.iter().find(|e| fold(&e.name) == key)
    }

    /// Reads a member as stored (still compressed if it is).
    pub fn read_raw(&mut self, entry: &Entry) -> Result<Vec<u8>, PackError> {
        let mut buf = vec![0u8; entry.size as usize];
        self.reader.seek(SeekFrom::Start(entry.offset))?;
        self.reader.read_exact(&mut buf)?;
        Ok(buf)
    }

    /// Reads a member and unpacks it if it is compressed.
    pub fn read(&mut self, entry: &Entry) -> Result<Vec<u8>, PackError> {
        let raw = self.read_raw(entry)?;
        if !entry.is_compressed() {
            return Ok(raw);
        }
        unpack_member(&raw).map_err(|e| match e {
            PackError::TruncatedMember { .. } => PackError::TruncatedMember {
                name: entry.name.clone(),
            },
            e => e,
        })
    }
}

/// Unpacks a compressed member (`u32` size + LZ stream).
pub fn unpack_member(raw: &[u8]) -> Result<Vec<u8>, PackError> {
    let size = raw
        .get(..4)
        .map(|w| u32::from_le_bytes(w.try_into().unwrap()))
        .ok_or(PackError::TruncatedMember {
            name: String::new(),
        })?;
    if size > MAX_MEMBER_SIZE {
        return Err(PackError::TooLarge(size));
    }
    Ok(lz::decompress(&raw[4..], size as usize)?.0)
}

/// A member to store with [`write`].
#[derive(Debug, Clone)]
pub struct NewMember<'a> {
    pub name: &'a str,
    pub data: &'a [u8],
    /// Store the member LZ-compressed.
    pub compress: bool,
    /// The word at entry `+6` ([`Entry::reserved`]); 0 for a new member.
    pub reserved: u32,
}

/// Writes a pack the engine can read. `stub` is placed before the members
/// (the shipped packs carry a `0x6400`-byte DLL there; an empty stub works
/// for this crate's reader). Returns the bytes written.
pub fn write<W: Write>(
    out: &mut W,
    stub: &[u8],
    members: &[NewMember<'_>],
) -> Result<u64, PackError> {
    let mut pos = stub.len() as u64;
    out.write_all(stub)?;
    let mut index = Vec::new();
    for m in members {
        let stored = if m.compress {
            let mut v = (m.data.len() as u32).to_le_bytes().to_vec();
            v.extend_from_slice(&lz::compress(m.data));
            v
        } else {
            m.data.to_vec()
        };
        let units: Vec<u16> = m.name.encode_utf16().collect();
        index.extend_from_slice(&(pos as u32).to_le_bytes());
        index.push(units.len() as u8);
        index.push(if m.compress { FLAG_COMPRESSED } else { 0 });
        index.extend_from_slice(&m.reserved.to_le_bytes());
        for u in units {
            index.extend_from_slice(&u.to_le_bytes());
        }
        out.write_all(&stored)?;
        pos += stored.len() as u64;
    }
    index.extend_from_slice(&(pos as u32).to_le_bytes());
    index.extend_from_slice(&[0; 6]);
    let index_offset = pos;
    out.write_all(&(index.len() as u32).to_le_bytes())?;
    let mut packed = lz::compress(&index);
    xor_key(&mut packed);
    out.write_all(&packed)?;
    let mut magic = MAGIC;
    xor_key(&mut magic);
    out.write_all(&magic)?;
    out.write_all(&(index_offset as u32).to_le_bytes())?;
    Ok(index_offset + 4 + packed.len() as u64 + FOOTER_SIZE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn write_then_read() {
        let a = b"hello hello hello hello".repeat(50);
        let members = [
            NewMember {
                name: "718se.scr",
                data: &a,
                compress: true,
                reserved: 0x0200_0001,
            },
            NewMember {
                name: "M07.ogg",
                data: b"OggS",
                compress: false,
                reserved: 0,
            },
        ];
        let mut buf = Vec::new();
        let len = write(&mut buf, &[0x4d, 0x5a], &members).unwrap();
        assert_eq!(len, buf.len() as u64);
        let mut pack = Pack::from_reader(Cursor::new(buf)).unwrap();
        assert_eq!(pack.entries().len(), 2);
        let e = pack.find("718SE.SCR").unwrap().clone();
        assert!(e.is_compressed());
        assert_eq!(e.reserved, 0x0200_0001);
        assert_eq!(pack.read(&e).unwrap(), a);
        let e = pack.entries()[1].clone();
        assert_eq!((e.offset, e.size), (2 + pack.entries()[0].size, 4));
        assert_eq!(pack.read(&e).unwrap(), b"OggS");
    }

    #[test]
    fn rejects_garbage() {
        assert!(matches!(
            Pack::from_reader(Cursor::new(vec![0u8; 4])),
            Err(PackError::TooSmall)
        ));
        assert!(matches!(
            Pack::from_reader(Cursor::new(vec![0u8; 64])),
            Err(PackError::BadMagic(_))
        ));
    }
}
