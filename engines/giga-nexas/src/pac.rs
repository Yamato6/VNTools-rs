//! `.pac` packs: a 12-byte header, the members' data and, at the end, the
//! index: Huffman-coded, every byte inverted, followed by its size. Older
//! games keep a plain index after the header instead.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::path::Path;

use encoding_rs::SHIFT_JIS;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use thiserror::Error;

use crate::huffman::{self, HuffmanError};
use crate::lzss::{self, LzssError};

pub const MAGIC: &[u8; 4] = b"PAC\0";
/// Magic, member count and compression.
pub const HEADER_SIZE: usize = 12;
/// Bytes of the name field; names are padded with NULs.
pub const NAME_SIZE: usize = 0x40;
/// Name field of the oldest packs.
const SHORT_NAME_SIZE: usize = 0x20;
/// Bytes of an index entry after its name: offset, size and stored size.
const NUMBERS_SIZE: usize = 12;
/// More members than this are taken for damage (the largest shipped pack
/// has 23 065).
const MAX_MEMBERS: u32 = 1_000_000;

#[derive(Debug, Error)]
pub enum PacError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("not a NeXAS .pac pack")]
    NotPac,
    #[error("{0} is not a plausible member count")]
    MemberCount(u32),
    #[error("unknown compression {0}")]
    UnknownCompression(u32),
    #[error("the index cannot be read")]
    BadIndex,
    #[error("member {0} runs past the end of the pack")]
    Truncated(String),
    #[error("member {name}: {source}")]
    Huffman { name: String, source: HuffmanError },
    #[error("member {name}: {source}")]
    Lzss { name: String, source: LzssError },
    #[error("member {name}: damaged zlib data: {source}")]
    Zlib { name: String, source: io::Error },
    #[error("member {name} gives {actual} bytes instead of {expected}")]
    SizeMismatch {
        name: String,
        expected: u32,
        actual: u64,
    },
    #[error("name {0:?} is empty, has a NUL or takes more than 63 bytes")]
    BadName(String),
    #[error("name {0:?} has a character outside Shift-JIS")]
    NameNotShiftJis(String),
    #[error("{written} of {expected} members were written")]
    MissingMembers { written: u32, expected: u32 },
    #[error("all {0} members were already written")]
    ExtraMember(u32),
    #[error("the pack would pass 4 GiB, the limit of its 32-bit offsets")]
    TooLarge,
}

/// How a pack stores its members; one kind for the whole pack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Compression {
    None,
    Lzss,
    Huffman,
    Zlib,
    /// zlib, but sounds, PNG pictures, fonts and movies ([`STORED_EXTENSIONS`])
    /// are stored as they are. The game goes by the name alone.
    ZlibExceptMedia,
}

/// Extensions that [`Compression::ZlibExceptMedia`] stores as they are, as
/// `Pack_Open` (0x528960) tells them, upper and lower case alike.
pub const STORED_EXTENSIONS: [&str; 7] = ["ogg", "wav", "png", "fnt", "mpg", "mpeg", "avi"];

/// Whether a member with this name is stored as it is in a
/// [`Compression::ZlibExceptMedia`] pack. The extension is what follows the
/// last dot; a name without one is compressed.
pub fn is_stored_media(name: &[u8]) -> bool {
    name.iter().rposition(|&b| b == b'.').is_some_and(|dot| {
        let extension = &name[dot + 1..];
        STORED_EXTENSIONS
            .iter()
            .any(|stored| extension.eq_ignore_ascii_case(stored.as_bytes()))
    })
}

impl Compression {
    pub fn from_code(code: u32) -> Option<Self> {
        Some(match code {
            0 => Compression::None,
            1 => Compression::Lzss,
            2 => Compression::Huffman,
            3 => Compression::Zlib,
            4 => Compression::ZlibExceptMedia,
            _ => return None,
        })
    }

    pub fn code(self) -> u32 {
        match self {
            Compression::None => 0,
            Compression::Lzss => 1,
            Compression::Huffman => 2,
            Compression::Zlib => 3,
            Compression::ZlibExceptMedia => 4,
        }
    }

