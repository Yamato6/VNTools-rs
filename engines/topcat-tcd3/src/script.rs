//! `.TCT` bytecode: records, arguments, expressions and text.
//!
//! The bytecode is the output of the engine's own compiler
//! (`Script_Compile`, `0x405540`), which turns a text script into records
//! (statement parser `0x405270`, argument compiler `0x404160`, expression
//! compiler `0x4039a0`, text compiler `0x404c90`). The interpreter reads a
//! record header at `0x40bd10`.
//!
//! ```text
//! record  u16 opcode, u16 sub, u16 size (header included), u16 source line,
//!         body (size - 8 bytes)
//! end     opcode 999, size 8, closes every script
//! ```
//!
//! Opcode 0 is a line of text (see [`Chunk`]); every other body is a list
//! of [`Arg`]s.

use std::fmt::{self, Write as _};

use thiserror::Error;

use crate::pack::decode_sjis;

/// Size of a record header.
pub const HEADER_SIZE: usize = 8;
/// Opcode of the record that closes a script.
pub const END_OPCODE: u16 = 999;

/// Errors produced while parsing bytecode.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ScriptError {
    #[error("record at {offset:#x} has size {size}, outside the script")]
    BadRecord { offset: usize, size: usize },
    #[error("argument data at {0:#x} runs past its record")]
    Truncated(usize),
    #[error("unknown expression token {token:#04x} at {offset:#x}")]
    BadToken { token: u8, offset: usize },
    #[error("text chunk at {0:#x} has a bad length")]
    BadChunk(usize),
    #[error("script does not end with opcode 999")]
    NoEnd,
}

/// Expression operators (codes from the character table at `0x458620`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Operator {
    Add,
    Sub,
    Mul,
    Div,
    Lt,
    Gt,
    Eq,
    Not,
    And,
    Or,
    Comma,
    Le,
    Ge,
    Ne,
    Plus,
    Neg,
}

impl Operator {
    fn from_code(code: u8) -> Option<Self> {
        Some(match code {
            0x05 => Self::Add,
            0x06 => Self::Sub,
            0x07 => Self::Mul,
            0x08 => Self::Div,
            0x09 => Self::Lt,
            0x0A => Self::Gt,
            0x0B => Self::Eq,
            0x0C => Self::Not,
            0x0D => Self::And,
            0x0E => Self::Or,
            0x0F => Self::Comma,
            0x12 => Self::Le,
            0x13 => Self::Ge,
            0x14 => Self::Ne,
            0x15 => Self::Plus,
            0x16 => Self::Neg,
            _ => return None,
        })
    }

    /// Source spelling.
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Add | Self::Plus => "+",
            Self::Sub | Self::Neg => "-",
            Self::Mul => "*",
            Self::Div => "/",
            Self::Lt => "<",
            Self::Gt => ">",
            Self::Eq => "==",
            Self::Not => "!",
            Self::And => "&",
            Self::Or => "|",
            Self::Comma => ",",
            Self::Le => "<=",
            Self::Ge => ">=",
            Self::Ne => "!=",
        }
    }

    /// Operators that take one operand.
    pub fn is_unary(self) -> bool {
        matches!(self, Self::Not | Self::Plus | Self::Neg)
    }
}

/// One token of an expression, in reverse Polish order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Token {
    /// `0x01`: a number.
    Int(i32),
    /// `0x10`: a variable. Below `0x8000`, the n-th variable defined with
    /// `FW_INIT`; `0x8000 | n` is `SYSnn`.
    Var(u32),
    /// `0x11`: a scene, written `L(S12A)` (`letter << 8 | number - 1`) or
    /// `L(Z61)` (`0xFF00 | number - 1`).
    Scene(u32),
    Op(Operator),
}

/// One argument of a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Arg {
    /// `0x00 bytes 0x00`: a string (Shift-JIS).
    Str(Vec<u8>),
    /// `0x63` (`c`): an omitted optional argument.
    Omitted,
    /// Tokens up to `0x02`; may be empty.
    Expr(Vec<Token>),
}

