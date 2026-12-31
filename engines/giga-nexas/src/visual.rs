//! The event pictures of `Visual.dat`: most are a whole picture, and the rest
//! a part of one, drawn over it where the table says.

use crate::dat::{Cell, Table};
use crate::reader::{FormatError, decode_text};
use crate::spm::{MAX_PIXELS, Picture};

/// The columns of `Visual.dat` that are read here.
const BASE: usize = 8;
const PART: usize = 9;
const X: usize = 10;
const Y: usize = 11;

/// A picture that is only the part of another that changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Partial {
    /// The file of the part, as the table names it.
    pub name: String,
    /// The whole picture it goes over.
    pub base: String,
    /// Where its top left corner goes on the base.
    pub x: i32,
    pub y: i32,
}

/// The rows of `Visual.dat` with a part, in their order.
pub fn partials(table: &Table) -> Result<Vec<Partial>, FormatError> {
    let mut partials = Vec::new();
    for (i, row) in table.rows.iter().enumerate() {
        let invalid = || FormatError::Invalid(format!("Visual.dat row {i}: not a picture"));
        let (Some(Cell::Text(base)), Some(Cell::Text(part))) = (row.get(BASE), row.get(PART))
        else {
            return Err(invalid());
        };
        let (Some(Cell::Number(x)), Some(Cell::Number(y))) = (row.get(X), row.get(Y)) else {
            return Err(invalid());
        };
        if !part.is_empty() {
            partials.push(Partial {
                name: decode_text(part),
                base: decode_text(base),
                x: *x,
                y: *y,
            });
        }
    }
    Ok(partials)
}

/// A part read from a 24-bit BMP, with the opacity the game gives it: none
/// for black (0, 0, 0), which is what does not change, and full for the rest.
/// A PNG part has its own opacity.
pub fn clear_black(part: &mut Picture) {
    for pixel in part.pixels.chunks_exact_mut(4) {
        pixel[3] = if pixel[..3] == [0, 0, 0] { 0 } else { 255 };
    }
}

/// The base with the part drawn over it by its opacity: a pixel without any
/// keeps the base. What falls outside the base is left out.
pub fn compose(base: &Picture, part: &Picture, partial: &Partial) -> Picture {
    let mut out = Picture {
        width: base.width,
        height: base.height,
        pixels: base.pixels.clone(),
    };
    let (width, height) = (i64::from(base.width), i64::from(base.height));
    for y in 0..i64::from(part.height) {
        let row = i64::from(partial.y) + y;
        if !(0..height).contains(&row) {
            continue;
        }
        for x in 0..i64::from(part.width) {
            let column = i64::from(partial.x) + x;
            if !(0..width).contains(&column) {
                continue;
            }
            let from = ((y * i64::from(part.width) + x) * 4) as usize;
            let pixel = &part.pixels[from..from + 4];
            let alpha = u16::from(pixel[3]);
            let to = ((row * width + column) * 4) as usize;
            for (under, &over) in out.pixels[to..to + 3].iter_mut().zip(&pixel[..3]) {
                let mixed = u16::from(over) * alpha + u16::from(*under) * (255 - alpha);
                *under = ((mixed + 127) / 255) as u8;
            }
        }
    }
    out
}

