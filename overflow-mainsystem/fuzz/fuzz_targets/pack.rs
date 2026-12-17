#![no_main]
use libfuzzer_sys::fuzz_target;
use overflow_mainsystem::{Pack, pack};
use std::io::Cursor;

fuzz_target!(|data: &[u8]| {
    let _ = pack::parse_index(data, data.len() as u64);
    let _ = pack::unpack_member(data);
    if let Ok(mut pack) = Pack::from_reader(Cursor::new(data)) {
        let entries = pack.entries().to_vec();
        for e in entries.iter().take(8) {
            let _ = pack.read(e);
        }
    }
});
