#![no_main]

use giga_nexas::dat::Table;
use giga_nexas::fil::Mask;
use giga_nexas::nmv::Nmv;
use giga_nexas::script::Script;
use giga_nexas::spm::{MAGIC, Picture, Spm};
use giga_nexas::text::{self, Document, Translation};
use libfuzzer_sys::fuzz_target;

/// Every text exported and written back in another way.
fn translate(document: Document) {
    let known = text::known_texts([&document]);
    let mut catalog = text::export("a", &document, &known, "", None);
    for message in &mut catalog.messages {
        message.string = format!("{}@v1", message.id);
        text::codes(&message.string);
    }
    let mut translation = Translation::default();
    assert!(translation.add_catalog("a", &catalog).is_empty());
    let applied = translation.apply("a", &document, &known, None);
    assert_eq!(applied.progress.total, catalog.messages.len());
    applied.document.to_bytes();
}

fuzz_target!(|data: &[u8]| {
    let Some((&kind, data)) = data.split_first() else {
        return;
    };
    match kind % 5 {
        0 => {
            if let Ok(mask) = Mask::parse(data) {
                assert_eq!(mask.to_bytes(), data);
            }
        }
        1 => {
            if let Ok(table) = Table::parse(data) {
                assert_eq!(table.to_bytes(), data);
                table.to_csv();
                translate(Document::Table(table));
            }
        }
        2 => {
            if let Ok(nmv) = Nmv::parse(data) {
                for frame in &nmv.frames {
                    let _ = frame.jpegs();
                }
            }
        }
        3 => {
            if let Ok(script) = Script::parse(data) {
                assert_eq!(script.to_bytes(), data);
                script.listing();
                translate(Document::Script(script));
            }
        }
        _ => {
            let Ok(spm) = Spm::parse(&[MAGIC, data].concat()) else {
                return;
            };
            let picture = Picture {
                width: 7,
                height: 5,
                pixels: (0..140).collect(),
            };
            for pattern in &spm.patterns {
                // Large canvases only cost time.
                if pattern.size.iter().all(|&n| n < 256) {
                    let _ = spm.compose(pattern, |_| Some(&picture));
                }
            }
        }
    }
});
