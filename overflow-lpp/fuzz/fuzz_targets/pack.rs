#![no_main]
use libfuzzer_sys::fuzz_target;
use overflow_lpp::Pack;
use overflow_lpp::pack::{decode_key, encode_key};
use std::io::Cursor;

// Read the index, then the first members, and look each one up by the
// name rebuilt from its key.
fuzz_target!(|data: &[u8]| {
    let Ok(mut pack) = Pack::from_reader(Cursor::new(data)) else {
        return;
    };
    let _ = (pack.index_sectors(), pack.buckets().len());
    let entries = pack.entries().to_vec();
    for e in entries.iter().take(8) {
        let _ = encode_key(&decode_key(&e.key));
        let _ = pack.find(&e.name);
        let _ = pack.read(e);
    }
});
