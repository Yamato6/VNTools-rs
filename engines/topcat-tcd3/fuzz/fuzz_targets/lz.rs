#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let size = data.first().map_or(0, |&b| b as usize * 37);
    let _ = topcat_tcd3::lz::unpack(data, size);
});
