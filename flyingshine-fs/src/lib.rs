//! Reader and writer for the `.pd` packs of FlyingShine's FS engine, used by
//! CROSS†CHANNEL (2003).
//!
//! Format notes live in `FORMATS.md` next to this crate.

pub mod pack;

pub use pack::{Entry, Mode, NewMember, Pack, PackError, PackWriter};
