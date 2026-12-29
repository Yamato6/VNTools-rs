//! HG-3 pictures (`.hg3`): one or more frames, each a list of named
//! sections with its size, its pixels and whatever else the engine wants.

use std::io::{Read, Write};

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use thiserror::Error;

pub const MAGIC: &[u8; 4] = b"HG-3";
/// Magic, header size and version.
const HEADER_SIZE: usize = 12;
/// Size and number of a frame.
const FRAME_HEADER_SIZE: usize = 8;
/// Name, size and body size of a section.
const SECTION_HEADER_SIZE: usize = 16;
/// The six numbers before the streams of `img0000`.
const STREAMS_HEADER_SIZE: usize = 24;
/// Larger pictures are taken as damaged.
const MAX_PIXELS: u64 = 1 << 26;

/// Smaller pictures have their planes filled up with zeros.
const MIN_PLANES_SIZE: usize = 1024;

const INFO: &[u8] = b"stdinfo";
const PIXELS: &[u8] = b"img0000";
const JPEG: &[u8] = b"img_jpg";
/// The transparency that goes with a JPEG.
const JPEG_ALPHA: &[u8] = b"img_al";

#[derive(Debug, Error)]
pub enum Hg3Error {
    #[error("not an HG-3 picture")]
    NotHg3,
    #[error("damaged picture: {0}")]
    Damaged(&'static str),
    /// Sound, as far as is known, but of a kind this crate does not decode.
    #[error("{0} are not supported")]
    Unsupported(&'static str),
    #[error("the picture is {actual_width}x{actual_height} and must be {width}x{height}")]
    SizeMismatch {
        width: u32,
        height: u32,
        actual_width: u32,
        actual_height: u32,
    },
}

/// A parsed picture. Its parts are kept as they are, so an unchanged one
/// gives the same file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hg3 {
    header: Vec<u8>,
    pub frames: Vec<Frame>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub id: u32,
    pub sections: Vec<Section>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    /// The whole field: there may be junk after the NUL.
    pub name_bytes: [u8; 8],
    /// As the file declares it; `body` goes up to the next section.
    body_size: u32,
    pub body: Vec<u8>,
}

/// The start of a frame's `stdinfo`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Info {
    pub width: u32,
    pub height: u32,
    /// Bits per pixel: 32 with transparency, 24 without.
    pub bpp: u32,
    /// Where the picture goes in its canvas.
    pub x: u32,
    pub y: u32,
    pub canvas_width: u32,
    pub canvas_height: u32,
}

impl Info {
    fn channels(&self) -> Result<usize, Hg3Error> {
        match self.bpp {
            32 => Ok(4),
            24 => Ok(3),
            _ => Err(Hg3Error::Unsupported("pictures not of 24 or 32 bits")),
        }
    }

    fn check_size(&self) -> Result<(), Hg3Error> {
        let pixels = u64::from(self.width) * u64::from(self.height);
        if pixels == 0 {
            return Err(Hg3Error::Damaged("it has no pixels"));
        }
        if pixels > MAX_PIXELS {
            return Err(Hg3Error::Damaged("its size is too large"));
        }
        Ok(())
    }
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    let bytes = data.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

impl Section {
    fn new(name: &[u8], body: Vec<u8>) -> Self {
        let mut name_bytes = [0; 8];
        name_bytes[..name.len()].copy_from_slice(name);
        Section {
            name_bytes,
            body_size: body.len() as u32,
            body,
        }
    }

