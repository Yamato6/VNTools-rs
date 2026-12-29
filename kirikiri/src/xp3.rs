//! `.xp3` packs: a header that points to the index, the members' data and,
//! at the end, the index.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::path::Path;

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use thiserror::Error;

pub const MAGIC: &[u8; 11] = b"XP3\r\n \n\x1a\x8bg\x01";
/// Magic and offset of the index.
const HEADER_SIZE: u64 = 19;

/// In the flag of an index: how it is stored.
const INDEX_METHOD: u8 = 7;
/// In the flag of an index: the offset of another one follows.
const INDEX_CONTINUES: u8 = 0x80;
/// In the flags of a segment: how it is stored.
const SEGMENT_METHOD: u32 = 7;
const RAW: u32 = 0;
const ZLIB: u32 = 1;

const SEGMENT_SIZE: usize = 28;
/// `info` before the name.
const INFO_SIZE: usize = 22;

#[derive(Debug, Error)]
pub enum Xp3Error {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("not a KiriKiri .xp3 pack")]
    NotXp3,
    #[error("the index is damaged: {0}")]
    BadIndex(&'static str),
    #[error("member {0:?} is outside the pack")]
    OutOfBounds(String),
    #[error("stored with an unknown method ({0})")]
    UnknownMethod(u32),
    #[error("the compressed data is damaged")]
    BadData,
    #[error("the size does not match the index")]
    SizeMismatch,
    #[error("the checksum (adler32) does not match")]
    ChecksumMismatch,
    #[error("name {0:?} is empty or too long")]
    BadName(String),
    #[error("name {0:?} is repeated")]
    RepeatedName(String),
}

/// A piece of a member.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Segment {
    pub flags: u32,
    /// From the start of the file.
    pub offset: u64,
    pub size: u64,
    /// Bytes that it takes in the pack.
    pub stored: u64,
}

impl Segment {
    pub fn is_compressed(&self) -> bool {
        self.flags & SEGMENT_METHOD == ZLIB
    }

    fn end(&self) -> Option<u64> {
        self.offset.checked_add(self.stored)
    }
}

/// One member of a pack.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    /// With `/` between folders.
    pub name: String,
    /// 0x80000000 asks other tools not to extract it; the engine ignores it.
    pub flags: u32,
    pub size: u64,
    /// Bytes that it takes in the pack.
    pub stored: u64,
    pub segments: Vec<Segment>,
    /// The Adler-32 of its contents.
    pub adler: Option<u32>,
}

impl Entry {
    pub fn is_compressed(&self) -> bool {
        self.segments.iter().any(Segment::is_compressed)
    }

    /// Whether this is the authors' notice, a member whose name asks not to
    /// extract the pack. Its data is inside the picture that follows the
    /// header.
    pub fn is_notice(&self) -> bool {
        self.name.contains("protected archive")
            || (self.name.contains("$$$") && self.name.ends_with(".txt"))
    }
}

/// The parts of a pack that a copy keeps.
#[derive(Clone, Debug, Default)]
struct Layout {
    /// Where the offset of the last index is, if the ones before are empty.
    pointer: Option<u64>,
    index_offset: u64,
    /// The last index, and its bytes in the file with flag and sizes.
    index: Vec<u8>,
    stored_index: Vec<u8>,
}

/// A pack open for reading.
pub struct Xp3<R> {
    reader: R,
    entries: Vec<Entry>,
    layout: Layout,
}

impl Xp3<BufReader<File>> {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, Xp3Error> {
        Self::new(BufReader::new(File::open(path)?))
    }
}

