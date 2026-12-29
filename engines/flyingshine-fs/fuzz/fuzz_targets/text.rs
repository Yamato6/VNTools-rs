#![no_main]
use flyingshine_fs::text::{Kind, Translation, encode_text, export};
use flyingshine_fs::{Script, Statement};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    // First byte: where the script ends and the translation starts.
    let Some((&split, rest)) = data.split_first() else {
        return;
    };
    let split = usize::from(split).min(rest.len());
    let (script, text) = rest.split_at(split * rest.len() / 256);
    let text = String::from_utf8_lossy(text);

    for kind in [Kind::Text, Kind::TextGt] {
        if let Ok(bytes) = encode_text(&text, kind) {
            assert_eq!(bytes.len() % 2, 0);
            if kind == Kind::Text && !text.is_empty() {
                assert!(matches!(Statement::parse(&bytes), Statement::Text(_)));
            }
        }
    }

    // Translate every text of the script into the fuzzed text.
    let script = Script::parse(script);
    let mut catalog = export("f.dsf", &script, "");
    for m in &mut catalog.messages {
        m.string = text.to_string();
    }
    let mut translation = Translation::new();
    translation.add_catalog("f.po", &catalog);
    for fold in [false, true] {
        let (out, _, _) = translation.apply("f.dsf", &script, fold);
        assert_eq!(out.lines.len(), script.lines.len());
    }
});
