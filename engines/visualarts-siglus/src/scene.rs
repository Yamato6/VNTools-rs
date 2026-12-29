//! A compiled scene (`.ss`) of `Scene.pck`: a header with the places of
//! sixteen tables, the bytecode, and the strings, which the bytecode uses by
//! number. Each string is under a key that depends on its number, so a new
//! table of strings is all that a translation changes.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::ops::Range;

use thiserror::Error;

use crate::{u32_at, utf16_units};

/// The size of the header: its own size, and place and count of each table.
const HEADER_SIZE: usize = 0x84;
const CODE: usize = 0;
const STRING_INDEX: usize = 1;
const STRINGS: usize = 2;
const LABELS: usize = 3;
const NUMBERED_LABELS: usize = 4;
const COMMANDS: usize = 9;
const COMMAND_NAME_INDEX: usize = 10;
const COMMAND_NAMES: usize = 11;
const READ_FLAGS: usize = 15;

const STRING_KEY: usize = 28807;

/// How deep and how long a list of argument types may be.
const MAX_DEPTH: usize = 16;
const MAX_ARGUMENTS: usize = 1024;

/// UTF-16 units in all the strings, far more than any scene has; damaged
/// ones that share a long string stop here.
const MAX_STRINGS: usize = 1 << 26;

/// The type of a value.
pub const INTEGER: i32 = 10;
pub const STRING: i32 = 20;
const LIST: i32 = -1;

/// Operators of [`Operation::Operate2`] that compare.
pub const EQUAL: u8 = 0x10;
pub const NOT_EQUAL: u8 = 0x11;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum SceneError {
    #[error("not a scene")]
    NotScene,
    #[error("the scene is cut short")]
    CutShort,
    #[error("the tables of the scene are over one another")]
    Overlap,
    #[error("the strings of the scene are too long")]
    TooLarge,
    #[error("unknown instruction {operation:#04x} at {offset:#x}")]
    UnknownOperation { operation: u8, offset: usize },
    #[error("the instruction at {0:#x} is cut short")]
    CutInstruction(usize),
    #[error("bad list of arguments at {0:#x}")]
    BadArguments(usize),
}

/// The type of an argument.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Form {
    Value(i32),
    List(Vec<Form>),
}

/// What an instruction does. Types are [`INTEGER`], [`STRING`] or one of the
/// engine's objects; labels are numbers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Operation {
    /// The line of the source that follows.
    Line(i32),
    Push {
        form: i32,
        value: i32,
    },
    Pop(i32),
    Copy(i32),
    Property,
    CopyElement,
    DeclareProperty {
        form: i32,
        id: i32,
    },
    Element,
    Argument,
    Goto(i32),
    GotoTrue(i32),
    GotoFalse(i32),
    Gosub(i32, Vec<Form>),
    GosubString(i32, Vec<Form>),
    Return(Vec<Form>),
    End,
    Assign {
        left: i32,
        right: i32,
        list: i32,
    },
    Operate1 {
        form: i32,
        operator: u8,
    },
    Operate2 {
        left: i32,
        right: i32,
        operator: u8,
    },
    Command {
        list: i32,
        arguments: Vec<Form>,
        /// The numbers of the arguments given by name.
        named: Vec<i32>,
        result: i32,
        /// Its read flag, in commands that have one.
        read_flag: Option<i32>,
    },
    /// Shows the string on the stack, and marks it as read with this flag.
    Text(i32),
    /// The string on the stack is the name of the next text's speaker.
    Name,
    ChoicesStart,
    ChoicesEnd,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Instruction {
    /// Place in the bytecode.
    pub offset: usize,
    pub operation: Operation,
}

