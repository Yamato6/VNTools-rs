//! `.int` packs: a header, a table of 0x48-byte records and the members'
//! data. Most are encrypted; patches need not be.

use std::collections::HashSet;
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::path::Path;

use encoding_rs::SHIFT_JIS;
use thiserror::Error;

use crate::cipher::{BLOCK_SIZE, Encryption};

pub const MAGIC: &[u8; 4] = b"KIF\0";
/// Magic and record count.
pub const HEADER_SIZE: usize = 8;
/// Bytes of a table record: name, offset and size.
pub const RECORD_SIZE: usize = 0x48;
/// Bytes of the name field; names are padded with NULs.
pub const NAME_SIZE: usize = 0x40;
/// Name of the first record of an encrypted pack, which holds its seed.
pub const KEY_NAME: &[u8] = b"__key__.dat";
/// Members are read and written in pieces of this size.
const CHUNK_SIZE: usize = 1 << 20;
const _: () = assert!(CHUNK_SIZE % BLOCK_SIZE == 0);

#[derive(Debug, Error)]
pub enum IntError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("not a CatSystem2 .int pack")]
    NotInt,
    #[error("the pack is encrypted and needs the game's key")]
    KeyRequired,
    #[error("the table is cut short")]
    TruncatedTable,
    #[error("member {0:?} is outside the pack: the key is wrong or the pack damaged")]
    OutOfBounds(String),
    #[error("name {0:?} is empty, has a NUL or takes more than 63 bytes")]
    BadName(String),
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

/// One member of a pack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The name, decoded; it may hold `\` folders.
    pub name: String,
    /// The name's bytes, without padding.
    pub name_bytes: Vec<u8>,
    pub offset: u32,
    pub size: u32,
}

impl Entry {
    /// The extension in lower case, or an empty string.
    pub fn extension(&self) -> String {
        let file = self.name.rsplit(['/', '\\']).next().unwrap_or("");
        file.rsplit_once('.')
            .map_or(String::new(), |(_, ext)| ext.to_lowercase())
    }
}

/// A pack open for reading.
pub struct Int<R> {
    reader: R,
    entries: Vec<Entry>,
    encryption: Option<Encryption>,
}

impl Int<BufReader<File>> {
    /// `key` is the game's ([`crate::key_from_passphrase`]); packs that are
    /// not encrypted ignore it.
    pub fn open(path: impl AsRef<Path>, key: Option<u32>) -> Result<Self, IntError> {
        Self::new(BufReader::new(File::open(path)?), key)
    }
}

impl<R: Read + Seek> Int<R> {
    pub fn new(mut reader: R, key: Option<u32>) -> Result<Self, IntError> {
        let len = reader.seek(SeekFrom::End(0))?;
        if len < HEADER_SIZE as u64 {
            return Err(IntError::NotInt);
        }
        reader.seek(SeekFrom::Start(0))?;
        let mut header = [0; HEADER_SIZE];
        reader.read_exact(&mut header)?;
        if &header[..4] != MAGIC {
            return Err(IntError::NotInt);
        }
        let count = u32_at(&header, 4);
        let table_size = u64::from(count) * RECORD_SIZE as u64;
        if table_size > len - HEADER_SIZE as u64 {
            return Err(IntError::TruncatedTable);
        }
        let mut table = Vec::new();
        reader.by_ref().take(table_size).read_to_end(&mut table)?;

        let mut encryption = None;
        let mut entries = Vec::with_capacity(table.len() / RECORD_SIZE);
        for (index, bytes) in (0u32..).zip(table.chunks_exact(RECORD_SIZE)) {
            let mut record = [0; RECORD_SIZE];
            record.copy_from_slice(bytes);
            if index == 0 && name_in(&record) == KEY_NAME {
                let key = key.ok_or(IntError::KeyRequired)?;
                encryption = Some(Encryption::from_record(key, record));
                continue;
            }
            let entry = match &encryption {
                Some(encryption) => {
                    let mut numbers = [0; 8];
                    numbers.copy_from_slice(&record[NAME_SIZE..]);
                    let offset = u32_at(&numbers, 0).wrapping_add(index);
                    numbers[..4].copy_from_slice(&offset.to_le_bytes());
                    encryption.cipher().decipher(&mut numbers);
                    let name = encryption.decipher_name(&record[..NAME_SIZE], index);
                    entry(name, &numbers)
                }
                None => entry(name_in(&record).to_vec(), &record[NAME_SIZE..]),
            };
            if u64::from(entry.offset) + u64::from(entry.size) > len {
                return Err(IntError::OutOfBounds(entry.name));
            }
            entries.push(entry);
        }
        Ok(Int {
            reader,
            entries,
            encryption,
        })
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// How the pack is encrypted, if it is.
    pub fn encryption(&self) -> Option<&Encryption> {
        self.encryption.as_ref()
    }

    /// The member's bytes as the pack stores them, for
    /// [`IntWriter::write_stored`].
    pub fn stored(&mut self, entry: &Entry) -> Result<impl Read + '_, IntError> {
        self.reader.seek(SeekFrom::Start(entry.offset.into()))?;
        Ok(self.reader.by_ref().take(entry.size.into()))
    }