    /// The name, up to its NUL.
    pub fn name(&self) -> &[u8] {
        let end = self.name_bytes.iter().position(|&b| b == 0);
        &self.name_bytes[..end.unwrap_or(8)]
    }
}

impl Hg3 {
    pub fn parse(data: &[u8]) -> Result<Self, Hg3Error> {
        if !data.starts_with(MAGIC) {
            return Err(Hg3Error::NotHg3);
        }
        let damaged = Hg3Error::Damaged;
        let mut at = u32_at(data, 4).ok_or(damaged("cut short"))? as usize;
        if at < HEADER_SIZE || at > data.len() || u32::try_from(data.len()).is_err() {
            return Err(damaged("wrong header size"));
        }
        let header = data[..at].to_vec();
        let mut frames = Vec::new();
        loop {
            let cut = || damaged("a frame is cut short");
            let size = u32_at(data, at).ok_or_else(cut)? as usize;
            let id = u32_at(data, at + 4).ok_or_else(cut)?;
            let rest = &data[at..];
            let frame = match size {
                0 => rest,
                _ => rest.get(..size).ok_or_else(cut)?,
            };
            let sections = frame.get(FRAME_HEADER_SIZE..).ok_or_else(cut)?;
            frames.push(Frame {
                id,
                sections: parse_sections(sections)?,
            });
            if size == 0 {
                return Ok(Hg3 { header, frames });
            }
            at += size;
        }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = self.header.clone();
        for (i, frame) in self.frames.iter().enumerate() {
            let start = out.len();
            out.extend_from_slice(&[0; 4]);
            out.extend_from_slice(&frame.id.to_le_bytes());
            for (k, section) in frame.sections.iter().enumerate() {
                let last = k + 1 == frame.sections.len();
                let size = if last {
                    0
                } else {
                    SECTION_HEADER_SIZE + section.body.len()
                };
                out.extend_from_slice(&section.name_bytes);
                out.extend_from_slice(&(size as u32).to_le_bytes());
                out.extend_from_slice(&section.body_size.to_le_bytes());
                out.extend_from_slice(&section.body);
            }
            if i + 1 < self.frames.len() {
                let size = (out.len() - start) as u32;
                out[start..start + 4].copy_from_slice(&size.to_le_bytes());
            }
        }
        out
    }
}

fn parse_sections(mut data: &[u8]) -> Result<Vec<Section>, Hg3Error> {
    let cut = || Hg3Error::Damaged("a section is cut short");
    let mut sections = Vec::new();
    while !data.is_empty() {
        let name = data.get(..8).ok_or_else(cut)?;
        let size = u32_at(data, 8).ok_or_else(cut)? as usize;
        let body_size = u32_at(data, 12).ok_or_else(cut)?;
        let size = if size == 0 { data.len() } else { size };
        let body = data.get(SECTION_HEADER_SIZE..size).ok_or_else(cut)?;
        let mut name_bytes = [0; 8];
        name_bytes.copy_from_slice(name);
        sections.push(Section {
            name_bytes,
            body_size,
            body: body.to_vec(),
        });
        data = &data[size..];
    }
    Ok(sections)
}

impl Frame {
    /// The body of the first section with this name.
    pub fn section(&self, name: &[u8]) -> Option<&[u8]> {
        let section = self.sections.iter().find(|s| s.name() == name)?;
        Some(&section.body)
    }

    pub fn info(&self) -> Result<Info, Hg3Error> {
        let body = self
            .section(INFO)
            .ok_or(Hg3Error::Damaged("a frame has no stdinfo"))?;
        let number = |i: usize| u32_at(body, 4 * i).ok_or(Hg3Error::Damaged("stdinfo is short"));
        Ok(Info {
            width: number(0)?,
            height: number(1)?,
            bpp: number(2)?,
            x: number(3)?,
            y: number(4)?,
            canvas_width: number(5)?,
            canvas_height: number(6)?,
        })
    }

