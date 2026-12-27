#![no_main]

use giga_nexas::lzss;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = lzss::decode(data, data.len() * 4);
    let _ = lzss::decode(data, usize::MAX);
    assert_eq!(lzss::decode(&lzss::encode(data), data.len()).unwrap(), data);
});
