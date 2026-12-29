//! The LZSS of packs with compression 1: a 4 KiB window of zeros written
//! from 0xFEE, flag bytes read from the lowest bit (1 = a literal byte, 0 =
//! two bytes with a 12-bit window position and a length of 3 to 18).

use thiserror::Error;

const WINDOW: usize = 0x1000;
const MAX_MATCH: usize = 18;
/// Matches of up to this many bytes are written as literals.
const THRESHOLD: usize = 2;
/// "No node" in the search tree.
const NIL: usize = WINDOW;

#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
#[error("the LZSS data gives {actual} bytes instead of {expected}")]
pub struct LzssError {
    pub expected: usize,
    pub actual: usize,
}

/// Decodes `size` bytes; whatever follows them is ignored (the shipped
/// members end in a few bytes of leftover memory).
pub fn decode(data: &[u8], size: usize) -> Result<Vec<u8>, LzssError> {
    // Two bytes give at most 18, which bounds a damaged size.
    let mut out = Vec::with_capacity(size.min(data.len().saturating_mul(MAX_MATCH / 2)));
    let mut window = [0u8; WINDOW];
    let mut at = WINDOW - MAX_MATCH;
    let mut input = data.iter().copied();
    'groups: while out.len() < size {
        let Some(flags) = input.next() else { break };
        for bit in 0..8 {
            if out.len() >= size {
                break 'groups;
            }
            let Some(first) = input.next() else {
                break 'groups;
            };
            if flags >> bit & 1 != 0 {
                out.push(first);
                window[at] = first;
                at = (at + 1) % WINDOW;
                continue;
            }
            let Some(second) = input.next() else {
                break 'groups;
            };
            let from = usize::from(first) | usize::from(second & 0xF0) << 4;
            for k in 0..usize::from(second & 0x0F) + THRESHOLD + 1 {
                let byte = window[(from + k) % WINDOW];
                out.push(byte);
                window[at] = byte;
                at = (at + 1) % WINDOW;
            }
        }
    }
    out.truncate(size);
    if out.len() < size {
        return Err(LzssError {
            expected: size,
            actual: out.len(),
        });
    }
    Ok(out)
}

/// Encodes `data` as the game's packer does: the classic LZSS with binary
/// search trees, one per first byte. The shipped members are this output
/// plus their leftover bytes.
pub fn encode(data: &[u8]) -> Vec<u8> {
    let mut tree = Tree::new();
    let mut out = Vec::new();
    // `start` is where the window's oldest bytes are replaced, `at` where
    // the text still to be coded begins.
    let (mut start, mut at) = (0, WINDOW - MAX_MATCH);
    let mut input = data.iter().copied();
    let mut left = 0;
    for byte in input.by_ref().take(MAX_MATCH) {
        tree.text[at + left] = byte;
        left += 1;
    }
    if left == 0 {
        return out;
    }
    for i in 1..=MAX_MATCH {
        tree.insert(at - i);
    }
    let mut found = tree.insert(at);

    let mut group = vec![0u8];
    let mut mask = 1u8;
    while left > 0 {
        let length = found.length.min(left);
        let coded = if length <= THRESHOLD {
            group[0] |= mask;
            group.push(tree.text[at]);
            1
        } else {
            group.push(found.position as u8);
            group.push((found.position >> 4 & 0xF0) as u8 | (length - THRESHOLD - 1) as u8);
            length
        };
        mask = mask.rotate_left(1);
        if mask == 1 {
            out.append(&mut group);
            group.push(0);
        }
        for _ in 0..coded {
            tree.remove(start);
            if let Some(byte) = input.next() {
                tree.text[start] = byte;
                // The first bytes are repeated after the end, so matches
                // are compared without wrapping.
                if start < MAX_MATCH - 1 {
                    tree.text[start + WINDOW] = byte;
                }
            } else {
                left -= 1;
            }
            start = (start + 1) % WINDOW;
            at = (at + 1) % WINDOW;
            if left > 0 {
                found = tree.insert(at);
            }
        }
    }
    if group.len() > 1 {
        out.append(&mut group);
    }
    out
}

#[derive(Clone, Copy)]
struct Match {
    position: usize,
    length: usize,
}

