#![no_main]
use libfuzzer_sys::fuzz_target;
use topcat_tcd3::text;

fuzz_target!(|data: &[u8]| {
    let s = String::from_utf8_lossy(data);
    if let Ok(lines) = text::parse_markup(&s) {
        let _ = text::lines_to_markup(&lines);
    }
});
