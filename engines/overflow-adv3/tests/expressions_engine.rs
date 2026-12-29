//! Every expression the shipped scripts reference gives the same value,
//! error code and random state as the engine's own evaluator.
//!
//! The engine side is `re/adv3_expr_oracle.py`, which runs `FUN_004051e3`
//! of `OF_ADV3.EXE` in an x86 emulator (Python with `unicorn` and
//! `pefile`). Set `ADV3_GAME_DIR` to the folder that contains `PACK\` and
//! `ADV3_EXE` to `OF_ADV3.EXE`; `PYTHON` picks the interpreter (default
//! `python`). Without `ADV3_GAME_DIR` and `ADV3_EXE` this test is skipped.

use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};

use overflow_adv3::Pack;
use overflow_adv3::expr::{self, Machine};
use overflow_adv3::script::{Operand, Script};

/// Variables, stack and random generator; the oracle script models the same
/// machine (`variable` and `stack_entry` there).
struct Model {
    variant: u32,
    seed: u32,
}

const DEPTH: i32 = 16;

/// Variants 0–4 spread values over the variables; variant `5 + c` gives
/// every variable and stack slot the value `c`.
fn variable(operand: u16, variant: u32) -> i32 {
    if variant >= 5 {
        return (variant - 5) as i32;
    }
    let operand = i64::from(operand);
    let spread = (operand * 40503 + 12345) & 0xffff;
    (match variant {
        0 => 0,
        1 => 1,
        2 => (operand * 7 + 3) % 5,
        3 => spread,
        _ => spread - 32768,
    }) as i32
}

impl Machine for Model {
    fn operand(&self, operand: u16) -> i32 {
        variable(operand, self.variant)
    }
    fn stack_low(&self, from_top: i32) -> Option<u16> {
        let value = if self.variant >= 5 {
            (self.variant - 5) as u16
        } else {
            ((from_top as u32 * 5 + self.variant) % 7) as u16
        };
        (1..=DEPTH).contains(&from_top).then_some(value)
    }
    fn random(&mut self) -> i32 {
        expr::engine_random(&mut self.seed)
    }
}

/// What the VM sees: the value (0 when the string is malformed), the last
/// error code and the random state after the call.
fn crate_side(text: &[u8], variant: u32, seed: u32) -> (i32, u8, u32) {
    let mut machine = Model { variant, seed };
    let (value, code) = match expr::evaluate(text, &mut machine) {
        Ok(done) => (
            done.value,
            done.errors.last().and_then(|e| e.code()).unwrap_or(0),
        ),
        Err(e) => (0, e.code().unwrap_or(0)),
    };
    (value, code, machine.seed)
}

type Case = (Vec<u8>, u32, u32);

/// Runs the cases through the oracle script and returns, for each one, the
/// engine's line when it differs from the crate (or the engine crashed).
fn compare(exe: &std::ffi::OsStr, cases: &[Case]) -> Vec<Option<String>> {
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../re/adv3_expr_oracle.py");
    let python = std::env::var_os("PYTHON").unwrap_or_else(|| "python".into());
    let mut child = Command::new(python)
        .arg(script)
        .arg(exe)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("run the oracle script");
    let mut stdin = child.stdin.take().unwrap();
    let input: String = cases
        .iter()
        .map(|(text, variant, seed)| {
            let hex: String = text.iter().map(|b| format!("{b:02x}")).collect();
            let hex = if hex.is_empty() { "-".into() } else { hex };
            format!("{hex} {variant} {seed}\n")
        })
        .collect();
    let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()).unwrap());
    let lines: Vec<String> = BufReader::new(child.stdout.take().unwrap())
        .lines()
        .map(Result::unwrap)
        .collect();
    writer.join().unwrap();
    assert!(child.wait().unwrap().success());
    assert_eq!(lines.len(), cases.len(), "the oracle answered every case");

    cases
        .iter()
        .zip(&lines)
        .map(|((text, variant, seed), line)| {
            let f: Vec<&str> = line.split(' ').collect();
            let ours = crate_side(text, *variant, *seed);
            let same = f[0] != "crash"
                && (
                    f[1].parse::<i32>().unwrap(),
                    f[2].parse::<u8>().unwrap(),
                    f[3].parse::<u32>().unwrap(),
                ) == ours;
            (!same).then(|| {
                format!(
                    "{:?} variant {variant}: engine {line}, crate {ours:?}",
                    String::from_utf8_lossy(text)
                )
            })
        })
        .collect()
}