    /// The member's contents.
    pub fn read(&mut self, entry: &Entry) -> Result<Vec<u8>, IntError> {
        let mut data = Vec::new();
        self.copy(entry, &mut data)?;
        Ok(data)
    }

    /// Writes the member's contents to `out` piece by piece: movies are
    /// large.
    pub fn copy(&mut self, entry: &Entry, out: &mut impl Write) -> Result<(), IntError> {
        let encryption = self.encryption.clone();
        copy_exact(self.stored(entry)?, out, &entry.name, entry.size, |data| {
            if let Some(encryption) = &encryption {
                encryption.cipher().decipher(data);
            }
        })
    }
}

/// Copies a member of `size` bytes, in pieces that `change` alters. Pieces
/// end where a cipher block does.
fn copy_exact(
    mut from: impl Read,
    out: &mut impl Write,
    name: &str,
    size: u32,
    change: impl Fn(&mut [u8]),
) -> Result<(), IntError> {
    let mismatch = |actual| IntError::SizeMismatch {
        name: name.to_owned(),
        expected: size,
        actual,
    };
    let size = u64::from(size);
    let mut done = 0;
    let mut piece = Vec::new();
    while done < size {
        piece.clear();
        let wanted = (size - done).min(CHUNK_SIZE as u64);
        from.by_ref().take(wanted).read_to_end(&mut piece)?;
        done += piece.len() as u64;
        if (piece.len() as u64) < wanted {
            return Err(mismatch(done.to_string()));
        }
        change(&mut piece);
        out.write_all(&piece)?;
    }
    if from.take(1).read_to_end(&mut piece)? > 0 {
        return Err(mismatch("more".to_owned()));
    }
    Ok(())
}

fn u32_at(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]])
}

fn name_in(record: &[u8; RECORD_SIZE]) -> &[u8] {
    let field = &record[..NAME_SIZE];
    let end = field.iter().position(|&b| b == 0).unwrap_or(NAME_SIZE);
    &field[..end]
}

fn decode_name(bytes: &[u8]) -> String {
    let (name, _) = SHIFT_JIS.decode_without_bom_handling(bytes);
    name.into_owned()
}

fn entry(name_bytes: Vec<u8>, numbers: &[u8]) -> Entry {
    Entry {
        name: decode_name(&name_bytes),
        name_bytes,
        offset: u32_at(numbers, 0),
        size: u32_at(numbers, 4),
    }
}

/// A name's bytes for a pack: Shift-JIS, 1 to 63 bytes, with `\` between
/// folders.
pub fn encode_name(name: &str) -> Result<Vec<u8>, IntError> {
    let with_backslashes = name.replace('/', "\\");
    let (bytes, _, lossy) = SHIFT_JIS.encode(&with_backslashes);
    if lossy {
        return Err(IntError::NameNotShiftJis(name.to_owned()));
    }
    check_name(&bytes)?;
    Ok(bytes.into_owned())
}

fn check_name(bytes: &[u8]) -> Result<(), IntError> {
    if bytes.is_empty() || bytes.len() >= NAME_SIZE || bytes.contains(&0) {
        return Err(IntError::BadName(decode_name(bytes)));
    }
    Ok(())
}

/// Writes a pack member by member. The table goes first, so the names and
/// sizes are needed from the start. The members of a pack in their order,
/// with its encryption, give the same file.
pub struct IntWriter<W> {
    out: W,
    encryption: Option<Encryption>,
    /// Without the one of the key.
    records: Vec<[u8; RECORD_SIZE]>,
    /// The members' names and sizes.
    members: Vec<(String, u32)>,
    written: usize,
}

