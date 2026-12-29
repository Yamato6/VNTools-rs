#![no_main]
use libfuzzer_sys::fuzz_target;
use overflow_lpp::save::{FILE_SIZE, Save, Stamp};

// A slot either is too short or reads back to the same bytes, and the
// label the engine would write for it always passes its own checks. Any
// text reads as a label.
fuzz_target!(|data: &[u8]| {
    let _ = Stamp::parse(&String::from_utf8_lossy(data));
    let Ok(save) = Save::parse(data) else {
        assert!(data.len() < FILE_SIZE);
        return;
    };
    assert_eq!(save.to_bytes(), &data[..FILE_SIZE]);
    let _ = (save.script(), save.resume_pc(), save.flags_set().len());
    let label = save.label(1999, 12, 3, 21, 5);
    let mut sealed = save.clone();
    sealed.seal();
    assert!(sealed.matches(&Stamp::parse(&label)), "{label}");
});
