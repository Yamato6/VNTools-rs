#![no_main]

use libfuzzer_sys::fuzz_target;
use willplus_advhd::Script;
use willplus_advhd::text::{self, CharMap, Translation};

// The input is a decrypted script; its start is also read as a character
// map and as a Python text file.
fuzz_target!(|data: &[u8]| {
    let head = String::from_utf8_lossy(&data[..data.len().min(256)]);
    let _ = text::read_txt(&head);
    let _ = CharMap::parse(&head);

    let Ok(script) = Script::parse(data.to_vec()) else {
        return;
    };
    let map = CharMap::parse("á=ｱ\n").unwrap();
    let mut catalog = text::export("FUZZ.wsc", &script, "es", Some(&map));
    for (i, m) in catalog.messages.iter_mut().enumerate() {
        m.string = match i % 3 {
            0 => format!("{}á", m.id),
            1 => String::from("ñ"),
            _ => String::new(),
        };
    }
    let mut t = Translation::new();
    let _ = t.add_catalog("fuzz.po", &catalog);
    for fixed in [false, true] {
        let Ok(applied) = t.apply("FUZZ.wsc", &script, Some(&map), fixed) else {
            continue;
        };
        if fixed {
            assert_eq!(applied.data.len(), script.data().len());
        }
        let again = Script::parse(applied.data).expect("applied script parses");
        assert_eq!(again.instrs().len(), script.instrs().len());
    }
});
