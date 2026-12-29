//! VisualArt's SiglusEngine (星織ユメミライ Perfect Edition and many other
//! games): the `Scene.pck` pack of compiled scenes, their bytecode and their
//! text for translation, the configuration in `Gameexe.dat`, the `.dbs`
//! tables, `.g00` pictures, `.nwa` sound, `.ovk` voices and `.omv` movies.

pub mod crypto;
pub mod dbs;
pub mod g00;
pub mod gameexe;
mod kind;
pub mod lz;
pub mod nwa;
pub mod omv;
pub mod ovk;
pub mod pck;
pub mod scene;
pub mod text;

pub use crypto::Key;
pub use dbs::{Column, Dbs, DbsError, Value};
pub use g00::{G00, G00Error, Picture};
pub use gameexe::GameexeError;
pub use kind::Kind;
pub use lz::LzError;
pub use nwa::NwaError;
pub use ovk::OvkError;
pub use pck::{PckError, ScenePck};
pub use scene::{Scene, SceneError};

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
