#![no_main]
use libfuzzer_sys::fuzz_target;

// Packets, each a 16-bit little-endian length then its bytes, decoded in
// order by one decoder, so that inter frames meet a reference picture.
fuzz_target!(|data: &[u8]| {
    let mut decoder = indeo::Decoder::new();
    let mut rest = data;
    while let Some((len, tail)) = rest.split_first_chunk::<2>() {
        let len = usize::from(u16::from_le_bytes(*len)).min(tail.len());
        let (packet, tail) = tail.split_at(len);
        if let Ok(frame) = decoder.decode(packet) {
            assert_eq!(frame.y.len(), frame.width * frame.height);
            assert_eq!(frame.u.len(), frame.chroma_width() * frame.chroma_height());
        }
        rest = tail;
    }
});
