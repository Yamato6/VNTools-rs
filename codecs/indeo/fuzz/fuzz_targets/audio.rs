#![no_main]
use indeo::MsAdpcm;
use libfuzzer_sys::fuzz_target;

// Header: channels, block align (u16 each) and the length of the format
// extension; then the extension, then the sound data.
fuzz_target!(|data: &[u8]| {
    let Some((head, rest)) = data.split_first_chunk::<5>() else {
        return;
    };
    let channels = u16::from_le_bytes([head[0], head[1]]);
    let block_align = u16::from_le_bytes([head[2], head[3]]);
    let (extra, sound) = rest.split_at(usize::from(head[4]).min(rest.len()));
    if let Ok(codec) = MsAdpcm::new(channels, block_align, extra) {
        let _ = codec.decode(sound);
    }
});
