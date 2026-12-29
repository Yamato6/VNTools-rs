#![no_main]

use buriko_bgi::sound;
use libfuzzer_sys::fuzz_target;

// A sound, and an Ogg file to put in its place.
fuzz_target!(|data: &[u8]| {
    let inside = sound::ogg(data);
    for ogg in inside.into_iter().chain([data]) {
        for original in [None, Some(data)] {
            let Ok(new) = sound::from_ogg(ogg, original) else {
                continue;
            };
            assert_eq!(sound::ogg(&new).unwrap(), ogg);
            // Its own header, but for the sizes, is kept.
            assert_eq!(sound::from_ogg(ogg, Some(&new)).unwrap(), new);
        }
    }
});
