//! Readers for the data formats of TOPCAT's engine with `TCD3` packs, used
//! by 果てしなく青い、この空の下で…。[完全版] (2009).
//!
//! Format notes live in `FORMATS.md` next to this crate. Addresses refer to
//! `AO_VO.exe` 1.0.0.1 with the 2009-11-02 fix (SHA-256 `464d456b…f3e64837`).

pub mod lz;
pub mod movie;
pub mod pack;
pub mod save;
pub mod script;
pub mod spd;
pub mod tct;
pub mod text;

pub use pack::{Entry, Kind, Labels, Pack, PackError};
pub use script::{Script, ScriptError};
pub use spd::{Layout, SpdError};
