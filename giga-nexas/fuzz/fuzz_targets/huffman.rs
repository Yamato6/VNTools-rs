#![no_main]

use giga_nexas::huffman;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = huffman::decode(data, data.len() * 4);
    let _ = huffman::decode(data, usize::MAX);
    assert_eq!(
        huffman::decode(&huffman::encode(data), data.len()).unwrap(),
        data
    );
});
