//! `.TCD` pack archives (`DATA.TCD` … `DATA4.TCD`), signature `TCD3`.
//!
//! Reversed from `Tcd_OpenPacks` (`0x432340`), `Tcd_FindEntry`
//! (`0x432b60`, `0x432a40`) and the member readers (`0x432cf0`).
//!
//! ```text
//! 0x00  "TCD3"
//! 0x04  u32        member count (all sections)
//! 0x08  section[5] 0x20 bytes each, in this order: TCT, TSF, SPD, OGG, WAV
//!         +0x00 u32  data size (index offset - 0xA8 for a one-section pack)
//!         +0x04 u32  index offset (0 = section absent)
//!         +0x08 u32  directory count          (≤ 0xFF)
//!         +0x0C u32  directory name length    (≤ 0x40)
//!         +0x10 u32  file count               (≤ 0x27FF)
//!         +0x14 u32  file name length         (≤ 0x40)
//!         +0x18 u32  TCT only: label count    (≤ 0x27FFFF)
//!         +0x1C u32  TCT only: label length   (≤ 0x20)
//! 0xA8  member data
//! index (at the section's index offset):
//!         dir names   dir_count × dir_name_len bytes, each byte + key
//!         dirs        dir_count × { u32 files, u32 name offset, u32 first index, u32 0 }
//!         file names  file_count × file_name_len bytes, each byte + key
//!         offsets     (file_count + 1) × u32, absolute; size = next - this
//!         TCT only, the label table (see [`Labels`])
//! ```
//!
//! Names are stored without extension (the section gives it) and padded
//! with NULs to the fixed length. The engine asks for `DIR\NAME`
//! (e.g. `GD\SYS\T_TCLOGO`): it finds the directory, then the name inside
//! that directory's run of files.

use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::path::Path;

use thiserror::Error;

/// Signature at offset 0.
pub const MAGIC: &[u8; 4] = b"TCD3";
/// Size of the file header (signature, count and five section records).
pub const HEADER_SIZE: usize = 0xA8;
/// Size of one section record.
pub const SECTION_RECORD_SIZE: usize = 0x20;
/// Size of one directory record.
pub const DIR_RECORD_SIZE: usize = 16;

// Limits the engine enforces (`Tcd_OpenPacks` raises error 3 past them).
const MAX_DIRS: u32 = 0xFF;
const MAX_FILES: u32 = 0x27FF;
const MAX_NAME_LEN: u32 = 0x40;
const MAX_LABELS: u32 = 0x27_FFFF;
const MAX_LABEL_LEN: u32 = 0x20;

/// The five member kinds, one per section, in header order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    /// Compiled scripts.
    Tct,
    /// Unused in 果てしなく青い; kept for completeness.
    Tsf,
    /// Images.
    Spd,
    /// Ogg Vorbis music, voices and effects.
    Ogg,
    /// Unused in 果てしなく青い; kept for completeness.
    Wav,
}

impl Kind {
    /// Every kind, in section order.
    pub const ALL: [Kind; 5] = [Kind::Tct, Kind::Tsf, Kind::Spd, Kind::Ogg, Kind::Wav];

    /// Extension appended to member names (table at `0x45b880`).
    pub fn extension(self) -> &'static str {
        match self {
            Kind::Tct => "TCT",
            Kind::Tsf => "TSF",
            Kind::Spd => "SPD",
            Kind::Ogg => "OGG",
            Kind::Wav => "WAV",
        }
    }

    /// Value added to every name byte of this section (table at
    /// `0x45b894`); readers subtract it.
    pub fn name_key(self) -> u8 {
        match self {
            Kind::Tct => 0x40,
            Kind::Tsf => 0x51,
            Kind::Spd => 0x98,
            Kind::Ogg | Kind::Wav => 0x13,
        }
    }

    fn from_index(index: usize) -> Kind {
        Kind::ALL[index]
    }
}

