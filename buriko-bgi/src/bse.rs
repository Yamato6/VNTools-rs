//! BSE 1.0 and 1.1: a layer of later games that encrypts the first 0x40
//! bytes of a member.

const MAGIC: &[u8] = b"BSE 1.";
const HEADER_SIZE: usize = 0x10;
/// Encrypted bytes after the header.
const HIDDEN_SIZE: usize = 0x40;

/// The generator's numbers: version 1.0 or 1.1.
struct Keys {
    key: i32,
    second_version: bool,
}

impl Keys {
    fn next(&mut self) -> u32 {
        let (first, shift, second, add, xor) = if self.second_version {
            (127, 7, 83, 53, 0xb97a_7e5c)
        } else {
            (257, 8, 97, 23, 0xa6cd_9b75)
        };
        let sum = (self.key.wrapping_mul(first) >> shift)
            .wrapping_add(self.key.wrapping_mul(second))
            .wrapping_add(add);
        let value = (sum as u32 ^ xor).rotate_left(16);
        self.key = value as i32;
        value
    }
}

fn version(data: &[u8]) -> Option<u16> {
    if data.len() < HEADER_SIZE + HIDDEN_SIZE || !data.starts_with(MAGIC) {
        return None;
    }
    let version = u16::from_le_bytes([data[8], data[9]]);
    matches!(version, 0x100 | 0x101).then_some(version)
}

pub fn is_bse(data: &[u8]) -> bool {
    version(data).is_some()
}

/// The data under the layer, or `None` if there is no such layer.
pub fn decrypt(data: &[u8]) -> Option<Vec<u8>> {
    let mut keys = Keys {
        second_version: version(data)? == 0x101,
        key: i32::from_le_bytes([data[12], data[13], data[14], data[15]]),
    };
    let mut out = data[HEADER_SIZE..].to_vec();
    let mut done = [false; HIDDEN_SIZE];
    for _ in 0..HIDDEN_SIZE {
        let mut at = keys.next() as usize % HIDDEN_SIZE;
        while done[at] {
            at = (at + 1) % HIDDEN_SIZE;
        }
        let shift = keys.next() & 7;
        let right = keys.next() & 1 == 0;
        let byte = out[at].wrapping_sub(keys.next() as u8);
        out[at] = if right {
            byte.rotate_right(shift)
        } else {
            byte.rotate_left(shift)
        };
        done[at] = true;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No game at hand has this layer: the expected bytes are what the
    /// Python VNTools gives for the same made-up member.
    #[test]
    fn both_versions_decrypt_as_the_python_tool_does() {
        let expected = [
            (
                0x100u16,
                "eab90361117cbba707380fbe938c8207f4ab4815e4e38a7ddbd78d6e115edfcc\
                 a6168f0e26bfe3fba40d1430f8a0731b5e16fcd9cbfa80b9dd7adf7cc0f783b1",
            ),
            (
                0x101,
                "c485c88ff08c207dfb13c8cfdc5582e49a4bfc9f91f21062322cf59b9467867a\
                 febae15559fb425fbae3a3e596c03710d72682ac5fa502c72693d0d826d4a5d1",
            ),
        ];
        for (version, hidden) in expected {
            let mut data = b"BSE 1.0\0".to_vec();
            data.extend(version.to_le_bytes());
            data.extend([0, 0]);
            data.extend(0x89ab_cdefu32.to_le_bytes());
            data.extend(0..64);
            data.extend(b"tail");
            let out = decrypt(&data).unwrap();
            let hex: String = out[..64].iter().map(|b| format!("{b:02x}")).collect();
            assert_eq!(hex, hidden);
            assert_eq!(&out[64..], b"tail");
            assert!(decrypt(&data[..0x4f]).is_none());
        }
    }
}
