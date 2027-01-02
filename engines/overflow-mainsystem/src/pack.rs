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
//!            ...  LZ stream (see `lz`) XORed with key[i % 16]
//! footer     4    "PACK" XORed with key[0..4]
//!            u32  offset of the index
//! ```
//!
//! The 16-byte key depends on the game ([`KEYS`]); [`Pack`] finds it by
//! trying each known key on the footer.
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
//! names compare after mapping `a..=z` to uppercase. It also opens patch
//! packs `<NAME>099.CMP` down to `<NAME>000.CMP` (or `.COM`) next to the main
//! one and searches them first ([`PackGroup`]), leaving out any that does
//! not open. Summer Radish 2 ships real ones; LOST-M ships a
//! `VOICE000.cmp` that is only the DLL stub, with no index or footer.

use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use thiserror::Error;

use crate::lz::{self, LzError};

/// A 16-byte XOR key of indexes and footers.
pub type Key = [u8; 16];

/// The key of 妹でいこう！ and Summer Radish Vacation!!: a `"Binary"`
/// resource of `Splash.dll` (file offset `0x17fa8`), which `MainSystem.exe`
/// reads in `FUN_004010c0` and sends to `FileSystem.mod` (`FUN_004032e0`,
/// message `0x19`; stored by `FUN_100013a0`). Summer Radish Vacation!!
/// keeps the same bytes as `BINARY` resource 105 of `SummerRadish.exe`.
pub const KEY: Key = [
    0x0f, 0x25, 0x3e, 0x5c, 0x2a, 0x4b, 0x77, 0x90, 0x05, 0x8a, 0x8e, 0x46, 0xeb, 0x3d, 0x11, 0x43,
];
/// The key of Summer Radish 2: `BINARY` resource 110 of
/// `SummerRadish2.exe` (file offset `0x181a0`), whose id the loader passes
/// to `MainSystem`; `MainSystem.dll` loads it in `MainSystem_CreateWindow`
/// (`0x100010e0`) and sends it as message `0x19` (`0x100031d0`).
pub const KEY_SUMMER_RADISH2: Key = [
    0x6c, 0x14, 0xf2, 0x03, 0xe3, 0x62, 0x32, 0xac, 0x03, 0x04, 0xac, 0xf2, 0xd3, 0x84, 0xf8, 0xca,
];
/// The key of LOST-M: `BINARY` resource 109 of `Lost-M.exe`, at the same
/// file offset as Summer Radish 2's (`0x181a0`).
pub const KEY_LOST_M: Key = [
    0x67, 0xd8, 0x16, 0x28, 0x21, 0x05, 0x50, 0x0a, 0x6c, 0xc3, 0x89, 0x71, 0xdb, 0x5c, 0x03, 0xce,
];
/// Every known key, in the order [`Pack`] tries them.
pub const KEYS: [Key; 3] = [KEY, KEY_SUMMER_RADISH2, KEY_LOST_M];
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
    #[error("footer magic {0:02x?} is not \"PACK\" under any known key")]
    BadMagic([u8; 4]),
    /// A `0x6400`-byte file starting `MZ` with no footer: the DLL stub
    /// alone (LOST-M's `VOICE000.cmp`).
    #[error("only the DLL stub: no members, index or footer (the engine skips such a patch pack)")]
    StubOnly,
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

/// File names for the members of one pack, in index order: the stored name,
/// except that a name already used (ignoring case) gets the member's `+6`
/// word before its extension, as `CGMODE.v00000001.INI` (the `.v%08X` form
/// the saves use). The first member of a name is the one the engine opens by
/// name. A name still taken after that also gets `.2`, `.3`, ...
pub fn file_names(entries: &[Entry]) -> Vec<String> {
    let mut taken = std::collections::HashSet::new();
    entries
        .iter()
        .map(|e| {
            if taken.insert(fold(&e.name)) {
                return e.name.clone();
            }
            let (stem, ext) = match e.name.rsplit_once('.') {
                Some((stem, ext)) if !ext.contains('/') => (stem, format!(".{ext}")),
                _ => (e.name.as_str(), String::new()),
            };
            let base = format!("{stem}.v{:08X}", e.reserved);
            let mut name = format!("{base}{ext}");
            let mut n = 2;
            while !taken.insert(fold(&name)) {
                name = format!("{base}.{n}{ext}");
                n += 1;
            }
            name
        })
        .collect()
}

