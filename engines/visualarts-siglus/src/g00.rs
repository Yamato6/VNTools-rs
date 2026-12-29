//! `.g00` pictures: a kind, a width, a height and
//!
//! - kind 0: 24-bit pixels, packed three bytes at a time;
//! - kind 1: a palette of up to 256 colours with alpha;
//! - kind 2: regions (the states of a button, the faces of a character, the
//!   letters of a word), each made of parts with 32-bit pixels;
//! - kind 3: a JPEG under a key.

use std::ops::Range;

use thiserror::Error;

use crate::crypto::{JPEG_KEY, xor};
use crate::lz::{self, LzError, Variant};
use crate::u32_at;

const HEADER_SIZE: usize = 5;
const REGION_SIZE: usize = 24;
const MAX_REGIONS: usize = 0x1000;
/// Before the parts of a region: a `u16` 1, their count, and fields that
/// repeat what the region says.
const REGION_HEAD: usize = 0x74;
/// Before the pixels of a part: x, y, a kind, width, height, and zeros.
const PART_HEAD: usize = 0x5C;
/// Far more than any picture of a game; damaged sizes stop here.
const MAX_PIXELS: u64 = 1 << 26;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum G00Error {
    #[error("not a G00 picture")]
    NotG00,
    #[error("the picture is cut short")]
    CutShort,
    #[error("a picture of {0}x{1} pixels is not supported")]
    BadSize(i64, i64),
    #[error("the picture's regions are damaged")]
    BadRegions,
    #[error("the picture's palette is damaged")]
    BadPalette,
    #[error("the picture has no region {0}")]
    NoRegion(usize),
    #[error("it is {}x{} and the original is {}x{}", .new.0, .new.1, .original.0, .original.1)]
    OtherSize {
        new: (u32, u32),
        original: (u32, u32),
    },
    #[error("the original has no transparency: remove the transparent pixels")]
    Transparent,
    #[error("the original has a palette: use only its colours")]
    NotInPalette,
    #[error("the picture is a JPEG, which is not decoded")]
    IsJpeg,
    #[error("the picture is not a JPEG")]
    NotJpeg,
    #[error(transparent)]
    Lz(#[from] LzError),
}

/// RGBA pixels, by rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl Picture {
    fn blank(width: u32, height: u32) -> Self {
        let pixels = vec![0; width as usize * height as usize * 4];
        Self {
            width,
            height,
            pixels,
        }
    }

    fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Draws a picture of the same size over this one.
    pub fn draw(&mut self, over: &Picture) -> Result<(), G00Error> {
        if over.size() != self.size() {
            return Err(G00Error::OtherSize {
                new: over.size(),
                original: self.size(),
            });
        }
        let pixels = self.pixels.chunks_exact_mut(4);
        for (below, above) in pixels.zip(over.pixels.chunks_exact(4)) {
            blend(below, above);
        }
        Ok(())
    }
}

/// Draws a pixel over another, with the rounding of Pillow's
/// `alpha_composite`.
fn blend(below: &mut [u8], above: &[u8]) {
    let (alpha, under) = (u32::from(above[3]), u32::from(below[3]));
    if alpha == 0 {
        return;
    }
    let divide = |v: u32| ((v >> 8) + v) >> 8;
    let total = alpha * 255 + under * (255 - alpha);
    let share = alpha * 255 * 255 * 128 / total;
    for (b, &a) in below[..3].iter_mut().zip(above) {
        let sum = u32::from(a) * share + u32::from(*b) * (255 * 128 - share);
        *b = (divide(sum + (128 << 7)) >> 7) as u8;
    }
    below[3] = divide(total + 128) as u8;
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Part {
    x: usize,
    y: usize,
    width: usize,
    height: usize,
    /// Where its pixels start in the data.
    start: usize,
}

/// A picture inside a kind 2 picture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Region {
    /// The first and the last column and row, inside the picture.
    pub x1: i32,
    pub y1: i32,
    pub x2: i32,
    pub y2: i32,
    /// The point that the game places.
    pub origin: (i32, i32),
    /// `None` if there is nothing to draw.
    parts: Option<Vec<Part>>,
}

impl Region {
    pub fn is_empty(&self) -> bool {
        self.parts.is_none()
    }

    fn size(&self) -> (u32, u32) {
        // Checked when read.
        (
            (self.x2 - self.x1 + 1) as u32,
            (self.y2 - self.y1 + 1) as u32,
        )
    }

