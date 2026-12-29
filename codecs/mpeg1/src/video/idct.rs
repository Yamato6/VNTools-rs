//! 8×8 inverse DCT.
//!
//! MPEG-1 leaves the IDCT to the decoder within an accuracy bound (IEEE
//! 1180), so decoders differ in the last bit. This is the integer
//! Loeffler–Ligtenberg–Moschytz algorithm of the Independent JPEG Group's
//! `jrevdct.c` (rows first, 13-bit constants, 2 extra bits between the
//! passes), which is also what FFmpeg uses with `-idct int`; that makes
//! its output comparable pixel for pixel. This file is based in part on
//! the work of the Independent JPEG Group.

const CONST_BITS: u32 = 13;
const PASS1_BITS: u32 = 2;

const FIX_0_298631336: i32 = 2446;
const FIX_0_390180644: i32 = 3196;
const FIX_0_541196100: i32 = 4433;
const FIX_0_765366865: i32 = 6270;
const FIX_0_899976223: i32 = 7373;
const FIX_1_175875602: i32 = 9633;
const FIX_1_501321110: i32 = 12299;
const FIX_1_847759065: i32 = 15137;
const FIX_1_961570560: i32 = 16069;
const FIX_2_053119869: i32 = 16819;
const FIX_2_562915447: i32 = 20995;
const FIX_3_072711026: i32 = 25172;

fn descale(x: i32, n: u32) -> i32 {
    (x.wrapping_add(1 << (n - 1))) >> n
}

/// One 1-D pass over 8 values `d`, returning them before descaling.
fn butterfly(d: [i32; 8]) -> [i32; 8] {
    // Even part.
    let z1 = (d[2] + d[6]).wrapping_mul(FIX_0_541196100);
    let tmp2 = z1.wrapping_add(d[6].wrapping_mul(-FIX_1_847759065));
    let tmp3 = z1.wrapping_add(d[2].wrapping_mul(FIX_0_765366865));
    let tmp0 = (d[0] + d[4]) << CONST_BITS;
    let tmp1 = (d[0] - d[4]) << CONST_BITS;
    let tmp10 = tmp0.wrapping_add(tmp3);
    let tmp13 = tmp0.wrapping_sub(tmp3);
    let tmp11 = tmp1.wrapping_add(tmp2);
    let tmp12 = tmp1.wrapping_sub(tmp2);

    // Odd part.
    let (o0, o1, o2, o3) = (d[7], d[5], d[3], d[1]);
    let z1 = o0 + o3;
    let z2 = o1 + o2;
    let z3 = o0 + o2;
    let z4 = o1 + o3;
    let z5 = (z3 + z4).wrapping_mul(FIX_1_175875602);
    let o0 = o0.wrapping_mul(FIX_0_298631336);
    let o1 = o1.wrapping_mul(FIX_2_053119869);
    let o2 = o2.wrapping_mul(FIX_3_072711026);
    let o3 = o3.wrapping_mul(FIX_1_501321110);
    let z1 = z1.wrapping_mul(-FIX_0_899976223);
    let z2 = z2.wrapping_mul(-FIX_2_562915447);
    let z3 = z3.wrapping_mul(-FIX_1_961570560).wrapping_add(z5);
    let z4 = z4.wrapping_mul(-FIX_0_390180644).wrapping_add(z5);
    let o0 = o0.wrapping_add(z1).wrapping_add(z3);
    let o1 = o1.wrapping_add(z2).wrapping_add(z4);
    let o2 = o2.wrapping_add(z2).wrapping_add(z3);
    let o3 = o3.wrapping_add(z1).wrapping_add(z4);

    [
        tmp10.wrapping_add(o3),
        tmp11.wrapping_add(o2),
        tmp12.wrapping_add(o1),
        tmp13.wrapping_add(o0),
        tmp13.wrapping_sub(o0),
        tmp12.wrapping_sub(o1),
        tmp11.wrapping_sub(o2),
        tmp10.wrapping_sub(o3),
    ]
}

