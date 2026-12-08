#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = mpeg1::ps::units(data).count();
    for frame in mpeg1::video_frames(data).take(4) {
        if frame.is_err() {
            break;
        }
    }
    let _ = mpeg1::audio_samples(data);
});
