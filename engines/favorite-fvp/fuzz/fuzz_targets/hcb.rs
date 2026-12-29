#![no_main]
use favorite_fvp::{Hcb, Operand};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(hcb) = Hcb::parse(data) else {
        return;
    };
    // What parses writes back unchanged.
    let (bytes, reloc) = hcb.to_bytes().unwrap();
    assert!(!reloc.moved);
    assert_eq!(bytes, data);

    // Growing a string and shrinking it back gives the original, when the
    // moved script is accepted at all.
    let Some(i) = hcb.instrs.iter().position(|i| i.string().is_some()) else {
        return;
    };
    let mut grown = hcb.clone();
    let Operand::String(s) = &mut grown.instrs[i].operand else {
        unreachable!()
    };
    if s.len() >= 255 {
        return;
    }
    s.push(b'x');
    let Ok((moved, _)) = grown.to_bytes() else {
        return;
    };
    let mut back = Hcb::parse(&moved).unwrap();
    back.instrs[i].operand = hcb.instrs[i].operand.clone();
    let (restored, reloc) = back.to_bytes().unwrap();
    assert!(reloc.moved);
    assert_eq!(restored, data);
});
