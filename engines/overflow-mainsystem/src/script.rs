//! Compiled scripts (`.scr` in `SCRIPT.cmp`), run by the stack machine in
//! `runscrmod.dll` (`FUN_10004df0`; `FUN_10005830` is a second copy of the
//! same loop). `scrth.dll` (`CScrTh`) implements the commands they call.
//!
//! ```text
//! sources    UTF-16LE strings, each NUL-terminated, ended by an empty one
//!            (always one: the source path, e.g. "txt\718se.tx2")
//! variables  same layout: names of the script's own variables; variable
//!            0x400 + i is name i ("tmp", "%jmpsign", ...)
//! strings    same layout: constants, pushed by id (command names, text)
//! code       12-byte instructions (u32 op, u32 a, u32 b), starting right
//!            after the strings (not aligned)
//! tail       u16 0
//! ```
//!
//! Every shipped script ends with `end` and has exactly two bytes after its
//! last instruction (`tests/game_data.rs`). Jump targets are instruction
//! indexes (`FUN_10004df0` case `0xd`: `code + a * 12`).

use std::fmt::{self, Write as _};

use thiserror::Error;

/// Size of one instruction.
pub const INSN_SIZE: usize = 12;
/// First variable number of the script's own variables; lower numbers are
/// the engine's `system[]` slots.
pub const USER_VARIABLES: u32 = 0x400;

/// Errors produced while parsing a script.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ScriptError {
    #[error("string table {0} is not terminated")]
    UnterminatedTable(usize),
    #[error("code of {0} bytes is not a whole number of instructions plus the 2-byte tail")]
    BadCodeSize(usize),
}

/// How an instruction names a variable (`a` is the variable number).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VarMode {
    /// `b == 1`: variable `a`.
    Direct,
    /// `b == 2`: variable `a + pop()`.
    Indexed,
    /// Anything else: element `pop()` of the array that variable `a` points
    /// to (`FUN_10004df0` cases 0 and 1, default branch).
    Array(u32),
}

impl VarMode {
    fn from_b(b: u32) -> Self {
        match b {
            1 => Self::Direct,
            2 => Self::Indexed,
            other => Self::Array(other),
        }
    }
}

/// One decoded instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Insn {
    /// 0: push the value of a variable.
    PushVar(u32, VarMode),
    /// 1: push a reference to a variable (for `Set`).
    PushRef(u32, VarMode),
    /// 2 with `a == 1`: push an integer.
    PushInt(i32),
    /// 2 with `a == 2`: push string `b` of the string table.
    PushStr(u32),
    /// 3: drop the top of the stack.
    Pop,
    /// 4: pop a value and a reference, store, push the value.
    Set,
    /// 5..=9: pop two integers, push the result.
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    /// 10: negate.
    Neg,
    /// 11: compare the two top values (`a` = 0x21..=0x26).
    Cmp(Comparison),
    /// 12: pop the result and stop.
    End,
    /// 13: jump to instruction `a`.
    Jump(u32),
    /// 14: pop; if zero jump to `a` (pushing 0 first when `b != 0`).
    JumpIfZero(u32, bool),
    /// 15: pop; if not zero jump to `a` (pushing 1 first when `b != 0`).
    JumpIfNotZero(u32, bool),
    /// 16: call a command with `a` arguments; the first pushed is its name.
    Call(u32),
    /// 17: call with `a` arguments through `FUN_100020e0` (unused here).
    Call2(u32),
    /// 19: source line `a` (debug output only).
    Line(u32),
    /// 20: sets `+0x40b0` to `a` and runs `FUN_100047f0` (unused here).
    Op14(u32),
    /// 21: start of message `a` (sets `+0x40a8`, `FUN_10001f50`).
    Message(u32),
    /// Any other opcode (the VM ignores it).
    Unknown(u32, u32, u32),
}

/// Comparison operators of opcode 11, in source order (`left op right`).
/// The VM pops the right operand first (`DAT_10012ccc`), then the left
/// (`DAT_10012cc8`); 0x23 tests `left < right`, 0x25 `right < left`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Comparison {
    Eq,
    Ne,
    Gt,
    Ge,
    Lt,
    Le,
    Other(u32),
}

