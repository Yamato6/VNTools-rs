#![no_main]
use flyingshine_fs::Pack;
use libfuzzer_sys::fuzz_target;
use std::io::Cursor;

fuzz_target!(|data: &[u8]| {
    if let Ok(mut pack) = Pack::from_reader(Cursor::new(data)) {
        let entries = pack.entries().to_vec();
        for e in entries.iter().take(8) {
            let _ = pack.read(e);
        }
    }
});
