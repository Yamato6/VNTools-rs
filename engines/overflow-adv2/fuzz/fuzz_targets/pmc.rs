#![no_main]
use libfuzzer_sys::fuzz_target;
use overflow_adv2::pmc::{self, Character};

// Packed and unpacked files both reach the parser.
fuzz_target!(|data: &[u8]| {
    let _ = pmc::unpack(data);
    if let Ok(character) = Character::parse(data) {
        for line in &character.lines {
            let _ = line.event().label();
        }
    }
    let _ = Character::read(data);
});
