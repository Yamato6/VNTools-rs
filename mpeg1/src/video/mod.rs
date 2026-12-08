//! MPEG-1 video (ISO 11172-2) decoder: I, P and B pictures, frames out in
//! display order.

mod idct;
mod vlc;

use thiserror::Error;

use crate::bits::{Bits, start_codes};
use vlc::{BACKWARD, FORWARD, INTRA, PATTERN, QUANT};

/// Errors produced while decoding video.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum VideoError {
    #[error("picture before any sequence header")]
    NoSequenceHeader,
    #[error("bad sequence header: {0}")]
    BadSequenceHeader(&'static str),
    #[error("unsupported picture type {0} (only I, P and B)")]
    UnsupportedPictureType(u8),
    #[error("bad picture header")]
    BadPictureHeader,
    #[error("slice {slice}: invalid {what} code at macroblock {mb}")]
    BadCode {
        slice: u8,
        mb: usize,
        what: &'static str,
    },
    #[error("slice {slice}: macroblock {mb} lies outside the picture")]
    MacroblockOutOfRange { slice: u8, mb: usize },
    #[error("slice {slice}: more than 64 coefficients in a block at macroblock {mb}")]
    TooManyCoefficients { slice: u8, mb: usize },
    #[error("slice {slice}: data ends inside macroblock {mb}")]
    Truncated { slice: u8, mb: usize },
}

/// Picture coding type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PictureType {
    I,
    P,
    B,
}

/// The sequence header (`00 00 01 B3`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SequenceHeader {
    pub width: u32,
    pub height: u32,
    pub aspect_code: u8,
    pub frame_rate_code: u8,
    /// In units of 400 bit/s; `0x3FFFF` means variable.
    pub bit_rate: u32,
    pub vbv_buffer_size: u32,
    pub constrained: bool,
    /// Quantizer matrices in natural (row-major) order.
    pub intra_matrix: [u8; 64],
    pub non_intra_matrix: [u8; 64],
}

impl SequenceHeader {
    /// Frames per second for the MPEG-1 frame rate codes.
    pub fn frame_rate(&self) -> Option<f64> {
        frame_rate(self.frame_rate_code)
    }

    fn parse(data: &[u8]) -> Result<Self, VideoError> {
        let mut b = Bits::new(data);
        let width = b.read(12);
        let height = b.read(12);
        let aspect_code = b.read(4) as u8;
        let frame_rate_code = b.read(4) as u8;
        let bit_rate = b.read(18);
        if !b.bit() {
            return Err(VideoError::BadSequenceHeader("missing marker bit"));
        }
        let vbv_buffer_size = b.read(10);
        let constrained = b.bit();
        let mut intra_matrix = DEFAULT_INTRA_MATRIX;
        let mut non_intra_matrix = [16; 64];
        for matrix in [&mut intra_matrix, &mut non_intra_matrix] {
            if b.bit() {
                for &natural in &ZIGZAG {
                    matrix[natural] = b.read(8) as u8;
                }
            }
        }
        if b.overrun() {
            return Err(VideoError::BadSequenceHeader("truncated"));
        }
        if width == 0 || height == 0 {
            return Err(VideoError::BadSequenceHeader("zero size"));
        }
        if intra_matrix[1..]
            .iter()
            .chain(&non_intra_matrix)
            .any(|&w| w == 0)
        {
            return Err(VideoError::BadSequenceHeader("zero in a quantizer matrix"));
        }
        Ok(Self {
            width,
            height,
            aspect_code,
            frame_rate_code,
            bit_rate,
            vbv_buffer_size,
            constrained,
            intra_matrix,
            non_intra_matrix,
        })
    }
}

/// Frames per second for an MPEG-1 frame rate code.
pub fn frame_rate(code: u8) -> Option<f64> {
    Some(match code {
        1 => 24000.0 / 1001.0,
        2 => 24.0,
        3 => 25.0,
        4 => 30000.0 / 1001.0,
        5 => 30.0,
        6 => 50.0,
        7 => 60000.0 / 1001.0,
        8 => 60.0,
        _ => return None,
    })
}

