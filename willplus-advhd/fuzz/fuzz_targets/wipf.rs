#![no_main]

use libfuzzer_sys::fuzz_target;
use willplus_advhd::Wipf;
use willplus_advhd::wipf::{lzss_decode, lzss_encode};

fuzz_target!(|data: &[u8]| {
    if let Ok(picture) = Wipf::read(data) {
        for frame in &picture.frames {
            let _ = frame.pixels();
            let _ = frame.alpha();
        }
        // Whatever reads writes back and reads the same.
        if let Ok(bytes) = picture.write() {
            assert_eq!(Wipf::read(&bytes).unwrap(), picture);
        }
    }
    let packed = lzss_encode(data);
    assert_eq!(lzss_decode(&packed, data.len()).unwrap(), data);
});
