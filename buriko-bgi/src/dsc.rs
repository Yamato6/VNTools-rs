//! `DSC FORMAT 1.00`: LZ copies and literals under one canonical Huffman
//! code, whose table is hidden with the engine's byte generator.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use thiserror::Error;

use crate::keys::KeyGen;

pub const MAGIC: &[u8; 16] = b"DSC FORMAT 1.00\0";
/// The first 16 bits of the magic, as the generator takes them.
const KEY_MAGIC: u32 = u32::from_le_bytes([0, 0, b'D', b'S']);
/// Magic, key, size, symbol count and an unused word.
const HEADER_SIZE: usize = 0x20;
/// 256 literals, then 256 copy lengths.
const SYMBOLS: usize = 512;
const DATA_START: usize = HEADER_SIZE + SYMBOLS;

const MIN_LENGTH: usize = 2;
const MAX_LENGTH: usize = 257;
/// Copies cannot start at the byte before: the 12 bits of the distance
/// count from 2.
const MIN_DISTANCE: usize = 2;
const MAX_DISTANCE: usize = 4097;
const DISTANCE_BITS: u32 = 12;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum DscError {
    #[error("not DSC data")]
    NotDsc,
    #[error("the DSC data is cut short")]
    Truncated,
    #[error("the DSC code table is not valid")]
    BadTable,
    #[error("a DSC copy starts before the data")]
    BadCopy,
    #[error("the DSC data should have {expected} bytes and has {actual}")]
    SizeMismatch { expected: u32, actual: String },
    #[error("too large for DSC, which has 32-bit sizes")]
    TooLarge,
}

pub fn is_dsc(data: &[u8]) -> bool {
    data.starts_with(MAGIC)
}

/// The canonical code: at each depth, the first codes are symbols, in their
/// order, and the rest go on.
struct Code {
    /// How many symbols each depth has.
    counts: Vec<u32>,
    /// All symbols, by depth and number.
    symbols: Vec<u16>,
}

impl Code {
    fn new(depths: &[u8]) -> Result<Code, DscError> {
        let deepest = depths.iter().copied().max().unwrap_or(0);
        let mut counts = vec![0u32; usize::from(deepest) + 1];
        let mut symbols: Vec<u16> = (0u16..)
            .zip(depths)
            .filter(|&(_, &depth)| depth > 0)
            .map(|(symbol, _)| symbol)
            .collect();
        symbols.sort_by_key(|&symbol| depths[usize::from(symbol)]);
        let mut open = 1;
        for &symbol in &symbols {
            counts[usize::from(depths[usize::from(symbol)])] += 1;
        }
        for &count in &counts[1..] {
            // Every open code leads to a symbol, so this stays small.
            open = (open * 2u32).checked_sub(count).ok_or(DscError::BadTable)?;
            if open as usize > SYMBOLS {
                return Err(DscError::BadTable);
            }
        }
        if open != 0 {
            return Err(DscError::BadTable);
        }
        Ok(Code { counts, symbols })
    }

    fn read(&self, bits: &mut Bits) -> Option<u16> {
        let mut code = 0;
        let mut first = 0;
        for &count in &self.counts[1..] {
            code = code * 2 + bits.read(1)?;
            if code < count {
                return Some(self.symbols[(first + code) as usize]);
            }
            code -= count;
            first += count;
        }
        unreachable!("the code is complete")
    }
}

/// Bits from the highest of each byte.
struct Bits<'a> {
    data: &'a [u8],
    position: usize,
}

impl Bits<'_> {
    fn read(&mut self, count: u32) -> Option<u32> {
        let mut value = 0;
        for _ in 0..count {
            let byte = *self.data.get(self.position / 8)?;
            value = value * 2 + u32::from(byte >> (7 - self.position % 8) & 1);
            self.position += 1;
        }
        Some(value)
    }
}

/// The data under the layer.
pub fn unpack(data: &[u8]) -> Result<Vec<u8>, DscError> {
    let (out, size) = decode(data, None)?;
    if out.len() != size as usize {
        return Err(DscError::SizeMismatch {
            expected: size,
            actual: out.len().to_string(),
        });
    }
    Ok(out)
}

/// The first bytes of the data, at least `wanted` if `data`, which may be
/// cut short, has them.
pub fn unpack_head(data: &[u8], wanted: usize) -> Result<Vec<u8>, DscError> {
    decode(data, Some(wanted)).map(|(out, _)| out)
}

