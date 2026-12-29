#![no_main]
use libfuzzer_sys::fuzz_target;
use overflow_adv3::script::{self, Script};
use overflow_adv3::text;

// Parse a script, then walk everything a caller can reach from it: the
// listing, the decoded operands, and the text analysis.
fuzz_target!(|data: &[u8]| {
    if let Ok(script) = Script::parse(data) {
        let _ = script::disassemble(&script);
        for ins in script.decoded() {
            let _ = ins.op();
            let _ = ins.operand();
        }
        for entry in text::analyze(&script) {
            let _ = script.text(entry.index);
        }
    }
});
