//! WIPF pictures (`WIP`, `MSK` and `MOS` members): one or more frames of
//! 8-bit palette indices or 24-bit planar colour, each compressed with
//! LZSS.

use std::collections::HashMap;

use thiserror::Error;

pub const MAGIC: &[u8; 4] = b"WIPF";
/// Bytes of the file header: magic, frame count, bits per pixel.
pub const HEADER_SIZE: usize = 8;
/// Bytes of a frame record: width, height, x, y, an unknown word, packed size.
pub const FRAME_SIZE: usize = 24;
/// Bytes of an 8-bit frame's palette: 256 BGRA colours.
pub const PALETTE_SIZE: usize = 1024;

/// Size of the LZSS window.
const WINDOW: usize = 0x1000;
/// Shortest and longest LZSS match.
const MIN_MATCH: usize = 2;
const MAX_MATCH: usize = 17;
/// Earlier positions the encoder tries for each pair of bytes.
const CHAIN: usize = 16;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum WipfError {
    #[error("not a WIPF picture")]
    NotWipf,
    #[error("unsupported bit depth: {0} bits")]
    Depth(u16),
    #[error("picture cut short: frame {0} lies past the end")]
    Truncated(usize),
    #[error("frame {frame}: compressed data gives {got} of {want} bytes")]
    Incomplete {
        frame: usize,
        got: usize,
        want: usize,
    },
    #[error("frame {frame} is {width}x{height}, too large")]
    TooLarge {
        frame: usize,
        width: u32,
        height: u32,
    },
    #[error("frame {0} has the wrong data size or depth")]
    BadFrame(usize),
    #[error("a picture holds 1 to 65 535 frames")]
    FrameCount,
}

/// One frame: where it goes, and its pixels unpacked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    /// Where the frame is drawn over the first one (button states…).
    pub x: u32,
    pub y: u32,
    /// The fifth word of the frame record; 0 in every shipped picture.
    pub unknown: u32,
    /// 256 BGRA colours (8-bit pictures only).
    pub palette: Option<Vec<u8>>,
    /// 8 bits: one palette index per pixel. 24 bits: the whole blue
    /// plane, then green, then red.
    pub data: Vec<u8>,
}

/// A whole picture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wipf {
    /// 8 or 24.
    pub bpp: u16,
    pub frames: Vec<Frame>,
}

/// Whether `data` starts like a WIPF picture.
pub fn is_wipf(data: &[u8]) -> bool {
    data.starts_with(MAGIC)
}

/// Frame count of a WIPF picture, from its header.
pub fn frame_count(data: &[u8]) -> Option<u16> {
    if !is_wipf(data) {
        return None;
    }
    Some(u16::from_le_bytes([*data.get(4)?, *data.get(5)?]))
}

impl Wipf {
    /// Reads and unpacks every frame.
    pub fn read(data: &[u8]) -> Result<Wipf, WipfError> {
        if data.len() < HEADER_SIZE || !is_wipf(data) {
            return Err(WipfError::NotWipf);
        }
        let count = usize::from(u16::from_le_bytes([data[4], data[5]]));
        let bpp = u16::from_le_bytes([data[6], data[7]]);
        if bpp != 8 && bpp != 24 {
            return Err(WipfError::Depth(bpp));
        }
        let word = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
        let mut pos = HEADER_SIZE + FRAME_SIZE * count;
        if pos > data.len() {
            return Err(WipfError::Truncated(0));
        }
        let mut frames = Vec::with_capacity(count);
        for frame in 0..count {
            let at = HEADER_SIZE + FRAME_SIZE * frame;
            let (width, height) = (word(at), word(at + 4));
            let packed = word(at + 20) as usize;
            let palette = if bpp == 8 {
                let palette = data
                    .get(pos..pos + PALETTE_SIZE)
                    .ok_or(WipfError::Truncated(frame))?;
                pos += PALETTE_SIZE;
                Some(palette.to_vec())
            } else {
                None
            };
            // Python slices past the end without complaint; the data then
            // runs short and fails as incomplete, as here.
            let end = pos.saturating_add(packed).min(data.len());
            let src = &data[pos..end];
            pos = end;
            let want = (u128::from(width) * u128::from(height) * u128::from(bpp / 8))
                .try_into()
                .ok()
                .filter(|&n: &usize| n <= src.len().saturating_mul(8) + 8)
                .ok_or(WipfError::TooLarge {
                    frame,
                    width,
                    height,
                })?;
            let pixels =
                lzss_decode(src, want).map_err(|got| WipfError::Incomplete { frame, got, want })?;
            frames.push(Frame {
                width,
                height,
                x: word(at + 8),
                y: word(at + 12),
                unknown: word(at + 16),
                palette,
                data: pixels,
            });
        }
        Ok(Wipf { bpp, frames })
    }

