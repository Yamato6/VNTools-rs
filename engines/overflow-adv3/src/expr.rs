//! Expressions of mode `05`: string table entries that the engine evaluates
//! with `FUN_004051e3` in `OF_ADV3.EXE` (notes in `FORMATS.md`, Expressions).
//!
//! An expression is space-separated tokens in reverse Polish order: values
//! are pushed, an operator pops two and pushes one, and the string must end
//! with exactly one value. Values are:
//!
//! * `$N`: the variable with operand `N` (decimal), `vm_operand_get`;
//! * `\xFF I n`: the value in the low 16 bits of stack entry `n` from the top;
//! * `\xFF F n`: the variable whose operand is the low 16 bits of that entry;
//! * `\xFF S`: unsupported, the engine reports error 10;
//! * `@`: the absolute value of the engine's random number;
//! * anything else: a decimal number, read like C's `atoi`.
//!
//! The engine keeps going after some errors and uses 0 as the value; those
//! are recorded in [`Evaluated::errors`]. Missing operands and leftover
//! values are fatal.

use std::fmt;

/// The engine state an expression reads. The VM implements this.
pub trait Machine {
    /// The value of the variable with operand `operand` (`vm_operand_get`).
    fn operand(&self, operand: u16) -> i32;
    /// The low 16 bits of stack entry `from_top` (1 is the top), or `None`
    /// if the stack is not that deep.
    fn stack_low(&self, from_top: i32) -> Option<u16>;
    /// The next value of the engine's random generator (`FUN_00412284`,
    /// see [`engine_random`]).
    fn random(&mut self) -> i32;
}

/// The engine's random generator (`FUN_00412284`): a linear congruential
/// step on the 32-bit state `seed`, then the middle 16 bits, sign-extended.
pub fn engine_random(seed: &mut u32) -> i32 {
    *seed = seed.wrapping_mul(0x41c6_4e6d).wrapping_add(0x3039);
    let s = *seed as i32;
    let high = (s.wrapping_add((s >> 31) & 0xffff) >> 16) as u32 & 0x8000_7fff;
    if (high as i32) < 0 {
        ((high.wrapping_sub(1) | 0xffff_8000).wrapping_add(1)) as i32
    } else {
        high as i32
    }
}

/// An error the engine reports with `ERROR n`, or a fatal problem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExprError {
    /// An operator without two values before it, or a string that does not
    /// end with exactly one value. The engine returns -1 here.
    Malformed,
    /// `(` or `)`: the engine reports error 7.
    Parenthesis,
    /// A stack reference past the stack's depth: error 5 in the engine.
    StackRange,
    /// `\xFF S`: error 10 in the engine.
    Unsupported,
    /// `/` by zero: error 8, the result is 0.
    DivideByZero,
    /// `%` by zero: error 9, the result is 0.
    ModuloByZero,
}

impl ExprError {
    /// The number the engine prints with `ERROR`, if it has one.
    pub fn code(self) -> Option<u8> {
        match self {
            Self::Parenthesis => Some(7),
            Self::StackRange => Some(5),
            Self::Unsupported => Some(10),
            Self::DivideByZero => Some(8),
            Self::ModuloByZero => Some(9),
            Self::Malformed => None,
        }
    }
}

impl fmt::Display for ExprError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.code() {
            Some(code) => write!(f, "expression error {code} ({self:?})"),
            None => write!(f, "{self:?}"),
        }
    }
}

impl std::error::Error for ExprError {}

/// The result of an expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Evaluated {
    /// The value left on the stack.
    pub value: i32,
    /// The recoverable errors, in the order they happened. Each one
    /// produced 0 where it happened.
    pub errors: Vec<ExprError>,
}

/// Evaluates the expression `text` (the bytes of a string table entry).
pub fn evaluate(text: &[u8], machine: &mut impl Machine) -> Result<Evaluated, ExprError> {
    let mut stack: Vec<i32> = Vec::new();
    let mut errors = Vec::new();
    for token in text.split(|&b| b == b' ') {
        if token.is_empty() {
            continue;
        }
        if let Some(op) = operator(token) {
            let (Some(b), Some(a)) = (stack.pop(), stack.pop()) else {
                return Err(ExprError::Malformed);
            };
            let value = match apply(op, a, b) {
                Ok(v) => v,
                Err(e) => {
                    errors.push(e);
                    0
                }
            };
            stack.push(value);
            continue;
        }
        let value = match token[0] {
            b'(' | b')' => return Err(ExprError::Parenthesis),
            b'$' => machine.operand(c_atoi(&token[1..]) as u16),
            b'@' => machine.random().wrapping_abs(),
            0xFF => match stack_value(machine, token) {
                Ok(v) => v,
                Err(e) => {
                    errors.push(e);
                    0
                }
            },
            _ => c_atoi(token),
        };
        stack.push(value);
    }
    match stack.as_slice() {
        [value] => Ok(Evaluated {
            value: *value,
            errors,
        }),
        _ => Err(ExprError::Malformed),
    }
}

