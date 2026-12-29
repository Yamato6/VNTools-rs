//! What the readers of the small formats share.

use encoding_rs::SHIFT_JIS;
use thiserror::Error;

/// Why a `.fil`, `.spm`, `.nmv` or `.dat` cannot be read.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum FormatError {
    #[error("not a {0} file")]
    BadMagic(&'static str),
    #[error("the file ends too early, at {0:#x}")]
    Truncated(usize),
    #[error("{0}")]
    Invalid(String),
}

/// Little-endian values in sequence.
#[derive(Clone)]
pub(crate) struct Reader<'a> {
    data: &'a [u8],
    pub(crate) position: usize,
}

impl<'a> Reader<'a> {
    /// Starts at `position`, which must be inside `data` or at its end.
    pub(crate) fn new(data: &'a [u8], position: usize) -> Self {
        Self { data, position }
    }

    pub(crate) fn rest(&self) -> &'a [u8] {
        &self.data[self.position..]
    }

    pub(crate) fn bytes(&mut self, len: usize) -> Result<&'a [u8], FormatError> {
        let bytes = self
            .rest()
            .get(..len)
            .ok_or(FormatError::Truncated(self.position))?;
        self.position += len;
        Ok(bytes)
    }

    fn array(&mut self) -> Result<[u8; 4], FormatError> {
        let bytes = self.bytes(4)?;
        Ok([bytes[0], bytes[1], bytes[2], bytes[3]])
    }

    pub(crate) fn u32(&mut self) -> Result<u32, FormatError> {
        self.array().map(u32::from_le_bytes)
    }

    pub(crate) fn i32(&mut self) -> Result<i32, FormatError> {
        self.array().map(i32::from_le_bytes)
    }

    pub(crate) fn ints<const N: usize>(&mut self) -> Result<[i32; N], FormatError> {
        let mut values = [0; N];
        for value in &mut values {
            *value = self.i32()?;
        }
        Ok(values)
    }

    /// The bytes up to a NUL, which is skipped.
    pub(crate) fn c_string(&mut self) -> Result<&'a [u8], FormatError> {
        let len = self
            .rest()
            .iter()
            .position(|&b| b == 0)
            .ok_or(FormatError::Truncated(self.position))?;
        let bytes = self.bytes(len)?;
        self.position += 1;
        Ok(bytes)
    }

    pub(crate) fn text(&mut self) -> Result<String, FormatError> {
        Ok(decode_text(self.c_string()?))
    }
}

/// Shift-JIS (CP932) text, with U+FFFD for what is not valid.
pub fn decode_text(bytes: &[u8]) -> String {
    SHIFT_JIS.decode_without_bom_handling(bytes).0.into_owned()
}