/// Also gives the size in the header. With `wanted`, it stops there or
/// where the data ends.
fn decode(data: &[u8], wanted: Option<usize>) -> Result<(Vec<u8>, u32), DscError> {
    if !is_dsc(data) {
        return Err(DscError::NotDsc);
    }
    if data.len() < DATA_START {
        return Err(DscError::Truncated);
    }
    let word = |at: usize| u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]);
    let mut keys = KeyGen::new(word(0x10), KEY_MAGIC);
    let size = word(0x14);
    let count = word(0x18);
    let mut depths = [0; SYMBOLS];
    for (depth, hidden) in depths.iter_mut().zip(&data[HEADER_SIZE..]) {
        *depth = hidden.wrapping_sub(keys.next());
    }
    let mut out = Vec::new();
    if count == 0 {
        return Ok((out, size));
    }
    let code = Code::new(&depths)?;
    let mut bits = Bits {
        data: &data[DATA_START..],
        position: 0,
    };
    for _ in 0..count {
        if wanted.is_some_and(|wanted| out.len() >= wanted) {
            break;
        }
        let symbol = code.read(&mut bits);
        let copy = match symbol {
            Some(symbol @ 256..) => bits
                .read(DISTANCE_BITS)
                .map(|distance| Some((symbol, distance))),
            Some(_) => Some(None),
            None => None,
        };
        let (Some(symbol), Some(copy)) = (symbol, copy) else {
            if wanted.is_some() {
                break;
            }
            return Err(DscError::Truncated);
        };
        match copy {
            None => out.push(symbol as u8),
            Some((symbol, distance)) => {
                let length = usize::from(symbol - 256) + MIN_LENGTH;
                let distance = distance as usize + MIN_DISTANCE;
                let start = out.len().checked_sub(distance).ok_or(DscError::BadCopy)?;
                for i in start..start + length {
                    out.push(out[i]);
                }
            }
        }
        if out.len() > size as usize {
            return Err(DscError::SizeMismatch {
                expected: size,
                actual: "more".to_owned(),
            });
        }
    }
    Ok((out, size))
}

/// The key that new data gets; any would do.
const KEY: u32 = 0x2f1b_7a5c;
/// Depth limit of new codes. The games' own go down to 20.
const MAX_DEPTH: u8 = 15;
/// Earlier places tried for each copy.
const MAX_TRIES: usize = 64;
/// After a copy this long, the next byte is not searched again.
const LONG: u16 = 32;
/// Up to this length, shorter forms of a copy are weighed too.
const MAX_SHORT: usize = 32;

#[derive(Clone, Copy)]
enum Token {
    Literal(u8),
    Copy { length: usize, distance: usize },
}

impl Token {
    fn symbol(self) -> usize {
        match self {
            Token::Literal(byte) => byte.into(),
            Token::Copy { length, .. } => 256 + length - MIN_LENGTH,
        }
    }
}

/// Compresses data. The result is not the one of the game's own tool, but
/// it is about as small.
pub fn pack(data: &[u8]) -> Result<Vec<u8>, DscError> {
    let size = u32::try_from(data.len()).map_err(|_| DscError::TooLarge)?;
    let copies = longest_copies(data);
    // The cheapest tokens depend on the code and the code on the tokens:
    // start from a guess and correct it.
    let mut depths = [9; SYMBOLS];
    let mut tokens = Vec::new();
    for _ in 0..3 {
        tokens = cheapest_tokens(data, &copies, &depths);
        let mut counts = [0u64; SYMBOLS];
        for token in &tokens {
            counts[token.symbol()] += 1;
        }
        depths = code_depths(&counts);
    }

    let mut out = Vec::with_capacity(DATA_START + data.len() / 2);
    out.extend_from_slice(MAGIC);
    for word in [KEY, size, tokens.len() as u32, 0] {
        out.extend_from_slice(&word.to_le_bytes());
    }
    let mut keys = KeyGen::new(KEY, KEY_MAGIC);
    out.extend(depths.iter().map(|depth| depth.wrapping_add(keys.next())));

    let codes = code_values(&depths);
    let mut pending = 0u64;
    let mut used = 0;
    for token in tokens {
        let symbol = token.symbol();
        pending = pending << depths[symbol] | codes[symbol];
        used += u32::from(depths[symbol]);
        if let Token::Copy { distance, .. } = token {
            pending = pending << DISTANCE_BITS | (distance - MIN_DISTANCE) as u64;
            used += DISTANCE_BITS;
        }
        while used >= 8 {
            used -= 8;
            out.push((pending >> used) as u8);
        }
    }
    if used > 0 {
        out.push((pending << (8 - used)) as u8);
    }
    Ok(out)
}

