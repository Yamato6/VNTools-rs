//! Yeti's pak containers: a table of 16-byte entries (`u32 offset, u32
//! size, u32 0, u32 0`, little-endian) followed by the data. The first
//! offset is the table's size, so the entry count is `first / 16`. Empty
//! entries have offset and size 0; entries may be paks themselves.

/// Whether `data` looks like a pak: a table of whole entries whose
/// non-empty members all lie after the table and inside the data.
pub fn is_pak(data: &[u8]) -> bool {
    if data.len() < 16 {
        return false;
    }
    let first = u32::from_le_bytes(data[..4].try_into().unwrap()) as usize;
    if first == 0 || first % 16 != 0 || first > data.len() {
        return false;
    }
    (0..first / 16).all(|i| {
        let (offset, size) = entry(data, i);
        (offset, size) == (0, 0) || (offset >= first as u64 && offset + size <= data.len() as u64)
    })
}

/// `(offset, size)` of entry `i`; the caller checks it is in the table.
fn entry(data: &[u8], i: usize) -> (u64, u64) {
    let at = i * 16;
    let word = |k: usize| {
        u64::from(u32::from_le_bytes(
            data[at + k..at + k + 4].try_into().unwrap(),
        ))
    };
    (word(0), word(4))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pak(entries: &[(u32, u32)], len: usize) -> Vec<u8> {
        let mut data = vec![0u8; len];
        for (i, &(o, s)) in entries.iter().enumerate() {
            data[i * 16..i * 16 + 4].copy_from_slice(&o.to_le_bytes());
            data[i * 16 + 4..i * 16 + 8].copy_from_slice(&s.to_le_bytes());
        }
        data
    }

    #[test]
    fn tables_are_checked() {
        assert!(is_pak(&pak(&[(32, 8), (0, 0)], 40)));
        assert!(!is_pak(&pak(&[(32, 9), (0, 0)], 40)));
        assert!(!is_pak(&pak(&[(32, 8), (16, 8)], 40)));
        assert!(!is_pak(&pak(&[(24, 8)], 40)));
        assert!(!is_pak(&pak(&[(48, 0)], 40)));
        assert!(!is_pak(&[0; 15]));
        assert!(!is_pak(&[0; 32]));
    }
}
