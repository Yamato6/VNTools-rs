//! Compiled scripts (`.obj` in `SCRIPT.DAT`) and a disassembler.
//!
//! The virtual machine lives in `PMAIL.EXE` (`0x401f30`, one instruction
//! per call; loader at `0x4011e0`). A script file is:
//!
//! ```text
//! u16 pool_end          offset of the function table
//! u16 pool_count
//! (u16 offset, u16 length) * pool_count     string pool, NUL-terminated
//! ... pool data ...                          Shift-JIS strings
//! u32 table_size        4 + 8 * functions
//! function * n          see [`Function`]
//! u32 * k               instructions
//! u16 id                script id (also bytes 0-1 of the pack entry header)
//! u16 3                 format version
//! ```
//!
//! Every instruction is a little-endian `u32`: opcode in bits 24-31, an
//! operand mode in bits 16-23 and a 16-bit operand. See [`Opcode`] and
//! [`Operand`].

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use thiserror::Error;

use crate::pack::Layout;

/// Errors produced while parsing a script.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ScriptError {
    #[error("script is truncated ({0})")]
    Truncated(&'static str),
    #[error("bad script layout: {0}")]
    BadLayout(String),
}

/// An exported function, callable from any script with `usr`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Function {
    /// Global function number (the operand of `usr`).
    pub index: u8,
    /// Always 0 in the shipped scripts.
    pub unknown: u8,
    /// Number of parameters.
    pub params: i16,
    /// Entry point: the instruction after the function's
    /// [`Opcode::Begin`]; `usr` jumps here.
    pub start: u16,
    /// One past the function's [`Opcode::End`].
    pub end: u16,
}

/// The operations of the virtual machine.
///
/// The machine has one accumulator, a value stack, and 16-bit variables.
/// The accumulator also remembers what kind of value it holds (number,
/// variable, string), which some operations check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opcode {
    /// `00`: stop the script.
    Halt,
    /// `01`: jump (relative operand).
    Jump,
    /// `02`: jump if the accumulator is non-zero.
    JumpIfTrue,
    /// `03`: jump if the accumulator is zero.
    JumpIfFalse,
    /// `04`: return from a `usr` function.
    Return,
    /// `05`: call engine function `n` with `k` arguments from the stack.
    Sys,
    /// `06`: call script function `n` (see [`Function`]).
    Usr,
    /// `07`: start of a function (no-op).
    Begin,
    /// `08`: end of a function (no-op).
    End,
    /// `09`: add the string in the accumulator to the message log.
    Text,
    /// `0A`: clear the message log.
    ClearText,
    /// `10`: store the accumulator into a variable.
    Store,
    /// `11`: load the operand into the accumulator.
    Load,
    /// `20`: push the accumulator.
    Push,
    /// `21`: pop `n` values; the accumulator gets the last one.
    Pop,
}

impl Opcode {
    pub fn from_byte(byte: u8) -> Option<Self> {
        Some(match byte {
            0x00 => Self::Halt,
            0x01 => Self::Jump,
            0x02 => Self::JumpIfTrue,
            0x03 => Self::JumpIfFalse,
            0x04 => Self::Return,
            0x05 => Self::Sys,
            0x06 => Self::Usr,
            0x07 => Self::Begin,
            0x08 => Self::End,
            0x09 => Self::Text,
            0x0A => Self::ClearText,
            0x10 => Self::Store,
            0x11 => Self::Load,
            0x20 => Self::Push,
            0x21 => Self::Pop,
            _ => return None,
        })
    }

    pub fn mnemonic(self) -> &'static str {
        match self {
            Self::Halt => "halt",
            Self::Jump => "jmp",
            Self::JumpIfTrue => "jt",
            Self::JumpIfFalse => "jf",
            Self::Return => "ret",
            Self::Sys => "sys",
            Self::Usr => "usr",
            Self::Begin => "begin",
            Self::End => "end",
            Self::Text => "text",
            Self::ClearText => "cleartext",
            Self::Store => "store",
            Self::Load => "load",
            Self::Push => "push",
            Self::Pop => "pop",
        }
    }
}

