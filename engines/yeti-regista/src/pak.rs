//! Yeti's pak containers: a table of 16-byte entries (`u32 offset, u32
//! size, u32 0, u32 0`, little-endian) followed by the data. The first
//! offset is the table's size, so the entry count is `first / 16`. Empty
//! entries have offset and size 0; entries may be paks themselves.

use std::collections::{BTreeMap, BTreeSet};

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

/// A pak could not be rebuilt.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BuildError {
    #[error("entry {0:?} is not inside a pak")]
    NoEntry(Vec<usize>),
    #[error("the pak would be larger than 4 GiB")]
    TooLarge,
}

/// The inverse of [`entries`]: the table, then each non-empty entry
/// aligned to 16 bytes (as the game's paks are laid out).
pub fn build(entries: &[&[u8]]) -> Result<Vec<u8>, BuildError> {
    let table = 16 * entries.len();
    let mut out = vec![0u8; table];
    for (i, data) in entries.iter().enumerate() {
        if data.is_empty() {
            continue;
        }
        out.resize(out.len().next_multiple_of(16), 0);
        let offset = u32::try_from(out.len()).map_err(|_| BuildError::TooLarge)?;
        let size = u32::try_from(data.len()).map_err(|_| BuildError::TooLarge)?;
        out[i * 16..i * 16 + 4].copy_from_slice(&offset.to_le_bytes());
        out[i * 16 + 4..i * 16 + 8].copy_from_slice(&size.to_le_bytes());
        out.extend_from_slice(data);
    }
    u32::try_from(out.len()).map_err(|_| BuildError::TooLarge)?;
    Ok(out)
}

/// Replaces leaves of a pak, nested paks included, and rebuilds the paks
/// on their way. Each key is a leaf's path of entry indices, as in the
/// names [`walk`] gives (`00012_003_001` is `[3, 1]`); the empty path
/// replaces `data` itself. Paks touched are laid out again with
/// [`build`]; the others keep their bytes.
pub fn replace_leaves(
    data: &[u8],
    replacements: &BTreeMap<Vec<usize>, Vec<u8>>,
) -> Result<Vec<u8>, BuildError> {
    replace_in(data, replacements, &[])
}

fn replace_in(
    data: &[u8],
    replacements: &BTreeMap<Vec<usize>, Vec<u8>>,
    at: &[usize],
) -> Result<Vec<u8>, BuildError> {
    if let Some(new) = replacements.get(at) {
        return Ok(new.clone());
    }
    let below: BTreeSet<usize> = replacements
        .keys()
        .filter(|path| path.len() > at.len() && path.starts_with(at))
        .map(|path| path[at.len()])
        .collect();
    let no_entry = |i: usize| BuildError::NoEntry([at, &[i]].concat());
    if !is_pak(data) {
        return Err(no_entry(below.first().copied().unwrap_or(0)));
    }
    let old = entries(data);
    let mut new = Vec::new();
    for &i in &below {
        if old.get(i).is_none_or(|sub| sub.is_empty()) {
            return Err(no_entry(i));
        }
        new.push((i, replace_in(old[i], replacements, &[at, &[i]].concat())?));
    }
    let mut list = old;
    for (i, sub) in &new {
        list[*i] = sub;
    }
    build(&list)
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

    #[test]
    fn built_paks_align_entries_and_read_back() {
        let built = build(&[b"abc", b"", b"defgh"]).unwrap();
        assert_eq!(built.len(), 48 + 16 + 5);
        assert_eq!(&built[..8], &[48, 0, 0, 0, 3, 0, 0, 0]);
        assert_eq!(&built[16..32], &[0; 16]);
        assert_eq!(&built[32..40], &[64, 0, 0, 0, 5, 0, 0, 0]);
        assert!(is_pak(&built));
        assert_eq!(entries(&built), [&b"abc"[..], b"", b"defgh"]);
    }

    #[test]
    fn leaves_are_replaced_through_nested_paks() {
        let inner = build(&[b"abcd", b"efgh"]).unwrap();
        let outer = build(&[&inner, b"", b"xtx\0tail"]).unwrap();
        let replace = |pairs: &[(&[usize], &[u8])]| {
            let map = pairs
                .iter()
                .map(|(path, data)| (path.to_vec(), data.to_vec()))
                .collect();
            replace_leaves(&outer, &map)
        };
        let new = replace(&[(&[0, 1], b"longer leaf"), (&[2], b"xtx\0")]).unwrap();
        let leaves = walk(&new, "").unwrap();
        let leaves: Vec<_> = leaves.iter().map(|(n, d)| (n.as_str(), *d)).collect();
        assert_eq!(
            leaves,
            [
                ("000_000", &b"abcd"[..]),
                ("000_001", b"longer leaf"),
                ("002", b"xtx\0"),
            ]
        );
        assert_eq!(replace(&[]).unwrap(), outer);
        assert_eq!(replace(&[(&[], b"whole")]).unwrap(), b"whole");
        assert_eq!(replace(&[(&[1], b"x")]), Err(BuildError::NoEntry(vec![1])));
        assert_eq!(
            replace(&[(&[2, 0], b"x")]),
            Err(BuildError::NoEntry(vec![2, 0]))
        );
        assert_eq!(
            replace(&[(&[0, 5], b"x")]),
            Err(BuildError::NoEntry(vec![0, 5]))
        );
    }
}