    /// The two streams the pixels are stored as, inflated.
    pub fn streams(&self) -> Result<Streams, Hg3Error> {
        let info = self.info()?;
        let channels = info.channels()?;
        info.check_size()?;
        let Some(body) = self.section(PIXELS) else {
            return Err(if self.section(JPEG).is_some() {
                Hg3Error::Unsupported("JPEG pictures")
            } else {
                Hg3Error::Damaged("a frame has no pixels")
            });
        };
        let mut numbers = [0; 6];
        for (i, number) in numbers.iter_mut().enumerate() {
            *number = u32_at(body, 4 * i).ok_or(Hg3Error::Damaged("img0000 is short"))?;
        }
        let [
            first_row,
            rows,
            data_packed,
            data_size,
            control_packed,
            control_size,
        ] = numbers;
        if first_row != 0 || rows != info.height {
            return Err(Hg3Error::Unsupported("pictures in several pieces"));
        }
        let packed = &body[STREAMS_HEADER_SIZE..];
        let cut = Hg3Error::Damaged("img0000 is cut short");
        let (Some((data, rest)), control_packed) = (
            packed.split_at_checked(data_packed as usize),
            control_packed as usize,
        ) else {
            return Err(cut);
        };
        let control = rest.get(..control_packed).ok_or(cut)?;
        // A run takes at least a byte of data or a zero, and its length at
        // most two bits per byte it covers, so neither stream can be larger.
        let limit = planes_size(&info, channels) + 64;
        Ok(Streams {
            data: inflate(data, data_size, limit)?,
            control: inflate(control, control_size, limit)?,
        })
    }

    /// The pixels as RGBA, from the top row down.
    pub fn decode(&self) -> Result<Vec<u8>, Hg3Error> {
        self.streams()?.decode(&self.info()?)
    }

    /// Changes the pixels, given as RGBA from the top row down. The size
    /// must be the frame's; 24-bit frames ignore the transparency. A JPEG
    /// becomes `img0000`. The other sections stay.
    pub fn set_pixels(&mut self, width: u32, height: u32, rgba: &[u8]) -> Result<(), Hg3Error> {
        let info = self.info()?;
        if (width, height) != (info.width, info.height)
            || rgba.len() as u64 != u64::from(width) * u64::from(height) * 4
        {
            return Err(Hg3Error::SizeMismatch {
                width: info.width,
                height: info.height,
                actual_width: width,
                actual_height: height,
            });
        }
        let streams = Streams::encode(&info, rgba)?;
        let (data, control) = (deflate(&streams.data), deflate(&streams.control));
        let mut body = Vec::with_capacity(STREAMS_HEADER_SIZE + data.len() + control.len());
        for number in [
            0,
            height,
            data.len() as u32,
            streams.data.len() as u32,
            control.len() as u32,
            streams.control.len() as u32,
        ] {
            body.extend_from_slice(&number.to_le_bytes());
        }
        body.extend_from_slice(&data);
        body.extend_from_slice(&control);

        let place = (self.sections.iter())
            .position(|s| s.name() == PIXELS)
            .or_else(|| self.sections.iter().position(|s| s.name() == JPEG))
            .ok_or(Hg3Error::Damaged("a frame has no pixels"))?;
        self.sections[place] = Section::new(PIXELS, body);
        self.sections
            .retain(|s| s.name() != JPEG && s.name() != JPEG_ALPHA);
        Ok(())
    }
}

fn inflate(packed: &[u8], size: u32, limit: usize) -> Result<Vec<u8>, Hg3Error> {
    let size = size as usize;
    if size > limit {
        return Err(Hg3Error::Damaged("a stream is too large"));
    }
    let mut out = Vec::new();
    ZlibDecoder::new(packed)
        .take(size as u64 + 1)
        .read_to_end(&mut out)
        .map_err(|_| Hg3Error::Damaged("a stream does not inflate"))?;
    if out.len() != size {
        return Err(Hg3Error::Damaged("a stream has the wrong size"));
    }
    Ok(out)
}

fn deflate(data: &[u8]) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::best());
    encoder
        .write_all(data)
        .and_then(|()| encoder.finish())
        .expect("writing to memory does not fail")
}

/// Bytes of the pixels, up to a multiple of 4: the least the four planes
/// can take.
fn padded_size(info: &Info, channels: usize) -> usize {
    (info.width as usize * info.height as usize * channels).next_multiple_of(4)
}

/// Bytes of the four planes together, as the game's files have them.
fn planes_size(info: &Info, channels: usize) -> usize {
    padded_size(info, channels).max(MIN_PLANES_SIZE)
}