/// Zigzag scan: position `i` of the coefficient stream is natural index
/// `ZIGZAG[i]`.
pub(crate) const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// The default intra quantizer matrix, natural order.
pub(crate) const DEFAULT_INTRA_MATRIX: [u8; 64] = [
    8, 16, 19, 22, 26, 27, 29, 34, //
    16, 16, 22, 24, 27, 29, 34, 37, //
    19, 22, 26, 27, 29, 34, 34, 38, //
    22, 22, 26, 27, 29, 34, 37, 40, //
    22, 26, 27, 29, 32, 35, 40, 48, //
    26, 27, 29, 32, 35, 40, 48, 58, //
    26, 27, 29, 34, 38, 46, 56, 69, //
    27, 29, 35, 38, 46, 56, 69, 83,
];

/// A decoded picture, 4:2:0, cropped to the coded size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub y: Vec<u8>,
    /// `Cb`, `chroma_width × chroma_height`.
    pub u: Vec<u8>,
    /// `Cr`.
    pub v: Vec<u8>,
    pub picture_type: PictureType,
    pub temporal_reference: u16,
}

impl Frame {
    pub fn chroma_width(&self) -> usize {
        self.width.div_ceil(2)
    }

    pub fn chroma_height(&self) -> usize {
        self.height.div_ceil(2)
    }

    /// RGBA pixels (ITU-R BT.601, studio range). Chroma is upsampled
    /// bilinearly, each sample sitting between two luma samples.
    pub fn to_rgba(&self) -> Vec<u8> {
        let mut out = vec![0; self.width * self.height * 4];
        self.write_rgba(&mut out);
        out
    }

    /// Like [`Frame::to_rgba`] into `out` (`width × height × 4` bytes).
    pub fn write_rgba(&self, out: &mut [u8]) {
        let (cw, ch) = (self.chroma_width(), self.chroma_height());
        // Chroma sample k is centred on luma 2k + 0.5; positions in 1/4.
        let taps = |n: usize, len: usize| -> Vec<(usize, usize, i32)> {
            (0..n)
                .map(|x| {
                    let p = 2 * x as i32 - 1;
                    let i = p.div_euclid(4);
                    let f = p.rem_euclid(4);
                    let clamp = |i: i32| i.clamp(0, len as i32 - 1) as usize;
                    (clamp(i), clamp(i + 1), f)
                })
                .collect()
        };
        let xs = taps(self.width, cw);
        let ys = taps(self.height, ch);
        let sample =
            |plane: &[u8], (x0, x1, fx): (usize, usize, i32), (y0, y1, fy): (usize, usize, i32)| {
                let at = |x: usize, y: usize| i32::from(plane[y * cw + x]);
                let top = at(x0, y0) * (4 - fx) + at(x1, y0) * fx;
                let bottom = at(x0, y1) * (4 - fx) + at(x1, y1) * fx;
                (top * (4 - fy) + bottom * fy + 8) >> 4
            };
        for (y, &ty) in ys.iter().enumerate() {
            for (x, &tx) in xs.iter().enumerate() {
                let luma = 298 * (i32::from(self.y[y * self.width + x]) - 16);
                let u = sample(&self.u, tx, ty) - 128;
                let v = sample(&self.v, tx, ty) - 128;
                let px = &mut out[(y * self.width + x) * 4..][..4];
                px[0] = ((luma + 409 * v + 128) >> 8).clamp(0, 255) as u8;
                px[1] = ((luma - 100 * u - 208 * v + 128) >> 8).clamp(0, 255) as u8;
                px[2] = ((luma + 516 * u + 128) >> 8).clamp(0, 255) as u8;
                px[3] = 255;
            }
        }
    }
}

/// A picture in macroblock-aligned planes.
#[derive(Clone)]
struct Picture {
    /// Luma width and height (multiples of 16).
    width: usize,
    height: usize,
    y: Vec<u8>,
    cb: Vec<u8>,
    cr: Vec<u8>,
    picture_type: PictureType,
    temporal_reference: u16,
}

impl Picture {
    fn new(width: usize, height: usize, picture_type: PictureType, tr: u16) -> Self {
        Self {
            width,
            height,
            y: vec![0; width * height],
            cb: vec![0; width * height / 4],
            cr: vec![0; width * height / 4],
            picture_type,
            temporal_reference: tr,
        }
    }

    fn plane(&self, c: usize) -> (&[u8], usize, usize) {
        match c {
            0 => (&self.y, self.width, self.height),
            1 => (&self.cb, self.width / 2, self.height / 2),
            _ => (&self.cr, self.width / 2, self.height / 2),
        }
    }

