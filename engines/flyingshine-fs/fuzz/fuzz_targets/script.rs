#![no_main]
use flyingshine_fs::{Script, Statement};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let script = Script::parse(data);
    assert_eq!(script.to_bytes(), data);
    for line in &script.lines {
        let mut body: &[u8] = &line.body;
        // Follow IF/ELSE tails as the engine would; each is shorter.
        while let Statement::Command(c) = Statement::parse(body) {
            let Some(then) = c.then else { break };
            assert!(then > 0 && then <= body.len());
            body = &body[then..];
        }
    }
});