/// The pixels of `img0000` before zlib.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Streams {
    /// The bytes of the planes that are not zero.
    pub data: Vec<u8>,
    /// Bits, lowest first: whether the first run is of data, the size of
    /// the planes, and the lengths of the runs, by turns of data and zeros.
    pub control: Vec<u8>,
}

/// In each byte of a word: `v >> 1`, inverted if `v` is odd.
fn unfold(word: u32) -> u32 {
    ((word >> 1) & 0x7f7f_7f7f) ^ ((word & 0x0101_0101) * 0xff)
}

/// The inverse of [`unfold`].
fn fold(word: u32) -> u32 {
    let sign = (word >> 7) & 0x0101_0101;
    (((word ^ (sign * 0xff)) & 0x7f7f_7f7f) << 1) | sign
}

/// Spreads the pairs of bits of a byte over the low bits of four bytes.
const SPREAD: [u32; 256] = {
    let mut table = [0; 256];
    let mut i = 0;
    while i < 256 {
        let v = i as u32;
        table[i] = (v & 3) | (v & 0xc) << 6 | (v & 0x30) << 12 | (v & 0xc0) << 18;
        i += 1;
    }
    table
};

/// Gathers what [`SPREAD`] spreads.
fn gather(word: u32) -> u8 {
    let v = word & 0x0303_0303;
    (v | v >> 6 | v >> 12 | v >> 18) as u8
}

impl Streams {
    /// Puts the runs together. The planes must take from `min` to `max`
    /// bytes: other tools do not fill up those of small pictures.
    fn planes(&self, min: usize, max: usize) -> Result<Vec<u8>, Hg3Error> {
        let cut = Hg3Error::Damaged("the control stream is cut short");
        let mut bits = BitReader {
            data: &self.control,
            position: 0,
        };
        let mut is_data = bits.bit().ok_or(cut)?;
        let size = (bits.count())
            .filter(|n| (min..=max).contains(n) && n % 4 == 0)
            .ok_or(Hg3Error::Damaged("the planes have the wrong size"))?;
        let mut raw = vec![0; size];
        let (mut from, mut at) = (0, 0);
        while at < size {
            let wrong = || Hg3Error::Damaged("a run is wrong");
            let n = bits.count().ok_or_else(wrong)?;
            let run = raw.get_mut(at..at + n).ok_or_else(wrong)?;
            if is_data {
                run.copy_from_slice(self.data.get(from..from + n).ok_or_else(wrong)?);
                from += n;
            }
            at += n;
            is_data = !is_data;
        }
        Ok(raw)
    }

    /// The pixels as RGBA, from the top row down.
    pub fn decode(&self, info: &Info) -> Result<Vec<u8>, Hg3Error> {
        let channels = info.channels()?;
        info.check_size()?;
        let raw = self.planes(padded_size(info, channels), planes_size(info, channels))?;
        let size = raw.len();
        let (high, low) = raw.split_at(size / 2);
        let ((a, b), (c, d)) = (high.split_at(size / 4), low.split_at(size / 4));
        let mut stored = vec![0; size];
        for ((((out, a), b), c), d) in stored.chunks_exact_mut(4).zip(a).zip(b).zip(c).zip(d) {
            let [a, b, c, d] = [a, b, c, d].map(|&v| SPREAD[usize::from(v)]);
            out.copy_from_slice(&unfold(a << 6 | b << 4 | c << 2 | d).to_le_bytes());
        }
        drop(raw);

        // Each byte is the difference with the pixel before in the first
        // row, and with the row before in the others.
        let stride = info.width as usize * channels;
        for x in channels..stride {
            stored[x] = stored[x].wrapping_add(stored[x - channels]);
        }
        for y in 1..info.height as usize {
            let (before, row) = stored.split_at_mut(y * stride);
            for (v, above) in row[..stride].iter_mut().zip(&before[(y - 1) * stride..]) {
                *v = v.wrapping_add(*above);
            }
        }

        // The first row is the lowest one; the pixels are BGR or BGRA.
        let mut rgba = vec![255; info.width as usize * info.height as usize * 4];
        let rows = rgba.chunks_exact_mut(info.width as usize * 4).rev();
        for (row, stored) in rows.zip(stored.chunks_exact(stride)) {
            let pixels = row.chunks_exact_mut(4);
            if channels == 4 {
                for (p, s) in pixels.zip(stored.chunks_exact(4)) {
                    p.copy_from_slice(&[s[2], s[1], s[0], s[3]]);
                }
            } else {
                for (p, s) in pixels.zip(stored.chunks_exact(3)) {
                    p[..3].copy_from_slice(&[s[2], s[1], s[0]]);
                }
            }
        }
        Ok(rgba)
    }

