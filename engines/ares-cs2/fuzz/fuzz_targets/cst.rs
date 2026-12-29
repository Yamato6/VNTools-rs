#![no_main]

use ares_cs2::Cst;
use ares_cs2::cst::unpack;
use ares_cs2::text::{self, Issue, Translation};
use libfuzzer_sys::fuzz_target;

/// Every text exported and written back in another way.
fn translate(script: &Cst) {
    let mut catalog = text::export("a.cst", script, "", None);
    for message in &mut catalog.messages {
        message.string = format!("x {}\\w1;", message.id);
    }
    let mut translation = Translation::default();
    assert!(translation.add_catalog("a.po", &catalog).is_empty());
    let applied = translation.apply("a.cst", script, None);
    assert_eq!(applied.progress.total, catalog.messages.len());
    // What was just exported is neither stale nor unknown.
    let mut skipped = 0;
    for issue in &applied.issues {
        match issue {
            Issue::Encoding { .. } => skipped += 1,
            Issue::Codes { .. } | Issue::Cut { .. } | Issue::Long { .. } => {}
            other => panic!("{other}"),
        }
    }
    let progress = applied.progress;
    assert_eq!(progress.translated + skipped, progress.total);
    let back = Cst::parse_unpacked(&applied.script.to_unpacked()).unwrap();
    assert_eq!(back, applied.script);
}

// A script, packed or, without zlib in the way, not.
fuzz_target!(|data: &[u8]| {
    let unpacked = match data.split_first() {
        Some((0, data)) => match unpack(data) {
            Ok(unpacked) => unpacked,
            Err(_) => return,
        },
        Some((_, data)) => data.to_vec(),
        None => return,
    };
    let Ok(script) = Cst::parse_unpacked(&unpacked) else {
        return;
    };
    assert_eq!(script.to_unpacked(), unpacked);
    assert_eq!(Cst::parse(&script.to_bytes()).unwrap(), script);
    script.listing();
    translate(&script);
});
