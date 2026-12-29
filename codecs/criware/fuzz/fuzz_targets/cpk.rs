#![no_main]

use std::collections::BTreeMap;
use std::io::Cursor;

use criware::Cpk;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(mut cpk) = Cpk::new(Cursor::new(data)) else {
        return;
    };
    for entry in cpk.entries().to_vec() {
        let _ = cpk.read(&entry);
    }
    let mut out = Vec::new();
    if cpk.write_itoc(&mut out, &BTreeMap::new()).is_ok() {
        let _ = Cpk::new(Cursor::new(out));
    }
});
