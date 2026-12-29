#![no_main]
use libfuzzer_sys::fuzz_target;
use overflow_mainsystem::{Script, text};

// Parse a script, then walk everything a caller can reach from it: the
// listing, the call analysis, the text export and the round trip.
fuzz_target!(|data: &[u8]| {
    if let Ok(script) = Script::parse(data) {
        let _ = script.disassemble();
        let heads = script.call_heads();
        for (i, head) in heads.iter().enumerate() {
            let _ = script.command_at(i);
            let _ = script.pushed_string(i);
            if let Some(h) = head {
                let _ = script.command_from_head(*h);
            }
        }
        let _ = script.call_args();
        let _ = text::analyze(&script);
        let _ = text::export("FUZZ.scr", &script, "en");
        let again = Script::parse(&script.to_bytes()).expect("own output");
        assert_eq!(again.to_bytes(), script.to_bytes());
    }
});
