#![no_main]

use giga_nexas::dat::Table;
use giga_nexas::fil::Mask;
use giga_nexas::nmv::Nmv;
use giga_nexas::spm::{MAGIC, Picture, Spm};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Some((&kind, data)) = data.split_first() else {
        return;
    };
    match kind % 4 {
        0 => {
            if let Ok(mask) = Mask::parse(data) {
                assert_eq!(mask.to_bytes(), data);
            }
        }
        1 => {
            if let Ok(table) = Table::parse(data) {
                assert_eq!(table.to_bytes(), data);
                table.to_csv();
            }
        }
        2 => {
            if let Ok(nmv) = Nmv::parse(data) {
                for frame in &nmv.frames {
                    let _ = frame.jpegs();
                }
            }
        }
        _ => {
            let Ok(spm) = Spm::parse(&[MAGIC, data].concat()) else {
                return;
            };
            let picture = Picture {
                width: 7,
                height: 5,
                pixels: (0..140).collect(),
            };
            for pattern in &spm.patterns {
                // Large canvases only cost time.
                if pattern.size.iter().all(|&n| n < 256) {
                    let _ = spm.compose(pattern, |_| Some(&picture));
                }
            }
        }
    }
});
