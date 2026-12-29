#![no_main]

use buriko_bgi::Script;
use buriko_bgi::text::{self, Issue, Translation};
use libfuzzer_sys::fuzz_target;

const MAGIC: &[u8] = b"BurikoCompiledScriptVer1.00\0";

/// The string that an instruction pushes, by its number.
fn string(script: &Script, number: usize) -> &[u8] {
    let instruction = script.instructions()[script.pushes()[number]];
    script.string(instruction.string().unwrap())
}

/// Every text, or one of each two, exported and written back in another way.
fn translate(script: &Script, step: usize) {
    let mut catalog = text::export("a", script, "", None);
    let total = catalog.messages.len();
    for message in catalog.messages.iter_mut().step_by(step) {
        message.string = format!("x {}", message.id);
    }
    let asked = total.div_ceil(step);
    let mut translation = Translation::default();
    assert!(translation.add_catalog("a.po", &catalog).is_empty());
    let applied = translation.apply("a", script, None);
    assert_eq!(applied.progress.total, total);
    // What was just exported is neither stale nor unknown.
    let mut skipped = 0;
    for issue in &applied.issues {
        match issue {
            Issue::Encoding { .. } => skipped += 1,
            Issue::Marks { .. } => {}
            other => panic!("{other}"),
        }
    }
    assert_eq!(applied.progress.translated + skipped, asked);
    let new = &applied.script;
    assert_eq!(&Script::parse(new.as_bytes()).unwrap(), new);
    assert_eq!(new.pushes(), script.pushes());

    // The new texts are there and the others are the same.
    let mut expected: Vec<Vec<u8>> = (0..script.pushes().len())
        .map(|number| string(script, number).to_vec())
        .collect();
    let entries = text::entries(script);
    for (entry, message) in entries.iter().zip(&catalog.messages).step_by(step) {
        if let Ok((bytes, _)) = text::encode(&message.string, None) {
            for &number in &entry.numbers {
                expected[number].clone_from(&bytes);
            }
        }
    }
    for (number, expected) in expected.iter().enumerate() {
        assert_eq!(string(new, number), expected);
    }
    text::add_reference(&mut catalog, script, new).unwrap();
}

// A script, or its code without the header in the way.
fuzz_target!(|data: &[u8]| {
    let data = match data.split_first() {
        Some((0, data)) => data.to_vec(),
        Some((_, code)) => [MAGIC, &4u32.to_le_bytes(), code].concat(),
        None => return,
    };
    let Ok(script) = Script::parse(&data) else {
        return;
    };
    assert_eq!(script.as_bytes(), data);
    script.functions();
    script.listing();
    translate(&script, 1);
    translate(&script, 2);
});
