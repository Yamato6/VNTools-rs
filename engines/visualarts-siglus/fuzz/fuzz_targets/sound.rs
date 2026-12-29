#![no_main]

use libfuzzer_sys::fuzz_target;
use visualarts_siglus::{nwa, omv, ovk};

/// Longer sounds only cost time.
const MAX_SIZE: u32 = 1 << 20;

fn check_nwa(file: &[u8]) {
    let field = |at: usize| Some(u32::from_le_bytes(file.get(at..at + 4)?.try_into().ok()?));
    let size = field(20).unwrap_or_default();
    if size > MAX_SIZE {
        return;
    }
    let Ok(sound) = nwa::decode(file) else { return };
    let extra = sound.samples.len() - size as usize;
    assert!(extra < usize::from(sound.bits / 8));
}

/// A sound of one or two blocks with a valid header.
fn build([shape, level, samples]: [u8; 3], body: &[u8]) -> Vec<u8> {
    let channels = 1 + u16::from(shape & 1);
    let bits: u16 = if shape & 2 == 0 { 16 } else { 8 };
    let blocks = 1 + u32::from(shape >> 3 & 1);
    let samples = u32::from(samples);
    let size = samples * blocks * u32::from(bits / 8);
    let mut file = [channels.to_le_bytes(), bits.to_le_bytes()].concat();
    for field in [
        44100,
        u32::from(level % 6),
        u32::from(shape >> 2 & 1),
        blocks,
        size,
        0,
        samples * blocks,
        samples,
        samples,
        0,
        // The places of the blocks; with one, the second is not used.
        0x34,
        0x34 + body.len() as u32 / 2,
    ] {
        file.extend(u32::to_le_bytes(field));
    }
    file.extend(body);
    file
}

fn check_ovk(file: &[u8]) {
    let Ok(voices) = ovk::read(file) else { return };
    assert!(voices.len() * 16 < file.len());
    for voice in voices {
        let _ = voice.data(file);
        assert!(voice.file_name("z0001").ends_with(".ogg"));
    }
}

// A NWA, the parts to build one from, an OVK or an OMV.
fuzz_target!(|data: &[u8]| {
    let Some((&kind, data)) = data.split_first() else {
        return;
    };
    match kind % 4 {
        0 => check_nwa(data),
        1 => {
            if let Some((&head, body)) = data.split_first_chunk() {
                check_nwa(&build(head, body));
            }
        }
        2 => check_ovk(data),
        _ => {
            let expected = data.windows(4).position(|bytes| bytes == b"OggS");
            let found = omv::ogg_start(data).unwrap();
            assert_eq!(found, expected.map(|at| at as u64));
        }
    }
});
