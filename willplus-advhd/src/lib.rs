//! Reader and writer for the `.arc` packs of WillPlus' AdvHD engine, used by
//! the WillPlus edition of CROSS†CHANNEL and other games.
//!
//! Format notes live in `FORMATS.md` next to this crate.

pub mod arc;

pub use arc::{Arc, ArcError, ArcWriter, Entry, NewMember};