/// One piece of a text line (opcode 0), each `u8 code, u16 length` and data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Chunk {
    /// `0x66`: Shift-JIS text (the length counts only the text bytes).
    Text(Vec<u8>),
    /// `0x64`: end of a source line inside the message.
    LineBreak,
    /// `0x00`: end of the record.
    End,
    /// An inline command (`@NAME args` in the source, or `[a,b]` for
    /// [`InlineCommand::R`] and `[a]` for [`InlineCommand::S`]); the length
    /// covers the code, the length and the arguments.
    Inline { code: u8, args: Vec<Arg> },
}

/// Names of the inline text commands: codes 1-17 (table at `0x457f60`)
/// and `0x32`-`0x34` (table at `0x4585c0`).
pub fn inline_name(code: u8) -> Option<&'static str> {
    const LOW: [&str; 17] = [
        "CR", "LF", "END", "FS", "FSE", "FC", "FCE", "FBC", "FBCE", "W", "SE", "ACR", "NC", "NWE",
        "R", "S", "TALK",
    ];
    match code {
        1..=17 => Some(LOW[code as usize - 1]),
        0x32 => Some("F"),
        0x33 => Some("B"),
        0x34 => Some("Q"),
        _ => None,
    }
}

/// Inline text command codes with a meaning worth naming in code.
#[non_exhaustive]
pub struct InlineCommand;

impl InlineCommand {
    /// `[reading,text]`: ruby.
    pub const R: u8 = 0x0F;
    /// `[text]`.
    pub const S: u8 = 0x10;
}

/// The body of a record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Body {
    Text(Vec<Chunk>),
    Args(Vec<Arg>),
    End,
}

/// One record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    /// Byte offset in the unpacked script.
    pub offset: usize,
    pub opcode: u16,
    pub sub: u16,
    /// Line in the original source.
    pub line: u16,
    pub body: Body,
}

impl Record {
    /// The source keyword (table at `0x454300`, opcodes at `0x4540d8`).
    pub fn keyword(&self) -> &'static str {
        keyword(self.opcode, self.sub)
    }
}

/// Source keyword of an opcode and sub-code. Opcodes 11 (`FL`) and 12
/// (`FW`) keep the assigned flag or variable in `sub`; a bare assignment
/// `NAME = …` compiles to `FW`.
pub fn keyword(opcode: u16, sub: u16) -> &'static str {
    match (opcode, sub) {
        (0, _) => "TEXT",
        (1, 0) => "GLB",
        (1, 1) => "GLX",
        (1, 2) => "GLG",
        (2, 0) => "CLB",
        (2, 1) => "CLX",
        (2, 2) => "CLG",
        (3, 0) => "CF",
        (4, 0) => "SEL",
        (4, 1) => "CASE",
        (4, 2) => "ENDSEL",
        (5, 0) => "END",
        (5, 1) => "ENDST",
        (6, 0) => "BGM",
        (6, 1) => "SE",
        (6, 2) => "TALK",
        (7, 3) => "BGM_STOP",
        (7, 4) => "SE_STOP",
        (7, 5) => "TALK_STOP",
        (7, 6) => "SND_STOP",
        (8, 0) => "BGM_VOL",
        (8, 1) => "SE_VOL",
        (8, 2) => "TALK_VOL",
        (10, 0) => "SC",
        (11, _) => "FL",
        (12, _) => "FW",
        (13, 0) => "GO",
        (14, 0) => "WAIT",
        (14, 1) => "WAITM",
        (15, 0) => "IF",
        (15, 1) => "ENDIF",
        (15, 2) => "ELSE",
        (15, 3) => "ELSEIF",
        (16, 0) => "EFFECT",
        (17, 0) => "KEY",
        (19, 0) => "ROLL_SET",
        (19, 1) => "ROLL_START",
        (19, 2) => "ROLL_END",
        (19, 3) => "ROLL_WAIT",
        (20, 0) => "REQ",
        (21, 0) => "MODE",
        (22, 0) => "BREAK",
        (23, 0) => "TKCNR",
        (24, 0) => "CALL",
        (24, 1) => "RET",
        (25, 0) => "TRND",
        (26, 0) => "TITLE",
        (27, 0) => "AUTOSAVE",
        (28, 0) => "GTS",
        (28, 1) => "GTE",
        (29, 0) => "TM",
        (30, 0) => "MOVIE",
        (31, 0) => "GRA",
        (32, 0) => "SELTXT",
        (33, 0) => "LJUMP",
        (50, 0) => "SET_PIC",
        (51, 0) => "SET_TXT",
        (52, 0) => "SET_FONT",
        (53, 0) => "SET_LINE",
        (54, 0) => "SET_STR",
        (55, 0) => "SET_ANIM",
        (56, 0) => "SET_ANIT",
        (57, 0) => "DEF_GL",
        (58, 0) => "SET_NAME",
        (59, 0) => "FW_INIT",
        (60, 0) => "SET_GM",
        (60, 1) => "SET_GMD",
        (60, 2) => "SET_MM",
        (60, 3) => "SET_SM",
        (61, 0) => "SET_FRAME",
        (END_OPCODE, _) => "(end)",
        _ => "?",
    }
}

