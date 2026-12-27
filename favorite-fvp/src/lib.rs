//! Reader and writer for the `.bin` packs of Favorite's FVP engine
//! (Favorite View Point System), used by 星空のメモリア and other games, and
//! their NVSG pictures.
//!
//! Format notes live in `FORMATS.md` next to this crate.

pub mod nvsg;
pub mod pack;

pub use nvsg::{Damage, Format, Header, NvsgError, Picture};
pub use pack::{Entry, Kind, NewMember, Pack, PackError, PackWriter};