#[test]
fn snow_radish_expressions_match_the_engine() {
    let (Some(dir), Some(exe)) = (
        std::env::var_os("ADV3_GAME_DIR"),
        std::env::var_os("ADV3_EXE"),
    ) else {
        return;
    };
    let mut pack = Pack::open(PathBuf::from(dir).join("PACK").join("SCRIPT.DAT")).unwrap();
    let entries = pack.entries().to_vec();
    let mut texts = BTreeSet::new();
    for entry in &entries {
        let data = pack.read(entry).unwrap();
        let script = Script::parse(&data).unwrap();
        for ins in script.decoded() {
            if let Operand::Expression(n) = ins.operand() {
                texts.insert(script.string(n).unwrap().to_vec());
            }
        }
    }
    assert!(!texts.is_empty());

    let mut cases = Vec::new();
    for text in &texts {
        // The constants of the expression, so that comparisons come out
        // both ways.
        let constants: BTreeSet<u32> = text
            .split(|&b| b == b' ')
            .filter(|t| !t.is_empty() && t.iter().all(u8::is_ascii_digit))
            .filter_map(|t| std::str::from_utf8(t).ok()?.parse::<u32>().ok())
            .filter(|&c| c < 0x1_0000)
            .collect();
        let variants = (0..5u32).chain(constants.iter().map(|c| c + 5));
        for variant in variants {
            cases.push((text.clone(), variant, 0x1234_5678 + variant));
        }
    }

    let mismatches: Vec<String> = compare(&exe, &cases).into_iter().flatten().collect();
    eprintln!(
        "{} distinct expressions, {} cases compared",
        texts.len(),
        cases.len()
    );
    assert!(
        mismatches.is_empty(),
        "{} mismatches, first: {:#?}",
        mismatches.len(),
        &mismatches[..mismatches.len().min(10)]
    );
}

/// Strings the shipped scripts never use. The crate's stack evaluator
/// agrees with the engine on the first list. On the second it does not:
/// the engine rewrites the string after each operator (see FORMATS.md,
/// Expressions), and these are the shapes where that differs from a stack.
#[test]
fn edge_cases_against_the_engine() {
    let Some(exe) = std::env::var_os("ADV3_EXE") else {
        return;
    };
    let same: &[&[u8]] = &[
        b"5 ",
        b"5",
        b" 1 2 + ",
        b"-7 2 / ",
        b"-7 2 % ",
        b"5 0 / ",
        b"5 0 / 7 0 % + ",
        b"2147483647 1 + ",
        b"99999999999 ",
        b"+5 1 + ",
        b"3 x + ",
        b"1 33 << ",
        b"1 0 >>> ",
        b"1 32 <<< ",
        b"-8 1 >> ",
        b"@ @ + ",
        b"$70000 ",
        b"\xFFI1 \xFFF2 + ",
        b"\xFFS1 ",
    ];
    let differ: &[&[u8]] = &[
        // No space after the last operator: the operands shift one token
        // left, or the string is malformed.
        b"3 4 +",
        b"1 2 3 +",
        // Two spaces: malformed.
        b"1  2 + ",
        // Values left over: the engine returns the last token.
        b"3 4 ",
        b"3 4 + 5 ",
        // A parenthesis is an operator that keeps the left value (error 7).
        b"3 4 ( ",
        b"3 4 ) ",
        // Stack entry 0 or less: the engine reads above the top, no error.
        b"\xFFI0 ",
        // Past the bottom: error 5 with an uninitialised value.
        b"\xFFI17 ",
        // INT_MIN / -1 raises the processor's divide error: the game stops.
        b"-2147483648 -1 / ",
    ];
    let cases: Vec<Case> = same
        .iter()
        .chain(differ)
        .map(|t| (t.to_vec(), 14, 1))
        .collect();
    let result = compare(&exe, &cases);
    let (a, b) = result.split_at(same.len());
    let unexpected: Vec<_> = a.iter().flatten().collect();
    assert!(unexpected.is_empty(), "{unexpected:#?}");
    let agree: Vec<_> = differ
        .iter()
        .zip(b)
        .filter(|(_, r)| r.is_none())
        .map(|(t, _)| String::from_utf8_lossy(t))
        .collect();
    assert!(agree.is_empty(), "now agree with the engine: {agree:?}");
}
