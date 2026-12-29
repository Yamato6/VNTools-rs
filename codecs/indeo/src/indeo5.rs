//! Intel Indeo Video 5 (`IV50`) decoder.
//!
//! A frame is a picture header (with a GOP header on key frames), then
//! three planes (Y, V, U) of one or more bands each. A band is split into
//! tiles, a tile into macroblocks, and a macroblock into 1 or 4 blocks
//! that are coded as run/value symbols with a Huffman code, dequantized
//! and put through an inverse slant transform. Pixels are kept as signed
//! values around 128.
//!
//! Inter frames predict each macroblock from the reference picture (the
//! last key or inter frame) with a motion vector, then add the coded
//! residual.
//!
//! Supported: key, inter and repeated (null) frames of non-scalable
//! streams, which is what the visual novel movies use. Scalable (wavelet)
//! streams and their frames with a second reference return
//! [`DecodeError::Unsupported`].

use crate::bits::Bits;
use crate::motion;
use crate::tables::{self, Quant};
use crate::transform;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DecodeError {
    #[error("the frame is truncated")]
    Truncated,
    #[error("not an Indeo 5 frame")]
    NotIndeo5,
    #[error("invalid Indeo 5 frame: {0}")]
    Invalid(&'static str),
    #[error("Indeo 5 feature not supported yet: {0}")]
    Unsupported(&'static str),
    #[error("the stream does not start with a key frame")]
    NoKeyFrame,
}

type Result<T> = std::result::Result<T, DecodeError>;

/// A picture in YUV 4:1:0: the chroma planes have a quarter of the width
/// and height (rounded up).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub y: Vec<u8>,
    pub u: Vec<u8>,
    pub v: Vec<u8>,
}

impl Frame {
    pub fn chroma_width(&self) -> usize {
        self.width.div_ceil(4)
    }

    pub fn chroma_height(&self) -> usize {
        self.height.div_ceil(4)
    }

    /// The picture as RGBA, chroma interpolated (BT.601, video range).
    pub fn to_rgba(&self) -> Vec<u8> {
        let mut out = vec![0; self.width * self.height * 4];
        self.write_rgba(&mut out);
        out
    }

    /// Like [`Frame::to_rgba`] into `out` (`width × height × 4` bytes).
    pub fn write_rgba(&self, out: &mut [u8]) {
        let (cw, ch) = (self.chroma_width(), self.chroma_height());
        // Chroma sample k is centred on luma 4k + 1.5; positions in 1/8.
        let taps = |n: usize, len: usize| -> Vec<(usize, usize, i32)> {
            (0..n)
                .map(|x| {
                    let p = 2 * x as i32 - 3;
                    let i = p.div_euclid(8);
                    let f = p.rem_euclid(8);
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
                let top = at(x0, y0) * (8 - fx) + at(x1, y0) * fx;
                let bottom = at(x0, y1) * (8 - fx) + at(x1, y1) * fx;
                (top * (8 - fy) + bottom * fy + 32) >> 6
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

/// Huffman code given by its rows: row `i` is `i` one bits, a zero (not
/// on the last row) and `rows[i]` bits of index, most significant first.
#[derive(Debug, Clone)]
struct Codebook {
    rows: Vec<u8>,
    /// First symbol of each row.
    base: Vec<u32>,
}

impl Codebook {
    fn new(rows: &[u8]) -> Self {
        let mut base = Vec::with_capacity(rows.len());
        let mut next = 0;
        for &x in rows {
            base.push(next);
            next += 1 << x;
        }
        Self {
            rows: rows.to_vec(),
            base,
        }
    }

    fn decode(&self, b: &mut Bits) -> Result<u32> {
        let last = self.rows.len() - 1;
        let mut i = 0;
        while i < last && b.bit()? == 1 {
            i += 1;
        }
        let x = self.rows[i];
        if last == 0 && x == 0 {
            // A single one-symbol row still takes a bit.
            b.bit()?;
            return Ok(0);
        }
        let mut j = 0;
        for _ in 0..x {
            j = (j << 1) | b.bit()?;
        }
        let sym = self.base[i] + j;
        if sym >= 256 {
            return Err(DecodeError::Invalid("code past the last symbol"));
        }
        Ok(sym)
    }

    /// A codebook from the stream: the default one, one of the
    /// predefined ones or explicit rows.
    fn read(b: &mut Bits, coded: bool, predefined: &[&[u8]; 8]) -> Result<Self> {
        if !coded {
            return Ok(Self::new(predefined[7]));
        }
        let sel = b.read(3)? as usize;
        if sel != 7 {
            return Ok(Self::new(predefined[sel]));
        }
        let n = b.read(4)?;
        if n == 0 {
            return Err(DecodeError::Invalid("empty Huffman codebook"));
        }
        let rows = (0..n)
            .map(|_| b.read(4).map(|x| x as u8))
            .collect::<Result<Vec<_>>>()?;
        Ok(Self::new(&rows))
    }
}

/// `0, 1, -1, 2, -2, …` from `0, 1, 2, 3, 4, …`.
fn to_signed(v: u32) -> i32 {
    let half = (v >> 1) as i32;
    if v & 1 == 1 { half + 1 } else { -half }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct BandConf {
    halfpel: bool,
    mb_size: usize,
    blk_size: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Config {
    width: usize,
    height: usize,
    /// 0: one tile per band.
    tile_size: usize,
    luma: Vec<BandConf>,
    chroma: Vec<BandConf>,
}

#[derive(Debug, Clone, Copy, Default)]
struct Mb {
    /// Offset of its top left pixel in the band buffer.
    offs: usize,
    intra: bool,
    cbp: u32,
    /// Quantizer delta, already limited so that the band quantizer plus
    /// it stays in 0–23 (what the bands that inherit it see).
    q_delta: i32,
    /// Motion vector of an inter macroblock, in half pixels when the band
    /// has half-pixel motion, else in pixels.
    mv_x: i32,
    mv_y: i32,
}

#[derive(Debug, Clone)]
struct Tile {
    mbs: Vec<Mb>,
}

#[derive(Debug, Clone)]
struct Band {
    conf: BandConf,
    width: usize,
    height: usize,
    pitch: usize,
    buf: Vec<i16>,
    /// The picture that inter frames predict from.
    reference: Vec<i16>,
    tiles: Vec<Tile>,
    quant: &'static Quant,
}

impl Band {
    fn new(
        conf: BandConf,
        width: usize,
        height: usize,
        tile: (usize, usize),
        quant: &'static Quant,
    ) -> Self {
        let pitch = width.next_multiple_of(conf.mb_size);
        let rows = height.next_multiple_of(conf.mb_size);
        let mut tiles = Vec::new();
        for ty in (0..height).step_by(tile.1.max(1)) {
            for tx in (0..width).step_by(tile.0.max(1)) {
                let (tw, th) = (tile.0.min(width - tx), tile.1.min(height - ty));
                let mut mbs = Vec::new();
                for y in (ty..ty + th).step_by(conf.mb_size) {
                    for x in (tx..tx + tw).step_by(conf.mb_size) {
                        mbs.push(Mb {
                            offs: y * pitch + x,
                            ..Mb::default()
                        });
                    }
                }
                tiles.push(Tile { mbs });
            }
        }
        Self {
            conf,
            width,
            height,
            pitch,
            buf: vec![0; pitch * rows],
            reference: vec![0; pitch * rows],
            tiles,
            quant,
        }
    }
}

/// Frame types of the picture header.
const INTRA: u32 = 0;
/// Predicted from the reference picture, then the new reference.
const INTER: u32 = 1;
/// Predicted from a second reference (scalable streams).
const INTER_SCALABLE: u32 = 2;
/// Predicted from the reference picture, which it leaves as it is.
const INTER_NOREF: u32 = 3;
const NULL: u32 = 4;

/// Decodes the frames of one Indeo 5 stream, in order.
#[derive(Debug, Default)]
pub struct Decoder {
    config: Option<Config>,
    /// Bands of the Y, V and U planes.
    planes: Vec<Vec<Band>>,
    frame: Frame,
    decoded: bool,
    /// Whether the bands hold a reference picture for inter frames.
    has_reference: bool,
}

impl Decoder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Decodes one packet. An empty packet repeats the last frame.
    pub fn decode(&mut self, data: &[u8]) -> Result<&Frame> {
        if data.is_empty() {
            return self.last();
        }
        let mut b = Bits::new(data);
        if b.read(5)? != 0x1f {
            return Err(DecodeError::NotIndeo5);
        }
        let frame_type = b.read(3)?;
        if !matches!(
            frame_type,
            INTRA | INTER | INTER_SCALABLE | INTER_NOREF | NULL
        ) {
            return Err(DecodeError::Invalid("unknown frame type"));
        }
        let _frame_num = b.read(8)?;
        if frame_type == INTRA {
            self.read_gop(&mut b)?;
        }
        if self.config.is_none() {
            return Err(DecodeError::NoKeyFrame);
        }
        if frame_type == NULL {
            return self.last();
        }
        if frame_type == INTER_SCALABLE {
            return Err(DecodeError::Unsupported("frames with a second reference"));
        }
        let intra = frame_type == INTRA;
        if !intra && !self.has_reference {
            return Err(DecodeError::NoKeyFrame);
        }

        let flags = b.read(8)?;
        if flags & 0x01 != 0 {
            let _header_size = b.read(24)?;
        }
        if flags & 0x10 != 0 {
            let _checksum = b.read(16)?;
        }
        if flags & 0x20 != 0 {
            skip_extension(&mut b)?;
        }
        let mb_huff = Codebook::read(&mut b, flags & 0x40 != 0, &tables::MB_HUFF)?;
        b.skip(3)?;
        b.align();

        let frame = FrameInfo {
            flags,
            intra,
            mb_huff,
            first_mb_size: self.planes[0][0].conf.mb_size,
        };
        if !intra {
            // What a tile leaves out is the same as in the reference.
            for band in self.planes.iter_mut().flatten() {
                band.buf.copy_from_slice(&band.reference);
            }
        }
        let mut reference: Vec<Vec<Mb>> = Vec::new();
        for p in 0..self.planes.len() {
            for i in 0..self.planes[p].len() {
                let first = p == 0 && i == 0;
                let refs = (!first).then_some(reference.as_slice());
                decode_band(&mut b, &mut self.planes[p][i], first, refs, &frame)?;
                if first {
                    reference = self.planes[0][0]
                        .tiles
                        .iter()
                        .map(|t| t.mbs.clone())
                        .collect();
                }
            }
        }
        // Frames other than INTER_NOREF become the new reference.
        if frame_type != INTER_NOREF {
            for band in self.planes.iter_mut().flatten() {
                band.reference.copy_from_slice(&band.buf);
            }
            self.has_reference = true;
        }
        self.output();
        self.decoded = true;
        Ok(&self.frame)
    }

    fn last(&self) -> Result<&Frame> {
        if self.decoded {
            Ok(&self.frame)
        } else {
            Err(DecodeError::NoKeyFrame)
        }
    }

    fn read_gop(&mut self, b: &mut Bits) -> Result<()> {
        let flags = b.read(8)?;
        if flags & 0x01 != 0 {
            let _header_size = b.read(16)?;
        }
        if flags & 0x20 != 0 {
            let _lock_word = b.read(32)?;
        }
        let tile_size = if flags & 0x40 != 0 {
            64usize << b.read(2)?
        } else {
            0
        };
        if tile_size > 256 {
            return Err(DecodeError::Invalid("tile size"));
        }
        let luma_bands = b.read(2)? as usize * 3 + 1;
        let chroma_bands = b.read(1)? as usize * 3 + 1;
        let size = b.read(4)? as usize;
        let (width, height) = if size == 15 {
            let height = b.read(13)? as usize;
            let width = b.read(13)? as usize;
            (width, height)
        } else {
            let (w, h) = tables::PIC_SIZES[size];
            (usize::from(w), usize::from(h))
        };
        if width == 0 || height == 0 {
            return Err(DecodeError::Invalid("picture size"));
        }
        if flags & 0x02 != 0 {
            return Err(DecodeError::Unsupported("YV12 pictures"));
        }
        let mut planes = [Vec::new(), Vec::new()];
        for (p, bands) in [luma_bands, chroma_bands].into_iter().enumerate() {
            for _ in 0..bands {
                let halfpel = b.bit()? == 1;
                let wide = b.bit()? == 0;
                let blk_size = 8 >> b.read(1)?;
                let mb_size = blk_size << usize::from(wide);
                if p == 0 && blk_size == 4 {
                    return Err(DecodeError::Unsupported("4x4 luma blocks"));
                }
                if b.bit()? == 1 {
                    return Err(DecodeError::Unsupported("extended transform info"));
                }
                if b.read(2)? != 0 {
                    return Err(DecodeError::Invalid("band end marker"));
                }
                planes[p].push(BandConf {
                    halfpel,
                    mb_size,
                    blk_size,
                });
            }
        }
        if flags & 0x08 != 0 {
            if b.read(3)? != 0 {
                return Err(DecodeError::Invalid("alignment bits"));
            }
            if b.bit()? == 1 {
                let _transparency = b.read(24)?;
            }
        }
        b.align();
        b.skip(23)?;
        if b.bit()? == 1 {
            while b.read(16)? & 0x8000 != 0 {}
        }
        b.align();

        let [luma, chroma] = planes;
        let config = Config {
            width,
            height,
            tile_size,
            luma,
            chroma,
        };
        if self.config.as_ref() != Some(&config) {
            self.setup(&config)?;
            self.config = Some(config);
            self.decoded = false;
            self.has_reference = false;
        }
        Ok(())
    }

    fn setup(&mut self, config: &Config) -> Result<()> {
        if config.luma.len() != 1 || config.chroma.len() != 1 {
            return Err(DecodeError::Unsupported("scalable streams"));
        }
        let (w, h) = (config.width, config.height);
        let (cw, ch) = (w.div_ceil(4), h.div_ceil(4));
        let tile = |plane_w: usize, plane_h: usize, chroma: bool| match config.tile_size {
            0 => (plane_w, plane_h),
            t if chroma => (t.div_ceil(4), t.div_ceil(4)),
            t => (t, t),
        };
        let luma = config.luma[0];
        if luma.blk_size != 8 {
            return Err(DecodeError::Invalid("luma transform size"));
        }
        let chroma = config.chroma[0];
        if chroma.blk_size != 4 {
            return Err(DecodeError::Invalid("chroma transform size"));
        }
        self.planes = vec![
            vec![Band::new(
                luma,
                w,
                h,
                tile(w, h, false),
                &tables::QUANT_8X8[0],
            )],
            vec![Band::new(
                chroma,
                cw,
                ch,
                tile(cw, ch, true),
                &tables::QUANT_4X4,
            )],
            vec![Band::new(
                chroma,
                cw,
                ch,
                tile(cw, ch, true),
                &tables::QUANT_4X4,
            )],
        ];
        let mbs = |p: usize| {
            self.planes[p][0]
                .tiles
                .iter()
                .map(|t| t.mbs.len())
                .collect::<Vec<_>>()
        };
        if mbs(1) != mbs(0) {
            return Err(DecodeError::Unsupported(
                "chroma macroblocks not matching luma",
            ));
        }
        self.frame = Frame {
            width: w,
            height: h,
            y: vec![0; w * h],
            u: vec![0; cw * ch],
            v: vec![0; cw * ch],
        };
        Ok(())
    }

    /// Copies the band buffers to the frame, back to 0–255.
    fn output(&mut self) {
        let [y, v, u] = [0, 1, 2].map(|p| &self.planes[p][0]);
        for (band, out) in [
            (y, &mut self.frame.y),
            (u, &mut self.frame.u),
            (v, &mut self.frame.v),
        ] {
            for row in 0..band.height {
                let src = &band.buf[row * band.pitch..][..band.width];
                let dst = &mut out[row * band.width..][..band.width];
                for (d, &s) in dst.iter_mut().zip(src) {
                    *d = (i32::from(s) + 128).clamp(0, 255) as u8;
                }
            }
        }
    }
}

/// What the picture header says for all bands.
struct FrameInfo {
    flags: u32,
    intra: bool,
    mb_huff: Codebook,
    /// Macroblock size of the first band, whose macroblocks the others
    /// inherit from.
    first_mb_size: usize,
}

fn skip_extension(b: &mut Bits) -> Result<()> {
    loop {
        let len = b.read(8)? as usize;
        if len == 0 {
            return Ok(());
        }
        b.skip(len * 8)?;
    }
}

/// The run/value map of a band, after its corrections.
struct RvMap {
    eob: u32,
    esc: u32,
    run: [u8; 256],
    val: [i16; 256],
}

fn decode_band(
    b: &mut Bits,
    band: &mut Band,
    first: bool,
    reference: Option<&[Vec<Mb>]>,
    frame: &FrameInfo,
) -> Result<()> {
    let flags = b.read(8)?;
    if flags & 0x01 != 0 {
        return Err(DecodeError::Invalid("empty band"));
    }
    if frame.flags & 0x80 != 0 {
        let _data_size = b.read(24)?;
    }
    let inherit_mv = flags & 0x02 != 0;
    let qdelta_present = flags & 0x04 != 0;
    let inherit_qdelta = flags & 0x08 != 0 || !qdelta_present;
    let mut corrections = Vec::new();
    if flags & 0x10 != 0 {
        let n = b.read(8)?;
        if n > 61 {
            return Err(DecodeError::Invalid("too many run/value corrections"));
        }
        for _ in 0..n {
            corrections.push((b.read(8)? as usize, b.read(8)? as usize));
        }
    }
    let rv_sel = if flags & 0x40 != 0 {
        b.read(3)? as usize
    } else {
        8
    };
    let blk_huff = Codebook::read(b, flags & 0x80 != 0, &tables::BLK_HUFF)?;
    if b.bit()? == 1 {
        let _checksum = b.read(16)?;
    }
    let glob_quant = b.read(5)? as i32;
    if flags & 0x20 != 0 {
        b.align();
        skip_extension(b)?;
    }
    b.align();

    let table = &tables::RV_MAPS[rv_sel];
    let mut rv = RvMap {
        eob: u32::from(table.eob),
        esc: u32::from(table.esc),
        run: table.run,
        val: table.val,
    };
    for &(i, j) in &corrections {
        rv.run.swap(i, j);
        rv.val.swap(i, j);
        for sym in [&mut rv.eob, &mut rv.esc] {
            if *sym == i as u32 {
                *sym = j as u32;
            } else if *sym == j as u32 {
                *sym = i as u32;
            }
        }
    }

    let ctx = BandCtx {
        first,
        inherit_mv,
        qdelta_present,
        inherit_qdelta,
        glob_quant,
        blk_huff,
        rv,
    };
    for t in 0..band.tiles.len() {
        let start = b.position();
        if b.bit()? == 1 {
            // Empty tile: same as in the previous frame.
            continue;
        }
        let size = tile_size(b)?;
        if size == 0 {
            return Err(DecodeError::Invalid("tile without data"));
        }
        let refs = reference.map(|r| r.get(t).map(Vec::as_slice).unwrap_or(&[]));
        read_mb_info(b, band, t, refs, &ctx, frame)?;
        decode_blocks(b, band, t, &ctx)?;
        if (b.position() - start) / 8 != size {
            return Err(DecodeError::Invalid("tile size mismatch"));
        }
    }
    b.align();
    Ok(())
}

struct BandCtx {
    first: bool,
    inherit_mv: bool,
    qdelta_present: bool,
    inherit_qdelta: bool,
    glob_quant: i32,
    blk_huff: Codebook,
    rv: RvMap,
}

fn tile_size(b: &mut Bits) -> Result<usize> {
    let mut len = 0;
    if b.bit()? == 1 {
        len = b.read(8)? as usize;
        if len == 255 {
            len = b.read(24)? as usize;
        }
    }
    b.align();
    Ok(len)
}

fn read_mb_info(
    b: &mut Bits,
    band: &mut Band,
    t: usize,
    reference: Option<&[Mb]>,
    ctx: &BandCtx,
    frame: &FrameInfo,
) -> Result<()> {
    if reference.is_none() && ((ctx.qdelta_present && ctx.inherit_qdelta) || ctx.inherit_mv) {
        return Err(DecodeError::Invalid("inheritance in the first band"));
    }
    let blocks = if band.conf.mb_size != band.conf.blk_size {
        4
    } else {
        1
    };
    // Inherited motion vectors are scaled by the ratio of the macroblock
    // sizes (the first band's are the largest).
    let mv_shift = match reference {
        Some(_) => frame
            .first_mb_size
            .trailing_zeros()
            .saturating_sub(band.conf.mb_size.trailing_zeros()),
        None => 0,
    };
    let delta_always = ctx.first && frame.flags & 0x08 != 0;
    let read_delta = ctx.qdelta_present && !ctx.inherit_qdelta;
    // Motion vectors are coded as differences from the last one coded in
    // the tile.
    let (mut mv_x, mut mv_y) = (0, 0);
    for (k, mb) in band.tiles[t].mbs.iter_mut().enumerate() {
        let parent = reference.and_then(|r| r.get(k)).copied();
        if reference.is_some() && parent.is_none() {
            return Err(DecodeError::Invalid(
                "macroblocks not matching the first band",
            ));
        }
        let inherit = parent.filter(|_| ctx.inherit_mv);
        let mut q_delta = 0;
        if b.bit()? == 1 {
            // Empty: no coefficients, predicted from the reference.
            if frame.intra {
                return Err(DecodeError::Invalid("empty macroblock in a key frame"));
            }
            mb.cbp = 0;
            mb.intra = false;
            (mb.mv_x, mb.mv_y) = (0, 0);
            if read_delta && delta_always {
                q_delta = to_signed(frame.mb_huff.decode(b)?);
            }
            if let Some(p) = inherit {
                mb.intra = p.intra;
                (mb.mv_x, mb.mv_y) = (scale_mv(p.mv_x, mv_shift), scale_mv(p.mv_y, mv_shift));
                if ctx.qdelta_present && ctx.inherit_qdelta {
                    q_delta = p.q_delta;
                }
            }
        } else {
            mb.intra = match inherit {
                Some(p) => p.intra,
                None if frame.intra => true,
                None => b.bit()? == 0,
            };
            mb.cbp = b.read(blocks)?;
            if ctx.qdelta_present {
                if ctx.inherit_qdelta {
                    if let Some(p) = parent {
                        q_delta = p.q_delta;
                    }
                } else if mb.cbp != 0 || delta_always {
                    q_delta = to_signed(frame.mb_huff.decode(b)?);
                }
            }
            (mb.mv_x, mb.mv_y) = (0, 0);
            if !mb.intra {
                if let Some(p) = inherit {
                    (mb.mv_x, mb.mv_y) = (scale_mv(p.mv_x, mv_shift), scale_mv(p.mv_y, mv_shift));
                } else {
                    mv_y += to_signed(frame.mb_huff.decode(b)?);
                    mv_x += to_signed(frame.mb_huff.decode(b)?);
                    (mb.mv_x, mb.mv_y) = (mv_x, mv_y);
                }
            }
        }
        mb.q_delta = (ctx.glob_quant + q_delta).clamp(0, 23) - ctx.glob_quant;
    }
    b.align();
    Ok(())
}

/// A motion vector of the first band for a band with macroblocks
/// `1 << shift` times smaller, rounded away from zero.
fn scale_mv(mv: i32, shift: u32) -> i32 {
    if shift == 0 {
        mv
    } else {
        (mv + i32::from(mv > 0) + shift as i32 - 1) >> shift
    }
}

fn decode_blocks(b: &mut Bits, band: &mut Band, t: usize, ctx: &BandCtx) -> Result<()> {
    let blk = band.conf.blk_size;
    let blocks = if band.conf.mb_size != blk { 4 } else { 1 };
    let pitch = band.pitch;
    let rows = band.buf.len() / pitch;
    let mut prev_dc = 0i32;
    let mut residual = [0i16; 64];
    for k in 0..band.tiles[t].mbs.len() {
        let mb = band.tiles[t].mbs[k];
        let q = (ctx.glob_quant + mb.q_delta).clamp(0, 23) as usize;
        let scale = if mb.intra {
            band.quant.intra_scale
        } else {
            band.quant.inter_scale
        };
        let quant = u32::from(scale[q]);
        let (dx, dy, half_x, half_y) = if band.conf.halfpel {
            (mb.mv_x >> 1, mb.mv_y >> 1, mb.mv_x & 1, mb.mv_y & 1)
        } else {
            (mb.mv_x, mb.mv_y, 0, 0)
        };
        let mut offs = mb.offs;
        let mut cbp = mb.cbp;
        for n in 0..blocks {
            if n & 1 == 1 {
                offs += blk;
            } else if n == 2 {
                offs = offs - blk + blk * pitch;
            }
            let coded = cbp & 1 == 1;
            cbp >>= 1;
            if mb.intra {
                let out = &mut band.buf[offs..];
                if coded {
                    decode_block(
                        b,
                        band.quant,
                        blk,
                        true,
                        quant,
                        &mut prev_dc,
                        ctx,
                        out,
                        pitch,
                    )?;
                } else {
                    transform::dc_only(prev_dc, out, pitch, blk);
                }
                continue;
            }
            if coded {
                decode_block(
                    b,
                    band.quant,
                    blk,
                    false,
                    quant,
                    &mut prev_dc,
                    ctx,
                    &mut residual,
                    blk,
                )?;
            } else {
                residual = [0; 64];
            }
            // Where the block comes from in the reference.
            let x = (offs % pitch) as i32 + dx;
            let y = (offs / pitch) as i32 + dy;
            let fits = |at: i32, len: usize, extra: i32, end: usize| {
                at >= 0 && at as usize + len + extra as usize <= end
            };
            if !fits(x, blk, half_x, pitch) || !fits(y, blk, half_y, rows) {
                return Err(DecodeError::Invalid("motion vector out of the picture"));
            }
            let src = y as usize * pitch + x as usize;
            motion::predict(
                &band.reference[src..],
                pitch,
                (half_x == 1, half_y == 1),
                &residual,
                &mut band.buf[offs..],
                blk,
            );
        }
    }
    b.align();
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn decode_block(
    b: &mut Bits,
    tables: &Quant,
    blk: usize,
    intra: bool,
    quant: u32,
    prev_dc: &mut i32,
    ctx: &BandCtx,
    out: &mut [i16],
    pitch: usize,
) -> Result<()> {
    let count = (blk * blk) as i32;
    let (scan, base): (&[u8], &[u16]) = match (blk, intra) {
        (8, true) => (&tables::ZIGZAG_8X8, tables.intra_base),
        (8, false) => (&tables::ZIGZAG_8X8, tables.inter_base),
        (_, true) => (&tables::ZIGZAG_4X4, tables.intra_base),
        (_, false) => (&tables::ZIGZAG_4X4, tables.inter_base),
    };
    let rv = &ctx.rv;
    let mut coeffs = [0i32; 64];
    let mut columns = [false; 8];
    let mut pos: i32 = -1;
    loop {
        let sym = ctx.blk_huff.decode(b)?;
        if sym == rv.eob {
            break;
        }
        let (run, val) = if sym == rv.esc {
            let run = ctx.blk_huff.decode(b)? as i32 + 1;
            let lo = ctx.blk_huff.decode(b)?;
            let hi = ctx.blk_huff.decode(b)?;
            (run, to_signed((hi << 6) | lo))
        } else {
            (
                i32::from(rv.run[sym as usize]),
                i32::from(rv.val[sym as usize]),
            )
        };
        pos += run;
        if !(0..count).contains(&pos) {
            return Err(DecodeError::Invalid("block runs past its end"));
        }
        let at = usize::from(scan[pos as usize]);
        let q = (u32::from(base[at]) * quant) >> 8;
        let mut val = val;
        if q > 1 {
            let q = q as i32;
            val = val * q + val.signum() * (((q ^ 1) - 1) >> 1);
        }
        coeffs[at] = val;
        columns[at & (blk - 1)] |= val != 0;
    }
    if intra {
        *prev_dc += coeffs[0];
        coeffs[0] = *prev_dc;
        columns[0] |= *prev_dc != 0;
    }
    if blk == 8 {
        transform::slant8x8(&coeffs, &columns, out, pitch);
    } else {
        transform::slant4x4(&coeffs, &columns, out, pitch);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_values_alternate() {
        let got: Vec<i32> = (0..7).map(to_signed).collect();
        assert_eq!(got, [0, 1, -1, 2, -2, 3, -3]);
    }

    /// Writes bits low first, like the stream.
    fn pack(bits: &[u8]) -> Vec<u8> {
        let mut out = vec![0u8; bits.len().div_ceil(8)];
        for (i, &bit) in bits.iter().enumerate() {
            out[i / 8] |= bit << (i % 8);
        }
        out
    }

    #[test]
    fn codebook_rows() {
        // Rows of 1, 2 and 1 extra bits: symbols 0–1, 2–5, 6–7.
        let book = Codebook::new(&[1, 2, 1]);
        let cases: &[(&[u8], u32)] = &[
            (&[0, 0], 0),
            (&[0, 1], 1),
            (&[1, 0, 0, 0], 2),
            (&[1, 0, 1, 1], 5),
            (&[1, 1, 0], 6), // last row: no terminating zero
            (&[1, 1, 1], 7),
        ];
        for (bits, sym) in cases {
            let data = pack(bits);
            let mut b = Bits::new(&data);
            assert_eq!(book.decode(&mut b).unwrap(), *sym, "{bits:?}");
            assert_eq!(b.position(), bits.len());
        }
    }

    #[test]
    fn scaled_motion_rounds_away_from_zero() {
        // What ir50_32.dll's per-byte arithmetic gives for halves and
        // quarters.
        let half: Vec<i32> = (-4..=4).map(|v| scale_mv(v, 1)).collect();
        assert_eq!(half, [-2, -2, -1, -1, 0, 1, 1, 2, 2]);
        let quarter: Vec<i32> = (-6..=6).map(|v| scale_mv(v, 2)).collect();
        assert_eq!(quarter, [-2, -1, -1, -1, -1, 0, 0, 0, 1, 1, 1, 1, 2]);
        assert_eq!(scale_mv(-7, 0), -7);
    }

    #[test]
    fn rejects_other_data() {
        let mut d = Decoder::new();
        assert_eq!(d.decode(&[0x00, 0x00]).unwrap_err(), DecodeError::NotIndeo5);
        // An inter frame (type 1) before any key frame.
        assert_eq!(
            d.decode(&[0x3f, 0x00]).unwrap_err(),
            DecodeError::NoKeyFrame
        );
        assert_eq!(d.decode(&[]).unwrap_err(), DecodeError::NoKeyFrame);
    }
}
