#![no_main]

use std::io::Cursor;

use giga_nexas::pac::unique_paths;
use giga_nexas::{Member, Pac, PacWriter};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(mut pac) = Pac::new(Cursor::new(data)) else {
        return;
    };
    let entries = pac.entries().to_vec();
    assert_eq!(unique_paths(&entries).len(), entries.len());
    let mut writer = PacWriter::new(Vec::new(), entries.len() as u32, pac.compression()).unwrap();
    for entry in &entries {
        let stored = pac.read_stored(entry).unwrap();
        let member = Member::Stored {
            bytes: &stored,
            size: entry.size,
        };
        // Only a name without its NUL can be refused.
        if writer.write_member(&entry.name_bytes, member).is_err() {
            return;
        }
        let _ = pac.unpack(entry, stored);
    }
    let copy = writer.finish().unwrap();
    let copy = Pac::new(Cursor::new(copy)).unwrap();
    for (a, b) in entries.iter().zip(copy.entries()) {
        assert_eq!(
            (&a.name_bytes, a.size, a.stored),
            (&b.name_bytes, b.size, b.stored)
        );
    }
});
