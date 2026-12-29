//! The engine's Huffman coding, used by every pack's index and by the
//! members of packs with compression 2.
//!
//! Bits are read from the highest of each byte. The tree comes first, in
//! preorder: 1 is an inner node, followed by its left and right children;
//! 0 is a leaf, followed by its 8-bit symbol. Then the codes: 0 goes left,
//! 1 goes right.

use thiserror::Error;

/// The most a tree of a single symbol may expand to: its codes take no
/// bits, so nothing else bounds the output.
const SINGLE_SYMBOL_LIMIT: usize = 1 << 24;

#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum HuffmanError {
    #[error("the Huffman data ends early")]
    Truncated,
    #[error("the Huffman tree has more than 256 leaves")]
    BadTree,
    #[error("a Huffman tree of one symbol cannot expand to {0} bytes")]
    SingleSymbol(usize),
}

struct Bits<'a> {
    data: &'a [u8],
    position: usize,
}

impl Bits<'_> {
    fn bit(&mut self) -> Result<bool, HuffmanError> {
        let byte = self
            .data
            .get(self.position >> 3)
            .ok_or(HuffmanError::Truncated)?;
        let bit = byte >> (7 - (self.position & 7)) & 1;
        self.position += 1;
        Ok(bit != 0)
    }

    fn byte(&mut self) -> Result<u8, HuffmanError> {
        let mut value = 0;
        for _ in 0..8 {
            value = value << 1 | u8::from(self.bit()?);
        }
        Ok(value)
    }
}

#[derive(Clone, Copy, Debug)]
enum Node {
    Leaf(u8),
    /// Index in the list of inner nodes.
    Inner(usize),
}

fn read_tree(bits: &mut Bits) -> Result<(Node, Vec<[Node; 2]>), HuffmanError> {
    if !bits.bit()? {
        return Ok((Node::Leaf(bits.byte()?), Vec::new()));
    }
    let mut inner = vec![[Node::Leaf(0); 2]];
    // Inner nodes still being read, with the side that comes next.
    let mut open = vec![(0, 0)];
    while let Some((node, side)) = open.pop() {
        if side == 0 {
            open.push((node, 1));
        }
        inner[node][side] = if bits.bit()? {
            // A tree of 256 leaves has 255 inner nodes.
            if inner.len() == 255 {
                return Err(HuffmanError::BadTree);
            }
            inner.push([Node::Leaf(0); 2]);
            open.push((inner.len() - 1, 0));
            Node::Inner(inner.len() - 1)
        } else {
            Node::Leaf(bits.byte()?)
        };
    }
    Ok((Node::Inner(0), inner))
}

/// Decodes `size` bytes; whatever follows them is ignored.
pub fn decode(data: &[u8], size: usize) -> Result<Vec<u8>, HuffmanError> {
    let mut bits = Bits { data, position: 0 };
    let (root, inner) = read_tree(&mut bits)?;
    if let Node::Leaf(symbol) = root {
        if size > SINGLE_SYMBOL_LIMIT {
            return Err(HuffmanError::SingleSymbol(size));
        }
        return Ok(vec![symbol; size]);
    }
    // Every code takes at least a bit, which bounds a damaged size.
    if size > data.len().saturating_mul(8) {
        return Err(HuffmanError::Truncated);
    }
    let mut out = Vec::with_capacity(size);
    let mut node = 0;
    while out.len() < size {
        match inner[node][usize::from(bits.bit()?)] {
            Node::Leaf(symbol) => {
                out.push(symbol);
                node = 0;
            }
            Node::Inner(next) => node = next,
        }
    }
    Ok(out)
}