impl Comparison {
    fn from_a(a: u32) -> Self {
        match a {
            0x21 => Self::Eq,
            0x22 => Self::Ne,
            0x23 => Self::Lt,
            0x24 => Self::Le,
            0x25 => Self::Gt,
            0x26 => Self::Ge,
            other => Self::Other(other),
        }
    }

    fn symbol(self) -> String {
        match self {
            Self::Eq => "==".into(),
            Self::Ne => "!=".into(),
            Self::Gt => ">".into(),
            Self::Ge => ">=".into(),
            Self::Lt => "<".into(),
            Self::Le => "<=".into(),
            Self::Other(a) => format!("?{a:#x}"),
        }
    }
}

impl Insn {
    /// Decodes one raw instruction.
    pub fn decode(op: u32, a: u32, b: u32) -> Self {
        match op {
            0 => Self::PushVar(a, VarMode::from_b(b)),
            1 => Self::PushRef(a, VarMode::from_b(b)),
            2 if a == 1 => Self::PushInt(b as i32),
            2 if a == 2 => Self::PushStr(b),
            3 => Self::Pop,
            4 => Self::Set,
            5 => Self::Add,
            6 => Self::Sub,
            7 => Self::Mul,
            8 => Self::Div,
            9 => Self::Mod,
            10 => Self::Neg,
            11 => Self::Cmp(Comparison::from_a(a)),
            12 => Self::End,
            13 => Self::Jump(a),
            14 => Self::JumpIfZero(a, b != 0),
            15 => Self::JumpIfNotZero(a, b != 0),
            16 => Self::Call(a),
            17 => Self::Call2(a),
            19 => Self::Line(a),
            20 => Self::Op14(a),
            21 => Self::Message(a),
            _ => Self::Unknown(op, a, b),
        }
    }
}

/// A parsed script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Script {
    pub sources: Vec<String>,
    pub variables: Vec<String>,
    pub strings: Vec<String>,
    /// Raw `(op, a, b)` words.
    pub code: Vec<[u32; 3]>,
}

fn read_table(
    data: &[u8],
    mut p: usize,
    which: usize,
) -> Result<(Vec<String>, usize), ScriptError> {
    let mut out = Vec::new();
    loop {
        let mut units = Vec::new();
        loop {
            let unit = data
                .get(p..p + 2)
                .map(|u| u16::from_le_bytes([u[0], u[1]]))
                .ok_or(ScriptError::UnterminatedTable(which))?;
            p += 2;
            if unit == 0 {
                break;
            }
            units.push(unit);
        }
        if units.is_empty() {
            return Ok((out, p));
        }
        out.push(String::from_utf16_lossy(&units));
    }
}

impl Script {
    /// Parses a whole `.scr` file.
    pub fn parse(data: &[u8]) -> Result<Self, ScriptError> {
        let (sources, p) = read_table(data, 0, 0)?;
        let (variables, p) = read_table(data, p, 1)?;
        let (strings, p) = read_table(data, p, 2)?;
        let rest = data.len() - p;
        if rest < 2 || (rest - 2) % INSN_SIZE != 0 {
            return Err(ScriptError::BadCodeSize(rest));
        }
        let code = data[p..data.len() - 2]
            .chunks_exact(INSN_SIZE)
            .map(|c| {
                let w = |i: usize| u32::from_le_bytes(c[i * 4..i * 4 + 4].try_into().unwrap());
                [w(0), w(1), w(2)]
            })
            .collect();
        Ok(Self {
            sources,
            variables,
            strings,
            code,
        })
    }

