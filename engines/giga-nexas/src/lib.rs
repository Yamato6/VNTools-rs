//! Reader and writer for the `.pac` packs, masks, sprites, tables and scripts of
//! GIGA's NeXAS engine, used by Minato Soft's マジこい！ and other games.
//!
//! Format notes live in `FORMATS.md` next to this crate.

pub mod dat;
pub mod fil;
pub mod huffman;
pub mod lzss;
pub mod nmv;
pub mod pac;
mod reader;
pub mod script;
pub mod spm;
pub mod text;
pub mod visual;

pub use pac::{Compression, Entry, Member, Pac, PacError, PacWriter};
pub use reader::{FormatError, decode_text};
