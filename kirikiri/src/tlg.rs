//! TLG pictures: TLG5 (LZSS), TLG6 (Golomb codes) and TLG0, a wrapper that
//! adds tags to one of them.

use std::sync::OnceLock;

use thiserror::Error;

const TLG0: &[u8; 11] = b"TLG0.0\0sds\x1a";
const TLG5: &[u8; 11] = b"TLG5.0\0raw\x1a";
const TLG6: &[u8; 11] = b"TLG6.0\0raw\x1a";
/// Before the picture in a TLG0: the magic and the picture's size.
const TLG0_HEADER: usize = 15;

const MAX_SIDE: u32 = 32768;
/// Far more than any picture of a game; damaged sizes stop here.
const MAX_PIXELS: u64 = 1 << 27;

const WINDOW: usize = 4096;
const MIN_COPY: usize = 3;
/// Copies of this length have one more byte to add to it.
const LONG_COPY: usize = 18;

/// Rows per block of the pictures written, as in the game's.
const BLOCK_HEIGHT: usize = 4;
/// Side of the blocks of a TLG6.
const TLG6_BLOCK: usize = 8;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum TlgError {
    #[error("not a TLG picture")]
    NotTlg,
    #[error("a picture of {0}x{1} pixels is not supported")]
    BadSize(u32, u32),
    #[error("pictures of {0} colours are not supported")]
    BadColours(u8),
    #[error("the picture is cut short")]
    CutShort,
    #[error("the picture's data is damaged")]
    BadData,
    #[error("unknown entropy coding")]
    UnknownCoding,
}

/// What the header of a picture says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TlgInfo {
    /// 5 or 6.
    pub version: u8,
    pub width: u32,
    pub height: u32,
    /// 1 (grey, TLG6 only), 3 or 4.
    pub colours: u8,
    /// Inside a TLG0, which can have tags after the picture.
    pub is_wrapped: bool,
    /// Where the header of 5 or 6 ends.
    data: usize,
}

impl TlgInfo {
    pub fn parse(file: &[u8]) -> Result<Self, TlgError> {
        let is_wrapped = file.starts_with(TLG0);
        let start = if is_wrapped { TLG0_HEADER } else { 0 };
        let file = file.get(start..).ok_or(TlgError::CutShort)?;
        // TLG6 has three more bytes, always 0, after the colours.
        let (version, sizes) = if file.starts_with(TLG5) {
            (5, 12)
        } else if file.starts_with(TLG6) {
            (6, 15)
        } else {
            return Err(TlgError::NotTlg);
        };
        let mut reader = Reader(file.get(TLG5.len()..).ok_or(TlgError::CutShort)?);
        let colours = reader.u8()?;
        reader.take(sizes - 12)?;
        let (width, height) = (reader.u32()?, reader.u32()?);
        let is_side = |side| (1..=MAX_SIDE).contains(&side);
        if !is_side(width) || !is_side(height) || u64::from(width) * u64::from(height) > MAX_PIXELS
        {
            return Err(TlgError::BadSize(width, height));
        }
        if !(matches!(colours, 3 | 4) || (version == 6 && colours == 1)) {
            return Err(TlgError::BadColours(colours));
        }
        Ok(TlgInfo {
            version,
            width,
            height,
            colours,
            is_wrapped,
            data: start + sizes + 8,
        })
    }
}

/// A decoded picture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    /// 3 (RGB) or 4 (RGBA).
    pub channels: usize,
    pub pixels: Vec<u8>,
}

