//! Reader and writer for the `.arc` packs of WillPlus' AdvHD engine, used by
//! the WillPlus edition of CROSS†CHANNEL and other games, and their WIPF
//! pictures and `.wsc` scripts, and translations of the scripts' text.
//!
//! Format notes live in `FORMATS.md` next to this crate.

pub mod arc;
pub mod text;
pub mod wipf;
pub mod wsc;

pub use arc::{Arc, ArcError, ArcWriter, Entry, NewMember};
pub use wipf::{Frame, Pixels, Wipf, WipfError};
pub use wsc::{Script, WscError};
