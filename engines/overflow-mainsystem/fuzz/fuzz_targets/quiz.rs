#![no_main]
use libfuzzer_sys::fuzz_target;
use overflow_mainsystem::quiz::Quiz;
use overflow_mainsystem::unity_text::{self, Translation};
use vntools_po::Catalog;

// The quiz of マジカル★ユニティー (DATA.INI): an unedited quiz gives back its
// bytes; its PO catalog parses back; a translation of every text applies and
// the edited file reads back with it.
fuzz_target!(|data: &[u8]| {
    let Ok(mut quiz) = Quiz::parse(data) else {
        return;
    };
    assert_eq!(quiz.to_bytes(), data);

    let mut catalog =
        Catalog::parse(&unity_text::export_quiz(&quiz, "en").write()).expect("own catalog");
    for m in &mut catalog.messages {
        m.string = "T".to_owned();
    }
    let mut translation = Translation::new();
    assert!(translation.add_catalog("data.po", &catalog).is_empty());
    let (progress, _) = translation.check_quiz(&quiz);
    assert_eq!(progress.translated, progress.total);

    let (progress, issues) = translation.apply_quiz(&mut quiz);
    assert_eq!(progress.translated, progress.total);
    assert!(issues.is_empty(), "{issues:?}");
    for q in &quiz.questions {
        assert_eq!(q.lines, ["T", "", ""]);
        assert!(q.answers.iter().all(|a| a == "T"));
    }
    let again = Quiz::parse(&quiz.to_bytes()).expect("own edited quiz");
    assert_eq!(again.questions, quiz.questions);
});