/// Inverse DCT of `block` (natural order, row = vertical frequency) in
/// place; results are the spatial values, not yet clamped.
pub(crate) fn idct(block: &mut [i16; 64]) {
    // Rows; intermediate values are kept in 16 bits, as in the original.
    for row in block.chunks_exact_mut(8) {
        let d: [i32; 8] = std::array::from_fn(|i| i32::from(row[i]));
        if d[1..].iter().all(|&v| v == 0) {
            let dc = (d[0] << PASS1_BITS) as i16;
            row.fill(dc);
            continue;
        }
        let out = butterfly(d);
        for (r, v) in row.iter_mut().zip(out) {
            *r = descale(v, CONST_BITS - PASS1_BITS) as i16;
        }
    }
    // Columns, also removing the factor 8 of the 2-D transform.
    for col in 0..8 {
        let d: [i32; 8] = std::array::from_fn(|i| i32::from(block[i * 8 + col]));
        let out = butterfly(d);
        for (i, v) in out.into_iter().enumerate() {
            block[i * 8 + col] = descale(v, CONST_BITS + PASS1_BITS + 3) as i16;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The defining formula, in double precision.
    fn reference(block: &[i16; 64]) -> [f64; 64] {
        let c = |u: usize| if u == 0 { 0.5f64.sqrt() } else { 1.0 };
        let mut out = [0.0; 64];
        for y in 0..8 {
            for x in 0..8 {
                let mut sum = 0.0;
                for v in 0..8 {
                    for u in 0..8 {
                        sum += c(u)
                            * c(v)
                            * f64::from(block[v * 8 + u])
                            * ((2 * x + 1) as f64 * u as f64 * std::f64::consts::PI / 16.0).cos()
                            * ((2 * y + 1) as f64 * v as f64 * std::f64::consts::PI / 16.0).cos();
                    }
                }
                out[y * 8 + x] = sum / 4.0;
            }
        }
        out
    }

    /// The IEEE 1180 accuracy test, on fewer blocks: random coefficients
    /// from the forward DCT of random pixels in -L..=H.
    #[test]
    fn meets_the_ieee_1180_bounds() {
        let mut seed = 1u64;
        let mut rand = move |lo: i32, hi: i32| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            lo + ((seed >> 33) % (hi - lo + 1) as u64) as i32
        };
        for (lo, hi) in [(-256, 255), (-5, 5), (-300, 300)] {
            let blocks = 2000;
            let mut err_sum = [0i64; 64];
            let mut sq_sum = [0i64; 64];
            let mut peak = 0;
            for _ in 0..blocks {
                // Forward DCT in double precision, rounded and clamped.
                let pixels: [f64; 64] = std::array::from_fn(|_| f64::from(rand(lo, hi)));
                let c = |u: usize| if u == 0 { 0.5f64.sqrt() } else { 1.0 };
                let coef: [i16; 64] = std::array::from_fn(|i| {
                    let (v, u) = (i / 8, i % 8);
                    let mut s = 0.0;
                    for y in 0..8 {
                        for x in 0..8 {
                            s += pixels[y * 8 + x]
                                * ((2 * x + 1) as f64 * u as f64 * std::f64::consts::PI / 16.0)
                                    .cos()
                                * ((2 * y + 1) as f64 * v as f64 * std::f64::consts::PI / 16.0)
                                    .cos();
                        }
                    }
                    (s * c(u) * c(v) / 4.0).round().clamp(-2048.0, 2047.0) as i16
                });
                let want = reference(&coef);
                let mut got = coef;
                idct(&mut got);
                for i in 0..64 {
                    let w = want[i].round().clamp(-256.0, 255.0) as i64;
                    let g = i64::from(got[i]).clamp(-256, 255);
                    let e = g - w;
                    peak = peak.max(e.abs());
                    err_sum[i] += e;
                    sq_sum[i] += e * e;
                }
            }
            let n = blocks as f64;
            assert!(peak <= 1, "peak error {peak}");
            let worst_mse = sq_sum.iter().map(|&s| s as f64 / n).fold(0.0, f64::max);
            let worst_mean = err_sum
                .iter()
                .map(|&s| (s as f64 / n).abs())
                .fold(0.0, f64::max);
            let overall_mse = sq_sum.iter().sum::<i64>() as f64 / (n * 64.0);
            assert!(worst_mse <= 0.06, "{worst_mse}");
            assert!(worst_mean <= 0.015, "{worst_mean}");
            assert!(overall_mse <= 0.02, "{overall_mse}");
        }
    }

    #[test]
    fn dc_only_is_flat() {
        let mut b = [0i16; 64];
        b[0] = 80;
        idct(&mut b);
        assert!(b.iter().all(|&v| v == 10));
    }
}
