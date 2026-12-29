//! `Scene.pck`, all the compiled scenes of the game: a header with the places
//! of ten tables, the names of the global variables and commands, the names of
//! the scenes, and the scenes. Each is an LZ block under the engine's table
//! and, in most games, a 16-byte key of the game.

use std::collections::BTreeMap;
use std::io::{self, Write};

use thiserror::Error;

use crate::crypto::{KNOWN_KEYS, Key, SCENE_TABLE, xor};
use crate::lz::{self, LzError, Variant};
use crate::{u32_at, utf16_units};

/// The size of the header, ten pairs of place and count, whether there is a
/// key, and the size of a header of the source.
const HEADER_SIZE: usize = 92;
const TABLES: usize = 10;
const SCENE_NAME_INDEX: usize = 6;
const SCENE_NAMES: usize = 7;
const SCENE_INFO: usize = 8;
const SCENE_DATA: usize = 9;

/// Every scene starts with the size of its own header.
const SCENE_HEADER_SIZE: u32 = 0x84;

#[derive(Debug, Error)]
pub enum PckError {
    #[error("not a Scene.pck")]
    NotPck,
    #[error("the pack is cut short")]
    CutShort,
    #[error("the pack has {names} names for {scenes} scenes")]
    BadCount { names: usize, scenes: usize },
    #[error("the key of the pack was not found")]
    KeyNotFound,
    #[error("the pack has no scene {0}")]
    NoScene(usize),
    #[error("the pack's tables are in an order that cannot be written")]
    BadOrder,
    #[error("the pack would be too large")]
    TooLarge,
    #[error(transparent)]
    Lz(#[from] LzError),
    #[error(transparent)]
    Io(#[from] io::Error),
}

/// A `Scene.pck` in memory.
#[derive(Clone, Debug)]
pub struct ScenePck {
    file: Vec<u8>,
    /// Place and count of each table.
    tables: [(usize, usize); TABLES],
    names: Vec<String>,
    /// Place in the file and size of each scene.
    scenes: Vec<(usize, usize)>,
    key: Option<Key>,
}

impl ScenePck {
    /// Reads the pack and, if it uses a key, finds it.
    pub fn parse(file: Vec<u8>) -> Result<Self, PckError> {
        if file.len() < HEADER_SIZE {
            return Err(PckError::NotPck);
        }
        let read = |at: usize| {
            let value = u32_at(&file, at).ok_or(PckError::CutShort)?;
            Ok::<_, PckError>(value as usize)
        };
        if read(0)? != HEADER_SIZE {
            return Err(PckError::NotPck);
        }
        let mut tables = [(0, 0); TABLES];
        for (i, table) in tables.iter_mut().enumerate() {
            *table = (read(4 + 8 * i)?, read(8 + 8 * i)?);
        }
        let has_key = read(4 + 8 * TABLES)? != 0;

        let pairs = |table: usize| {
            let (start, count) = tables[table];
            let end = count.checked_mul(8).and_then(|n| n.checked_add(start));
            let bytes = end.and_then(|end| file.get(start..end));
            let pairs = bytes.ok_or(PckError::CutShort)?.chunks_exact(8);
            Ok::<_, PckError>(pairs.map(|pair| {
                let (a, b) = pair.split_at(4);
                let value = |v: &[u8]| u32::from_le_bytes([v[0], v[1], v[2], v[3]]) as usize;
                (value(a), value(b))
            }))
        };
        // A part of the data of a table, checked.
        let place = |table: usize, offset: usize, size: usize| {
            let start = tables[table].0.checked_add(offset);
            let end = start.and_then(|start| start.checked_add(size));
            match (start, end) {
                (Some(start), Some(end)) if end <= file.len() => Ok((start, size)),
                _ => Err(PckError::CutShort),
            }
        };
        // Also without scenes, as the pack is written from here.
        place(SCENE_DATA, 0, 0)?;
        // Names do not share their text, so this much is all that fits.
        let mut left = file.len();
        let names: Vec<String> = pairs(SCENE_NAME_INDEX)?
            .map(|(offset, length)| {
                let bytes = offset.checked_mul(2).zip(length.checked_mul(2));
                let (offset, size) = bytes.ok_or(PckError::CutShort)?;
                let (start, size) = place(SCENE_NAMES, offset, size)?;
                left = left.checked_sub(size).ok_or(PckError::NotPck)?;
                let units: Vec<u16> = utf16_units(&file[start..start + size]).collect();
                Ok(String::from_utf16_lossy(&units))
            })
            .collect::<Result<_, PckError>>()?;
        let scenes: Vec<_> = pairs(SCENE_INFO)?
            .map(|(offset, size)| place(SCENE_DATA, offset, size))
            .collect::<Result<_, _>>()?;
        if names.len() != scenes.len() {
            return Err(PckError::BadCount {
                names: names.len(),
                scenes: scenes.len(),
            });
        }

        let mut pack = Self {
            file,
            tables,
            names,
            scenes,
            key: None,
        };
        if has_key {
            let known = KNOWN_KEYS.iter().find(|key| pack.is_key(key)).copied();
            let key = known.or_else(|| pack.find_key());
            pack.key = Some(key.ok_or(PckError::KeyNotFound)?);
        }
        Ok(pack)
    }

    /// The names of the scenes, in the pack's order.
    pub fn names(&self) -> &[String] {
        &self.names
    }

    /// The game's key, if the pack uses one.
    pub fn key(&self) -> Option<&Key> {
        self.key.as_ref()
    }

    /// A scene as the pack has it.
    pub fn raw(&self, index: usize) -> Result<&[u8], PckError> {
        let &(start, size) = self.scenes.get(index).ok_or(PckError::NoScene(index))?;
        Ok(&self.file[start..start + size])
    }

    /// A scene, unpacked.
    pub fn scene(&self, index: usize) -> Result<Vec<u8>, PckError> {
        let mut data = self.raw(index)?.to_vec();
        self.cipher(&mut data);
        Ok(lz::unpack(&data, Variant::BYTES)?)
    }

    /// Puts on or takes off the engine's table and the game's key.
    fn cipher(&self, data: &mut [u8]) {
        if let Some(key) = &self.key {
            xor(data, key);
        }
        xor(data, &SCENE_TABLE);
    }

    fn raw_scenes(&self) -> impl Iterator<Item = &[u8]> {
        (self.scenes.iter()).map(|&(start, size)| &self.file[start..start + size])
    }

    /// Whether every scene makes sense with this key: its size, and the start
    /// of its header.
    pub fn is_key(&self, key: &Key) -> bool {
        // Enough for the first four bytes, whatever items they are.
        const HEAD: usize = lz::HEADER_SIZE + 16;
        let is_scene = |raw: &[u8]| {
            let mut head = raw[..raw.len().min(HEAD)].to_vec();
            xor(&mut head, key);
            xor(&mut head, &SCENE_TABLE);
            let Ok((packed, size)) = lz::sizes(&head) else {
                return false;
            };
            packed == raw.len()
                && size >= SCENE_HEADER_SIZE as usize
                && lz::unpack_items(&head[lz::HEADER_SIZE..], 4, Variant::BYTES)
                    .is_ok_and(|start| start == SCENE_HEADER_SIZE.to_le_bytes())
        };
        !self.scenes.is_empty() && self.raw_scenes().all(is_scene)
    }

    /// Finds the key from the scenes alone. Each starts with its own size,
    /// which gives the first four bytes; for the others, the high bytes of
    /// UTF-16 text and small numbers leave many zeros, and the most common
    /// byte at each place is the key's. Only a key that fits every scene is
    /// returned.
    pub fn find_key(&self) -> Option<Key> {
        let mut votes = [[0u32; 256]; 16];
        for raw in self.raw_scenes() {
            let size = (raw.len() as u32).to_le_bytes();
            for (i, byte) in raw.iter().enumerate() {
                let byte = byte ^ SCENE_TABLE[i % SCENE_TABLE.len()];
                if i < 4 {
                    votes[i][usize::from(byte ^ size[i])] += 1;
                } else if i % 16 >= 4 {
                    votes[i % 16][usize::from(byte)] += 1;
                }
            }
        }
        let key = votes.map(|votes| {
            let best = (0..=255u8).max_by_key(|&byte| votes[usize::from(byte)]);
            best.unwrap_or_default()
        });
        self.is_key(&key).then_some(key)
    }

    /// Writes the pack with some scenes changed, by their index. The others
    /// are copied as they are, so without changes it is the same pack.
    pub fn write(
        &self,
        out: &mut impl Write,
        changed: &BTreeMap<usize, Vec<u8>>,
    ) -> Result<(), PckError> {
        if let Some((&last, _)) = changed.last_key_value() {
            self.raw(last)?;
        }
        let info = self.tables[SCENE_INFO].0;
        let info_end = info + 8 * self.scenes.len();
        let data = self.tables[SCENE_DATA].0;
        // The data grows, so everything else has to be before it.
        if info_end > data || self.tables.iter().any(|&(start, _)| start > data) {
            return Err(PckError::BadOrder);
        }
        let ends = self.scenes.iter().map(|(start, size)| start + size);
        let data_end = ends.max().unwrap_or(data);

        let mut packed = BTreeMap::new();
        for (&index, scene) in changed {
            let mut scene = lz::store(scene)?;
            self.cipher(&mut scene);
            packed.insert(index, scene);
        }
        let scenes = || {
            let raw = self.raw_scenes().enumerate();
            raw.map(|(i, raw)| packed.get(&i).map_or(raw, Vec::as_slice))
        };
        let mut table = Vec::with_capacity(info_end - info);
        let mut offset = 0u32;
        for scene in scenes() {
            let size = u32::try_from(scene.len()).map_err(|_| PckError::TooLarge)?;
            table.extend(offset.to_le_bytes());
            table.extend(size.to_le_bytes());
            offset = offset.checked_add(size).ok_or(PckError::TooLarge)?;
        }

        out.write_all(&self.file[..info])?;
        out.write_all(&table)?;
        out.write_all(&self.file[info_end..data])?;
        for scene in scenes() {
            out.write_all(scene)?;
        }
        out.write_all(&self.file[data_end..])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: Key = *b"0123456789abcdef";

    /// A scene as games have them: its header and mostly UTF-16 text.
    fn scene(seed: u8, len: usize) -> Vec<u8> {
        let mut out = SCENE_HEADER_SIZE.to_le_bytes().to_vec();
        out.resize(SCENE_HEADER_SIZE as usize, 0);
        out.extend((0..len).map(|i| if i % 4 == 0 { seed + (i % 61) as u8 } else { 0 }));
        out
    }

    fn pack(key: Option<&Key>, scenes: &[(&str, Vec<u8>)], tail: &[u8]) -> Vec<u8> {
        let (mut index, mut names, mut info, mut data) = (vec![], vec![], vec![], vec![]);
        let pair = |table: &mut Vec<u8>, a: usize, b: usize| {
            table.extend((a as u32).to_le_bytes());
            table.extend((b as u32).to_le_bytes());
        };
        for (name, scene) in scenes {
            pair(&mut index, names.len() / 2, name.encode_utf16().count());
            names.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
            let mut scene = lz::store(scene).unwrap();
            xor(&mut scene, &SCENE_TABLE);
            if let Some(key) = key {
                xor(&mut scene, key);
            }
            pair(&mut info, data.len(), scene.len());
            data.extend(scene);
        }
        let mut file = (HEADER_SIZE as u32).to_le_bytes().to_vec();
        for _ in 0..SCENE_NAME_INDEX {
            pair(&mut file, HEADER_SIZE, 0);
        }
        let mut start = HEADER_SIZE;
        for table in [&index, &names, &info, &data] {
            pair(&mut file, start, scenes.len());
            start += table.len();
        }
        pair(&mut file, usize::from(key.is_some()), 1638);
        [&file, &index, &names, &info, &data, tail].concat()
    }

    fn sample(key: Option<&Key>) -> Vec<u8> {
        let scenes: Vec<_> = ["start", "共通", "end"]
            .into_iter()
            .zip([(1, 900), (2, 2000), (3, 1500)])
            .map(|(name, (seed, len))| (name, scene(seed, len)))
            .collect();
        pack(key, &scenes, b"tail")
    }

    fn written(pack: &ScenePck, changed: &BTreeMap<usize, Vec<u8>>) -> Vec<u8> {
        let mut out = Vec::new();
        pack.write(&mut out, changed).unwrap();
        out
    }

    #[test]
    fn reads_and_writes_with_and_without_a_key() {
        for key in [None, Some(&KEY)] {
            let file = sample(key);
            let pack = ScenePck::parse(file.clone()).unwrap();
            assert_eq!(pack.key(), key);
            assert_eq!(pack.names(), ["start", "共通", "end"]);
            assert_eq!(pack.scene(1).unwrap(), scene(2, 2000));
            assert!(matches!(pack.scene(3), Err(PckError::NoScene(3))));
            assert_eq!(written(&pack, &BTreeMap::new()), file);

            let changed = BTreeMap::from([(1, scene(9, 5000))]);
            let edited = written(&pack, &changed);
            assert!(edited.ends_with(b"tail"));
            let edited = ScenePck::parse(edited).unwrap();
            assert_eq!(edited.names(), pack.names());
            for (i, expected) in [(0, scene(1, 900)), (1, scene(9, 5000)), (2, scene(3, 1500))] {
                assert_eq!(edited.scene(i).unwrap(), expected);
            }
        }
    }

    #[test]
    fn damaged_packs_are_errors() {
        let file = sample(Some(&KEY));
        let parse = |file: &[u8]| ScenePck::parse(file.to_vec());
        assert!(matches!(parse(&file[..91]), Err(PckError::NotPck)));
        assert!(matches!(parse(&[0; 100]), Err(PckError::NotPck)));
        assert!(matches!(
            parse(&file[..file.len() - 10]),
            Err(PckError::CutShort)
        ));
        let count_at = 4 + 8 * SCENE_INFO + 4;
        let mut fewer = file.clone();
        fewer[count_at] = 2;
        assert!(matches!(
            parse(&fewer),
            Err(PckError::BadCount {
                names: 3,
                scenes: 2
            })
        ));
        let mut many = file.clone();
        many[count_at..count_at + 4].fill(0xFF);
        assert!(matches!(parse(&many), Err(PckError::CutShort)));
        // The size of one scene does not match, so no key fits.
        let mut odd = file.clone();
        let data = u32_at(&file, 4 + 8 * SCENE_DATA).unwrap() as usize;
        odd[data] ^= 1;
        assert!(matches!(parse(&odd), Err(PckError::KeyNotFound)));
    }

    #[test]
    fn names_and_empty_packs_are_checked() {
        // No scenes, and data that would start after the end.
        let mut file = pack(None, &[], b"");
        assert!(ScenePck::parse(file.clone()).is_ok());
        let at = 4 + 8 * SCENE_DATA;
        file[at..at + 4].fill(0xFF);
        assert!(matches!(ScenePck::parse(file), Err(PckError::CutShort)));

        // Every name is all the names, which is more than the pack holds.
        let scenes = vec![("a long name", Vec::new()); 200];
        let mut file = pack(None, &scenes, b"");
        for entry in file[HEADER_SIZE..][..200 * 8].chunks_exact_mut(8) {
            entry[..4].fill(0);
            entry[4..].copy_from_slice(&2200u32.to_le_bytes());
        }
        assert!(matches!(ScenePck::parse(file), Err(PckError::NotPck)));
    }

    #[test]
    fn tables_after_the_scenes_cannot_be_written() {
        let mut file = sample(None);
        let end = file.len() as u32;
        file[4..8].copy_from_slice(&end.to_le_bytes());
        let pack = ScenePck::parse(file).unwrap();
        let result = pack.write(&mut Vec::new(), &BTreeMap::new());
        assert!(matches!(result, Err(PckError::BadOrder)));
    }
}
