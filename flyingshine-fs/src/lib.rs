//! Reader and writer for the `.pd` packs of FlyingShine's FS engine, used by
//! CROSS†CHANNEL (2003), its `.dsf` scripts, and their text as PO for translation.
//!
//! Format notes live in `FORMATS.md` next to this crate.

pub mod pack;
pub mod script;
pub mod text;

pub use pack::{Entry, Mode, NewMember, Pack, PackError, PackWriter};
pub use script::{Arg, Command, Line, LineEnd, Op, Script, Statement};
