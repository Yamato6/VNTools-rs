#![no_main]
use libfuzzer_sys::fuzz_target;
use topcat_tcd3::save;

fuzz_target!(|data: &[u8]| {
    let _ = save::Startup::parse(data);
    if let Ok(s) = save::SystemData::parse(data) {
        let _ = s.to_bytes();
    }
    if let Ok(s) = save::SaveSlot::parse(data) {
        let _ = s.to_bytes();
        if let Some(t) = &s.thumbnail {
            let _ = t.bgr();
        }
    }
});