/// A decoded operand (`PMAIL.EXE` `0x401fbc`, keyed by the mode byte).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operand {
    /// Mode `00`: the value 0.
    Zero,
    /// Mode `01`: the value 1 (`push` always uses it).
    One,
    /// Mode `02`: the operand's high byte (`usr` function number).
    High(u8),
    /// Mode `03`: a 16-bit number.
    Number(u16),
    /// Mode `04`: two bytes (`sys` function number and argument count).
    Pair(u8, u8),
    /// Mode `05`: the value of the expression in pool entry `n`.
    Expression(u16),
    /// Mode `10`: a forward jump of `n` instructions (from the next one).
    Forward(u16),
    /// Mode `11`: a backward jump of `n` instructions.
    Backward(u16),
    /// Mode `20`: variable `n`. Bits 12-15 select the type: 0 bit, 1 `i8`,
    /// 2 `u8`, 3 `i16`, 4 `u16`, 5 engine variable.
    Variable(u16),
    /// Modes `40`-`45`: a stack slot. Even modes count down from the top
    /// (`n` = 1 is the top), odd modes count up.
    Stack { mode: u8, slot: u16 },
    /// Mode `80`: pool entry `n` (a string).
    Pool(u16),
    /// Any other mode (the engine reports an error).
    Unknown { mode: u8, value: u16 },
}

impl Operand {
    pub fn decode(mode: u8, value: u16) -> Self {
        let [low, high] = value.to_le_bytes();
        match mode {
            0x00 => Self::Zero,
            0x01 => Self::One,
            0x02 => Self::High(high),
            0x03 => Self::Number(value),
            0x04 => Self::Pair(high, low),
            0x05 => Self::Expression(value),
            0x10 => Self::Forward(value),
            0x11 => Self::Backward(value),
            0x20 => Self::Variable(value),
            0x40..=0x45 => Self::Stack { mode, slot: value },
            0x80 => Self::Pool(value),
            _ => Self::Unknown { mode, value },
        }
    }
}

/// One instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Instruction {
    pub opcode: u8,
    pub mode: u8,
    pub value: u16,
}

impl Instruction {
    pub fn from_word(word: u32) -> Self {
        Self {
            opcode: (word >> 24) as u8,
            mode: (word >> 16) as u8,
            value: word as u16,
        }
    }

    pub fn op(&self) -> Option<Opcode> {
        Opcode::from_byte(self.opcode)
    }

    pub fn operand(&self) -> Operand {
        Operand::decode(self.mode, self.value)
    }

    /// Target of a relative jump at instruction `pc`.
    pub fn jump_target(&self, pc: usize) -> Option<usize> {
        if !matches!(
            self.op(),
            Some(Opcode::Jump | Opcode::JumpIfTrue | Opcode::JumpIfFalse)
        ) {
            return None;
        }
        match self.operand() {
            Operand::Forward(n) => Some(pc + 1 + usize::from(n)),
            Operand::Backward(n) => (pc + 1).checked_sub(usize::from(n)),
            _ => None,
        }
    }
}

/// A parsed script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Script {
    /// Script id; scripts refer to each other by file name, the engine
    /// caches pools by id.
    pub id: u16,
    /// Format version (3 in every shipped file).
    pub version: u16,
    /// Pool entries without their terminating NUL.
    pub pool: Vec<Vec<u8>>,
    pub functions: Vec<Function>,
    pub code: Vec<Instruction>,
    /// Replacement texts for pool entries (a translation, see
    /// [`crate::text`]), returned by [`Script::text`] instead of the
    /// Shift-JIS original.
    overrides: BTreeMap<u16, String>,
}