    fn frame(&self, width: usize, height: usize) -> Frame {
        let crop = |plane: &[u8], stride: usize, w: usize, h: usize| {
            let mut out = Vec::with_capacity(w * h);
            for row in plane.chunks_exact(stride).take(h) {
                out.extend_from_slice(&row[..w]);
            }
            out
        };
        let (cw, ch) = (width.div_ceil(2), height.div_ceil(2));
        Frame {
            width,
            height,
            y: crop(&self.y, self.width, width, height),
            u: crop(&self.cb, self.width / 2, cw, ch),
            v: crop(&self.cr, self.width / 2, cw, ch),
            picture_type: self.picture_type,
            temporal_reference: self.temporal_reference,
        }
    }
}

struct PictureHeader {
    picture_type: PictureType,
    temporal_reference: u16,
    /// `(full_pel, f_code)` forward and backward.
    forward: (bool, u8),
    backward: (bool, u8),
}

impl PictureHeader {
    fn parse(data: &[u8]) -> Result<Self, VideoError> {
        let mut b = Bits::new(data);
        let temporal_reference = b.read(10) as u16;
        let code = b.read(3) as u8;
        let picture_type = match code {
            1 => PictureType::I,
            2 => PictureType::P,
            3 => PictureType::B,
            _ => return Err(VideoError::UnsupportedPictureType(code)),
        };
        b.skip(16); // vbv_delay
        let mut forward = (false, 1);
        let mut backward = (false, 1);
        if picture_type != PictureType::I {
            forward = (b.bit(), b.read(3) as u8);
        }
        if picture_type == PictureType::B {
            backward = (b.bit(), b.read(3) as u8);
        }
        if b.overrun() || forward.1 == 0 || backward.1 == 0 {
            return Err(VideoError::BadPictureHeader);
        }
        Ok(Self {
            picture_type,
            temporal_reference,
            forward,
            backward,
        })
    }
}

/// What [`summary`] finds in a video stream without decoding it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VideoSummary {
    /// The first sequence header.
    pub sequence: Option<SequenceHeader>,
    /// Pictures by type, in coded order.
    pub pictures: Vec<PictureType>,
    /// Groups of pictures.
    pub gops: usize,
}

impl VideoSummary {
    /// Pictures of one type.
    pub fn count(&self, kind: PictureType) -> usize {
        self.pictures.iter().filter(|&&p| p == kind).count()
    }

    /// Length in seconds: pictures over the frame rate.
    pub fn duration(&self) -> Option<f64> {
        Some(self.pictures.len() as f64 / self.sequence.as_ref()?.frame_rate()?)
    }
}

/// Reads the headers of a whole video elementary stream.
pub fn summary(es: &[u8]) -> VideoSummary {
    let mut s = VideoSummary::default();
    for (at, code) in start_codes(es) {
        let body = &es[at + 4..];
        match code {
            0xB3 if s.sequence.is_none() => s.sequence = SequenceHeader::parse(body).ok(),
            0xB8 => s.gops += 1,
            0x00 => {
                if let Ok(h) = PictureHeader::parse(body) {
                    s.pictures.push(h.picture_type);
                }
            }
            _ => {}
        }
    }
    s
}

/// Start codes that begin a new unit for [`VideoDecoder::push`]: picture,
/// sequence header, group of pictures, sequence end.
fn is_unit_start(code: u8) -> bool {
    matches!(code, 0x00 | 0xB3 | 0xB7 | 0xB8)
}

/// Decodes an MPEG-1 video elementary stream fed in pieces of any size.
#[derive(Default)]
pub struct VideoDecoder {
    buffer: Vec<u8>,
    sequence: Option<SequenceHeader>,
    /// The older and the newer reference picture.
    past: Option<Picture>,
    future: Option<Picture>,
    /// Whether `future` is still to be shown.
    future_pending: bool,
    /// B pictures are dropped after a GOP with `broken_link` until the
    /// next reference picture.
    broken_link: bool,
}

impl VideoDecoder {
    pub fn new() -> Self {
        Self::default()
    }

    /// The last sequence header seen.
    pub fn sequence(&self) -> Option<&SequenceHeader> {
        self.sequence.as_ref()
    }