    /// Serializes the script back to the `.scr` layout.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for table in [&self.sources, &self.variables, &self.strings] {
            for s in table.iter() {
                for u in s.encode_utf16() {
                    out.extend_from_slice(&u.to_le_bytes());
                }
                out.extend_from_slice(&[0, 0]);
            }
            out.extend_from_slice(&[0, 0]);
        }
        for insn in &self.code {
            for w in insn {
                out.extend_from_slice(&w.to_le_bytes());
            }
        }
        out.extend_from_slice(&[0, 0]);
        out
    }

    /// Decoded instructions.
    pub fn insns(&self) -> impl Iterator<Item = Insn> + '_ {
        self.code.iter().map(|&[op, a, b]| Insn::decode(op, a, b))
    }

    /// Name of variable `n`: a script variable or `system[n]`.
    pub fn variable_name(&self, n: u32) -> String {
        n.checked_sub(USER_VARIABLES)
            .and_then(|i| self.variables.get(i as usize))
            .cloned()
            .unwrap_or_else(|| format!("system[{n}]"))
    }

    /// For each `Call`, the instructions that pushed its arguments, oldest
    /// first (the first one pushed the command name). Found by following
    /// the stack in code order; jumps are not followed, which the compiler's
    /// output never needs (a call's arguments are pushed in one straight
    /// run). `None` for other instructions.
    pub fn call_args(&self) -> Vec<Option<Vec<usize>>> {
        let mut stack: Vec<usize> = Vec::new();
        let mut args = vec![None; self.code.len()];
        let pop = |stack: &mut Vec<usize>, n: usize| {
            let keep = stack.len().saturating_sub(n);
            stack.truncate(keep);
        };
        for (i, insn) in self.insns().enumerate() {
            match insn {
                Insn::PushVar(_, mode) | Insn::PushRef(_, mode) => {
                    if mode != VarMode::Direct {
                        pop(&mut stack, 1);
                    }
                    stack.push(i);
                }
                Insn::PushInt(_) | Insn::PushStr(_) => stack.push(i),
                Insn::Pop | Insn::End | Insn::JumpIfZero(..) | Insn::JumpIfNotZero(..) => {
                    pop(&mut stack, 1)
                }
                Insn::Set
                | Insn::Add
                | Insn::Sub
                | Insn::Mul
                | Insn::Div
                | Insn::Mod
                | Insn::Cmp(_) => {
                    pop(&mut stack, 2);
                    stack.push(i);
                }
                Insn::Neg => {
                    pop(&mut stack, 1);
                    stack.push(i);
                }
                Insn::Call(n) | Insn::Call2(n) => {
                    let n = n as usize;
                    if matches!(insn, Insn::Call(_)) && n > 0 && stack.len() >= n {
                        args[i] = Some(stack[stack.len() - n..].to_vec());
                    }
                    pop(&mut stack, n);
                    stack.push(i);
                }
                Insn::Jump(_) | Insn::Line(_) | Insn::Op14(_) | Insn::Message(_) => {}
                Insn::Unknown(..) => {}
            }
        }
        args
    }

    /// For each `Call`, the instruction that pushed its first argument (the
    /// command name); see [`Self::call_args`].
    pub fn call_heads(&self) -> Vec<Option<usize>> {
        self.call_args()
            .into_iter()
            .map(|a| a.and_then(|a| a.first().copied()))
            .collect()
    }

    /// The string constant instruction `index` pushes, if it pushes one.
    pub fn pushed_string(&self, index: usize) -> Option<u32> {
        let [op, a, b] = *self.code.get(index)?;
        match Insn::decode(op, a, b) {
            Insn::PushStr(id) => Some(id),
            _ => None,
        }
    }

    /// The command name a `Call` at `index` invokes, when its first argument
    /// is a string constant (always so in the shipped scripts).
    pub fn command_at(&self, index: usize) -> Option<&str> {
        let head = (*self.call_heads().get(index)?)?;
        self.command_from_head(head)
    }

    /// The command name pushed by instruction `head` (see [`Self::call_heads`]).
    pub fn command_from_head(&self, head: usize) -> Option<&str> {
        let [op, a, b] = self.code[head];
        match Insn::decode(op, a, b) {
            Insn::PushStr(id) => self.strings.get(id as usize).map(String::as_str),
            _ => None,
        }
    }

    /// A text listing: one instruction per line, jump targets labelled.
    pub fn disassemble(&self) -> String {
        let mut targets = std::collections::BTreeSet::new();
        for insn in self.insns() {
            if let Insn::Jump(t) | Insn::JumpIfZero(t, _) | Insn::JumpIfNotZero(t, _) = insn {
                targets.insert(t);
            }
        }
        let mut out = String::new();
        for s in &self.sources {
            let _ = writeln!(out, "; source {s}");
        }
        for (i, v) in self.variables.iter().enumerate() {
            let _ = writeln!(out, "; variable {:#x} {v}", USER_VARIABLES as usize + i);
        }
        let heads = self.call_heads();
        let var = |n: u32, m: VarMode| match m {
            VarMode::Direct => self.variable_name(n),
            VarMode::Indexed => format!("{}[+pop]", self.variable_name(n)),
            VarMode::Array(b) => format!("{}[pop] ({b:#x})", self.variable_name(n)),
        };
        for (i, insn) in self.insns().enumerate() {
            if targets.contains(&(i as u32)) {
                let _ = writeln!(out, "L{i}:");
            }
            let text = match insn {
                Insn::PushVar(n, m) => format!("push    {}", var(n, m)),
                Insn::PushRef(n, m) => format!("ref     {}", var(n, m)),
                Insn::PushInt(v) => format!("push    {v}"),
                Insn::PushStr(id) => match self.strings.get(id as usize) {
                    Some(s) => format!("push    {}", Quoted(s)),
                    None => format!("push    str#{id}"),
                },
                Insn::Pop => "pop".into(),
                Insn::Set => "set".into(),
                Insn::Add => "add".into(),
                Insn::Sub => "sub".into(),
                Insn::Mul => "mul".into(),
                Insn::Div => "div".into(),
                Insn::Mod => "mod".into(),
                Insn::Neg => "neg".into(),
                Insn::Cmp(c) => format!("cmp     {}", c.symbol()),
                Insn::End => "end".into(),
                Insn::Jump(t) => format!("jmp     L{t}"),
                Insn::JumpIfZero(t, keep) => {
                    format!("jz      L{t}{}", if keep { " keep" } else { "" })
                }
                Insn::JumpIfNotZero(t, keep) => {
                    format!("jnz     L{t}{}", if keep { " keep" } else { "" })
                }
                Insn::Call(n) => match heads[i].and_then(|h| self.command_from_head(h)) {
                    Some(name) => format!("call    {n} ; {name}"),
                    None => format!("call    {n}"),
                },
                Insn::Call2(n) => format!("call2   {n}"),
                Insn::Line(n) => format!("line    {n}"),
                Insn::Op14(n) => format!("op14    {n}"),
                Insn::Message(n) => format!("message {n}"),
                Insn::Unknown(op, a, b) => format!("op{op:#x}   {a:#x} {b:#x}"),
            };
            let _ = writeln!(out, "{i:6}  {text}");
        }
        out
    }
}

