#![no_main]
use favorite_fvp::{NewMember, Pack, PackWriter};
use libfuzzer_sys::fuzz_target;
use std::io::Cursor;

fuzz_target!(|data: &[u8]| {
    if let Ok(mut pack) = Pack::from_reader(Cursor::new(data)) {
        let entries = pack.entries().to_vec();
        let order = pack.name_order();
        let mut members = Vec::new();
        let mut contents = Vec::new();
        for e in entries.iter().take(8) {
            if let Ok(bytes) = pack.read(e) {
                members.push(NewMember {
                    name: e.name.clone(),
                    size: bytes.len() as u64,
                });
                contents.push(bytes);
            }
        }
        // Whatever reads back must write and read again the same.
        if members.len() == entries.len()
            && let Ok(mut writer) = PackWriter::with_name_order(Vec::new(), members, &order)
        {
            for bytes in &contents {
                writer.write_member(bytes).unwrap();
            }
            let rebuilt = writer.finish().unwrap();
            let again = Pack::from_reader(Cursor::new(&rebuilt)).unwrap();
            let names: Vec<_> = again.entries().iter().map(|e| &e.name).collect();
            let before: Vec<_> = entries.iter().map(|e| &e.name).collect();
            assert_eq!(names, before);
        }
    }
});
