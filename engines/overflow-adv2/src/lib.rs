//! Readers for the data formats used by the OverflowADV2 engine
//! (Pure Mail and other early titles built on it).
//!
//! Format notes live in `FORMATS.md` next to this crate.

pub mod anim;
pub mod audio;
pub mod graphic;
pub mod image;
pub mod lzfile;
pub mod lzss;
pub mod pack;
pub mod pmc;
pub mod save;
pub mod script;
pub mod text;

pub use anim::Anim;
pub use image::{Image, ImageError, PixelFormat};
pub use pack::{Entry, Pack, PackError};
pub use script::Script;