    /// Packs every frame and writes the picture.
    pub fn write(&self) -> Result<Vec<u8>, WipfError> {
        if self.bpp != 8 && self.bpp != 24 {
            return Err(WipfError::Depth(self.bpp));
        }
        let count = u16::try_from(self.frames.len())
            .ok()
            .filter(|&n| n > 0)
            .ok_or(WipfError::FrameCount)?;
        let mut head = Vec::new();
        head.extend_from_slice(MAGIC);
        head.extend_from_slice(&count.to_le_bytes());
        head.extend_from_slice(&self.bpp.to_le_bytes());
        let mut body = Vec::new();
        for (index, frame) in self.frames.iter().enumerate() {
            let want =
                u128::from(frame.width) * u128::from(frame.height) * u128::from(self.bpp / 8);
            let palette_ok = match &frame.palette {
                Some(p) => self.bpp == 8 && p.len() == PALETTE_SIZE,
                None => self.bpp == 24,
            };
            if frame.data.len() as u128 != want || !palette_ok {
                return Err(WipfError::BadFrame(index));
            }
            let packed = lzss_encode(&frame.data);
            for word in [
                frame.width,
                frame.height,
                frame.x,
                frame.y,
                frame.unknown,
                packed.len() as u32,
            ] {
                head.extend_from_slice(&word.to_le_bytes());
            }
            if let Some(palette) = &frame.palette {
                body.extend_from_slice(palette);
            }
            body.extend_from_slice(&packed);
        }
        head.extend_from_slice(&body);
        Ok(head)
    }
}

/// Unpacks LZSS data: a 4 KiB window of zeros written from position 1;
/// each flag byte's bits, low first, say literal (1) or match (0). A match
/// is two bytes `b0 b1`: window offset `b0 << 4 | b1 >> 4`, length
/// `(b1 & 15) + 2`. Stops at `out_len` bytes; on running out of input
/// returns how many bytes it made.
pub fn lzss_decode(src: &[u8], out_len: usize) -> Result<Vec<u8>, usize> {
    let mut window = [0u8; WINDOW];
    let mut wpos = 1;
    let mut out = Vec::with_capacity(out_len);
    let mut i = 0;
    'outer: while out.len() < out_len && i < src.len() {
        let mut flags = src[i];
        i += 1;
        for _ in 0..8 {
            if out.len() >= out_len || i >= src.len() {
                break;
            }
            if flags & 1 != 0 {
                let c = src[i];
                i += 1;
                out.push(c);
                window[wpos] = c;
                wpos = (wpos + 1) & (WINDOW - 1);
            } else {
                if i + 1 >= src.len() {
                    break 'outer;
                }
                let (b0, b1) = (usize::from(src[i]), usize::from(src[i + 1]));
                i += 2;
                let mut offset = (b0 << 4) | (b1 >> 4);
                let length = ((b1 & 0x0F) + 2).min(out_len - out.len());
                for _ in 0..length {
                    let c = window[offset];
                    offset = (offset + 1) & (WINDOW - 1);
                    out.push(c);
                    window[wpos] = c;
                    wpos = (wpos + 1) & (WINDOW - 1);
                }
            }
            flags >>= 1;
        }
    }
    if out.len() < out_len {
        return Err(out.len());
    }
    Ok(out)
}

