//! Reader and writer for the `.bin` packs of Favorite's FVP engine
//! (Favorite View Point System), used by 星空のメモリア and later games.
//!
//! Format notes live in `FORMATS.md` next to this crate.

pub mod pack;

pub use pack::{Entry, Kind, NewMember, Pack, PackError, PackWriter};
