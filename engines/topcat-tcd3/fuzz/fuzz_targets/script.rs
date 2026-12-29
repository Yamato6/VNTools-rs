#![no_main]
use libfuzzer_sys::fuzz_target;
use topcat_tcd3::{Script, tct, text};

// The input is a .TCT member; if it does not unpack, it is tried as
// bytecode directly.
fuzz_target!(|data: &[u8]| {
    let code = tct::unpack(data).unwrap_or_else(|_| data.to_vec());
    if let Ok(script) = Script::parse(&code) {
        let speakers = text::speaker_names([&script]);
        let _ = text::analyze(&script, &speakers);
        let _ = text::messages(&script, &speakers);
    }
});
