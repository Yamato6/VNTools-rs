//! What hides the contents and the names of an encrypted pack.

use blowfish::BlowfishLE;
use blowfish::cipher::{Array, Block, BlockCipherDecrypt, BlockCipherEncrypt, KeyInit};

use crate::int::{KEY_NAME, NAME_SIZE, RECORD_SIZE};

/// Bytes of a cipher block. What is left at the end of a member, always
/// shorter than this, is not encrypted.
pub(crate) const BLOCK_SIZE: usize = 8;

/// Blowfish in ECB mode, over blocks of two little-endian words.
#[derive(Clone)]
pub(crate) struct Cipher(BlowfishLE);

impl Cipher {
    /// `None` if Blowfish does not take a key of that length (4 to 56 bytes).
    pub(crate) fn new(key: &[u8]) -> Option<Self> {
        BlowfishLE::new_from_slice(key).ok().map(Cipher)
    }

    pub(crate) fn decipher(&self, data: &mut [u8]) {
        self.0.decrypt_blocks(blocks(data));
    }

    pub(crate) fn encipher(&self, data: &mut [u8]) {
        self.0.encrypt_blocks(blocks(data));
    }
}

fn blocks(data: &mut [u8]) -> &mut [Block<BlowfishLE>] {
    Array::slice_as_chunks_mut(data).0
}

/// How a pack is encrypted: the game's key and the pack's own seed, which
/// its first record holds. A pack written with the one of another
/// ([`crate::Int::encryption`]) stores equal members as equal bytes.
#[derive(Clone)]
pub struct Encryption {
    key: u32,
    record: [u8; RECORD_SIZE],
    cipher: Cipher,
}

impl Encryption {
    /// `key` is the game's ([`crate::key_from_passphrase`]).
    pub fn new(key: u32, seed: u32) -> Self {
        let mut record = [0; RECORD_SIZE];
        record[..KEY_NAME.len()].copy_from_slice(KEY_NAME);
        record[NAME_SIZE + 4..].copy_from_slice(&seed.to_le_bytes());
        Self::from_record(key, record)
    }

    /// Takes the seed from the `__key__.dat` record, where a member has its
    /// size.
    pub(crate) fn from_record(key: u32, record: [u8; RECORD_SIZE]) -> Self {
        let [.., a, b, c, d] = record;
        let seed = u32::from_le_bytes([a, b, c, d]);
        let cipher = Cipher::new(&first_random(seed).to_le_bytes());
        Encryption {
            key,
            record,
            cipher: cipher.expect("Blowfish takes 4-byte keys"),
        }
    }

    pub(crate) fn record(&self) -> &[u8; RECORD_SIZE] {
        &self.record
    }

    pub(crate) fn cipher(&self) -> &Cipher {
        &self.cipher
    }

    /// The name of record `index`, up to its NUL.
    pub(crate) fn decipher_name(&self, field: &[u8], index: u32) -> Vec<u8> {
        let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
        let first = self.name_shift(index);
        (field[..end].iter().zip(first..))
            .map(|(&byte, shift)| match letter(byte) {
                Some(n) => LETTERS[51 - (n + 52 - shift % 52) % 52],
                None => byte,
            })
            .collect()
    }

    pub(crate) fn encipher_name(&self, name: &[u8], index: u32) -> Vec<u8> {
        let first = self.name_shift(index);
        (name.iter().zip(first..))
            .map(|(&byte, shift)| match letter(byte) {
                Some(n) => LETTERS[(51 - n + shift) % 52],
                None => byte,
            })
            .collect()
    }

    /// How far the first letter of a name moves; each byte after it moves
    /// one more.
    fn name_shift(&self, index: u32) -> usize {
        let sum = first_random(self.key.wrapping_add(index))
            .to_le_bytes()
            .into_iter()
            .fold(0, u8::wrapping_add);
        sum.into()
    }
}

const LETTERS: &[u8; 52] = b"zyxwvutsrqponmlkjihgfedcbaZYXWVUTSRQPONMLKJIHGFEDCBA";

fn letter(byte: u8) -> Option<usize> {
    match byte {
        b'a'..=b'z' => Some(usize::from(b'z' - byte)),
        b'A'..=b'Z' => Some(usize::from(b'Z' - byte) + 26),
        _ => None,
    }
}

/// The first number of the Mersenne Twister (MT19937) with its original
/// 1998 seeding: each word of the state joins the high halves of two
/// numbers of `s = 69069 * s + 1`. Only words 0, 1 and 397 matter.
fn first_random(seed: u32) -> u32 {
    let mut state = seed;
    let mut word = || {
        let mut half = || {
            let high = state >> 16;
            state = state.wrapping_mul(69069).wrapping_add(1);
            high
        };
        half() << 16 | half()
    };
    let (w0, w1) = (word(), word());
    let w397 = (2..=397).map(|_| word()).last().unwrap_or(0);
    let joined = (w0 & 0x8000_0000) | (w1 & 0x7fff_ffff);
    let mut y = w397 ^ (joined >> 1) ^ if joined & 1 == 1 { 0x9908_b0df } else { 0 };
    y ^= y >> 11;
    y ^= (y << 7) & 0x9d2c_5680;
    y ^= (y << 15) & 0xefc6_0000;
    y ^ (y >> 18)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_are_two_little_endian_words() {
        // Schneier's test vector for the key "abcdefghijklmnopqrstuvwxyz".
        let cipher = Cipher::new(b"abcdefghijklmnopqrstuvwxyz").unwrap();
        let mut data = Vec::new();
        data.extend(0x424c_4f57_u32.to_le_bytes());
        data.extend(0x4649_5348_u32.to_le_bytes());
        data.extend(b"tail");
        let plain = data.clone();
        cipher.encipher(&mut data);
        assert_eq!(data[..4], 0x324e_d0fe_u32.to_le_bytes());
        assert_eq!(data[4..8], 0xf413_a203_u32.to_le_bytes());
        assert_eq!(&data[8..], b"tail");
        cipher.decipher(&mut data);
        assert_eq!(data, plain);
        assert!(Cipher::new(b"abc").is_none());
    }

    #[test]
    fn names_only_change_their_letters() {
        let encryption = Encryption::new(0xffe6_95d1, 1);
        let name = b"\x83\x41_Zz09.hg3";
        for index in 0..300 {
            let hidden = encryption.encipher_name(name, index);
            assert_eq!(encryption.decipher_name(&hidden, index), name);
            assert_eq!(hidden[0], 0x83);
            assert_eq!(hidden[5..8], *b"09.");
        }
    }
}
