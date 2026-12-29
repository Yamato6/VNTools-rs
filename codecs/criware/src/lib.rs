//! Reader and writer for CRI Middleware's `.cpk` packs, the `@UTF` tables
//! that describe them and CRILAYLA, the compression their members may use.
//! CROSS†CHANNEL -Final Complete- (the Yeti engine) ships its data this way,
//! and so do many other games built on CRIWARE.
//!
//! Format notes live in `FORMATS.md` next to this crate.

pub mod cpk;
pub mod crilayla;
pub mod utf;

pub use cpk::{Cpk, CpkError, Entry};
pub use utf::{Column, Table, UtfError, Value};

/// Whether `data` starts like a CRIWARE HCA sound: `HCA\0`, possibly with
/// the high bit of each byte set (as encrypted HCA files mark it).
pub fn is_hca(data: &[u8]) -> bool {
    data.len() >= 4 && data[..4].iter().map(|b| b & 0x7F).eq(*b"HCA\0")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hca_signature_with_or_without_high_bits() {
        assert!(is_hca(b"HCA\0\x02\x00"));
        assert!(is_hca(&[0xC8, 0xC3, 0xC1, 0x80]));
        assert!(!is_hca(b"HCA"));
        assert!(!is_hca(b"OggS"));
    }
}
