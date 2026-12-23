//! Readers for the data formats of Overflow's first engine, used by
//! Large PonPon (1999). It is the ancestor of OverflowADV2 (see the
//! `overflow-adv2` crate): its C++ classes carry a `GC` prefix
//! (`GCPackFile`, `GCPackFileIndex`, `GCFiles`, `GCMidi`).
//!
//! Format notes live in `FORMATS.md` next to this crate. Addresses refer to
//! `MAIN.EXE` version 1.01I (SHA-256 `2eb0bcfd…66de7ba`).

pub mod audio;
pub mod graphic;
pub mod ini;
pub mod pack;
pub mod refs;
pub mod save;
pub mod script;
pub mod smfd;
pub mod text;

pub use graphic::{Canm, FrameTable, Image, ImageError, P256, PixelFormat};
pub use pack::{Entry, Pack, PackError};
pub use script::Script;
pub use smfd::Smfd;