    /// Adds stream bytes; returns the frames that became ready, in display
    /// order.
    pub fn push(&mut self, data: &[u8]) -> Result<Vec<Frame>, VideoError> {
        self.buffer.extend_from_slice(data);
        let mut out = Vec::new();
        loop {
            let (first, next) = {
                let mut units = start_codes(&self.buffer)
                    .filter(|&(_, c)| is_unit_start(c))
                    .map(|(at, _)| at);
                (units.next(), units.next())
            };
            let Some(first) = first else {
                // No unit started yet: keep a possible split start code.
                let keep = self.buffer.len().min(3);
                self.buffer.drain(..self.buffer.len() - keep);
                break;
            };
            let Some(next) = next else {
                self.buffer.drain(..first);
                break;
            };
            let unit = self.buffer[first..next].to_vec();
            self.buffer.drain(..next);
            if let Some(frame) = self.decode_unit(&unit)? {
                out.push(frame);
            }
        }
        Ok(out)
    }

    /// Decodes what is left and returns the remaining frames.
    pub fn finish(&mut self) -> Result<Vec<Frame>, VideoError> {
        let mut out = Vec::new();
        let rest = std::mem::take(&mut self.buffer);
        if let Some(at) = start_codes(&rest)
            .find(|&(_, c)| is_unit_start(c))
            .map(|s| s.0)
        {
            if let Some(frame) = self.decode_unit(&rest[at..])? {
                out.push(frame);
            }
        }
        if self.future_pending {
            self.future_pending = false;
            if let (Some(f), Some(seq)) = (&self.future, &self.sequence) {
                out.push(f.frame(seq.width as usize, seq.height as usize));
            }
        }
        Ok(out)
    }

    /// Decodes one unit that starts with a picture, sequence header, GOP
    /// or sequence end code.
    fn decode_unit(&mut self, unit: &[u8]) -> Result<Option<Frame>, VideoError> {
        match unit[3] {
            0xB3 => {
                let header = SequenceHeader::parse(&unit[4..])?;
                let resized = self
                    .sequence
                    .as_ref()
                    .is_some_and(|s| (s.width, s.height) != (header.width, header.height));
                if resized {
                    self.past = None;
                    self.future = None;
                    self.future_pending = false;
                }
                self.sequence = Some(header);
                Ok(None)
            }
            0xB8 => {
                // time_code (25 bits), closed_gop, broken_link.
                let mut b = Bits::new(&unit[4..]);
                b.skip(25);
                let closed = b.bit();
                let broken = b.bit();
                self.broken_link = broken && !closed;
                Ok(None)
            }
            0x00 => self.decode_picture(unit),
            _ => Ok(None),
        }
    }

    fn decode_picture(&mut self, unit: &[u8]) -> Result<Option<Frame>, VideoError> {
        let seq = self.sequence.as_ref().ok_or(VideoError::NoSequenceHeader)?;
        let header = PictureHeader::parse(&unit[4..])?;
        let width = (seq.width as usize).div_ceil(16) * 16;
        let height = (seq.height as usize).div_ceil(16) * 16;
        let (past, future) = match header.picture_type {
            PictureType::I => (None, None),
            PictureType::P => match &self.future {
                Some(f) => (Some(f), None),
                None => return Ok(None),
            },
            PictureType::B => match (&self.past, &self.future) {
                (Some(p), Some(f)) if !self.broken_link => (Some(p), Some(f)),
                _ => return Ok(None),
            },
        };
        let mut picture = Picture::new(
            width,
            height,
            header.picture_type,
            header.temporal_reference,
        );
        let mut ctx = Context {
            seq,
            header: &header,
            mb_width: width / 16,
            mb_height: height / 16,
            forward_ref: past,
            backward_ref: future,
            picture: &mut picture,
        };
        // Slices: start codes 0x01..=0xAF inside the unit.
        let slices: Vec<(usize, u8)> = start_codes(unit)
            .filter(|&(_, c)| (0x01..=0xAF).contains(&c))
            .collect();
        for (i, &(at, code)) in slices.iter().enumerate() {
            let end = slices.get(i + 1).map_or(unit.len(), |s| s.0);
            ctx.decode_slice(code, &unit[at + 4..end])?;
        }
        let (w, h) = (seq.width as usize, seq.height as usize);
        Ok(match header.picture_type {
            PictureType::B => Some(picture.frame(w, h)),
            _ => {
                self.broken_link = false;
                let shown = self
                    .future
                    .as_ref()
                    .filter(|_| self.future_pending)
                    .map(|f| f.frame(w, h));
                self.past = self.future.take();
                self.future = Some(picture);
                self.future_pending = true;
                shown
            }
        })
    }
}