impl<R: Read + Seek> Xp3<R> {
    pub fn new(mut reader: R) -> Result<Self, Xp3Error> {
        let len = reader.seek(SeekFrom::End(0))?;
        if len < HEADER_SIZE {
            return Err(Xp3Error::NotXp3);
        }
        reader.seek(SeekFrom::Start(0))?;
        let mut magic = [0; MAGIC.len()];
        reader.read_exact(&mut magic)?;
        if magic != *MAGIC {
            return Err(Xp3Error::NotXp3);
        }
        let mut entries = Vec::new();
        let mut layout = Layout {
            pointer: Some(MAGIC.len() as u64),
            ..Layout::default()
        };
        let mut offset = read_u64(&mut reader)?;
        // The header of version 2.30 points to an empty index inside it, and
        // that one to the real index.
        loop {
            if offset < HEADER_SIZE || offset >= len {
                return Err(Xp3Error::BadIndex("it is outside the pack"));
            }
            reader.seek(SeekFrom::Start(offset))?;
            let (flag, index, stored) = read_index(&mut reader)?;
            parse_index(&index, len, &mut entries)?;
            layout.index_offset = offset;
            if flag & INDEX_CONTINUES == 0 {
                layout.index = index;
                layout.stored_index = stored;
                break;
            }
            let pointer = reader.stream_position()?;
            layout.pointer = layout.pointer.and(index.is_empty().then_some(pointer));
            let next = read_u64(&mut reader)?;
            if next <= offset {
                return Err(Xp3Error::BadIndex("it points back"));
            }
            offset = next;
        }
        Ok(Xp3 {
            reader,
            entries,
            layout,
        })
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The member's contents, with their size and checksum checked.
    pub fn read(&mut self, entry: &Entry) -> Result<Vec<u8>, Xp3Error> {
        let mut data = Vec::new();
        let mut size = 0u64;
        for segment in &entry.segments {
            // One more byte shows data that is too long.
            let limit = segment.size.saturating_add(1);
            self.read_segment(segment, limit, &mut data)?;
            size = size.saturating_add(segment.size);
            if data.len() as u64 != size {
                return Err(Xp3Error::SizeMismatch);
            }
        }
        if size != entry.size {
            return Err(Xp3Error::SizeMismatch);
        }
        if entry.adler.is_some_and(|adler| adler != adler32(&data)) {
            return Err(Xp3Error::ChecksumMismatch);
        }
        Ok(data)
    }

    /// Up to `size` of the first bytes of the contents.
    pub fn read_head(&mut self, entry: &Entry, size: usize) -> Result<Vec<u8>, Xp3Error> {
        let mut data = Vec::new();
        for segment in &entry.segments {
            let left = (size - data.len()) as u64;
            if left == 0 {
                break;
            }
            self.read_segment(segment, left.min(segment.size), &mut data)?;
        }
        Ok(data)
    }

    fn read_segment(
        &mut self,
        segment: &Segment,
        limit: u64,
        out: &mut Vec<u8>,
    ) -> Result<(), Xp3Error> {
        let stored = self.stored(segment)?;
        match segment.flags & SEGMENT_METHOD {
            RAW => stored.take(limit).read_to_end(out)?,
            ZLIB => ZlibDecoder::new(stored)
                .take(limit)
                .read_to_end(out)
                .map_err(zlib_error)?,
            method => return Err(Xp3Error::UnknownMethod(method)),
        };
        Ok(())
    }

    /// The bytes of a segment as the pack has them.
    fn stored(&mut self, segment: &Segment) -> Result<impl Read + '_, Xp3Error> {
        self.reader.seek(SeekFrom::Start(segment.offset))?;
        Ok(self.reader.by_ref().take(segment.stored))
    }

    /// Bytes at the start that a copy keeps: the header and, in many games, a
    /// small picture with the authors' notice in it. `None` if there is no
    /// room for the header before the data.
    fn stub_size(&self) -> Option<u64> {
        let pointer = self.layout.pointer?;
        let data = (self.entries.iter())
            .filter(|entry| !entry.is_notice())
            .flat_map(|entry| &entry.segments)
            .map(|segment| segment.offset);
        let end = data.fold(self.layout.index_offset, u64::min);
        (end >= pointer + 8).then_some(end)
    }
}

fn zlib_error(error: io::Error) -> Xp3Error {
    match error.kind() {
        io::ErrorKind::InvalidInput | io::ErrorKind::InvalidData | io::ErrorKind::UnexpectedEof => {
            Xp3Error::BadData
        }
        _ => Xp3Error::Io(error),
    }
}