/// A parsed script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Script {
    pub records: Vec<Record>,
}

impl Script {
    /// Parses unpacked bytecode (see [`crate::tct::unpack`]).
    pub fn parse(code: &[u8]) -> Result<Self, ScriptError> {
        let mut records = Vec::new();
        let mut pc = 0;
        while pc < code.len() {
            let header = code
                .get(pc..pc + HEADER_SIZE)
                .ok_or(ScriptError::BadRecord {
                    offset: pc,
                    size: 0,
                })?;
            let word = |i: usize| u16::from_le_bytes([header[i * 2], header[i * 2 + 1]]);
            let (opcode, sub, size, line) = (word(0), word(1), word(2) as usize, word(3));
            if size < HEADER_SIZE || pc + size > code.len() {
                return Err(ScriptError::BadRecord { offset: pc, size });
            }
            let body = &code[pc + HEADER_SIZE..pc + size];
            let base = pc + HEADER_SIZE;
            let body = match opcode {
                0 => Body::Text(parse_text(body, base)?),
                END_OPCODE => Body::End,
                _ => Body::Args(parse_args(body, base)?),
            };
            records.push(Record {
                offset: pc,
                opcode,
                sub,
                line,
                body,
            });
            pc += size;
            if opcode == END_OPCODE {
                break;
            }
        }
        if records.last().map(|r| r.opcode) != Some(END_OPCODE) {
            return Err(ScriptError::NoEnd);
        }
        Ok(Self { records })
    }

    /// Variable names in definition order, from the `FW_INIT` records
    /// (`FW_INIT name, initial, min, max`); index n is [`Token::Var`]`(n)`.
    pub fn variable_names(&self) -> Vec<String> {
        self.records
            .iter()
            .filter(|r| r.opcode == 59)
            .filter_map(|r| match &r.body {
                Body::Args(args) => match args.first() {
                    Some(Arg::Str(name)) => Some(decode_sjis(name)),
                    _ => None,
                },
                _ => None,
            })
            .collect()
    }
}

fn parse_args(body: &[u8], base: usize) -> Result<Vec<Arg>, ScriptError> {
    let mut args = Vec::new();
    let mut p = 0;
    while p < body.len() {
        match body[p] {
            0x00 => {
                let end = body[p + 1..]
                    .iter()
                    .position(|&b| b == 0)
                    .ok_or(ScriptError::Truncated(base + p))?;
                args.push(Arg::Str(body[p + 1..p + 1 + end].to_vec()));
                p += end + 2;
            }
            0x63 => {
                args.push(Arg::Omitted);
                p += 1;
            }
            _ => {
                let mut tokens = Vec::new();
                loop {
                    let &t = body.get(p).ok_or(ScriptError::Truncated(base + p))?;
                    match t {
                        0x02 => {
                            p += 1;
                            break;
                        }
                        0x01 | 0x10 | 0x11 => {
                            let v = body
                                .get(p + 1..p + 5)
                                .ok_or(ScriptError::Truncated(base + p))?;
                            let v = u32::from_le_bytes(v.try_into().unwrap());
                            tokens.push(match t {
                                0x01 => Token::Int(v as i32),
                                0x10 => Token::Var(v),
                                _ => Token::Scene(v),
                            });
                            p += 5;
                        }
                        _ => {
                            let op = Operator::from_code(t).ok_or(ScriptError::BadToken {
                                token: t,
                                offset: base + p,
                            })?;
                            tokens.push(Token::Op(op));
                            p += 1;
                        }
                    }
                }
                args.push(Arg::Expr(tokens));
            }
        }
    }
    Ok(args)
}

