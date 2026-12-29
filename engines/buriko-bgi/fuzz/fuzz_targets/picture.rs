#![no_main]

use buriko_bgi::{Picture, PictureInfo};
use libfuzzer_sys::fuzz_target;

/// Larger pictures only cost time.
const MAX_PIXELS: u32 = 1 << 18;

fn check(data: &[u8]) {
    let info = PictureInfo::read(data);
    if info.is_some_and(|info| info.width.saturating_mul(info.height) > MAX_PIXELS) {
        return;
    }
    let Ok(picture) = Picture::decode(data) else {
        return;
    };
    let info = info.unwrap();
    assert_eq!((picture.width, picture.height), (info.width, info.height));
    let pixels = picture.width as usize * picture.height as usize;
    assert_eq!(picture.pixels.len(), pixels * picture.channels);
    // Raw pictures cannot be empty.
    match picture.to_raw() {
        Ok(raw) => assert_eq!(Picture::decode(&raw).unwrap(), picture),
        Err(_) => assert_eq!(pixels, 0),
    }
}

/// Hides a table as the format does; the generator is the one of
/// `FORMATS.md`, with key 0.
fn hide(table: &mut [u8]) {
    let mut key = 0u32;
    for byte in table {
        let low = 20021 * (key & 0xffff);
        let high = (key >> 16)
            .wrapping_mul(20021)
            .wrapping_add(key.wrapping_mul(346))
            .wrapping_add(low >> 16)
            & 0xffff;
        key = (high << 16) + (low & 0xffff) + 1;
        *byte = byte.wrapping_add(high as u8);
    }
}

/// A CompressedBG picture with a valid header, for a table and what follows.
fn compressed(info: [u8; 3], version: u8, unpacked: u16, table: &[u8], rest: &[u8]) -> Vec<u8> {
    let [width, height, bits] = info;
    let mut out = b"CompressedBG___\0".to_vec();
    out.extend([width, 0, height, 0, bits, 0, 0, 0]);
    out.resize(0x20, 0);
    out.extend(u32::from(unpacked).to_le_bytes());
    out.extend([0; 4]); // key
    out.extend((table.len() as u32).to_le_bytes());
    let sum = table.iter().fold(0u8, |sum, b| sum.wrapping_add(*b));
    let xor = table.iter().fold(0, |xor, b| xor ^ b);
    out.extend([sum, xor, version, 0]);
    let start = out.len();
    out.extend(table);
    hide(&mut out[start..]);
    out.extend(rest);
    out
}

/// Takes `count` bytes, or zeros where there are no more.
fn take(data: &mut &[u8], count: usize) -> Vec<u8> {
    let (part, rest) = data.split_at(data.len().min(count));
    *data = rest;
    let mut part = part.to_vec();
    part.resize(count, 0);
    part
}

/// Weights of up to 7 bits, one byte each.
fn weights(data: &mut &[u8], count: usize) -> Vec<u8> {
    let mut weights = take(data, count);
    weights.iter_mut().for_each(|b| *b &= 0x7F);
    weights
}

fn version_1(info: [u8; 3], mut data: &[u8]) -> Vec<u8> {
    let table = weights(&mut data, 256);
    let size = take(&mut data, 2);
    compressed(
        info,
        1,
        u16::from_le_bytes([size[0], size[1]]),
        &table,
        data,
    )
}

/// The rows get what is left in equal parts, each with a right count of
/// coefficients.
fn version_2(info: [u8; 3], mut data: &[u8]) -> Vec<u8> {
    let [width, height, bits] = info;
    let table = take(&mut data, 128);
    let mut rest = weights(&mut data, 0x10 + 0xB0);
    let across = usize::from(width).div_ceil(8);
    let down = usize::from(height).div_ceil(8);
    let planes = if bits == 8 { 1 } else { 3 };
    let parts = down + usize::from(bits == 32);
    let size = data.len() / parts.max(1);
    let (mut offsets, mut stored) = (Vec::new(), Vec::new());
    let start = rest.len() + parts * 4;
    for part in 0..parts {
        offsets.extend(((start + stored.len()) as u32).to_le_bytes());
        if part < down {
            stored.resize(stored.len() + across.div_ceil(8), 0);
            let mut count = across * planes * 64;
            while count >= 0x80 {
                stored.push(count as u8 | 0x80);
                count >>= 7;
            }
            stored.push(count as u8);
            stored.extend(take(&mut data, size));
        } else {
            stored.extend(1u32.to_le_bytes());
            stored.extend(data);
        }
    }
    rest.extend(offsets);
    rest.extend(stored);
    compressed(info, 2, 0, &table, &rest)
}

// A file, or the parts of a CompressedBG picture without the checksum in the
// way.
fuzz_target!(|data: &[u8]| {
    let Some((&kind, rest)) = data.split_first() else {
        return;
    };
    if kind == 0 {
        return check(rest);
    }
    let Some((&[width, height], rest)) = rest.split_first_chunk() else {
        return;
    };
    let info = [width, height, [8, 24, 32][usize::from(kind >> 1) % 3]];
    check(&if kind & 1 == 0 {
        version_1(info, rest)
    } else {
        version_2(info, rest)
    });
});
