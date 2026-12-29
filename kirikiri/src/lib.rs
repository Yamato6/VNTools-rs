//! Reader and writer for the `.xp3` packs of KiriKiri 2 (KAG / KAGEX), the
//! engine of Yuzusoft's ノーブル☆ワークス and many other games.

mod kind;
pub mod patch;
pub mod xp3;

pub use kind::Kind;
pub use patch::LoadOrder;
pub use xp3::{Entry, Segment, Xp3, Xp3Error, Xp3Writer};