/// Encodes `data` with the tree the game's own packer builds, so an
/// unchanged index gives the shipped bytes.
///
/// The symbols present, in ascending order, form a binary heap by
/// frequency, built bottom-up. Each step takes the least node off the heap
/// and replaces the new least one by the pair of both.
pub fn encode(data: &[u8]) -> Vec<u8> {
    let mut frequencies = [0usize; 256];
    for &byte in data {
        frequencies[usize::from(byte)] += 1;
    }
    let mut symbols: Vec<u8> = (0..=255)
        .filter(|&s| frequencies[usize::from(s)] > 0)
        .collect();
    // A code needs at least a bit, so the tree needs two leaves.
    for spare in [0, 1] {
        if symbols.len() < 2 && !symbols.contains(&spare) {
            symbols.push(spare);
        }
    }

    let mut inner: Vec<[Node; 2]> = Vec::new();
    let mut heap: Vec<(usize, Node)> = symbols
        .iter()
        .map(|&s| (frequencies[usize::from(s)], Node::Leaf(s)))
        .collect();
    for i in (0..heap.len() / 2).rev() {
        sift_down(&mut heap, i);
    }
    while heap.len() > 1 {
        let first = heap.swap_remove(0);
        sift_down(&mut heap, 0);
        let second = heap[0];
        inner.push([first.1, second.1]);
        heap[0] = (first.0 + second.0, Node::Inner(inner.len() - 1));
        sift_down(&mut heap, 0);
    }

    let mut out = BitWriter::default();
    let mut codes: Vec<Vec<bool>> = vec![Vec::new(); 256];
    let mut pending = vec![(heap[0].1, Vec::new())];
    while let Some((node, code)) = pending.pop() {
        match node {
            Node::Leaf(symbol) => {
                out.bit(false);
                for i in (0..8).rev() {
                    out.bit(symbol >> i & 1 != 0);
                }
                codes[usize::from(symbol)] = code;
            }
            Node::Inner(i) => {
                out.bit(true);
                // The left child is written first.
                for side in [1, 0] {
                    let mut code = code.clone();
                    code.push(side == 1);
                    pending.push((inner[i][side], code));
                }
            }
        }
    }
    for &byte in data {
        for &bit in &codes[usize::from(byte)] {
            out.bit(bit);
        }
    }
    out.bytes
}

/// Moves the node at `i` down until no child is less frequent.
fn sift_down(heap: &mut [(usize, Node)], mut i: usize) {
    loop {
        let mut child = 2 * i + 1;
        if child >= heap.len() {
            return;
        }
        if child + 1 < heap.len() && heap[child + 1].0 < heap[child].0 {
            child += 1;
        }
        if heap[i].0 <= heap[child].0 {
            return;
        }
        heap.swap(i, child);
        i = child;
    }
}

#[derive(Default)]
struct BitWriter {
    bytes: Vec<u8>,
    used: usize,
}

impl BitWriter {
    fn bit(&mut self, bit: bool) {
        if self.used % 8 == 0 {
            self.bytes.push(0);
        }
        if bit && let Some(last) = self.bytes.last_mut() {
            *last |= 0x80 >> (self.used % 8);
        }
        self.used += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_a_tree_written_by_hand() {
        // (a (b c)), then a b c a: 0 10 11 0.
        // 1 0'01100001 1 0'01100010 0'01100011 | 0 10 11 0
        let data = [
            0b1001_1000,
            0b0110_0110,
            0b0010_0011,
            0b0001_1010,
            0b1100_0000,
        ];
        assert_eq!(decode(&data, 4).unwrap(), b"abca");
        assert_eq!(decode(&data, 100), Err(HuffmanError::Truncated));
    }

    #[test]
    fn round_trips() {
        let all: Vec<u8> = (0..=255).cycle().take(1000).collect();
        for data in [&b""[..], b"a", b"\0\0\0\0", b"\x01", b"hello world", &all] {
            let packed = encode(data);
            assert_eq!(decode(&packed, data.len()).unwrap(), data);
        }
    }

    #[test]
    fn bad_data_is_an_error() {
        assert_eq!(decode(b"", 1), Err(HuffmanError::Truncated));
        assert_eq!(decode(&[0xFF; 100], 1), Err(HuffmanError::BadTree));
        // A lone leaf expands to any size without using bits.
        assert_eq!(decode(&[0x20, 0x80], 3).unwrap(), b"AAA");
        assert!(matches!(
            decode(&[0x20, 0x80], usize::MAX),
            Err(HuffmanError::SingleSymbol(_))
        ));
    }
}