fn u16_at(data: &[u8], at: usize, what: &'static str) -> Result<u16, ScriptError> {
    data.get(at..at + 2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .ok_or(ScriptError::Truncated(what))
}

fn u32_at(data: &[u8], at: usize, what: &'static str) -> Result<u32, ScriptError> {
    data.get(at..at + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .ok_or(ScriptError::Truncated(what))
}

impl Script {
    /// Parses a decompressed `.obj` file.
    pub fn parse(data: &[u8]) -> Result<Self, ScriptError> {
        if data.len() < 8 {
            return Err(ScriptError::Truncated("header"));
        }
        let pool_end = usize::from(u16_at(data, 0, "header")?);
        let count = usize::from(u16_at(data, 2, "header")?);
        let mut pool = Vec::with_capacity(count);
        for i in 0..count {
            let offset = usize::from(u16_at(data, 4 + i * 4, "pool index")?);
            let len = usize::from(u16_at(data, 6 + i * 4, "pool index")?);
            let bytes = data
                .get(offset..offset + len)
                .ok_or_else(|| ScriptError::BadLayout(format!("pool entry {i} out of range")))?;
            let text = bytes.strip_suffix(&[0]).unwrap_or(bytes);
            pool.push(text.to_vec());
        }

        let table_size = u32_at(data, pool_end, "function table")? as usize;
        if table_size < 4 || (table_size - 4) % 8 != 0 {
            return Err(ScriptError::BadLayout(format!(
                "function table size {table_size}"
            )));
        }
        let mut functions = Vec::new();
        for at in (pool_end + 4..pool_end + table_size).step_by(8) {
            let entry = data
                .get(at..at + 8)
                .ok_or(ScriptError::Truncated("function table"))?;
            functions.push(Function {
                index: entry[0],
                unknown: entry[1],
                params: i16::from_le_bytes([entry[2], entry[3]]),
                start: u16::from_le_bytes([entry[4], entry[5]]),
                end: u16::from_le_bytes([entry[6], entry[7]]),
            });
        }

        let code_start = pool_end + table_size;
        let code_end = data.len() - 4;
        if code_start > code_end || (code_end - code_start) % 4 != 0 {
            return Err(ScriptError::BadLayout(format!(
                "code from {code_start:#x} to {code_end:#x} is not whole instructions"
            )));
        }
        let code = data[code_start..code_end]
            .chunks_exact(4)
            .map(|w| Instruction::from_word(u32::from_le_bytes([w[0], w[1], w[2], w[3]])))
            .collect();
        Ok(Self {
            id: u16_at(data, code_end, "trailer")?,
            version: u16_at(data, code_end + 2, "trailer")?,
            pool,
            functions,
            code,
            overrides: BTreeMap::new(),
        })
    }

    /// Pool entry `n` as text: its replacement if one was set with
    /// [`Script::set_text`], otherwise the original (see [`decode_text`]).
    pub fn text(&self, index: u16) -> Option<String> {
        let original = self.pool.get(usize::from(index))?;
        Some(match self.overrides.get(&index) {
            Some(text) => text.clone(),
            None => decode_text(original),
        })
    }

    /// Pool entry `n` as the game ships it, ignoring replacements.
    pub fn original_text(&self, index: u16) -> Option<String> {
        self.pool.get(usize::from(index)).map(|b| decode_text(b))
    }

    /// Replaces the text of pool entry `index` (for translations). Only
    /// [`Script::text`] sees it: the pool bytes, which expressions are
    /// evaluated from, stay as they are. Returns `false` if the entry
    /// does not exist.
    pub fn set_text(&mut self, index: u16, text: impl Into<String>) -> bool {
        if usize::from(index) >= self.pool.len() {
            return false;
        }
        self.overrides.insert(index, text.into());
        true
    }

    /// Drops every replacement set with [`Script::set_text`].
    pub fn clear_texts(&mut self) {
        self.overrides.clear();
    }
}

/// Decodes a pool string from Shift-JIS. Bytes that are not valid
/// Shift-JIS (the expression language uses `0xFF` as a marker) are written
/// as `\xNN`.
pub fn decode_text(bytes: &[u8]) -> String {
    let mut out = String::new();
    let mut i = 0;
    while i < bytes.len() {
        let lead = bytes[i];
        let width = if matches!(lead, 0x81..=0x9F | 0xE0..=0xFC) && i + 1 < bytes.len() {
            2
        } else {
            1
        };
        let unit = &bytes[i..i + width];
        let (text, had_errors) = encoding_rs::SHIFT_JIS.decode_without_bom_handling(unit);
        if had_errors {
            // Escape only the first byte; the next one may start a valid
            // character.
            let _ = write!(out, "\\x{lead:02X}");
            i += 1;
        } else {
            out.push_str(&text);
            i += width;
        }
    }
    out
}

/// Names of the engine functions Pure Mail's scripts call (see
/// `FORMATS.md`). The extras menu's (`d0`–`d2`, `d4`) and unused numbers
/// are printed as a number.
pub fn sys_name(number: u8) -> Option<&'static str> {
    Some(match number {
        0x01 => "message",
        0x03 => "hide_window",
        0x04 => "history_entry",
        0x05 => "speaker",
        0x07 => "choice",
        0x10 => "goto_script",
        0x11 => "clear_variables",
        0x12 => "date",
        0x13 | 0x14 => "restore_point",
        0x15 => "debug_note",
        0x17 => "ask_names",
        0x18 | 0xd8 => "clear_history",
        0x19 => "branch_label",
        0x20 => "wait_click",
        0x21 | 0x22 => "wait",
        0x30 => "background",
        0x31 => "character",
        0x32 => "game_shortcuts",
        0x33 => "popup",
        0x34 => "label",
        0x35 => "movie",
        0x40 => "transition",
        0x41 => "show_scene",
        0x45 => "fill",
        0x50 => "clock",
        0x60 => "sound",
        0x63 => "stop_sound",
        0x64 => "fade_sound",
        0x65 => "wait_sound",
        0x70 => "music",
        0x73 => "stop_music",
        0x74 => "fade_music",
        0x80 => "voice",
        0x83 => "stop_voice",
        0x85 => "wait_voice",
        0x89 => "calendar_voice",
        0xa0 | 0xa2 | 0xa4 => "chat_line",
        0xa1 => "clear_chat",
        0xa3 => "show_chat",
        0xb0 | 0xb2 => "mail_line",
        0xb1 => "close_mail",
        0xb3 => "show_mail",
        0xc1 => "close_letter",
        0xc2 => "letter_paragraph",
        0xc3 => "show_letter",
        0xd3 => "staff_roll",
        0xd5 => "title_menu",
        0xd6 => "record_memory",
        0xd7 => "unlock_scene",
        0xe1 => "load_screen",
        _ => return None,
    })
}

/// Names of the engine functions build 201 (Pleasure Box, `pleasure.exe`)
/// registers in `0x430260` where they differ from Pure Mail's (see
/// `FORMATS.md`, "Engine functions of build 201"); every other number
/// keeps its [`sys_name`]. Numbers not reversed print as a number.
pub fn sys_name_201(number: u8) -> Option<&'static str> {
    Some(match number {
        0x09 => "choice_1",
        0x0a => "discard_message",
        0x1a => "quit_game",
        0x1b => "stop_skip",
        0x1c => "install_wallpaper",
        0x42 => "clear_scene",
        0x50 => "quiz_round",
        0x51 => "quiz_question",
        0x52 => "reset_quiz",
        0x53 => "clear_quiz",
        0x54 => "quiz_title_menu",
        0x55 => "quiz_opponent_menu",
        0x56 => "quiz_continue",
        0x57 => "quiz_options",
        0x58 => "reset_quiz_count",
        0x75 => "wait_music",
        0x78 => "typing_continue",
        0x79 => "sanm_scene",
        0x7a => "category_menu",
        0x7b => "start_menu",
        0x7c => "toggle_menu",
        0x7d => "typing_total_score",
        0x90 => "typing_round",
        0x91 => "typing_word",
        0x92 => "reset_typing",
        0x93 => "typing_gauge",
        0x94 => "typing_versus",
        0x95 => "typing_versus_still",
        0x96 => "pc_menu",
        0x97 => "clear_typing",
        0x98 => "map_square",
        0x9a => "typing_options",
        0x9b => "clear_typing_results",
        0x9c => "typing_round_score",
        0x9d => "auto_advance",
        0x9e => "clear_typing_scores",
        0x9f => "pc_submenu",
        0xe8 => "message_1",
        0xea => "message_2",
        0xec => "message_3",
        0xed => "message_4",
        0xee => "message_5",
        0xef => "message_6",
        0xb4 => "message_7",
        0xb5 => "message_8",
        0xb6 => "message_9",
        0xf4 => "display_settings",
        _ => return sys_name(number),
    })
}