/// Decodes a picture. The tags of a TLG0 are left out.
pub fn decode(file: &[u8]) -> Result<Picture, TlgError> {
    let info = TlgInfo::parse(file)?;
    let reader = Reader(&file[info.data..]);
    let pixels = match info.version {
        5 => decode_5(&info, reader)?,
        _ => decode_6(&info, reader)?,
    };
    Ok(Picture {
        width: info.width,
        height: info.height,
        channels: if info.colours == 4 { 4 } else { 3 },
        pixels,
    })
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, size: usize) -> Result<&'a [u8], TlgError> {
        let (taken, rest) = self.0.split_at_checked(size).ok_or(TlgError::CutShort)?;
        self.0 = rest;
        Ok(taken)
    }

    fn u8(&mut self) -> Result<u8, TlgError> {
        Ok(self.take(1)?[0])
    }

    fn u32(&mut self) -> Result<u32, TlgError> {
        let bytes = self.take(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    /// Bytes with their size before them.
    fn sized(&mut self) -> Result<&'a [u8], TlgError> {
        let size = self.u32()?;
        self.take(usize::try_from(size).map_err(|_| TlgError::CutShort)?)
    }
}

/// The LZSS of both versions. The window goes on from one piece of data to
/// the next.
struct Lzss {
    window: [u8; WINDOW],
    position: usize,
}

impl Lzss {
    fn push(&mut self, byte: u8, out: &mut Vec<u8>) {
        out.push(byte);
        self.window[self.position] = byte;
        self.position = (self.position + 1) % WINDOW;
    }

    /// Replaces `out` with the decompressed data, of `limit` bytes at most.
    fn decode(&mut self, data: &[u8], limit: usize, out: &mut Vec<u8>) -> Result<(), TlgError> {
        out.clear();
        let mut data = data.iter().copied();
        while let Some(flags) = data.next() {
            for bit in 0..8 {
                let Some(first) = data.next() else {
                    return Ok(());
                };
                if flags >> bit & 1 == 0 {
                    self.push(first, out);
                } else {
                    let second = data.next().ok_or(TlgError::BadData)?;
                    let mut from = usize::from(first) | usize::from(second & 0xf) << 8;
                    let mut len = usize::from(second >> 4) + MIN_COPY;
                    if len == LONG_COPY {
                        len += usize::from(data.next().ok_or(TlgError::BadData)?);
                    }
                    for _ in 0..len {
                        self.push(self.window[from], out);
                        from = (from + 1) % WINDOW;
                    }
                }
                if out.len() > limit {
                    return Err(TlgError::BadData);
                }
            }
        }
        Ok(())
    }
}

fn decode_5(info: &TlgInfo, mut reader: Reader) -> Result<Vec<u8>, TlgError> {
    let (width, height) = (info.width as usize, info.height as usize);
    let channels = usize::from(info.colours);
    // A taller block is as one that takes the whole picture.
    let block_height = (reader.u32()? as usize).min(height);
    if block_height == 0 {
        return Err(TlgError::BadData);
    }
    // The sizes of the blocks, which their planes have too.
    reader.take(height.div_ceil(block_height) * 4)?;

    let row = width * channels;
    let mut lzss = Lzss {
        window: [0; WINDOW],
        position: 0,
    };
    let mut planes = vec![Vec::new(); channels];
    let mut pixels: Vec<u8> = Vec::new();
    for top in (0..height).step_by(block_height) {
        let rows = block_height.min(height - top);
        for plane in &mut planes {
            let is_raw = reader.u8()? != 0;
            let data = reader.sized()?;
            if is_raw {
                plane.clear();
                plane.extend_from_slice(data);
            } else {
                lzss.decode(data, block_height * width, plane)?;
            }
            if plane.len() < rows * width {
                return Err(TlgError::BadData);
            }
        }
        for y in 0..rows {
            let start = pixels.len();
            // Blue and red are stored less green, and each value less those
            // of the pixels to its left and above it.
            let mut left = [0u8; 4];
            for x in y * width..(y + 1) * width {
                let green = planes[1][x];
                left[0] = left[0].wrapping_add(planes[2][x].wrapping_add(green));
                left[1] = left[1].wrapping_add(green);
                left[2] = left[2].wrapping_add(planes[0][x].wrapping_add(green));
                if let Some(alpha) = planes.get(3) {
                    left[3] = left[3].wrapping_add(alpha[x]);
                }
                pixels.extend_from_slice(&left[..channels]);
            }
            if start > 0 {
                let (above, current) = pixels.split_at_mut(start);
                for (value, above) in current.iter_mut().zip(&above[start - row..]) {
                    *value = value.wrapping_add(*above);
                }
            }
        }
    }
    Ok(pixels)
}

