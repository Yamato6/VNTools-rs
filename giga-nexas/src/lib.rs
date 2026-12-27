//! Reader and writer for the `.pac` packs, masks, sprites and tables of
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
pub mod spm;

pub use pac::{Compression, Entry, Member, Pac, PacError, PacWriter};
pub use reader::{FormatError, decode_text};
