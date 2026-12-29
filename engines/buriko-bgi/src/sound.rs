//! `bw  ` sounds: an Ogg Vorbis file after a header that tells its length.

use thiserror::Error;

const MAGIC: &[u8; 4] = b"bw  ";
const HEADER_SIZE: usize = 0x40;
/// Where the fields that depend on the sound end.
const FIELDS_END: usize = 0x18;
const PAGE: &[u8; 4] = b"OggS";
const PAGE_HEADER_SIZE: usize = 27;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum SoundError {
    #[error("not a bw sound")]
    NotSound,
    #[error("the bw sound does not hold an Ogg file")]
    NoOgg,
    #[error("not an Ogg Vorbis file")]
    NotVorbis,
    #[error("too large for a bw sound, which has 32-bit sizes")]
    TooLarge,
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    let bytes = data.get(at..at + 4)?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

/// The Ogg file of a sound.
pub fn ogg(data: &[u8]) -> Result<&[u8], SoundError> {
    if data.get(4..8) != Some(MAGIC) {
        return Err(SoundError::NotSound);
    }
    let start = u32_at(data, 0).ok_or(SoundError::NotSound)?;
    data.get(start as usize..)
        .filter(|ogg| ogg.starts_with(PAGE))
        .ok_or(SoundError::NoOgg)
}

/// A sound with this Ogg file. `original` is the sound it replaces: the
/// part of the header with no known use is copied from it.
pub fn from_ogg(ogg: &[u8], original: Option<&[u8]>) -> Result<Vec<u8>, SoundError> {
    let vorbis = Vorbis::read(ogg).ok_or(SoundError::NotVorbis)?;
    let too_large = |_| SoundError::TooLarge;
    let mut out = Vec::with_capacity(HEADER_SIZE + ogg.len());
    out.extend((HEADER_SIZE as u32).to_le_bytes());
    out.extend(MAGIC);
    out.extend(u32::try_from(ogg.len()).map_err(too_large)?.to_le_bytes());
    out.extend(
        u32::try_from(vorbis.samples)
            .map_err(too_large)?
            .to_le_bytes(),
    );
    out.extend(vorbis.rate.to_le_bytes());
    out.extend(u32::from(vorbis.channels).to_le_bytes());
    let like = original.filter(|data| {
        data.get(4..8) == Some(MAGIC) && u32_at(data, 0) == Some(HEADER_SIZE as u32)
    });
    match like.and_then(|data| data.get(FIELDS_END..HEADER_SIZE)) {
        Some(rest) => out.extend(rest),
        None => {
            out.resize(HEADER_SIZE, 0);
            out[0x30] = 3; // as in every sound of the game
        }
    }
    out.extend(ogg);
    Ok(out)
}

struct Vorbis {
    samples: u64,
    rate: u32,
    channels: u8,
}

impl Vorbis {
    fn read(ogg: &[u8]) -> Option<Vorbis> {
        let mut page = ogg;
        let mut samples = 0;
        while page.starts_with(PAGE) && page.len() >= PAGE_HEADER_SIZE {
            // -1 if no packet ends in the page.
            let position = i64::from_le_bytes(page[6..14].try_into().ok()?);
            if let Ok(position) = u64::try_from(position) {
                samples = position;
            }
            let segments = usize::from(page[26]);
            let Some(sizes) = page.get(PAGE_HEADER_SIZE..PAGE_HEADER_SIZE + segments) else {
                break;
            };
            let body: usize = sizes.iter().map(|&n| usize::from(n)).sum();
            page = page
                .get(PAGE_HEADER_SIZE + segments + body..)
                .unwrap_or_default();
        }
        let first = PAGE_HEADER_SIZE + usize::from(*ogg.get(26)?);
        let head = ogg
            .get(first..)
            .filter(|head| ogg.starts_with(PAGE) && head.starts_with(b"\x01vorbis"))?;
        Some(Vorbis {
            samples,
            channels: *head.get(11)?,
            rate: u32_at(head, 12)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(position: i64, body: &[u8]) -> Vec<u8> {
        let mut out = b"OggS\0\0".to_vec();
        out.extend(position.to_le_bytes());
        out.extend([0; 12]);
        out.extend([1, body.len() as u8]);
        out.extend(body);
        out
    }

    fn vorbis() -> Vec<u8> {
        let mut head = b"\x01vorbis\0\0\0\0\x02".to_vec();
        head.extend(44100u32.to_le_bytes());
        [
            page(0, &head),
            page(1234, b"has OggS inside, not a page"),
            page(-1, b"end"),
        ]
        .concat()
    }

    #[test]
    fn sounds_read_back() {
        let ogg_file = vorbis();
        let mut sound = from_ogg(&ogg_file, None).unwrap();
        assert_eq!(ogg(&sound), Ok(&ogg_file[..]));
        let words: Vec<u32> = (sound[..HEADER_SIZE].chunks_exact(4))
            .map(|c| u32::from_le_bytes(c.try_into().unwrap()))
            .collect();
        let size = ogg_file.len() as u32;
        let magic = u32::from_le_bytes(*MAGIC);
        assert_eq!(words[..6], [0x40, magic, size, 1234, 44100, 2]);
        assert_eq!(words[6..], [0, 0, 0, 0, 0, 0, 3, 0, 0, 0]);

        sound[0x30] = 7;
        sound[0x18] = 9;
        assert_eq!(from_ogg(&ogg_file, Some(&sound)), Ok(sound));
    }

    #[test]
    fn other_files_are_refused() {
        assert_eq!(ogg(b"@\0\0\0"), Err(SoundError::NotSound));
        assert_eq!(ogg(b"\x08\0\0\0bw  no"), Err(SoundError::NoOgg));
        assert_eq!(from_ogg(b"RIFF", None), Err(SoundError::NotVorbis));
        assert_eq!(
            from_ogg(&page(0, b"opus"), None),
            Err(SoundError::NotVorbis)
        );
        assert_eq!(from_ogg(b"OggS", None), Err(SoundError::NotVorbis));
    }
}