/// Bits of the Golomb codes, from the lowest of each byte. Past the end they
/// are 0.
struct Bits<'a> {
    data: &'a [u8],
    position: usize,
}

impl Bits<'_> {
    /// At least the next 25 bits; those of the four bytes at the position.
    fn peek(&self) -> u32 {
        let rest = self.data.get(self.position / 8..).unwrap_or(&[]);
        let mut bytes = [0; 4];
        let len = rest.len().min(4);
        bytes[..len].copy_from_slice(&rest[..len]);
        u32::from_le_bytes(bytes) >> (self.position % 8)
    }

    /// Up to 24 bits.
    fn take(&mut self, count: u32) -> u32 {
        let value = self.peek() & ((1 << count) - 1);
        self.position += count as usize;
        value
    }

    /// The number of zeros before the next one, which is skipped too.
    fn zeros(&mut self) -> Result<u32, TlgError> {
        let mut zeros = 0;
        loop {
            let bits = self.peek();
            if bits != 0 {
                let count = bits.trailing_zeros();
                self.position += count as usize + 1;
                return Ok(zeros + count);
            }
            if self.position / 8 >= self.data.len() {
                return Err(TlgError::BadData);
            }
            let count = 32 - self.position as u32 % 8;
            self.position += count as usize;
            zeros += count;
        }
    }
}

/// How many of the sums from 0 to 1023 take each length of code, for each of
/// the four places in the group.
const GOLOMB_RUNS: [[usize; 9]; 4] = [
    [3, 7, 15, 27, 63, 108, 223, 448, 130],
    [3, 5, 13, 24, 51, 95, 192, 384, 257],
    [2, 5, 12, 21, 39, 86, 155, 320, 384],
    [2, 3, 9, 18, 33, 61, 129, 258, 511],
];
const GOLOMB_SUMS: usize = 1024;

fn golomb_lengths() -> &'static [[u8; GOLOMB_SUMS]; 4] {
    static LENGTHS: OnceLock<[[u8; GOLOMB_SUMS]; 4]> = OnceLock::new();
    LENGTHS.get_or_init(|| {
        let mut lengths = [[0; GOLOMB_SUMS]; 4];
        for (lengths, runs) in lengths.iter_mut().zip(GOLOMB_RUNS) {
            let mut sum = 0;
            for (length, run) in runs.into_iter().enumerate() {
                lengths[sum..sum + run].fill(length as u8);
                sum += run;
            }
        }
        lengths
    })
}

/// Reads one colour of a row of blocks: runs of zeros and of other values,
/// by turns.
fn decode_golomb(data: &[u8], colour: usize, values: &mut [[u8; 4]]) -> Result<(), TlgError> {
    let lengths = golomb_lengths();
    let mut bits = Bits { data, position: 0 };
    let mut is_zero = bits.take(1) == 0;
    let (mut place, mut sum) = (3, 0);
    let mut done = 0;
    while done < values.len() {
        let size = bits.zeros()?;
        if size > 24 {
            return Err(TlgError::BadData);
        }
        let count = (1 << size) + bits.take(size) as usize;
        let run = (values.get_mut(done..done + count)).ok_or(TlgError::BadData)?;
        done += count;
        if is_zero {
            for value in run {
                value[colour] = 0;
            }
        } else {
            for value in run {
                let length = u32::from(lengths[place][sum]);
                let high = if bits.peek() != 0 {
                    bits.zeros()?
                } else {
                    // Too many zeros: their number is in a byte further on.
                    let at = bits.position / 8 + 4;
                    bits.position = (at + 1) * 8;
                    u32::from(*data.get(at).ok_or(TlgError::BadData)?)
                };
                let code = (high << length) + bits.take(length);
                let half = code >> 1;
                // Odd codes are 1, 2, 3… and even ones -1, -2, -3…
                let size = (half + 1) as u8;
                value[colour] = if code & 1 == 0 {
                    size.wrapping_neg()
                } else {
                    size
                };
                sum = (sum + half as usize).min(GOLOMB_SUMS - 1);
                if place == 0 {
                    sum >>= 1;
                    place = 3;
                } else {
                    place -= 1;
                }
            }
        }
        is_zero = !is_zero;
    }
    Ok(())
}

