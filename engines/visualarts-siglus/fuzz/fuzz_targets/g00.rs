#![no_main]

use libfuzzer_sys::fuzz_target;
use visualarts_siglus::lz::{Variant, pack};
use visualarts_siglus::{G00, G00Error, g00};

/// Larger pictures only cost time.
const MAX_PIXELS: i64 = 1 << 16;
const MAX_REGIONS: usize = 24;

fn check(file: &[u8]) {
    let size = g00::size(file);
    if size.is_ok_and(|(width, height)| i64::from(width) * i64::from(height) > MAX_PIXELS) {
        return;
    }
    let Ok(picture) = G00::parse(file) else {
        return;
    };
    assert_eq!(G00::parse(&picture.to_bytes().unwrap()).unwrap(), picture);
    if let Some(jpeg) = picture.jpeg() {
        assert_eq!(picture.whole(), Err(G00Error::IsJpeg));
        let _ = picture.clone().replace_jpeg(jpeg.to_vec());
        return;
    }
    let regions = picture.regions();
    let is_large = |r: &g00::Region| {
        let side = |from: i32, to: i32| i64::from(to) - i64::from(from) + 1;
        !r.is_empty() && side(r.x1, r.x2) * side(r.y1, r.y2) > MAX_PIXELS
    };
    if regions.len() > MAX_REGIONS || regions.iter().any(is_large) {
        return;
    }

    // Without edits nothing changes.
    let whole = picture.whole().unwrap();
    let mut same = picture.clone();
    assert_eq!(same.replace_whole(&whole), Ok(0));
    assert_eq!(same, picture);
    let mut edit = whole.clone();
    for pixel in edit.pixels.chunks_exact_mut(4).step_by(3) {
        pixel.copy_from_slice(&[pixel[1], 9, !pixel[0], 255]);
    }
    let mut edited = picture.clone();
    match edited.replace_whole(&edit) {
        // Everything is inside a part, and nothing is over another.
        Ok(0) => {
            let read = G00::parse(&edited.to_bytes().unwrap()).unwrap();
            let read = read.whole().unwrap();
            let pairs = read.pixels.chunks_exact(4).zip(edit.pixels.chunks_exact(4));
            assert!(
                pairs
                    .into_iter()
                    .all(|(a, b)| a == b || a[3] == 0 && b[3] == 0)
            );
        }
        Ok(lost) => assert!(!regions.is_empty() && lost <= edit.pixels.len() / 4),
        Err(e) => assert_eq!(e, G00Error::NotInPalette),
    }
    picture.is_whole();

    for (i, region) in regions.iter().enumerate() {
        if region.is_empty() {
            assert_eq!(picture.region(i), Err(G00Error::NoRegion(i)));
            continue;
        }
        let alone = picture.region(i).unwrap();
        assert_eq!(picture.layer(i).unwrap().pixels.len(), whole.pixels.len());
        let mut same = picture.clone();
        assert_eq!(same.replace_region(i, &alone), Ok(0));
        assert_eq!(same, picture);
        let mut edit = alone;
        edit.pixels.fill(200);
        same.replace_region(i, &edit).unwrap();
        // What was lost the first time is lost again, and nothing else.
        let once = same.clone();
        same.replace_region(i, &edit).unwrap();
        assert_eq!(same, once);
    }
}

/// A picture of one of the kinds with its data packed.
fn build(kind: u8, [width, height]: [u8; 2], data: &[u8]) -> Vec<u8> {
    let (width, height) = (u16::from(width % 64) + 1, u16::from(height % 64) + 1);
    let pixels = usize::from(width) * usize::from(height);
    let mut file = vec![kind];
    file.extend(width.to_le_bytes());
    file.extend(height.to_le_bytes());
    let mut data = data.to_vec();
    match kind {
        0 => {
            data.resize(pixels * 3, 7);
            file.extend(pack(&data, Variant::PIXELS).unwrap());
        }
        1 => {
            data.resize(2 + 4 * 5 + pixels, 3);
            data[..2].copy_from_slice(&[5, 0]);
            file.extend(pack(&data, Variant::BYTES).unwrap());
        }
        _ => file.extend(regions(&data)),
    }
    file
}

/// Up to four regions, each from 12 bytes: its place, its size, and a part's
/// place and size, whose pixels are made up.
fn regions(data: &[u8]) -> Vec<u8> {
    let specs: Vec<&[u8]> = data.chunks_exact(12).take(4).collect();
    let count = (specs.len() as u32).to_le_bytes();
    let (mut heads, mut index, mut parts) = (count.to_vec(), count.to_vec(), Vec::new());
    for spec in &specs {
        let x = i32::from_le_bytes([spec[0], spec[1], spec[2], spec[3]]);
        let y = i32::from(spec[4] as i8);
        let far = |from: i32, size: u8| from.saturating_add(i32::from(size % 64));
        for value in [x, y, far(x, spec[5]), far(y, spec[6]), 1, 2] {
            heads.extend(value.to_le_bytes());
        }
        let before = parts.len();
        let count = spec[7] % 4;
        if count > 0 {
            let start = parts.len();
            parts.extend([1, 0, count, 0]);
            parts.resize(start + 0x74, 0);
        }
        for n in 0..count {
            let (width, height) = (spec[10] % 32, spec[11] % 32);
            let start = parts.len();
            for value in [spec[8].wrapping_mul(n + 1), spec[9], 0, width, height] {
                parts.extend(u16::from(value).to_le_bytes());
            }
            parts.resize(start + 0x5C, 0);
            let bytes = usize::from(width) * usize::from(height) * 4;
            parts.extend((0..bytes).map(|i| (i as u8).wrapping_mul(spec[8] | 1)));
        }
        let start = 4 + 8 * specs.len() + before;
        index.extend((start as u32).to_le_bytes());
        index.extend(((parts.len() - before) as u32).to_le_bytes());
    }
    let block = pack(&[index, parts].concat(), Variant::BYTES).unwrap();
    [heads, block].concat()
}

// A picture, or a size and the data to build one from.
fuzz_target!(|data: &[u8]| {
    match data.split_first() {
        Some((0, data)) => check(data),
        Some((&kind, data)) => {
            if let Some((&size, data)) = data.split_first_chunk() {
                check(&build(kind % 3, size, data));
            }
        }
        None => {}
    }
});
