#![no_main]

use libfuzzer_sys::fuzz_target;
use yeti_regista::script::Script;
use yeti_regista::text::{self, CharMap, Translation};

fuzz_target!(|data: &[u8]| {
    let Ok(s) = Script::parse(data, None) else {
        return;
    };
    let map = CharMap::parse("á=ｱ\né=ｲ\n").unwrap();
    let mut catalog = text::export(1, &s, "es", Some(&map));
    // Translations built from the input: longer, shorter, accented.
    for (n, m) in catalog.messages.iter_mut().enumerate() {
        m.string = match n % 4 {
            0 => format!("{}á%N", m.id),
            1 => m.id.chars().take(1).collect(),
            2 => "Sí, también".into(),
            _ => m.id.clone(),
        };
    }
    let mut translation = Translation::new();
    translation.add_catalog("a.po", &catalog);
    for fixed in [false, true] {
        if let Ok(applied) = translation.apply(1, &s, Some(&map), fixed) {
            if fixed {
                assert_eq!(applied.data.len(), s.data().len());
            }
            let again = Script::parse(&applied.data, Some(s.tail())).expect("applied script parses");
            assert_eq!(again.texts().count(), s.texts().count());
        }
    }
});
