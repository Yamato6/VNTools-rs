#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let mut decoder = mpeg1::VideoDecoder::new();
    let half = data.len() / 2;
    if decoder.push(&data[..half]).is_ok() && decoder.push(&data[half..]).is_ok() {
        let _ = decoder.finish();
    }
});
