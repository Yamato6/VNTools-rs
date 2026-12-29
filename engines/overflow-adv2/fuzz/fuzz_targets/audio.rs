#![no_main]
use libfuzzer_sys::fuzz_target;
use overflow_adv2::audio;

fuzz_target!(|data: &[u8]| {
    let _ = audio::decode_adp4(data);
    let _ = audio::decode_adps(data);
    let _ = audio::check_midd(data);
});