impl<W: Write> IntWriter<W> {
    /// `members` are the names, as Shift-JIS bytes ([`encode_name`]), and
    /// sizes of the members, in order. `encryption` comes from the pack to
    /// follow.
    pub fn new(
        mut out: W,
        members: &[(Vec<u8>, u32)],
        encryption: Option<&Encryption>,
    ) -> Result<Self, IntError> {
        let first = usize::from(encryption.is_some());
        let count = u32::try_from(members.len() + first).map_err(|_| IntError::TooLarge)?;
        let mut position = HEADER_SIZE as u64 + u64::from(count) * RECORD_SIZE as u64;
        let mut names = HashSet::new();
        let mut records = Vec::with_capacity(members.len());
        let mut described = Vec::with_capacity(members.len());
        for (index, (name_bytes, size)) in (first as u32..).zip(members) {
            check_name(name_bytes)?;
            let name = decode_name(name_bytes);
            // On disk, names that differ only in case are one file.
            if !names.insert(name.to_lowercase()) {
                return Err(IntError::RepeatedName(name));
            }
            if encryption.is_some() {
                position += RECORD_SIZE as u64;
            }
            let offset = u32::try_from(position).map_err(|_| IntError::TooLarge)?;
            position += u64::from(*size);

            let mut record = [0; RECORD_SIZE];
            let mut numbers = [0; 8];
            numbers[..4].copy_from_slice(&offset.to_le_bytes());
            numbers[4..].copy_from_slice(&size.to_le_bytes());
            if let Some(encryption) = encryption {
                let hidden = encryption.encipher_name(name_bytes, index);
                record[..hidden.len()].copy_from_slice(&hidden);
                encryption.cipher().encipher(&mut numbers);
                let offset = u32_at(&numbers, 0).wrapping_sub(index);
                numbers[..4].copy_from_slice(&offset.to_le_bytes());
            } else {
                if index == 0 && name_bytes == KEY_NAME {
                    // It would be read as an encrypted pack.
                    return Err(IntError::BadName(name));
                }
                record[..name_bytes.len()].copy_from_slice(name_bytes);
            }
            record[NAME_SIZE..].copy_from_slice(&numbers);
            records.push(record);
            described.push((name, *size));
        }
        if position > 1 << 32 {
            return Err(IntError::TooLarge);
        }
        out.write_all(MAGIC)?;
        out.write_all(&count.to_le_bytes())?;
        for record in encryption
            .map(Encryption::record)
            .into_iter()
            .chain(&records)
        {
            out.write_all(record)?;
        }
        Ok(IntWriter {
            out,
            encryption: encryption.cloned(),
            records,
            members: described,
            written: 0,
        })
    }

    /// Adds the next member, from its contents.
    pub fn write(&mut self, contents: impl Read) -> Result<(), IntError> {
        let encryption = self.encryption.clone();
        self.write_changed(contents, |data| {
            if let Some(encryption) = &encryption {
                encryption.cipher().encipher(data);
            }
        })
    }

    /// Adds the next member, from the bytes that a pack with the same
    /// encryption stores ([`Int::stored`]).
    pub fn write_stored(&mut self, stored: impl Read) -> Result<(), IntError> {
        self.write_changed(stored, |_| {})
    }

    fn write_changed(
        &mut self,
        from: impl Read,
        change: impl Fn(&mut [u8]),
    ) -> Result<(), IntError> {
        let i = self.written;
        let (name, size) = self
            .members
            .get(i)
            .ok_or(IntError::ExtraMember(self.members.len()))?;
        if let Some(encryption) = &self.encryption {
            // Before each member goes a copy of the record before its own.
            let previous = match i.checked_sub(1) {
                Some(previous) => &self.records[previous],
                None => encryption.record(),
            };
            self.out.write_all(previous)?;
        }
        copy_exact(from, &mut self.out, name, *size, change)?;
        self.written += 1;
        Ok(())
    }

