#![no_main]
use libfuzzer_sys::fuzz_target;
use overflow_adv2::lzss;

// The first four bytes are the expected output size; literal-only streams
// must decode back to their input.
fuzz_target!(|data: &[u8]| {
    let Some((size, body)) = data.split_first_chunk::<4>() else {
        return;
    };
    let out_len = u32::from_le_bytes(*size) as usize;
    let _ = lzss::decompress(body, out_len);
    let packed = lzss::encode_literals(body);
    assert_eq!(
        lzss::decompress(&packed, body.len()).expect("own stream"),
        body
    );
});