    /// The inverse of [`Streams::decode`].
    ///
    /// # Panics
    /// If `rgba` does not have 4 bytes per pixel of `info`.
    pub fn encode(info: &Info, rgba: &[u8]) -> Result<Streams, Hg3Error> {
        let channels = info.channels()?;
        info.check_size()?;
        let (width, height) = (info.width as usize, info.height as usize);
        assert_eq!(rgba.len(), width * height * 4);
        let size = planes_size(info, channels);
        let stride = width * channels;
        let mut stored = Vec::with_capacity(size);
        for row in rgba.chunks_exact(width * 4).rev() {
            for p in row.chunks_exact(4) {
                stored.extend_from_slice(&[p[2], p[1], p[0], p[3]][..channels]);
            }
        }
        for y in (1..height).rev() {
            let (before, row) = stored.split_at_mut(y * stride);
            for (v, above) in row[..stride].iter_mut().zip(&before[(y - 1) * stride..]) {
                *v = v.wrapping_sub(*above);
            }
        }
        for x in (channels..stride).rev() {
            stored[x] = stored[x].wrapping_sub(stored[x - channels]);
        }
        stored.resize(size, 0);

        let quarter = size / 4;
        let mut raw = vec![0; size];
        for (i, s) in stored.chunks_exact(4).enumerate() {
            let word = fold(u32::from_le_bytes([s[0], s[1], s[2], s[3]]));
            for plane in 0..4 {
                raw[plane * quarter + i] = gather(word >> (6 - 2 * plane));
            }
        }

        let mut data = Vec::new();
        let mut bits = BitWriter::default();
        bits.put(u64::from(raw[0] != 0), 1);
        bits.count(size);
        for run in raw.chunk_by(|a, b| (*a == 0) == (*b == 0)) {
            bits.count(run.len());
            if run[0] != 0 {
                data.extend_from_slice(run);
            }
        }
        Ok(Streams {
            data,
            control: bits.finish(),
        })
    }
}

struct BitReader<'a> {
    data: &'a [u8],
    /// In bits.
    position: usize,
}

impl BitReader<'_> {
    /// The next bits, lowest first: at least 57, with zeros past the end.
    fn peek(&self) -> u64 {
        let rest = self.data.get(self.position / 8..).unwrap_or(&[]);
        let mut bytes = [0; 8];
        let n = rest.len().min(8);
        bytes[..n].copy_from_slice(&rest[..n]);
        u64::from_le_bytes(bytes) >> (self.position % 8)
    }

    fn skip(&mut self, bits: u32) -> Option<()> {
        self.position += bits as usize;
        (self.position <= self.data.len() * 8).then_some(())
    }

    fn bit(&mut self) -> Option<bool> {
        let bit = self.peek() & 1 == 1;
        self.skip(1)?;
        Some(bit)
    }

    /// A number in Elias gamma code: `n` zeros, a one, and the `n` bits
    /// after the number's highest, from high to low.
    fn count(&mut self) -> Option<usize> {
        let n = self.peek().trailing_zeros();
        if n >= 32 {
            return None;
        }
        self.skip(n)?;
        let value = (self.peek() << (63 - n)).reverse_bits();
        self.skip(n + 1)?;
        usize::try_from(value).ok()
    }
}

