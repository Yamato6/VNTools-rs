//! `.DAT` pack archives (`GRAPHIC.DAT`, `SCRIPT.DAT`, `SOUND.DAT`).
//!
//! Reversed from `GCPackFileIndex::OpenPackFile` (`0x4178f0`) and
//! `GCPackFile::Find` (`0x417440`). Everything is counted in 512-byte
//! sectors:
//!
//! ```text
//! sector 0 ..  index (index_sectors * 512 bytes)
//!     0x000  u32       index_sectors (also the first data sector)
//!     0x004  u32[255]  bucket table: word k = byte offset of the first entry
//!                      whose key byte 0 is >= k
//!     0x400  entry[]   16 bytes each, sorted by key:
//!                        key[12]  encoded name (see `encode_key`)
//!                        u32      first sector of the member
//!            sentinel  key = FF x 12, sector = end of the pack
//! then       members, each starting on a sector boundary
//! ```
//!
//! A member's size is the distance to the next entry's sector, so it is
//! rounded up to 512 bytes; the formats inside carry their exact length.
//! Members are stored as is (no compression or encryption at this level).

use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use thiserror::Error;

/// Size of a sector, the unit of every offset in a pack.
pub const SECTOR_SIZE: u64 = 512;
/// Size of one index entry.
pub const ENTRY_SIZE: usize = 16;
/// Size of an encoded key (12 name characters + 4 extension characters).
pub const KEY_SIZE: usize = 12;
/// Byte offset of the first entry (after the bucket table).
pub const ENTRIES_OFFSET: usize = 0x400;
/// Characters kept from the base name.
pub const NAME_CHARS: usize = 12;
/// Characters kept from the extension.
pub const EXT_CHARS: usize = 4;
/// Key of the sentinel entry that closes the index.
pub const SENTINEL_KEY: [u8; KEY_SIZE] = [0xFF; KEY_SIZE];
/// Upper bound for the index, far above any shipped pack
/// (SOUND.DAT uses 140 sectors).
const MAX_INDEX_SECTORS: u32 = 0x1_0000;

/// Errors produced while reading a pack.
#[derive(Debug, Error)]
pub enum PackError {
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("index of {0} sectors is too small or too large")]
    BadIndexSize(u32),
    #[error("index of {sectors} sectors does not fit in a {file_size}-byte file")]
    IndexOutOfBounds { sectors: u32, file_size: u64 },
    #[error("index has no sentinel entry")]
    NoSentinel,
    #[error("entry {index} ({name:?}) starts before the data or after the next entry")]
    BadEntryOrder { index: usize, name: String },
    #[error("sentinel sector {sector} points past the end of a {file_size}-byte file")]
    SentinelOutOfBounds { sector: u32, file_size: u64 },
}

/// One member of a pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// File name rebuilt from the key, e.g. `START.OBJ`.
    pub name: String,
    /// The encoded 12-byte key as stored in the index.
    pub key: [u8; KEY_SIZE],
    /// Offset of the member from the start of the pack.
    pub offset: u64,
    /// Size of the member, rounded up to whole sectors.
    pub size: u64,
}

/// Maps a name character to the 6-bit code the engine stores
/// (`(c - 0x20) & 0x3F`). Only `0x20..=0x5F` survive the round trip, so
/// lowercase letters collide with other codes; shipped names are uppercase.
fn char_code(c: u8) -> u8 {
    c.wrapping_sub(0x20) & 0x3F
}

/// Packs four 6-bit codes into three bytes, big-endian.
fn pack_group(codes: &[u8]) -> [u8; 3] {
    let v = codes
        .iter()
        .fold(0u32, |acc, &c| (acc << 6) | u32::from(c & 0x3F));
    [(v >> 16) as u8, (v >> 8) as u8, v as u8]
}

/// Builds the 12-byte key `GCPackFile::Find` searches for.
///
/// The base name (up to the first `.`, at most 12 characters) and the
/// extension (at most 4 characters) are mapped with `(c - 0x20) & 0x3F`,
/// padded with code 0, and packed four codes per 24-bit big-endian group:
/// three groups for the name, one for the extension. Characters beyond the
/// limits are dropped, as in the engine.
pub fn encode_key(name: &str) -> [u8; KEY_SIZE] {
    let bytes = name.as_bytes();
    let dot = bytes.iter().position(|&b| b == b'.');
    let base = &bytes[..dot.unwrap_or(bytes.len())];
    let ext = dot.map_or(&[][..], |d| &bytes[d + 1..]);

    let mut codes = [0u8; NAME_CHARS + EXT_CHARS];
    for (slot, &c) in codes[..NAME_CHARS].iter_mut().zip(base) {
        *slot = char_code(c);
    }
    for (slot, &c) in codes[NAME_CHARS..].iter_mut().zip(ext) {
        *slot = char_code(c);
    }
    let mut key = [0u8; KEY_SIZE];
    for (out, group) in key.chunks_exact_mut(3).zip(codes.chunks_exact(4)) {
        out.copy_from_slice(&pack_group(group));
    }
    key
}