/// Errors produced while reading a pack.
#[derive(Debug, Error)]
pub enum PackError {
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("not a TCD3 pack (signature {0:02x?})")]
    BadMagic([u8; 4]),
    #[error("{kind:?} section: {field} = {value} is over the engine limit {limit}")]
    OverLimit {
        kind: Kind,
        field: &'static str,
        value: u32,
        limit: u32,
    },
    #[error("{kind:?} section: index at {offset:#x} does not fit in a {file_size}-byte file")]
    IndexOutOfBounds {
        kind: Kind,
        offset: u64,
        file_size: u64,
    },
    #[error("{kind:?} section: directory {dir} lists files {first}..{end} of {count}")]
    BadDirectory {
        kind: Kind,
        dir: usize,
        first: u32,
        end: u64,
        count: u32,
    },
    #[error("{kind:?} section: member {index} spans {start:#x}..{end:#x}, outside the data")]
    BadMember {
        kind: Kind,
        index: usize,
        start: u32,
        end: u32,
    },
    #[error("header counts {header} members but the sections list {listed}")]
    CountMismatch { header: u32, listed: usize },
    #[error("name {name:?} does not fit in {len} bytes of Shift-JIS")]
    BadName { name: String, len: u32 },
    #[error("directory {0:?} appears in two separate runs of members")]
    SplitDirectory(String),
    #[error("member {index} is {got} bytes, the builder was told {expected}")]
    SizeChanged {
        index: usize,
        got: usize,
        expected: u32,
    },
    #[error("pack would be larger than 4 GiB")]
    TooLarge,
}

/// One section record of the header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub kind: Kind,
    pub data_size: u32,
    pub index_offset: u32,
    pub dir_count: u32,
    pub dir_name_len: u32,
    pub file_count: u32,
    pub file_name_len: u32,
    /// TCT only: number of labels.
    pub label_count: u32,
    /// TCT only: bytes per label name.
    pub label_len: u32,
}

/// A member of a pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Full name as the engine asks for it plus the extension,
    /// e.g. `GD\SYS\T_TCLOGO.SPD`.
    pub name: String,
    /// Directory, e.g. `GD\SYS`.
    pub dir: String,
    /// Name without directory or extension, e.g. `T_TCLOGO`.
    pub stem: String,
    pub kind: Kind,
    /// Index within its section (the engine's member number).
    pub index: u32,
    /// Absolute byte offset in the pack.
    pub offset: u64,
    pub size: u64,
}

impl Entry {
    /// The name without extension, as scripts and the engine write it
    /// (`GD\SYS\T_TCLOGO`).
    pub fn path(&self) -> String {
        format!("{}\\{}", self.dir, self.stem)
    }
}

/// The TCT section's label table, read after its offsets.
///
/// ```text
/// first   (file_count + 1) × u32   index of each script's first label
/// offsets label_count × u32        label position inside its script
/// names   label_count × label_len  each byte - 0x7C (the engine adds 0x7C)
/// extra   (file_count + 1) × u32   per-script value, last ≤ 0x3FFFF
///                                  (meaning not yet known)
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Labels {
    pub first: Vec<u32>,
    pub offsets: Vec<u32>,
    pub names: Vec<String>,
    pub extra: Vec<u32>,
}

impl Labels {
    /// The `(name, offset)` labels of script number `file`.
    pub fn of_script(&self, file: usize) -> impl Iterator<Item = (&str, u32)> {
        let start = self.first.get(file).copied().unwrap_or(0) as usize;
        let end = self.first.get(file + 1).copied().unwrap_or(0) as usize;
        let end = end.min(self.names.len());
        let start = start.min(end);
        self.names[start..end]
            .iter()
            .map(String::as_str)
            .zip(self.offsets[start..end].iter().copied())
    }
}

/// An open `.TCD` pack.
#[derive(Debug)]
pub struct Pack<R> {
    reader: R,
    count: u32,
    sections: Vec<Section>,
    entries: Vec<Entry>,
    labels: Option<Labels>,
}

impl Pack<BufReader<File>> {
    /// Opens a pack file.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, PackError> {
        Self::from_reader(BufReader::new(File::open(path)?))
    }
}

impl<R: Read + Seek> Pack<R> {
    /// Reads the header and every section index.
    pub fn from_reader(mut reader: R) -> Result<Self, PackError> {
        let file_size = reader.seek(SeekFrom::End(0))?;
        reader.seek(SeekFrom::Start(0))?;
        let mut header = [0u8; HEADER_SIZE];
        reader.read_exact(&mut header)?;
        let magic: [u8; 4] = header[..4].try_into().unwrap();
        if &magic != MAGIC {
            return Err(PackError::BadMagic(magic));
        }
        let count = u32_at(&header, 4);

        let mut sections = Vec::new();
        let mut entries = Vec::new();
        let mut labels = None;
        for (i, record) in header[8..].chunks_exact(SECTION_RECORD_SIZE).enumerate() {
            let kind = Kind::from_index(i);
            let field = |n: usize| u32_at(record, n * 4);
            let section = Section {
                kind,
                data_size: field(0),
                index_offset: field(1),
                dir_count: field(2),
                dir_name_len: field(3),
                file_count: field(4),
                file_name_len: field(5),
                label_count: if kind == Kind::Tct { field(6) } else { 0 },
                label_len: if kind == Kind::Tct { field(7) } else { 0 },
            };
            if section.index_offset == 0 {
                continue;
            }
            check_limits(&section)?;
            reader.seek(SeekFrom::Start(section.index_offset.into()))?;
            let index_size = section_index_size(&section);
            if u64::from(section.index_offset) + index_size > file_size {
                return Err(PackError::IndexOutOfBounds {
                    kind,
                    offset: section.index_offset.into(),
                    file_size,
                });
            }
            let mut index = vec![0u8; index_size as usize];
            reader.read_exact(&mut index)?;
            let (new_entries, new_labels) = parse_index(&section, &index)?;
            entries.extend(new_entries);
            if new_labels.is_some() {
                labels = new_labels;
            }
            sections.push(section);
        }
        if entries.len() != count as usize {
            return Err(PackError::CountMismatch {
                header: count,
                listed: entries.len(),
            });
        }
        Ok(Self {
            reader,
            count,
            sections,
            entries,
            labels,
        })
    }

