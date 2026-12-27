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

/// Most members (leaves and nested paks) a walk may visit: entries may
/// overlap, so nested paks could otherwise name the same bytes an
/// exponential number of times.
pub const MAX_MEMBERS: usize = 1 << 16;

/// A pak walk met more than [`MAX_MEMBERS`] members.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the pak holds more than {MAX_MEMBERS} members")]
pub struct TooManyMembers;

/// The data of every entry of a pak, empty for empty entries. The caller
/// checks [`is_pak`] first.
pub fn entries(data: &[u8]) -> Vec<&[u8]> {
    let count = u32::from_le_bytes(data[..4].try_into().unwrap()) as usize / 16;
    (0..count)
        .map(|i| match entry(data, i) {
            (_, 0) => &[][..],
            (offset, size) => &data[offset as usize..(offset + size) as usize],
        })
        .collect()
}

/// Every leaf of a pak, nested paks included, in table order, as
/// `(name, data)`: the name is `prefix` and the entry's index (`003`),
/// with `_` between the levels (`00012_003_001`). Empty entries are
/// skipped; an entry is walked into when it is a pak and not an XTX
/// texture. The caller checks [`is_pak`] first.
pub fn walk<'a>(data: &'a [u8], prefix: &str) -> Result<Vec<(String, &'a [u8])>, TooManyMembers> {
    let mut leaves = Vec::new();
    let mut visited = 0;
    // Paks still to walk, each with its entries left (reversed) and name.
    let mut stack = vec![(prefix.to_owned(), numbered(data))];
    while let Some((prefix, pending)) = stack.last_mut() {
        let Some((i, sub)) = pending.pop() else {
            stack.pop();
            continue;
        };
        visited += 1;
        if visited > MAX_MEMBERS {
            return Err(TooManyMembers);
        }
        let name = format!("{prefix}{i:03}");
        if !crate::is_xtx(sub) && is_pak(sub) {
            stack.push((format!("{name}_"), numbered(sub)));
        } else {
            leaves.push((name, sub));
        }
    }
    Ok(leaves)
}

/// The non-empty entries of a pak with their indices, last first.
fn numbered(data: &[u8]) -> Vec<(usize, &[u8])> {
    let mut list: Vec<_> = entries(data)
        .into_iter()
        .enumerate()
        .filter(|(_, sub)| !sub.is_empty())
        .collect();
    list.reverse();
    list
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

    #[test]
    fn nested_paks_are_walked_in_order() {
        // Entry 0: a nested pak of two leaves; 1: empty; 2: a texture.
        let mut inner = pak(&[(32, 4), (36, 4)], 40);
        inner[32..40].copy_from_slice(b"abcdefgh");
        let mut outer = pak(&[(48, 40), (0, 0), (88, 8)], 96);
        outer[48..88].copy_from_slice(&inner);
        outer[88..96].copy_from_slice(b"xtx\0tail");
        let leaves = walk(&outer, "00007_").unwrap();
        let names: Vec<_> = leaves.iter().map(|(n, d)| (n.as_str(), *d)).collect();
        assert_eq!(
            names,
            [
                ("00007_000_000", &b"abcd"[..]),
                ("00007_000_001", b"efgh"),
                ("00007_002", b"xtx\0tail"),
            ]
        );
        assert_eq!(entries(&outer)[1], b"");
    }

    #[test]
    fn overlapping_paks_stop_at_the_member_cap() {
        // 200 entries naming the same pak of 200 entries...: 200^3 leaves.
        let n = 200u32;
        let table = 16 * n;
        let inner = |len: usize| {
            let size = len as u32 - table;
            pak(&vec![(table, size); n as usize], len)
        };
        let mut data = inner(table as usize + 8);
        for _ in 0..2 {
            let mut outer = inner(table as usize + data.len());
            outer[table as usize..].copy_from_slice(&data);
            data = outer;
        }
        assert!(is_pak(&data));
        assert_eq!(walk(&data, ""), Err(TooManyMembers));
    }
}
