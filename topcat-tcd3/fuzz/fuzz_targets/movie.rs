#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(info) = topcat_tcd3::movie::scan(data) {
        let _ = info.duration();
    }
});
