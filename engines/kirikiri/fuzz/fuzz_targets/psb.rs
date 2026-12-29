#![no_main]

use kirikiri::Psb;
use kirikiri::psb::Value;
use libfuzzer_sys::fuzz_target;

// A file, or a number to write.
fuzz_target!(|data: &[u8]| {
    let Some((&kind, data)) = data.split_first() else {
        return;
    };
    if kind == 0 {
        if let Ok(psb) = Psb::new(data) {
            if let Ok(root) = psb.root() {
                root.to_json();
            }
        }
    } else if let Some((bytes, _)) = data.split_first_chunk() {
        let number = f64::from_le_bytes(*bytes);
        let json = Value::Float(number).to_json();
        if number.is_finite() {
            let read: f64 = json.parse().unwrap();
            assert_eq!(read.to_bits(), number.to_bits());
        }
    }
});
