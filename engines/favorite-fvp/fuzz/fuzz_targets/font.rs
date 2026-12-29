#![no_main]
use favorite_fvp::font;
use favorite_fvp::text::CharMap;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let map = CharMap::parse("a=ｱ\n").unwrap();
    let Ok((out, changes)) = font::patch(data, &map, Some("Fuzz")) else {
        return;
    };
    // What is written reads back and maps the replacement the same way.
    let (_, again) = font::patch(&out, &map, None).unwrap();
    assert_eq!(again, changes);
});
