#![no_main]
use libfuzzer_sys::fuzz_target;
use overflow_lpp::Smfd;

// Parse the music stream and convert it to a Standard MIDI File.
fuzz_target!(|data: &[u8]| {
    let Ok(smfd) = Smfd::parse(data) else {
        return;
    };
    assert!(smfd.end <= data.len());
    let smf = smfd.to_smf();
    assert!(smf.starts_with(b"MThd"));
});
