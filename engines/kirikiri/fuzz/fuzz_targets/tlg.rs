#![no_main]

use kirikiri::tlg::{decode, encode};
use kirikiri::{Picture, TlgInfo};
use libfuzzer_sys::fuzz_target;

/// Larger pictures only cost time.
const MAX_PIXELS: u32 = 1 << 18;

fn check(file: &[u8]) {
    let info = TlgInfo::parse(file);
    if (info.as_ref()).is_ok_and(|info| info.width * info.height > MAX_PIXELS) {
        return;
    }
    let Ok(picture) = decode(file) else { return };
    let info = info.unwrap();
    assert_eq!((picture.width, picture.height), (info.width, info.height));
    let pixels = picture.width as usize * picture.height as usize;
    assert_eq!(picture.pixels.len(), pixels * picture.channels);
    assert_eq!(decode(&encode(&picture).unwrap()).unwrap(), picture);
}

/// A TLG6 with a valid header and valid filters: a fuzzer hardly gets as many
/// filters as blocks. What is left goes to the colours in equal parts.
fn tlg6([width, height, colours]: [u8; 3], data: &[u8]) -> Vec<u8> {
    let (width, height) = (u32::from(width) + 1, u32::from(height) + 1);
    let colours = [1, 3, 4][usize::from(colours) % 3];
    let mut file = b"TLG6.0\0raw\x1a".to_vec();
    file.extend([colours, 0, 0, 0]);
    file.extend(width.to_le_bytes());
    file.extend(height.to_le_bytes());
    file.extend([0; 4]);

    let rows = height.div_ceil(8) as usize;
    let count = width.div_ceil(8) as usize * rows;
    let (filters, data) = data.split_at(data.len().min(count));
    let mut filters = filters.to_vec();
    filters.resize(count, 0);
    // Eight bytes as they are after each byte of flags.
    let stored: Vec<u8> = (filters.chunks(8))
        .flat_map(|filters| [&[0], filters].concat())
        .collect();
    file.extend((stored.len() as u32).to_le_bytes());
    file.extend(stored);

    let parts = rows * usize::from(colours);
    let size = (data.len() / parts).max(1);
    let mut data = data.chunks(size);
    for _ in 0..parts {
        let part = data.next().unwrap_or_default();
        file.extend((part.len() as u32 * 8).to_le_bytes());
        file.extend(part);
    }
    file
}

// A file, the parts of a TLG6, or pixels to write.
fuzz_target!(|data: &[u8]| {
    let Some((&kind, data)) = data.split_first() else {
        return;
    };
    match kind {
        0 => check(data),
        1 => {
            if let Some((&info, data)) = data.split_first_chunk() {
                check(&tlg6(info, data));
            }
        }
        _ => {
            let Some((&width, data)) = data.split_first() else {
                return;
            };
            let channels = if kind % 2 == 0 { 3 } else { 4 };
            let row = (usize::from(width) + 1) * channels;
            let height = data.len() / row;
            let picture = Picture {
                width: u32::from(width) + 1,
                height: height as u32,
                channels,
                pixels: data[..height * row].to_vec(),
            };
            match encode(&picture) {
                Ok(file) => assert_eq!(decode(&file).unwrap(), picture),
                Err(_) => assert_eq!(height, 0),
            }
        }
    }
});