/// An uncompressed BMP of 24 or 32 bits, as RGBA. The game's are all of 24.
pub fn decode_bmp(data: &[u8]) -> Result<Picture, FormatError> {
    let u16_at = |at: usize| {
        data.get(at..at + 2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
    };
    let u32_at = |at: usize| {
        data.get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    if !data.starts_with(b"BM") {
        return Err(FormatError::BadMagic("BMP"));
    }
    let truncated = FormatError::Truncated(data.len());
    let (Some(start), Some(width), Some(height), Some(bits), Some(compression)) = (
        u32_at(10),
        u32_at(18).map(|n| n as i32),
        u32_at(22).map(|n| n as i32),
        u16_at(28),
        u32_at(30),
    ) else {
        return Err(truncated);
    };
    let bytes = match (bits, compression) {
        (24, 0) => 3,
        (32, 0) => 4,
        _ => {
            return Err(FormatError::Invalid(format!(
                "a BMP of {bits} bits, compression {compression}"
            )));
        }
    };
    let (w, h) = (width.unsigned_abs(), height.unsigned_abs());
    if width <= 0 || h == 0 || u64::from(w) * u64::from(h) > MAX_PIXELS {
        return Err(FormatError::Invalid(format!("a {width}x{height} BMP")));
    }
    let stride = (w as usize * bytes).div_ceil(4) * 4;
    let start = start as usize;
    let rows = data
        .get(start..start + stride * h as usize)
        .ok_or(truncated)?;
    let mut pixels = Vec::with_capacity(w as usize * h as usize * 4);
    for y in 0..h as usize {
        // Bottom-up unless the height is negative.
        let row = if height > 0 { h as usize - 1 - y } else { y };
        let row = &rows[row * stride..row * stride + w as usize * bytes];
        for p in row.chunks_exact(bytes) {
            pixels.extend([p[2], p[1], p[0], 255]);
        }
    }
    Ok(Picture {
        width: w,
        height: h,
        pixels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dat::Column;

    fn bmp(width: i32, height: i32, rows: &[&[[u8; 3]]]) -> Vec<u8> {
        let stride = (width as usize * 3).div_ceil(4) * 4;
        let mut data = b"BM".to_vec();
        data.resize(54, 0);
        data[10] = 54;
        data[14] = 40;
        data[18..22].copy_from_slice(&width.to_le_bytes());
        data[22..26].copy_from_slice(&height.to_le_bytes());
        data[26] = 1;
        data[28] = 24;
        for row in rows {
            let start = data.len();
            data.extend(row.iter().flat_map(|[r, g, b]| [*b, *g, *r]));
            data.resize(start + stride, 0);
        }
        data
    }

    fn picture(width: u32, rgb: &[[u8; 3]]) -> Picture {
        Picture {
            width,
            height: rgb.len() as u32 / width,
            pixels: rgb.iter().flat_map(|[r, g, b]| [*r, *g, *b, 255]).collect(),
        }
    }

    #[test]
    fn bmps_are_read_from_the_bottom_unless_negative() {
        let (top, bottom) = ([[1, 2, 3], [4, 5, 6]], [[7, 8, 9], [10, 11, 12]]);
        let expected = picture(2, &[top[0], top[1], bottom[0], bottom[1]]);
        assert_eq!(decode_bmp(&bmp(2, 2, &[&bottom, &top])).unwrap(), expected);
        assert_eq!(decode_bmp(&bmp(2, -2, &[&top, &bottom])).unwrap(), expected);
        let short = bmp(2, 2, &[&bottom]);
        assert!(matches!(decode_bmp(&short), Err(FormatError::Truncated(_))));
        assert!(decode_bmp(b"PNG").is_err());
    }

    #[test]
    fn black_in_a_bmp_part_keeps_the_base() {
        let base = picture(3, &[[9, 9, 9]; 6]);
        let mut part = picture(2, &[[0, 0, 0], [5, 0, 0], [0, 0, 1], [0, 0, 0]]);
        clear_black(&mut part);
        let at = |x, y| Partial {
            name: String::new(),
            base: String::new(),
            x,
            y,
        };
        let drawn = compose(&base, &part, &at(1, 0));
        let expected = [
            [9, 9, 9],
            [9, 9, 9],
            [5, 0, 0],
            [9, 9, 9],
            [0, 0, 1],
            [9, 9, 9],
        ];
        assert_eq!(drawn, picture(3, &expected));
        // Partly outside: only what falls on the base.
        let drawn = compose(&base, &part, &at(2, -1));
        let expected = [
            [9, 9, 9],
            [9, 9, 9],
            [0, 0, 1],
            [9, 9, 9],
            [9, 9, 9],
            [9, 9, 9],
        ];
        assert_eq!(drawn, picture(3, &expected));
    }

    #[test]
    fn a_png_part_is_drawn_by_its_opacity() {
        let base = picture(2, &[[9, 9, 9], [9, 9, 9]]);
        let mut part = picture(2, &[[0, 0, 0], [5, 6, 7]]);
        part.pixels[7] = 0;
        let at = Partial {
            name: String::new(),
            base: String::new(),
            x: 0,
            y: 0,
        };
        // Black with opacity is drawn; a pixel without it is not.
        let drawn = compose(&base, &part, &at);
        assert_eq!(drawn, picture(2, &[[0, 0, 0], [9, 9, 9]]));
        part.pixels[3] = 128;
        let drawn = compose(&base, &part, &at);
        assert_eq!(drawn, picture(2, &[[4, 4, 4], [9, 9, 9]]));
    }

    #[test]
    fn only_rows_with_a_part_are_partials() {
        let row = |base: &str, part: &str, x, y| {
            let mut row = vec![Cell::Number(255); BASE];
            row.extend([
                Cell::Text(base.into()),
                Cell::Text(part.into()),
                Cell::Number(x),
                Cell::Number(y),
            ]);
            row
        };
        let mut columns = vec![Column::Number; BASE];
        columns.extend([Column::Text, Column::Text, Column::Number, Column::Number]);
        let table = Table {
            columns,
            rows: vec![row("A.bmp", "", 0, 0), row("A.bmp", "B.bmp", 55, 38)],
        };
        let expected = Partial {
            name: "B.bmp".into(),
            base: "A.bmp".into(),
            x: 55,
            y: 38,
        };
        assert_eq!(partials(&table).unwrap(), vec![expected]);
        let other = Table {
            columns: vec![Column::Text],
            rows: vec![vec![Cell::Text(b"x".to_vec())]],
        };
        assert!(partials(&other).is_err());
    }
}