/// [`sys_name`] for the engine build that a pack [`Layout`] belongs to.
pub fn sys_name_in(layout: Layout, number: u8) -> Option<&'static str> {
    match layout {
        Layout::Adv2 => sys_name(number),
        Layout::Adv201 => sys_name_201(number),
    }
}

fn quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            c if c.is_control() => {
                let _ = write!(out, "\\u{{{:x}}}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Produces a readable listing of a Pure Mail script.
pub fn disassemble(script: &Script) -> String {
    disassemble_in(script, Layout::Adv2)
}

/// Produces a readable listing of a script of the engine build that a pack
/// [`Layout`] belongs to (it decides the names of engine functions).
pub fn disassemble_in(script: &Script, layout: Layout) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "; script id {} (version {}), {} pool entries, {} instructions",
        script.id,
        script.version,
        script.pool.len(),
        script.code.len()
    );
    for f in &script.functions {
        let _ = writeln!(
            out,
            "; function usr {} ({} params): {:04}-{:04}",
            f.index, f.params, f.start, f.end
        );
    }
    let targets: BTreeSet<usize> = script
        .code
        .iter()
        .enumerate()
        .filter_map(|(pc, ins)| ins.jump_target(pc))
        .collect();
    let entries: BTreeSet<usize> = script
        .functions
        .iter()
        .map(|f| usize::from(f.start).saturating_sub(1))
        .collect();

    for (pc, ins) in script.code.iter().enumerate() {
        if entries.contains(&pc) {
            out.push('\n');
        }
        if targets.contains(&pc) {
            let _ = writeln!(out, "L{pc:04}:");
        }
        let mnemonic = ins.op().map_or_else(
            || format!("op{:02x}", ins.opcode),
            |op| op.mnemonic().into(),
        );
        let operand = match (ins.op(), ins.operand()) {
            (Some(Opcode::Push), Operand::One) => String::new(),
            (Some(Opcode::Text | Opcode::Halt | Opcode::Return), Operand::Zero) => String::new(),
            (Some(Opcode::Begin | Opcode::End), Operand::Zero) => String::new(),
            (Some(Opcode::Sys), Operand::Pair(n, argc)) => match sys_name_in(layout, n) {
                Some(name) => format!("{n:#04x} {name}, {argc}"),
                None => format!("{n:#04x}, {argc}"),
            },
            (Some(Opcode::Usr | Opcode::Begin), Operand::High(n)) => n.to_string(),
            (_, operand) => match ins.jump_target(pc) {
                Some(target) => format!("L{target:04}"),
                None => format_operand(script, operand),
            },
        };
        let line = format!("{pc:04}  {mnemonic:<9} {operand}");
        let _ = writeln!(out, "{}", line.trim_end());
    }
    out
}

