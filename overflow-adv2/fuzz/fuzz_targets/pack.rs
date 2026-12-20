#![no_main]
use libfuzzer_sys::fuzz_target;
use overflow_adv2::Pack;
use std::io::Cursor;

// Both layouts are tried by `from_reader`; read the first entries of
// whichever one the input passes for.
fuzz_target!(|data: &[u8]| {
    if let Ok(mut pack) = Pack::from_reader(Cursor::new(data)) {
        let _ = (pack.layout().sample_rate(), pack.trailer(), pack.data_end());
        let entries = pack.entries().to_vec();
        for e in entries.iter().take(8) {
            let _ = pack.find(&e.name);
            let _ = pack.read_raw(e);
            let _ = pack.read(e);
        }
    }
});
