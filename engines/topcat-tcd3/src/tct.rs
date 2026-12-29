//! `.TCT` compiled scripts: the container.
//!
//! Reversed from `Script_Load` (`0x433150`): a member is a `u32` unpacked
//! size, then [`crate::lz`] data; every unpacked byte is then rotated right
//! by one bit (`Script_Decrypt`, `0x4321c0`).
//!
//! Without packs the engine instead reads a loose text `.TCT` and compiles
//! it itself (`Script_Compile`, `0x405540`), so the bytecode format is the
//! output of that compiler.

use thiserror::Error;

use crate::lz::{self, LzError};

/// Upper bound for a script, far above the largest shipped one.
const MAX_SIZE: usize = 16 << 20;

/// Errors produced while unpacking a script.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum TctError {
    #[error("script of {0} bytes has no size field")]
    TooShort(usize),
    #[error("unpacked size {0} is not plausible")]
    BadSize(u32),
    #[error("LZ: {0}")]
    Lz(#[from] LzError),
}

/// Unpacks and decrypts a `.TCT` member into its bytecode.
pub fn unpack(member: &[u8]) -> Result<Vec<u8>, TctError> {
    let size = member
        .get(..4)
        .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
        .ok_or(TctError::TooShort(member.len()))?;
    if size as usize > MAX_SIZE {
        return Err(TctError::BadSize(size));
    }
    let mut code = lz::unpack(&member[4..], size as usize)?;
    for b in &mut code {
        *b = b.rotate_right(1);
    }
    Ok(code)
}
