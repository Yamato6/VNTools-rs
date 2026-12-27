#![no_main]

use libfuzzer_sys::fuzz_target;
use yeti_regista::{lzss, unpack_member};

fuzz_target!(|data: &[u8]| {
    let _ = lzss::decode(data);
    let _ = unpack_member(data.to_vec(), false);
    // Anything compresses and decompresses back to itself.
    let packed = lzss::encode(data).expect("small input");
    assert_eq!(lzss::decode(&packed).expect("own output decodes"), data);
});
