//! `CompressedBG___` pictures. Version 1 is Huffman and zero runs over the
//! difference with the neighbours; version 2 is close to JPEG: an 8x8 DCT of
//! YCbCr with its alpha channel apart.

use std::f32::consts::SQRT_2;

use crate::keys::KeyGen;
use crate::picture::{MAX_PIXELS, Picture, PictureError, PictureInfo};

pub(crate) const MAGIC: &[u8; 15] = b"CompressedBG___";
/// Magic, size, bits per pixel, and what the hidden table needs.
const HEADER_SIZE: usize = 0x30;
/// Weights of the codes of version 2: sizes of DC steps, then runs and
/// sizes of the other coefficients.
const DC_SYMBOLS: usize = 0x10;
const AC_SYMBOLS: usize = 0xB0;

use PictureError::{BadCode, Truncated};

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    let bytes = data.get(at..at + 2)?;
    Some(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    let bytes = data.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

/// Size and depth, from the first 0x18 bytes.
pub(crate) fn info(data: &[u8]) -> Option<PictureInfo> {
    if !data.starts_with(MAGIC) {
        return None;
    }
    Some(PictureInfo {
        width: u16_at(data, 0x10)?.into(),
        height: u16_at(data, 0x12)?.into(),
        bits: u32_at(data, 0x14)?,
    })
}

pub(crate) fn decode(data: &[u8]) -> Result<Picture, PictureError> {
    let info = info(data).ok_or(PictureError::NotPicture)?;
    let header = data.get(..HEADER_SIZE).ok_or(Truncated)?;
    let word = |at| u32_at(header, at).expect("inside the header");
    if !matches!(info.bits, 8 | 24 | 32) {
        return Err(PictureError::BadDepth(info.bits));
    }
    if u64::from(info.width) * u64::from(info.height) > MAX_PIXELS {
        return Err(PictureError::TooLarge);
    }
    let (table, rest) = data[HEADER_SIZE..]
        .split_at_checked(word(0x28) as usize)
        .ok_or(Truncated)?;
    let table = reveal(table, word(0x24), header[0x2C], header[0x2D])?;
    let version = u16_at(header, 0x2E).expect("inside the header");
    if version < 2 {
        decode_v1(&table, rest, word(0x20) as usize, info)
    } else {
        decode_v2(&table, rest, info)
    }
}

/// The table without the generator's bytes, checked with its sum and xor.
fn reveal(hidden: &[u8], key: u32, sum: u8, xor: u8) -> Result<Vec<u8>, PictureError> {
    let mut keys = KeyGen::new(key, 0);
    let table: Vec<u8> = hidden.iter().map(|b| b.wrapping_sub(keys.next())).collect();
    let checks = table
        .iter()
        .fold((0u8, 0u8), |(s, x), b| (s.wrapping_add(*b), x ^ b));
    if checks == (sum, xor) {
        Ok(table)
    } else {
        Err(PictureError::Checksum)
    }
}

/// Seven bits per byte, lowest first; the high bit tells that more follow.
fn number(data: &[u8], at: &mut usize) -> Result<u32, PictureError> {
    let mut value = 0u64;
    for shift in (0..35).step_by(7) {
        let byte = *data.get(*at).ok_or(Truncated)?;
        *at += 1;
        value |= u64::from(byte & 0x7F) << shift;
        if byte & 0x80 == 0 {
            return u32::try_from(value).map_err(|_| BadCode);
        }
    }
    Err(BadCode)
}

fn numbers(data: &[u8], at: &mut usize, count: usize) -> Result<Vec<u32>, PictureError> {
    (0..count).map(|_| number(data, at)).collect()
}

/// Bits from the highest of each byte.
struct Bits<'a> {
    data: &'a [u8],
    at: usize,
    byte: u8,
    left: u32,
}

impl<'a> Bits<'a> {
    fn new(data: &'a [u8]) -> Self {
        Bits {
            data,
            at: 0,
            byte: 0,
            left: 0,
        }
    }

    fn bit(&mut self) -> Result<usize, PictureError> {
        if self.left == 0 {
            self.byte = *self.data.get(self.at).ok_or(Truncated)?;
            self.at += 1;
            self.left = 8;
        }
        self.left -= 1;
        Ok(usize::from(self.byte >> self.left & 1))
    }