    /// Checks that nothing is missing and returns the output.
    pub fn finish(mut self) -> Result<W, IntError> {
        if self.written != self.members.len() {
            return Err(IntError::MissingMembers {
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

    const KEY: u32 = 0xffe6_95d1;

    fn write(members: &[(&str, &[u8])], encryption: Option<&Encryption>) -> Vec<u8> {
        let table: Vec<_> = members
            .iter()
            .map(|(name, data)| (encode_name(name).unwrap(), data.len() as u32))
            .collect();
        let mut writer = IntWriter::new(Vec::new(), &table, encryption).unwrap();
        for (_, data) in members {
            writer.write(*data).unwrap();
        }
        writer.finish().unwrap()
    }

    #[test]
    fn packs_round_trip() {
        let long = vec![7u8; CHUNK_SIZE + 13];
        let members: [(&str, &[u8]); 4] = [
            ("a.txt", b"short"),
            ("dir/テスト.ogg", b"twelve bytes"),
            ("empty", b""),
            ("long.mpg", &long),
        ];
        for encryption in [None, Some(Encryption::new(KEY, 0x1234_5678))] {
            let file = write(&members, encryption.as_ref());
            let mut pack = Int::new(Cursor::new(&file), Some(KEY)).unwrap();
            assert_eq!(pack.encryption().is_some(), encryption.is_some());
            let entries = pack.entries().to_vec();
            assert_eq!(entries.len(), 4);
            assert_eq!(entries[1].name, "dir\\テスト.ogg");
            assert_eq!(entries[1].extension(), "ogg");
            for (entry, (_, data)) in entries.iter().zip(members) {
                assert_eq!(pack.read(entry).unwrap(), data);
            }

            let table: Vec<_> = entries
                .iter()
                .map(|e| (e.name_bytes.clone(), e.size))
                .collect();
            let mut writer = IntWriter::new(Vec::new(), &table, pack.encryption()).unwrap();
            for entry in &entries {
                writer.write_stored(pack.stored(entry).unwrap()).unwrap();
            }
            assert_eq!(writer.finish().unwrap(), file);
        }
    }

    #[test]
    fn encrypted_packs_need_the_right_key() {
        let file = write(&[("a", b"data")], Some(&Encryption::new(KEY, 1)));
        let open = |key| Int::new(Cursor::new(&file), key).map(|p| p.entries().to_vec());
        assert!(matches!(open(None), Err(IntError::KeyRequired)));
        // The key only hides the names; the seed is in the pack.
        assert_ne!(open(Some(KEY + 1)).unwrap(), open(Some(KEY)).unwrap());
    }

    #[test]
    fn damaged_packs_are_errors() {
        let file = write(&[("a", b"data"), ("b", b"more")], None);
        for len in 0..file.len() {
            assert!(Int::new(Cursor::new(&file[..len]), None).is_err(), "{len}");
        }
    }

    #[test]
    fn the_writer_checks_its_members() {
        let table = |names: &[&str]| -> Vec<(Vec<u8>, u32)> {
            names.iter().map(|n| (n.as_bytes().to_vec(), 4)).collect()
        };
        let new = |names: &[&str]| IntWriter::new(Vec::new(), &table(names), None);
        assert!(matches!(new(&["a", "A"]), Err(IntError::RepeatedName(_))));
        assert!(matches!(new(&["__key__.dat"]), Err(IntError::BadName(_))));
        assert!(matches!(new(&[""]), Err(IntError::BadName(_))));
        assert!(matches!(
            encode_name("ñ.txt"),
            Err(IntError::NameNotShiftJis(_))
        ));
        assert!(encode_name(&"x".repeat(63)).is_ok());
        assert!(encode_name(&"x".repeat(64)).is_err());

        let mut writer = new(&["a"]).unwrap();
        for data in [&b"abc"[..], b"abcde"] {
            let result = writer.write(data);
            assert!(matches!(result, Err(IntError::SizeMismatch { .. })));
        }
        assert!(matches!(
            writer.finish(),
            Err(IntError::MissingMembers { .. })
        ));
        let mut writer = new(&["a"]).unwrap();
        writer.write(&b"data"[..]).unwrap();
        assert!(matches!(
            writer.write(&b"data"[..]),
            Err(IntError::ExtraMember(1))
        ));
        let huge = [(b"a".to_vec(), u32::MAX)];
        assert!(matches!(
            IntWriter::new(Vec::new(), &huge, None),
            Err(IntError::TooLarge)
        ));
    }
}
