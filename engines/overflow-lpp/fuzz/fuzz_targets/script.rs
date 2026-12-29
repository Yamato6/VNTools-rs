#![no_main]
use libfuzzer_sys::fuzz_target;
use overflow_lpp::refs;
use overflow_lpp::script::{self, Script};
use overflow_lpp::text::{self, Speakers, Translation};

// Parse a script, then walk everything a caller can reach from it: the
// listing, the asset census and the text export. Translating every message
// into itself must apply cleanly and leave the script unchanged.
fuzz_target!(|data: &[u8]| {
    let _ = script::decode_at(data, 0);
    let Ok(script) = Script::parse(data) else {
        return;
    };
    let _ = (script.to_string(), script.code_end());
    let _ = refs::asset_refs(&script);

    let speakers = Speakers::from_scripts([&script]);
    for entry in text::analyze(&script, &speakers) {
        let _ = (entry.text.plain(), entry.text.name_tags());
    }
    let mut catalog = text::export("FUZZ.OBJ", &script, &speakers, "");
    for m in &mut catalog.messages {
        m.string = m.id.clone();
    }
    let mut translation = Translation::new();
    assert!(translation.add_catalog("fuzz.po", &catalog).is_empty());
    let mut copy = script.clone();
    let (progress, issues) = translation.apply("FUZZ.OBJ", &mut copy);
    assert!(issues.is_empty(), "{issues:?}");
    assert_eq!(progress.translated, catalog.messages.len());
    assert_eq!(copy, script);
});
