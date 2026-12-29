#![no_main]
use libfuzzer_sys::fuzz_target;
use overflow_adv3::expr::{self, Machine};

/// A machine with a fixed stack and no randomness: the evaluator's own
/// logic is what is being fuzzed.
struct Fixed {
    seed: u32,
}

impl Machine for Fixed {
    fn operand(&self, operand: u16) -> i32 {
        i32::from(operand)
    }
    fn stack_low(&self, from_top: i32) -> Option<u16> {
        (1..=16).contains(&from_top).then_some(from_top as u16)
    }
    fn random(&mut self) -> i32 {
        expr::engine_random(&mut self.seed)
    }
}

fuzz_target!(|data: &[u8]| {
    let mut machine = Fixed { seed: 1 };
    let _ = expr::evaluate(data, &mut machine);
});