    /// For each part and row that shows: where its pixels are in the data,
    /// and its first column and its row in the region.
    fn rows(&self) -> impl Iterator<Item = (Range<usize>, usize, usize)> {
        let (width, height) = self.size();
        let (width, height) = (width as usize, height as usize);
        self.parts.iter().flatten().flat_map(move |part| {
            let shown = part.width.min(width.saturating_sub(part.x));
            let rows = part.height.min(height.saturating_sub(part.y));
            (0..if shown > 0 { rows } else { 0 }).map(move |row| {
                let start = part.start + row * part.width * 4;
                (start..start + shown * 4, part.x, part.y + row)
            })
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Contents {
    /// BGR.
    Colours(Vec<u8>),
    /// BGRA colours, and an index for each pixel.
    Palette {
        palette: Vec<[u8; 4]>,
        indexes: Vec<u8>,
    },
    Regions {
        regions: Vec<Region>,
        data: Vec<u8>,
    },
    Jpeg(Vec<u8>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct G00 {
    pub width: u32,
    pub height: u32,
    contents: Contents,
}

fn u16_at(data: &[u8], at: usize) -> Result<usize, G00Error> {
    let bytes = data.get(at..at + 2).ok_or(G00Error::CutShort)?;
    Ok(usize::from(u16::from_le_bytes([bytes[0], bytes[1]])))
}

/// The width and the height that the header says.
pub fn size(file: &[u8]) -> Result<(u32, u32), G00Error> {
    if file.first().is_none_or(|&kind| kind > 3) {
        return Err(G00Error::NotG00);
    }
    let (width, height) = (u16_at(file, 1)? as u32, u16_at(file, 3)? as u32);
    check_size(i64::from(width), i64::from(height))
}

fn check_size(width: i64, height: i64) -> Result<(u32, u32), G00Error> {
    let is_side = |side| (1..=0xFFFF).contains(&side);
    if !is_side(width) || !is_side(height) || (width * height) as u64 > MAX_PIXELS {
        return Err(G00Error::BadSize(width, height));
    }
    Ok((width as u32, height as u32))
}

fn read_regions(file: &[u8]) -> Result<Contents, G00Error> {
    let count = u32_at(file, HEADER_SIZE).ok_or(G00Error::CutShort)? as usize;
    if !(1..=MAX_REGIONS).contains(&count) {
        return Err(G00Error::BadRegions);
    }
    let start = HEADER_SIZE + 4;
    let end = start + count * REGION_SIZE;
    let heads = file.get(start..end).ok_or(G00Error::CutShort)?;
    let data = lz::unpack(&file[end..], Variant::BYTES)?;
    let read = |at| u32_at(&data, at).ok_or(G00Error::CutShort);
    if read(0)? as usize != count {
        return Err(G00Error::BadRegions);
    }

    let mut regions = Vec::new();
    // Regions do not share parts, so this many is all that fit.
    let mut parts_left = data.len() / PART_HEAD;
    for (i, head) in heads.chunks_exact(REGION_SIZE).enumerate() {
        let field = |n: usize| i32::from_le_bytes([0, 1, 2, 3].map(|byte| head[4 * n + byte]));
        let (x1, y1, x2, y2) = (field(0), field(1), field(2), field(3));
        let side = |from: i32, to: i32| i64::from(to) - i64::from(from) + 1;
        let (mut at, size) = (read(4 + 8 * i)? as usize, read(8 + 8 * i)?);
        let parts = if size == 0 {
            None
        } else {
            check_size(side(x1, x2), side(y1, y2))?;
            if at > data.len() || u16_at(&data, at)? != 1 {
                return Err(G00Error::BadRegions);
            }
            let count = u16_at(&data, at + 2)?;
            parts_left = parts_left.checked_sub(count).ok_or(G00Error::BadRegions)?;
            at += REGION_HEAD;
            let mut parts = Vec::with_capacity(count);
            for _ in 0..count {
                let field = |n: usize| u16_at(&data, at + 2 * n);
                let part = Part {
                    x: field(0)?,
                    y: field(1)?,
                    width: field(3)?,
                    height: field(4)?,
                    start: at + PART_HEAD,
                };
                at = part.start + part.width * part.height * 4;
                if at > data.len() {
                    return Err(G00Error::CutShort);
                }
                parts.push(part);
            }
            Some(parts)
        };
        regions.push(Region {
            x1,
            y1,
            x2,
            y2,
            origin: (field(4), field(5)),
            parts,
        });
    }
    Ok(Contents::Regions { regions, data })
}

/// RGBA from BGRA, and the other way round.
fn swap(pixel: &[u8]) -> [u8; 4] {
    [pixel[2], pixel[1], pixel[0], pixel[3]]
}

/// Editors change the colour of what cannot be seen; that is no edit.
fn is_same(a: &[u8], b: &[u8]) -> bool {
    a == b || (a[3] == 0 && b[3] == 0)
}

impl G00 {
    pub fn parse(file: &[u8]) -> Result<Self, G00Error> {
        let (width, height) = size(file)?;
        let pixels = width as usize * height as usize;
        let body = &file[HEADER_SIZE..];
        let contents = match file[0] {
            0 => {
                // The size in the block is of 32-bit pixels, to which the
                // game unpacks these.
                let (packed, _) = lz::sizes(body)?;
                let items = body.get(lz::HEADER_SIZE..packed).ok_or(LzError::CutShort)?;
                Contents::Colours(lz::unpack_items(items, pixels * 3, Variant::PIXELS)?)
            }
            1 => {
                let data = lz::unpack(body, Variant::BYTES)?;
                let count = u16_at(&data, 0)?;
                if count == 0 {
                    return Err(G00Error::BadPalette);
                }
                let start = 2 + count * 4;
                let palette = data.get(2..start).ok_or(G00Error::CutShort)?;
                let indexes = data.get(start..start + pixels).ok_or(G00Error::CutShort)?;
                Contents::Palette {
                    palette: (palette.chunks_exact(4))
                        .map(|c| [c[0], c[1], c[2], c[3]])
                        .collect(),
                    indexes: indexes.to_vec(),
                }
            }
            2 => read_regions(file)?,
            _ => {
                let mut jpeg = body.to_vec();
                xor(&mut jpeg, &JPEG_KEY);
                Contents::Jpeg(jpeg)
            }
        };
        Ok(Self {
            width,
            height,
            contents,
        })
    }

    /// The regions of a kind 2 picture; none in the others.
    pub fn regions(&self) -> &[Region] {
        match &self.contents {
            Contents::Regions { regions, .. } => regions,
            _ => &[],
        }
    }

    /// The file inside a kind 3 picture.
    pub fn jpeg(&self) -> Option<&[u8]> {
        match &self.contents {
            Contents::Jpeg(jpeg) => Some(jpeg),
            _ => None,
        }
    }

    /// Whether the picture can have transparent pixels.
    pub fn has_alpha(&self) -> bool {
        matches!(
            self.contents,
            Contents::Palette { .. } | Contents::Regions { .. }
        )
    }

    /// Whether one picture shows every region without losing anything: they
    /// are inside it and none is over another.
    pub fn is_whole(&self) -> bool {
        let (width, height) = (self.width as usize, self.height as usize);
        let mut taken = vec![
            false;
            if self.regions().is_empty() {
                0
            } else {
                width * height
            }
        ];
        for region in self.regions().iter().filter(|r| !r.is_empty()) {
            let is_inside = region.x1 >= 0
                && region.y1 >= 0
                && (region.x2 as usize) < width
                && (region.y2 as usize) < height;
            if !is_inside {
                return false;
            }
            for y in region.y1..=region.y2 {
                let start = y as usize * width;
                let row = start + region.x1 as usize..=start + region.x2 as usize;
                if taken[row.clone()].contains(&true) {
                    return false;
                }
                taken[row].fill(true);
            }
        }
        true
    }

    /// A region alone.
    pub fn region(&self, index: usize) -> Result<Picture, G00Error> {
        let Contents::Regions { regions, data } = &self.contents else {
            return Err(G00Error::NoRegion(index));
        };
        let region = regions.get(index).filter(|r| !r.is_empty());
        let region = region.ok_or(G00Error::NoRegion(index))?;
        let (width, height) = region.size();
        let mut picture = Picture::blank(width, height);
        for (pixels, x, y) in region.rows() {
            let start = (y * width as usize + x) * 4;
            let row = picture.pixels[start..].chunks_exact_mut(4);
            for (to, from) in row.zip(data[pixels].chunks_exact(4)) {
                to.copy_from_slice(&swap(from));
            }
        }
        Ok(picture)
    }

    /// A region in its place in the whole picture.
    pub fn layer(&self, index: usize) -> Result<Picture, G00Error> {
        let mut canvas = Picture::blank(self.width, self.height);
        self.draw_region(&mut canvas, index, (0, 0))?;
        Ok(canvas)
    }

    /// The point that the game places: that of the first region with
    /// something to draw. A picture without regions has it at its corner.
    pub fn origin(&self) -> (i32, i32) {
        let region = self.regions().iter().find(|r| !r.is_empty());
        region.map_or((0, 0), |r| r.origin)
    }

    /// The whole picture with a region of another over it, such as the face
    /// of a character, both with their points in the same place. What goes out
    /// of this picture is cut.
    pub fn with_region_of(&self, other: &G00, index: usize) -> Result<Picture, G00Error> {
        let mut picture = self.whole()?;
        let region = other.regions().get(index);
        let (from_x, from_y) = region.ok_or(G00Error::NoRegion(index))?.origin;
        let (x, y) = self.origin();
        let shift = (
            i64::from(x) - i64::from(from_x),
            i64::from(y) - i64::from(from_y),
        );
        other.draw_region(&mut picture, index, shift)?;
        Ok(picture)
    }

    /// Draws a region in its place, moved by some columns and rows.
    fn draw_region(
        &self,
        canvas: &mut Picture,
        index: usize,
        shift: (i64, i64),
    ) -> Result<(), G00Error> {
        let picture = self.region(index)?;
        let region = &self.regions()[index];
        let (width, height) = (canvas.width as usize, canvas.height as usize);
        let row_size = picture.width as usize * 4;
        for (row, y) in picture
            .pixels
            .chunks_exact(row_size)
            .zip(i64::from(region.y1) + shift.1..)
        {
            for (pixel, x) in row.chunks_exact(4).zip(i64::from(region.x1) + shift.0..) {
                let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else {
                    continue;
                };
                if x < width && y < height {
                    let start = (y * width + x) * 4;
                    blend(&mut canvas.pixels[start..start + 4], pixel);
                }
            }
        }
        Ok(())
    }

    /// The whole picture, with every region in its place.
    pub fn whole(&self) -> Result<Picture, G00Error> {
        let mut picture = Picture::blank(self.width, self.height);
        let pixels = picture.pixels.chunks_exact_mut(4);
        match &self.contents {
            Contents::Colours(colours) => {
                for (to, from) in pixels.zip(colours.chunks_exact(3)) {
                    to.copy_from_slice(&[from[2], from[1], from[0], 255]);
                }
            }
            Contents::Palette { palette, indexes } => {
                let last = palette.len() - 1;
                for (to, &index) in pixels.zip(indexes) {
                    to.copy_from_slice(&swap(&palette[usize::from(index).min(last)]));
                }
            }
            Contents::Regions { regions, .. } => {
                for (i, region) in regions.iter().enumerate() {
                    if !region.is_empty() {
                        self.draw_region(&mut picture, i, (0, 0))?;
                    }
                }
            }
            Contents::Jpeg(_) => return Err(G00Error::IsJpeg),
        }
        Ok(picture)
    }

    /// Puts an edited picture in the place of [`Self::whole`]. Returns how
    /// many of its pixels the format has no place for, outside every part.
    pub fn replace_whole(&mut self, new: &Picture) -> Result<usize, G00Error> {
        let old = self.whole()?;
        check_same_size(new, &old)?;
        let news = new.pixels.chunks_exact(4);
        match &mut self.contents {
            Contents::Colours(colours) => {
                if news.clone().any(|pixel| pixel[3] != 255) {
                    return Err(G00Error::Transparent);
                }
                *colours = news.flat_map(|p| [p[2], p[1], p[0]]).collect();
                return Ok(0);
            }
            Contents::Palette { palette, indexes } => {
                let mut edited = indexes.clone();
                let olds = old.pixels.chunks_exact(4);
                for (index, (new, old)) in edited.iter_mut().zip(news.zip(olds)) {
                    if !is_same(new, old) {
                        let found = palette.iter().take(256).position(|c| swap(c) == new);
                        *index = found.ok_or(G00Error::NotInPalette)? as u8;
                    }
                }
                *indexes = edited;
                return Ok(0);
            }
            Contents::Regions { regions, data } => {
                for region in regions {
                    paint(region, (region.x1, region.y1), data, new, &old);
                }
            }
            Contents::Jpeg(_) => return Err(G00Error::IsJpeg),
        }
        Ok(count_lost(new, &self.whole()?))
    }

    /// Puts an edited picture in the place of a [`Self::region`]. Returns how
    /// many of its pixels are outside every part of the region.
    pub fn replace_region(&mut self, index: usize, new: &Picture) -> Result<usize, G00Error> {
        let old = self.region(index)?;
        check_same_size(new, &old)?;
        if let Contents::Regions { regions, data } = &mut self.contents {
            paint(&regions[index], (0, 0), data, new, &old);
        }
        Ok(count_lost(new, &self.region(index)?))
    }

    /// Puts another JPEG in a kind 3 picture.
    pub fn replace_jpeg(&mut self, new: Vec<u8>) -> Result<(), G00Error> {
        let original = (self.width, self.height);
        let Contents::Jpeg(jpeg) = &mut self.contents else {
            return Err(G00Error::NotJpeg);
        };
        let size = jpeg_size(&new).ok_or(G00Error::NotJpeg)?;
        if size != original {
            return Err(G00Error::OtherSize {
                new: size,
                original,
            });
        }
        *jpeg = new;
        Ok(())
    }

    /// Writes the picture as a file.
    pub fn to_bytes(&self) -> Result<Vec<u8>, G00Error> {
        let kind = match self.contents {
            Contents::Colours(_) => 0,
            Contents::Palette { .. } => 1,
            Contents::Regions { .. } => 2,
            Contents::Jpeg(_) => 3,
        };
        let mut out = vec![kind];
        out.extend((self.width as u16).to_le_bytes());
        out.extend((self.height as u16).to_le_bytes());
        match &self.contents {
            Contents::Colours(colours) => {
                let start = out.len();
                out.extend(lz::pack(colours, Variant::PIXELS)?);
                let size = self.width * self.height * 4;
                out[start + 4..start + 8].copy_from_slice(&size.to_le_bytes());
            }
            Contents::Palette { palette, indexes } => {
                let mut data = (palette.len() as u16).to_le_bytes().to_vec();
                data.extend(palette.iter().flatten());
                data.extend(indexes);
                out.extend(lz::pack(&data, Variant::BYTES)?);
            }
            Contents::Regions { regions, data } => {
                out.extend((regions.len() as u32).to_le_bytes());
                for r in regions {
                    for value in [r.x1, r.y1, r.x2, r.y2, r.origin.0, r.origin.1] {
                        out.extend(value.to_le_bytes());
                    }
                }
                out.extend(lz::pack(data, Variant::BYTES)?);
            }
            Contents::Jpeg(jpeg) => {
                out.extend(jpeg);
                xor(&mut out[HEADER_SIZE..], &JPEG_KEY);
            }
        }
        Ok(out)
    }
}

fn check_same_size(new: &Picture, original: &Picture) -> Result<(), G00Error> {
    if new.size() != original.size() || new.pixels.len() != original.pixels.len() {
        return Err(G00Error::OtherSize {
            new: new.size(),
            original: original.size(),
        });
    }
    Ok(())
}

/// Writes the pixels that changed from `old` to `new` in the parts of a
/// region whose corner is at `corner` of both.
fn paint(region: &Region, corner: (i32, i32), data: &mut [u8], new: &Picture, old: &Picture) {
    let (width, height) = (i64::from(new.width), i64::from(new.height));
    for (pixels, x, y) in region.rows() {
        let y = i64::from(corner.1) + y as i64;
        if !(0..height).contains(&y) {
            continue;
        }
        let first = i64::from(corner.0) + x as i64;
        for (to, x) in data[pixels].chunks_exact_mut(4).zip(first..) {
            if (0..width).contains(&x) {
                let start = (y * width + x) as usize * 4;
                let (new, old) = (&new.pixels[start..start + 4], &old.pixels[start..start + 4]);
                if !is_same(new, old) {
                    to.copy_from_slice(&swap(new));
                }
            }
        }
    }
}

fn count_lost(new: &Picture, written: &Picture) -> usize {
    let pairs = (new.pixels.chunks_exact(4)).zip(written.pixels.chunks_exact(4));
    pairs.filter(|(a, b)| !is_same(a, b)).count()
}

/// The size of a JPEG, from its frame header.
fn jpeg_size(jpeg: &[u8]) -> Option<(u32, u32)> {
    let mut rest = jpeg.strip_prefix(&[0xFF, 0xD8])?;
    loop {
        let (&[mark, kind], after) = rest.split_first_chunk()?;
        if mark != 0xFF {
            return None;
        }
        if kind == 0xFF {
            // Filling before a marker.
            rest = &rest[1..];
            continue;
        }
        let size = usize::from(u16::from_be_bytes(*after.first_chunk()?));
        let is_frame = (0xC0..=0xCF).contains(&kind) && ![0xC4, 0xC8, 0xCC].contains(&kind);
        if is_frame {
            let side = |at: usize| {
                Some(u32::from(u16::from_be_bytes([
                    *after.get(at)?,
                    *after.get(at + 1)?,
                ])))
            };
            return Some((side(5)?, side(3)?));
        }
        rest = after.get(size.max(2)..)?;
    }
}

/// The picture with the faces of one that comes without a face:
/// `CG_MR11_BASE___000` has `CG_MR11_FACE`, and `BS_AZ11_01B` has
/// `BS_AZ11_face`. Dresses that share their faces have an `x` for the last
/// digit, and some poses have their own: `BS_MG10_04B` has `BS_MG1x_face_04`,
/// and `BS_MG10_01B` has `BS_MG1x_face`. `find` looks a name up, in any case.
pub fn face_name<T>(name: &str, find: impl Fn(&str) -> Option<T>) -> Option<T> {
    let parts: Vec<&str> = name.split('_').collect();
    let last = parts.last()?;
    let number = last.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let is_numbered = !number.is_empty()
        && number.len() + 1 == last.len()
        && number.bytes().all(|b| b.is_ascii_digit());
    let is_base = is_numbered || parts.iter().any(|part| part.eq_ignore_ascii_case("base"));
    if !is_base || name.to_ascii_lowercase().contains("face") {
        return None;
    }
    (1..parts.len()).rev().find_map(|count| {
        let prefix = parts[..count].join("_");
        let prefix = prefix.trim_end_matches('_');
        if prefix.is_empty() {
            return None;
        }
        let shared = prefix.strip_suffix(|c: char| c.is_ascii_digit());
        let shared = shared.map(|group| format!("{group}x"));
        [Some(prefix), shared.as_deref()]
            .into_iter()
            .flatten()
            .find_map(|prefix| {
                let of_pose = is_numbered.then(|| find(&format!("{prefix}_face_{number}")));
                of_pose
                    .flatten()
                    .or_else(|| find(&format!("{prefix}_face")))
            })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(width: u32, height: u32, pixels: &[[u8; 4]]) -> Picture {
        Picture {
            width,
            height,
            pixels: pixels.concat(),
        }
    }

    fn file(kind: u8, width: u16, height: u16, body: &[u8]) -> Vec<u8> {
        let mut out = vec![kind];
        out.extend(width.to_le_bytes());
        out.extend(height.to_le_bytes());
        out.extend(body);
        out
    }

    /// Regions with one part each: (x1, y1, x2, y2), then the part's x and
    /// width and its BGRA pixels, one row high.
    type Sample<'a> = ([i32; 4], Option<(u16, &'a [[u8; 4]])>);

    fn regions(width: u16, height: u16, regions: &[Sample]) -> Vec<u8> {
        let mut body = (regions.len() as u32).to_le_bytes().to_vec();
        let mut index = body.clone();
        let mut data = Vec::new();
        for (bounds, part) in regions {
            for value in bounds.iter().chain(&[3, 4]) {
                body.extend(value.to_le_bytes());
            }
            let start = 4 + 8 * regions.len() + data.len();
            let before = data.len();
            if let Some((x, pixels)) = part {
                data.extend([1, 0, 1, 0]);
                data.resize(data.len() + REGION_HEAD - 4, 0);
                for value in [*x, 0, 0, pixels.len() as u16, 1] {
                    data.extend(value.to_le_bytes());
                }
                data.resize(data.len() + PART_HEAD - 10, 0);
                data.extend(pixels.iter().flatten());
            }
            index.extend((start as u32).to_le_bytes());
            index.extend(((data.len() - before) as u32).to_le_bytes());
        }
        body.extend(lz::store(&[index, data].concat()).unwrap());
        file(2, width, height, &body)
    }

    const RED: [u8; 4] = [255, 0, 0, 255];
    const GREEN: [u8; 4] = [0, 255, 0, 255];
    const BLUE: [u8; 4] = [0, 0, 255, 255];
    const NONE: [u8; 4] = [0; 4];

    #[test]
    fn colours_come_back() {
        let block = lz::store(&[0, 0, 255, 255, 0, 0]).unwrap();
        // One literal pixel per flag, not one byte.
        let mut items = vec![0b11];
        items.extend([0, 0, 255, 255, 0, 0]);
        let mut body = 15u32.to_le_bytes().to_vec();
        body.extend(8u32.to_le_bytes());
        body.extend(items);
        assert_ne!(body, block);
        let mut g00 = G00::parse(&file(0, 2, 1, &body)).unwrap();
        assert!(g00.is_whole() && !g00.has_alpha());
        assert_eq!(g00.whole().unwrap(), picture(2, 1, &[RED, BLUE]));
        assert_eq!(g00.to_bytes().unwrap(), file(0, 2, 1, &body));

        let new = picture(2, 1, &[GREEN, BLUE]);
        assert_eq!(g00.replace_whole(&new), Ok(0));
        let again = G00::parse(&g00.to_bytes().unwrap()).unwrap();
        assert_eq!(again.whole().unwrap(), new);
        assert_eq!(
            g00.replace_whole(&picture(2, 1, &[GREEN, NONE])),
            Err(G00Error::Transparent)
        );
        assert_eq!(
            g00.replace_whole(&picture(1, 1, &[GREEN])),
            Err(G00Error::OtherSize {
                new: (1, 1),
                original: (2, 1)
            })
        );
    }

    #[test]
    fn palettes_keep_their_colours() {
        // Blue, red, blue again; the index 9 is past the last.
        let mut data = vec![3, 0];
        data.extend([255, 0, 0, 255, 0, 0, 255, 255, 255, 0, 0, 255]);
        data.extend([2, 1, 9]);
        let body = lz::store(&data).unwrap();
        let mut g00 = G00::parse(&file(1, 3, 1, &body)).unwrap();
        assert_eq!(g00.whole().unwrap(), picture(3, 1, &[BLUE, RED, BLUE]));
        let new = picture(3, 1, &[BLUE, BLUE, BLUE]);
        assert_eq!(g00.replace_whole(&new), Ok(0));
        let again = G00::parse(&g00.to_bytes().unwrap()).unwrap();
        assert_eq!(again, g00);
        let Contents::Palette { indexes, .. } = &again.contents else {
            panic!("not a palette");
        };
        assert_eq!(indexes, &[2, 0, 9], "only the edited pixel changes");
        let new = picture(3, 1, &[BLUE, GREEN, BLUE]);
        assert_eq!(g00.replace_whole(&new), Err(G00Error::NotInPalette));
    }

    #[test]
    fn separate_regions_are_one_picture() {
        // The second pixel is hidden, with a colour.
        let hidden = [9, 9, 9, 0];
        let file = regions(
            4,
            1,
            &[
                ([0, 0, 1, 0], Some((0, &[swap(&RED), hidden]))),
                ([2, 0, 2, 0], None),
                ([3, 0, 3, 0], Some((0, &[swap(&BLUE)]))),
            ],
        );
        let mut g00 = G00::parse(&file).unwrap();
        assert!(g00.is_whole() && g00.has_alpha());
        assert!(g00.regions()[1].is_empty());
        assert_eq!(g00.region(1), Err(G00Error::NoRegion(1)));
        let whole = picture(4, 1, &[RED, NONE, NONE, BLUE]);
        assert_eq!(g00.whole().unwrap(), whole);

        // Without edits the hidden colour stays too.
        let before = g00.clone();
        assert_eq!(g00.replace_whole(&whole), Ok(0));
        assert_eq!(g00, before);
        // The third pixel is in no region.
        let new = picture(4, 1, &[RED, NONE, GREEN, GREEN]);
        assert_eq!(g00.replace_whole(&new), Ok(1));
        let again = G00::parse(&g00.to_bytes().unwrap()).unwrap();
        assert_eq!(again, g00);
        assert_eq!(
            again.whole().unwrap(),
            picture(4, 1, &[RED, NONE, NONE, GREEN])
        );
    }

    #[test]
    fn regions_over_others_are_apart() {
        let half = [0, 0, 255, 128];
        let file = regions(
            2,
            1,
            &[
                ([0, 0, 1, 0], Some((1, &[swap(&BLUE), swap(&RED)]))),
                ([1, 0, 1, 0], Some((0, &[half]))),
            ],
        );
        let mut g00 = G00::parse(&file).unwrap();
        assert!(!g00.is_whole());
        // Its part goes out of the region, and is cut.
        assert_eq!(g00.region(0).unwrap(), picture(2, 1, &[NONE, BLUE]));
        assert_eq!(g00.layer(1).unwrap(), picture(2, 1, &[NONE, swap(&half)]));
        assert_eq!(
            g00.whole().unwrap(),
            picture(2, 1, &[NONE, [128, 0, 127, 255]])
        );
        assert_eq!(g00.replace_region(0, &picture(2, 1, &[RED, GREEN])), Ok(1));
        assert_eq!(g00.region(0).unwrap(), picture(2, 1, &[NONE, GREEN]));
        assert_eq!(G00::parse(&g00.to_bytes().unwrap()).unwrap(), g00);
    }

    #[test]
    fn a_region_of_another_goes_where_the_points_say() {
        let base = regions(3, 1, &[([0, 0, 2, 0], Some((0, &[swap(&RED); 3])))]);
        let base = G00::parse(&base).unwrap();
        assert_eq!(base.origin(), (3, 4));
        // The face is in a smaller picture, with its point more to the left.
        let mut face = regions(2, 1, &[([0, 0, 1, 0], Some((0, &[swap(&BLUE); 2])))]);
        let with_point = |face: &mut Vec<u8>, x: i32| {
            face[25..29].copy_from_slice(&x.to_le_bytes());
            G00::parse(face).unwrap()
        };
        let moved = with_point(&mut face, 2);
        let expected = picture(3, 1, &[RED, BLUE, BLUE]);
        assert_eq!(base.with_region_of(&moved, 0).unwrap(), expected);
        // What goes out is cut, however far it is.
        let moved = with_point(&mut face, 1);
        let expected = picture(3, 1, &[RED, RED, BLUE]);
        assert_eq!(base.with_region_of(&moved, 0).unwrap(), expected);
        let moved = with_point(&mut face, i32::MIN);
        let expected = picture(3, 1, &[RED; 3]);
        assert_eq!(base.with_region_of(&moved, 0).unwrap(), expected);
        assert_eq!(base.with_region_of(&moved, 1), Err(G00Error::NoRegion(1)));
    }

    #[test]
    fn regions_far_outside_are_not_drawn() {
        let max = i32::MAX;
        let file = regions(1, 1, &[([max, max, max, max], Some((0, &[RED])))]);
        let g00 = G00::parse(&file).unwrap();
        assert!(!g00.is_whole());
        assert_eq!(g00.whole().unwrap(), picture(1, 1, &[NONE]));
    }

    #[test]
    fn jpegs_are_kept_as_they_are() {
        let jpeg = |height, width| {
            let mut out = vec![
                0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 1, 2, 0xFF, 0xFF, 0xC0, 0, 11, 8,
            ];
            out.extend([0, height, 0, width, 1, 1, 0x11, 0]);
            out
        };
        let mut body = jpeg(2, 3);
        xor(&mut body, &JPEG_KEY);
        let file = file(3, 3, 2, &body);
        let mut g00 = G00::parse(&file).unwrap();
        assert_eq!(g00.jpeg(), Some(&jpeg(2, 3)[..]));
        assert_eq!(g00.whole(), Err(G00Error::IsJpeg));
        assert_eq!(g00.to_bytes().unwrap(), file);
        let mut other = jpeg(2, 3);
        other.push(7);
        g00.replace_jpeg(other.clone()).unwrap();
        assert_eq!(g00.jpeg(), Some(&other[..]));
        assert!(matches!(
            g00.replace_jpeg(jpeg(3, 2)),
            Err(G00Error::OtherSize { new: (2, 3), .. })
        ));
        assert_eq!(g00.replace_jpeg(b"PNG".to_vec()), Err(G00Error::NotJpeg));
    }

    #[test]
    fn damaged_pictures_are_errors() {
        assert_eq!(G00::parse(&[]), Err(G00Error::NotG00));
        assert_eq!(G00::parse(&[4, 1, 0, 1, 0]), Err(G00Error::NotG00));
        assert_eq!(G00::parse(&[0, 1, 0, 1]), Err(G00Error::CutShort));
        assert_eq!(G00::parse(&[0, 0, 0, 1, 0]), Err(G00Error::BadSize(0, 1)));
        let backwards = regions(2, 1, &[([1, 0, -5, 0], Some((0, &[RED])))]);
        assert_eq!(G00::parse(&backwards), Err(G00Error::BadSize(-5, 1)));
        let good = regions(2, 1, &[([0, 0, 1, 0], Some((0, &[RED])))]);
        for end in 0..good.len() {
            assert!(G00::parse(&good[..end]).is_err(), "{end}");
        }
    }

    #[test]
    fn faces_are_found_by_name() {
        let names = [
            "cg_mr11_face",
            "bs_az11_face",
            "cg_face",
            "bs_az1x_face",
            "bs_mg1x_face",
            "bs_mg1x_face_04",
        ];
        let find = |name: &str| {
            let name = name.to_lowercase();
            names.iter().position(|n| *n == name)
        };
        assert_eq!(face_name("CG_MR11_BASE___000", find), Some(0));
        assert_eq!(face_name("BS_AZ11_01B", find), Some(1));
        assert_eq!(face_name("CG_MS10_BASE", find), Some(2));
        assert_eq!(face_name("BS_AZ10_01B", find), Some(3));
        assert_eq!(face_name("BS_MG10_01B", find), Some(4));
        assert_eq!(face_name("BS_MG10_04B", find), Some(5));
        assert_eq!(face_name("CG_MS10_0314", find), None);
        assert_eq!(face_name("CG_MR11_FACE_01B", find), None);
        assert_eq!(face_name("BG_01", find), None);
    }
}
