#![no_main]
use libfuzzer_sys::fuzz_target;
use overflow_lpp::script::Text;

// Markup that parses must be written back to markup that parses into the
// same text (what translators edit in the PO files).
fuzz_target!(|data: &[u8]| {
    let Ok(markup) = std::str::from_utf8(data) else {
        return;
    };
    let Ok(text) = Text::from_markup(markup) else {
        return;
    };
    let _ = (text.plain(), text.name_tags(), text.to_string());
    let again = Text::from_markup(&text.markup()).expect("written markup parses");
    assert_eq!(again, text);
});