/// Undoes the filter that makes the colours depend on each other.
fn unfilter(filter: u8, [b, g, r, a]: [u8; 4]) -> [u8; 4] {
    let sum = |values: &[u8]| values.iter().fold(0u8, |sum, v| sum.wrapping_add(*v));
    let (b, g, r) = match filter >> 1 {
        0 => (b, g, r),
        1 => (sum(&[b, g]), g, sum(&[r, g])),
        2 => (b, sum(&[g, b]), sum(&[r, b, g])),
        3 => (sum(&[b, r, g]), sum(&[g, r]), r),
        4 => (sum(&[b, r]), sum(&[g, b, r]), sum(&[r, b, r, g])),
        5 => (sum(&[b, r]), sum(&[g, b, r]), r),
        6 => (sum(&[b, g]), g, r),
        7 => (b, sum(&[g, b]), r),
        8 => (b, g, sum(&[r, g])),
        9 => (sum(&[b, g, r, b]), sum(&[g, r, b]), sum(&[r, b])),
        10 => (sum(&[b, r]), sum(&[g, r]), r),
        11 => (b, sum(&[g, b]), sum(&[r, b])),
        12 => (b, sum(&[g, r, b]), sum(&[r, b])),
        13 => (sum(&[b, g]), sum(&[g, r, b, g]), sum(&[r, b, g])),
        14 => (sum(&[b, g, r]), sum(&[g, r]), sum(&[r, b, g, r])),
        _ => (b, sum(&[g, b, b]), sum(&[r, b, b])),
    };
    [b, g, r, a]
}

fn average(left: u8, above: u8) -> u8 {
    (u16::from(left) + u16::from(above)).div_ceil(2) as u8
}

/// The median edge detector of LOCO-I.
fn median(left: u8, above: u8, corner: u8) -> u8 {
    let (low, high) = (left.min(above), left.max(above));
    if corner >= high {
        low
    } else if corner <= low {
        high
    } else {
        left.wrapping_add(above).wrapping_sub(corner)
    }
}

fn decode_6(info: &TlgInfo, mut reader: Reader) -> Result<Vec<u8>, TlgError> {
    let (width, height) = (info.width as usize, info.height as usize);
    // The most bits of a colour in a row of blocks.
    reader.u32()?;

    let mut window = [0; WINDOW];
    for (i, bytes) in window.chunks_exact_mut(8).enumerate() {
        bytes[..4].fill((i / 16) as u8);
        bytes[4..].fill((i % 16) as u8);
    }
    let blocks = width.div_ceil(TLG6_BLOCK);
    let count = blocks * height.div_ceil(TLG6_BLOCK);
    let mut filters = Vec::new();
    let mut lzss = Lzss {
        window,
        position: 0,
    };
    lzss.decode(reader.sized()?, count, &mut filters)?;
    if filters.len() != count {
        return Err(TlgError::BadData);
    }

    let channels = if info.colours == 4 { 4 } else { 3 };
    // What is to the left of a row, and above the first one.
    let outside = [0, 0, 0, if info.colours == 3 { 255 } else { 0 }];
    let mut above = vec![outside; width];
    let mut row = above.clone();
    let mut values = vec![[0; 4]; width * TLG6_BLOCK];
    let mut pixels = Vec::new();
    for (top, filters) in (0..height)
        .step_by(TLG6_BLOCK)
        .zip(filters.chunks_exact(blocks))
    {
        let rows = TLG6_BLOCK.min(height - top);
        let values = &mut values[..rows * width];
        for colour in 0..usize::from(info.colours) {
            let bits = reader.u32()?;
            if bits >> 30 != 0 {
                return Err(TlgError::UnknownCoding);
            }
            decode_golomb(reader.take(bits.div_ceil(8) as usize)?, colour, values)?;
        }
        for y in 0..rows {
            let (mut left, mut corner) = (outside, outside);
            for (block, &filter) in filters.iter().enumerate() {
                let start = block * TLG6_BLOCK;
                let block_width = TLG6_BLOCK.min(width - start);
                // The values of a block are together. Its rows go down in
                // even blocks and up in odd ones; even rows go right and odd
                // ones left.
                let value_row = if block % 2 == 0 { y } else { rows - 1 - y };
                let first = start * rows + value_row * block_width;
                for x in 0..block_width {
                    let value_x = if y % 2 == 0 { x } else { block_width - 1 - x };
                    let value = unfilter(filter, values[first + value_x]);
                    let up = above[start + x];
                    for i in 0..4 {
                        let guess = if filter & 1 == 0 {
                            median(left[i], up[i], corner[i])
                        } else {
                            average(left[i], up[i])
                        };
                        left[i] = guess.wrapping_add(value[i]);
                    }
                    corner = up;
                    row[start + x] = left;
                }
            }
            for [b, g, r, a] in &row {
                let pixel = match info.colours {
                    1 => [*b, *b, *b, 255],
                    _ => [*r, *g, *b, *a],
                };
                pixels.extend_from_slice(&pixel[..channels]);
            }
            std::mem::swap(&mut above, &mut row);
        }
    }
    Ok(pixels)
}

