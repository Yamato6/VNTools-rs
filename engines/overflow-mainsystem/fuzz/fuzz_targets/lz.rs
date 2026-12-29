#![no_main]
use libfuzzer_sys::fuzz_target;
use overflow_mainsystem::lz;

// The first two bytes are the output size; the rest is the stream. The
// compressor must give back what it was handed.
fuzz_target!(|data: &[u8]| {
    let Some((size, stream)) = data.split_first_chunk::<2>() else {
        return;
    };
    let _ = lz::decompress(stream, usize::from(u16::from_le_bytes(*size)));
    let packed = lz::compress(data);
    let (unpacked, used) = lz::decompress(&packed, data.len()).expect("own stream");
    assert_eq!(unpacked, data);
    assert_eq!(used, packed.len());
});
