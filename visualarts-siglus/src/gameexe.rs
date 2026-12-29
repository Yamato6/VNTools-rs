//! `Gameexe.dat`, the configuration of the game: a `u32` 0, a `u32` that says
//! whether the game's key is used, and an LZ block under the engine's table,
//! with lines such as `#GAMENAME = "..."` in UTF-16.

use thiserror::Error;

use crate::crypto::{CONFIG_TABLE, Key, xor};
use crate::lz::{self, LzError, Variant};
use crate::{u32_at, utf16_units};

const HEADER_SIZE: usize = 8;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum GameexeError {
    #[error("not a Gameexe.dat")]
    NotGameexe,
    #[error("this Gameexe.dat needs the game's key, which Scene.pck gives")]
    NeedsKey,
    #[error("the text is not valid UTF-16")]
    BadText,
    #[error(transparent)]
    Lz(#[from] LzError),
}

/// Whether the file is also under the game's key.
pub fn needs_key(file: &[u8]) -> Result<bool, GameexeError> {
    let used = u32_at(file, 4).ok_or(GameexeError::NotGameexe)?;
    Ok(used != 0)
}

/// Puts on or takes off the table and, if the file has it, the key.
fn cipher(body: &mut [u8], file: &[u8], key: Option<&Key>) -> Result<(), GameexeError> {
    if needs_key(file)? {
        xor(body, key.ok_or(GameexeError::NeedsKey)?);
    }
    xor(body, &CONFIG_TABLE);
    Ok(())
}

/// The text of the file, with its line breaks as they are.
pub fn read(file: &[u8], key: Option<&Key>) -> Result<String, GameexeError> {
    let mut body = file
        .get(HEADER_SIZE..)
        .ok_or(GameexeError::NotGameexe)?
        .to_vec();
    cipher(&mut body, file, key)?;
    let text = lz::unpack(&body, Variant::BYTES)?;
    if text.len() % 2 != 0 {
        return Err(GameexeError::BadText);
    }
    char::decode_utf16(utf16_units(&text))
        .collect::<Result<_, _>>()
        .map_err(|_| GameexeError::BadText)
}

/// A file with another text and the header of `original`.
pub fn write(text: &str, original: &[u8], key: Option<&Key>) -> Result<Vec<u8>, GameexeError> {
    let header = original
        .get(..HEADER_SIZE)
        .ok_or(GameexeError::NotGameexe)?;
    let text: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut body = lz::store(&text)?;
    cipher(&mut body, original, key)?;
    Ok([header, &body].concat())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "#GAMENAME = \"星織\"\r\n#SCREEN_SIZE = 1280, 720\r\n";

    #[test]
    fn text_comes_back_with_and_without_the_key() {
        let key = Key::from([7; 16]);
        let plain = write(TEXT, &[0; 8], None).unwrap();
        assert_eq!(read(&plain, None).unwrap(), TEXT);

        let header = [0, 0, 0, 0, 1, 0, 0, 0];
        let keyed = write(TEXT, &header, Some(&key)).unwrap();
        assert_eq!(keyed[..8], header);
        assert_eq!(read(&keyed, Some(&key)).unwrap(), TEXT);
        assert_eq!(read(&keyed, None), Err(GameexeError::NeedsKey));
        assert_eq!(write(TEXT, &header, None), Err(GameexeError::NeedsKey));
    }

    #[test]
    fn short_files_are_errors() {
        assert_eq!(read(&[0; 5], None), Err(GameexeError::NotGameexe));
        assert_eq!(
            read(&[0; 8], None),
            Err(GameexeError::Lz(LzError::CutShort))
        );
    }
}