    /// Member count from the header.
    pub fn count(&self) -> u32 {
        self.count
    }

    /// The sections present in this pack.
    pub fn sections(&self) -> &[Section] {
        &self.sections
    }

    /// Every member, section by section, in index order.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The TCT label table, if the pack holds scripts.
    pub fn labels(&self) -> Option<&Labels> {
        self.labels.as_ref()
    }

    /// Finds a member by name: `GD\SYS\T_TCLOGO`, with or without the
    /// extension, `/` or `\`, any case.
    pub fn find(&self, name: &str) -> Option<&Entry> {
        let wanted = name.replace('/', "\\").to_ascii_uppercase();
        self.entries.iter().find(|e| {
            let full = e.name.to_ascii_uppercase();
            full == wanted
                || full
                    .rsplit_once('.')
                    .is_some_and(|(stem, _)| stem == wanted)
        })
    }

    /// Reads a member as stored.
    pub fn read(&mut self, entry: &Entry) -> Result<Vec<u8>, PackError> {
        self.reader.seek(SeekFrom::Start(entry.offset))?;
        let mut data = vec![0u8; entry.size as usize];
        self.reader.read_exact(&mut data)?;
        Ok(data)
    }
}

fn check_limits(s: &Section) -> Result<(), PackError> {
    let checks = [
        ("directory count", s.dir_count, MAX_DIRS),
        ("directory name length", s.dir_name_len, MAX_NAME_LEN),
        ("file count", s.file_count, MAX_FILES),
        ("file name length", s.file_name_len, MAX_NAME_LEN),
        ("label count", s.label_count, MAX_LABELS),
        ("label length", s.label_len, MAX_LABEL_LEN),
    ];
    for (field, value, limit) in checks {
        if value > limit {
            return Err(PackError::OverLimit {
                kind: s.kind,
                field,
                value,
                limit,
            });
        }
    }
    Ok(())
}

fn section_index_size(s: &Section) -> u64 {
    let dirs = u64::from(s.dir_count);
    let files = u64::from(s.file_count);
    let mut size = dirs * u64::from(s.dir_name_len)
        + dirs * DIR_RECORD_SIZE as u64
        + files * u64::from(s.file_name_len)
        + (files + 1) * 4;
    if s.kind == Kind::Tct {
        let labels = u64::from(s.label_count);
        size += (files + 1) * 4 + labels * 4 + labels * u64::from(s.label_len) + (files + 1) * 4;
    }
    size
}

/// Splits a run of fixed-length names, undoing the section key.
fn names(bytes: &[u8], len: usize, key: u8) -> Vec<String> {
    if len == 0 {
        return Vec::new();
    }
    bytes
        .chunks_exact(len)
        .map(|chunk| {
            let raw: Vec<u8> = chunk.iter().map(|b| b.wrapping_sub(key)).collect();
            let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
            decode_sjis(&raw[..end])
        })
        .collect()
}

pub(crate) fn decode_sjis(bytes: &[u8]) -> String {
    encoding_rs::SHIFT_JIS
        .decode_without_bom_handling(bytes)
        .0
        .into_owned()
}