/// For each position, the length and distance of the longest copy found, or
/// a length of 0.
fn longest_copies(data: &[u8]) -> Vec<(u16, u16)> {
    const NONE: u32 = u32::MAX;
    const KEY_BYTES: usize = 3;
    let mut last = vec![NONE; 1 << 16];
    // The previous place with the same first bytes, for each place.
    let mut previous = vec![NONE; data.len()];
    let mut copies = vec![(0, 0); data.len()];
    for at in 0..(data.len() + 1).saturating_sub(KEY_BYTES) {
        let rest = &data[at..data.len().min(at + MAX_LENGTH)];
        let word = u32::from_le_bytes([rest[0], rest[1], rest[2], 0]);
        let slot = (word.wrapping_mul(0x9e37_79b1) >> 16) as usize;
        let matching = |start: usize, known: usize| {
            known
                + (rest[known..].iter().zip(&data[start + known..]))
                    .take_while(|(a, b)| a == b)
                    .count()
        };
        let (mut best, mut distance) = (0, 0);
        if let Some((length @ LONG.., known)) = at.checked_sub(1).map(|at| copies[at]) {
            // Go on with the long copy of the byte before.
            distance = usize::from(known);
            best = matching(at - distance, usize::from(length) - 1);
        }
        let tries = if best > 0 { 0 } else { MAX_TRIES };
        let mut from = last[slot];
        for _ in 0..tries {
            if from == NONE || at - from as usize > MAX_DISTANCE {
                break;
            }
            let start = from as usize;
            // A longer copy has to match where the best one ended.
            if at - start >= MIN_DISTANCE && data[start + best] == rest[best] {
                let length = matching(start, 0);
                if length > best {
                    (best, distance) = (length, at - start);
                    if best == rest.len() {
                        break;
                    }
                }
            }
            from = previous[start];
        }
        if best >= KEY_BYTES {
            copies[at] = (best as u16, distance as u16);
        }
        previous[at] = last[slot];
        last[slot] = at as u32;
    }
    copies
}

/// The tokens that take the fewest bits with a code of these depths.
fn cheapest_tokens(data: &[u8], copies: &[(u16, u16)], depths: &[u8; SYMBOLS]) -> Vec<Token> {
    // Symbols without a code may get one in the next round.
    let bits = |symbol: usize| match depths[symbol] {
        0 => u64::from(MAX_DEPTH),
        depth => u64::from(depth),
    };
    // Bits from each position to the end, and the length to take there.
    let mut costs = vec![0u64; data.len() + 1];
    let mut lengths = vec![1u16; data.len()];
    for at in (0..data.len()).rev() {
        let mut cost = bits(data[at].into()) + costs[at + 1];
        let longest = usize::from(copies[at].0);
        let short = MIN_LENGTH..=longest.min(MAX_SHORT);
        for length in short.chain((longest > MAX_SHORT).then_some(longest)) {
            let copy =
                bits(256 + length - MIN_LENGTH) + u64::from(DISTANCE_BITS) + costs[at + length];
            if copy < cost {
                cost = copy;
                lengths[at] = length as u16;
            }
        }
        costs[at] = cost;
    }
    let mut tokens = Vec::new();
    let mut at = 0;
    while at < data.len() {
        let length = usize::from(lengths[at]);
        tokens.push(match length {
            1 => Token::Literal(data[at]),
            _ => Token::Copy {
                length,
                distance: copies[at].1.into(),
            },
        });
        at += length;
    }
    tokens
}

/// Huffman code depths for symbols used this many times, up to
/// [`MAX_DEPTH`]. At least two symbols get a code, so it is complete.
fn code_depths(counts: &[u64; SYMBOLS]) -> [u8; SYMBOLS] {
    let mut weights = *counts;
    for symbol in 0..2 {
        if weights.iter().filter(|&&weight| weight > 0).count() < 2 {
            weights[symbol] = weights[symbol].max(1);
        }
    }
    loop {
        // Leaves are nodes 0 to 511; each new node takes the next number.
        let mut parents = vec![0usize; SYMBOLS];
        let mut heap: BinaryHeap<_> = (weights.iter().enumerate())
            .filter(|&(_, &weight)| weight > 0)
            .map(|(symbol, &weight)| Reverse((weight, symbol)))
            .collect();
        while let (Some(Reverse(a)), Some(Reverse(b))) = (heap.pop(), heap.pop()) {
            let node = parents.len();
            parents.push(node);
            parents[a.1] = node;
            parents[b.1] = node;
            heap.push(Reverse((a.0 + b.0, node)));
            if heap.len() == 1 {
                break;
            }
        }
        // Parents have higher numbers than their children.
        let mut node_depths = vec![0usize; parents.len()];
        for node in (0..parents.len() - 1).rev() {
            node_depths[node] = node_depths[parents[node]] + 1;
        }
        let mut depths = [0; SYMBOLS];
        let mut deepest = 0;
        for (symbol, depth) in depths.iter_mut().enumerate() {
            if weights[symbol] > 0 {
                deepest = deepest.max(node_depths[symbol]);
                *depth = node_depths[symbol] as u8;
            }
        }
        if deepest <= MAX_DEPTH.into() {
            return depths;
        }
        // Flatter weights give a flatter tree.
        for weight in weights.iter_mut().filter(|weight| **weight > 0) {
            *weight = *weight / 2 + 1;
        }
    }
}

