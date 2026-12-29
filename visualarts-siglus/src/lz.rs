//! The engine's LZ: a byte of eight flags, lowest bit first, and an item for
//! each. Flag 1 is a literal unit; flag 0 is a `u16` that copies
//! `(v & 15) + shortest copy` units from `v >> 4` units back.
//!
//! A block has a header before the items: the size of the block, header
//! included, and the size of its data, both `u32`.

use thiserror::Error;

use crate::u32_at;

pub const HEADER_SIZE: usize = 8;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum LzError {
    #[error("the compressed data is cut short")]
    CutShort,
    #[error("the compressed data is damaged")]
    BadData,
    #[error("the data is too large")]
    TooLarge,
}

/// The two variants of the format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Variant {
    /// Bytes per unit.
    unit: usize,
    /// Units of the shortest copy.
    shortest: usize,
}

impl Variant {
    /// Scenes, configuration, tables and most pictures.
    pub const BYTES: Self = Self {
        unit: 1,
        shortest: 2,
    };
    /// Pictures of 24-bit pixels.
    pub const PIXELS: Self = Self {
        unit: 3,
        shortest: 1,
    };

    fn longest(self) -> usize {
        (15 + self.shortest) * self.unit
    }
}

/// The two sizes in the header of a block: of the block and of its data.
pub fn sizes(block: &[u8]) -> Result<(usize, usize), LzError> {
    let size = |at| u32_at(block, at).map(|v| v as usize);
    size(0).zip(size(4)).ok_or(LzError::CutShort)
}

/// Unpacks a whole block. What follows it is ignored.
pub fn unpack(block: &[u8], variant: Variant) -> Result<Vec<u8>, LzError> {
    let (packed, size) = sizes(block)?;
    if packed < HEADER_SIZE {
        return Err(LzError::BadData);
    }
    let items = block.get(HEADER_SIZE..packed).ok_or(LzError::CutShort)?;
    unpack_items(items, size, variant)
}

/// Unpacks the first `size` bytes of the items of a block.
pub fn unpack_items(items: &[u8], size: usize, variant: Variant) -> Result<Vec<u8>, LzError> {
    // No item gives more than the longest copy, so a damaged size stops here
    // and not at the memory's limit.
    if size > items.len().saturating_mul(variant.longest()) {
        return Err(LzError::CutShort);
    }
    let mut out = Vec::with_capacity(size);
    let mut rest = items;
    let mut take = |n: usize| {
        let (head, tail) = rest.split_at_checked(n).ok_or(LzError::CutShort)?;
        rest = tail;
        Ok(head)
    };
    // The 1 above the flags marks when they run out.
    let mut flags = 1u32;
    while out.len() < size {
        if flags == 1 {
            flags = u32::from(take(1)?[0]) | 0x100;
        }
        let left = size - out.len();
        if flags & 1 != 0 {
            out.extend_from_slice(&take(variant.unit)?[..variant.unit.min(left)]);
        } else {
            let item = take(2)?;
            let item = usize::from(u16::from_le_bytes([item[0], item[1]]));
            let count = ((item & 15) + variant.shortest) * variant.unit;
            let back = (item >> 4) * variant.unit;
            if back == 0 || back > out.len() {
                return Err(LzError::BadData);
            }
            let start = out.len() - back;
            for i in start..start + count.min(left) {
                out.push(out[i]);
            }
        }
        flags >>= 1;
    }
    Ok(out)
}

/// Writes data as a block of literals only: not smaller, but quick, and the
/// engine reads it like any other.
pub fn store(data: &[u8]) -> Result<Vec<u8>, LzError> {
    let packed = HEADER_SIZE + data.len() + data.len().div_ceil(8);
    let size = |n: usize| u32::try_from(n).map_err(|_| LzError::TooLarge);
    let mut out = Vec::with_capacity(packed);
    out.extend_from_slice(&size(packed)?.to_le_bytes());
    out.extend_from_slice(&size(data.len())?.to_le_bytes());
    for units in data.chunks(8) {
        out.push(0xFF >> (8 - units.len()));
        out.extend_from_slice(units);
    }
    Ok(out)
}

/// The places a copy can come from, by the first units they hold.
struct Places<'a> {
    data: &'a [u8],
    unit: usize,
    /// The last place with each hash, and the one before each place; both
    /// one more than the place, or 0.
    last: Vec<u32>,
    before: Vec<u32>,
}

impl Places<'_> {
    const HASH_BITS: u32 = 16;
    /// Units that a copy can go back.
    const WINDOW: usize = 4095;
    /// Places tried for each copy.
    const TRIES: usize = 48;

    /// Of what the shortest useful copy has: three bytes in both variants.
    fn hash(&self, place: usize) -> Option<usize> {
        let start = place * self.unit;
        let bytes = self.data.get(start..start + 3)?;
        let value = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], 0]);
        Some((value.wrapping_mul(0x9E37_79B1) >> (32 - Self::HASH_BITS)) as usize)
    }

    fn add(&mut self, place: usize) {
        if let Some(hash) = self.hash(place) {
            self.before[place] = std::mem::replace(&mut self.last[hash], place as u32 + 1);
        }
    }

    /// The longest copy for a place: units back and units.
    fn find(&self, place: usize, longest: usize) -> (usize, usize) {
        let mut best = (0, 0);
        let Some(hash) = self.hash(place) else {
            return best;
        };
        let here = &self.data[place * self.unit..];
        let mut next = self.last[hash] as usize;
        for _ in 0..Self::TRIES {
            let Some(from) = next.checked_sub(1).filter(|p| place - p <= Self::WINDOW) else {
                break;
            };
            let there = &self.data[from * self.unit..];
            let bytes = here.iter().zip(there).take(longest * self.unit);
            let count = bytes.take_while(|(a, b)| a == b).count() / self.unit;
            if count > best.1 {
                best = (place - from, count);
                if count == longest {
                    break;
                }
            }
            next = self.before[from] as usize;
        }
        best
    }
}

