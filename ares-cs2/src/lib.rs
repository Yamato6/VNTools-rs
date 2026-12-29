//! Reader and writer for the `.int` packs and HG-3 pictures of Ares'
//! CatSystem2 engine, used by Frontwing's グリザイアの果実 and other games.
//!
//! Format notes live in `FORMATS.md` next to this crate.

mod cipher;
pub mod hg3;
pub mod int;
pub mod key;

pub use cipher::Encryption;
pub use hg3::{Hg3, Hg3Error};
pub use int::{Entry, Int, IntError, IntWriter};
pub use key::{Passphrase, find_passphrase, key_from_passphrase};
