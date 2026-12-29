//! Compiled scripts, `BurikoCompiledScriptVer1.00`: their instructions and
//! strings.
//!
//! The instructions are u32 words, an operation and its operands, and the
//! strings follow them. Nothing tells where the strings start but the
//! instructions themselves: they end where the first string that any of them
//! uses starts. [`Script::parse`] walks them one by one and fails if they do
//! not end exactly there, so a number is never taken for an operation.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write;

use thiserror::Error;

const MAGIC: &[u8] = b"BurikoCompiledScriptVer1.00\0";

/// Pushes a number.
pub const PUSH: u32 = 0x00;
/// Pushes the address of an instruction.
pub const PUSH_CODE: u32 = 0x01;
/// Pushes a string.
pub const PUSH_STRING: u32 = 0x03;
/// Names the function that is called next (for debugging).
pub const FUNCTION: u32 = 0x7E;
/// Names the source file, and the line in it (for debugging).
pub const SOURCE_LINE: u32 = 0x7F;
/// Shows a message.
pub const MESSAGE: u32 = 0x140;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ScriptError {
    #[error("not a BurikoCompiledScriptVer1.00 script")]
    Magic,
    #[error("the script's header does not fit in it")]
    Header,
    #[error("the string of the instruction at {0:#x} is not after it")]
    String(usize),
    #[error("the instructions do not end where the strings start, at {0:#x}")]
    End(usize),
}

/// Operand words of an operation. 0x17, 0x3F and 0x7B come from prior work:
/// the game at hand has none.
fn operands(operation: u32) -> usize {
    match operation {
        0x00..=0x03 | 0x08..=0x0A | 0x17 | 0x19 | 0x3F | FUNCTION => 1,
        SOURCE_LINE => 2,
        0x7B => 3,
        _ => 0,
    }
}