    /// Whether the member named `name` is stored as it is.
    pub fn stores(self, name: &[u8]) -> bool {
        match self {
            Compression::None => true,
            Compression::ZlibExceptMedia => is_stored_media(name),
            _ => false,
        }
    }

    fn compress(self, name: &[u8], data: &[u8]) -> io::Result<Vec<u8>> {
        if self.stores(name) {
            return Ok(data.to_vec());
        }
        Ok(match self {
            Compression::Lzss => lzss::encode(data),
            Compression::Huffman => huffman::encode(data),
            _ => {
                let mut encoder = ZlibEncoder::new(Vec::new(), flate2::Compression::best());
                encoder.write_all(data)?;
                encoder.finish()?
            }
        })
    }
}

impl fmt::Display for Compression {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            Compression::None => "none",
            Compression::Lzss => "LZSS",
            Compression::Huffman => "Huffman",
            Compression::Zlib => "zlib",
            Compression::ZlibExceptMedia => "zlib but media",
        })
    }
}

/// One member of a pack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The name, decoded; it may hold `\` folders.
    pub name: String,
    /// The name's bytes, without padding.
    pub name_bytes: Vec<u8>,
    pub offset: u32,
    /// Bytes once decompressed.
    pub size: u32,
    /// Bytes stored in the pack.
    pub stored: u32,
}

impl Entry {
    /// The extension in lower case, or an empty string.
    pub fn extension(&self) -> String {
        let file = self.name.rsplit(['/', '\\']).next().unwrap_or("");
        file.rsplit_once('.')
            .map_or(String::new(), |(_, ext)| ext.to_lowercase())
    }
}

/// The packs in the order the game opens them; where they share a name the
/// first wins. The first eight are those `System.dat` names.
pub const LOAD_ORDER: [&str; 19] = [
    "Voice4",
    "Voice3",
    "Voice2",
    "Update5",
    "Update4",
    "Update3",
    "Update2",
    "Update",
    "Voice",
    "Stand",
    "Face",
    "Thumbnail",
    "System",
    "Script",
    "Bgm",
    "Visual",
    "Movie",
    "Se",
    "Config",
];

/// A pack open for reading.
pub struct Pac<R> {
    reader: R,
    compression: Compression,
    entries: Vec<Entry>,
    plain_index: bool,
}

impl Pac<BufReader<File>> {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, PacError> {
        Self::new(BufReader::new(File::open(path)?))
    }
}

