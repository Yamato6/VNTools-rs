//! Readers for the data formats of OverflowADV3, the engine of Snow Radish
//! Vacation (2001).
//!
//! The `.DAT` packs use the same container as OverflowADV2 (see
//! `overflow-adv2/FORMATS.md`), so this crate reads them through
//! [`overflow_adv2::Pack`]. Formats that differ are added here, with notes in
//! `FORMATS.md`.

pub mod expr;
pub mod graphic;
pub mod save;
pub mod script;
pub mod snw;
pub mod text;

pub use overflow_adv2::{Entry, Pack, PackError};