    /// A number of `size` bits, up to 15. Those that start with 0 are
    /// negative, as in JPEG.
    fn signed(&mut self, size: usize) -> Result<i32, PictureError> {
        let mut value = 0;
        for _ in 0..size {
            value = value << 1 | self.bit()? as i32;
        }
        if size > 0 && value >> (size - 1) == 0 {
            value += 1 - (1 << size);
        }
        Ok(value)
    }

    fn align(&mut self) {
        self.left = 0;
    }
}

/// No branch: a tree with a single symbol has only one.
const NOTHING: u16 = u16::MAX;

struct Tree {
    symbols: usize,
    /// The two branches of each inner node, the root last. Numbers under
    /// `symbols` are leaves.
    branches: Vec<[u16; 2]>,
}

impl Tree {
    /// Joins the two lightest nodes, the first ones among equals, until one
    /// is left. Version 2 has a quirk when it looks for the second: if
    /// node 0 is still free, it never looks at node 1.
    fn new(weights: &[u32], quirk: bool) -> Tree {
        let total: u64 = weights.iter().map(|&w| u64::from(w)).sum();
        let mut nodes: Vec<Option<u64>> = weights
            .iter()
            .map(|&w| (w > 0).then_some(u64::from(w)))
            .collect();
        let mut branches = Vec::new();
        loop {
            let mut weight = 0;
            let mut pair = [NOTHING; 2];
            for (side, branch) in pair.iter_mut().enumerate() {
                let skipped = (quirk && side == 1 && nodes[0].is_some()).then_some(1);
                let lightest = (nodes.iter().enumerate())
                    .filter(|(i, _)| Some(*i) != skipped)
                    .filter_map(|(i, node)| node.map(|weight| (weight, i)))
                    .min();
                if let Some((light, i)) = lightest {
                    nodes[i] = None;
                    weight += light;
                    *branch = i as u16;
                }
            }
            branches.push(pair);
            nodes.push(Some(weight));
            if weight >= total {
                return Tree {
                    symbols: weights.len(),
                    branches,
                };
            }
        }
    }

    fn symbol(&self, bits: &mut Bits) -> Result<usize, PictureError> {
        let mut node = self.symbols + self.branches.len() - 1;
        while node >= self.symbols {
            let next = self.branches[node - self.symbols][bits.bit()?];
            if next == NOTHING {
                return Err(BadCode);
            }
            node = usize::from(next);
        }
        Ok(node)
    }
}

fn decode_v1(
    table: &[u8],
    data: &[u8],
    unpacked_size: usize,
    info: PictureInfo,
) -> Result<Picture, PictureError> {
    let tree = Tree::new(&numbers(table, &mut 0, 256)?, false);
    // Every symbol takes a bit at least.
    if unpacked_size / 8 > data.len() {
        return Err(Truncated);
    }
    let mut bits = Bits::new(data);
    let runs = (0..unpacked_size)
        .map(|_| tree.symbol(&mut bits).map(|s| s as u8))
        .collect::<Result<Vec<u8>, _>>()?;

    let channels = info.bits as usize / 8;
    let (width, height) = (info.width as usize, info.height as usize);
    let mut pixels = vec![0u8; width * height * channels];
    let (mut from, mut to) = (0, 0);
    let mut zeros = false;
    while to < pixels.len() && from < runs.len() {
        let count = number(&runs, &mut from)? as usize;
        let target = pixels.get_mut(to..to + count).ok_or(BadCode)?;
        if !zeros {
            target.copy_from_slice(runs.get(from..from + count).ok_or(Truncated)?);
            from += count;
        }
        to += count;
        zeros = !zeros;
    }
    add_neighbours(&mut pixels, width * channels, channels);
    if channels >= 3 {
        pixels.chunks_exact_mut(channels).for_each(|p| p.swap(0, 2));
    }
    Ok(Picture {
        width: info.width,
        height: info.height,
        channels,
        pixels,
    })
}

/// Each byte is stored as its difference with the mean of the pixels at its
/// left and above it.
fn add_neighbours(pixels: &mut [u8], stride: usize, channels: usize) {
    for i in 0..pixels.len() {
        let left = i % stride >= channels;
        let up = i >= stride;
        let near = match (left, up) {
            (true, true) => {
                ((u16::from(pixels[i - channels]) + u16::from(pixels[i - stride])) / 2) as u8
            }
            (true, false) => pixels[i - channels],
            (false, true) => pixels[i - stride],
            (false, false) => 0,
        };
        pixels[i] = pixels[i].wrapping_add(near);
    }
}