/// A string shown in quotes with control characters escaped.
struct Quoted<'a>(&'a str);

impl fmt::Display for Quoted<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "\"{}\"", self.0.escape_debug())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiny() -> Script {
        Script {
            sources: vec!["txt\\a.tx2".into()],
            variables: vec!["tmp".into()],
            strings: vec!["Setmes".into(), "やあ".into()],
            code: vec![
                [2, 2, 0],
                [2, 2, 1],
                [16, 2, 0],
                [3, 0, 0],
                [2, 1, 0],
                [12, 0, 0],
            ],
        }
    }

    #[test]
    fn round_trip_and_commands() {
        let s = tiny();
        let bytes = s.to_bytes();
        assert_eq!(Script::parse(&bytes).unwrap(), s);
        assert_eq!(s.command_at(2), Some("Setmes"));
        assert_eq!(s.variable_name(0x400), "tmp");
        assert_eq!(s.variable_name(3), "system[3]");
        let text = s.disassemble();
        assert!(text.contains("call    2 ; Setmes"), "{text}");
    }

    #[test]
    fn errors() {
        assert_eq!(
            Script::parse(&[0x41, 0]),
            Err(ScriptError::UnterminatedTable(0))
        );
        assert_eq!(Script::parse(&[0; 6 + 5]), Err(ScriptError::BadCodeSize(5)));
    }
}