/// What one picture's slices need.
struct Context<'a> {
    seq: &'a SequenceHeader,
    header: &'a PictureHeader,
    mb_width: usize,
    mb_height: usize,
    /// Reference for forward prediction (the previous anchor for P, the
    /// older anchor for B) and for backward prediction (B only).
    forward_ref: Option<&'a Picture>,
    backward_ref: Option<&'a Picture>,
    picture: &'a mut Picture,
}

/// Motion state that slices and macroblocks carry along.
#[derive(Default, Clone, Copy)]
struct Motion {
    /// Predictors in the coded units (full pel when `full_pel`).
    pmv_forward: [i32; 2],
    pmv_backward: [i32; 2],
    /// Directions of the last macroblock (for skipped ones in B).
    last_forward: bool,
    last_backward: bool,
}

impl Context<'_> {
    fn decode_slice(&mut self, code: u8, data: &[u8]) -> Result<(), VideoError> {
        let mut b = Bits::new(data);
        let mut qscale = b.read(5) as i32;
        while b.bit() {
            b.skip(8);
            if b.overrun() {
                return Err(VideoError::Truncated { slice: code, mb: 0 });
            }
        }
        let mb_count = self.mb_width * self.mb_height;
        let mut address = (usize::from(code) - 1) * self.mb_width;
        let mut first = true;
        let mut dc = [128i32; 3];
        let mut motion = Motion::default();
        let picture_type = self.header.picture_type;
        loop {
            // macroblock_address_increment
            let mut increment = 0usize;
            loop {
                let v = vlc::mb_address_increment()
                    .decode(&mut b)
                    .ok_or(VideoError::BadCode {
                        slice: code,
                        mb: address,
                        what: "macroblock address increment",
                    })?;
                match v {
                    vlc::MB_STUFFING => {}
                    vlc::MB_ESCAPE => increment += 33,
                    n => {
                        increment += usize::from(n);
                        break;
                    }
                }
                if b.overrun() {
                    return Err(VideoError::Truncated {
                        slice: code,
                        mb: address,
                    });
                }
            }
            if first {
                address += increment - 1;
                first = false;
            } else {
                for _ in 1..increment {
                    address += 1;
                    if address >= mb_count {
                        return Err(VideoError::MacroblockOutOfRange {
                            slice: code,
                            mb: address,
                        });
                    }
                    self.skipped(address, &mut motion);
                    dc = [128; 3];
                }
                address += 1;
            }
            if address >= mb_count {
                return Err(VideoError::MacroblockOutOfRange {
                    slice: code,
                    mb: address,
                });
            }

            let kind =
                vlc::mb_type(picture_type as u8 + 1)
                    .decode(&mut b)
                    .ok_or(VideoError::BadCode {
                        slice: code,
                        mb: address,
                        what: "macroblock type",
                    })?;
            if kind & QUANT != 0 {
                qscale = b.read(5) as i32;
            }
            let bad = |what| VideoError::BadCode {
                slice: code,
                mb: address,
                what,
            };
            let mut forward = None;
            let mut backward = None;
            if kind & FORWARD != 0 {
                let (full, f) = self.header.forward;
                for i in 0..2 {
                    motion.pmv_forward[i] = decode_motion(&mut b, f, motion.pmv_forward[i])
                        .ok_or_else(|| bad("motion vector"))?;
                }
                forward = Some(motion.pmv_forward.map(|v| v << u8::from(full)));
            }
            if kind & BACKWARD != 0 {
                let (full, f) = self.header.backward;
                for i in 0..2 {
                    motion.pmv_backward[i] = decode_motion(&mut b, f, motion.pmv_backward[i])
                        .ok_or_else(|| bad("motion vector"))?;
                }
                backward = Some(motion.pmv_backward.map(|v| v << u8::from(full)));
            }
            let intra = kind & INTRA != 0;
            let cbp = if kind & PATTERN != 0 {
                vlc::coded_block_pattern()
                    .decode(&mut b)
                    .ok_or_else(|| bad("coded block pattern"))?
            } else if intra {
                63
            } else {
                0
            };
            if qscale == 0 && (intra || cbp != 0) {
                return Err(bad("quantizer scale"));
            }

            let (mx, my) = (address % self.mb_width, address / self.mb_width);
            if intra {
                motion.pmv_forward = [0; 2];
                motion.pmv_backward = [0; 2];
                for block in 0..6 {
                    let mut coef = [0i16; 64];
                    self.decode_block(&mut b, &mut coef, true, block, &mut dc, qscale)
                        .map_err(|e| e.at(code, address))?;
                    idct::idct(&mut coef);
                    self.put_block(mx, my, block, &coef, false);
                }
            } else {
                dc = [128; 3];
                if picture_type == PictureType::P && forward.is_none() {
                    // P, no motion compensation: zero vector, predictor reset.
                    motion.pmv_forward = [0; 2];
                    forward = Some([0; 2]);
                }
                motion.last_forward = forward.is_some();
                motion.last_backward = backward.is_some();
                self.predict(mx, my, forward, backward);
                for block in 0..6 {
                    if cbp & (32 >> block) != 0 {
                        let mut coef = [0i16; 64];
                        self.decode_block(&mut b, &mut coef, false, block, &mut dc, qscale)
                            .map_err(|e| e.at(code, address))?;
                        idct::idct(&mut coef);
                        self.put_block(mx, my, block, &coef, true);
                    }
                }
            }
            if b.overrun() {
                return Err(VideoError::Truncated {
                    slice: code,
                    mb: address,
                });
            }
            // Only zero bits left (the stuffing before the next start code)
            // end the slice: a macroblock starts with a 1 in its first 11.
            let n = b.left().min(23) as u32;
            if n == 0 || b.peek(n) == 0 {
                return Ok(());
            }
        }
    }

    /// A skipped macroblock: P copies the reference with a zero vector, B
    /// repeats the previous macroblock's prediction.
    fn skipped(&mut self, address: usize, motion: &mut Motion) {
        let (mx, my) = (address % self.mb_width, address / self.mb_width);
        match self.header.picture_type {
            PictureType::P => {
                motion.pmv_forward = [0; 2];
                self.predict(mx, my, Some([0; 2]), None);
            }
            PictureType::B => {
                let full = |v: [i32; 2], full_pel: bool| v.map(|x| x << u8::from(full_pel));
                let forward = motion
                    .last_forward
                    .then(|| full(motion.pmv_forward, self.header.forward.0));
                let backward = motion
                    .last_backward
                    .then(|| full(motion.pmv_backward, self.header.backward.0));
                self.predict(mx, my, forward, backward);
            }
            PictureType::I => {}
        }
    }

    /// Reads one block's coefficients and dequantizes them into `coef`
    /// (natural order).
    fn decode_block(
        &self,
        b: &mut Bits,
        coef: &mut [i16; 64],
        intra: bool,
        block: usize,
        dc: &mut [i32; 3],
        qscale: i32,
    ) -> Result<(), BlockError> {
        let table = vlc::dct_coefficient();
        let mut i;
        if intra {
            let component = block.saturating_sub(3);
            let size = if block < 4 {
                vlc::dc_size_luma().decode(b)
            } else {
                vlc::dc_size_chroma().decode(b)
            }
            .ok_or(BlockError::BadCode("DC size"))?;
            let mut diff = 0;
            if size > 0 {
                let size = u32::from(size);
                diff = b.read(size) as i32;
                if diff < 1 << (size - 1) {
                    diff -= (1 << size) - 1;
                }
            }
            dc[component] += diff;
            coef[0] = (dc[component] * 8).clamp(-2048, 2047) as i16;
            i = 1;
        } else {
            i = 0;
        }
        let matrix = if intra {
            &self.seq.intra_matrix
        } else {
            &self.seq.non_intra_matrix
        };
        loop {
            let (run, mut level);
            if !intra && i == 0 && b.peek(1) == 1 {
                // dct_coeff_first: "1s" is run 0, level 1.
                b.skip(1);
                run = 0;
                level = 1;
                if b.bit() {
                    level = -1;
                }
            } else {
                let v = table
                    .decode(b)
                    .ok_or(BlockError::BadCode("DCT coefficient"))?;
                match v {
                    vlc::DCT_EOB => break,
                    vlc::DCT_ESCAPE => {
                        run = b.read(6) as usize;
                        level = match b.read(8) {
                            0 => b.read(8) as i32,
                            128 => b.read(8) as i32 - 256,
                            l => i32::from(l as u8 as i8),
                        };
                    }
                    _ => {
                        run = usize::from(v >> 8);
                        level = i32::from(v & 0xFF);
                        if b.bit() {
                            level = -level;
                        }
                    }
                }
            }
            if b.overrun() {
                return Err(BlockError::Truncated);
            }
            i += run;
            if i > 63 {
                return Err(BlockError::TooMany);
            }
            let natural = ZIGZAG[i];
            let w = i32::from(matrix[natural]);
            let mut value = if intra {
                (2 * level * qscale * w) / 16
            } else {
                ((2 * level + level.signum()) * qscale * w) / 16
            };
            // Mismatch control: make the value odd, towards zero.
            if value & 1 == 0 {
                value -= value.signum();
            }
            coef[natural] = value.clamp(-2048, 2047) as i16;
            i += 1;
        }
        Ok(())
    }

    /// Writes (or adds, for predicted macroblocks) one 8×8 block.
    fn put_block(&mut self, mx: usize, my: usize, block: usize, coef: &[i16; 64], add: bool) {
        let (plane, stride, x, y) = match block {
            0..=3 => (
                &mut self.picture.y,
                self.picture.width,
                mx * 16 + (block & 1) * 8,
                my * 16 + (block >> 1) * 8,
            ),
            4 => (&mut self.picture.cb, self.picture.width / 2, mx * 8, my * 8),
            _ => (&mut self.picture.cr, self.picture.width / 2, mx * 8, my * 8),
        };
        for (r, row) in coef.chunks_exact(8).enumerate() {
            let line = &mut plane[(y + r) * stride + x..][..8];
            for (p, &c) in line.iter_mut().zip(row) {
                let base = if add { i32::from(*p) } else { 0 };
                *p = (base + i32::from(c)).clamp(0, 255) as u8;
            }
        }
    }

    /// Forms the prediction of macroblock (`mx`, `my`) from the given
    /// vectors (half-pel units); with both, their rounded average.
    fn predict(
        &mut self,
        mx: usize,
        my: usize,
        forward: Option<[i32; 2]>,
        backward: Option<[i32; 2]>,
    ) {
        let sources = [
            forward.zip(self.forward_ref),
            backward.zip(self.backward_ref),
        ];
        for component in 0..3 {
            let size = if component == 0 { 16 } else { 8 };
            let mut acc = [[0u8; 16]; 16];
            let mut count = 0;
            for (vector, reference) in sources.iter().flatten() {
                let mut pred = [[0u8; 16]; 16];
                let (vx, vy) = if component == 0 {
                    (vector[0], vector[1])
                } else {
                    // Chroma: half the vector, truncated towards zero.
                    (vector[0] / 2, vector[1] / 2)
                };
                let (src, w, h) = reference.plane(component);
                let x = (mx * size) as i32 + (vx >> 1);
                let y = (my * size) as i32 + (vy >> 1);
                fetch(src, w, h, x, y, vx & 1 != 0, vy & 1 != 0, size, &mut pred);
                if count == 0 {
                    acc = pred;
                } else {
                    for (a, p) in acc.iter_mut().zip(&pred) {
                        for (a, &p) in a.iter_mut().zip(p) {
                            *a = ((u16::from(*a) + u16::from(p) + 1) >> 1) as u8;
                        }
                    }
                }
                count += 1;
            }
            if count == 0 {
                continue;
            }
            let (plane, stride) = match component {
                0 => (&mut self.picture.y, self.picture.width),
                1 => (&mut self.picture.cb, self.picture.width / 2),
                _ => (&mut self.picture.cr, self.picture.width / 2),
            };
            for (r, row) in acc.iter().take(size).enumerate() {
                let at = (my * size + r) * stride + mx * size;
                plane[at..at + size].copy_from_slice(&row[..size]);
            }
        }
    }
}

