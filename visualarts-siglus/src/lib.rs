//! VisualArt's SiglusEngine (星織ユメミライ Perfect Edition and many other
//! games): the `Scene.pck` pack of compiled scenes, the configuration in
//! `Gameexe.dat` and the `.dbs` tables.

pub mod crypto;
pub mod dbs;
pub mod gameexe;
mod kind;
pub mod lz;
pub mod pck;

pub use crypto::Key;
pub use dbs::{Column, Dbs, DbsError, Value};
pub use gameexe::GameexeError;
pub use kind::Kind;
pub use lz::LzError;
pub use pck::{PckError, ScenePck};

/// The `u32` at `at`, if the data reaches there.
fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    let bytes = data.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

fn utf16_units(bytes: &[u8]) -> impl Iterator<Item = u16> {
    bytes
        .chunks_exact(2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
}