/// Packs data for [`lzss_decode`], byte for byte as the Python VNTools do:
/// a run of the previous byte first, then the last 16 positions that
/// started with the same two bytes, newest first, keeping the first
/// longest match within the last 4 095 bytes.
pub fn lzss_encode(data: &[u8]) -> Vec<u8> {
    let n = data.len();
    let mut out = Vec::with_capacity(n + n / 8 + 1);
    // Recent positions of every pair of bytes, oldest first.
    let mut heads: HashMap<u16, Vec<usize>> = HashMap::new();
    let key = |p: usize| u16::from_le_bytes([data[p], data[p + 1]]);
    let mut i = 0;
    while i < n {
        let flag_pos = out.len();
        out.push(0);
        let mut flags = 0u8;
        for bit in 0..8 {
            if i >= n {
                break;
            }
            let (mut best_len, mut best_pos) = (0, 0);
            if i + 1 < n {
                let limit = MAX_MATCH.min(n - i);
                if i > 0 && data[i - 1] == data[i] {
                    let c = data[i];
                    let mut k = 0;
                    while k < limit && data[i + k] == c {
                        k += 1;
                    }
                    (best_len, best_pos) = (k, i - 1);
                }
                for &j in heads.get(&key(i)).into_iter().flatten().rev() {
                    if i - j >= WINDOW || best_len == limit {
                        break;
                    }
                    let mut k = 2;
                    while k < limit && data[j + k] == data[i + k] {
                        k += 1;
                    }
                    if k > best_len {
                        (best_len, best_pos) = (k, j);
                    }
                }
            }
            let step = if best_len >= MIN_MATCH {
                let offset = (best_pos + 1) & (WINDOW - 1);
                out.push((offset >> 4) as u8);
                out.push((((offset & 0x0F) << 4) | (best_len - 2)) as u8);
                best_len
            } else {
                flags |= 1 << bit;
                out.push(data[i]);
                1
            };
            for p in i..(i + step).min(n - 1) {
                let chain = heads.entry(key(p)).or_default();
                chain.push(p);
                if chain.len() > CHAIN {
                    chain.remove(0);
                }
            }
            i += step;
        }
        out[flag_pos] = flags;
    }
    out
}

impl Frame {
    /// Whether the palette is the grey ramp 0..255, so each index is its
    /// own grey level (and, in a mask, its opacity).
    pub fn has_grey_ramp(&self) -> bool {
        self.palette.as_deref().is_some_and(is_grey_ramp)
    }

    /// The frame as pixels: grey (one byte each) for an 8-bit frame with
    /// the grey ramp, RGB (three bytes each) otherwise.
    pub fn pixels(&self) -> Pixels {
        match &self.palette {
            None => {
                let n = self.data.len() / 3;
                let (b, rest) = self.data.split_at(n);
                let (g, r) = rest.split_at(n);
                let mut rgb = Vec::with_capacity(n * 3);
                for k in 0..n {
                    rgb.extend_from_slice(&[r[k], g[k], b[k]]);
                }
                Pixels::Rgb(rgb)
            }
            Some(palette) if is_grey_ramp(palette) => Pixels::Grey(self.data.clone()),
            Some(palette) => Pixels::Rgb(
                self.data
                    .iter()
                    .flat_map(|&i| {
                        let c = &palette[usize::from(i) * 4..];
                        [c[2], c[1], c[0]]
                    })
                    .collect(),
            ),
        }
    }

    /// A mask frame as opacity, one byte per pixel: the index with the
    /// grey ramp, else the red level of its palette colour (`CHATWND`,
    /// `RAIN`, `RAIN3`). 24-bit frames give their blue plane.
    pub fn alpha(&self) -> Vec<u8> {
        match &self.palette {
            Some(palette) if !is_grey_ramp(palette) => self
                .data
                .iter()
                .map(|&i| palette[usize::from(i) * 4 + 2])
                .collect(),
            Some(_) => self.data.clone(),
            None => self.data[..self.data.len() / 3].to_vec(),
        }
    }
}

/// Decoded pixels of a frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pixels {
    Grey(Vec<u8>),
    Rgb(Vec<u8>),
}

fn is_grey_ramp(palette: &[u8]) -> bool {
    palette
        .chunks_exact(4)
        .enumerate()
        .all(|(i, c)| c[..3].iter().all(|&v| usize::from(v) == i))
}

/// RGB pixels as 24-bit frame data: the blue plane, green, then red.
pub fn planes_from_rgb(rgb: &[u8]) -> Vec<u8> {
    let mut planes = Vec::with_capacity(rgb.len());
    for channel in [2, 1, 0] {
        planes.extend(rgb.chunks_exact(3).map(|p| p[channel]));
    }
    planes
}

