#![no_main]
use libfuzzer_sys::fuzz_target;
use overflow_adv2::graphic;

// Every name the graphics loader knows, one per format.
const NAMES: &[&str] = &[
    "a.crgb", "a.char", "a.anim", "a.edg", "a.cgm", "a.dib", "a.img", "a.alpf", "a.alpa", "a.msk",
    "a.rol", "a.sanm", "a.bmp",
];

// The first byte picks the file name; the rest is the file.
fuzz_target!(|data: &[u8]| {
    let Some((&pick, body)) = data.split_first() else {
        return;
    };
    let name = NAMES[usize::from(pick) % NAMES.len()];
    let _ = graphic::kind(name, body.len());
    let _ = graphic::decode(name, body);
});