impl Instruction {
    /// The number of the string that it pushes.
    pub fn string(&self) -> Option<usize> {
        match self.operation {
            Operation::Push {
                form: STRING,
                value,
            } => usize::try_from(value).ok(),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scene {
    data: Vec<u8>,
    tables: [(usize, usize); 16],
    instructions: Vec<Instruction>,
    /// UTF-16, as games may have surrogates without their pair.
    strings: Vec<Vec<u16>>,
    /// Up to the end of the last string.
    pool: Range<usize>,
}

/// The bytes of a table with items of `size` bytes.
fn table(
    data: &[u8],
    (start, count): (usize, usize),
    size: usize,
) -> Result<Range<usize>, SceneError> {
    let end = count.checked_mul(size).and_then(|n| n.checked_add(start));
    end.filter(|&end| end <= data.len())
        .map(|end| start..end)
        .ok_or(SceneError::CutShort)
}

fn values(bytes: &[u8]) -> impl Iterator<Item = i32> {
    (bytes.chunks_exact(4)).map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn string_key(number: usize) -> u16 {
    // Only the low half is used.
    number.wrapping_mul(STRING_KEY) as u16
}

impl Scene {
    /// Reads a scene and every instruction of its bytecode.
    pub fn parse(data: &[u8]) -> Result<Self, SceneError> {
        if data.len() < HEADER_SIZE || u32_at(data, 0) != Some(HEADER_SIZE as u32) {
            return Err(SceneError::NotScene);
        }
        let field = |n: usize| u32_at(data, 4 + 4 * n).unwrap_or_default() as usize;
        let tables: [(usize, usize); 16] =
            std::array::from_fn(|i| (field(2 * i), field(2 * i + 1)));

        let index = table(data, tables[STRING_INDEX], 8)?;
        let code = table(data, tables[CODE], 1)?;
        let flags = table(data, tables[READ_FLAGS], 4)?;
        // Both tables of the strings are written over, so nothing that is
        // read may be there.
        let is_apart = |table: &Range<usize>, others: &[&Range<usize>]| {
            let over = |other: &&Range<usize>| table.start < other.end && other.start < table.end;
            table.is_empty() || !others.iter().any(over)
        };
        let header = 0..HEADER_SIZE;
        if !is_apart(&index, &[&header, &code, &flags]) {
            return Err(SceneError::Overlap);
        }
        let start = tables[STRINGS].0;
        let lengths = values(&data[index.clone()]).skip(1).step_by(2);
        if lengths.map(|n| n as u32 as usize).sum::<usize>() > MAX_STRINGS {
            return Err(SceneError::TooLarge);
        }
        let mut end = start;
        let mut strings = Vec::new();
        for (number, entry) in data[index.clone()].chunks_exact(8).enumerate() {
            let value = |at| u32_at(entry, at).unwrap_or_default() as usize;
            let first = value(0).checked_mul(2).and_then(|at| at.checked_add(start));
            let place = (first.ok_or(SceneError::CutShort)?, value(4));
            let place = table(data, place, 2)?;
            end = end.max(place.end);
            let key = string_key(number);
            strings.push(utf16_units(&data[place]).map(|unit| unit ^ key).collect());
        }

        let pool = start..end;
        if !is_apart(&pool, &[&header, &index, &code, &flags]) {
            return Err(SceneError::Overlap);
        }
        let flags: Vec<i32> = values(&data[flags]).collect();
        Ok(Self {
            instructions: disassemble(&data[code], &flags)?,
            data: data.to_vec(),
            tables,
            strings,
            pool,
        })
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.data
    }

    pub fn instructions(&self) -> &[Instruction] {
        &self.instructions
    }

    /// How many strings it has.
    pub fn string_count(&self) -> usize {
        self.strings.len()
    }

    pub fn string(&self, number: usize) -> Option<String> {
        let units = self.strings.get(number)?;
        Some(String::from_utf16_lossy(units))
    }

    /// How many texts and commands of the scene are marked as read.
    pub fn read_flag_count(&self) -> usize {
        self.tables[READ_FLAGS].1
    }

    /// The scene with other strings, by their number. The table takes the
    /// place of the old one if it fits or was the last thing in the scene,
    /// and goes to the end otherwise. Without changes it is the same scene.
    pub fn with_strings(&self, changed: &BTreeMap<usize, String>) -> Self {
        let mut strings = self.strings.clone();
        for (&number, text) in changed {
            if let Some(string) = strings.get_mut(number) {
                *string = text.encode_utf16().collect();
            }
        }
        if strings == self.strings {
            return self.clone();
        }
        // The places are 32 bits long, which no real text fills.
        let mut data = self.data.clone();
        let mut pool = Vec::new();
        for (number, string) in strings.iter().enumerate() {
            let entry = self.tables[STRING_INDEX].0 + 8 * number;
            let place = (pool.len() / 2) as u32;
            data[entry..entry + 4].copy_from_slice(&place.to_le_bytes());
            data[entry + 4..entry + 8].copy_from_slice(&(string.len() as u32).to_le_bytes());
            let key = string_key(number);
            pool.extend(string.iter().flat_map(|unit| (unit ^ key).to_le_bytes()));
        }
        let mut start = self.pool.start;
        if pool.len() <= self.pool.len() {
            pool.resize(self.pool.len(), 0);
            data[self.pool.clone()].copy_from_slice(&pool);
        } else {
            if self.pool.end == data.len() {
                data.truncate(start);
            } else {
                start = data.len();
            }
            data.extend(&pool);
        }
        let field = 4 + 8 * STRINGS;
        data[field..field + 4].copy_from_slice(&(start as u32).to_le_bytes());
        let mut tables = self.tables;
        tables[STRINGS].0 = start;
        Self {
            data,
            tables,
            instructions: self.instructions.clone(),
            strings,
            pool: start..start + pool.len(),
        }
    }

    /// What is at each place of the bytecode: its labels and commands. They
    /// are only for reading, so what does not make sense is left out.
    fn marks(&self) -> BTreeMap<usize, Vec<String>> {
        let bytes = |t: usize, size| {
            let place = table(&self.data, self.tables[t], size);
            place.map_or(&[][..], |place| &self.data[place])
        };
        let mut marks: BTreeMap<usize, Vec<String>> = BTreeMap::new();
        let mut mark = |offset: i32, name: String| {
            if let Ok(offset) = usize::try_from(offset) {
                marks.entry(offset).or_default().push(name);
            }
        };
        let names = bytes(COMMAND_NAME_INDEX, 8).chunks_exact(8);
        for (offset, name) in values(bytes(COMMANDS, 4)).zip(names) {
            let value = |at| u32_at(name, at).unwrap_or_default() as usize;
            let start = value(0).checked_mul(2);
            let start = start.and_then(|at| at.checked_add(self.tables[COMMAND_NAMES].0));
            let place = start.and_then(|start| table(&self.data, (start, value(4)), 2).ok());
            if let Some(place) = place {
                let name: Vec<u16> = utf16_units(&self.data[place]).collect();
                mark(
                    offset,
                    format!("command {}", String::from_utf16_lossy(&name)),
                );
            }
        }
        // Those the scene does not have are at 0.
        for (n, offset) in values(bytes(NUMBERED_LABELS, 4)).enumerate() {
            if offset != 0 {
                mark(offset, format!("#z{n}"));
            }
        }
        for (n, offset) in values(bytes(LABELS, 4)).enumerate() {
            mark(offset, format!("label {n}"));
        }
        marks
    }

    /// The bytecode as text: an instruction per line, after its place, with
    /// labels, commands and strings in it.
    pub fn listing(&self) -> String {
        let mut marks = self.marks();
        let mut out = String::new();
        let forms = |forms: &[Form]| {
            let forms: Vec<String> = forms.iter().map(form_name).collect();
            format!("({})", forms.join(", "))
        };
        for instruction in &self.instructions {
            for mark in marks.remove(&instruction.offset).unwrap_or_default() {
                let _ = writeln!(out, "{mark}:");
            }
            let text = match &instruction.operation {
                Operation::Line(n) => format!("line {n}"),
                Operation::Push { form, value } => {
                    let string = instruction.string();
                    match string.and_then(|n| Some((n, self.string(n)?))) {
                        Some((n, string)) => format!("push string {n} {string:?}"),
                        None => format!("push {} {value}", type_name(*form)),
                    }
                }
                Operation::Pop(form) => format!("pop {}", type_name(*form)),
                Operation::Copy(form) => format!("copy {}", type_name(*form)),
                Operation::Property => "property".to_owned(),
                Operation::CopyElement => "copy element".to_owned(),
                Operation::DeclareProperty { form, id } => {
                    format!("declare {} {id}", type_name(*form))
                }
                Operation::Element => "element".to_owned(),
                Operation::Argument => "argument".to_owned(),
                Operation::Goto(label) => format!("goto {label}"),
                Operation::GotoTrue(label) => format!("goto {label} if true"),
                Operation::GotoFalse(label) => format!("goto {label} if false"),
                Operation::Gosub(label, arguments) => {
                    format!("gosub {label} {}", forms(arguments))
                }
                Operation::GosubString(label, arguments) => {
                    format!("gosub string {label} {}", forms(arguments))
                }
                Operation::Return(arguments) => format!("return {}", forms(arguments)),
                Operation::End => "end".to_owned(),
                Operation::Assign { left, right, list } => {
                    format!("assign {} {} {list}", type_name(*left), type_name(*right))
                }
                Operation::Operate1 { form, operator } => {
                    format!("operate {operator:#04x} {}", type_name(*form))
                }
                Operation::Operate2 {
                    left,
                    right,
                    operator,
                } => format!(
                    "operate {operator:#04x} {} {}",
                    type_name(*left),
                    type_name(*right)
                ),
                Operation::Command {
                    list,
                    arguments,
                    named,
                    result,
                    read_flag,
                } => {
                    let mut text = format!(
                        "command {list} {} -> {}",
                        forms(arguments),
                        type_name(*result)
                    );
                    if !named.is_empty() {
                        let _ = write!(text, " named {named:?}");
                    }
                    if let Some(flag) = read_flag {
                        let _ = write!(text, " flag {flag}");
                    }
                    text
                }
                Operation::Text(flag) => format!("text flag {flag}"),
                Operation::Name => "name".to_owned(),
                Operation::ChoicesStart => "choices".to_owned(),
                Operation::ChoicesEnd => "end of choices".to_owned(),
            };
            let _ = writeln!(out, "{:06x}  {text}", instruction.offset);
        }
        out
    }
}

fn type_name(form: i32) -> String {
    match form {
        0 => "nothing".to_owned(),
        INTEGER => "integer".to_owned(),
        STRING => "string".to_owned(),
        other => format!("type{other}"),
    }
}

fn form_name(form: &Form) -> String {
    match form {
        Form::Value(form) => type_name(*form),
        Form::List(forms) => {
            let forms: Vec<String> = forms.iter().map(form_name).collect();
            format!("[{}]", forms.join(", "))
        }
    }
}

struct Reader<'a> {
    code: &'a [u8],
    at: usize,
    /// Where the instruction starts.
    start: usize,
}

impl Reader<'_> {
    fn byte(&mut self) -> Result<u8, SceneError> {
        let byte = self.code.get(self.at).copied();
        self.at += 1;
        byte.ok_or(SceneError::CutInstruction(self.start))
    }

    fn value(&mut self) -> Result<i32, SceneError> {
        let value = u32_at(self.code, self.at).ok_or(SceneError::CutInstruction(self.start))?;
        self.at += 4;
        Ok(i32::from_le_bytes(value.to_le_bytes()))
    }

    fn count(&mut self) -> Result<usize, SceneError> {
        let count = usize::try_from(self.value()?).ok();
        count
            .filter(|&count| count < MAX_ARGUMENTS)
            .ok_or(SceneError::BadArguments(self.start))
    }

    fn forms(&mut self, depth: usize) -> Result<Vec<Form>, SceneError> {
        if depth > MAX_DEPTH {
            return Err(SceneError::BadArguments(self.start));
        }
        let count = self.count()?;
        let mut forms = Vec::new();
        for _ in 0..count {
            forms.push(match self.value()? {
                LIST => Form::List(self.forms(depth + 1)?),
                form => Form::Value(form),
            });
        }
        Ok(forms)
    }
}

/// Reads the bytecode. Nothing in it says which commands have a read flag
/// after them, but flags are numbered in order and the scene keeps the line
/// of each one: a command has one if the next number is there and the line is
/// the current one. `03 00 00 00 00` is not flag 3 but an instruction that
/// drops the result of the command, as flag 3 would be followed by an
/// instruction 0, which does not exist.
fn disassemble(code: &[u8], flags: &[i32]) -> Result<Vec<Instruction>, SceneError> {
    let mut reader = Reader {
        code,
        at: 0,
        start: 0,
    };
    let mut instructions = Vec::new();
    let mut line = 0;
    let mut next_flag = 0i32;
    while reader.at < code.len() {
        let offset = reader.at;
        reader.start = offset;
        let operation = match reader.byte()? {
            0x01 => {
                line = reader.value()?;
                Operation::Line(line)
            }
            0x02 => Operation::Push {
                form: reader.value()?,
                value: reader.value()?,
            },
            0x03 => Operation::Pop(reader.value()?),
            0x04 => Operation::Copy(reader.value()?),
            0x05 => Operation::Property,
            0x06 => Operation::CopyElement,
            0x07 => Operation::DeclareProperty {
                form: reader.value()?,
                id: reader.value()?,
            },
            0x08 => Operation::Element,
            0x09 => Operation::Argument,
            0x10 => Operation::Goto(reader.value()?),
            0x11 => Operation::GotoTrue(reader.value()?),
            0x12 => Operation::GotoFalse(reader.value()?),
            0x13 => Operation::Gosub(reader.value()?, reader.forms(0)?),
            0x14 => Operation::GosubString(reader.value()?, reader.forms(0)?),
            0x15 => Operation::Return(reader.forms(0)?),
            0x16 => Operation::End,
            0x20 => Operation::Assign {
                left: reader.value()?,
                right: reader.value()?,
                list: reader.value()?,
            },
            0x21 => Operation::Operate1 {
                form: reader.value()?,
                operator: reader.byte()?,
            },
            0x22 => Operation::Operate2 {
                left: reader.value()?,
                right: reader.value()?,
                operator: reader.byte()?,
            },
            0x30 => {
                let list = reader.value()?;
                let arguments = reader.forms(0)?;
                let named = (0..reader.count()?)
                    .map(|_| reader.value())
                    .collect::<Result<_, _>>()?;
                let result = reader.value()?;
                let rest = &code[reader.at..];
                let expected = usize::try_from(next_flag).ok().and_then(|n| flags.get(n));
                let has_flag = expected == Some(&line)
                    && rest.starts_with(&next_flag.to_le_bytes())
                    && !rest.starts_with(&[3, 0, 0, 0, 0]);
                let read_flag = if has_flag {
                    Some(reader.value()?)
                } else {
                    None
                };
                if has_flag {
                    next_flag += 1;
                }
                Operation::Command {
                    list,
                    arguments,
                    named,
                    result,
                    read_flag,
                }
            }
            0x31 => {
                let flag = reader.value()?;
                next_flag = flag.wrapping_add(1);
                Operation::Text(flag)
            }
            0x32 => Operation::Name,
            0x33 => Operation::ChoicesStart,
            0x34 => Operation::ChoicesEnd,
            operation => return Err(SceneError::UnknownOperation { operation, offset }),
        };
        instructions.push(Instruction { offset, operation });
    }
    Ok(instructions)
}

/// A scene with this bytecode, strings and flags, and `tail` after the
/// strings.
#[cfg(test)]
pub(crate) fn build(code: &[&[i32]], strings: &[&str], flags: &[i32], tail: &[u8]) -> Vec<u8> {
    // The first value of an instruction is its byte.
    let code: Vec<u8> = (code.iter())
        .flat_map(|values| {
            let rest = values[1..].iter().flat_map(|v| v.to_le_bytes());
            [values[0] as u8].into_iter().chain(rest)
        })
        .collect();
    let (mut index, mut pool) = (Vec::new(), Vec::new());
    for (n, string) in strings.iter().enumerate() {
        let units: Vec<u16> = string.encode_utf16().map(|u| u ^ string_key(n)).collect();
        for value in [pool.len() / 2, units.len()] {
            index.extend((value as u32).to_le_bytes());
        }
        pool.extend(units.iter().flat_map(|u| u.to_le_bytes()));
    }
    let flag_bytes: Vec<u8> = flags.iter().flat_map(|f| f.to_le_bytes()).collect();
    let mut tables = [(HEADER_SIZE, 0); 16];
    let mut at = HEADER_SIZE;
    for (table, count, bytes) in [
        (CODE, code.len(), &code),
        (STRING_INDEX, strings.len(), &index),
        (READ_FLAGS, flags.len(), &flag_bytes),
        (STRINGS, strings.len(), &pool),
    ] {
        tables[table] = (at, count);
        at += bytes.len();
    }
    let mut out = (HEADER_SIZE as u32).to_le_bytes().to_vec();
    for (start, count) in tables {
        out.extend((start as u32).to_le_bytes());
        out.extend((count as u32).to_le_bytes());
    }
    [&out[..], &code, &index, &flag_bytes, &pool, tail].concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMMAND: &[i32] = &[0x30, 0, 0, 0, 0];

    fn read_flags(scene: &Scene) -> Vec<i32> {
        let flag = |i: &Instruction| match i.operation {
            Operation::Text(flag) => Some(flag),
            Operation::Command { read_flag, .. } => read_flag,
            _ => None,
        };
        scene.instructions().iter().filter_map(flag).collect()
    }

    #[test]
    fn read_flags_are_told_from_dropped_results() {
        let code: &[&[i32]] = &[
            &[1, 7],
            &[0x31, 0],
            &[0x30, 0, 0, 0, 0, 1],
            COMMAND,
            &[0x31, 2],
            COMMAND,
            &[3, 0],
            &[0x30, 0, 0, 0, 0, 3],
            &[1, 8],
            COMMAND,
            &[4, 0],
        ];
        let scene = Scene::parse(&build(code, &[], &[7; 5], b"")).unwrap();
        assert_eq!(read_flags(&scene), [0, 1, 2, 3]);
        assert_eq!(scene.read_flag_count(), 5);
        assert_eq!(scene.instructions()[6].operation, Operation::Pop(0));
        assert_eq!(scene.instructions().len(), code.len());
    }

    #[test]
    fn lists_of_arguments() {
        let command: &[i32] = &[0x30, 1, 2, 10, -1, 1, 20, 1, 5, 10];
        let scene = Scene::parse(&build(&[command], &["a"], &[], b"")).unwrap();
        let list = "000000  command 1 (integer, [string]) -> integer named [5]\n";
        assert_eq!(scene.listing(), list);
        let bad = |code: &[i32]| Scene::parse(&build(&[code], &[], &[], b"")).unwrap_err();
        assert_eq!(bad(&[0x15, -5]), SceneError::BadArguments(0));
        assert_eq!(bad(&[0x15, 2000]), SceneError::BadArguments(0));
        assert_eq!(bad(&[0x15, 1]), SceneError::CutInstruction(0));
        let deep: Vec<i32> = [0x15].into_iter().chain([1, -1].repeat(100)).collect();
        assert_eq!(bad(&deep), SceneError::BadArguments(0));
        assert_eq!(
            bad(&[0]),
            SceneError::UnknownOperation {
                operation: 0,
                offset: 0
            }
        );
    }

    #[test]
    fn strings_change_and_keep_the_rest() {
        let code: &[&[i32]] = &[&[2, 20, 1]];
        for tail in [&b""[..], b"tail"] {
            let file = build(code, &["one", "星", ""], &[], tail);
            let scene = Scene::parse(&file).unwrap();
            assert_eq!(scene.as_bytes(), file);
            assert_eq!(scene.listing(), "000000  push string 1 \"星\"\n");
            assert_eq!(scene.with_strings(&BTreeMap::new()), scene);
            let same = BTreeMap::from([(1, "星".to_owned()), (9, "x".to_owned())]);
            assert_eq!(scene.with_strings(&same), scene);

            for text in ["", "ñ", "a longer text 𝄞"] {
                let edited = scene.with_strings(&BTreeMap::from([(0, text.to_owned())]));
                let read = Scene::parse(edited.as_bytes()).unwrap();
                assert_eq!(read.strings, edited.strings);
                assert_eq!(read.instructions(), scene.instructions());
                let strings: Vec<_> = (0..3).filter_map(|n| read.string(n)).collect();
                assert_eq!(strings, [text, "星", ""]);
                // In its place, or at the end.
                let long = text.len() > 5;
                let kept = &file[scene.pool.end..];
                assert_eq!(read.as_bytes().ends_with(kept), !long || tail.is_empty());
                assert_eq!(read.as_bytes().len() == file.len(), !long);
                // Going on from an edited scene.
                let again = edited.with_strings(&BTreeMap::from([(0, "one".to_owned())]));
                let again = Scene::parse(again.as_bytes()).unwrap();
                assert_eq!(again.strings, scene.strings);
            }
        }
    }

    #[test]
    fn damaged_scenes_are_errors() {
        let file = build(&[&[0x16]], &["one", "two"], &[1], b"");
        assert_eq!(Scene::parse(&file[..100]), Err(SceneError::NotScene));
        assert_eq!(Scene::parse(&[0; 200]), Err(SceneError::NotScene));
        let cut = &file[..file.len() - 1];
        assert_eq!(Scene::parse(cut), Err(SceneError::CutShort));
        let with = |table: usize, value: u32| {
            let mut file = file.clone();
            file[4 + 8 * table..][..4].copy_from_slice(&value.to_le_bytes());
            Scene::parse(&file).unwrap_err()
        };
        assert_eq!(with(CODE, u32::MAX), SceneError::CutShort);
        assert_eq!(with(STRINGS, u32::MAX), SceneError::CutShort);
        assert_eq!(with(STRINGS, 0x80), SceneError::Overlap);
        // The numbers of the strings over the header and over the bytecode.
        assert_eq!(with(STRING_INDEX, 0x40), SceneError::Overlap);
        assert_eq!(with(STRING_INDEX, 0x84), SceneError::Overlap);
        // Every string is all of them.
        let mut file = build(&[], &["a long string"; 9000], &[], b"");
        for entry in file[HEADER_SIZE..][..9000 * 8].chunks_exact_mut(8) {
            entry[..4].fill(0);
            entry[4..].copy_from_slice(&(9000u32 * 13).to_le_bytes());
        }
        assert_eq!(Scene::parse(&file), Err(SceneError::TooLarge));
    }
}