fn read_u64(reader: &mut impl Read) -> Result<u64, Xp3Error> {
    let mut bytes = [0; 8];
    match reader.read_exact(&mut bytes) {
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => {
            Err(Xp3Error::BadIndex("it is cut short"))
        }
        result => Ok(result.map(|()| u64::from_le_bytes(bytes))?),
    }
}

/// Reads the index at the reader's position: its flag, its contents and its
/// bytes in the file.
fn read_index(reader: &mut impl Read) -> Result<(u8, Vec<u8>, Vec<u8>), Xp3Error> {
    let mut flag = [0];
    reader.read_exact(&mut flag)?;
    let [flag] = flag;
    let mut file_bytes = vec![flag];
    let number = |file_bytes: &mut Vec<u8>, reader: &mut _| -> Result<u64, Xp3Error> {
        let value = read_u64(reader)?;
        file_bytes.extend(value.to_le_bytes());
        Ok(value)
    };
    let method = u32::from(flag & INDEX_METHOD);
    let stored_size = number(&mut file_bytes, reader)?;
    let size = match method {
        RAW => stored_size,
        ZLIB => number(&mut file_bytes, reader)?,
        _ => return Err(Xp3Error::UnknownMethod(method)),
    };
    let mut stored = Vec::new();
    reader.take(stored_size).read_to_end(&mut stored)?;
    if stored.len() as u64 != stored_size {
        return Err(Xp3Error::BadIndex("it is cut short"));
    }
    file_bytes.extend(&stored);
    if method == RAW {
        return Ok((flag, stored, file_bytes));
    }
    let mut index = Vec::new();
    ZlibDecoder::new(&stored[..])
        .take(size.saturating_add(1))
        .read_to_end(&mut index)
        .map_err(|_| Xp3Error::BadIndex("it does not decompress"))?;
    if index.len() as u64 != size {
        return Err(Xp3Error::BadIndex("it has the wrong size"));
    }
    Ok((flag, index, file_bytes))
}

/// The signature and the body of a chunk of the index.
type Chunk<'a> = ([u8; 4], &'a [u8]);

/// Takes the first chunk off `data`.
fn next_chunk<'a>(data: &mut &'a [u8]) -> Result<Option<Chunk<'a>>, Xp3Error> {
    if data.is_empty() {
        return Ok(None);
    }
    let cut = Xp3Error::BadIndex("a chunk is cut short");
    let Some((head, rest)) = data.split_at_checked(12) else {
        return Err(cut);
    };
    let size = usize::try_from(u64_at(head, 4)).ok();
    let Some((body, rest)) = size.and_then(|size| rest.split_at_checked(size)) else {
        return Err(cut);
    };
    *data = rest;
    Ok(Some(([head[0], head[1], head[2], head[3]], body)))
}

/// Adds the members of an index. Chunks of other kinds, which some games
/// have, are skipped.
fn parse_index(mut index: &[u8], len: u64, entries: &mut Vec<Entry>) -> Result<(), Xp3Error> {
    while let Some((signature, mut body)) = next_chunk(&mut index)? {
        if &signature != b"File" {
            continue;
        }
        let mut entry = Entry::default();
        let mut has_info = false;
        while let Some((signature, data)) = next_chunk(&mut body)? {
            match &signature {
                b"info" => {
                    let short = Xp3Error::BadIndex("a member's name is cut short");
                    if data.len() < INFO_SIZE {
                        return Err(short);
                    }
                    let units = usize::from(u16::from_le_bytes([data[20], data[21]]));
                    let Some(name) = data.get(INFO_SIZE..INFO_SIZE + 2 * units) else {
                        return Err(short);
                    };
                    let units = (name.chunks_exact(2)).map(|c| u16::from_le_bytes([c[0], c[1]]));
                    entry.name = char::decode_utf16(units)
                        .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
                        .collect();
                    entry.flags = u32_at(data, 0);
                    entry.size = u64_at(data, 4);
                    entry.stored = u64_at(data, 12);
                    has_info = true;
                }
                b"segm" => {
                    if data.len() % SEGMENT_SIZE != 0 {
                        return Err(Xp3Error::BadIndex("a member's segments are cut short"));
                    }
                    let segments = data.chunks_exact(SEGMENT_SIZE).map(|s| Segment {
                        flags: u32_at(s, 0),
                        offset: u64_at(s, 4),
                        size: u64_at(s, 12),
                        stored: u64_at(s, 20),
                    });
                    entry.segments.extend(segments);
                }
                b"adlr" => {
                    if data.len() < 4 {
                        return Err(Xp3Error::BadIndex("a member's checksum is cut short"));
                    }
                    entry.adler = Some(u32_at(data, 0));
                }
                _ => {}
            }
        }
        if !has_info {
            return Err(Xp3Error::BadIndex("a member has no name"));
        }
        let is_inside = |s: &Segment| s.end().is_some_and(|end| end <= len);
        if !entry.segments.iter().all(is_inside) {
            return Err(Xp3Error::OutOfBounds(entry.name));
        }
        entries.push(entry);
    }
    Ok(())
}