/// `\xFF I n`, `\xFF F n` or `\xFF S`: a value from the stack.
fn stack_value(machine: &mut impl Machine, token: &[u8]) -> Result<i32, ExprError> {
    let [0xFF, kind, rest @ ..] = token else {
        return Err(ExprError::Malformed);
    };
    if *kind == b'S' {
        return Err(ExprError::Unsupported);
    }
    let from_top = c_atoi(rest);
    let low = machine.stack_low(from_top).ok_or(ExprError::StackRange)?;
    Ok(if *kind == b'F' {
        machine.operand(low)
    } else {
        i32::from(low)
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    Mul,
    Div,
    Mod,
    Add,
    Sub,
    Sar,
    Shl,
    Ror,
    Rol,
    Gt,
    Lt,
    Ge,
    Le,
    Eq,
    Ne,
    And,
    Xor,
    Or,
    LogicalAnd,
    LogicalOr,
}

/// The operator for a token, using the engine's table (indices 1–20).
fn operator(token: &[u8]) -> Option<Op> {
    Some(match token {
        b"*" => Op::Mul,
        b"/" => Op::Div,
        b"%" => Op::Mod,
        b"+" => Op::Add,
        b"-" => Op::Sub,
        b">>" => Op::Sar,
        b"<<" => Op::Shl,
        b">>>" => Op::Ror,
        b"<<<" => Op::Rol,
        b">" => Op::Gt,
        b"<" => Op::Lt,
        b">=" => Op::Ge,
        b"<=" => Op::Le,
        b"==" => Op::Eq,
        b"!=" => Op::Ne,
        b"&" => Op::And,
        b"^" => Op::Xor,
        b"|" => Op::Or,
        b"&&" => Op::LogicalAnd,
        b"||" => Op::LogicalOr,
        _ => return None,
    })
}

/// Applies `a op b`. Shifts and rotations use the count's low 5 bits.
fn apply(op: Op, a: i32, b: i32) -> Result<i32, ExprError> {
    let flag = |c: bool| i32::from(c);
    Ok(match op {
        Op::Mul => a.wrapping_mul(b),
        Op::Div if b == 0 => return Err(ExprError::DivideByZero),
        Op::Div => a.wrapping_div(b),
        Op::Mod if b == 0 => return Err(ExprError::ModuloByZero),
        Op::Mod => a.wrapping_rem(b),
        Op::Add => a.wrapping_add(b),
        Op::Sub => a.wrapping_sub(b),
        Op::Sar => a >> (b as u32 & 31),
        Op::Shl => a.wrapping_shl(b as u32 & 31),
        Op::Ror => (a as u32).rotate_right(b as u32 & 31) as i32,
        Op::Rol => (a as u32).rotate_left(b as u32 & 31) as i32,
        Op::Gt => flag(a > b),
        Op::Lt => flag(a < b),
        Op::Ge => flag(a >= b),
        Op::Le => flag(a <= b),
        Op::Eq => flag(a == b),
        Op::Ne => flag(a != b),
        Op::And => a & b,
        Op::Xor => a ^ b,
        Op::Or => a | b,
        Op::LogicalAnd => flag(a != 0 && b != 0),
        Op::LogicalOr => flag(a != 0 || b != 0),
    })
}

/// C's `atoi` as the engine uses it: optional sign, then decimal digits;
/// anything else ends the number. The value wraps like the engine's `int`.
fn c_atoi(text: &[u8]) -> i32 {
    let (negative, digits) = match text.first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    let mut value: i32 = 0;
    for &b in digits {
        if !b.is_ascii_digit() {
            break;
        }
        value = value.wrapping_mul(10).wrapping_add(i32::from(b - b'0'));
    }
    if negative {
        value.wrapping_neg()
    } else {
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A machine with fixed variables, a stack and a random sequence.
    struct Fixed {
        stack: Vec<u16>,
        random: Vec<i32>,
    }

    impl Machine for Fixed {
        fn operand(&self, operand: u16) -> i32 {
            i32::from(operand) * 10
        }
        fn stack_low(&self, from_top: i32) -> Option<u16> {
            let depth = self.stack.len() as i32;
            if from_top < 1 || from_top > depth {
                return None;
            }
            Some(self.stack[(depth - from_top) as usize])
        }
        fn random(&mut self) -> i32 {
            self.random.remove(0)
        }
    }

    fn machine() -> Fixed {
        Fixed {
            stack: vec![7, 8, 9],
            random: vec![-5],
        }
    }

    fn run(text: impl AsRef<[u8]>) -> Result<Evaluated, ExprError> {
        evaluate(text.as_ref(), &mut machine())
    }

    #[test]
    fn reverse_polish_order() {
        assert_eq!(run("3 4 +").unwrap().value, 7);
        assert_eq!(run("10 4 -").unwrap().value, 6);
        assert_eq!(run("10 4 - 2 *").unwrap().value, 12);
        assert_eq!(run("3 4 ==").unwrap().value, 0);
        assert_eq!(run("3 3 == 1 0 || &&").unwrap().value, 1);
    }

    #[test]
    fn variables_and_stack_references() {
        // $12 is operand 12, which reads as 120.
        assert_eq!(run("$12 1 ==").unwrap().value, 0);
        assert_eq!(run("$12 120 ==").unwrap().value, 1);
        // \xFF I 1 is the top of the stack, 9; \xFF I 3 is 7.
        assert_eq!(run(b"\xFFI1 9 ==").unwrap().value, 1);
        assert_eq!(run(b"\xFFI3 7 ==").unwrap().value, 1);
    }

    #[test]
    fn indirect_variable_through_the_stack() {
        // \xFF F 1 reads the top entry (9) as an operand: $9 is 90.
        assert_eq!(run(b"\xFFF1 90 ==").unwrap().value, 1);
    }

    #[test]
    fn random_is_the_absolute_value() {
        assert_eq!(run("@").unwrap().value, 5);
    }

    #[test]
    fn division_and_modulo_by_zero_give_zero_and_an_error() {
        let r = run("5 0 /").unwrap();
        assert_eq!((r.value, r.errors), (0, vec![ExprError::DivideByZero]));
        let r = run("5 0 %").unwrap();
        assert_eq!((r.value, r.errors), (0, vec![ExprError::ModuloByZero]));
        assert_eq!(ExprError::DivideByZero.code(), Some(8));
        assert_eq!(ExprError::ModuloByZero.code(), Some(9));
    }

    #[test]
    fn shifts_and_rotations() {
        assert_eq!(run("-8 1 >>").unwrap().value, -4);
        assert_eq!(run("1 4 <<").unwrap().value, 16);
        assert_eq!(run("1 1 >>>").unwrap().value, i32::MIN);
        assert_eq!(run("1 1 <<<").unwrap().value, 2);
    }

    #[test]
    fn malformed_strings_are_errors() {
        assert_eq!(run("3 +"), Err(ExprError::Malformed));
        assert_eq!(run("3 4"), Err(ExprError::Malformed));
        assert_eq!(run(""), Err(ExprError::Malformed));
        assert_eq!(run("("), Err(ExprError::Parenthesis));
        // Stack and \xFF S errors are recoverable: the value is 0.
        let r = run(b"\xFFI9").unwrap();
        assert_eq!((r.value, r.errors), (0, vec![ExprError::StackRange]));
        let r = run(b"\xFFS1").unwrap();
        assert_eq!((r.value, r.errors), (0, vec![ExprError::Unsupported]));
        // The value a recoverable error leaves is still on the stack.
        assert_eq!(run(b"\xFFI9 1"), Err(ExprError::Malformed));
    }

    #[test]
    fn atoi_reads_the_prefix() {
        assert_eq!(run("12abc").unwrap().value, 12);
        assert_eq!(run("-3").unwrap().value, -3);
        assert_eq!(run("x").unwrap().value, 0);
    }

    #[test]
    fn engine_random_is_the_lcg_middle_bits() {
        let mut seed = 0u32;
        // seed = 0 * a + 0x3039 = 12345; (12345 >> 16) & 0x7fff = 0.
        assert_eq!(engine_random(&mut seed), 0);
        assert_eq!(seed, 0x3039);
        // The next step is the classic C rand() sequence, 0x41c64e6d.
        let mut seed = 1u32;
        let next = 1u32.wrapping_mul(0x41c6_4e6d).wrapping_add(0x3039);
        assert_eq!(engine_random(&mut seed), ((next >> 16) & 0x7fff) as i32);
    }
}
