#![no_main]
use libfuzzer_sys::fuzz_target;
use overflow_mainsystem::ini::{self, Profile, WorkFile};

// UTF-16 profiles give back their bytes unedited and keep an edit; work
// files (ENGINE.INI) parse back from their own bytes, also after the data
// changes and has to be packed again.
fuzz_target!(|data: &[u8]| {
    let mut profile = Profile::parse(data);
    assert_eq!(profile.to_bytes(), data);
    let _ = profile.odd_lines();
    let names: Vec<(String, Vec<String>)> = profile
        .sections()
        .iter()
        .map(|s| {
            (
                s.name.clone(),
                s.entries.iter().map(|(k, _)| k.clone()).collect(),
            )
        })
        .collect();
    // A bounded sample: lookups are linear, by design (files are small).
    for (section, keys) in names.iter().take(32) {
        for key in keys.iter().take(32) {
            let _ = (profile.get(section, key), profile.int(section, key, -1));
        }
    }
    let _ = profile.to_engine_bytes();
    if let Some((section, keys)) = names.first() {
        let key = keys.first().map_or("FuzzKey", String::as_str);
        profile.set_int(section, key, -12_345);
        assert_eq!(profile.int(section, key, 0), -12_345);
        let again = Profile::parse(&profile.to_bytes());
        assert_eq!(again.int(section, key, 0), -12_345);
    }
    profile.set("FuzzSection", "FuzzKey", "value");
    assert_eq!(profile.get("FuzzSection", "FuzzKey"), Some("value"));

    let _ = ini::read_profile(data);
    if let Ok(mut work) = WorkFile::parse(data) {
        let again = WorkFile::parse(&work.to_bytes()).expect("own work file");
        assert_eq!(again.data, work.data);
        work.data.reverse();
        work.data.push(0x41);
        let again = WorkFile::parse(&work.to_bytes()).expect("own edited work file");
        assert_eq!(again.data, work.data);
    }
});