/// Grey levels as 8-bit frame data for a palette: with the grey ramp the
/// level is the index; otherwise the first palette entry whose red level
/// is nearest.
pub fn indices_from_grey(grey: &[u8], palette: &[u8]) -> Vec<u8> {
    if is_grey_ramp(palette) {
        return grey.to_vec();
    }
    let levels: Vec<i16> = palette.chunks_exact(4).map(|c| i16::from(c[2])).collect();
    let table: Vec<u8> = (0..256i16)
        .map(|v| {
            let mut best = 0;
            for (k, &level) in levels.iter().enumerate() {
                if (v - level).abs() < (v - levels[best]).abs() {
                    best = k;
                }
            }
            best as u8
        })
        .collect();
    grey.iter().map(|&v| table[usize::from(v)]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp() -> Vec<u8> {
        (0..=255u8).flat_map(|i| [i, i, i, 0]).collect()
    }

    #[test]
    fn lzss_round_trips() {
        let samples: Vec<Vec<u8>> = vec![
            vec![],
            vec![7],
            vec![0; 5000],
            (0..10000u32).map(|i| (i * 7 % 251) as u8).collect(),
            b"abcabcabcabcxyzxyzabcabc".repeat(300),
            (0..9000u32).map(|i| (i / 300) as u8).collect(),
        ];
        for data in samples {
            let packed = lzss_encode(&data);
            assert_eq!(lzss_decode(&packed, data.len()).unwrap(), data);
        }
    }

    #[test]
    fn lzss_matches_known_packing() {
        // "aaaa": literal a, then a run of 3 from the previous byte.
        // Output byte 0 sits at window position 1.
        assert_eq!(lzss_encode(b"aaaa"), [0b01, b'a', 0x00, 0x11]);
        assert_eq!(lzss_decode(&[0b01, b'a', 0x00, 0x11], 4).unwrap(), b"aaaa");
        // Matches may read window bytes never written: zeros.
        assert_eq!(lzss_decode(&[0, 0x80, 0x01], 3).unwrap(), [0, 0, 0]);
        assert_eq!(lzss_decode(&[0xFF, 1], 4), Err(1));
    }

    #[test]
    fn pictures_round_trip() {
        let grey = Wipf {
            bpp: 8,
            frames: vec![
                Frame {
                    width: 3,
                    height: 2,
                    x: 0,
                    y: 0,
                    unknown: 0,
                    palette: Some(ramp()),
                    data: vec![0, 1, 2, 3, 255, 255],
                },
                Frame {
                    width: 1,
                    height: 1,
                    x: 5,
                    y: 6,
                    unknown: 0,
                    palette: Some(ramp()),
                    data: vec![9],
                },
            ],
        };
        let bytes = grey.write().unwrap();
        assert_eq!(frame_count(&bytes), Some(2));
        assert_eq!(Wipf::read(&bytes).unwrap(), grey);
        assert_eq!(
            grey.frames[0].pixels(),
            Pixels::Grey(grey.frames[0].data.clone())
        );

        let colour = Wipf {
            bpp: 24,
            frames: vec![Frame {
                width: 2,
                height: 1,
                x: 0,
                y: 0,
                unknown: 0,
                palette: None,
                data: planes_from_rgb(&[1, 2, 3, 4, 5, 6]),
            }],
        };
        assert_eq!(colour.frames[0].data, [3, 6, 2, 5, 1, 4]);
        let read = Wipf::read(&colour.write().unwrap()).unwrap();
        assert_eq!(read.frames[0].pixels(), Pixels::Rgb(vec![1, 2, 3, 4, 5, 6]));
    }

    #[test]
    fn other_palettes() {
        // Two levels: 0 and 200 (BGRA, red is the third byte).
        let mut palette = vec![0u8; PALETTE_SIZE];
        palette[4..8].copy_from_slice(&[200, 200, 200, 255]);
        let frame = Frame {
            width: 2,
            height: 1,
            x: 0,
            y: 0,
            unknown: 0,
            palette: Some(palette.clone()),
            data: vec![0, 1],
        };
        assert_eq!(frame.alpha(), [0, 200]);
        assert_eq!(frame.pixels(), Pixels::Rgb(vec![0, 0, 0, 200, 200, 200]));
        // 99 is nearer 200 than 0? No: 99 → 0, 101 → 200.
        assert_eq!(indices_from_grey(&[99, 101, 255], &palette), [0, 1, 1]);
        assert_eq!(indices_from_grey(&[5], &ramp()), [5]);
    }

    #[test]
    fn rejects_broken_pictures() {
        assert_eq!(Wipf::read(b"WIPX\0\0\0\0"), Err(WipfError::NotWipf));
        assert_eq!(Wipf::read(b"WIPF\x01\0\x10\0"), Err(WipfError::Depth(16)));
        assert_eq!(
            Wipf::read(b"WIPF\x01\0\x18\0"),
            Err(WipfError::Truncated(0))
        );
        let mut bytes = b"WIPF\x01\0\x18\0".to_vec();
        for w in [0xFFFF_FFFFu32, 0xFFFF_FFFF, 0, 0, 0, 0] {
            bytes.extend_from_slice(&w.to_le_bytes());
        }
        assert!(matches!(
            Wipf::read(&bytes),
            Err(WipfError::TooLarge { .. })
        ));
    }
}
