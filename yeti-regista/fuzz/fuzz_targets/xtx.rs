#![no_main]

use libfuzzer_sys::fuzz_target;
use yeti_regista::{is_xtx, leaves, xtx};

fuzz_target!(|data: &[u8]| {
    let _ = xtx::decode(data);
    if let Ok(parts) = leaves(data, "00000") {
        for (_, blob) in parts {
            if is_xtx(blob) {
                if let Ok(picture) = xtx::decode(blob) {
                    let size = picture.width as usize * picture.height as usize * 4;
                    assert_eq!(picture.pixels.len(), size);
                }
            }
        }
    }
});
