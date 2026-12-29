//! Reader and writer for the `.arc` packs, pictures, sounds and scripts of
//! BGI / Ethornell (Buriko General Interpreter), the engine of August's
//! 大図書館の羊飼い and many other games.
//!
//! Format notes live in `FORMATS.md` next to this crate.

pub mod arc;
pub mod bse;
mod cbg;
pub mod dsc;
mod keys;
mod kind;
mod picture;
pub mod script;
pub mod sound;
pub mod text;

use std::borrow::Cow;

pub use arc::{Arc, ArcError, ArcWriter, Entry, NewMember, Version};
pub use dsc::DscError;
pub use kind::Kind;
pub use picture::{MAX_PIXELS, Picture, PictureError, PictureInfo};
pub use script::{Script, ScriptError};
pub use sound::SoundError;

/// A member's contents: its bytes without the BSE and DSC layers, where it
/// has them.
pub fn unpack(stored: &[u8]) -> Result<Cow<'_, [u8]>, DscError> {
    let data = without_bse(stored);
    if dsc::is_dsc(&data) {
        return dsc::unpack(&data).map(Cow::Owned);
    }
    Ok(data)
}

/// The start of a member's contents, at least `wanted` bytes if there are
/// that many, from the start of its stored bytes. [`HEAD_SIZE`] bytes are
/// enough for the 32 that [`Kind::detect`] takes.
pub fn unpack_head(stored: &[u8], wanted: usize) -> Result<Cow<'_, [u8]>, DscError> {
    let data = without_bse(stored);
    if dsc::is_dsc(&data) {
        return dsc::unpack_head(&data, wanted).map(Cow::Owned);
    }
    Ok(data)
}

/// Stored bytes to read from a member to find its [`Kind`].
pub const HEAD_SIZE: usize = 0x400;

/// Whether a member has a BSE or DSC layer, from the start of its bytes.
pub fn is_packed(stored: &[u8]) -> bool {
    bse::is_bse(stored) || dsc::is_dsc(stored)
}

fn without_bse(stored: &[u8]) -> Cow<'_, [u8]> {
    match bse::decrypt(stored) {
        Some(data) => Cow::Owned(data),
        None => Cow::Borrowed(stored),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_members_are_not_touched() {
        assert!(matches!(unpack(b"plain"), Ok(Cow::Borrowed(b"plain"))));
        assert!(matches!(unpack(b""), Ok(Cow::Borrowed(b""))));
    }

    #[test]
    fn the_head_is_enough_to_know_the_kind() {
        let mut script = b"BurikoCompiledScriptVer1.00\0".to_vec();
        script.extend((0..5000u32).flat_map(|i| (i * i).to_le_bytes()));
        let packed = dsc::pack(&script).unwrap();
        assert!(packed.len() > HEAD_SIZE);
        let head = unpack_head(&packed[..HEAD_SIZE], 32).unwrap();
        assert!(head.len() >= 32 && script.starts_with(&head));
        assert_eq!(Kind::detect(&head), Kind::Script);
        assert_eq!(unpack(&packed).unwrap(), script);
    }
}