fn parse_index(s: &Section, index: &[u8]) -> Result<(Vec<Entry>, Option<Labels>), PackError> {
    let key = s.kind.name_key();
    let dirs = s.dir_count as usize;
    let files = s.file_count as usize;
    let mut pos = 0;
    let mut take = |n: usize| {
        let slice = &index[pos..pos + n];
        pos += n;
        slice
    };
    let dir_names = names(
        take(dirs * s.dir_name_len as usize),
        s.dir_name_len as usize,
        key,
    );
    let dir_records: Vec<[u32; 4]> = take(dirs * DIR_RECORD_SIZE)
        .chunks_exact(DIR_RECORD_SIZE)
        .map(|r| std::array::from_fn(|i| u32_at(r, i * 4)))
        .collect();
    let file_names = names(
        take(files * s.file_name_len as usize),
        s.file_name_len as usize,
        key,
    );
    let offsets = u32s(take((files + 1) * 4));

    let data_start = HEADER_SIZE as u32;
    for i in 0..files {
        let (start, end) = (offsets[i], offsets[i + 1]);
        if start < data_start || end < start || end > s.index_offset {
            return Err(PackError::BadMember {
                kind: s.kind,
                index: i,
                start,
                end,
            });
        }
    }

    let mut entries = vec![None; files];
    for (d, record) in dir_records.iter().enumerate() {
        let [count, name_offset, first, _] = *record;
        let end = u64::from(first) + u64::from(count);
        let name_len = s.file_name_len.max(1);
        let name_first = name_offset / name_len;
        if end > files as u64 || name_offset % name_len != 0 || name_first != first {
            return Err(PackError::BadDirectory {
                kind: s.kind,
                dir: d,
                first,
                end,
                count: s.file_count,
            });
        }
        for i in first as usize..end as usize {
            let dir = dir_names[d].clone();
            let stem = file_names[i].clone();
            entries[i] = Some(Entry {
                name: format!("{dir}\\{stem}.{}", s.kind.extension()),
                dir,
                stem,
                kind: s.kind,
                index: i as u32,
                offset: offsets[i].into(),
                size: (offsets[i + 1] - offsets[i]).into(),
            });
        }
    }
    let entries: Vec<Entry> = entries.into_iter().flatten().collect();
    if entries.len() != files {
        return Err(PackError::BadDirectory {
            kind: s.kind,
            dir: dirs,
            first: entries.len() as u32,
            end: files as u64,
            count: s.file_count,
        });
    }

    let labels = (s.kind == Kind::Tct).then(|| {
        let count = s.label_count as usize;
        let len = s.label_len as usize;
        let first = u32s(take((files + 1) * 4));
        let label_offsets = u32s(take(count * 4));
        // The engine adds 0x7C to every byte, i.e. the key is 0x84.
        let names = names(take(count * len), len, 0x84);
        let extra = u32s(take((files + 1) * 4));
        Labels {
            first,
            offsets: label_offsets,
            names,
            extra,
        }
    });
    Ok((entries, labels))
}

/// A member to write with [`PackBuilder`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewMember {
    /// Directory, without a trailing `\` (`GD\SYS`).
    pub dir: String,
    /// File name without extension.
    pub stem: String,
    pub size: u32,
}

/// Writes a single-section pack, as all the shipped packs are.
///
/// Members keep their order; each directory's members must be one
/// contiguous run (the engine looks them up that way). Names are encoded
/// to Shift-JIS, NUL-padded to the given lengths and shifted by the
/// section key; the shipped packs come out byte for byte the same.
#[derive(Debug, Clone)]
pub struct PackBuilder {
    pub kind: Kind,
    pub dir_name_len: u32,
    pub file_name_len: u32,
    pub members: Vec<NewMember>,
    /// TCT packs: the label table.
    pub labels: Option<Labels>,
    /// TCT packs: bytes per label name.
    pub label_len: u32,
}

impl PackBuilder {
    /// A builder that recreates the layout of an existing pack.
    pub fn like<R: Read + Seek>(pack: &Pack<R>) -> Option<Self> {
        let [section] = pack.sections() else {
            return None;
        };
        Some(Self {
            kind: section.kind,
            dir_name_len: section.dir_name_len,
            file_name_len: section.file_name_len,
            members: pack
                .entries()
                .iter()
                .map(|e| NewMember {
                    dir: e.dir.clone(),
                    stem: e.stem.clone(),
                    size: e.size as u32,
                })
                .collect(),
            labels: pack.labels().cloned(),
            label_len: section.label_len,
        })
    }

