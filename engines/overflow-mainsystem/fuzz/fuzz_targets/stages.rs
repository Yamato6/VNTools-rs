#![no_main]
use libfuzzer_sys::fuzz_target;
use overflow_mainsystem::stages::GameModule;
use overflow_mainsystem::unity_text::{self, Translation};
use vntools_po::Catalog;

// The stage tables of マジカル★ユニティー (M-UNITY.sdll): only the known build
// reads, so seed with it. A module that reads gives a PO catalog that parses
// back, and a translation of every text reaches every line.
fuzz_target!(|data: &[u8]| {
    let Ok(mut module) = GameModule::read(data) else {
        return;
    };
    for stage in &module.stages {
        let _ = stage.scenes().count();
        for c in &stage.commands {
            if let overflow_mainsystem::stages::Command::Battle(b) = c {
                let _ = b.shadow_sprite();
            }
        }
    }

    let mut catalog =
        Catalog::parse(&unity_text::export_module(&module, "en").write()).expect("own catalog");
    for m in &mut catalog.messages {
        m.string = "T".to_owned();
    }
    let mut translation = Translation::new();
    assert!(translation.add_catalog("m-unity.po", &catalog).is_empty());
    let (progress, _) = translation.check_module(&module);
    assert_eq!(progress.translated, progress.total);

    let (progress, _) = translation.apply_module(&mut module);
    assert_eq!(progress.translated, progress.total);
    for line in module.scenes().flat_map(|s| &s.lines) {
        assert_eq!((line.speaker.as_str(), line.text.as_str()), ("T", "T"));
    }
});