/// Uppercases `a..=z` only, as the engine's lookups do.
fn fold(name: &str) -> String {
    name.chars().map(|c| c.to_ascii_uppercase()).collect()
}

/// An open pack archive.
#[derive(Debug)]
pub struct Pack<R> {
    reader: R,
    key: Key,
    index_offset: u64,
    entries: Vec<Entry>,
}

impl Pack<BufReader<File>> {
    /// Opens the pack at `path`.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, PackError> {
        Self::from_reader(BufReader::new(File::open(path)?))
    }
}

fn xor_key(data: &mut [u8], key: &Key) {
    for (i, b) in data.iter_mut().enumerate() {
        *b ^= key[i % key.len()];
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
        let stored: [u8; 4] = footer[..4].try_into().unwrap();
        let key = KEYS
            .iter()
            .find(|key| {
                let mut magic = stored;
                xor_key(&mut magic, key);
                magic == MAGIC
            })
            .ok_or(PackError::BadMagic(stored));
        let key = match key {
            Err(e) if file_size == DATA_OFFSET => {
                let mut mz = [0u8; 2];
                reader.seek(SeekFrom::Start(0))?;
                reader.read_exact(&mut mz)?;
                return Err(if &mz == b"MZ" { PackError::StubOnly } else { e });
            }
            key => *key?,
        };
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
        xor_key(&mut packed, &key);
        let (raw, _) = lz::decompress(&packed, size as usize)?;
        let entries = parse_index(&raw, index_start)?;

        Ok(Self {
            reader,
            key,
            index_offset: index_start,
            entries,
        })
    }

    /// The key the footer matched, which [`write`] takes to make a pack
    /// of the same game.
    pub fn key(&self) -> &Key {
        &self.key
    }

    /// Offset of the index, which is also the end of the member data.
    pub fn index_offset(&self) -> u64 {
        self.index_offset
    }

    /// All members, in index order.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Finds a member by name, ignoring ASCII case like the engine: the
    /// first one of that name (`Pack_OpenMember` `0x100043f0`).
    pub fn find(&self, name: &str) -> Option<&Entry> {
        let key = fold(name);
        self.entries.iter().find(|e| fold(&e.name) == key)
    }

    /// Finds the first member of a name whose `+6` word is `version`
    /// (`Pack_OpenMemberVersion` `0x10004610`).
    pub fn find_version(&self, name: &str, version: u32) -> Option<&Entry> {
        let key = fold(name);
        (self.entries.iter()).find(|e| e.reserved == version && fold(&e.name) == key)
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

/// A pack with its patch packs, searched in the engine's order
/// (`PackGroup_Open` `0x100035f0` in Summer Radish Vacation!!'s and Summer
/// Radish 2's `FileSystem.mod`): `<NAME>099` down to `<NAME>000`, then
/// `<NAME>` itself; at each step `.CMP` before `.COM`. A member resolves to
/// the first pack that has it (`PackGroup_OpenMember` `0x10001cf0`), so a
/// patch pack hides the main pack's member of the same name, unless a
/// version is asked for and only the main pack has that one. A patch pack
/// that does not open (`Pack_New` `0x100014d0` returns null) is left out;
/// LOST-M's `FileSystem.mod` is byte-identical to Summer Radish 2's.
#[derive(Debug)]
pub struct PackGroup {
    packs: Vec<(PathBuf, Pack<BufReader<File>>)>,
}

impl PackGroup {
    /// Opens the group `name` (`"SCRIPT"`, ...) in `folder`. File names
    /// match in any case. Skips patch packs that do not open and fails only
    /// if the main pack is missing or does not open, as the engine does.
    pub fn open(folder: impl AsRef<Path>, name: &str) -> Result<Self, PackError> {
        let folder = folder.as_ref();
        let mut files = std::collections::HashMap::new();
        for item in std::fs::read_dir(folder)? {
            let item = item?;
            if let Some(file) = item.file_name().to_str() {
                files.entry(fold(file)).or_insert_with(|| item.path());
            }
        }
        let name = fold(name);
        // `.CMP`, then `.COM` when `.CMP` is missing or does not open
        // (`Pack_New` `0x100014d0` returns null for both).
        let open = |stem: &str| -> Result<(PathBuf, Pack<BufReader<File>>), PackError> {
            let mut last = None;
            for ext in ["CMP", "COM"] {
                if let Some(path) = files.get(&format!("{stem}.{ext}")) {
                    match Pack::open(path) {
                        Ok(pack) => return Ok((path.clone(), pack)),
                        Err(e) => last = Some(e),
                    }
                }
            }
            Err(last.unwrap_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    format!("{}: no {stem}.CMP", folder.display()),
                )
                .into()
            }))
        };
        // A patch pack that does not open is left out, as the engine does
        // (LOST-M ships a `VOICE000.cmp` that is only the DLL stub).
        let mut packs: Vec<_> = (0..100)
            .rev()
            .filter_map(|n| open(&format!("{name}{n:03}")).ok())
            .collect();
        packs.push(open(&name)?);
        Ok(Self { packs })
    }

    /// The packs in search order (patch packs first, the main pack last).
    pub fn packs(&self) -> impl Iterator<Item = (&Path, &Pack<BufReader<File>>)> {
        self.packs.iter().map(|(path, pack)| (path.as_path(), pack))
    }

    /// The member the engine opens for `name`: the pack it is in (an index
    /// into [`packs`](Self::packs)) and its entry.
    pub fn find(&self, name: &str) -> Option<(usize, &Entry)> {
        (self.packs.iter().enumerate()).find_map(|(i, (_, pack))| Some((i, pack.find(name)?)))
    }

    /// As [`find`](Self::find), for a member of a given `+6` word, as the
    /// engine opens a script a save names (`FileSystem_OpenVersion`
    /// `0x10001f70`).
    pub fn find_version(&self, name: &str, version: u32) -> Option<(usize, &Entry)> {
        (self.packs.iter().enumerate())
            .find_map(|(i, (_, pack))| Some((i, pack.find_version(name, version)?)))
    }

    /// Reads and unpacks the member `name` resolves to.
    pub fn read(&mut self, name: &str) -> Option<Result<Vec<u8>, PackError>> {
        let (i, entry) = self.find(name)?;
        let entry = entry.clone();
        Some(self.packs[i].1.read(&entry))
    }

    /// Every member name the group resolves, each once, in the order the
    /// packs are searched.
    pub fn names(&self) -> Vec<&str> {
        let mut seen = std::collections::HashSet::new();
        (self.packs.iter())
            .flat_map(|(_, pack)| pack.entries())
            .filter(|e| seen.insert(fold(&e.name)))
            .map(|e| e.name.as_str())
            .collect()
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

/// Writes a pack the engine can read with `key` (the game's, see [`KEYS`]).
/// `stub` is placed before the members
/// (the shipped packs carry a `0x6400`-byte DLL there; an empty stub works
/// for this crate's reader). Returns the bytes written.
pub fn write<W: Write>(
    out: &mut W,
    key: &Key,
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
    xor_key(&mut packed, key);
    out.write_all(&packed)?;
    let mut magic = MAGIC;
    xor_key(&mut magic, key);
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
        for key in KEYS {
            let mut buf = Vec::new();
            let len = write(&mut buf, &key, &[0x4d, 0x5a], &members).unwrap();
            assert_eq!(len, buf.len() as u64);
            let pack = Pack::from_reader(Cursor::new(buf)).unwrap();
            assert_eq!(pack.key(), &key);
        }
        let mut buf = Vec::new();
        write(&mut buf, &KEY, &[0x4d, 0x5a], &members).unwrap();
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

    fn entry(name: &str, reserved: u32) -> Entry {
        Entry {
            name: name.into(),
            offset: 0,
            size: 0,
            flags: 0,
            reserved,
        }
    }

    #[test]
    fn file_names_keep_copies_apart() {
        let entries = [
            entry("CGMODE.INI", 0),
            entry("cgmode.ini", 1),
            entry("CONFIG.INI", 0),
            entry("CGMODE.INI", 1),
            entry("DIR.X/NOEXT", 0),
            entry("DIR.X/NOEXT", 2),
        ];
        assert_eq!(
            file_names(&entries),
            [
                "CGMODE.INI",
                "cgmode.v00000001.ini",
                "CONFIG.INI",
                "CGMODE.v00000001.2.INI",
                "DIR.X/NOEXT",
                "DIR.X/NOEXT.v00000002",
            ]
        );
    }

    #[test]
    fn find_version_skips_other_versions() {
        let members = [
            NewMember {
                name: "A.INI",
                data: b"old",
                compress: false,
                reserved: 0,
            },
            NewMember {
                name: "a.ini",
                data: b"new",
                compress: false,
                reserved: 1,
            },
        ];
        let mut buf = Vec::new();
        write(&mut buf, &KEY, &[], &members).unwrap();
        let mut pack = Pack::from_reader(Cursor::new(buf)).unwrap();
        let first = pack.find("a.INI").unwrap().clone();
        assert_eq!(pack.read(&first).unwrap(), b"old");
        let second = pack.find_version("A.ini", 1).unwrap().clone();
        assert_eq!(pack.read(&second).unwrap(), b"new");
        assert!(pack.find_version("A.INI", 2).is_none());
    }

    #[test]
    fn group_searches_patches_first() {
        let dir = std::env::temp_dir().join(format!("ms-group-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let pack = |file: &str, members: &[(&str, &[u8], u32)]| {
            let members: Vec<_> = (members.iter())
                .map(|&(name, data, reserved)| NewMember {
                    name,
                    data,
                    compress: true,
                    reserved,
                })
                .collect();
            let mut buf = Vec::new();
            write(&mut buf, &KEY_SUMMER_RADISH2, &[], &members).unwrap();
            std::fs::write(dir.join(file), buf).unwrap();
        };
        pack("Script.cmp", &[("A.XML", b"a0", 0), ("B.XML", b"b0", 0)]);
        pack("SCRIPT000.cmp", &[("A.XML", b"a1", 1)]);
        pack("script001.COM", &[("B.XML", b"b2", 2)]);
        pack("OTHER.cmp", &[]);

        let mut group = PackGroup::open(&dir, "script").unwrap();
        let files: Vec<_> = group
            .packs()
            .map(|(p, _)| p.file_name().unwrap().to_str().unwrap().to_owned())
            .collect();
        assert_eq!(files, ["script001.COM", "SCRIPT000.cmp", "Script.cmp"]);
        assert_eq!(group.read("a.xml").unwrap().unwrap(), b"a1");
        assert_eq!(group.read("B.XML").unwrap().unwrap(), b"b2");
        assert!(group.read("C.XML").is_none());
        assert_eq!(group.find_version("A.XML", 0).unwrap().0, 2);
        assert_eq!(group.find_version("B.XML", 0).unwrap().0, 2);
        assert_eq!(group.names(), ["B.XML", "A.XML"]);
        assert!(PackGroup::open(&dir, "MISSING").is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn group_skips_patches_that_do_not_open() {
        let dir = std::env::temp_dir().join(format!("ms-group-stub-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut buf = Vec::new();
        let member = NewMember {
            name: "A.OGG",
            data: b"a",
            compress: false,
            reserved: 0,
        };
        write(&mut buf, &KEY_LOST_M, &[], &[member]).unwrap();
        let mut stub = vec![0u8; DATA_OFFSET as usize];
        stub[..2].copy_from_slice(b"MZ");
        std::fs::write(dir.join("VOICE.cmp"), &buf).unwrap();
        // LOST-M's VOICE000.cmp: the stub alone.
        std::fs::write(dir.join("VOICE000.cmp"), &stub).unwrap();
        // A .CMP that does not open falls back to the .COM of the same number.
        std::fs::write(dir.join("VOICE001.cmp"), &stub).unwrap();
        std::fs::write(dir.join("VOICE001.com"), &buf).unwrap();

        let group = PackGroup::open(&dir, "VOICE").unwrap();
        let files: Vec<_> = group
            .packs()
            .map(|(p, _)| p.file_name().unwrap().to_str().unwrap().to_owned())
            .collect();
        assert_eq!(files, ["VOICE001.com", "VOICE.cmp"]);

        // The main pack must open.
        std::fs::write(dir.join("VOICE.cmp"), &stub).unwrap();
        assert!(matches!(
            PackGroup::open(&dir, "VOICE"),
            Err(PackError::StubOnly)
        ));
        std::fs::remove_dir_all(&dir).unwrap();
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