/// Compresses data, which must be whole units, as a block.
pub fn pack(data: &[u8], variant: Variant) -> Result<Vec<u8>, LzError> {
    let unit = variant.unit;
    if data.len() % unit != 0 {
        return Err(LzError::BadData);
    }
    let size = u32::try_from(data.len()).map_err(|_| LzError::TooLarge)?;
    let count = data.len() / unit;
    let mut places = Places {
        data,
        unit,
        last: vec![0; 1 << Places::HASH_BITS],
        before: vec![0; count],
    };
    let mut out = vec![0; HEADER_SIZE];
    let (mut place, mut items, mut flags_at) = (0, 0, 0);
    while place < count {
        if items % 8 == 0 {
            flags_at = out.len();
            out.push(0);
        }
        let (back, length) = places.find(place, 15 + variant.shortest);
        let taken = if length >= variant.shortest {
            let item = (back << 4 | (length - variant.shortest)) as u16;
            out.extend_from_slice(&item.to_le_bytes());
            length
        } else {
            out[flags_at] |= 1 << (items % 8);
            out.extend_from_slice(&data[place * unit..(place + 1) * unit]);
            1
        };
        for place in place..place + taken {
            places.add(place);
        }
        place += taken;
        items += 1;
    }
    let packed = u32::try_from(out.len()).map_err(|_| LzError::TooLarge)?;
    out[..4].copy_from_slice(&packed.to_le_bytes());
    out[4..8].copy_from_slice(&size.to_le_bytes());
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_data_comes_back_smaller() {
        // Runs, repeats closer and farther than a copy reaches, and noise.
        let mut data = vec![7u8; 3000];
        let mut state = 1u32;
        data.extend((0..18000).map(|_| {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (state >> 24) as u8
        }));
        data.extend_from_within(2000..6000);
        data.extend_from_within(22000..25000);
        data.extend_from_within(22000..25000);
        for variant in [Variant::BYTES, Variant::PIXELS] {
            for size in [0, 3, 6, 300, data.len() / 3 * 3] {
                let block = pack(&data[..size], variant).unwrap();
                assert_eq!(unpack(&block, variant).unwrap(), data[..size]);
            }
            let block = pack(&data[..data.len() / 3 * 3], variant).unwrap();
            assert!(block.len() < data.len() * 9 / 10);
        }
        assert_eq!(pack(&[1; 4], Variant::PIXELS), Err(LzError::BadData));
    }

    fn block(size: u32, items: &[u8]) -> Vec<u8> {
        let mut out = (items.len() as u32 + 8).to_le_bytes().to_vec();
        out.extend(size.to_le_bytes());
        out.extend(items);
        out
    }

    #[test]
    fn copies_may_overlap_what_they_write() {
        // "ab", then 6 units from 2 back, then "c".
        let data = block(9, &[0b1011, b'a', b'b', 0x24, 0x00, b'c']);
        assert_eq!(unpack(&data, Variant::BYTES).unwrap(), b"abababab\x63");
    }

    #[test]
    fn a_copy_stops_at_the_size() {
        let data = block(3, &[0b01, b'a', 0x1F, 0x00]);
        assert_eq!(unpack(&data, Variant::BYTES).unwrap(), b"aaa");
    }

    #[test]
    fn stored_data_comes_back() {
        for n in [0, 1, 7, 8, 9, 300] {
            let data: Vec<u8> = (0..n).map(|i| i as u8).collect();
            let block = store(&data).unwrap();
            assert_eq!(sizes(&block), Ok((block.len(), data.len())));
            assert_eq!(unpack(&block, Variant::BYTES).unwrap(), data);
        }
    }

    #[test]
    fn damaged_blocks_are_errors() {
        let unpack = |data: &[u8]| unpack(data, Variant::BYTES);
        assert_eq!(unpack(&[0; 7]), Err(LzError::CutShort));
        assert_eq!(unpack(&[0; 8]), Err(LzError::BadData));
        // A copy from before the start, and from nowhere.
        assert_eq!(
            unpack(&block(4, &[0b01, b'a', 0x21, 0])),
            Err(LzError::BadData)
        );
        assert_eq!(
            unpack(&block(4, &[0b01, b'a', 0x01, 0])),
            Err(LzError::BadData)
        );
        assert_eq!(unpack(&block(3, &[0xFF, 1, 2])), Err(LzError::CutShort));
        assert_eq!(unpack(&block(u32::MAX, &[0xFF])), Err(LzError::CutShort));
        let mut short = store(b"abc").unwrap();
        short.pop();
        assert_eq!(unpack(&short), Err(LzError::CutShort));
    }
}
