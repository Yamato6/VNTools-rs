#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let mut input = criware::crilayla::MAGIC.to_vec();
    input.extend_from_slice(data);
    if let Ok(out) = criware::crilayla::decompress(&input) {
        assert!(out.len() >= 0x100);
    }
});
