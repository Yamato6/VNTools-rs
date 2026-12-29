#![no_main]

use buriko_bgi::Script;
use buriko_bgi::script::{FUNCTION, MESSAGE, PUSH, PUSH_STRING};
use buriko_bgi::text::{self, CharMap, Issue, Translation};
use libfuzzer_sys::fuzz_target;

/// Operations with a string, a number or nothing.
const CODE: [(u32, Option<Result<u32, &str>>); 20] = [
    (FUNCTION, Some(Err("Voice"))),
    (PUSH_STRING, Some(Err("tos0001"))),
    (FUNCTION, Some(Err("PrintMessage"))),
    (PUSH_STRING, Some(Err("筧"))),
    (PUSH_STRING, Some(Err("「はい」"))),
    (MESSAGE, None),
    (PUSH_STRING, Some(Err("Narration ｱｲｳ&"))),
    (MESSAGE, None),
    (PUSH_STRING, Some(Err("筧"))),
    (PUSH_STRING, Some(Err("<R よ>読</R>む"))),
    (MESSAGE, None),
    (PUSH_STRING, Some(Err("選ぶ"))),
    (9, Some(Ok(2))),
    (FUNCTION, Some(Err("PrintMultiMessage"))),
    (PUSH_STRING, Some(Err("「は？」"))),
    (PUSH_STRING, Some(Err("鈴木"))),
    (PUSH, Some(Ok(0))),
    (FUNCTION, Some(Err("Title"))),
    (PUSH_STRING, Some(Err("題"))),
    (MESSAGE, None),
];

fn script() -> Script {
    let size: usize = CODE.iter().map(|(_, o)| 4 + 4 * o.iter().count()).sum();
    let mut data = b"BurikoCompiledScriptVer1.00\0\x04\0\0\0".to_vec();
    let mut strings = Vec::new();
    for (operation, operand) in CODE {
        data.extend(operation.to_le_bytes());
        let Some(operand) = operand else { continue };
        let value = operand.unwrap_or_else(|text| {
            let offset = (size + strings.len()) as u32;
            strings.extend(text::encode(text, None).unwrap().0);
            strings.push(0);
            offset
        });
        data.extend(value.to_le_bytes());
    }
    data.extend(strings);
    Script::parse(&data).unwrap()
}

// A character map and a text file of the Python tool, split by a NUL.
fuzz_target!(|data: &str| {
    let (map, txt) = data.split_once('\0').unwrap_or(("", data));
    let map = CharMap::parse(map).ok();
    let script = script();
    let mut catalog = text::export("a", &script, "", map.as_ref());
    let total = catalog.messages.len();
    let (texts, _) = text::read_txt(txt);
    text::fill_from_txt(&mut catalog, &script, texts, map.as_ref());

    let mut translation = Translation::default();
    assert!(translation.add_catalog("a.po", &catalog).is_empty());
    let applied = translation.apply("a", &script, map.as_ref());
    assert_eq!(applied.progress.total, total);
    // What was just exported is neither stale nor unknown.
    for issue in &applied.issues {
        assert!(
            matches!(issue, Issue::Encoding { .. } | Issue::Marks { .. }),
            "{issue}"
        );
    }
    // Whatever was written reads back the same.
    let written = applied.script;
    assert_eq!(Script::parse(written.as_bytes()).unwrap(), written);
});
