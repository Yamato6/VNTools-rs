//! `.bin` scripts of `Script.pac`: code for a register machine, its string
//! table and its symbols.
//!
//! The code names strings by their place in the table, never by offset, so a
//! string may change length and nothing else has to move.

use std::collections::BTreeMap;
use std::fmt::Write;

use crate::reader::{FormatError, Reader, decode_text};

/// Loads a constant.
pub const OP_PUSH: u32 = 0;
/// Passes the loaded value to the next call; argument 1 makes it a string.
pub const OP_ARG: u32 = 5;
/// Calls an engine function: argument count << 16 | function.
pub const OP_CALL: u32 = 7;

const ARG_STRING: Instruction = Instruction { op: OP_ARG, arg: 1 };
/// The branch number that closes an `if` or `switch`.
const LAST_BRANCH: u32 = 0xFFFF;

/// How the file is laid out, and with it what its functions mean.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// One code block and symbols to the end of the file (マジこい！, 2009).
    Single,
    /// An initialisation block before the code (マジこい！S, 2012).
    Double,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Instruction {
    pub op: u32,
    pub arg: u32,
}

/// What a string shown to the player is. In order of preference, for a
/// string used in several ways.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum TextKind {
    /// A speaker's name.
    Name,
    Choice,
    Message,
    /// The title given to the current scene.
    Title,
    /// Notices of the interface.
    System,
}

impl TextKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Choice => "choice",
            Self::Message => "message",
            Self::Title => "title",
            Self::System => "system",
        }
    }
}

/// A string passed to a call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StringUse {
    /// Index in its code block of the instruction that loads the string.
    pub instruction: usize,
    /// Index in [`Script::strings`].
    pub string: usize,
    /// The function that takes it and the argument it is, from 0; `None`
    /// when no call does.
    pub call: Option<(u16, usize)>,
}

/// A numbered entry point of a script.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scene {
    pub id: i32,
    /// The variables that receive its arguments, −1 where there is none.
    pub parameters: [i32; 8],
    /// The arguments' default values.
    pub defaults: [i32; 8],
}

/// What follows the strings in [`Layout::Single`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Symbols {
    /// Names of the script's own variables, in Shift-JIS.
    pub variables: Vec<Vec<u8>>,
    /// In the order of the code.
    pub scenes: Vec<Scene>,
}