/// Copies a `size × size` block at (`x`, `y`) of a plane, with half-pel
/// interpolation; coordinates outside the plane repeat its edge.
#[allow(clippy::too_many_arguments)]
fn fetch(
    src: &[u8],
    w: usize,
    h: usize,
    x: i32,
    y: i32,
    half_x: bool,
    half_y: bool,
    size: usize,
    out: &mut [[u8; 16]; 16],
) {
    let at = |px: i32, py: i32| -> u32 {
        let px = px.clamp(0, w as i32 - 1) as usize;
        let py = py.clamp(0, h as i32 - 1) as usize;
        u32::from(src[py * w + px])
    };
    for (r, row) in out.iter_mut().take(size).enumerate() {
        for (c, p) in row.iter_mut().take(size).enumerate() {
            let (px, py) = (x + c as i32, y + r as i32);
            let v = match (half_x, half_y) {
                (false, false) => at(px, py),
                (true, false) => (at(px, py) + at(px + 1, py) + 1) >> 1,
                (false, true) => (at(px, py) + at(px, py + 1) + 1) >> 1,
                (true, true) => {
                    (at(px, py) + at(px + 1, py) + at(px, py + 1) + at(px + 1, py + 1) + 2) >> 2
                }
            };
            *p = v as u8;
        }
    }
}

