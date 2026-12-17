#![no_main]
use libfuzzer_sys::fuzz_target;
use overflow_mainsystem::save::{self, Flags};
use overflow_mainsystem::{History, Save, SavedHistory};

// Saves and histories must parse back from their own bytes.
fuzz_target!(|data: &[u8]| {
    if let Ok(s) = Save::parse(data) {
        let _ = (s.script(), s.bit_file(), s.timestamp());
        assert_eq!(Save::parse(&s.to_bytes()).expect("own save"), s);
    }
    if let Ok(h) = History::parse(data) {
        assert_eq!(History::parse(&h.to_bytes()).expect("own history"), h);
    }
    if let Ok(h) = SavedHistory::parse(data) {
        assert_eq!(SavedHistory::parse(&h.to_bytes()).expect("own history"), h);
    }
    let flags = Flags(data);
    let _ = (
        flags.systems_set(),
        flags.flags_set(),
        flags.pictures_seen(),
        flags.choices_seen(),
    );
    let _ = save::message_read(data, 12_345);
});