fn u32_at(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(data[at..at + 4].try_into().expect("four bytes"))
}

fn u64_at(data: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(data[at..at + 8].try_into().expect("eight bytes"))
}

/// The checksum of a member's contents.
pub fn adler32(data: &[u8]) -> u32 {
    const BASE: u32 = 65521;
    let (mut a, mut b) = (1u32, 0u32);
    // The most bytes whose sums fit in 32 bits.
    for chunk in data.chunks(5552) {
        for &byte in chunk {
            a += u32::from(byte);
            b += a;
        }
        a %= BASE;
        b %= BASE;
    }
    b << 16 | a
}

fn deflate(data: &[u8]) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::best());
    encoder
        .write_all(data)
        .and_then(|()| encoder.finish())
        .expect("writing to memory does not fail")
}

fn push_chunk(out: &mut Vec<u8>, signature: &[u8; 4], body: &[u8]) {
    out.extend_from_slice(signature);
    out.extend_from_slice(&(body.len() as u64).to_le_bytes());
    out.extend_from_slice(body);
}

/// Writes a pack member by member.
pub struct Xp3Writer<W> {
    out: W,
    position: u64,
    /// Where the offset of the index goes.
    pointer: u64,
    /// Bytes at the start that are those of the pack it follows.
    stub: u64,
    /// The index of that pack, and its bytes in the file.
    known_index: Option<(Vec<u8>, Vec<u8>)>,
    index: Vec<u8>,
    names: HashSet<String>,
    /// Where the data copied from that pack went, by its offset and size.
    copied: HashMap<(u64, u64), u64>,
}

impl<W: Write + Seek> Xp3Writer<W> {
    /// A pack with the plain header, that every version of the engine reads.
    /// `out` has to be empty.
    pub fn new(mut out: W) -> Result<Self, Xp3Error> {
        out.write_all(MAGIC)?;
        out.write_all(&[0; 8])?;
        Ok(Xp3Writer {
            out,
            position: HEADER_SIZE,
            pointer: MAGIC.len() as u64,
            stub: 0,
            known_index: None,
            index: Vec::new(),
            names: HashSet::new(),
            copied: HashMap::new(),
        })
    }

    /// A pack with the header of `original` and what follows it before the
    /// first member. Copying all its members in their order gives the same
    /// file.
    pub fn like<R: Read + Seek>(mut out: W, original: &mut Xp3<R>) -> Result<Self, Xp3Error> {
        let Some((stub, pointer)) = original.stub_size().zip(original.layout.pointer) else {
            return Self::new(out);
        };
        original.reader.seek(SeekFrom::Start(0))?;
        copy_exact(&mut original.reader, stub, &mut out)?;
        let layout = &original.layout;
        Ok(Xp3Writer {
            out,
            position: stub,
            pointer,
            stub,
            known_index: Some((layout.index.clone(), layout.stored_index.clone())),
            index: Vec::new(),
            names: HashSet::new(),
            copied: HashMap::new(),
        })
    }

