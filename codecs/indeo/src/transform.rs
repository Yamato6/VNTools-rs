//! Inverse slant transforms of Indeo 5 and the DC-only shortcut.
//!
//! The slant transform is done as butterflies and two "reflections"
//! (rotations approximated with shifts). The first pass (columns) keeps
//! full precision, the second (rows) halves with rounding.

/// `(a + b, a - b)`.
#[inline]
fn bfly(a: i32, b: i32) -> (i32, i32) {
    (a + b, a - b)
}

/// Reflection with factors 1/2 and 5/4.
#[inline]
fn reflect(a: i32, b: i32) -> (i32, i32) {
    (((a + b * 2 + 2) >> 2) + a, ((a * 2 - b + 2) >> 2) - b)
}

/// Reflection with factors 1/2 and 7/8 (first stage of the 8-point
/// transform).
#[inline]
fn part4(a: i32, b: i32) -> (i32, i32) {
    (b + ((a * 4 - b + 4) >> 3), a + ((-a - b * 4 + 4) >> 3))
}

/// One 8-point inverse slant transform over `v[0..8]` (coefficients in
/// natural order), then `post` on each output.
#[inline]
fn slant8(v: [i32; 8], post: impl Fn(i32) -> i32) -> [i32; 8] {
    let [s1, s4, s8, s5, s2, s6, s3, s7] = v;
    let (t4, t5) = part4(s4, s5);
    let (t1, t5) = bfly(s1, t5);
    let (t2, t6) = bfly(s2, s6);
    let (t7, t3) = bfly(s7, s3);
    let (t4, t8) = bfly(t4, s8);

    let (t1, t2) = bfly(t1, t2);
    let (t4, t3) = reflect(t4, t3);
    let (t5, t6) = bfly(t5, t6);
    let (t8, t7) = reflect(t8, t7);
    let (t1, t4) = bfly(t1, t4);
    let (t2, t3) = bfly(t2, t3);
    let (t5, t8) = bfly(t5, t8);
    let (t6, t7) = bfly(t6, t7);
    [t1, t2, t3, t4, t5, t6, t7, t8].map(post)
}

#[inline]
fn slant4(v: [i32; 4], post: impl Fn(i32) -> i32) -> [i32; 4] {
    let [s1, s4, s2, s3] = v;
    let (t1, t2) = bfly(s1, s2);
    let (t4, t3) = reflect(s4, s3);
    let (t1, t4) = bfly(t1, t4);
    let (t2, t3) = bfly(t2, t3);
    [t1, t2, t3, t4].map(post)
}

fn keep(x: i32) -> i32 {
    x
}

fn halve(x: i32) -> i32 {
    (x + 1) >> 1
}

/// 2D inverse slant 8×8 of `coeffs` (row major) into `out` at `pitch`.
/// `columns[c]` says whether column `c` has any non-zero coefficient.
pub(crate) fn slant8x8(coeffs: &[i32; 64], columns: &[bool; 8], out: &mut [i16], pitch: usize) {
    let mut tmp = [0i32; 64];
    for c in 0..8 {
        if !columns[c] {
            continue;
        }
        let col = slant8(std::array::from_fn(|r| coeffs[r * 8 + c]), keep);
        for (r, v) in col.into_iter().enumerate() {
            tmp[r * 8 + c] = v;
        }
    }
    for r in 0..8 {
        let row: [i32; 8] = tmp[r * 8..r * 8 + 8].try_into().unwrap();
        let line = &mut out[r * pitch..r * pitch + 8];
        if row.iter().all(|&v| v == 0) {
            line.fill(0);
        } else {
            for (o, v) in line.iter_mut().zip(slant8(row, halve)) {
                *o = v as i16;
            }
        }
    }
}

/// 2D inverse slant 4×4; see [`slant8x8`].
pub(crate) fn slant4x4(coeffs: &[i32; 64], columns: &[bool; 8], out: &mut [i16], pitch: usize) {
    let mut tmp = [0i32; 16];
    for c in 0..4 {
        if !columns[c] {
            continue;
        }
        let col = slant4(std::array::from_fn(|r| coeffs[r * 4 + c]), keep);
        for (r, v) in col.into_iter().enumerate() {
            tmp[r * 4 + c] = v;
        }
    }
    for r in 0..4 {
        let row: [i32; 4] = tmp[r * 4..r * 4 + 4].try_into().unwrap();
        let line = &mut out[r * pitch..r * pitch + 4];
        if row.iter().all(|&v| v == 0) {
            line.fill(0);
        } else {
            for (o, v) in line.iter_mut().zip(slant4(row, halve)) {
                *o = v as i16;
            }
        }
    }
}

/// A block whose only coefficient is the DC: every pixel is `dc / 2`.
pub(crate) fn dc_only(dc: i32, out: &mut [i16], pitch: usize, size: usize) {
    let v = ((dc + 1) >> 1) as i16;
    for r in 0..size {
        out[r * pitch..r * pitch + size].fill(v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lone_dc_is_flat_like_the_shortcut() {
        for dc in [-300, -7, 0, 1, 2, 5, 64, 1000] {
            let mut coeffs = [0; 64];
            coeffs[0] = dc;
            let mut columns = [false; 8];
            columns[0] = dc != 0;
            let mut full = vec![0i16; 64];
            slant8x8(&coeffs, &columns, &mut full, 8);
            let mut short = vec![0i16; 64];
            dc_only(dc, &mut short, 8, 8);
            assert_eq!(full, short, "8x8 dc {dc}");

            let mut full = vec![0i16; 16];
            slant4x4(&coeffs, &columns, &mut full, 4);
            let mut short = vec![0i16; 16];
            dc_only(dc, &mut short, 4, 4);
            assert_eq!(full, short, "4x4 dc {dc}");
        }
    }
}
