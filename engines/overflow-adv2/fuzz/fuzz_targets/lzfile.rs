#![no_main]
use libfuzzer_sys::fuzz_target;
use overflow_adv2::lzfile;

fuzz_target!(|data: &[u8]| {
    if let Ok(header) = lzfile::LzHeader::parse(data) {
        let _ = header.is_compressed();
    }
    let _ = lzfile::read(data);
});
