#![no_main]

use ares_cs2::Cst;
use ares_cs2::cst::{Kind, Line};
use ares_cs2::text::{self, CharMap, Issue, Translation};
use libfuzzer_sys::fuzz_target;

const LINES: [(Kind, &str); 9] = [
    (Kind::Command, "scene 軽い女？　重い女？"),
    (Kind::Command, "str 155 軽い女？　重い女？"),
    (Kind::Command, "pcm AMA_ama_001_001"),
    (Kind::Name, "天音"),
    (Kind::Text, "「ん？　\\@"),
    (Kind::Text, "\\fnｱｲｳ\\w10; $str60 caf\\n"),
    (Kind::Name, "天音"),
    (Kind::Command, "fselect"),
    (Kind::Command, "0 ama06a 逃げる"),
];

fn script() -> Cst {
    let lines = LINES.map(|(kind, text)| Line {
        mark: 1,
        kind,
        text: text::encode(text, None).unwrap().0,
    });
    Cst {
        blocks: Vec::new(),
        lines: lines.to_vec(),
    }
}

/// Whether each parenthesis closes one that is open, and all are closed.
fn is_balanced(text: &str) -> bool {
    let mut depth = 0;
    for b in text.bytes() {
        match b {
            b'(' => depth += 1,
            b')' => depth -= 1,
            _ => {}
        }
        if depth < 0 {
            return false;
        }
    }
    depth == 0
}

// A character map and a text file of the Python tool, split by a NUL.
fuzz_target!(|data: &str| {
    let (map, txt) = data.split_once('\0').unwrap_or(("", data));

    // The codes are pieces of the text, in order and apart.
    let mut rest = txt;
    for code in text::codes(txt) {
        assert!(code.starts_with(['\\', '$']));
        let at = rest.find(code).unwrap();
        rest = &rest[at + code.len()..];
    }

    for index in 0..4 {
        text::argument(txt, index);
    }
    // What the messages advise for a text with spaces.
    if !txt.is_empty() && is_balanced(txt) {
        let shown = text::argument(&format!("0 a (:{txt})"), 2);
        assert_eq!(shown.as_deref(), Some(txt));
    }

    let map = CharMap::parse(map).ok();
    let script = script();
    let mut catalog = text::export("a.cst", &script, "", map.as_ref());
    let total = catalog.messages.len();
    let (texts, _) = text::read_txt(txt);
    text::fill_from_txt(&mut catalog, &script, texts, map.as_ref());

    let mut translation = Translation::default();
    assert!(translation.add_catalog("a.po", &catalog).is_empty());
    let applied = translation.apply("a.cst", &script, map.as_ref());
    assert_eq!(applied.progress.total, total);
    // What was just exported is neither stale nor unknown.
    for issue in &applied.issues {
        assert!(matches!(
            issue,
            Issue::Encoding { .. } | Issue::Codes { .. } | Issue::Cut { .. } | Issue::Long { .. }
        ));
    }
    // Whatever was written reads back the same.
    let written = applied.script;
    assert_eq!(
        Cst::parse_unpacked(&written.to_unpacked()).unwrap(),
        written
    );
});
