//! Reader and writer for the `.int` packs, HG-3 pictures and `.cst` scripts
//! of Ares' CatSystem2 engine, used by Frontwing's グリザイアの果実 and other
//! games.
//!
//! Format notes live in `FORMATS.md` next to this crate.

mod cipher;
pub mod cst;
pub mod hg3;
pub mod int;
pub mod key;
pub mod text;
mod zlib;

pub use cipher::Encryption;
pub use cst::{Cst, CstError};
pub use hg3::{Hg3, Hg3Error};
pub use int::{Entry, Int, IntError, IntWriter};
pub use key::{Passphrase, find_passphrase, key_from_passphrase};
