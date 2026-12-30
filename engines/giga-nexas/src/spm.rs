//! `.spm` sprites (`SPM VER-2.00`): pictures put together from parts of
//! PNG members, and the animations that play them.

use crate::reader::{FormatError, Reader};

pub const MAGIC: &[u8; 13] = b"SPM VER-2.00\0";

/// Larger sprites are refused by [`Spm::compose`].
pub const MAX_PIXELS: u64 = 1 << 26;

/// More patterns a frame than this is taken for a damaged file.
const MAX_PATTERNS_PER_FRAME: u32 = 256;

/// Left, top, right, bottom.
pub type Rect = [i32; 4];

/// A rectangle of a picture, copied into the sprite.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    /// Index in [`Spm::images`].
    pub image: usize,
    /// From the origin of the sprite.
    pub dest: Rect,
    pub size: [i32; 2],
    /// In the picture.
    pub src: Rect,
    pub flags: [i32; 3],
}

/// One still of the sprite.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pattern {
    pub size: [i32; 2],
    /// Where it lies from the origin of the sprite.
    pub bounds: Rect,
    /// Always zero in the files seen.
    pub unknown: [i32; 3],
    /// Which of 32 slots hold an area: bit n for slot n.
    pub area_slots: u32,
    /// The areas, seven values each, in the order of their slots.
    pub areas: Vec<[i32; 7]>,
    pub parts: Vec<Part>,
}

/// Patterns in sequence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Animation {
    pub name: String,
    pub unknown: [i32; 2],
    pub frames: Vec<Frame>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub duration: i32,
    /// Indexes in [`Spm::patterns`], [`Group::patterns_per_frame`] of them.
    /// The last frame of the game's `EF_02_B.spm` is one too many.
    pub patterns: Vec<u32>,
}

/// The animations. The game reads one group; some files hold a copy of it
/// after, which is read here too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    /// How many patterns each frame names; 1 in the whole game.
    pub patterns_per_frame: u32,
    pub animations: Vec<Animation>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spm {
    pub patterns: Vec<Pattern>,
    /// Names of the pictures, in the same pack.
    pub images: Vec<String>,
    pub groups: Vec<Group>,
    /// What follows the last group that can be read; nothing so far.
    pub rest: Vec<u8>,
}

/// RGBA pixels, rows from the top.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl Spm {
    pub fn parse(data: &[u8]) -> Result<Self, FormatError> {
        if !data.starts_with(MAGIC) {
            return Err(FormatError::BadMagic("SPM VER-2.00"));
        }
        let mut reader = Reader::new(data, MAGIC.len());
        let mut patterns = Vec::new();
        for _ in 0..reader.u32()? {
            patterns.push(read_pattern(&mut reader)?);
        }
        let mut images = Vec::new();
        for _ in 0..reader.u32()? {
            images.push(reader.text()?);
        }
        let parts = patterns.iter().flat_map(|p: &Pattern| &p.parts);
        if let Some(part) = parts.into_iter().find(|p| p.image >= images.len()) {
            return Err(FormatError::Invalid(format!(
                "a part uses picture {} of {}",
                part.image,
                images.len()
            )));
        }
        let mut groups = Vec::new();
        while !reader.rest().is_empty() {
            let mut ahead = reader.clone();
            let Ok(group) = read_group(&mut ahead) else {
                break;
            };
            groups.push(group);
            reader = ahead;
        }
        Ok(Self {
            patterns,
            images,
            groups,
            rest: reader.rest().to_vec(),
        })
    }

    /// Draws a pattern. `image` gives the picture of an index of
    /// [`Self::images`].
    pub fn compose<'a>(
        &self,
        pattern: &Pattern,
        mut image: impl FnMut(usize) -> Option<&'a Picture>,
    ) -> Result<Picture, FormatError> {
        let invalid = |what: String| Err(FormatError::Invalid(what));
        let [width, height] = pattern.size;
        let (Ok(w), Ok(h)) = (u32::try_from(width), u32::try_from(height)) else {
            return invalid(format!("a {width}x{height} sprite"));
        };
        if w == 0 || h == 0 || u64::from(w) * u64::from(h) > MAX_PIXELS {
            return invalid(format!("a {width}x{height} sprite"));
        }
        let mut canvas = Picture {
            width: w,
            height: h,
            pixels: vec![0; w as usize * h as usize * 4],
        };
        for part in &pattern.parts {
            let Some(picture) = image(part.image) else {
                return invalid(format!("no picture {:?}", self.images.get(part.image)));
            };
            let size = |r: Rect| {
                (
                    i64::from(r[2]) - i64::from(r[0]),
                    i64::from(r[3]) - i64::from(r[1]),
                )
            };
            if size(part.src) != size(part.dest) {
                return invalid("a part is scaled, which is not supported".to_owned());
            }
            draw(&mut canvas, pattern.bounds, part, picture);
        }
        Ok(canvas)
    }
}

