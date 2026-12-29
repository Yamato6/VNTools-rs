//! Readers for the data formats of OverflowADV3, the engine of Snow Radish
//! Vacation (2001).
//!
//! The `.DAT` packs use the same container as OverflowADV2 (see
//! `engines/overflow-adv2/FORMATS.md`), so this crate reads them through
//! [`overflow_adv2::Pack`]. Formats that differ are added here, with notes in
//! `FORMATS.md`.

pub mod expr;
pub mod graphic;
pub mod save;
pub mod script;
pub mod snw;
pub mod text;

pub use overflow_adv2::{Entry, Pack, PackError};

/// Rate of the sounds and voices, which decode with [`overflow_adv2::audio`]
/// but play at half Pure Mail's rate (see `FORMATS.md`, "Audio").
pub const SAMPLE_RATE: u32 = 22_050;
