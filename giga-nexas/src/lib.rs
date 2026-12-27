//! Reader and writer for the `.pac` packs of GIGA's NeXAS engine, used by
//! Minato Soft's マジこい！ and other games.
//!
//! Format notes live in `FORMATS.md` next to this crate.

pub mod huffman;
pub mod lzss;
pub mod pac;

pub use pac::{Compression, Entry, Member, Pac, PacError, PacWriter};
