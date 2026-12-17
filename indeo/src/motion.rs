//! Motion compensation of Indeo 5 inter blocks: a block of the reference
//! picture, at whole or half pixels, plus the decoded residual.

/// Writes `blk × blk` pixels to `out` (at `pitch`): the reference block at
/// `src` (same pitch), averaged with its right and/or lower neighbours for
/// half-pixel positions, plus `residual` (at pitch `blk`).
pub(crate) fn predict(
    src: &[i16],
    pitch: usize,
    (half_x, half_y): (bool, bool),
    residual: &[i16; 64],
    out: &mut [i16],
    blk: usize,
) {
    let at = |x: usize, y: usize| i32::from(src[y * pitch + x]);
    for y in 0..blk {
        for x in 0..blk {
            let p = match (half_x, half_y) {
                (false, false) => at(x, y),
                (true, false) => (at(x, y) + at(x + 1, y)) >> 1,
                (false, true) => (at(x, y) + at(x, y + 1)) >> 1,
                (true, true) => (at(x, y) + at(x + 1, y) + at(x, y + 1) + at(x + 1, y + 1)) >> 2,
            };
            out[y * pitch + x] = (p + i32::from(residual[y * blk + x])) as i16;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_pixels_average_down() {
        // 2×2 block from a 3×3 reference.
        let src = [0, 1, 4, 3, 7, 10, -5, 2, 9];
        let mut residual = [0i16; 64];
        residual[..4].copy_from_slice(&[0, 1, 0, -1]);
        let run = |half| {
            let mut out = [0i16; 5];
            predict(&src, 3, half, &residual, &mut out, 2);
            out
        };
        // The residual is at pitch 2, `out` at the reference's pitch 3.
        let pick = |o: [i16; 5]| [o[0], o[1], o[3], o[4]];
        assert_eq!(pick(run((false, false))), [0, 2, 3, 6]);
        assert_eq!(pick(run((true, false))), [0, 3, 5, 7]);
        assert_eq!(pick(run((false, true))), [1, 5, -1, 3]);
        assert_eq!(pick(run((true, true))), [2, 6, 1, 6]);
    }
}
