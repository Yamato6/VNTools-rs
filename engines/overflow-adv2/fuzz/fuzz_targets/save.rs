#![no_main]
use libfuzzer_sys::fuzz_target;
use overflow_adv2::save::{self, Flags};

// Save files must parse back from their own bytes.
fuzz_target!(|data: &[u8]| {
    if let Ok(flags) = Flags::parse(data) {
        let _ = flags.nonzero().count();
        assert_eq!(Flags::parse(&flags.to_bytes()).expect("own flags"), flags);
    }
    if let Ok(records) = save::parse_read(data) {
        let bytes = save::write_read(&records);
        assert_eq!(save::parse_read(&bytes).expect("own read records"), records);
    }
    if let Ok(records) = save::parse_switch(data) {
        let bytes = save::write_switch(&records);
        assert_eq!(save::parse_switch(&bytes).expect("own switches"), records);
    }
    let _ = save::patch_level(data);
    let _ = save::stamp_matches(data, b"\x01");
});
