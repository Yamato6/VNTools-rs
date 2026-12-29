#![no_main]

use std::io::Cursor;

use libfuzzer_sys::fuzz_target;
use willplus_advhd::Arc;
use willplus_advhd::arc::write_arc;

fuzz_target!(|data: &[u8]| {
    let Ok(mut arc) = Arc::from_reader(Cursor::new(data)) else {
        return;
    };
    let entries = arc.entries().to_vec();
    let mut members = Vec::new();
    for entry in &entries {
        let bytes = arc.read(entry).expect("checked when opened");
        members.push((entry.name.clone(), entry.ext.clone(), bytes));
    }
    // Whatever the writer accepts reads back as the same members.
    if let Ok(bytes) = write_arc(Vec::new(), &members) {
        let mut again = Arc::from_reader(Cursor::new(bytes)).expect("written pack reads");
        assert_eq!(again.entries().len(), members.len());
        for (entry, (name, ext, data)) in again.entries().to_vec().iter().zip(&members) {
            assert_eq!((&entry.name, &entry.ext), (name, ext));
            assert_eq!(&again.read(entry).unwrap(), data);
        }
    }
});
