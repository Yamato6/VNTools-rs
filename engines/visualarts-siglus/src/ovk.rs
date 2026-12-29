//! `.ovk` archives of voices: a count, 16 bytes for each voice, and the
//! voices, which are whole Ogg Vorbis files.

use thiserror::Error;

use crate::u32_at;

const ENTRY_SIZE: usize = 16;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum OvkError {
    #[error("the archive is cut short")]
    CutShort,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Voice {
    /// The number that the scenes play it by.
    pub id: u32,
    pub samples: u32,
    offset: usize,
    size: usize,
}

impl Voice {
    /// Where the Ogg file is in the archive, which may be cut short.
    pub fn place(&self) -> std::ops::Range<usize> {
        self.offset..self.offset.saturating_add(self.size)
    }

    /// The Ogg file, from the archive.
    pub fn data<'a>(&self, archive: &'a [u8]) -> Result<&'a [u8], OvkError> {
        archive.get(self.place()).ok_or(OvkError::CutShort)
    }

    /// The name that extracted voices have: `z0001_00023.ogg`.
    pub fn file_name(&self, archive: &str) -> String {
        format!("{archive}_{:05}.ogg", self.id)
    }
}

/// The voices of an archive, of which the start is enough.
pub fn read(archive: &[u8]) -> Result<Vec<Voice>, OvkError> {
    let count = u32_at(archive, 0).ok_or(OvkError::CutShort)? as usize;
    let size = count.checked_mul(ENTRY_SIZE).ok_or(OvkError::CutShort)?;
    let index = archive[4..].get(..size).ok_or(OvkError::CutShort)?;
    let voices = index.chunks_exact(ENTRY_SIZE).map(|entry| {
        let field = |at| u32_at(entry, at).unwrap_or_default();
        Voice {
            size: field(0) as usize,
            offset: field(4) as usize,
            id: field(8),
            samples: field(12),
        }
    });
    Ok(voices.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voices_by_number() {
        let mut file = Vec::new();
        for v in [2u32, 3, 36, 7, 900, 2, 39, 20, 800] {
            file.extend(v.to_le_bytes());
        }
        file.extend(b"oneto");
        let voices = read(&file).unwrap();
        assert_eq!((voices[1].id, voices[1].samples), (20, 800));
        assert_eq!(voices[0].file_name("z0001"), "z0001_00007.ogg");
        assert_eq!(voices[0].data(&file), Ok(&b"one"[..]));
        assert_eq!(voices[1].data(&file), Ok(&b"to"[..]));
        assert_eq!(voices[1].data(&file[..40]), Err(OvkError::CutShort));
        assert_eq!(read(&file[..35]), Err(OvkError::CutShort));
        assert_eq!(read(&[0xFF; 40]), Err(OvkError::CutShort));
    }
}
