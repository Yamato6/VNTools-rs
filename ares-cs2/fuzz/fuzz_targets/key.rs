#![no_main]

use ares_cs2::key::{key_from_passphrase, passphrase_from_program, passphrase_from_startup};
use libfuzzer_sys::fuzz_target;

// The resources of a program, and the settings.
fuzz_target!(|data: &[u8]| {
    for text in [passphrase_from_program(data), passphrase_from_startup(data)]
        .into_iter()
        .flatten()
    {
        assert!(!text.is_empty());
        key_from_passphrase(&text);
    }
});
