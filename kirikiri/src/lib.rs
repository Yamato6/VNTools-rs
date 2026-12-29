//! The `.xp3` packs of KiriKiri 2 (KAG / KAGEX), and the TLG pictures, layered
//! sprites, PSB data and text in them. It is the engine of Yuzusoft's
//! ノーブル☆ワークス and many other games.

mod kind;
pub mod patch;
pub mod psb;
pub mod sprite;
pub mod sqlite;
pub mod text;
pub mod tlg;
pub mod xp3;

pub use kind::Kind;
pub use patch::LoadOrder;
pub use psb::{Psb, PsbError};
pub use sqlite::{Database, SqliteError};
pub use tlg::{Picture, TlgError, TlgInfo};
pub use xp3::{Entry, Segment, Xp3, Xp3Error, Xp3Writer};
