//! Reader and writer for the `.bin` packs of Favorite's FVP engine
//! (Favorite View Point System), used by 星空のメモリア and other games, and
//! their NVSG pictures and `.hcb` scripts.
//!
//! Format notes live in `FORMATS.md` next to this crate.

pub mod font;
pub mod hcb;
pub mod nvsg;
pub mod pack;
pub mod text;

pub use hcb::{Hcb, HcbError, Instr, Operand, Relocation, Sysdesc};
pub use nvsg::{Damage, Format, Header, NvsgError, Picture};
pub use pack::{Entry, Kind, NewMember, Pack, PackError, PackWriter};
