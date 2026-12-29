//! Every expression the shipped scripts reference evaluates: the strings are
//! well-formed reverse Polish, use only the operators of the engine's table,
//! and leave exactly one value.
//!
//! Set `ADV3_GAME_DIR` to the folder that contains `PACK\`. Without it this
//! test is skipped.

use std::path::PathBuf;

use overflow_adv3::Pack;
use overflow_adv3::expr::{self, ExprError, Machine};
use overflow_adv3::script::{Operand, Script};

/// Variables read as their operand, the stack holds a fixed pattern, and the
/// random generator is a fixed value.
struct Fake {
    depth: i32,
}

impl Machine for Fake {
    fn operand(&self, operand: u16) -> i32 {
        i32::from(operand)
    }
    fn stack_low(&self, from_top: i32) -> Option<u16> {
        (from_top >= 1 && from_top <= self.depth).then_some(from_top as u16)
    }
    fn random(&mut self) -> i32 {
        7
    }
}

#[test]
fn snow_radish_every_referenced_expression_evaluates() {
    let Some(dir) = std::env::var_os("ADV3_GAME_DIR") else {
        return;
    };
    let mut pack = Pack::open(PathBuf::from(dir).join("PACK").join("SCRIPT.DAT")).unwrap();
    let entries = pack.entries().to_vec();

    let mut referenced = 0usize;
    let mut with_errors = Vec::new();
    let mut failures = Vec::new();
    for entry in &entries {
        let data = pack.read(entry).unwrap();
        let script = Script::parse(&data).unwrap();
        for ins in script.decoded() {
            let Operand::Expression(n) = ins.operand() else {
                continue;
            };
            referenced += 1;
            let text = script.string(n).unwrap();
            match expr::evaluate(text, &mut Fake { depth: 64 }) {
                Ok(done) if done.errors.is_empty() => {}
                Ok(done) => with_errors.push((entry.name.clone(), n, done.errors)),
                Err(e) => failures.push(format!(
                    "{}: expr[{n}] {:?}: {e}",
                    entry.name,
                    String::from_utf8_lossy(text)
                )),
            }
        }
    }
    eprintln!(
        "expressions referenced {referenced}, with recoverable errors {}",
        with_errors.len()
    );
    assert!(referenced > 0);
    assert!(
        failures.is_empty(),
        "{} expressions failed, first: {:?}",
        failures.len(),
        &failures[..failures.len().min(10)]
    );
    assert!(
        with_errors.iter().all(|(_, _, e)| e
            .iter()
            .all(|e| matches!(e, ExprError::DivideByZero | ExprError::ModuloByZero))),
        "unexpected recoverable errors: {:?}",
        &with_errors[..with_errors.len().min(10)]
    );
}
