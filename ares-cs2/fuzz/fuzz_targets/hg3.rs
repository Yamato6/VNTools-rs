#![no_main]

use ares_cs2::Hg3;
use ares_cs2::hg3::{Info, Streams};
use libfuzzer_sys::fuzz_target;

/// Large pictures only cost time.
fn is_small(info: &Info) -> bool {
    info.width < 256 && info.height < 256
}

fn check_pixels(info: &Info, rgba: &[u8]) {
    let streams = Streams::encode(info, rgba).unwrap();
    assert_eq!(streams.decode(info).unwrap(), rgba);
}

fn check_file(data: &[u8]) {
    let Ok(mut picture) = Hg3::parse(data) else {
        return;
    };
    // Not always the same bytes: a last section may declare its size.
    assert_eq!(Hg3::parse(&picture.to_bytes()).unwrap(), picture);
    let mut changed = Vec::new();
    for frame in &mut picture.frames {
        let Ok(info) = frame.info() else { continue };
        if !is_small(&info) {
            continue;
        }
        if let Ok(rgba) = frame.decode() {
            check_pixels(&info, &rgba);
        }
        let mut rgba = vec![255; (info.width * info.height * 4) as usize];
        for (i, pixel) in rgba.chunks_exact_mut(4).enumerate() {
            pixel[..3].fill((i / 7) as u8);
        }
        if frame.set_pixels(info.width, info.height, &rgba).is_ok() {
            assert_eq!(frame.decode().unwrap(), rgba);
            changed.push((frame.id, rgba));
        }
    }
    let again = Hg3::parse(&picture.to_bytes()).unwrap();
    assert_eq!(again, picture);
    for (id, rgba) in changed {
        let mut frames = again.frames.iter().filter(|f| f.id == id);
        assert!(frames.any(|f| f.decode().is_ok_and(|pixels| pixels == rgba)));
    }
}

// A file, or the streams of a picture without zlib in the way.
fuzz_target!(|data: &[u8]| {
    let Some((&[kind, width, height, split], rest)) = data.split_first_chunk() else {
        return;
    };
    let info = Info {
        width: width.into(),
        height: height.into(),
        bpp: if kind & 4 == 0 { 32 } else { 24 },
        x: 0,
        y: 0,
        canvas_width: 640,
        canvas_height: 480,
    };
    match kind % 4 {
        0 => {
            let (control, data) = rest.split_at(rest.len().min(split.into()));
            let streams = Streams {
                data: data.to_vec(),
                control: control.to_vec(),
            };
            if let Ok(rgba) = streams.decode(&info) {
                check_pixels(&info, &rgba);
            }
        }
        1 => {
            let size = usize::from(width) * usize::from(height) * 4;
            if size == 0 || rest.is_empty() {
                return;
            }
            let mut rgba: Vec<u8> = rest.iter().copied().cycle().take(size).collect();
            if info.bpp == 24 {
                rgba.chunks_exact_mut(4).for_each(|p| p[3] = 255);
            }
            check_pixels(&info, &rgba);
        }
        _ => check_file(&data[1..]),
    }
});