/// Where each coefficient of a block goes, in the order they are stored.
const ZIGZAG: [u8; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// The scale of each coefficient that the fast inverse DCT (AAN) wants: the
/// product of those of its row and column.
#[allow(clippy::excessive_precision)]
#[rustfmt::skip]
const SCALE: [f32; 64] = [
    1.00000000, 1.38703990, 1.30656302, 1.17587554, 1.00000000, 0.78569496, 0.54119611, 0.27589938,
    1.38703990, 1.92387950, 1.81225491, 1.63098633, 1.38703990, 1.08979023, 0.75066054, 0.38268343,
    1.30656302, 1.81225491, 1.70710683, 1.53635550, 1.30656302, 1.02655995, 0.70710677, 0.36047992,
    1.17587554, 1.63098633, 1.53635550, 1.38268340, 1.17587554, 0.92387950, 0.63637930, 0.32442334,
    1.00000000, 1.38703990, 1.30656302, 1.17587554, 1.00000000, 0.78569496, 0.54119611, 0.27589938,
    0.78569496, 1.08979023, 1.02655995, 0.92387950, 0.78569496, 0.61731654, 0.42521504, 0.21677275,
    0.54119611, 0.75066054, 0.70710677, 0.63637930, 0.54119611, 0.42521504, 0.29289323, 0.14931567,
    0.27589938, 0.38268343, 0.36047992, 0.32442334, 0.27589938, 0.21677275, 0.14931567, 0.07612047,
];

type Block = [i16; 64];

fn decode_v2(table: &[u8], data: &[u8], info: PictureInfo) -> Result<Picture, PictureError> {
    let table = table.get(..128).ok_or(Truncated)?;
    let scales = [&table[..64], &table[64..]]
        .map(|t| std::array::from_fn::<f32, 64, _>(|i| f32::from(t[i]) * SCALE[i]));
    let mut at = 0;
    let dc = Tree::new(&numbers(data, &mut at, DC_SYMBOLS)?, true);
    let ac = Tree::new(&numbers(data, &mut at, AC_SYMBOLS)?, true);

    let (width, height) = (info.width as usize, info.height as usize);
    let (across, down) = (width.div_ceil(8), height.div_ceil(8));
    // One per row of blocks and, with 32 bits, that of the alpha channel.
    let has_alpha = info.bits == 32;
    let mut offsets = (0..down + usize::from(has_alpha))
        .map(|i| u32_at(data, at + i * 4).map(|o| o as usize))
        .collect::<Option<Vec<_>>>()
        .ok_or(Truncated)?;
    let alpha = if has_alpha {
        let stored = data.get(offsets[down]..).ok_or(Truncated)?;
        match u32_at(stored, 0) {
            Some(1) => Some(decode_alpha(&stored[4..], across * 8, down * 8)?),
            _ => None,
        }
    } else {
        offsets.push(data.len());
        None
    };

    let planes = if info.bits == 8 { 1 } else { 3 };
    let channels = planes + usize::from(alpha.is_some());
    let mut pixels = vec![0u8; width * height * channels];
    let mut blocks = vec![[0i16; 64]; across * planes];
    let rows = pixels.chunks_mut((width * channels * 8).max(1));
    for (y, (row, range)) in rows.zip(offsets.windows(2)).enumerate() {
        let stored = data.get(range[0]..range[1]).ok_or(Truncated)?;
        // A bit per block, not looked at.
        let stored = stored.get(across.div_ceil(8)..).ok_or(Truncated)?;
        read_blocks(stored, &dc, &ac, &mut blocks)?;
        for x in 0..across {
            let part = |plane: usize, scale: usize| {
                inverse_dct(&blocks[plane * across + x], &scales[scale])
            };
            let luma = part(0, 0);
            let colour = (planes == 3).then(|| [part(1, 1), part(2, 1)]);
            for (line, target) in row.chunks_exact_mut(width * channels).enumerate() {
                let target = target[x * 8 * channels..].chunks_exact_mut(channels);
                for (column, pixel) in target.take(8).enumerate() {
                    let i = line * 8 + column;
                    match &colour {
                        Some([cb, cr]) => {
                            pixel[..3].copy_from_slice(&rgb(luma[i], cb[i], cr[i]));
                        }
                        None => pixel[0] = luma[i],
                    }
                    if let Some(alpha) = &alpha {
                        pixel[3] = alpha[(y * 8 + line) * across * 8 + x * 8 + column];
                    }
                }
            }
        }
    }
    Ok(Picture {
        width: info.width,
        height: info.height,
        channels,
        pixels,
    })
}

/// The coefficients of a row of blocks: the first of every block, as steps,
/// and then the others of each one. All of a plane come before the next's.
fn read_blocks(
    data: &[u8],
    dc: &Tree,
    ac: &Tree,
    blocks: &mut [Block],
) -> Result<(), PictureError> {
    let mut at = 0;
    let count = number(data, &mut at)? as usize;
    if count != blocks.len() * 64 {
        return Err(BadCode);
    }
    blocks.fill([0; 64]);
    let mut bits = Bits::new(&data[at..]);
    let mut value = 0i32;
    for block in &mut *blocks {
        let size = dc.symbol(&mut bits)?;
        value = value.wrapping_add(bits.signed(size)?);
        block[0] = value as i16;
    }
    bits.align();
    for block in blocks {
        let mut i = 1;
        while i < 64 {
            let code = ac.symbol(&mut bits)?;
            match code {
                0 => break,
                0xF => i += 0x10,
                _ => {
                    i += code & 0xF;
                    if i >= 64 {
                        break;
                    }
                    block[usize::from(ZIGZAG[i])] = bits.signed(code >> 4)? as i16;
                    i += 1;
                }
            }
        }
    }
    Ok(())
}

/// The order of the operations matters: it decides how they are rounded.
fn inverse_dct(block: &Block, scales: &[f32; 64]) -> [u8; 64] {
    if block[1..].iter().all(|&c| c == 0) {
        // What the steps below give, as most blocks of a sprite are empty.
        return [level(f32::from(block[0]) * scales[0]); 64];
    }
    let mut c: [f32; 64] = std::array::from_fn(|i| f32::from(block[i]) * scales[i]);
    for i in 0..8 {
        let v = inverse_dct_line(std::array::from_fn(|k| c[k * 8 + i]));
        for (k, v) in v.into_iter().enumerate() {
            c[k * 8 + i] = v;
        }
    }
    let mut out = [0; 64];
    for (line, out) in c.chunks_exact(8).zip(out.chunks_exact_mut(8)) {
        let line = inverse_dct_line(std::array::from_fn(|k| line[k]));
        for (out, v) in out.iter_mut().zip(line) {
            *out = level(v);
        }
    }
    out
}

/// Far too bright turns black.
fn level(v: f32) -> u8 {
    match 0x80 + (v as i32 >> 3) {
        n @ 0..=0xFF => n as u8,
        0x100..0x180 => 0xFF,
        _ => 0,
    }
}

fn inverse_dct_line(v: [f32; 8]) -> [f32; 8] {
    let (a, b) = (v[0] + v[4], v[0] - v[4]);
    let c = v[2] + v[6];
    let d = (v[2] - v[6]) * SQRT_2 - c;
    let even = [a + c, b + d, b - d, a - c];

    let (e, f) = (v[1] + v[7], v[1] - v[7]);
    let (g, h) = (v[5] + v[3], v[5] - v[3]);
    let turn = (h + f) * 1.847_759;
    let first = e + g;
    let second = turn - h * 2.613_126 - first;
    let third = (e - g) * SQRT_2 - second;
    let fourth = turn - f * 1.082_392_2 - third;
    [
        even[0] + first,
        even[1] + second,
        even[2] + third,
        even[3] + fourth,
        even[3] - fourth,
        even[2] - third,
        even[1] - second,
        even[0] - first,
    ]
}

fn rgb(y: u8, cb: u8, cr: u8) -> [u8; 3] {
    let [y, cb, cr] = [y, cb, cr].map(f32::from);
    // `as` keeps them between 0 and 255.
    [
        (y + 1.402 * cr - 178.956) as u8,
        (y - 0.34414 * cb - 0.71414 * cr + 135.95984) as u8,
        (y + 1.772 * cb - 226.316) as u8,
    ]
}

/// Bytes and copies of earlier pixels, close in the picture. A control byte
/// goes before every eight, lowest bit first.
fn decode_alpha(data: &[u8], width: usize, height: usize) -> Result<Vec<u8>, PictureError> {
    let size = width * height;
    let mut out: Vec<u8> = Vec::new();
    let mut bytes = data.iter().copied();
    let mut next = || bytes.next().ok_or(Truncated);
    let mut control = 1u32;
    while out.len() < size {
        if control == 1 {
            control = u32::from(next()?) | 0x100;
        }
        let copy = control & 1 == 1;
        control >>= 1;
        if !copy {
            out.push(next()?);
            continue;
        }
        let code = i32::from(u16::from_le_bytes([next()?, next()?]));
        // Signed: 6 bits across; 3 up, always negative but for 0.
        let across = (code & 0x3F ^ 0x20) - 0x20;
        let up = (8 - (code >> 6 & 7)) & 7;
        let back = i64::from(up) * width as i64 - i64::from(across);
        let start = usize::try_from(back)
            .ok()
            .filter(|&back| back > 0)
            .and_then(|back| out.len().checked_sub(back))
            .ok_or(BadCode)?;
        let count = ((code >> 9) as usize + 3).min(size - out.len());
        for i in start..start + count {
            out.push(out[i]);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct BitWriter {
        out: Vec<u8>,
        used: usize,
    }

    impl BitWriter {
        fn bits(&mut self, value: u32, size: usize) {
            for i in (0..size).rev() {
                if self.used % 8 == 0 {
                    self.out.push(0);
                }
                *self.out.last_mut().unwrap() |= ((value >> i & 1) as u8) << (7 - self.used % 8);
                self.used += 1;
            }
        }

        /// The branches from the root to a leaf.
        fn symbol(&mut self, tree: &Tree, symbol: usize) {
            let mut path = Vec::new();
            let mut node = symbol as u16;
            while let Some((i, branch)) = (tree.branches.iter().enumerate())
                .find_map(|(i, pair)| Some((i, pair.iter().position(|&n| n == node)?)))
            {
                path.push(branch as u32);
                node = (tree.symbols + i) as u16;
            }
            path.into_iter().rev().for_each(|bit| self.bits(bit, 1));
        }

        fn align(&mut self) {
            self.used = self.used.next_multiple_of(8);
        }
    }

    fn picture(
        size: (u16, u16),
        bits: u32,
        version: u16,
        unpacked_size: u32,
        table: &[u8],
        data: &[u8],
    ) -> Vec<u8> {
        let key = 0x1234_5678u32;
        let mut out = MAGIC.to_vec();
        out.push(0);
        out.extend(size.0.to_le_bytes());
        out.extend(size.1.to_le_bytes());
        out.extend(bits.to_le_bytes());
        out.resize(0x20, 0);
        out.extend(unpacked_size.to_le_bytes());
        out.extend(key.to_le_bytes());
        out.extend((table.len() as u32).to_le_bytes());
        out.push(table.iter().fold(0, |sum, b| sum.wrapping_add(*b)));
        out.push(table.iter().fold(0, |xor, b| xor ^ b));
        out.extend(version.to_le_bytes());
        let mut keys = KeyGen::new(key, 0);
        out.extend(table.iter().map(|b| b.wrapping_add(keys.next())));
        out.extend(data);
        out
    }

    fn first_version(runs: &[u8]) -> Vec<u8> {
        let tree = Tree::new(&[1; 256], false);
        let mut data = BitWriter::default();
        runs.iter()
            .for_each(|&b| data.symbol(&tree, usize::from(b)));
        picture((2, 2), 24, 1, runs.len() as u32, &[1; 256], &data.out)
    }

    #[test]
    fn version_1() {
        // Three bytes, six zeros, three bytes: in BGR.
        let file = first_version(&[3, 10, 20, 30, 6, 3, 1, 2, 255]);
        let decoded = Picture::decode(&file).unwrap();
        assert_eq!((decoded.width, decoded.height, decoded.channels), (2, 2, 3));
        assert_eq!(
            decoded.pixels,
            [30, 20, 10, 30, 20, 10, 30, 20, 10, 29, 22, 11]
        );
        // The rest is zeros.
        assert!(Picture::decode(&first_version(&[3, 1, 2, 3])).is_ok());
        let decode = |runs: &[u8]| Picture::decode(&first_version(runs));
        assert_eq!(decode(&[4, 1, 2, 3]), Err(Truncated));
        assert_eq!(decode(&[0, 13, 1]), Err(BadCode));

        let mut wrong = file.clone();
        wrong[HEADER_SIZE] ^= 1;
        assert_eq!(Picture::decode(&wrong), Err(PictureError::Checksum));
        for end in [0x17, 0x2F, 0x80, file.len() - 1] {
            assert!(Picture::decode(&file[..end]).is_err(), "{end:#x}");
        }
    }

    /// A row of blocks with the first coefficient of each one, and then one
    /// more in the last block, in the last bits of the row.
    fn block_row(steps: &[i32], last: Option<i32>) -> Vec<u8> {
        let dc = Tree::new(&[1; DC_SYMBOLS], true);
        let ac = Tree::new(&[1; AC_SYMBOLS], true);
        let mut out = BitWriter::default();
        let signed = |value: i32| if value < 0 { value + 63 } else { value } as u32;
        for &step in steps {
            assert!((32..64).contains(&step.abs()));
            out.symbol(&dc, 6);
            out.bits(signed(step), 6);
        }
        out.align();
        for i in 0..steps.len() {
            match last {
                Some(value) if i + 1 == steps.len() => {
                    // After 62 zeros: 3 x 16 + 14.
                    (0..3).for_each(|_| out.symbol(&ac, 0xF));
                    out.symbol(&ac, 0x6E);
                    out.bits(signed(value), 6);
                }
                _ => out.symbol(&ac, 0),
            }
        }
        let count = steps.len() * 64;
        let mut row = vec![0xFF; steps.len().min(1)];
        row.extend([count as u8 | 0x80, (count >> 7) as u8]);
        row.extend(out.out);
        row
    }

    fn second_version(size: (u16, u16), bits: u32, parts: &[Vec<u8>]) -> Vec<u8> {
        let mut data = vec![1; DC_SYMBOLS + AC_SYMBOLS];
        let mut offset = data.len() + parts.len() * 4;
        for part in parts {
            data.extend((offset as u32).to_le_bytes());
            offset += part.len();
        }
        data.extend(parts.concat());
        // The first coefficient is the block's level over 128.
        picture(size, bits, 2, 0, &[8; 128], &data)
    }

    #[test]
    fn version_2_in_grey() {
        let rows = [block_row(&[40, -50], None), block_row(&[-33, 63], Some(32))];
        let picture = Picture::decode(&second_version((9, 10), 8, &rows)).unwrap();
        assert_eq!(picture.channels, 1);
        let line = |y: usize| &picture.pixels[y * 9..(y + 1) * 9];
        assert_eq!(line(0), [168, 168, 168, 168, 168, 168, 168, 168, 118]);
        assert_eq!(line(7), line(0));
        assert_eq!(line(8)[..8], [95; 8]);
        // The last coefficient is in the last byte of the row.
        assert_ne!(line(8)[8], 158);
        assert_ne!(line(8)[8], line(9)[8]);
    }

    #[test]
    fn version_2_with_alpha() {
        let row = block_row(&[40, -40, 40], None);
        // Eight bytes, a copy of the line above and nothing else.
        let mut alpha = vec![1, 0, 0, 0, 0];
        alpha.extend(1..=8);
        alpha.push(0b11);
        alpha.extend(((50 - 3) << 9 | 7u16 << 6).to_le_bytes());
        alpha.extend((3 << 9 | 0x3F_u16).to_le_bytes());
        let file = second_version((8, 8), 32, &[row.clone(), alpha.clone()]);
        let picture = Picture::decode(&file).unwrap();
        assert_eq!(picture.channels, 4);
        let line = |y: usize| &picture.pixels[y * 32..(y + 1) * 32];
        let pixels = |alphas: [u8; 8]| alphas.map(|a| [224, 139, 168, a]).concat();
        assert_eq!(line(0), pixels([1, 2, 3, 4, 5, 6, 7, 8]));
        assert_eq!(line(6), line(0));
        assert_eq!(line(7), pixels([1, 2, 2, 2, 2, 2, 2, 2]));

        // Without the mark the picture is opaque.
        alpha[0] = 0;
        let opaque = second_version((8, 8), 32, &[row, alpha]);
        assert_eq!(Picture::decode(&opaque).unwrap().channels, 3);
    }

    #[test]
    fn damaged_version_2() {
        let row = block_row(&[40, -50], None);
        let good = second_version((9, 8), 8, &[row]);
        assert!(Picture::decode(&good).is_ok());
        assert_eq!(
            Picture::decode(&good[..good.len() - 1]),
            Err(PictureError::Truncated)
        );
        // Wider than its rows.
        let mut wide = good.clone();
        wide[0x10] = 17;
        assert_eq!(Picture::decode(&wide), Err(BadCode));
        let mut huge = good;
        huge[0x10..0x14].fill(0xFF);
        assert_eq!(Picture::decode(&huge), Err(PictureError::TooLarge));
        huge[0x14] = 16;
        assert_eq!(Picture::decode(&huge), Err(PictureError::BadDepth(16)));
    }
}
