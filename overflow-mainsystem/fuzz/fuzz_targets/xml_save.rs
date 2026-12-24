#![no_main]
use libfuzzer_sys::fuzz_target;
use overflow_mainsystem::xml_save::slots;
use overflow_mainsystem::{GlobalData, LocalData};

// GLOBAL.DAT and LOCALnnnn.DAT must parse back from their own bytes.
fuzz_target!(|data: &[u8]| {
    if let Ok(g) = GlobalData::parse(data) {
        for (_, value) in &g.globals {
            let _ = (value.as_int(), value.as_str(), value.as_float());
        }
        for table in &g.tables {
            let _ = table.file_and_version();
            let _ = table.flags.first().map(|(n, _)| table.is_set(*n));
            let _ = g.flags(&table.key);
        }
        assert_eq!(GlobalData::parse(&g.to_bytes()).expect("own global"), g);
    }
    if let Ok(l) = LocalData::parse(data) {
        if let Some((_, locals)) = l.last_checkpoint() {
            let progress = locals
                .iter()
                .find(|(n, _)| n == slots::PROGRESS)
                .and_then(|(_, v)| v.as_str());
            let _ = slots::title(2026, 12, 24, 4, 13, 5, slots::progress(progress));
        }
        let _ = l.records.iter().map(|r| r.kind()).count();
        assert_eq!(LocalData::parse(&l.to_bytes()).expect("own local"), l);
    }
});
