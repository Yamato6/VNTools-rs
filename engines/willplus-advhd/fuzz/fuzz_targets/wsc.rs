#![no_main]

use std::collections::BTreeMap;

use libfuzzer_sys::fuzz_target;
use willplus_advhd::wsc::{Script, decrypt, encrypt};

// The input is a decrypted script.
fuzz_target!(|data: &[u8]| {
    assert_eq!(decrypt(&encrypt(data)), data);
    let Ok(script) = Script::parse(data.to_vec()) else {
        return;
    };
    let _ = script.listing(|t| t);
    let Ok((same, moved)) = script.rebuild(&BTreeMap::new()) else {
        return;
    };
    assert_eq!((same.as_slice(), moved), (data, 0));

    // Every text one byte longer still parses into the same instructions.
    let grown: BTreeMap<usize, Vec<u8>> = script
        .texts()
        .map(|f| (f.pos, [script.bytes(f), b"+"].concat()))
        .collect();
    let (out, _) = script.rebuild(&grown).expect("unchanged rebuild worked");
    let again = Script::parse(out).expect("rebuilt script parses");
    let ops = |s: &Script| s.instrs().iter().map(|i| i.op).collect::<Vec<_>>();
    assert_eq!(ops(&again), ops(&script));
});