fn read_pattern(reader: &mut Reader) -> Result<Pattern, FormatError> {
    let part_count = reader.u32()?;
    let size = reader.ints()?;
    let bounds = reader.ints()?;
    let unknown = reader.ints()?;
    let area_slots = reader.u32()?;
    let mut areas = Vec::new();
    for _ in 0..area_slots.count_ones() {
        areas.push(reader.ints()?);
    }
    let mut parts = Vec::new();
    for _ in 0..part_count {
        parts.push(Part {
            image: reader.u32()? as usize,
            dest: reader.ints()?,
            size: reader.ints()?,
            src: reader.ints()?,
            flags: reader.ints()?,
        });
    }
    Ok(Pattern {
        size,
        bounds,
        unknown,
        area_slots,
        areas,
        parts,
    })
}

fn read_group(reader: &mut Reader) -> Result<Group, FormatError> {
    let patterns_per_frame = reader.u32()?;
    if patterns_per_frame > MAX_PATTERNS_PER_FRAME {
        return Err(FormatError::Invalid(format!(
            "{patterns_per_frame} patterns a frame"
        )));
    }
    let mut animations = Vec::new();
    for _ in 0..reader.u32()? {
        let name = reader.text()?;
        let count = reader.u32()?;
        let unknown = reader.ints()?;
        let mut frames = Vec::new();
        for _ in 0..count {
            let duration = reader.i32()?;
            let mut patterns = Vec::new();
            for _ in 0..patterns_per_frame {
                patterns.push(reader.u32()?);
            }
            frames.push(Frame { duration, patterns });
        }
        animations.push(Animation {
            name,
            unknown,
            frames,
        });
    }
    Ok(Group {
        patterns_per_frame,
        animations,
    })
}

/// Blends a part, of the same size in both places, over the canvas. What
/// falls outside either picture is left alone.
fn draw(canvas: &mut Picture, bounds: Rect, part: &Part, picture: &Picture) {
    // For each axis: the first pixel in the source and the canvas, and how
    // many there are inside both.
    let clip = |axis: usize, source: u32, target: u32| {
        let src = i64::from(part.src[axis]);
        let dest = i64::from(part.dest[axis]) - i64::from(bounds[axis]);
        let skip = 0.max(-src).max(-dest);
        let len = (i64::from(part.src[axis + 2]) - src)
            .min(i64::from(source) - src)
            .min(i64::from(target) - dest)
            - skip;
        (len > 0).then(|| ((src + skip) as usize, (dest + skip) as usize, len as usize))
    };
    let (Some((sx, dx, w)), Some((sy, dy, h))) = (
        clip(0, picture.width, canvas.width),
        clip(1, picture.height, canvas.height),
    ) else {
        return;
    };
    let (source_row, target_row) = (picture.width as usize * 4, canvas.width as usize * 4);
    for y in 0..h {
        let from = (sy + y) * source_row + sx * 4;
        let to = (dy + y) * target_row + dx * 4;
        let source = &picture.pixels[from..from + w * 4];
        let target = &mut canvas.pixels[to..to + w * 4];
        for (over, under) in source.chunks_exact(4).zip(target.chunks_exact_mut(4)) {
            blend(over, under);
        }
    }
}

