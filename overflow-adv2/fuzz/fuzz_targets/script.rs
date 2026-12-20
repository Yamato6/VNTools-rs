#![no_main]
use libfuzzer_sys::fuzz_target;
use overflow_adv2::pack::Layout;
use overflow_adv2::script::{self, Script};
use overflow_adv2::text::{self, Library};

// Parse a script, then walk everything a caller can reach from it in both
// engine builds: the listing, the jumps and the text export.
fuzz_target!(|data: &[u8]| {
    let Ok(script) = Script::parse(data) else {
        return;
    };
    for (pc, ins) in script.code.iter().enumerate() {
        let _ = (ins.op(), ins.operand(), ins.jump_target(pc));
    }
    for layout in [Layout::Adv2, Layout::Adv201] {
        let _ = script::disassemble_in(&script, layout);
        let library = Library::from_scripts_in([&script], layout);
        for entry in text::analyze(&script, &library) {
            let _ = script.text(entry.index);
        }
        let _ = text::export("fuzz.obj", &script, &library, "");
    }
});