/// Writes a TLG5 with as many colours as `picture` has channels. Its data is
/// not compressed: the packs do it, and better than this format's LZSS.
pub fn encode(picture: &Picture) -> Result<Vec<u8>, TlgError> {
    let Picture {
        width,
        height,
        channels,
        ref pixels,
    } = *picture;
    let is_side = |side| (1..=MAX_SIDE).contains(&side);
    let count = u64::from(width) * u64::from(height);
    if !is_side(width) || !is_side(height) || count > MAX_PIXELS {
        return Err(TlgError::BadSize(width, height));
    }
    if !matches!(channels, 3 | 4) {
        return Err(TlgError::BadColours(channels as u8));
    }
    let row = width as usize * channels;
    if pixels.len() != row * height as usize {
        return Err(TlgError::BadData);
    }

    let (mut sizes, mut blocks) = (Vec::new(), Vec::new());
    let mut above = vec![0; row];
    for block in pixels.chunks(row * BLOCK_HEIGHT) {
        let start = blocks.len();
        let mut planes = vec![Vec::new(); channels];
        for current in block.chunks_exact(row) {
            let mut left = [0; 4];
            for (pixel, above) in current
                .chunks_exact(channels)
                .zip(above.chunks_exact(channels))
            {
                let mut values = [0u8; 4];
                for i in 0..channels {
                    let value = pixel[i].wrapping_sub(above[i]);
                    values[i] = value.wrapping_sub(left[i]);
                    left[i] = value;
                }
                let [red, green, blue, alpha] = values;
                let stored = [
                    blue.wrapping_sub(green),
                    green,
                    red.wrapping_sub(green),
                    alpha,
                ];
                for (plane, value) in planes.iter_mut().zip(stored) {
                    plane.push(value);
                }
            }
            above.copy_from_slice(current);
        }
        for plane in planes {
            blocks.push(1);
            blocks.extend_from_slice(&(plane.len() as u32).to_le_bytes());
            blocks.extend_from_slice(&plane);
        }
        sizes.extend_from_slice(&((blocks.len() - start) as u32).to_le_bytes());
    }
    let mut file = TLG5.to_vec();
    file.push(channels as u8);
    for number in [width, height, BLOCK_HEIGHT as u32] {
        file.extend_from_slice(&number.to_le_bytes());
    }
    file.extend_from_slice(&sizes);
    file.extend_from_slice(&blocks);
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(text: &str) -> Vec<u8> {
        (0..text.len() / 2)
            .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
            .collect()
    }

    /// Made of random values, 7x5 with 4 colours.
    const SMALL_6: &str = "544c47362e30007261771a040000000700000005000000da00000002000000000dc600000063a1e5\
        27000000006ea346be095d1f90a30600000021150032710000003c1357899145260b00000072438f\
        00da000000050000008783380c00d0a500d83e881441111c1e5d4ef90a00001102a1000000150000\
        00f0834d0be2a038fa84e200fe031b3d3e01";
    const SMALL_6_PIXELS: &str = "440002ff230001071200030409ff02590580012d034002170120000a220103828a00ff434d008223\
        2b7f093e187e03369e5f022751400119130102414f0181444e0184333b40483729612737625e132f\
        594e09240c0101212cff3f333d7e62333d5e4535335f37374a5f25335257187c04c7c71118e4841d\
        2db1732835885c30e7768f34986b58367561e159";

    fn wrap(picture: &[u8]) -> Vec<u8> {
        let mut file = TLG0.to_vec();
        file.extend((picture.len() as u32).to_le_bytes());
        file.extend(picture);
        file.extend(b"tags\x04\0\0\0");
        file.extend(b"1:a,");
        file
    }

    #[test]
    fn tlg6_and_its_wrapper() {
        let file = hex(SMALL_6);
        let picture = decode(&file).unwrap();
        assert_eq!((picture.width, picture.height, picture.channels), (7, 5, 4));
        assert_eq!(picture.pixels, hex(SMALL_6_PIXELS));
        let wrapped = wrap(&file);
        assert!(TlgInfo::parse(&wrapped).unwrap().is_wrapped);
        assert_eq!(decode(&wrapped).unwrap(), picture);
        for len in 0..file.len() {
            assert!(decode(&file[..len]).is_err(), "{len}");
        }
    }

    /// Noise, flat colour and a pattern that repeats.
    fn picture(width: u32, height: u32, channels: usize) -> Picture {
        let mut seed = 1u32;
        let count = width as usize * height as usize * channels;
        let pixels = (0..count).map(|i| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            match i * 3 / count {
                0 => (seed >> 16) as u8,
                1 => 200,
                _ => (i % 23 * 11) as u8,
            }
        });
        Picture {
            width,
            height,
            channels,
            pixels: pixels.collect(),
        }
    }

    #[test]
    fn tlg5_there_and_back() {
        for (width, height) in [(1, 1), (3, 2), (5, 9), (300, 41), (2000, 7)] {
            for channels in [3, 4] {
                let picture = picture(width, height, channels);
                let file = encode(&picture).unwrap();
                assert!(decode(&file).unwrap() == picture, "{width}x{height}");
                assert!(decode(&file[..file.len() - 1]).is_err());
            }
        }
    }

    #[test]
    fn tlg5_with_copies() {
        let mut file = TLG5.to_vec();
        file.push(3);
        for number in [20, 1, 4, 0u32] {
            file.extend(number.to_le_bytes());
        }
        // Blue: 5 and a copy of it, 19 times.
        file.extend(b"\0\x05\0\0\0\x02\x05\0\xF0\x01");
        // Green: 20 zeros from the end of the window.
        file.extend(b"\0\x04\0\0\0\x01\xA0\xFF\x02");
        // Red, not compressed.
        file.extend(b"\x01\x14\0\0\0");
        file.extend([1; 20]);
        let pixels: Vec<u8> = (1..=20).flat_map(|x| [x, 0, 5 * x]).collect();
        assert_eq!(decode(&file).unwrap().pixels, pixels);
    }

    #[test]
    fn bad_headers() {
        assert_eq!(decode(b"PNG"), Err(TlgError::NotTlg));
        let good = encode(&picture(2, 2, 3)).unwrap();
        let with = |at: usize, byte: u8| {
            let mut file = good.clone();
            file[at] = byte;
            decode(&file)
        };
        assert_eq!(with(11, 1), Err(TlgError::BadColours(1)));
        assert_eq!(with(12, 0), Err(TlgError::BadSize(0, 2)));
        assert_eq!(with(15, 1), Err(TlgError::BadSize(0x0100_0002, 2)));
        assert_eq!(with(20, 0), Err(TlgError::BadData));
    }
}