fn format_operand(script: &Script, operand: Operand) -> String {
    match operand {
        Operand::Zero => "0".into(),
        Operand::One => "1".into(),
        Operand::High(n) => format!("{n}"),
        Operand::Number(n) => format!("#{n}"),
        Operand::Pair(a, b) => format!("{a}, {b}"),
        Operand::Expression(n) => match script.text(n) {
            Some(text) => format!("expr {}", quote(text.trim_end())),
            None => format!("expr pool[{n}]?"),
        },
        Operand::Forward(n) => format!("+{n}"),
        Operand::Backward(n) => format!("-{n}"),
        Operand::Variable(n) => format!("${n}"),
        Operand::Stack { mode, slot } if mode % 2 == 0 => format!("stack[-{slot}]"),
        Operand::Stack { slot, .. } => format!("stack[+{slot}]"),
        Operand::Pool(n) => match script.text(n) {
            Some(text) => quote(&text),
            None => format!("pool[{n}]?"),
        },
        Operand::Unknown { mode, value } => format!("?{mode:02x}:{value:04x}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a script with the given pool, functions and code.
    fn build(pool: &[&[u8]], functions: &[[u8; 8]], code: &[u32], id: u16) -> Vec<u8> {
        let header = 4 + pool.len() * 4;
        let mut data = vec![0u8; header];
        let mut offset = header;
        let mut strings = Vec::new();
        for (i, s) in pool.iter().enumerate() {
            let len = s.len() + 1;
            data[4 + i * 4..6 + i * 4].copy_from_slice(&(offset as u16).to_le_bytes());
            data[6 + i * 4..8 + i * 4].copy_from_slice(&(len as u16).to_le_bytes());
            strings.extend_from_slice(s);
            strings.push(0);
            offset += len;
        }
        data.extend_from_slice(&strings);
        let pool_end = data.len() as u16;
        data[0..2].copy_from_slice(&pool_end.to_le_bytes());
        data[2..4].copy_from_slice(&(pool.len() as u16).to_le_bytes());
        data.extend_from_slice(&(4 + 8 * functions.len() as u32).to_le_bytes());
        for f in functions {
            data.extend_from_slice(f);
        }
        for w in code {
            data.extend_from_slice(&w.to_le_bytes());
        }
        data.extend_from_slice(&id.to_le_bytes());
        data.extend_from_slice(&3u16.to_le_bytes());
        data
    }

    #[test]
    fn parses_and_disassembles() {
        let pool: [&[u8]; 2] = [b"\x83n\x83\x8d\x81[", b"$12388 1 == "];
        let code = [
            0x1180_0000, // load "ハロー"
            0x0900_0000, // text
            0x0504_0100, // sys 0x01 message, 0
            0x1105_0001, // load expr
            0x0310_0001, // jf +1
            0x0111_0004, // jmp -4 -> 1
            0x0000_0000, // halt
        ];
        let data = build(&pool, &[], &code, 42);
        let script = Script::parse(&data).unwrap();
        assert_eq!(script.id, 42);
        assert_eq!(script.version, 3);
        assert_eq!(script.text(0).unwrap(), "ハロー");
        assert_eq!(script.code.len(), 7);
        assert_eq!(script.code[4].jump_target(4), Some(6));
        assert_eq!(script.code[5].jump_target(5), Some(2));

        let listing = disassemble(&script);
        assert!(listing.contains("0000  load      \"ハロー\""), "{listing}");
        assert!(
            listing.contains("0002  sys       0x01 message, 0"),
            "{listing}"
        );
        assert!(
            listing.contains("0003  load      expr \"$12388 1 ==\""),
            "{listing}"
        );
        assert!(listing.contains("L0002:"), "{listing}");
        assert!(listing.contains("0004  jf        L0006"), "{listing}");
    }

    #[test]
    fn names_engine_functions_per_build() {
        assert_eq!(sys_name(0x50), Some("clock"));
        assert_eq!(sys_name_in(Layout::Adv2, 0xef), None);
        assert_eq!(sys_name_in(Layout::Adv201, 0x50), Some("quiz_round"));
        assert_eq!(sys_name_in(Layout::Adv201, 0xef), Some("message_6"));
        // Numbers build 201 shares with Pure Mail keep their names.
        assert_eq!(sys_name_in(Layout::Adv201, 0x05), Some("speaker"));
        assert_eq!(
            sys_name_in(Layout::Adv201, 0x9b),
            Some("clear_typing_results")
        );
        // Registered but never called, not reversed.
        assert_eq!(sys_name_in(Layout::Adv201, 0x99), None);

        let script = Script::parse(&build(&[], &[], &[0x0504_ef00], 1)).unwrap();
        assert!(disassemble_in(&script, Layout::Adv201).contains("sys       0xef message_6, 0"));
        assert!(disassemble(&script).contains("sys       0xef, 0"));
    }

    #[test]
    fn replaces_pool_texts() {
        let mut script = Script::parse(&build(&[b"\x83n", b"x"], &[], &[0], 1)).unwrap();
        assert!(script.set_text(0, "Hola"));
        assert!(!script.set_text(2, "nope"));
        assert_eq!(script.text(0).as_deref(), Some("Hola"));
        assert_eq!(script.original_text(0).as_deref(), Some("ハ"));
        assert_eq!(script.text(1).as_deref(), Some("x"));
        assert_eq!(script.text(2), None);
        assert_eq!(script.pool[0], b"\x83n");
        script.clear_texts();
        assert_eq!(script.text(0).as_deref(), Some("ハ"));
    }

    #[test]
    fn parses_function_table() {
        let f = [7, 0, 1, 0, 1, 0, 4, 0];
        let code = [0x0702_0700, 0x2101_0000, 0x0400_0000, 0x0800_0000];
        let script = Script::parse(&build(&[], &[f], &code, 1)).unwrap();
        assert_eq!(
            script.functions,
            [Function {
                index: 7,
                unknown: 0,
                params: 1,
                start: 1,
                end: 4
            }]
        );
        assert!(disassemble(&script).contains("; function usr 7 (1 params): 0001-0004"));
    }

    #[test]
    fn escapes_bytes_that_are_not_shift_jis() {
        assert_eq!(decode_text(b"\xffI5 "), "\\xFFI5 ");
        assert_eq!(decode_text(b"a\xffb\xff"), "a\\xFFb\\xFF");
    }

    #[test]
    fn rejects_broken_layouts() {
        let mut data = build(&[], &[], &[0], 1);
        data.insert(data.len() - 4, 0);
        assert!(matches!(
            Script::parse(&data),
            Err(ScriptError::BadLayout(_))
        ));
        assert!(matches!(
            Script::parse(&[0; 3]),
            Err(ScriptError::Truncated(_))
        ));
    }
}