impl Symbols {
    /// `data` must hold the symbols and nothing else.
    pub fn parse(data: &[u8]) -> Result<Self, FormatError> {
        let mut reader = Reader::new(data, 0);
        let variables = read_strings(&mut reader)?;
        let count = reader.u32()?;
        let mut scenes = Vec::new();
        for _ in 0..count {
            scenes.push(Scene {
                id: reader.i32()?,
                parameters: reader.ints()?,
                defaults: reader.ints()?,
            });
        }
        if !reader.rest().is_empty() {
            return Err(FormatError::Invalid("data after the scenes".to_owned()));
        }
        Ok(Self { variables, scenes })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Script {
    pub layout: Layout,
    /// The initialisation block, empty in [`Layout::Single`].
    pub init: Vec<Instruction>,
    pub code: Vec<Instruction>,
    /// Shift-JIS, without the NUL. A string with a NUL inside would be read
    /// back as two.
    pub strings: Vec<Vec<u8>>,
    /// What follows the strings, as stored: see [`Script::symbols`].
    pub rest: Vec<u8>,
}

impl Script {
    /// A file is [`Layout::Single`] when it reads as such to its last byte.
    pub fn parse(data: &[u8]) -> Result<Self, FormatError> {
        if let Ok(script) = Self::parse_as(data, Layout::Single) {
            return Ok(script);
        }
        Self::parse_as(data, Layout::Double)
    }

    fn parse_as(data: &[u8], layout: Layout) -> Result<Self, FormatError> {
        let mut reader = Reader::new(data, 0);
        let init = match layout {
            Layout::Single => Vec::new(),
            Layout::Double => read_code(&mut reader)?,
        };
        let code = read_code(&mut reader)?;
        let strings = read_strings(&mut reader)?;
        let rest = reader.rest().to_vec();
        if layout == Layout::Single {
            Symbols::parse(&rest)?;
        }
        Ok(Self {
            layout,
            init,
            code,
            strings,
            rest,
        })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        if self.layout == Layout::Double {
            write_code(&mut out, &self.init);
        }
        write_code(&mut out, &self.code);
        out.extend((self.strings.len() as u32).to_le_bytes());
        for string in &self.strings {
            out.extend(string);
            out.push(0);
        }
        out.extend(&self.rest);
        out
    }

    /// The variables and scenes; only known for [`Layout::Single`].
    pub fn symbols(&self) -> Option<Symbols> {
        match self.layout {
            Layout::Single => Symbols::parse(&self.rest).ok(),
            Layout::Double => None,
        }
    }

    /// The strings that a block, [`Script::init`] or [`Script::code`],
    /// passes to calls.
    pub fn string_uses(&self, block: &[Instruction]) -> Vec<StringUse> {
        let mut uses: Vec<StringUse> = Vec::new();
        // The arguments no call has taken yet, with the place in `uses` of
        // the strings. A stack, since an argument may be another call.
        let mut arguments: Vec<Option<usize>> = Vec::new();
        for (i, instruction) in block.iter().enumerate() {
            match instruction.op {
                OP_ARG => {
                    let load = i.checked_sub(1);
                    let string = load.and_then(|load| Some((load, self.string_at(block, load)?)));
                    arguments.push(string.map(|(instruction, string)| {
                        uses.push(StringUse {
                            instruction,
                            string,
                            call: None,
                        });
                        uses.len() - 1
                    }));
                }
                OP_CALL => {
                    let (function, count) = split_call(instruction.arg);
                    let taken = arguments.split_off(arguments.len().saturating_sub(count));
                    let first = count - taken.len();
                    for (i, argument) in taken.into_iter().enumerate() {
                        if let Some(at) = argument {
                            uses[at].call = Some((function, first + i));
                        }
                    }
                }
                _ => {}
            }
        }
        uses
    }

    /// The string that the instruction at `i` loads to pass it to a call.
    fn string_at(&self, block: &[Instruction], i: usize) -> Option<usize> {
        let load = block.get(i)?;
        let string = load.arg as usize;
        (load.op == OP_PUSH && block.get(i + 1) == Some(&ARG_STRING) && string < self.strings.len())
            .then_some(string)
    }

    /// What a use makes of its string, if its function shows it.
    pub fn kind_of(&self, string_use: &StringUse) -> Option<TextKind> {
        let (function, position) = string_use.call?;
        text_kind(self.layout, function, position)
    }

    /// The strings shown to the player, by index, from the functions that
    /// take them. Empty ones are left out.
    pub fn texts(&self) -> BTreeMap<usize, TextKind> {
        let mut texts = BTreeMap::new();
        for block in [&self.init, &self.code] {
            for u in self.string_uses(block) {
                if let Some(kind) = self
                    .kind_of(&u)
                    .filter(|_| !self.strings[u.string].is_empty())
                {
                    let known = texts.entry(u.string).or_insert(kind);
                    *known = kind.min(*known);
                }
            }
        }
        texts
    }

    /// The code as text, one instruction per line, with its strings and
    /// what is known of each instruction after a `;`.
    pub fn listing(&self) -> String {
        let texts = self.texts();
        let mut out = format!("; strings: {}, ", self.strings.len());
        match self.layout {
            Layout::Single => {
                let _ = writeln!(out, "code: {} instructions", self.code.len());
                self.list_symbols(&mut out);
                out += "\n[code]\n";
                self.list_block(&mut out, &self.code, &texts, false);
            }
            Layout::Double => {
                let _ = writeln!(
                    out,
                    "code 1: {} instructions, code 2: {} instructions",
                    self.init.len(),
                    self.code.len()
                );
                out += "\n[code 1]\n";
                self.list_block(&mut out, &self.init, &texts, false);
                out += "\n[code 2]\n";
                self.list_block(&mut out, &self.code, &texts, true);
            }
        }
        out
    }

    fn list_symbols(&self, out: &mut String) {
        let Some(symbols) = self.symbols() else {
            return;
        };
        if !symbols.variables.is_empty() {
            *out += "\n[variables]\n";
            for (i, name) in symbols.variables.iter().enumerate() {
                let _ = writeln!(out, "  {i}  {}", escape(name));
            }
        }
        *out += "\n[scenes]\n";
        for scene in &symbols.scenes {
            let _ = write!(out, "  {}", scene.id);
            for (&variable, default) in scene.parameters.iter().zip(scene.defaults) {
                if variable != -1 {
                    let name = variable_name(&symbols, variable as u32);
                    let name = name.unwrap_or_else(|| variable.to_string());
                    let _ = write!(out, "  {name} = {default}");
                }
            }
            out.push('\n');
        }
    }

    fn list_block(
        &self,
        out: &mut String,
        block: &[Instruction],
        texts: &BTreeMap<usize, TextKind>,
        jumps: bool,
    ) {
        let symbols = self.symbols();
        let target = |instruction: &Instruction| {
            (jumps && is_jump(instruction.op))
                .then_some(instruction.arg as usize)
                .filter(|&target| target < block.len())
        };
        let mut is_target = vec![false; block.len()];
        for target in block.iter().filter_map(target) {
            is_target[target] = true;
        }
        for (i, instruction) in block.iter().enumerate() {
            let Instruction { op, arg } = *instruction;
            if is_target[i] {
                let _ = writeln!(out, "L_{i:06}:");
            }
            let _ = write!(out, "  {i:06}  ");
            let mut comment = None;
            let _ = match op {
                OP_PUSH => match self.string_at(block, i) {
                    Some(string) => {
                        comment = texts.get(&string).map(|kind| kind.name().to_owned());
                        let text = escape(&self.strings[string]).replace('"', "\\\"");
                        write!(out, "push str[{string}] \"{text}\"")
                    }
                    None => write!(out, "push {}", arg as i32),
                },
                OP_ARG if arg == 1 => write!(out, "arg str"),
                OP_ARG => write!(out, "arg {arg}"),
                OP_CALL => {
                    let (function, count) = split_call(arg);
                    comment = function_name(self.layout, function).map(str::to_owned);
                    write!(out, "call 0x{function:X}/{count}")
                }
                _ => match target(instruction) {
                    Some(target) => write!(out, "op{op} L_{target:06}"),
                    None => {
                        comment = symbols.as_ref().and_then(|s| explain(s, instruction));
                        write!(out, "op{op} 0x{arg:X}")
                    }
                },
            };
            if let Some(comment) = comment {
                let _ = write!(out, "  ; {comment}");
            }
            out.push('\n');
        }
    }
}

fn read_code(reader: &mut Reader) -> Result<Vec<Instruction>, FormatError> {
    let count = reader.u32()? as usize;
    let len = count
        .checked_mul(8)
        .ok_or(FormatError::Truncated(reader.position))?;
    let bytes = reader.bytes(len)?;
    let value = |b: &[u8]| u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    Ok(bytes
        .chunks_exact(8)
        .map(|b| Instruction {
            op: value(b),
            arg: value(&b[4..]),
        })
        .collect())
}

fn write_code(out: &mut Vec<u8>, block: &[Instruction]) {
    out.extend((block.len() as u32).to_le_bytes());
    for instruction in block {
        out.extend(instruction.op.to_le_bytes());
        out.extend(instruction.arg.to_le_bytes());
    }
}

fn read_strings(reader: &mut Reader) -> Result<Vec<Vec<u8>>, FormatError> {
    let count = reader.u32()?;
    let mut strings = Vec::new();
    for _ in 0..count {
        strings.push(reader.c_string()?.to_vec());
    }
    Ok(strings)
}

/// Function and argument count.
fn split_call(arg: u32) -> (u16, usize) {
    (arg as u16, (arg >> 16) as usize)
}

/// The jumps of [`Layout::Double`], whose argument is an instruction.
fn is_jump(op: u32) -> bool {
    (63..=65).contains(&op)
}

fn text_kind(layout: Layout, function: u16, position: usize) -> Option<TextKind> {
    Some(match (layout, function, position) {
        (Layout::Single, 0x159, 2) => TextKind::Name,
        (Layout::Single, 0x159, 3) | (Layout::Single, 0x15A, 0) => TextKind::Message,
        (Layout::Single, 0xA8, 1) => TextKind::Choice,
        (Layout::Single, 0x21, 0) => TextKind::Title,
        (Layout::Double, 0x1A9, 0) => TextKind::Name,
        (Layout::Double, 0x1AA | 0x1AB | 0x5E, 0) | (Layout::Double, 0x5D, 3) => TextKind::Message,
        (Layout::Double, 0x56, 1) => TextKind::Choice,
        (Layout::Double, 0x6A | 0x62 | 0x0F | 0x11, 0) | (Layout::Double, 0x1D, 1) => {
            TextKind::System
        }
        _ => return None,
    })
}

fn function_name(layout: Layout, function: u16) -> Option<&'static str> {
    Some(match (layout, function) {
        (Layout::Single, 0x0E) => "movie",
        (Layout::Single, 0x21) => "title",
        (Layout::Single, 0x44) => "picture",
        (Layout::Single, 0x45) => "sprite",
        (Layout::Single, 0xA8) => "choice",
        (Layout::Single, 0x159) => "message",
        (Layout::Single, 0x15A) => "message_add",
        (Layout::Single, 0x16A) => "script",
        (Layout::Single, 0x174 | 0x175) => "sound",
        (Layout::Double, 0x1A9) => "name",
        (Layout::Double, 0x1AA) => "message",
        (Layout::Double, 0x1AB) => "message_log",
        (Layout::Double, 0x5D) => "message_window",
        (Layout::Double, 0x5E) => "message_add",
        (Layout::Double, 0x56) => "choice",
        (Layout::Double, 0x18B) => "sound",
        _ => return None,
    })
}

/// What an instruction of [`Layout::Single`] does, where it helps to follow
/// the code.
fn explain(symbols: &Symbols, instruction: &Instruction) -> Option<String> {
    let Instruction { op, arg } = *instruction;
    let branch = || match (arg >> 16, arg & 0xFFFF) {
        (block, LAST_BRANCH) => format!("{block}:end"),
        (block, branch) => format!("{block}:{branch}"),
    };
    Some(match op {
        1 => format!("go to {}", branch()),
        2 => format!("if not, go to {}", branch()),
        3 => format!("label {}", branch()),
        14 => format!("set {}", variable_name(symbols, arg)?),
        27 => format!("scene {}", arg as i32),
        28 => "end of scene".to_owned(),
        44 => format!("line {arg}"),
        _ => return None,
    })
}

fn variable_name(symbols: &Symbols, index: u32) -> Option<String> {
    symbols.variables.get(index as usize).map(|n| escape(n))
}

/// Decoded, on one line.
fn escape(text: &[u8]) -> String {
    decode_text(text)
        .replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(instructions: &[(u32, u32)]) -> Vec<u8> {
        let block: Vec<Instruction> = instructions
            .iter()
            .map(|&(op, arg)| Instruction { op, arg })
            .collect();
        let mut out = Vec::new();
        write_code(&mut out, &block);
        out
    }

    fn strings(strings: &[&[u8]]) -> Vec<u8> {
        let mut out = (strings.len() as u32).to_le_bytes().to_vec();
        for s in strings {
            out.extend(*s);
            out.push(0);
        }
        out
    }

    /// One scene, whose first argument goes to the only variable.
    fn symbols() -> Vec<u8> {
        let mut out = strings(&[b"nDay"]);
        let mut scene = [-1i32; 18];
        scene[0] = 1;
        scene[1] = 30;
        scene[2] = 0;
        scene[10..].copy_from_slice(&[100, 0, 0, 0, 0, 0, 0, 0]);
        out.extend(scene.iter().flat_map(|n| n.to_le_bytes()));
        out
    }

    fn single() -> Vec<u8> {
        [
            code(&[
                (27, 30),
                (0, u32::MAX),
                (5, 0),
                (0, 0),
                (5, 1),
                (0, 1),
                (5, 1),
                (7, 0x4_0159),
                (14, 0),
                (2, 0x3_0001),
                (3, 0x3_FFFF),
                (28, 0),
            ]),
            strings(&[b"\x82\xa0", b"\"\x82\xa2\"\n"]),
            symbols(),
        ]
        .concat()
    }

    #[test]
    fn a_single_block_script_is_read_listed_and_rebuilt() {
        let data = single();
        let mut script = Script::parse(&data).unwrap();
        assert_eq!(script.layout, Layout::Single);
        assert_eq!(script.to_bytes(), data);
        assert_eq!(script.symbols().unwrap().scenes[0].defaults[0], 100);
        assert_eq!(
            script.texts(),
            BTreeMap::from([(0, TextKind::Name), (1, TextKind::Message)])
        );
        assert_eq!(
            script.listing(),
            "\
; strings: 2, code: 12 instructions

[variables]
  0  nDay

[scenes]
  30  nDay = 100

[code]
  000000  op27 0x1E  ; scene 30
  000001  push -1
  000002  arg 0
  000003  push str[0] \"あ\"  ; name
  000004  arg str
  000005  push str[1] \"\\\"い\\\"\\n\"  ; message
  000006  arg str
  000007  call 0x159/4  ; message
  000008  op14 0x0  ; set nDay
  000009  op2 0x30001  ; if not, go to 3:1
  000010  op3 0x3FFFF  ; label 3:end
  000011  op28 0x0  ; end of scene
"
        );

        script.strings[1] = b"a longer text".to_vec();
        let changed = Script::parse(&script.to_bytes()).unwrap();
        assert_eq!(changed, script);
    }

    #[test]
    fn a_double_block_script_is_read_listed_and_rebuilt() {
        let data = [
            code(&[(0, 1)]),
            code(&[(0, 0), (5, 1), (7, 0x1_01AA), (63, 1), (64, 9)]),
            strings(&[b"text"]),
            b"tables".to_vec(),
        ]
        .concat();
        let script = Script::parse(&data).unwrap();
        assert_eq!(script.layout, Layout::Double);
        assert_eq!(script.to_bytes(), data);
        assert_eq!(script.symbols(), None);
        assert_eq!(
            script.listing(),
            "\
; strings: 1, code 1: 1 instructions, code 2: 5 instructions

[code 1]
  000000  push 1

[code 2]
  000000  push str[0] \"text\"  ; message
L_000001:
  000001  arg str
  000002  call 0x1AA/1  ; message
  000003  op63 L_000001
  000004  op64 0x9
"
        );
    }

    #[test]
    fn a_script_without_strings_is_not_taken_for_two_blocks() {
        let data = [code(&[(27, 30), (28, 0)]), strings(&[]), symbols()].concat();
        assert!(Script::parse_as(&data, Layout::Double).is_ok());
        assert_eq!(Script::parse(&data).unwrap().layout, Layout::Single);
    }

    #[test]
    fn strings_find_their_call_and_argument() {
        let data = [
            code(&[
                (0, 0),
                (5, 1),
                (0, 7),
                (5, 0),
                (7, 0x3_00A8), // the first argument was given some other way
                (0, 0),
                (5, 1),
                (0, 0),
                (5, 1),
                (7, 0x1_0001), // the inner call takes the second
                (5, 0),
                (7, 0x2_0002), // the outer one, the first and its result
                (0, 9),
                (5, 1), // no such string
                (0, 0),
                (5, 1), // no call
            ]),
            strings(&[b"a"]),
            symbols(),
        ]
        .concat();
        let script = Script::parse(&data).unwrap();
        let uses: Vec<_> = script
            .string_uses(&script.code)
            .iter()
            .map(|u| (u.instruction, u.call))
            .collect();
        assert_eq!(
            uses,
            [
                (0, Some((0xA8, 1))),
                (5, Some((2, 0))),
                (7, Some((1, 0))),
                (14, None)
            ]
        );
    }

    #[test]
    fn other_files_are_refused() {
        assert!(Script::parse(&[]).is_err());
        assert!(Script::parse(&[255; 64]).is_err());
        let data = single();
        for len in 0..data.len() {
            if let Ok(script) = Script::parse(&data[..len]) {
                assert_eq!(script.to_bytes(), data[..len]);
            }
        }
    }
}
