//! Single-file LZSS containers (`.LZ`), as shipped in the extras folder of
//! the build 201 game (`OMAKE\bmp\*.LZ`: desktop wallpapers).
//!
//! The game executable does not read them; the layout below comes from the
//! files themselves, and every field is checked against the data.
//!
//! | Offset | Size | Field |
//! |---|---|---|
//! | `0x00` | 4 | header bytes, as in a pack entry: byte 2 is the compression flag (`00 00 01 00`) |
//! | `0x04` | 52 | original file name, Shift-JIS, NUL-padded |
//! | `0x38` | 4 | stored size |
//! | `0x3C` | 4 | size once decompressed |
//! | `0x40` | 4 | sum of the decompressed bytes (wrapping `u32`) |
//! | `0x44` | 4 | sum of the stored bytes (wrapping `u32`) |
//! | `0x48` | 24 | three Windows `FILETIME`s of the original file (creation, last access, last write) |
//! | `0x60` | | stored data: [`crate::lzss`] stream, or the file itself when the flag is clear |

use thiserror::Error;

use crate::lzss::{self, LzssError};

/// Size of the header in front of the stored data.
pub const HEADER_SIZE: usize = 0x60;
const NAME_OFFSET: usize = 4;
const NAME_SIZE: usize = 52;
const HEADER_COMPRESSED: usize = 2;

/// Errors produced while reading an `.LZ` file.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum LzFileError {
    /// The file is shorter than its header or its stored size.
    #[error("file ends early: {0}")]
    Truncated(&'static str),
    /// A stored (uncompressed) file whose two sizes differ.
    #[error("stored file of {packed} bytes claims {size} bytes")]
    StoredSizeMismatch { packed: u32, size: u32 },
    /// The LZSS stream is broken.
    #[error("data could not be decompressed: {0}")]
    Lzss(#[from] LzssError),
    /// A checksum in the header does not match the data.
    #[error("{which} checksum is {actual:#010x}, header says {expected:#010x}")]
    Checksum {
        which: &'static str,
        expected: u32,
        actual: u32,
    },
}

/// The header of an `.LZ` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LzHeader {
    /// The four leading bytes. Byte 2 is the compression flag.
    pub flags: [u8; 4],
    /// Name of the original file, decoded from Shift-JIS.
    pub name: String,
    /// Size of the stored data.
    pub packed_size: u32,
    /// Size of the original file.
    pub size: u32,
    /// Wrapping sum of the bytes of the original file.
    pub sum: u32,
    /// Wrapping sum of the stored bytes.
    pub packed_sum: u32,
    /// Creation, last access and last write time of the original file, as
    /// Windows `FILETIME` values (100 ns ticks since 1601-01-01 UTC).
    pub times: [u64; 3],
}

impl LzHeader {
    /// Whether the stored data is LZSS-compressed.
    pub fn is_compressed(&self) -> bool {
        self.flags[HEADER_COMPRESSED] != 0
    }

    /// Parses the header at the start of `data`.
    pub fn parse(data: &[u8]) -> Result<Self, LzFileError> {
        let header = data
            .get(..HEADER_SIZE)
            .ok_or(LzFileError::Truncated("header"))?;
        let u32_at = |at: usize| {
            u32::from_le_bytes([header[at], header[at + 1], header[at + 2], header[at + 3]])
        };
        let u64_at = |at: usize| u64::from(u32_at(at)) | (u64::from(u32_at(at + 4)) << 32);
        let name_field = &header[NAME_OFFSET..NAME_OFFSET + NAME_SIZE];
        let name_len = name_field.iter().position(|&b| b == 0).unwrap_or(NAME_SIZE);
        let (name, _, _) = encoding_rs::SHIFT_JIS.decode(&name_field[..name_len]);
        Ok(Self {
            flags: [header[0], header[1], header[2], header[3]],
            name: name.into_owned(),
            packed_size: u32_at(0x38),
            size: u32_at(0x3C),
            sum: u32_at(0x40),
            packed_sum: u32_at(0x44),
            times: [u64_at(0x48), u64_at(0x50), u64_at(0x58)],
        })
    }
}