    /// Adds a member, compressed if that makes it smaller. `flags` are those
    /// of [`Entry::flags`], 0 for a new one.
    pub fn add(&mut self, name: &str, flags: u32, data: &[u8]) -> Result<(), Xp3Error> {
        self.check_name(name)?;
        let packed = deflate(data);
        let (method, stored) = if packed.len() < data.len() {
            (ZLIB, &packed[..])
        } else {
            (RAW, data)
        };
        let segment = Segment {
            flags: method,
            offset: self.position,
            size: data.len() as u64,
            stored: stored.len() as u64,
        };
        self.out.write_all(stored)?;
        self.position += segment.stored;
        self.push_entry(&Entry {
            name: name.to_owned(),
            flags,
            size: segment.size,
            stored: segment.stored,
            segments: vec![segment],
            adler: Some(adler32(data)),
        });
        Ok(())
    }

    /// Adds a member of another pack with its bytes as they are; members that
    /// share their data still do. All the members copied, and the pack given
    /// to [`Xp3Writer::like`], must be of the same `original`.
    pub fn copy<R: Read + Seek>(
        &mut self,
        original: &mut Xp3<R>,
        entry: &Entry,
    ) -> Result<(), Xp3Error> {
        self.check_name(&entry.name)?;
        let mut entry = entry.clone();
        for segment in &mut entry.segments {
            if segment.end().is_some_and(|end| end <= self.stub) {
                continue;
            }
            let key = (segment.offset, segment.stored);
            segment.offset = match self.copied.get(&key) {
                Some(&offset) => offset,
                None => {
                    let mut stored = original.stored(segment)?;
                    copy_exact(&mut stored, segment.stored, &mut self.out)?;
                    let offset = self.position;
                    self.position += segment.stored;
                    self.copied.insert(key, offset);
                    offset
                }
            };
        }
        self.push_entry(&entry);
        Ok(())
    }

    /// The engine does not tell upper from lower case.
    fn check_name(&mut self, name: &str) -> Result<(), Xp3Error> {
        if name.is_empty() || name.encode_utf16().count() > usize::from(u16::MAX) {
            return Err(Xp3Error::BadName(name.to_owned()));
        }
        if !self.names.insert(name.to_lowercase()) {
            return Err(Xp3Error::RepeatedName(name.to_owned()));
        }
        Ok(())
    }

    fn push_entry(&mut self, entry: &Entry) {
        let units: Vec<u16> = entry.name.encode_utf16().collect();
        let mut info = entry.flags.to_le_bytes().to_vec();
        info.extend(entry.size.to_le_bytes());
        info.extend(entry.stored.to_le_bytes());
        info.extend((units.len() as u16).to_le_bytes());
        info.extend(units.iter().flat_map(|unit| unit.to_le_bytes()));
        let mut segments = Vec::with_capacity(entry.segments.len() * SEGMENT_SIZE);
        for segment in &entry.segments {
            segments.extend(segment.flags.to_le_bytes());
            segments.extend(segment.offset.to_le_bytes());
            segments.extend(segment.size.to_le_bytes());
            segments.extend(segment.stored.to_le_bytes());
        }
        let mut body = Vec::new();
        push_chunk(&mut body, b"info", &info);
        push_chunk(&mut body, b"segm", &segments);
        if let Some(adler) = entry.adler {
            push_chunk(&mut body, b"adlr", &adler.to_le_bytes());
        }
        push_chunk(&mut self.index, b"File", &body);
    }

    /// Writes the index and returns the output.
    pub fn finish(mut self) -> Result<W, Xp3Error> {
        match &self.known_index {
            // The makers' zlib gives other bytes for the same index.
            Some((index, stored)) if *index == self.index => self.out.write_all(stored)?,
            _ => {
                let packed = deflate(&self.index);
                self.out.write_all(&[ZLIB as u8])?;
                self.out.write_all(&(packed.len() as u64).to_le_bytes())?;
                self.out
                    .write_all(&(self.index.len() as u64).to_le_bytes())?;
                self.out.write_all(&packed)?;
            }
        }
        self.out.seek(SeekFrom::Start(self.pointer))?;
        self.out.write_all(&self.position.to_le_bytes())?;
        self.out.flush()?;
        Ok(self.out)
    }
}