fn has_string(operation: u32) -> bool {
    matches!(operation, PUSH_STRING | FUNCTION | SOURCE_LINE)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Instruction {
    /// Offset from the start of the code, as the script's own addresses.
    pub at: usize,
    pub operation: u32,
    operands: [u32; 3],
}

impl Instruction {
    pub fn operands(&self) -> &[u32] {
        &self.operands[..operands(self.operation)]
    }

    /// The offset of its string from the start of the code, if it has one.
    pub fn string(&self) -> Option<usize> {
        has_string(self.operation).then_some(self.operands[0] as usize)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Script {
    data: Vec<u8>,
    /// Offset of the code in the file.
    code: usize,
    instructions: Vec<Instruction>,
}

fn word(data: &[u8], at: usize) -> Option<u32> {
    let bytes = data.get(at..)?.first_chunk()?;
    Some(u32::from_le_bytes(*bytes))
}

/// The bytes before the first NUL, or all.
fn until_nul(data: &[u8]) -> &[u8] {
    data.split(|&b| b == 0).next().unwrap_or_default()
}

/// Shift-JIS (code page 932), with U+FFFD for what is not.
pub fn decode_text(text: &[u8]) -> String {
    let text = encoding_rs::SHIFT_JIS.decode_without_bom_handling(text);
    text.0.into_owned()
}

impl Script {
    /// Reads a script without its DSC layer ([`crate::unpack`]).
    pub fn parse(data: &[u8]) -> Result<Script, ScriptError> {
        if !data.starts_with(MAGIC) {
            return Err(ScriptError::Magic);
        }
        let header = word(data, MAGIC.len()).ok_or(ScriptError::Header)?;
        let code = MAGIC.len().saturating_add(header as usize);
        if header < 4 || code > data.len() {
            return Err(ScriptError::Header);
        }
        let body = &data[code..];
        let mut instructions = Vec::new();
        // Where the strings start, as far as is known; without strings the
        // instructions take all the whole words.
        let mut strings = body.len() / 4 * 4;
        let mut at = 0;
        while at < strings {
            let operation = word(body, at).ok_or(ScriptError::End(strings))?;
            let mut values = [0; 3];
            let count = operands(operation);
            for (i, value) in values[..count].iter_mut().enumerate() {
                *value = word(body, at + 4 + i * 4).ok_or(ScriptError::End(strings))?;
            }
            let instruction = Instruction {
                at,
                operation,
                operands: values,
            };
            if let Some(string) = instruction.string() {
                // Names for debugging may lie: those of the English patch
                // point past the end in some scripts, which run anyway.
                let past_end = string >= body.len();
                if string <= at || (past_end && operation == PUSH_STRING) {
                    return Err(ScriptError::String(at));
                }
                if !past_end {
                    strings = strings.min(string);
                }
            }
            instructions.push(instruction);
            at += 4 + count * 4;
        }
        if at != strings {
            return Err(ScriptError::End(strings));
        }
        Ok(Script {
            data: data.to_vec(),
            code,
            instructions,
        })
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.data
    }

    pub fn instructions(&self) -> &[Instruction] {
        &self.instructions
    }

    /// The string at an offset from the start of the code, in Shift-JIS.
    /// Empty past the end.
    pub fn string(&self, offset: usize) -> &[u8] {
        let start = self.code.saturating_add(offset);
        until_nul(self.data.get(start..).unwrap_or_default())
    }

    /// The places among the instructions of those that push a string. The
    /// number of a string is its position here: a translated script keeps
    /// it, as only the strings change.
    pub fn pushes(&self) -> Vec<usize> {
        let instructions = self.instructions.iter().enumerate();
        instructions
            .filter(|(_, instruction)| instruction.operation == PUSH_STRING)
            .map(|(i, _)| i)
            .collect()
    }

    /// Names of the script's functions and the offsets of their code, from
    /// the header. Empty if it holds something else.
    pub fn functions(&self) -> Vec<(String, usize)> {
        let read = || {
            let header = &self.data[MAGIC.len()..self.code];
            let count = word(header, 8)?;
            let mut rest = header.get(12..)?;
            let mut functions = Vec::new();
            for _ in 0..count {
                let name = until_nul(rest);
                let address = word(rest, name.len() + 1)?;
                functions.push((decode_text(name), address as usize));
                rest = &rest[name.len() + 5..];
            }
            Some(functions)
        };
        read().unwrap_or_default()
    }

    /// A copy with other strings, by the number of the instruction that
    /// pushes each ([`Script::pushes`]). They go at the end, and everything
    /// else stays in its place.
    ///
    /// But the first string marks the end of the instructions. If nothing
    /// uses it any more, all the strings are written again after them.
    pub fn with_strings(&self, strings: &BTreeMap<usize, Vec<u8>>) -> Script {
        let mut new = self.clone();
        let pushes = self.pushes();
        let mut added: HashMap<&[u8], u32> = HashMap::new();
        for (&number, text) in strings {
            let Some(&index) = pushes.get(number) else {
                continue;
            };
            let old = self.instructions[index].operands[0];
            if self.string(old as usize) == text {
                continue;
            }
            let offset = *added.entry(text).or_insert_with(|| {
                if new.data.last() != Some(&0) {
                    new.data.push(0);
                }
                let offset = (new.data.len() - self.code) as u32;
                new.data.extend_from_slice(text);
                new.data.push(0);
                offset
            });
            new.point(index, offset);
        }
        let start = |script: &Script| {
            let strings = script.instructions.iter().filter_map(Instruction::string);
            strings.min()
        };
        if start(&new) != start(self) {
            new.write_strings_again();
        }
        new
    }

    /// Changes the string of an instruction.
    fn point(&mut self, index: usize, offset: u32) {
        let instruction = &mut self.instructions[index];
        instruction.operands[0] = offset;
        let at = self.code + instruction.at + 4;
        self.data[at..at + 4].copy_from_slice(&offset.to_le_bytes());
    }

    fn write_strings_again(&mut self) {
        let used: BTreeSet<usize> = (self.instructions.iter())
            .filter_map(Instruction::string)
            .collect();
        let end =
            (self.instructions.last()).map_or(0, |last| last.at + 4 + last.operands().len() * 4);
        let mut places = HashMap::new();
        let mut strings = Vec::new();
        for offset in used {
            places.insert(offset, (end + strings.len()) as u32);
            strings.extend_from_slice(self.string(offset));
            strings.push(0);
        }
        self.data.truncate(self.code + end);
        self.data.extend(strings);
        for index in 0..self.instructions.len() {
            if let Some(offset) = self.instructions[index].string() {
                self.point(index, places[&offset]);
            }
        }
    }

    /// The instructions as text, one per line. Pushed strings have their
    /// number.
    pub fn listing(&self) -> String {
        let mut labels: BTreeMap<usize, Vec<String>> = BTreeMap::new();
        for (name, address) in self.functions() {
            labels.entry(address).or_default().push(name);
        }
        let mut out = String::new();
        let mut number = 0;
        for instruction in &self.instructions {
            for name in labels.get(&instruction.at).into_iter().flatten() {
                let _ = writeln!(out, "\n{name}:");
            }
            let _ = write!(out, "{:08x}  ", instruction.at);
            let operands = instruction.operands();
            let string = instruction
                .string()
                .map(|offset| decode_text(self.string(offset)));
            let string = string.unwrap_or_default();
            let _ = match instruction.operation {
                PUSH => writeln!(out, "push {}", operands[0] as i32),
                PUSH_CODE => writeln!(out, "push code {:08x}", operands[0]),
                PUSH_STRING => {
                    number += 1;
                    writeln!(out, "push {string:?}  ; string {}", number - 1)
                }
                FUNCTION => writeln!(out, "function {string}"),
                SOURCE_LINE => writeln!(out, "line {string} {}", operands[1]),
                MESSAGE => writeln!(out, "message"),
                operation => {
                    let _ = write!(out, "op {operation:03x}");
                    for operand in operands {
                        let _ = write!(out, " {operand:#x}");
                    }
                    writeln!(out)
                }
            };
        }
        out
    }
}

/// Builds a script for tests: operations with their operands, `Err` for a
/// string.
#[cfg(test)]
pub(crate) fn build(code: &[(u32, &[Result<u32, &str>])]) -> Vec<u8> {
    let size: usize = code
        .iter()
        .map(|(_, operands)| 4 + operands.len() * 4)
        .sum();
    let (mut words, mut strings) = (Vec::new(), Vec::new());
    for (operation, operands) in code {
        words.extend(operation.to_le_bytes());
        for operand in *operands {
            let value = operand.unwrap_or_else(|text| {
                let offset = (size + strings.len()) as u32;
                strings.extend(vntools_po::charmap::encode_sjis(text).unwrap());
                strings.push(0);
                offset
            });
            words.extend(value.to_le_bytes());
        }
    }
    let mut data = MAGIC.to_vec();
    data.extend(20u32.to_le_bytes());
    data.extend([0, 0, 0, 0, 1, 0, 0, 0]);
    data.extend(b"f\0\0\0\0\0\0\0");
    data.extend(words);
    data.extend(strings);
    data
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<u8> {
        build(&[
            (SOURCE_LINE, &[Err("a.s"), Ok(3)]),
            (PUSH, &[Ok(3)]),
            // A string pushed after the number of the operation that does it.
            (PUSH_STRING, &[Err("一")]),
            (MESSAGE, &[]),
            (PUSH_STRING, &[Err("two")]),
        ])
    }

    fn texts(script: &Script) -> Vec<String> {
        let string = |i: usize| script.instructions()[i].string().unwrap();
        let pushes = script.pushes().into_iter();
        pushes
            .map(|i| decode_text(script.string(string(i))))
            .collect()
    }

    #[test]
    fn instructions_end_at_the_first_string() {
        let data = sample();
        let script = Script::parse(&data).unwrap();
        assert_eq!(script.as_bytes(), data);
        assert_eq!(script.instructions().len(), 5);
        assert_eq!(texts(&script), ["一", "two"]);
        assert_eq!(script.functions(), [("f".to_owned(), 0)]);
        assert_eq!(
            script.listing(),
            "\nf:\n00000000  line a.s 3\n0000000c  push 3\n\
             00000014  push \"一\"  ; string 0\n0000001c  message\n\
             00000020  push \"two\"  ; string 1\n"
        );

        let plain = build(&[(PUSH, &[Ok(1)])]);
        assert_eq!(Script::parse(&plain).unwrap().instructions().len(), 1);
    }

    #[test]
    fn bad_scripts_are_errors() {
        let data = sample();
        let parse = |data: &[u8]| Script::parse(data).unwrap_err();
        assert_eq!(parse(b"BurikoCompiledScriptVer1.00"), ScriptError::Magic);
        assert_eq!(parse(&data[..30]), ScriptError::Header);
        assert_eq!(parse(&data[..40]), ScriptError::Header);
        // A string inside the operands of its instruction, and one before.
        let one = |offset| build(&[(PUSH_STRING, &[Ok(offset)]), (PUSH, &[Ok(1)])]);
        assert_eq!(parse(&one(6)), ScriptError::End(6));
        assert_eq!(parse(&one(0)), ScriptError::String(0));
        assert_eq!(parse(&one(500)), ScriptError::String(0));
        // But a function's name may be missing.
        let data = build(&[(FUNCTION, &[Ok(500)]), (PUSH_STRING, &[Err("x")])]);
        let script = Script::parse(&data).unwrap();
        assert_eq!(script.string(500), b"");
        let new = script.with_strings(&BTreeMap::from([(0, b"y".to_vec())]));
        assert_eq!(texts(&Script::parse(new.as_bytes()).unwrap()), ["y"]);
        assert_eq!(parse(&build(&[(PUSH, &[])])), ScriptError::End(4));
    }

    #[test]
    fn new_strings_go_at_the_end() {
        let data = sample();
        let script = Script::parse(&data).unwrap();
        let new = |pairs: &[(usize, &str)]| {
            let strings = pairs.iter().map(|(n, t)| (*n, t.as_bytes().to_vec()));
            script.with_strings(&strings.collect())
        };
        assert_eq!(new(&[(1, "two"), (9, "x")]), script);
        let changed = new(&[(0, "same"), (1, "same")]);
        assert_eq!(changed.as_bytes().len(), data.len() + 5);
        assert_eq!(texts(&changed), ["same", "same"]);
        assert_eq!(Script::parse(changed.as_bytes()).unwrap(), changed);
    }

    #[test]
    fn a_script_without_its_first_string_can_be_read_again() {
        let data = build(&[
            (PUSH_STRING, &[Err("one")]),
            (FUNCTION, &[Err("f")]),
            (PUSH_STRING, &[Err("two")]),
        ]);
        let script = Script::parse(&data).unwrap();
        let changed = script.with_strings(&BTreeMap::from([(0, b"uno, dos".to_vec())]));
        assert_eq!(Script::parse(changed.as_bytes()).unwrap(), changed);
        assert_eq!(texts(&changed), ["uno, dos", "two"]);
        assert_eq!(
            changed.string(changed.instructions()[1].string().unwrap()),
            b"f"
        );
    }
}