/// Rebuilds a file name from a key. Code 0 (a space) is treated as padding,
/// which is safe because shipped names contain no spaces.
pub fn decode_key(key: &[u8; KEY_SIZE]) -> String {
    let mut codes = [0u8; NAME_CHARS + EXT_CHARS];
    for (group, out) in key.chunks_exact(3).zip(codes.chunks_exact_mut(4)) {
        let v = (u32::from(group[0]) << 16) | (u32::from(group[1]) << 8) | u32::from(group[2]);
        for (i, slot) in out.iter_mut().enumerate() {
            *slot = ((v >> (18 - 6 * i)) & 0x3F) as u8;
        }
    }
    let text = |codes: &[u8]| -> String {
        codes
            .iter()
            .filter(|&&c| c != 0)
            .map(|&c| char::from(c + 0x20))
            .collect()
    };
    let base = text(&codes[..NAME_CHARS]);
    let ext = text(&codes[NAME_CHARS..]);
    if ext.is_empty() {
        base
    } else {
        format!("{base}.{ext}")
    }
}

/// An open pack archive.
#[derive(Debug)]
pub struct Pack<R> {
    reader: R,
    index_sectors: u32,
    buckets: Vec<u32>,
    entries: Vec<Entry>,
}

impl Pack<BufReader<File>> {
    /// Opens the pack at `path`.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, PackError> {
        Self::from_reader(BufReader::new(File::open(path)?))
    }
}

impl<R: Read + Seek> Pack<R> {
    /// Reads the index from `reader`.
    pub fn from_reader(mut reader: R) -> Result<Self, PackError> {
        let file_size = reader.seek(SeekFrom::End(0))?;
        reader.seek(SeekFrom::Start(0))?;

        let mut word = [0u8; 4];
        reader.read_exact(&mut word)?;
        let index_sectors = u32::from_le_bytes(word);
        let index_len = u64::from(index_sectors) * SECTOR_SIZE;
        if index_len < (ENTRIES_OFFSET + ENTRY_SIZE) as u64 || index_sectors > MAX_INDEX_SECTORS {
            return Err(PackError::BadIndexSize(index_sectors));
        }
        if index_len > file_size {
            return Err(PackError::IndexOutOfBounds {
                sectors: index_sectors,
                file_size,
            });
        }

        let mut index = vec![0u8; index_len as usize];
        reader.seek(SeekFrom::Start(0))?;
        reader.read_exact(&mut index)?;

        let read_u32 =
            |i: usize| u32::from_le_bytes([index[i], index[i + 1], index[i + 2], index[i + 3]]);
        let buckets = (1..256).map(|k| read_u32(k * 4)).collect();

        let mut raw = Vec::new();
        let mut sentinel = None;
        for chunk in index[ENTRIES_OFFSET..].chunks_exact(ENTRY_SIZE) {
            let key: [u8; KEY_SIZE] = chunk[..KEY_SIZE].try_into().expect("12-byte slice");
            let sector = u32::from_le_bytes(chunk[KEY_SIZE..].try_into().expect("4-byte slice"));
            if key == SENTINEL_KEY {
                sentinel = Some(sector);
                break;
            }
            raw.push((key, sector));
        }
        let end_sector = sentinel.ok_or(PackError::NoSentinel)?;
        if u64::from(end_sector) * SECTOR_SIZE > file_size {
            return Err(PackError::SentinelOutOfBounds {
                sector: end_sector,
                file_size,
            });
        }

        let mut entries = Vec::with_capacity(raw.len());
        for (index, &(key, sector)) in raw.iter().enumerate() {
            let next = raw.get(index + 1).map_or(end_sector, |&(_, s)| s);
            if sector < index_sectors || next < sector {
                return Err(PackError::BadEntryOrder {
                    index,
                    name: decode_key(&key),
                });
            }
            entries.push(Entry {
                name: decode_key(&key),
                key,
                offset: u64::from(sector) * SECTOR_SIZE,
                size: u64::from(next - sector) * SECTOR_SIZE,
            });
        }

        Ok(Self {
            reader,
            index_sectors,
            buckets,
            entries,
        })
    }

    /// Size of the index in sectors (word 0 of the pack).
    pub fn index_sectors(&self) -> u32 {
        self.index_sectors
    }

    /// The bucket table: element `k - 1` is word `k` of the header.
    pub fn buckets(&self) -> &[u32] {
        &self.buckets
    }

    /// All members, in index order.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Finds a member by encoded key, like the engine, after converting
    /// `name` to ASCII uppercase (the engine itself is case-sensitive, but
    /// every shipped name is uppercase). Characters past the 12 + 4 limits
    /// do not matter.
    pub fn find(&self, name: &str) -> Option<&Entry> {
        let key = encode_key(&name.to_ascii_uppercase());
        self.entries.iter().find(|e| e.key == key)
    }