fn copy_exact(from: &mut impl Read, size: u64, to: &mut impl Write) -> Result<(), Xp3Error> {
    if io::copy(&mut from.take(size), to)? != size {
        return Err(io::Error::from(io::ErrorKind::UnexpectedEof).into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    const NOTICE: &str = "$$$ This is a protected archive. $$$.txt";

    fn open(file: &[u8]) -> Result<Xp3<Cursor<&[u8]>>, Xp3Error> {
        Xp3::new(Cursor::new(file))
    }

    fn write(members: &[(&str, &[u8])]) -> Vec<u8> {
        let mut writer = Xp3Writer::new(Cursor::new(Vec::new())).unwrap();
        for (name, data) in members {
            writer.add(name, 0, data).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    fn contents(file: &[u8]) -> Vec<(String, Vec<u8>)> {
        let mut pack = open(file).unwrap();
        let entries = pack.entries().to_vec();
        (entries.iter())
            .map(|entry| (entry.name.clone(), pack.read(entry).unwrap()))
            .collect()
    }

    fn entry(name: &str, segments: &[(u32, u64, u64, u64)], data: &[u8]) -> Entry {
        Entry {
            name: name.to_owned(),
            flags: 0x8000_0000,
            size: data.len() as u64,
            stored: segments.iter().map(|s| s.3).sum(),
            segments: (segments.iter())
                .map(|&(flags, offset, size, stored)| Segment {
                    flags,
                    offset,
                    size,
                    stored,
                })
                .collect(),
            adler: Some(adler32(data)),
        }
    }

    /// A pack as the game's: the 2.30 header, a picture with the notice in
    /// it, shared data, two segments, and an index that is not compressed.
    fn game_pack() -> Vec<u8> {
        let mut file = MAGIC.to_vec();
        file.extend(0x17u64.to_le_bytes());
        file.extend(1u32.to_le_bytes());
        file.push(0x80);
        file.extend([0; 8]);
        file.extend([0; 8]);
        assert_eq!(file.len(), 40);
        file.extend(b"<picture notice picture>");
        let one = file.len() as u64;
        file.extend(b"shared");
        let two = file.len() as u64;
        let packed = {
            let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
            encoder.write_all(&[b'a'; 500]).unwrap();
            encoder.finish().unwrap()
        };
        file.extend(&packed);
        file.extend(b"tail");
        let size = packed.len() as u64;
        let mut long = vec![b'a'; 500];
        long.extend(b"tail");
        let entries = [
            entry(NOTICE, &[(0, 49, 6, 6)], b"notice"),
            entry("dir/B.ogg", &[(0, one, 6, 6)], b"shared"),
            entry(
                "a.txt",
                &[(1, two, 500, size), (0, two + size, 4, 4)],
                &long,
            ),
            entry("dir/c.ogg", &[(0, one, 6, 6)], b"shared"),
        ];
        let mut writer = Xp3Writer::new(Cursor::new(Vec::new())).unwrap();
        for entry in &entries {
            writer.push_entry(entry);
        }
        let end = file.len() as u64;
        file[32..40].copy_from_slice(&end.to_le_bytes());
        file.push(0);
        file.extend((writer.index.len() as u64).to_le_bytes());
        file.extend(&writer.index);
        file
    }

    #[test]
    fn packs_round_trip() {
        let members: [(&str, &[u8]); 3] =
            [("絵/a.txt", &[7; 1000]), ("b.bin", b"\x01\x02"), ("e", b"")];
        let file = write(&members);
        let expected: Vec<_> = members.map(|(n, d)| (n.to_owned(), d.to_vec())).into();
        assert_eq!(contents(&file), expected);
        let mut pack = open(&file).unwrap();
        let entries = pack.entries().to_vec();
        assert!(entries[0].is_compressed() && !entries[1].is_compressed());
        assert_eq!(pack.read_head(&entries[0], 16).unwrap(), [7; 16]);
        assert_eq!(pack.read_head(&entries[1], 16).unwrap(), [1, 2]);
    }

    #[test]
    fn a_copy_keeps_every_byte() {
        for file in [game_pack(), write(&[("a", b"data"), ("b", &[1; 99])])] {
            let mut pack = open(&file).unwrap();
            let entries = pack.entries().to_vec();
            let mut writer = Xp3Writer::like(Cursor::new(Vec::new()), &mut pack).unwrap();
            for entry in &entries {
                writer.copy(&mut pack, entry).unwrap();
            }
            assert!(writer.finish().unwrap().into_inner() == file);
        }
    }

    #[test]
    fn an_edited_member_does_not_change_the_rest() {
        let file = game_pack();
        let mut expected = contents(&file);
        let mut pack = open(&file).unwrap();
        let entries = pack.entries().to_vec();
        assert_eq!(pack.read_head(&entries[2], 502).unwrap()[498..], *b"aata");
        let mut writer = Xp3Writer::like(Cursor::new(Vec::new()), &mut pack).unwrap();
        for (i, entry) in entries.iter().enumerate() {
            if i == 1 {
                writer.add(&entry.name, entry.flags, b"edited").unwrap();
            } else {
                writer.copy(&mut pack, entry).unwrap();
            }
        }
        let new = writer.finish().unwrap().into_inner();
        assert_eq!(new[..32], file[..32]);
        assert_eq!(new[40..64], file[40..64]);
        expected[1].1 = b"edited".to_vec();
        assert_eq!(contents(&new), expected);
        let flags: Vec<_> = (open(&new).unwrap().entries().iter())
            .map(|e| e.flags)
            .collect();
        assert_eq!(flags, [0x8000_0000; 4]);
    }

    #[test]
    fn damaged_packs_are_errors() {
        for file in [game_pack(), write(&[("a", b"data")])] {
            for len in 0..file.len() {
                assert!(open(&file[..len]).is_err(), "{len}");
            }
        }
        let mut file = game_pack();
        file[64] ^= 1;
        let mut pack = open(&file).unwrap();
        let entries = pack.entries().to_vec();
        let result = pack.read(&entries[1]);
        assert!(matches!(result, Err(Xp3Error::ChecksumMismatch)));
        let mut entry = entries[0].clone();
        entry.segments[0].flags = 2;
        let result = pack.read(&entry);
        assert!(matches!(result, Err(Xp3Error::UnknownMethod(2))));
        entry.segments[0].flags = 1;
        assert!(matches!(pack.read(&entry), Err(Xp3Error::BadData)));
        entry.segments[0].flags = 0;
        entry.segments[0].size = 5;
        assert!(matches!(pack.read(&entry), Err(Xp3Error::SizeMismatch)));
        // An index that points to itself.
        let mut file = game_pack();
        file[32..40].copy_from_slice(&0x17u64.to_le_bytes());
        assert!(matches!(open(&file), Err(Xp3Error::BadIndex(_))));
    }

    #[test]
    fn the_writer_checks_its_names() {
        let mut writer = Xp3Writer::new(Cursor::new(Vec::new())).unwrap();
        writer.add("a", 0, b"").unwrap();
        let result = writer.add("A", 0, b"");
        assert!(matches!(result, Err(Xp3Error::RepeatedName(_))));
        assert!(matches!(writer.add("", 0, b""), Err(Xp3Error::BadName(_))));
        let long = "x".repeat(0x10000);
        assert!(matches!(
            writer.add(&long, 0, b""),
            Err(Xp3Error::BadName(_))
        ));
    }

    #[test]
    fn adler32_is_the_standard_one() {
        assert_eq!(adler32(b""), 1);
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
        // As zlib gives them, past the size of a chunk.
        assert_eq!(adler32(&[0xFF; 20000]), 0x9F51_D664);
    }
}