fn parse_text(body: &[u8], base: usize) -> Result<Vec<Chunk>, ScriptError> {
    let mut chunks = Vec::new();
    let mut p = 0;
    while p < body.len() {
        let head = body.get(p..p + 3).ok_or(ScriptError::BadChunk(base + p))?;
        let (code, len) = (head[0], u16::from_le_bytes([head[1], head[2]]) as usize);
        match code {
            0x66 => {
                let text = body
                    .get(p + 3..p + 3 + len)
                    .ok_or(ScriptError::BadChunk(base + p))?;
                chunks.push(Chunk::Text(text.to_vec()));
                p += 3 + len;
            }
            0x00 | 0x64 => {
                if len != 3 {
                    return Err(ScriptError::BadChunk(base + p));
                }
                chunks.push(if code == 0 {
                    Chunk::End
                } else {
                    Chunk::LineBreak
                });
                p += 3;
            }
            _ => {
                if len < 3 || p + len > body.len() {
                    return Err(ScriptError::BadChunk(base + p));
                }
                let args = parse_args(&body[p + 3..p + len], base + p + 3)?;
                chunks.push(Chunk::Inline { code, args });
                p += len;
            }
        }
    }
    Ok(chunks)
}

/// Writes a scene reference as the source does: `S12A` or `Z61`.
pub fn scene_name(value: u32) -> String {
    let number = (value & 0xFF) + 1;
    match value >> 8 {
        0xFF => format!("Z{number}"),
        letter if letter < 26 => format!("S{number}{}", (b'A' + letter as u8) as char),
        _ => format!("?{value:#x}"),
    }
}

/// Names variables when printing expressions.
pub struct Names<'a> {
    pub variables: &'a [String],
    /// Label names by global number (the pack's label table).
    pub labels: &'a [String],
}

impl Names<'_> {
    /// `NAME`, `SYSnn` or `W#n` when the index is unknown.
    pub fn variable(&self, index: u32) -> String {
        if index & 0x8000 != 0 {
            format!("SYS{:02}", index & 0x7FFF)
        } else {
            self.variables
                .get(index as usize)
                .cloned()
                .unwrap_or_else(|| format!("W#{index}"))
        }
    }
}