/// Wrapping `u32` sum of `bytes`, the checksum of the header.
pub fn byte_sum(bytes: &[u8]) -> u32 {
    bytes
        .iter()
        .fold(0u32, |sum, &b| sum.wrapping_add(u32::from(b)))
}

/// Reads an `.LZ` file: parses its header, unpacks the original file and
/// checks both checksums. Bytes after the stored data are ignored.
pub fn read(data: &[u8]) -> Result<(LzHeader, Vec<u8>), LzFileError> {
    let header = LzHeader::parse(data)?;
    let stored = data[HEADER_SIZE..]
        .get(..header.packed_size as usize)
        .ok_or(LzFileError::Truncated("stored data"))?;
    let check = |which, expected, bytes: &[u8]| {
        let actual = byte_sum(bytes);
        if actual == expected {
            Ok(())
        } else {
            Err(LzFileError::Checksum {
                which,
                expected,
                actual,
            })
        }
    };
    check("stored data", header.packed_sum, stored)?;
    let file = if header.is_compressed() {
        lzss::decompress(stored, header.size as usize)?
    } else if header.packed_size == header.size {
        stored.to_vec()
    } else {
        return Err(LzFileError::StoredSizeMismatch {
            packed: header.packed_size,
            size: header.size,
        });
    };
    check("file", header.sum, &file)?;
    Ok((header, file))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lz_file(name: &str, file: &[u8], compressed: bool) -> Vec<u8> {
        let stored = if compressed {
            lzss::encode_literals(file)
        } else {
            file.to_vec()
        };
        let mut data = vec![0, 0, u8::from(compressed), 0];
        let mut name_field = name.as_bytes().to_vec();
        name_field.resize(NAME_SIZE, 0);
        data.extend_from_slice(&name_field);
        for v in [
            stored.len() as u32,
            file.len() as u32,
            byte_sum(file),
            byte_sum(&stored),
        ] {
            data.extend_from_slice(&v.to_le_bytes());
        }
        for t in [1u64, 2, 0x01C0_C490_85DC_3A00] {
            data.extend_from_slice(&t.to_le_bytes());
        }
        data.extend_from_slice(&stored);
        data
    }

    #[test]
    fn reads_compressed_and_stored_files() {
        for compressed in [true, false] {
            let data = lz_file("OS_800.BMP", b"BM hello wallpaper", compressed);
            let (header, file) = read(&data).unwrap();
            assert_eq!(header.name, "OS_800.BMP");
            assert_eq!(header.is_compressed(), compressed);
            assert_eq!(header.times, [1, 2, 0x01C0_C490_85DC_3A00]);
            assert_eq!(file, b"BM hello wallpaper");
        }
    }

    #[test]
    fn rejects_damaged_files() {
        let data = lz_file("a.bmp", b"some bytes to pack", true);
        assert!(matches!(
            read(&data[..HEADER_SIZE - 1]),
            Err(LzFileError::Truncated(_))
        ));
        assert!(matches!(
            read(&data[..data.len() - 1]),
            Err(LzFileError::Truncated(_))
        ));
        let mut flipped = data.clone();
        *flipped.last_mut().unwrap() ^= 1;
        assert!(matches!(
            read(&flipped),
            Err(LzFileError::Checksum {
                which: "stored data",
                ..
            })
        ));
        let mut wrong_sum = data.clone();
        wrong_sum[0x40] ^= 1;
        assert!(matches!(
            read(&wrong_sum),
            Err(LzFileError::Checksum { which: "file", .. })
        ));
        let mut stored = lz_file("a.bmp", b"abc", false);
        stored[0x3C] = 4;
        assert!(matches!(
            read(&stored),
            Err(LzFileError::StoredSizeMismatch { .. })
        ));
    }
}
