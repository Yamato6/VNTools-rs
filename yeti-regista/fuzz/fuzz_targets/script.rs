#![no_main]

use std::collections::BTreeMap;

use libfuzzer_sys::fuzz_target;
use yeti_regista::script::{self, Script};

fuzz_target!(|data: &[u8]| {
    if let Ok(scripts) = script::read_sn(data) {
        let _ = script::trailers(&scripts);
    }
    // The last 16 bytes of a long enough input double as the tail.
    let trailer = data.len().checked_sub(16).map(|n| &data[n..]);
    for trailer in [None, trailer] {
        let Ok(s) = Script::parse(data, trailer) else {
            continue;
        };
        let _ = s.listing();
        // Unchanged, a script whose jumps all land on instructions rebuilds
        // to its bytes.
        match s.rebuild(&BTreeMap::new()) {
            Ok(out) => assert_eq!(out, (data.to_vec(), 0)),
            Err(e) => assert!(matches!(e, script::ScriptError::BadTarget { .. })),
        }
        // Every text one byte longer: the same instructions, moved.
        let grown: BTreeMap<usize, Vec<u8>> =
            s.texts().map(|f| (f.pos, [s.bytes(f), b"x"].concat())).collect();
        if let Ok((out, _)) = s.rebuild(&grown) {
            let again = Script::parse(&out, Some(s.tail())).expect("rebuilt script parses");
            let ops = |s: &Script| s.instrs().iter().map(|i| i.op).collect::<Vec<_>>();
            assert!(ops(&again).starts_with(&ops(&s)));
            assert_eq!(again.texts().count(), s.texts().count());
        }
    }
});