/// The code of each symbol, as [`Code`] numbers them.
fn code_values(depths: &[u8; SYMBOLS]) -> [u64; SYMBOLS] {
    let mut codes = [0; SYMBOLS];
    let mut next = 0;
    for depth in 1..=MAX_DEPTH {
        next *= 2;
        for (code, _) in codes.iter_mut().zip(depths).filter(|(_, d)| **d == depth) {
            *code = next;
            next += 1;
        }
    }
    codes
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bytes that no copy shortens.
    fn noise(len: usize) -> Vec<u8> {
        let mut state = 1u32;
        std::iter::repeat_with(|| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 24) as u8
        })
        .take(len)
        .collect()
    }

    /// Literals only, with the code of each byte the byte itself.
    fn literals(key: u32, data: &[u8]) -> Vec<u8> {
        let mut out = MAGIC.to_vec();
        for word in [key, data.len() as u32, data.len() as u32, 0] {
            out.extend(word.to_le_bytes());
        }
        let mut keys = KeyGen::new(key, KEY_MAGIC);
        out.extend((0..SYMBOLS).map(|i| keys.next().wrapping_add(if i < 256 { 8 } else { 0 })));
        out.extend(data);
        out
    }

    #[test]
    fn data_round_trips() {
        let text = "やまとの図書館、".repeat(700).into_bytes();
        // Weights that double each time ask for a code deeper than allowed.
        let skewed: Vec<u8> = (0..17u8).flat_map(|i| vec![i; 1 << i]).collect();
        let samples = [
            vec![],
            vec![0],
            vec![255; 2],
            vec![7; 100_000],
            b"abab".to_vec(),
            text.clone(),
            noise(20_000),
            skewed,
        ];
        for data in samples {
            let packed = pack(&data).unwrap();
            assert_eq!(unpack(&packed).unwrap(), data);
        }
        assert!(pack(&text).unwrap().len() < DATA_START + 200);
    }

    #[test]
    fn copies_reach_back_as_far_as_the_format_allows() {
        let mut data = noise(MAX_DISTANCE);
        data.extend_from_within(..200);
        let with_copy = pack(&data).unwrap().len();
        let mut farther = noise(MAX_DISTANCE + 1);
        farther.extend_from_within(..200);
        let without = pack(&farther).unwrap().len();
        assert!(with_copy + 150 < without, "{with_copy} {without}");
        assert_eq!(unpack(&pack(&data).unwrap()).unwrap(), data);
    }

    #[test]
    fn damaged_data_is_an_error() {
        let data = noise(300);
        let packed = literals(5, &data);
        assert_eq!(unpack(&packed).unwrap(), data);
        for len in 0..packed.len() {
            assert!(unpack(&packed[..len]).is_err(), "{len}");
        }
        let changed = |at: usize, byte: u8| {
            let mut packed = packed.clone();
            packed[at] = packed[at].wrapping_add(byte);
            unpack(&packed).unwrap_err()
        };
        assert!(matches!(changed(0x14, 1), DscError::SizeMismatch { .. }));
        assert!(matches!(changed(0x18, 255), DscError::SizeMismatch { .. }));
        assert_eq!(changed(HEADER_SIZE, 1), DscError::BadTable);
        assert_eq!(changed(HEADER_SIZE, 255), DscError::BadTable);
        assert_eq!(unpack(b"plain").unwrap_err(), DscError::NotDsc);
        // Asking for the head forgives a missing end.
        assert_eq!(
            unpack_head(&packed[..DATA_START + 40], 32).unwrap().len(),
            32
        );
        assert_eq!(
            unpack_head(&packed[..DATA_START + 9], 32).unwrap(),
            data[..9]
        );
    }
}