/// One motion vector component: `motion_code`, sign, `motion_r`, added to
/// the predictor and wrapped into range.
fn decode_motion(b: &mut Bits, f_code: u8, predictor: i32) -> Option<i32> {
    let code = i32::from(vlc::motion_code().decode(b)?);
    if code == 0 {
        return Some(predictor);
    }
    let negative = b.bit();
    let shift = u32::from(f_code - 1);
    let mut delta = code;
    if shift > 0 {
        delta = ((delta - 1) << shift | b.read(shift) as i32) + 1;
    }
    if negative {
        delta = -delta;
    }
    // Wrap into [-16f, 16f - 1].
    let bits = 5 + shift;
    let v = predictor + delta;
    Some((v << (32 - bits)) >> (32 - bits))
}

enum BlockError {
    BadCode(&'static str),
    TooMany,
    Truncated,
}

impl BlockError {
    fn at(self, slice: u8, mb: usize) -> VideoError {
        match self {
            BlockError::BadCode(what) => VideoError::BadCode { slice, mb, what },
            BlockError::TooMany => VideoError::TooManyCoefficients { slice, mb },
            BlockError::Truncated => VideoError::Truncated { slice, mb },
        }
    }
}

/// A 16×16 stream of one grey I picture, built bit by bit: for tests and
/// as a seed for fuzzing.
#[doc(hidden)]
pub fn tiny_stream() -> Vec<u8> {
    let mut bits = String::new();
    // Sequence header: 16×16, aspect 1, 30 fps, bit rate 1, marker, VBV 1,
    // not constrained, default matrices.
    bits += "000000000000000000000001 10110011";
    bits += "000000010000 000000010000 0001 0101 000000000000000001 1 0000000001 0 0 0";
    // Picture header: temporal reference 0, I, vbv_delay, no extra.
    bits += "000000000000000000000001 00000000";
    bits += "0000000000 001 1111111111111111 0";
    bits += "00"; // pad to a byte
    // Slice 1: quantizer 1, no extra; one intra macroblock.
    bits += "000000000000000000000001 00000001";
    bits += "00001 0 1 1";
    bits += &"100 10 ".repeat(4); // luma: DC size 0, end of block
    bits += &"00 10 ".repeat(2); // chroma
    let mut out = Vec::new();
    let digits: Vec<u8> = bits.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    for chunk in digits.chunks(8) {
        let mut byte = 0u8;
        for (i, &d) in chunk.iter().enumerate() {
            byte |= u8::from(d == b'1') << (7 - i);
        }
        out.push(byte);
    }
    out.extend_from_slice(&[0, 0, 1, 0xB7]); // sequence end
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_a_tiny_grey_picture() {
        let mut d = VideoDecoder::new();
        let mut frames = d.push(&tiny_stream()).unwrap();
        frames.extend(d.finish().unwrap());
        assert_eq!(frames.len(), 1);
        let f = &frames[0];
        assert_eq!(
            (f.width, f.height, f.picture_type),
            (16, 16, PictureType::I)
        );
        assert!(f.y.iter().chain(&f.u).chain(&f.v).all(|&p| p == 128));
    }

    #[test]
    fn motion_vectors_wrap_into_range() {
        // f_code 1: code 1 positive from 15 wraps to -16.
        let mut b = Bits::new(&[0b0100_0000]);
        assert_eq!(decode_motion(&mut b, 1, 15), Some(-16));
        // f_code 2: code 2, negative, r = 1 → -(1·2 + 1 + 1) = -4.
        let mut b = Bits::new(&[0b0011_1000]);
        assert_eq!(decode_motion(&mut b, 2, 0), Some(-4));
    }

    #[test]
    fn rgba_of_grey_is_grey() {
        let frame = Frame {
            width: 4,
            height: 2,
            y: vec![126; 8],
            u: vec![128; 2],
            v: vec![128; 2],
            picture_type: PictureType::I,
            temporal_reference: 0,
        };
        let rgba = frame.to_rgba();
        assert!(rgba.chunks(4).all(|p| p == [128, 128, 128, 255]));
    }
}