impl<R: Read + Seek> Pac<R> {
    pub fn new(mut reader: R) -> Result<Self, PacError> {
        let len = reader.seek(SeekFrom::End(0))?;
        if len < HEADER_SIZE as u64 {
            return Err(PacError::NotPac);
        }
        let mut header = [0u8; HEADER_SIZE];
        reader.seek(SeekFrom::Start(0))?;
        reader.read_exact(&mut header)?;
        if &header[..4] != MAGIC {
            return Err(PacError::NotPac);
        }
        let count = u32_at(&header, 4);
        if !(1..=MAX_MEMBERS).contains(&count) {
            return Err(PacError::MemberCount(count));
        }
        let code = u32_at(&header, 8);
        let compression = Compression::from_code(code).ok_or(PacError::UnknownCompression(code))?;
        let count = count as usize;
        let (entries, plain_index) = match read_coded_index(&mut reader, count, len)? {
            Some(entries) => (entries, false),
            None => (
                read_plain_index(&mut reader, count, len)?.ok_or(PacError::BadIndex)?,
                true,
            ),
        };
        Ok(Pac {
            reader,
            compression,
            entries,
            plain_index,
        })
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn compression(&self) -> Compression {
        self.compression
    }

    /// Whether the index is the plain one of older games.
    pub fn has_plain_index(&self) -> bool {
        self.plain_index
    }

    /// The member's bytes as the pack stores them.
    pub fn read_stored(&mut self, entry: &Entry) -> Result<Vec<u8>, PacError> {
        self.reader.seek(SeekFrom::Start(entry.offset.into()))?;
        let mut data = Vec::new();
        self.reader
            .by_ref()
            .take(entry.stored.into())
            .read_to_end(&mut data)?;
        if data.len() != entry.stored as usize {
            return Err(PacError::Truncated(entry.name.clone()));
        }
        Ok(data)
    }

    /// The member's contents.
    pub fn read(&mut self, entry: &Entry) -> Result<Vec<u8>, PacError> {
        let stored = self.read_stored(entry)?;
        self.unpack(entry, stored)
    }

    /// Decompresses a member's stored bytes.
    pub fn unpack(&self, entry: &Entry, stored: Vec<u8>) -> Result<Vec<u8>, PacError> {
        let name = || entry.name.clone();
        let size = entry.size as usize;
        let data = match self.compression {
            _ if self.compression.stores(&entry.name_bytes) => stored,
            Compression::Lzss => lzss::decode(&stored, size).map_err(|source| PacError::Lzss {
                name: name(),
                source,
            })?,
            Compression::Huffman => {
                huffman::decode(&stored, size).map_err(|source| PacError::Huffman {
                    name: name(),
                    source,
                })?
            }
            Compression::None | Compression::Zlib | Compression::ZlibExceptMedia => {
                let mut data = Vec::new();
                // One byte more than expected is enough to tell a mismatch.
                ZlibDecoder::new(&stored[..])
                    .take(u64::from(entry.size) + 1)
                    .read_to_end(&mut data)
                    .map_err(|source| PacError::Zlib {
                        name: name(),
                        source,
                    })?;
                data
            }
        };
        if data.len() != size {
            return Err(PacError::SizeMismatch {
                name: name(),
                expected: entry.size,
                actual: data.len() as u64,
            });
        }
        Ok(data)
    }
}

/// The index at the end of the file, or `None` if there is none.
fn read_coded_index<R: Read + Seek>(
    reader: &mut R,
    count: usize,
    len: u64,
) -> Result<Option<Vec<Entry>>, PacError> {
    let Some(room) = len.checked_sub(HEADER_SIZE as u64 + 4) else {
        return Ok(None);
    };
    let mut size = [0u8; 4];
    reader.seek(SeekFrom::Start(len - 4))?;
    reader.read_exact(&mut size)?;
    let size = u64::from(u32::from_le_bytes(size));
    if size == 0 || size > room {
        return Ok(None);
    }
    reader.seek(SeekFrom::Start(len - 4 - size))?;
    let mut packed = Vec::new();
    reader.by_ref().take(size).read_to_end(&mut packed)?;
    for byte in &mut packed {
        *byte = !*byte;
    }
    Ok(huffman::decode(&packed, count * (NAME_SIZE + NUMBERS_SIZE))
        .ok()
        .and_then(|index| parse_index(&index, count, NAME_SIZE, len)))
}

/// The older games' index: plain, after the header, with names of 64 or 32
/// bytes. From GARbro's notes; no game with it was at hand.
fn read_plain_index<R: Read + Seek>(
    reader: &mut R,
    count: usize,
    len: u64,
) -> Result<Option<Vec<Entry>>, PacError> {
    for name_size in [NAME_SIZE, SHORT_NAME_SIZE] {
        let size = count * (name_size + NUMBERS_SIZE);
        reader.seek(SeekFrom::Start(HEADER_SIZE as u64))?;
        let mut index = Vec::new();
        reader.by_ref().take(size as u64).read_to_end(&mut index)?;
        if let Some(entries) = parse_index(&index, count, name_size, len) {
            return Ok(Some(entries));
        }
    }
    Ok(None)
}

fn parse_index(index: &[u8], count: usize, name_size: usize, len: u64) -> Option<Vec<Entry>> {
    let record_size = name_size + NUMBERS_SIZE;
    if index.len() < count * record_size {
        return None;
    }
    index
        .chunks_exact(record_size)
        .take(count)
        .map(|record| {
            let field = &record[..name_size];
            let end = field.iter().position(|&b| b == 0).unwrap_or(name_size);
            let name_bytes = field[..end].to_vec();
            let offset = u32_at(record, name_size);
            let size = u32_at(record, name_size + 4);
            let stored = u32_at(record, name_size + 8);
            let inside =
                offset as usize >= HEADER_SIZE && u64::from(offset) + u64::from(stored) <= len;
            (end > 0 && inside).then(|| Entry {
                name: SHIFT_JIS
                    .decode_without_bom_handling(&name_bytes)
                    .0
                    .into_owned(),
                name_bytes,
                offset,
                size,
                stored,
            })
        })
        .collect()
}

fn u32_at(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]])
}

