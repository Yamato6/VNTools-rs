#![no_main]

use giga_nexas::dat::{Cell, Column, Table};
use giga_nexas::text::{self, CharMap, Document, Issue, KnownTexts, Translation};
use libfuzzer_sys::fuzz_target;

const TEXTS: [&str; 4] = [
    "「おはよう」@n今日も@v00250003いい天気だ",
    "@r今日@きょう@は@@ @s2222大きい",
    "ｱｲｳ caf\\e",
    "設定を初期化しますか？",
];

fn document() -> Document {
    Document::Table(Table {
        columns: vec![Column::Number, Column::Text],
        rows: (0..)
            .zip(TEXTS)
            .map(|(i, text)| {
                let bytes = text::encode(text, None).unwrap().0;
                vec![Cell::Number(i), Cell::Text(bytes)]
            })
            .collect(),
    })
}

// A character map and a text file of the Python tool, split by a NUL.
fuzz_target!(|data: &str| {
    let (map, txt) = data.split_once('\0').unwrap_or(("", data));

    // The codes are pieces of the text, in order and apart.
    let mut rest = txt;
    for code in text::codes(txt) {
        assert!(code.starts_with('@'));
        let at = rest.find(code).unwrap();
        rest = &rest[at + code.len()..];
    }

    let map = CharMap::parse(map).ok();
    let document = document();
    let known = KnownTexts::new();
    let mut catalog = text::export("a.dat", &document, &known, "", map.as_ref());
    assert_eq!(catalog.messages.len(), TEXTS.len());
    let (texts, _) = text::read_txt(txt);
    text::fill_from_txt(&mut catalog, texts, map.as_ref());

    let mut translation = Translation::default();
    assert!(translation.add_catalog("a.po", &catalog).is_empty());
    let applied = translation.apply("a.dat", &document, &known, map.as_ref());
    assert_eq!(applied.progress.total, TEXTS.len());
    // What was just exported is neither stale nor unknown.
    for issue in &applied.issues {
        assert!(matches!(
            issue,
            Issue::Encoding { .. } | Issue::Codes { .. }
        ));
    }
    // Whatever was written reads back the same.
    let Document::Table(table) = applied.document else {
        unreachable!()
    };
    assert_eq!(Table::parse(&table.to_bytes()).unwrap(), table);
});
