#![no_main]

use libfuzzer_sys::fuzz_target;
use visualarts_siglus::lz::{Variant, pack, sizes, store, unpack};

// A block to unpack, or data to pack.
fuzz_target!(|data: &[u8]| {
    let Some((&kind, data)) = data.split_first() else {
        return;
    };
    let (variant, unit) = if kind & 1 == 0 {
        (Variant::BYTES, 1)
    } else {
        (Variant::PIXELS, 3)
    };
    if kind & 2 == 0 {
        if let Ok(out) = unpack(data, variant) {
            assert_eq!(out.len(), sizes(data).unwrap().1);
        }
        return;
    }
    let data = &data[..data.len() / unit * unit];
    let block = pack(data, variant).unwrap();
    assert_eq!(sizes(&block), Ok((block.len(), data.len())));
    assert_eq!(unpack(&block, variant).unwrap(), data);
    assert_eq!(unpack(&store(data).unwrap(), Variant::BYTES).unwrap(), data);
});