/// Binary search trees over the window's strings of [`MAX_MATCH`] bytes.
/// `right` has an extra root per first byte, after [`NIL`].
struct Tree {
    text: Vec<u8>,
    left: Vec<usize>,
    right: Vec<usize>,
    parent: Vec<usize>,
}

impl Tree {
    fn new() -> Self {
        Tree {
            text: vec![0; WINDOW + MAX_MATCH - 1],
            left: vec![NIL; WINDOW + 1],
            right: vec![NIL; WINDOW + 257],
            parent: vec![NIL; WINDOW + 1],
        }
    }

    /// Adds the string at `node` and returns the longest match on the way
    /// down (the first one of that length). A string equal in full takes
    /// the place of the old one.
    fn insert(&mut self, node: usize) -> Match {
        let mut best = Match {
            position: 0,
            length: 0,
        };
        let mut at = WINDOW + 1 + usize::from(self.text[node]);
        let mut goes_right = true;
        self.left[node] = NIL;
        self.right[node] = NIL;
        loop {
            let next = if goes_right {
                &mut self.right[at]
            } else {
                &mut self.left[at]
            };
            if *next == NIL {
                *next = node;
                self.parent[node] = at;
                return best;
            }
            at = *next;
            let length = 1
                + (1..MAX_MATCH)
                    .take_while(|&i| self.text[node + i] == self.text[at + i])
                    .count();
            if length > best.length {
                best = Match {
                    position: at,
                    length,
                };
                if length == MAX_MATCH {
                    break;
                }
            }
            if length < MAX_MATCH {
                goes_right = self.text[node + length] >= self.text[at + length];
            }
        }
        self.left[node] = self.left[at];
        self.right[node] = self.right[at];
        self.parent[self.left[at]] = node;
        self.parent[self.right[at]] = node;
        self.replace(at, node);
        self.parent[at] = NIL;
        best
    }

    fn remove(&mut self, node: usize) {
        if self.parent[node] == NIL {
            return;
        }
        let heir = if self.right[node] == NIL {
            self.left[node]
        } else if self.left[node] == NIL {
            self.right[node]
        } else {
            let mut heir = self.left[node];
            if self.right[heir] != NIL {
                while self.right[heir] != NIL {
                    heir = self.right[heir];
                }
                let (parent, child) = (self.parent[heir], self.left[heir]);
                self.right[parent] = child;
                self.parent[child] = parent;
                self.left[heir] = self.left[node];
                self.parent[self.left[node]] = heir;
            }
            self.right[heir] = self.right[node];
            self.parent[self.right[node]] = heir;
            heir
        };
        self.replace(node, heir);
        self.parent[node] = NIL;
    }

    /// Hangs `new` where `old` was.
    fn replace(&mut self, old: usize, new: usize) {
        let parent = self.parent[old];
        self.parent[new] = parent;
        if self.right[parent] == old {
            self.right[parent] = new;
        } else {
            self.left[parent] = new;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_literals_and_matches() {
        // "abc", then 5 bytes from where they were written (0xFEE).
        let data = [0b0111, b'a', b'b', b'c', 0xEE, 0xF2, 0xAA, 0xBB];
        assert_eq!(decode(&data[..6], 8).unwrap(), b"abcabcab");
        // Bytes after the last one are ignored.
        assert_eq!(decode(&data, 8).unwrap(), b"abcabcab");
        assert_eq!(
            decode(&data[..6], 9),
            Err(LzssError {
                expected: 9,
                actual: 8
            })
        );
    }

    #[test]
    fn round_trips() {
        let mut noise = 1u32;
        let long: Vec<u8> = (0..20_000)
            .map(|i| {
                noise = noise.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                if i % 700 < 300 {
                    7
                } else {
                    (noise >> 28) as u8
                }
            })
            .collect();
        for data in [&b""[..], b"a", b"abcabcabcabc", &[0; 5000], &long] {
            assert_eq!(decode(&encode(data), data.len()).unwrap(), data);
        }
        assert!(encode(&long).len() < long.len());
    }

    #[test]
    fn a_huge_size_does_not_allocate() {
        assert!(decode(&[0xFF, 1, 2], usize::MAX).is_err());
    }
}