/// Turns reverse Polish tokens back into infix source.
pub fn expr_to_string(tokens: &[Token], names: &Names) -> String {
    // Each entry: the text and whether it is a binary operation (which
    // gets parentheses when it becomes an operand).
    let mut stack: Vec<(String, bool)> = Vec::new();
    let operand = |(s, binary): (String, bool)| if binary { format!("({s})") } else { s };
    for token in tokens {
        match *token {
            Token::Int(v) => stack.push((v.to_string(), false)),
            Token::Var(v) => stack.push((names.variable(v), false)),
            Token::Scene(v) => stack.push((format!("L({})", scene_name(v)), false)),
            Token::Op(op) if op.is_unary() => {
                let a = operand(stack.pop().unwrap_or_default());
                stack.push((format!("{}{a}", op.symbol()), false));
            }
            Token::Op(op) => {
                let b = operand(stack.pop().unwrap_or_default());
                let a = operand(stack.pop().unwrap_or_default());
                stack.push((format!("{a} {} {b}", op.symbol()), true));
            }
        }
    }
    stack
        .into_iter()
        .map(|(s, _)| s)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Writes one argument as source text.
pub fn arg_to_string(arg: &Arg, names: &Names) -> String {
    match arg {
        Arg::Str(bytes) => format!("\"{}\"", decode_sjis(bytes)),
        Arg::Omitted => "-".to_owned(),
        Arg::Expr(tokens) if tokens.is_empty() => "()".to_owned(),
        Arg::Expr(tokens) => expr_to_string(tokens, names),
    }
}

impl Record {
    /// One line of disassembly: `line  KEYWORD args`.
    pub fn disassemble(&self, names: &Names) -> String {
        let mut out = format!("{:5}  ", self.line);
        match &self.body {
            Body::End => out.push_str("(end)"),
            Body::Text(chunks) => {
                for chunk in chunks {
                    match chunk {
                        Chunk::Text(t) => out.push_str(&decode_sjis(t)),
                        Chunk::LineBreak => out.push_str("\\n"),
                        Chunk::End => {}
                        Chunk::Inline { code, args } => {
                            let list: Vec<String> =
                                args.iter().map(|a| arg_to_string(a, names)).collect();
                            match *code {
                                InlineCommand::R | InlineCommand::S => {
                                    let _ = write!(out, "[{}]", list.join(","));
                                }
                                _ => {
                                    let name = inline_name(*code)
                                        .map(str::to_owned)
                                        .unwrap_or_else(|| format!("?{code:#x}"));
                                    let _ = write!(out, "@{name}");
                                    if !list.is_empty() {
                                        let _ = write!(out, "({})", list.join(","));
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Body::Args(args) => {
                let list: Vec<String> = args.iter().map(|a| arg_to_string(a, names)).collect();
                match self.opcode {
                    11 => {
                        let _ = write!(
                            out,
                            "FL {} = {}",
                            scene_name(self.sub.into()),
                            list.join(", ")
                        );
                    }
                    12 => {
                        let _ = write!(
                            out,
                            "{} = {}",
                            names.variable(self.sub.into()),
                            list.join(", ")
                        );
                    }
                    // GO and CALL hold (label number, script number), both
                    // resolved by the compiler from a label name.
                    13 | 24 if self.sub == 0 => {
                        out.push_str(self.keyword());
                        match args.as_slice() {
                            [Arg::Expr(l), Arg::Expr(s), rest @ ..]
                                if matches!(l.as_slice(), [Token::Int(_)])
                                    && matches!(s.as_slice(), [Token::Int(_)]) =>
                            {
                                let [Token::Int(label)] = l.as_slice() else {
                                    unreachable!()
                                };
                                let name = names
                                    .labels
                                    .get(*label as usize)
                                    .cloned()
                                    .unwrap_or_else(|| format!("#{label}"));
                                let _ = write!(out, " *{name}");
                                for arg in rest {
                                    let _ = write!(out, ", {}", arg_to_string(arg, names));
                                }
                            }
                            _ => {
                                let _ = write!(out, " {}", list.join(", "));
                            }
                        }
                    }
                    _ => {
                        out.push_str(self.keyword());
                        if self.keyword() == "?" {
                            let _ = write!(out, "{}.{}", self.opcode, self.sub);
                        }
                        if !list.is_empty() {
                            let _ = write!(out, " {}", list.join(", "));
                        }
                    }
                }
            }
        }
        out
    }
}

impl fmt::Display for Operator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.symbol())
    }
}

/// The folder the engine puts in front of a file name that has no `\`:
/// the start-up list key (`AO_VO.TSD`, see [`crate::save::Startup`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Folder {
    Scripts = 1,
    System = 2,
    Images = 3,
    Sound = 4,
}

impl Folder {
    /// The start-up list key that names this folder.
    pub fn key(self) -> u8 {
        self as u8
    }

    /// The folder name the shipped `AO_VO.TSD` gives.
    pub fn default_name(self) -> &'static str {
        match self {
            Folder::Scripts => "TXT",
            Folder::System => "SYSTEM",
            Folder::Images => "GD",
            Folder::Sound => "SE",
        }
    }
}

/// `Path_WithFolder` (`0x435bb0`): a name with a `\` is used as is,
/// otherwise it goes inside `folder`.
pub fn resolve_path(folder: &str, name: &str) -> String {
    if name.contains('\\') {
        name.to_string()
    } else {
        format!("{folder}\\{name}")
    }
}

/// A file a script names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetRef {
    /// Offset of the record in the unpacked script.
    pub offset: usize,
    /// The command (`GLB`, `BGM`, …) or inline command (`@TALK`).
    pub command: String,
    pub folder: Folder,
    /// The name as written, without extension.
    pub name: String,
}

impl AssetRef {
    /// The pack path, with the shipped folder names (`GD\BGT_HARU`).
    pub fn path(&self) -> String {
        resolve_path(self.folder.default_name(), &self.name)
    }
}

/// `(keyword, argument index, folder)` of every command argument that
/// names a file.
const FILE_ARGS: &[(&str, usize, Folder)] = &[
    ("GLB", 0, Folder::Images),
    ("GLX", 1, Folder::Images),
    ("GLG", 1, Folder::Images),
    ("CF", 2, Folder::Images),
    ("SET_PIC", 2, Folder::Images),
    ("SET_ANIT", 4, Folder::Images),
    ("SET_GM", 0, Folder::Images),
    ("SET_GMD", 0, Folder::Images),
    ("SET_MM", 2, Folder::Images),
    ("ROLL_SET", 0, Folder::Images),
    ("BGM", 1, Folder::Sound),
    ("SE", 1, Folder::Sound),
    ("TALK", 1, Folder::Sound),
    ("SET_SM", 0, Folder::Sound),
];

impl Script {
    /// Every file the script names: images, music, effects and voices
    /// (commands and the inline `@SE`/`@TALK`). `SET_ANIT` control steps,
    /// whose file argument is `"0"`, are left out.
    pub fn asset_refs(&self) -> Vec<AssetRef> {
        let mut out = Vec::new();
        let mut push = |offset, command: String, folder, arg: Option<&Arg>| {
            if let Some(Arg::Str(bytes)) = arg {
                let name = decode_sjis(bytes);
                if !name.is_empty() && name != "0" {
                    out.push(AssetRef {
                        offset,
                        command,
                        folder,
                        name,
                    });
                }
            }
        };
        for record in &self.records {
            match &record.body {
                Body::Args(args) => {
                    let keyword = record.keyword();
                    for &(_, index, folder) in FILE_ARGS.iter().filter(|(k, ..)| *k == keyword) {
                        push(record.offset, keyword.to_string(), folder, args.get(index));
                    }
                }
                Body::Text(chunks) => {
                    for chunk in chunks {
                        if let Chunk::Inline { code, args } = chunk {
                            if let name @ ("SE" | "TALK") = inline_name(*code).unwrap_or("") {
                                push(
                                    record.offset,
                                    format!("@{name}"),
                                    Folder::Sound,
                                    args.first(),
                                );
                            }
                        }
                    }
                }
                Body::End => {}
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(offset: usize, opcode: u16, body: Body) -> Record {
        Record {
            offset,
            opcode,
            sub: 0,
            line: 0,
            body,
        }
    }

    fn s(text: &str) -> Arg {
        Arg::Str(text.as_bytes().to_vec())
    }

    #[test]
    fn paths_with_a_backslash_ignore_the_folder() {
        assert_eq!(resolve_path("GD", "BGT_HARU"), "GD\\BGT_HARU");
        assert_eq!(resolve_path("GD", "GD\\SYS\\LOGO"), "GD\\SYS\\LOGO");
    }

    #[test]
    fn asset_refs_cover_commands_and_inline_voices() {
        let voice = Chunk::Inline {
            code: 17,
            args: vec![s("VO\\YUU\\YUU_001")],
        };
        let script = Script {
            records: vec![
                record(0, 1, Body::Args(vec![s("BGT_HARU"), s("FA")])),
                record(8, 6, Body::Args(vec![s("A"), s("BG_GAKKOU"), s("LP")])),
                // A SET_ANIT control step: its "0" is not a file.
                record(
                    16,
                    56,
                    Body::Args(vec![Arg::Expr(vec![]), s("x"), s("x"), s("x"), s("0")]),
                ),
                record(24, 0, Body::Text(vec![voice, Chunk::End])),
            ],
        };
        let paths: Vec<(String, String)> = script
            .asset_refs()
            .iter()
            .map(|r| (r.command.clone(), r.path()))
            .collect();
        let expected = [
            ("GLB", "GD\\BGT_HARU"),
            ("BGM", "SE\\BG_GAKKOU"),
            ("@TALK", "VO\\YUU\\YUU_001"),
        ]
        .map(|(c, p)| (c.to_string(), p.to_string()));
        assert_eq!(paths, expected);
    }
}
