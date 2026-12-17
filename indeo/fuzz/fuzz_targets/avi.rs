#![no_main]
use indeo::Avi;
use libfuzzer_sys::fuzz_target;
use std::io::Cursor;

// Open an AVI, then read and decode a few of its chunks.
fuzz_target!(|data: &[u8]| {
    let Ok(mut avi) = Avi::new(Cursor::new(data)) else {
        return;
    };
    if let Some(video) = avi.video() {
        let _ = (video.fps(), video.frame_micros());
        let mut decoder = indeo::Decoder::new();
        for i in 0..video.frame_count().min(4) {
            if let Ok(packet) = avi.read_video(i) {
                let _ = decoder.decode(&packet);
            }
        }
    }
    if let Some(audio) = avi.audio().cloned() {
        if let Ok(sound) = avi.read_audio() {
            let _ = audio.decode(&sound);
        }
    }
});