#[derive(Default)]
struct BitWriter {
    out: Vec<u8>,
    pending: u64,
    /// Bits in `pending`, always less than 8 between calls.
    count: u32,
}

impl BitWriter {
    /// Adds up to 32 bits, lowest first.
    fn put(&mut self, value: u64, bits: u32) {
        self.pending |= value << self.count;
        self.count += bits;
        while self.count >= 8 {
            self.out.push(self.pending as u8);
            self.pending >>= 8;
            self.count -= 8;
        }
    }

    fn count(&mut self, value: usize) {
        let n = value.ilog2();
        self.put(0, n);
        self.put((value as u64).reverse_bits() >> (63 - n), n + 1);
    }

    fn finish(mut self) -> Vec<u8> {
        if self.count > 0 {
            self.out.push(self.pending as u8);
        }
        self.out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(width: u32, height: u32, bpp: u32) -> Info {
        Info {
            width,
            height,
            bpp,
            x: 3,
            y: 4,
            canvas_width: 640,
            canvas_height: 480,
        }
    }

    fn info_section(info: &Info) -> Section {
        let numbers = [
            info.width,
            info.height,
            info.bpp,
            info.x,
            info.y,
            info.canvas_width,
            info.canvas_height,
        ];
        let body = numbers.iter().flat_map(|n| n.to_le_bytes()).collect();
        Section::new(INFO, body)
    }

    /// Some flat pixels, for runs of zeros, and some that change.
    fn picture(width: u32, height: u32) -> Vec<u8> {
        (0..width * height * 4)
            .map(|i| if i % 97 < 60 { 0 } else { (i * i / 7) as u8 })
            .collect()
    }

    fn file(infos: &[Info]) -> Hg3 {
        let mut header = MAGIC.to_vec();
        header.extend_from_slice(&12u32.to_le_bytes());
        header.extend_from_slice(&0x300u32.to_le_bytes());
        let frames = (0..)
            .zip(infos)
            .map(|(id, info)| {
                let mut junk = Section::new(b"cptype\0\x01", Vec::new());
                junk.body_size = 0;
                let mut frame = Frame {
                    id,
                    sections: vec![info_section(info), Section::new(PIXELS, Vec::new()), junk],
                };
                let rgba = picture(info.width, info.height);
                frame.set_pixels(info.width, info.height, &rgba).unwrap();
                frame
            })
            .collect();
        Hg3 { header, frames }
    }

    #[test]
    fn folding_moves_the_sign_to_the_lowest_bit() {
        for v in 0..=255u8 {
            let expected = if v & 1 == 1 { (v >> 1) ^ 0xff } else { v >> 1 };
            let word = u32::from_le_bytes([v, 0, 255, v]);
            let unfolded = unfold(word);
            assert_eq!(unfolded.to_le_bytes(), [expected, 0, 0x80, expected]);
            assert_eq!(fold(unfolded), word);
            assert_eq!(gather(SPREAD[usize::from(v)]), v);
        }
    }

    #[test]
    fn counts_round_trip() {
        let numbers = [1, 2, 3, 4, 255, 256, 65_537, 0x7fff_ffff, 0xffff_ffff, 1];
        let mut bits = BitWriter::default();
        for n in numbers {
            bits.count(n);
        }
        let data = bits.finish();
        let mut bits = BitReader {
            data: &data,
            position: 0,
        };
        for n in numbers {
            assert_eq!(bits.count(), Some(n));
        }
        assert_eq!(bits.count(), None);
    }

    #[test]
    fn a_known_picture_decodes() {
        // Two pixels, one over the other; the lower one goes first. As
        // differences: 2 0 0 0 and 255 0 0 0, folded to 4 and 1.
        let streams = Streams {
            data: vec![0x01, 0x01],
            // Zeros first; 1024 bytes of planes, 256 each. Only the first
            // byte of the third and the second of the fourth are not zero.
            control: {
                let mut bits = BitWriter::default();
                bits.put(0, 1);
                for n in [1024, 512, 1, 256, 1, 254] {
                    bits.count(n);
                }
                bits.finish()
            },
        };
        let info = info(1, 2, 32);
        let rgba = streams.decode(&info).unwrap();
        assert_eq!(rgba, [0, 0, 1, 0, 0, 0, 2, 0]);
        assert_eq!(Streams::encode(&info, &rgba).unwrap(), streams);

        // The same with planes of just the size of the pixels.
        let mut bits = BitWriter::default();
        bits.put(0, 1);
        for n in [8, 4, 1, 2, 1] {
            bits.count(n);
        }
        let short = Streams {
            data: streams.data,
            control: bits.finish(),
        };
        assert_eq!(short.decode(&info).unwrap(), rgba);
    }

    #[test]
    fn pictures_round_trip() {
        for bpp in [24, 32] {
            for (width, height) in [(1, 1), (3, 1), (1, 5), (7, 3), (64, 33)] {
                let info = info(width, height, bpp);
                let mut rgba = picture(width, height);
                let streams = Streams::encode(&info, &rgba).unwrap();
                if bpp == 24 {
                    rgba.chunks_exact_mut(4).for_each(|p| p[3] = 255);
                }
                assert_eq!(streams.decode(&info).unwrap(), rgba, "{info:?}");
            }
        }
    }

    #[test]
    fn files_round_trip_and_change_one_frame() {
        let picture_file = file(&[info(5, 4, 32), info(6, 2, 24)]);
        let bytes = picture_file.to_bytes();
        let mut parsed = Hg3::parse(&bytes).unwrap();
        assert_eq!(parsed, picture_file);
        assert_eq!(parsed.frames[1].info().unwrap(), info(6, 2, 24));
        assert_eq!(parsed.frames[0].sections[2].name(), b"cptype");

        let new = vec![200; 5 * 4 * 4];
        assert!(matches!(
            parsed.frames[0].set_pixels(4, 5, &new),
            Err(Hg3Error::SizeMismatch { .. })
        ));
        parsed.frames[0].set_pixels(5, 4, &new).unwrap();
        let again = Hg3::parse(&parsed.to_bytes()).unwrap();
        assert_eq!(again.frames[0].decode().unwrap(), new);
        assert_eq!(again.frames[1], picture_file.frames[1]);
    }

    #[test]
    fn a_jpeg_is_not_decoded_but_can_be_replaced() {
        let info = info(2, 2, 32);
        let mut frame = Frame {
            id: 0,
            sections: vec![
                info_section(&info),
                Section::new(JPEG, b"jpeg".to_vec()),
                Section::new(JPEG_ALPHA, b"alpha".to_vec()),
            ],
        };
        assert!(matches!(frame.decode(), Err(Hg3Error::Unsupported(_))));
        let rgba = picture(2, 2);
        frame.set_pixels(2, 2, &rgba).unwrap();
        assert_eq!(frame.sections.len(), 2);
        assert_eq!(frame.decode().unwrap(), rgba);
    }

    #[test]
    fn damaged_pictures_are_errors() {
        let bytes = file(&[info(5, 4, 32), info(6, 2, 24)]).to_bytes();
        let decode = |data: &[u8]| -> Result<(), Hg3Error> {
            for frame in Hg3::parse(data)?.frames {
                frame.decode()?;
            }
            Ok(())
        };
        decode(&bytes).unwrap();
        // The last section, of 16 bytes, is not needed to decode, but its
        // header must be whole.
        for len in 0..bytes.len() {
            if len != bytes.len() - SECTION_HEADER_SIZE {
                assert!(decode(&bytes[..len]).is_err(), "{len}");
            }
        }
        for i in 0..bytes.len() {
            let mut damaged = bytes.clone();
            damaged[i] ^= 0xff;
            let _ = decode(&damaged); // no panics
        }
    }
}