/// A name's bytes for a pack: Shift-JIS, 1 to 63 bytes.
pub fn encode_name(name: &str) -> Result<Vec<u8>, PacError> {
    let (bytes, _, lossy) = SHIFT_JIS.encode(name);
    if lossy {
        return Err(PacError::NameNotShiftJis(name.to_owned()));
    }
    check_name(&bytes)?;
    Ok(bytes.into_owned())
}

fn check_name(bytes: &[u8]) -> Result<(), PacError> {
    if bytes.is_empty() || bytes.len() >= NAME_SIZE || bytes.contains(&0) {
        return Err(PacError::BadName(
            SHIFT_JIS.decode_without_bom_handling(bytes).0.into_owned(),
        ));
    }
    Ok(())
}

/// The contents of a member to write.
#[derive(Clone, Copy, Debug)]
pub enum Member<'a> {
    /// Contents, to be compressed as the pack does.
    Data(&'a [u8]),
    /// Bytes already compressed that way ([`Pac::read_stored`]), and the
    /// size they give.
    Stored { bytes: &'a [u8], size: u32 },
}

/// Writes a pack with the coded index, member by member. The members of a
/// pack in their order, taken as stored, give the same file.
pub struct PacWriter<W> {
    out: W,
    compression: Compression,
    count: u32,
    written: u32,
    offset: u32,
    index: Vec<u8>,
}

impl<W: Write> PacWriter<W> {
    /// `count` is the number of members that will be written.
    pub fn new(mut out: W, count: u32, compression: Compression) -> Result<Self, PacError> {
        if !(1..=MAX_MEMBERS).contains(&count) {
            return Err(PacError::MemberCount(count));
        }
        out.write_all(MAGIC)?;
        out.write_all(&count.to_le_bytes())?;
        out.write_all(&compression.code().to_le_bytes())?;
        Ok(PacWriter {
            out,
            compression,
            count,
            written: 0,
            offset: HEADER_SIZE as u32,
            index: Vec::new(),
        })
    }

    /// Adds a member. `name` is its Shift-JIS bytes ([`encode_name`]).
    /// Repeated names are allowed: shipped packs have them.
    pub fn write_member(&mut self, name: &[u8], member: Member) -> Result<(), PacError> {
        if self.written == self.count {
            return Err(PacError::ExtraMember(self.count));
        }
        check_name(name)?;
        let compressed;
        let (bytes, size) = match member {
            Member::Data(data) => {
                compressed = self.compression.compress(name, data)?;
                let size = u32::try_from(data.len()).map_err(|_| PacError::TooLarge)?;
                (&compressed[..], size)
            }
            Member::Stored { bytes, size } => (bytes, size),
        };
        let stored = u32::try_from(bytes.len()).map_err(|_| PacError::TooLarge)?;
        let next = self.offset.checked_add(stored).ok_or(PacError::TooLarge)?;
        self.out.write_all(bytes)?;
        self.index.extend_from_slice(name);
        self.index
            .resize(self.index.len() + NAME_SIZE - name.len(), 0);
        for number in [self.offset, size, stored] {
            self.index.extend_from_slice(&number.to_le_bytes());
        }
        self.offset = next;
        self.written += 1;
        Ok(())
    }

    /// Writes the index and gives the output back.
    pub fn finish(mut self) -> Result<W, PacError> {
        if self.written != self.count {
            return Err(PacError::MissingMembers {
                written: self.written,
                expected: self.count,
            });
        }
        let mut index = huffman::encode(&self.index);
        for byte in &mut index {
            *byte = !*byte;
        }
        let size = u32::try_from(index.len()).map_err(|_| PacError::TooLarge)?;
        self.out.write_all(&index)?;
        self.out.write_all(&size.to_le_bytes())?;
        self.out.flush()?;
        Ok(self.out)
    }
}

/// A path for each member, with `/` between folders and no two alike, not
/// even by case. Shipped packs repeat names, some with other contents: the
/// first keeps its name and the rest get a number (`DAY10#2.png`),
/// not with `~`: Windows makes short names such as `THUMBS~1.DB`, and one of
/// those may open another file.
///
/// The paths only depend on the names and their order, so the files of an
/// extraction can be told apart again from the original pack.
pub fn unique_paths(entries: &[Entry]) -> Vec<String> {
    let names: Vec<String> = entries.iter().map(|e| e.name.replace('\\', "/")).collect();
    // Every plain name is taken, so no numbered one can clash with it.
    let mut taken: HashSet<String> = names.iter().map(|n| n.to_lowercase()).collect();
    let mut seen: HashMap<String, u32> = HashMap::new();
    names
        .into_iter()
        .map(|name| {
            let number = seen.entry(name.to_lowercase()).or_insert(0);
            *number += 1;
            if *number == 1 {
                return name;
            }
            let file = name.rfind('/').map_or(0, |i| i + 1);
            let dot = match name[file..].rfind('.') {
                Some(i) if i > 0 => file + i,
                _ => name.len(),
            };
            loop {
                let path = format!("{}#{number}{}", &name[..dot], &name[dot..]);
                if taken.insert(path.to_lowercase()) {
                    return path;
                }
                *number += 1;
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    const KINDS: [Compression; 5] = [
        Compression::None,
        Compression::Lzss,
        Compression::Huffman,
        Compression::Zlib,
        Compression::ZlibExceptMedia,
    ];

    fn sample(compression: Compression) -> Vec<u8> {
        let mut pac = PacWriter::new(Vec::new(), 4, compression).unwrap();
        pac.write_member(
            b"a.txt",
            Member::Data(b"first first first first first first"),
        )
        .unwrap();
        pac.write_member(b"empty.bin", Member::Data(b"")).unwrap();
        let name = encode_name("一子.bin").unwrap();
        pac.write_member(&name, Member::Data(b"xyz")).unwrap();
        pac.write_member(b"A.TXT", Member::Data(b"again")).unwrap();
        pac.finish().unwrap()
    }

    #[test]
    fn zlib_except_media_goes_by_the_extension() {
        let picture = b"\x89PNG and some bytes and some bytes and some bytes";
        let mut pac = PacWriter::new(Vec::new(), 3, Compression::ZlibExceptMedia).unwrap();
        pac.write_member(b"face.PNG", Member::Data(picture))
            .unwrap();
        // zlib makes these larger; they are compressed all the same.
        pac.write_member(b"a.bmp", Member::Data(b"xyz")).unwrap();
        pac.write_member(b"ogg", Member::Data(b"xyz")).unwrap();
        let bytes = pac.finish().unwrap();
        let mut pac = Pac::new(Cursor::new(&bytes)).unwrap();
        let entries = pac.entries().to_vec();
        assert_eq!(pac.read_stored(&entries[0]).unwrap(), picture);
        for entry in &entries[1..] {
            assert_ne!(entry.stored, entry.size);
            assert_eq!(pac.read(entry).unwrap(), b"xyz");
        }
        assert!(is_stored_media(b"op.mpeg"));
        assert!(!is_stored_media(b"ogg.bin"));
    }

    #[test]
    fn every_compression_round_trips() {
        for kind in KINDS {
            let bytes = sample(kind);
            let mut pac = Pac::new(Cursor::new(&bytes)).unwrap();
            assert_eq!(pac.compression(), kind);
            assert!(!pac.has_plain_index());
            let entries = pac.entries().to_vec();
            assert_eq!(entries[2].name, "一子.bin");
            assert_eq!(entries[2].extension(), "bin");
            let expected: [&[u8]; 4] = [
                b"first first first first first first",
                b"",
                b"xyz",
                b"again",
            ];
            for (entry, expected) in entries.iter().zip(expected) {
                assert_eq!(pac.read(entry).unwrap(), expected, "{kind}");
            }

            let mut copy = PacWriter::new(Vec::new(), 4, kind).unwrap();
            for entry in &entries {
                let stored = pac.read_stored(entry).unwrap();
                let member = Member::Stored {
                    bytes: &stored,
                    size: entry.size,
                };
                copy.write_member(&entry.name_bytes, member).unwrap();
            }
            assert_eq!(copy.finish().unwrap(), bytes);
        }
    }

    #[test]
    fn older_packs_have_a_plain_index() {
        for name_size in [NAME_SIZE, SHORT_NAME_SIZE] {
            let mut bytes = MAGIC.to_vec();
            for number in [2u32, 0] {
                bytes.extend_from_slice(&number.to_le_bytes());
            }
            let data = (HEADER_SIZE + 2 * (name_size + NUMBERS_SIZE)) as u32;
            for (name, offset) in [("one.ogg", data), ("two.ogg", data + 3)] {
                let start = bytes.len();
                bytes.extend_from_slice(name.as_bytes());
                bytes.resize(start + name_size, 0);
                for number in [offset, 3, 3] {
                    bytes.extend_from_slice(&number.to_le_bytes());
                }
            }
            bytes.extend_from_slice(b"111222");
            let mut pac = Pac::new(Cursor::new(&bytes)).unwrap();
            assert!(pac.has_plain_index());
            let entries = pac.entries().to_vec();
            assert_eq!(entries[1].name, "two.ogg");
            assert_eq!(pac.read(&entries[1]).unwrap(), b"222");
        }
    }

    #[test]
    fn damaged_packs_are_errors() {
        let bytes = sample(Compression::Zlib);
        assert!(matches!(
            Pac::new(Cursor::new(b"PAC")),
            Err(PacError::NotPac)
        ));
        for len in 0..bytes.len() {
            assert!(Pac::new(Cursor::new(&bytes[..len])).is_err(), "{len}");
        }
        let mut unknown = bytes.clone();
        unknown[8] = 9;
        assert!(matches!(
            Pac::new(Cursor::new(unknown)),
            Err(PacError::UnknownCompression(9))
        ));
        let mut damaged = bytes;
        damaged[HEADER_SIZE] ^= 0xFF;
        let mut pac = Pac::new(Cursor::new(damaged)).unwrap();
        let first = pac.entries()[0].clone();
        assert!(matches!(pac.read(&first), Err(PacError::Zlib { .. })));
        let wrong = Entry {
            size: 5,
            ..pac.entries()[2].clone()
        };
        assert!(matches!(
            pac.read(&wrong),
            Err(PacError::SizeMismatch { expected: 5, .. })
        ));
    }

    #[test]
    fn the_writer_checks_names_and_count() {
        assert!(encode_name("").is_err());
        assert!(encode_name(&"x".repeat(63)).is_ok());
        assert!(encode_name(&"x".repeat(64)).is_err());
        assert!(matches!(
            encode_name("ñ.png"),
            Err(PacError::NameNotShiftJis(_))
        ));
        assert!(PacWriter::new(Vec::new(), 0, Compression::None).is_err());
        let mut pac = PacWriter::new(Vec::new(), 1, Compression::None).unwrap();
        pac.write_member(b"a", Member::Data(b"1")).unwrap();
        assert!(matches!(
            pac.write_member(b"b", Member::Data(b"2")),
            Err(PacError::ExtraMember(1))
        ));
        let pac = PacWriter::new(Vec::new(), 2, Compression::None).unwrap();
        assert!(matches!(pac.finish(), Err(PacError::MissingMembers { .. })));
    }

    #[test]
    fn repeated_names_get_numbers() {
        let entries: Vec<Entry> = [
            "DAY.png",
            "day.PNG",
            "day#2.png",
            "Day.png",
            "d.x\\a",
            "D.X\\A",
            ".db",
            ".db",
        ]
        .iter()
        .map(|name| Entry {
            name: (*name).to_owned(),
            name_bytes: name.as_bytes().to_vec(),
            offset: 12,
            size: 0,
            stored: 0,
        })
        .collect();
        assert_eq!(
            unique_paths(&entries),
            [
                "DAY.png",
                "day#3.PNG",
                "day#2.png",
                "Day#4.png",
                "d.x/a",
                "D.X/A#2",
                ".db",
                ".db#2",
            ]
        );
    }
}