/// "Over" for straight alpha, with 7 extra bits and rounding.
fn blend(over: &[u8], under: &mut [u8]) {
    const EXTRA: u32 = 7;
    let div255 = |x: u32| ((x >> 8) + x) >> 8;
    let alpha = u32::from(over[3]);
    if alpha == 0 {
        return;
    }
    let total = alpha * 255 + u32::from(under[3]) * (255 - alpha);
    let over_share = alpha * 255 * 255 * (1 << EXTRA) / total;
    let under_share = 255 * (1 << EXTRA) - over_share;
    for i in 0..3 {
        let sum = u32::from(over[i]) * over_share + u32::from(under[i]) * under_share;
        under[i] = (div255(sum + (0x80 << EXTRA)) >> EXTRA) as u8;
    }
    under[3] = div255(total + 0x80) as u8;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ints(out: &mut Vec<u8>, values: &[i32]) {
        for value in values {
            out.extend(value.to_le_bytes());
        }
    }

    /// One 2x1 pattern with an area, one picture, the same group twice.
    fn sample(dest: Rect, src: Rect) -> Vec<u8> {
        let mut data = MAGIC.to_vec();
        ints(&mut data, &[1, 1, 2, 1, -1, -1, 1, 0, 0, 0, 0, 1]);
        ints(&mut data, &[2, -5, -5, 5, 5, 0, 0]);
        ints(&mut data, &[0]);
        ints(&mut data, &dest);
        ints(&mut data, &[2, 1]);
        ints(&mut data, &src);
        ints(&mut data, &[0, 256, 0, 1]);
        data.extend(b"a.png\0");
        for _ in 0..2 {
            ints(&mut data, &[1, 1]);
            data.extend(b"\x93{\x82\xe9\0");
            ints(&mut data, &[2, 0, 0, 3, 0, 4, 0]);
        }
        data
    }

    fn picture() -> Picture {
        Picture {
            width: 2,
            height: 1,
            pixels: vec![10, 20, 30, 255, 40, 50, 60, 128],
        }
    }

    #[test]
    fn areas_and_animations_are_read() {
        let spm = Spm::parse(&sample([-1, -1, 1, 0], [0, 0, 2, 1])).unwrap();
        assert_eq!(spm.images, ["a.png"]);
        assert_eq!(spm.patterns[0].areas, [[2, -5, -5, 5, 5, 0, 0]]);
        assert_eq!(spm.patterns[0].parts[0].flags, [0, 256, 0]);
        assert_eq!(spm.groups.len(), 2);
        assert_eq!(spm.groups[0], spm.groups[1]);
        let animation = &spm.groups[0].animations[0];
        assert_eq!(animation.name, "怒る");
        assert_eq!(spm.groups[0].patterns_per_frame, 1);
        let frame = |duration| Frame {
            duration,
            patterns: vec![0],
        };
        assert_eq!(animation.frames, [frame(3), frame(4)]);
        assert!(spm.rest.is_empty());
    }

    #[test]
    fn areas_go_by_their_slots() {
        let mut data = sample([-1, -1, 1, 0], [0, 0, 2, 1]);
        // Slot 7 alone: still one area, as the game reads it.
        data[MAGIC.len() + 11 * 4] = 0x80;
        let spm = Spm::parse(&data).unwrap();
        assert_eq!(spm.patterns[0].area_slots, 0x80);
        assert_eq!(spm.patterns[0].areas, [[2, -5, -5, 5, 5, 0, 0]]);
        assert_eq!(spm.patterns[0].parts.len(), 1);
    }

    #[test]
    fn unknown_ends_are_kept() {
        let mut data = sample([-1, -1, 1, 0], [0, 0, 2, 1]);
        data.extend([9, 9]);
        let spm = Spm::parse(&data).unwrap();
        assert_eq!((spm.groups.len(), &spm.rest[..]), (2, &[9, 9][..]));
    }

    #[test]
    fn a_part_is_moved_and_clipped() {
        let compose = |dest, src| {
            let spm = Spm::parse(&sample(dest, src)).unwrap();
            let picture = picture();
            spm.compose(&spm.patterns[0], |_| Some(&picture))
                .map(|p| p.pixels)
        };
        let whole = compose([-1, -1, 1, 0], [0, 0, 2, 1]).unwrap();
        assert_eq!(whole, picture().pixels);
        // One pixel to the right: the second falls outside.
        let moved = compose([0, -1, 2, 0], [0, 0, 2, 1]).unwrap();
        assert_eq!(moved, [0, 0, 0, 0, 10, 20, 30, 255]);
        // A source that starts before the picture.
        let before = compose([-1, -1, 1, 0], [-1, 0, 1, 1]).unwrap();
        assert_eq!(before, [0, 0, 0, 0, 10, 20, 30, 255]);
        let far = compose([i32::MIN, 0, i32::MIN + 2, 1], [0, 0, 2, 1]).unwrap();
        assert_eq!(far, [0; 8]);
        assert!(compose([-1, -1, 3, 0], [0, 0, 2, 1]).is_err());
    }

    #[test]
    fn pixels_blend_over_what_is_below() {
        let mut under = [0, 0, 0, 255];
        blend(&[255, 255, 255, 128], &mut under);
        assert_eq!(under, [128, 128, 128, 255]);
        blend(&[9, 9, 9, 0], &mut under);
        assert_eq!(under, [128, 128, 128, 255]);
    }

    #[test]
    fn bad_files_are_refused() {
        let data = sample([-1, -1, 1, 0], [0, 0, 2, 1]);
        for len in 0..MAGIC.len() + 4 + 44 + 28 + 56 + 4 + 6 {
            assert!(Spm::parse(&data[..len]).is_err(), "{len}");
        }
        let mut data = data;
        data[MAGIC.len() + 4 + 44 + 28] = 1; // the part's picture
        assert!(Spm::parse(&data).is_err());
    }
}