    /// Reads a member (padded to whole sectors).
    pub fn read(&mut self, entry: &Entry) -> Result<Vec<u8>, PackError> {
        let mut buf = vec![0u8; entry.size as usize];
        self.reader.seek(SeekFrom::Start(entry.offset))?;
        self.reader.read_exact(&mut buf)?;
        Ok(buf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn key_matches_shipped_index() {
        // First entries of SCRIPT.DAT and SOUND.DAT.
        let bgmmode = [
            0x8a, 0x7b, 0x6d, 0xbe, 0x49, 0x40, 0, 0, 0, 0xbe, 0x2a, 0x80,
        ];
        assert_eq!(encode_key("BGMMODE.OBJ"), bgmmode);
        assert_eq!(decode_key(&bgmmode), "BGMMODE.OBJ");
        assert_eq!(decode_key(&encode_key("C011_000.ADP4")), "C011_000.ADP4");
        assert_ne!(encode_key("start.obj"), encode_key("START.OBJ"));
    }

    #[test]
    fn long_names_are_truncated() {
        assert_eq!(
            decode_key(&encode_key("ABCDEFGHIJKLMNOP.EXTRA")),
            "ABCDEFGHIJKL.EXTR"
        );
    }

    /// Builds a pack with the given members, one sector each.
    fn sample(names: &[&str]) -> Vec<u8> {
        let mut keys: Vec<_> = names.iter().map(|n| (encode_key(n), *n)).collect();
        keys.sort();
        let index_sectors = 3u32;
        let mut file = vec![0u8; index_sectors as usize * SECTOR_SIZE as usize];
        file[..4].copy_from_slice(&index_sectors.to_le_bytes());
        for k in 1..256 {
            let first = keys.iter().position(|(key, _)| usize::from(key[0]) >= k);
            let offset = ENTRIES_OFFSET + first.unwrap_or(keys.len()) * ENTRY_SIZE;
            file[k * 4..k * 4 + 4].copy_from_slice(&(offset as u32).to_le_bytes());
        }
        let mut pos = ENTRIES_OFFSET;
        for (i, (key, _)) in keys.iter().enumerate() {
            file[pos..pos + KEY_SIZE].copy_from_slice(key);
            let sector = index_sectors + i as u32;
            file[pos + KEY_SIZE..pos + ENTRY_SIZE].copy_from_slice(&sector.to_le_bytes());
            pos += ENTRY_SIZE;
        }
        file[pos..pos + KEY_SIZE].copy_from_slice(&SENTINEL_KEY);
        let end = index_sectors + keys.len() as u32;
        file[pos + KEY_SIZE..pos + ENTRY_SIZE].copy_from_slice(&end.to_le_bytes());
        for (_, name) in &keys {
            let mut sector = vec![0u8; SECTOR_SIZE as usize];
            sector[..name.len()].copy_from_slice(name.as_bytes());
            file.extend_from_slice(&sector);
        }
        file
    }

    #[test]
    fn reads_index_and_members() {
        let mut pack = Pack::from_reader(Cursor::new(sample(&["START.OBJ", "1127.BGD"]))).unwrap();
        assert_eq!(pack.index_sectors(), 3);
        assert_eq!(pack.entries().len(), 2);
        let entry = pack.find("start.obj").unwrap().clone();
        assert_eq!(entry.name, "START.OBJ");
        assert_eq!(entry.size, SECTOR_SIZE);
        let data = pack.read(&entry).unwrap();
        assert!(data.starts_with(b"START.OBJ"));
        assert!(pack.find("MISSING.OBJ").is_none());
    }

    #[test]
    fn rejects_missing_sentinel() {
        let mut file = sample(&["A.OBJ"]);
        let pos = ENTRIES_OFFSET + ENTRY_SIZE;
        file[pos..pos + KEY_SIZE].fill(0);
        // Without a sentinel every remaining slot parses as an entry until
        // the index ends; there is none, so the reader must refuse.
        for chunk in file[ENTRIES_OFFSET + ENTRY_SIZE..3 * 512].chunks_exact_mut(ENTRY_SIZE) {
            chunk.fill(0);
        }
        assert!(matches!(
            Pack::from_reader(Cursor::new(file)),
            Err(PackError::NoSentinel)
        ));
    }

    #[test]
    fn rejects_bad_index_size() {
        let mut file = sample(&["A.OBJ"]);
        file[..4].copy_from_slice(&1u32.to_le_bytes());
        assert!(matches!(
            Pack::from_reader(Cursor::new(file)),
            Err(PackError::BadIndexSize(1))
        ));
        assert!(matches!(
            Pack::from_reader(Cursor::new(vec![0u8; 2])),
            Err(PackError::Io(_))
        ));
    }

    #[test]
    fn rejects_sentinel_past_end() {
        let mut file = sample(&["A.OBJ"]);
        let pos = ENTRIES_OFFSET + ENTRY_SIZE + KEY_SIZE;
        file[pos..pos + 4].copy_from_slice(&1000u32.to_le_bytes());
        assert!(matches!(
            Pack::from_reader(Cursor::new(file)),
            Err(PackError::SentinelOutOfBounds { .. })
        ));
    }
}
