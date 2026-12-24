#![no_main]
use libfuzzer_sys::fuzz_target;
use overflow_mainsystem::xml_script::{self, Node, Target, ValueKind};
use overflow_mainsystem::{Translation, XmlScript, text};

// Parse an XML script, walk what a caller can reach from it, then check the
// round trip, before and after a translation is applied.
fuzz_target!(|data: &[u8]| {
    let Ok(mut script) = XmlScript::parse(data) else {
        return;
    };
    let _ = script.listing();
    for node in script.walk() {
        let _ = node.resource_view();
        match node {
            Node::Function { name, args } => {
                if let Some(signature) = xml_script::signature(name) {
                    let _ = signature.accepts(args);
                }
            }
            Node::Value {
                kind: ValueKind::Int,
                text,
            } => {
                if let Ok(n) = text.parse::<i32>() {
                    let _ = xml_script::picture_suffix(n);
                }
            }
            Node::Jump(target) | Node::Call(target) => {
                if let Some(s) = target.value(ValueKind::Str) {
                    let _ = Target::parse(s);
                }
            }
            _ => {}
        }
    }
    let bytes = script.to_bytes();
    let again = XmlScript::parse(&bytes).expect("own output");
    assert_eq!(again, script);

    let entries = text::analyze_xml(&script);
    let _ = text::export_xml("FUZZ", &script, "en");
    let mut translation = Translation::new();
    for e in &entries {
        let _ = text::po_to_xml(&text::xml_to_po(&e.text));
        let translated = format!("<*{}&\"{}\"]]>", e.index % 9, e.text);
        translation.insert("FUZZ", e.index, e.text.clone(), translated);
    }
    let _ = translation.check_xml("FUZZ", &script);
    let _ = translation.apply_xml("FUZZ", &mut script);
    let again = XmlScript::parse(&script.to_bytes()).expect("own translated output");
    assert_eq!(again, script);
});
