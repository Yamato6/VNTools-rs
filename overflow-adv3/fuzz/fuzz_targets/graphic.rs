#![no_main]
use libfuzzer_sys::fuzz_target;
use overflow_adv3::graphic;

// The first byte picks the format; the rest is the file.
fuzz_target!(|data: &[u8]| {
    let Some((&kind, body)) = data.split_first() else {
        return;
    };
    let _ = match kind % 3 {
        0 => graphic::decode_evd(body).map(drop),
        1 => graphic::decode_img(body).map(drop),
        _ => graphic::decode_sprite(body).map(drop),
    };
});