    /// The header and index; the member data goes between them.
    fn layout(&self) -> Result<(Vec<u8>, Vec<u8>), PackError> {
        let key = self.kind.name_key();
        let encode = |name: &str, len: u32| -> Result<Vec<u8>, PackError> {
            let (bytes, _, bad) = encoding_rs::SHIFT_JIS.encode(name);
            if bad || bytes.len() > len as usize {
                return Err(PackError::BadName {
                    name: name.into(),
                    len,
                });
            }
            let mut out: Vec<u8> = bytes.iter().map(|b| b.wrapping_add(key)).collect();
            out.resize(len as usize, key);
            Ok(out)
        };
        // Directory runs in order of appearance.
        let mut dirs: Vec<(&str, u32, u32)> = Vec::new(); // name, first, count
        for (i, m) in self.members.iter().enumerate() {
            match dirs.last_mut() {
                Some((name, _, count)) if *name == m.dir => *count += 1,
                _ => {
                    if dirs.iter().any(|(name, _, _)| *name == m.dir) {
                        return Err(PackError::SplitDirectory(m.dir.clone()));
                    }
                    dirs.push((&m.dir, i as u32, 1));
                }
            }
        }
        let files = self.members.len() as u32;
        let mut index = Vec::new();
        for (name, _, _) in &dirs {
            index.extend(encode(name, self.dir_name_len)?);
        }
        for &(_, first, count) in &dirs {
            for v in [count, first * self.file_name_len, first, 0] {
                index.extend_from_slice(&v.to_le_bytes());
            }
        }
        for m in &self.members {
            index.extend(encode(&m.stem, self.file_name_len)?);
        }
        let mut offset = HEADER_SIZE as u64;
        for m in &self.members {
            index.extend_from_slice(&(offset as u32).to_le_bytes());
            offset += u64::from(m.size);
        }
        if offset > u64::from(u32::MAX) {
            return Err(PackError::TooLarge);
        }
        let index_offset = offset as u32;
        index.extend_from_slice(&index_offset.to_le_bytes());
        let (label_count, label_len) = match &self.labels {
            Some(l) if self.kind == Kind::Tct => {
                let len = self.label_len;
                let rows = files as usize + 1;
                if l.first.len() != rows || l.extra.len() != rows {
                    return Err(PackError::CountMismatch {
                        header: rows as u32,
                        listed: l.first.len().min(l.extra.len()),
                    });
                }
                if l.offsets.len() != l.names.len() {
                    return Err(PackError::CountMismatch {
                        header: l.names.len() as u32,
                        listed: l.offsets.len(),
                    });
                }
                for v in l.first.iter().chain(&l.offsets) {
                    index.extend_from_slice(&v.to_le_bytes());
                }
                for n in &l.names {
                    let mut raw = encode(n, len)?;
                    // Label names use their own key, 0x84.
                    for b in &mut raw {
                        *b = b.wrapping_sub(key).wrapping_add(0x84);
                    }
                    index.extend(raw);
                }
                for v in &l.extra {
                    index.extend_from_slice(&v.to_le_bytes());
                }
                (l.names.len() as u32, len)
            }
            _ => (0, 0),
        };
        let mut header = vec![0u8; HEADER_SIZE];
        header[..4].copy_from_slice(MAGIC);
        header[4..8].copy_from_slice(&files.to_le_bytes());
        let slot = Kind::ALL.iter().position(|&k| k == self.kind).unwrap();
        let fields = [
            index_offset - HEADER_SIZE as u32,
            index_offset,
            dirs.len() as u32,
            self.dir_name_len,
            files,
            self.file_name_len,
            label_count,
            label_len,
        ];
        let at = 8 + slot * SECTION_RECORD_SIZE;
        for (i, v) in fields.iter().enumerate() {
            header[at + 4 * i..at + 4 * i + 4].copy_from_slice(&v.to_le_bytes());
        }
        let section = Section {
            kind: self.kind,
            data_size: fields[0],
            index_offset,
            dir_count: fields[2],
            dir_name_len: self.dir_name_len,
            file_count: files,
            file_name_len: self.file_name_len,
            label_count,
            label_len,
        };
        check_limits(&section)?;
        Ok((header, index))
    }

    /// Writes the pack; `data(i)` gives member `i`'s bytes, of the size
    /// given in [`NewMember::size`].
    pub fn write<W: Write>(
        &self,
        mut out: W,
        mut data: impl FnMut(usize) -> io::Result<Vec<u8>>,
    ) -> Result<(), PackError> {
        let (header, index) = self.layout()?;
        out.write_all(&header)?;
        for (i, m) in self.members.iter().enumerate() {
            let bytes = data(i)?;
            if bytes.len() != m.size as usize {
                return Err(PackError::SizeChanged {
                    index: i,
                    got: bytes.len(),
                    expected: m.size,
                });
            }
            out.write_all(&bytes)?;
        }
        out.write_all(&index)?;
        Ok(())
    }

    /// The header and the index alone, as they will be written.
    pub fn header_and_index(&self) -> Result<(Vec<u8>, Vec<u8>), PackError> {
        self.layout()
    }
}

fn u32s(bytes: &[u8]) -> Vec<u32> {
    bytes.chunks_exact(4).map(|c| u32_at(c, 0)).collect()
}

pub(crate) fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}
