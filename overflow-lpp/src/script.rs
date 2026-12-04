//! Compiled scripts (`.OBJ` in `SCRIPT.DAT`).
//!
//! A script is a byte-coded program with no header: execution starts at
//! offset 0. The interpreter is `MAIN.EXE` `0x412160` (one instruction per
//! call); engine commands (`0x80..=0xFF`) go through a 256-entry handler
//! table at `0x8c690c` filled by `0x408850`. The member is padded to a
//! sector, so the code is found by following control flow from offset 0
//! ([`Script::parse`]); bytes no path reaches are padding.
//!
//! # Numbers (`0x4128b0`)
//!
//! One byte `0nnnnnnn` is `0..=127`. Otherwise `1sLLvvvv`: `vvvv` followed by
//! `LL` more bytes, big-endian; `s` negates.
//!
//! # Expressions (`0x412550`)
//!
//! Postfix byte code ending with `00`; see [`Token`]. The value left on top
//! is also stored in `w0` (`i16` variable 0).
//!
//! # Variables (`0x412be0` sets up the storage)
//!
//! See [`VarKind`]. Flags, bytes and words are saved with the game; the
//! temporary kinds are not.

use std::fmt;

use thiserror::Error;

/// Errors produced while reading a script.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ScriptError {
    #[error("script ends inside the instruction at {at:#x}")]
    Truncated { at: usize },
    #[error("jump from {from:#x} to {target:#x} leaves the script")]
    BadTarget { from: usize, target: usize },
    #[error("instructions at {first:#x} and {second:#x} overlap")]
    Overlap { first: usize, second: usize },
}

/// Kinds of script variables and their storage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum VarKind {
    /// `0x40`: one bit, 4 096 of them (`f`).
    Flag,
    /// `0x41`: signed byte, 512 (`c`); shares storage with [`VarKind::U8`].
    I8,
    /// `0x42`: unsigned byte, the same 512 bytes (`b`).
    U8,
    /// `0x43`: `i16`, 256 (`w`). `w0` receives every expression result;
    /// `w2..=w15` are read-only engine values (`w2` comes from `0x4194ad`,
    /// the others read as -1). Stores clamp to the `i16` range.
    I16,
    /// `0x08`: temporary byte, 8, not saved (`t`).
    Temp8,
    /// `0x09`: temporary `u16`, 64, not saved (`u`).
    Temp16,
}

impl VarKind {
    /// The kind for a type byte used in expressions and `clear`.
    pub fn from_code(code: u8) -> Option<Self> {
        Some(match code {
            0x40 => Self::Flag,
            0x41 => Self::I8,
            0x42 => Self::U8,
            0x43 => Self::I16,
            0x08 => Self::Temp8,
            0x09 => Self::Temp16,
            _ => return None,
        })
    }

    /// Prefix used in disassembly.
    pub fn prefix(self) -> char {
        match self {
            Self::Flag => 'f',
            Self::I8 => 'c',
            Self::U8 => 'b',
            Self::I16 => 'w',
            Self::Temp8 => 't',
            Self::Temp16 => 'u',
        }
    }

    /// The saved kinds in opcode order (`0x12..`, `0x60..`, `0x64..`).
    const SAVED: [Self; 4] = [Self::Flag, Self::I8, Self::U8, Self::I16];
}

/// A variable reference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Var {
    pub kind: VarKind,
    pub index: i32,
}

impl fmt::Display for Var {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.kind.prefix(), self.index)
    }
}

/// Binary operators of expressions. Comparisons and logic yield -1 (true)
/// or 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    And,
    Or,
    Xor,
    LogicalOr,
    LogicalAnd,
    Lt,
    Gt,
    Le,
    Ge,
    Eq,
    Ne,
}

impl BinOp {
    fn from_code(code: u8) -> Option<Self> {
        Some(match code {
            0x20 => Self::Add,
            0x21 => Self::Sub,
            0x22 => Self::Mul,
            0x23 => Self::Div,
            0x24 => Self::And,
            0x25 => Self::Or,
            0x26 => Self::Xor,
            0x27 => Self::LogicalOr,
            0x28 => Self::LogicalAnd,
            0x30 => Self::Lt,
            0x31 => Self::Gt,
            0x32 => Self::Le,
            0x33 => Self::Ge,
            0x34 => Self::Eq,
            0x35 => Self::Ne,
            _ => return None,
        })
    }

    /// The operator as written in disassembly.
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Add => "+",
            Self::Sub => "-",
            Self::Mul => "*",
            Self::Div => "/",
            Self::And => "&",
            Self::Or => "|",
            Self::Xor => "^",
            Self::LogicalOr => "||",
            Self::LogicalAnd => "&&",
            Self::Lt => "<",
            Self::Gt => ">",
            Self::Le => "<=",
            Self::Ge => ">=",
            Self::Eq => "==",
            Self::Ne => "!=",
        }
    }

    /// Applies the operator like the engine (32-bit wrapping arithmetic;
    /// division by zero yields 0 here, where the engine would fault).
    pub fn apply(self, a: i32, b: i32) -> i32 {
        let truth = |c: bool| if c { -1 } else { 0 };
        match self {
            Self::Add => a.wrapping_add(b),
            Self::Sub => a.wrapping_sub(b),
            Self::Mul => a.wrapping_mul(b),
            Self::Div => a.checked_div(b).unwrap_or(0),
            Self::And => a & b,
            Self::Or => a | b,
            Self::Xor => a ^ b,
            Self::LogicalOr => truth(a != 0 || b != 0),
            Self::LogicalAnd => truth(a != 0 && b != 0),
            Self::Lt => truth(a < b),
            Self::Gt => truth(a > b),
            Self::Le => truth(a <= b),
            Self::Ge => truth(a >= b),
            Self::Eq => truth(a == b),
            Self::Ne => truth(a != b),
        }
    }
}

/// One token of a postfix expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Token {
    /// `08`, `09`, `40..=43` + number: push a variable.
    Var(Var),
    /// `44` + number: push a constant.
    Imm(i32),
    /// `20..=28`, `30..=35`: pop two values, push the result.
    Op(BinOp),
    /// Any other byte; the engine skips it.
    Ignored(u8),
}

/// A postfix expression.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Expr(pub Vec<Token>);

impl fmt::Display for Expr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, token) in self.0.iter().enumerate() {
            if i > 0 {
                f.write_str(" ")?;
            }
            match token {
                Token::Var(v) => write!(f, "{v}")?,
                Token::Imm(n) => write!(f, "{n}")?,
                Token::Op(op) => f.write_str(op.symbol())?,
                Token::Ignored(b) => write!(f, "?{b:02x}")?,
            }
        }
        Ok(())
    }
}

/// An integer argument of an engine command (`0x412bc0`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    /// Tag `44`: a constant.
    Imm(i32),
    /// Tag `04`: an expression.
    Expr(Expr),
    /// Any other tag byte: the engine reads 0.
    Missing(u8),
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Imm(n) => write!(f, "{n}"),
            Self::Expr(e) => write!(f, "({e})"),
            Self::Missing(tag) => write!(f, "<tag {tag:#04x}>"),
        }
    }
}

/// One element of a message ([`Text`]), decoded like the renderer
/// (`0x4069d0`). Parameters are the low byte minus `0x80`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextPart {
    /// A character (`< 0x100` single-byte, `>= 0x1200` Shift-JIS).
    Char(char),
    /// A word that is not valid Shift-JIS.
    Raw(u16),
    /// `01xx`: the colour of the following characters, a `[FontData]`
    /// slot whose `FontColorNN` draws them (glyph byte 7, from `+0x700`);
    /// it carries over to later pages. The markup calls it `font`.
    Font(i32),
    /// `02xx`: character size (`+0x6f4`, the GDI font height): 0 = 28 px,
    /// 1..=50 grow towards 56 px, negatives shrink. The markup still calls
    /// it `spacing`.
    Spacing(i32),
    /// `03xx`: the typing speed of the following characters (glyph
    /// `+0xc`, from `+0x6fc`): each takes `(100 + 9p) / 100` of the normal
    /// time when `p > 0`, `100 / (100 − 9p)` when `p < 0`. Every page
    /// starts at 0. The markup calls it `offset`.
    Offset(i32),
    /// `04xx`: pause after the previous character, in 100 ms units; a
    /// positive value also marks it.
    Pause(i32),
    /// `05xx`: font slot (`+0x704`): `MAINSYS.INI` `FontNameNN`, its weight
    /// and colour. The markup still calls it `effect`.
    Effect(i32),
    /// `06xx..=10xx`: insert a name (`MAINSYS.INI` `[NameData]`).
    Name(i32),
    /// `11xx` + word: one character of a name.
    NameChar(i32, u16),
}

/// A message string (`0x409680`): `u16` words, each XORed with a key that
/// starts at `0x5A5A` and goes up by one. A character word holds the
/// Shift-JIS code as a number (lead byte high).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Text(pub Vec<TextPart>);

impl Text {
    fn from_words(words: &[u16]) -> Self {
        let mut parts = Vec::with_capacity(words.len());
        let mut iter = words.iter().copied();
        while let Some(w) = iter.next() {
            let p = i32::from(w & 0xFF) - 0x80;
            parts.push(match w {
                0..=0xFF => decode_sjis(&[w as u8]).map_or(TextPart::Raw(w), TextPart::Char),
                0x100..=0x1FF => TextPart::Font(p),
                0x200..=0x2FF => TextPart::Spacing(p),
                0x300..=0x3FF => TextPart::Offset(p),
                0x400..=0x4FF => TextPart::Pause(p),
                0x500..=0x5FF => TextPart::Effect(p),
                0x600..=0x10FF => TextPart::Name(p),
                0x1100..=0x11FF => TextPart::NameChar(p, iter.next().unwrap_or(0)),
                _ => decode_sjis(&w.to_be_bytes()).map_or(TextPart::Raw(w), TextPart::Char),
            });
        }
        Self(parts)
    }

    /// The characters only, without control codes.
    pub fn plain(&self) -> String {
        self.0
            .iter()
            .filter_map(|p| match p {
                TextPart::Char(c) => Some(*c),
                _ => None,
            })
            .collect()
    }
}

fn decode_sjis(bytes: &[u8]) -> Option<char> {
    let (text, _, bad) = encoding_rs::SHIFT_JIS.decode(bytes);
    let mut chars = text.chars();
    match (bad, chars.next(), chars.next()) {
        (false, Some(c), None) => Some(c),
        _ => None,
    }
}

impl Text {
    /// The text with control codes written as tags (`{name 1}`,
    /// `{spacing 15}`, `{raw 0x00ff}`...); a literal `\` or `{` is escaped
    /// with `\`. [`Text::from_markup`] reads it back.
    pub fn markup(&self) -> String {
        let mut out = String::new();
        self.write_markup(&mut out, false)
            .expect("writing to a String cannot fail");
        out
    }

    fn write_markup(&self, f: &mut impl fmt::Write, quoted: bool) -> fmt::Result {
        for part in &self.0 {
            match part {
                TextPart::Char('"') if quoted => f.write_str("\\\"")?,
                TextPart::Char('\\') => f.write_str("\\\\")?,
                TextPart::Char('{') => f.write_str("\\{")?,
                TextPart::Char(c) => f.write_char(*c)?,
                TextPart::Raw(w) => write!(f, "{{raw {w:#06x}}}")?,
                TextPart::Font(n) => write!(f, "{{font {n}}}")?,
                TextPart::Spacing(n) => write!(f, "{{spacing {n}}}")?,
                TextPart::Offset(n) => write!(f, "{{offset {n}}}")?,
                TextPart::Pause(n) => write!(f, "{{pause {n}}}")?,
                TextPart::Effect(n) => write!(f, "{{effect {n}}}")?,
                TextPart::Name(n) => write!(f, "{{name {n}}}")?,
                TextPart::NameChar(n, i) => write!(f, "{{namechar {n} {i}}}")?,
            }
        }
        Ok(())
    }

    /// Reads the form written by [`Text::markup`]. Characters may be any
    /// Unicode, not only what Shift-JIS can hold.
    pub fn from_markup(markup: &str) -> Result<Self, MarkupError> {
        let mut parts = Vec::new();
        let mut chars = markup.char_indices();
        while let Some((at, c)) = chars.next() {
            match c {
                '\\' => match chars.next() {
                    Some((_, c @ ('\\' | '{' | '"'))) => parts.push(TextPart::Char(c)),
                    _ => return Err(MarkupError::Escape { at }),
                },
                '{' => {
                    let rest = &markup[at + 1..];
                    let len = rest.find('}').ok_or(MarkupError::Unclosed { at })?;
                    parts.push(parse_tag(&rest[..len]).ok_or_else(|| MarkupError::Tag {
                        tag: rest[..len].to_string(),
                    })?);
                    // Skip the tag body and the closing brace.
                    for _ in 0..rest[..=len].chars().count() {
                        chars.next();
                    }
                }
                c => parts.push(TextPart::Char(c)),
            }
        }
        Ok(Self(parts))
    }

    /// The name tags (`{name N}`, `{namechar N I}`) in the text, as
    /// written by [`Text::markup`], sorted.
    pub fn name_tags(&self) -> Vec<String> {
        let mut tags: Vec<String> = self
            .0
            .iter()
            .filter(|p| matches!(p, TextPart::Name(_) | TextPart::NameChar(..)))
            .map(|p| Self(vec![p.clone()]).markup())
            .collect();
        tags.sort();
        tags
    }
}

/// An error in the markup read by [`Text::from_markup`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum MarkupError {
    #[error("`\\` at byte {at} must be followed by `\\`, `{{` or `\"`")]
    Escape { at: usize },
    #[error("`{{` at byte {at} is not closed (write `\\{{` for a literal brace)")]
    Unclosed { at: usize },
    #[error("unknown tag {{{tag}}}")]
    Tag { tag: String },
}

fn parse_tag(body: &str) -> Option<TextPart> {
    let mut words = body.split_whitespace();
    let name = words.next()?;
    let mut num = || -> Option<i32> { words.next()?.parse().ok() };
    let part = match name {
        "font" => TextPart::Font(num()?),
        "spacing" => TextPart::Spacing(num()?),
        "offset" => TextPart::Offset(num()?),
        "pause" => TextPart::Pause(num()?),
        "effect" => TextPart::Effect(num()?),
        "name" => TextPart::Name(num()?),
        "namechar" => {
            let n = num()?;
            TextPart::NameChar(n, u16::try_from(num()?).ok()?)
        }
        "raw" => {
            let hex = words.next()?;
            let hex = hex.strip_prefix("0x").unwrap_or(hex);
            TextPart::Raw(u16::from_str_radix(hex, 16).ok()?)
        }
        _ => return None,
    };
    words.next().is_none().then_some(part)
}

impl fmt::Display for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("\"")?;
        self.write_markup(f, true)?;
        f.write_str("\"")
    }
}

/// An argument of an engine command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Arg {
    Value(Value),
    /// A file name (`0x4096d0`): bytes XORed with a key that starts at
    /// `0x5A` and goes down by one. Trailing NULs are dropped.
    Name(String),
    Text(Text),
}

impl fmt::Display for Arg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Value(v) => write!(f, "{v}"),
            Self::Name(n) => write!(f, "'{n}'"),
            Self::Text(t) => write!(f, "{t}"),
        }
    }
}

/// Argument kinds in a command signature.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArgKind {
    Value,
    Name,
    Text,
}

/// An engine command known from the handler table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandInfo {
    pub code: u8,
    /// Mnemonic. Names ending in `?` are guesses from the handler's code.
    pub name: &'static str,
    /// Handler address in `MAIN.EXE`.
    pub handler: u32,
    /// Argument kinds: `i` value, `n` file name, `t` text.
    pub signature: &'static str,
}

impl CommandInfo {
    /// The argument kinds, in order.
    pub fn args(&self) -> impl Iterator<Item = ArgKind> {
        self.signature.chars().map(|c| match c {
            'n' => ArgKind::Name,
            't' => ArgKind::Text,
            _ => ArgKind::Value,
        })
    }
}

macro_rules! commands {
    ($(($code:expr, $name:expr, $handler:expr, $sig:expr)),* $(,)?) => {
        &[$(CommandInfo { code: $code, name: $name, handler: $handler, signature: $sig }),*]
    };
}

/// Every command registered by `0x408850`.
pub const COMMANDS: &[CommandInfo] = commands![
    (0x80, "text", 0x4099b0, "t"),
    (0x81, "show_text", 0x4099e0, ""),
    (0x82, "window_on", 0x409a50, ""),
    (0x83, "window_off", 0x409a90, ""),
    (0x84, "speaker", 0x409aa0, "t"),
    (0x85, "choice_clear", 0x409b20, ""),
    (0x86, "choice_add", 0x409b40, "iit"),
    (0x87, "choice_run", 0x409b90, "i"),
    (0x88, "read_flag", 0x409bb0, "i"),
    (0x89, "voice", 0x409ad0, "ni"),
    (0xA0, "transition", 0x409bd0, "ii"),
    (0xA1, "load_cg", 0x409fb0, "n"),
    (0xA2, "load_bg", 0x40a2c0, "n"),
    (0xA3, "load_char", 0x40a410, "in"),
    (0xA4, "fill", 0x40a590, "i"),
    (0xA5, "play_pchr", 0x40a5d0, "niiiin"),
    (0xA6, "shake", 0x40a800, "iii"),
    (0xA7, "load_cg_variant", 0x40a100, "nii"),
    (0xA8, "load_canm", 0x40a840, "in"),
    (0xA9, "redraw", 0x40a9c0, ""),
    (0xAA, "canm_frame", 0x40ab60, "iiii"),
    (0xAB, "layer_pos", 0x40abe0, "iii"),
    (0xC0, "play_music", 0x40ac10, "ni"),
    (0xC1, "stop_music", 0x40ad70, ""),
    (0xC2, "fade_music", 0x40ad90, "i"),
    (0xC4, "play_voice", 0x40ae10, "ni"),
    (0xC5, "stop_voice", 0x40af80, ""),
    (0xC6, "wait_voice", 0x40afb0, "i"),
    (0xC7, "voice_char", 0x40afd0, "i"),
    (0xF0, "goto_script", 0x40afe0, "n"),
    (0xF1, "call_script", 0x40b0e0, "n"),
    (0xF2, "wait", 0x40b1f0, "ii"),
    (0xF3, "name_dialog", 0x40b230, ""),
    (0xF4, "map", 0x40b280, ""),
    (0xF5, "checkpoint", 0x40b290, ""),
    (0xF6, "allow_save", 0x40b2d0, "i"),
    (0xF7, "has_saves", 0x40b2f0, ""),
    (0xF8, "load_dialog", 0x40b320, ""),
    (0xF9, "to_title", 0x40b370, "i"),
    (0xFA, "heart_menu", 0x40b3d0, "i"),
    (0xFB, "cg_mode", 0x40b3f0, "i"),
    (0xFC, "title_menu", 0x40b410, "i"),
    (0xFD, "staff_roll", 0x40b430, "i"),
];

/// Looks up a command by opcode.
pub fn command(code: u8) -> Option<&'static CommandInfo> {
    COMMANDS.iter().find(|c| c.code == code)
}

/// A decoded instruction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    /// `00`: return to the script that did `call_script` (`0x409960`).
    End,
    /// `01`: jump. Targets count from the byte after the opcode.
    Jump { target: usize },
    /// `02` (`when` = true) / `03` (false): jump if the expression is
    /// non-zero / zero.
    JumpIf {
        target: usize,
        when: bool,
        cond: Expr,
    },
    /// `04`: evaluate (the result lands in `w0`).
    Eval(Expr),
    /// `0A`: return from a subroutine.
    Return,
    /// `12..=15`: copy `w0` into a variable.
    Store(Var),
    /// `52`: define subroutine `id`; its body follows and the code goes on
    /// at `end`. The engine skips `extra` (always 1).
    Sub { id: u8, extra: u8, end: usize },
    /// `53`: call subroutine `id`.
    Gosub(u8),
    /// `54`: set `count` variables from `start` to 0.
    Clear {
        kind: Option<VarKind>,
        start: i32,
        count: i32,
    },
    /// `60..=67`: set a variable to 0 or 1.
    Set { var: Var, value: bool },
    /// An engine command.
    Command { code: u8, args: Vec<Arg> },
    /// Another opcode below `0x80`: the engine ignores it.
    Nop(u8),
    /// An opcode with no handler; the engine would crash. Seen only at the
    /// end of the real code, where a jump leaves the script.
    Invalid(u8),
}

/// An instruction and where it sits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instruction {
    pub offset: usize,
    pub len: usize,
    pub op: Op,
}

impl Instruction {
    /// Offsets execution can continue at.
    fn successors(&self) -> (Vec<usize>, bool) {
        let next = self.offset + self.len;
        match &self.op {
            Op::Jump { target } => (vec![*target], false),
            Op::JumpIf { target, .. } => (vec![*target], true),
            Op::Sub { end, .. } => (vec![next, *end], false),
            Op::End | Op::Return | Op::Invalid(_) => (vec![], false),
            Op::Command { code, .. } => (vec![], !matches!(code, 0xF0 | 0xF9)),
            _ => (vec![], true),
        }
    }
}

impl fmt::Display for Instruction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:06x}  ", self.offset)?;
        match &self.op {
            Op::End => f.write_str("end"),
            Op::Jump { target } => write!(f, "jmp {target:06x}"),
            Op::JumpIf { target, when, cond } => {
                write!(
                    f,
                    "{} {target:06x}, {cond}",
                    if *when { "jt" } else { "jf" }
                )
            }
            Op::Eval(e) => write!(f, "eval {e}"),
            Op::Return => f.write_str("ret"),
            Op::Store(v) => write!(f, "store {v}"),
            Op::Sub { id, extra, end } => write!(f, "sub {id} ({extra}), end {end:06x}"),
            Op::Gosub(id) => write!(f, "gosub {id}"),
            Op::Clear { kind, start, count } => match kind {
                Some(k) => write!(f, "clear {}{start}, {count}", k.prefix()),
                None => write!(f, "clear ?{start}, {count}"),
            },
            Op::Set { var, value } => write!(f, "set {var}, {}", u8::from(*value)),
            Op::Command { code, args } => {
                match command(*code) {
                    Some(info) => f.write_str(info.name)?,
                    None => write!(f, "cmd_{code:02x}")?,
                }
                for (i, arg) in args.iter().enumerate() {
                    f.write_str(if i == 0 { " " } else { ", " })?;
                    write!(f, "{arg}")?;
                }
                Ok(())
            }
            Op::Nop(b) => write!(f, "nop {b:#04x}"),
            Op::Invalid(b) => write!(f, "invalid {b:#04x}"),
        }
    }
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
    start: usize,
}

impl Reader<'_> {
    fn byte(&mut self) -> Result<u8, ScriptError> {
        let b = *self
            .data
            .get(self.pos)
            .ok_or(ScriptError::Truncated { at: self.start })?;
        self.pos += 1;
        Ok(b)
    }

    fn num(&mut self) -> Result<i32, ScriptError> {
        let b = self.byte()?;
        if b & 0x80 == 0 {
            return Ok(i32::from(b));
        }
        let mut v = i32::from(b & 0x0F);
        for _ in 0..(b >> 4) & 3 {
            v = (v << 8) | i32::from(self.byte()?);
        }
        Ok(if b & 0x40 != 0 { v.wrapping_neg() } else { v })
    }

    fn var(&mut self, kind: VarKind) -> Result<Var, ScriptError> {
        Ok(Var {
            kind,
            index: self.num()?,
        })
    }

    fn expr(&mut self) -> Result<Expr, ScriptError> {
        let mut tokens = Vec::new();
        loop {
            let b = self.byte()?;
            tokens.push(match b {
                0 => return Ok(Expr(tokens)),
                0x44 => Token::Imm(self.num()?),
                _ => match (VarKind::from_code(b), BinOp::from_code(b)) {
                    (Some(kind), _) => Token::Var(self.var(kind)?),
                    (_, Some(op)) => Token::Op(op),
                    _ => Token::Ignored(b),
                },
            });
        }
    }

    fn value(&mut self) -> Result<Value, ScriptError> {
        Ok(match self.byte()? {
            0x04 => Value::Expr(self.expr()?),
            0x44 => Value::Imm(self.num()?),
            tag => Value::Missing(tag),
        })
    }

    fn take(&mut self, n: usize) -> Result<&[u8], ScriptError> {
        let bytes = self
            .data
            .get(self.pos..self.pos + n)
            .ok_or(ScriptError::Truncated { at: self.start })?;
        self.pos += n;
        Ok(bytes)
    }

    fn name(&mut self) -> Result<String, ScriptError> {
        let n = self.num()?.max(0) as usize;
        let raw: Vec<u8> = self
            .take(n)?
            .iter()
            .enumerate()
            .map(|(i, &b)| b ^ 0x5Au8.wrapping_sub(i as u8))
            .collect();
        let end = raw.iter().rposition(|&b| b != 0).map_or(0, |p| p + 1);
        Ok(encoding_rs::SHIFT_JIS.decode(&raw[..end]).0.into_owned())
    }

    fn text(&mut self) -> Result<Text, ScriptError> {
        // The engine copies `n / 2` words, so an odd last byte is left for
        // the next instruction.
        let words = self.num()?.max(0) as usize / 2;
        let raw = self.take(words * 2)?;
        let words: Vec<u16> = raw
            .chunks_exact(2)
            .enumerate()
            .map(|(i, w)| u16::from_le_bytes([w[0], w[1]]) ^ 0x5A5Au16.wrapping_add(i as u16))
            .collect();
        Ok(Text::from_words(&words))
    }

    fn instruction(&mut self) -> Result<Op, ScriptError> {
        let at = self.pos;
        let op = self.byte()?;
        let target = |n: i32| (at + 1).wrapping_add_signed(n as isize);
        Ok(match op {
            0x00 => Op::End,
            0x01 => Op::Jump {
                target: target(self.num()?),
            },
            0x02 | 0x03 => {
                let n = self.num()?;
                Op::JumpIf {
                    target: target(n),
                    when: op == 0x02,
                    cond: self.expr()?,
                }
            }
            0x04 => Op::Eval(self.expr()?),
            0x0A => Op::Return,
            0x12..=0x15 => Op::Store(self.var(VarKind::SAVED[usize::from(op - 0x12)])?),
            0x52 => {
                let id = self.byte()?;
                let extra = self.byte()?;
                let n = self.num()?;
                Op::Sub {
                    id,
                    extra,
                    end: (at + 3).wrapping_add_signed(n as isize),
                }
            }
            0x53 => Op::Gosub(self.byte()?),
            0x54 => {
                let kind = VarKind::from_code(self.byte()?).filter(|k| VarKind::SAVED.contains(k));
                let start = self.num()?;
                let count = self.num()?;
                Op::Clear { kind, start, count }
            }
            0x60..=0x67 => Op::Set {
                var: self.var(VarKind::SAVED[usize::from(op & 3)])?,
                value: op >= 0x64,
            },
            0x80..=0xFF => match command(op) {
                Some(info) => {
                    let mut args = Vec::new();
                    for kind in info.args() {
                        args.push(match kind {
                            ArgKind::Value => Arg::Value(self.value()?),
                            ArgKind::Name => Arg::Name(self.name()?),
                            ArgKind::Text => Arg::Text(self.text()?),
                        });
                    }
                    Op::Command { code: op, args }
                }
                None => Op::Invalid(op),
            },
            _ => Op::Nop(op),
        })
    }
}

/// Decodes the instruction at `offset`.
pub fn decode_at(data: &[u8], offset: usize) -> Result<Instruction, ScriptError> {
    let mut reader = Reader {
        data,
        pos: offset,
        start: offset,
    };
    let op = reader.instruction()?;
    Ok(Instruction {
        offset,
        len: reader.pos - offset,
        op,
    })
}

/// A script: every instruction reachable from offset 0, in address order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Script {
    pub instructions: Vec<Instruction>,
}

impl Script {
    /// Follows every path from offset 0 (both sides of conditional jumps,
    /// subroutine bodies and the code after them).
    pub fn parse(data: &[u8]) -> Result<Self, ScriptError> {
        let mut found = std::collections::BTreeMap::new();
        let mut todo = vec![0usize];
        while let Some(mut pc) = todo.pop() {
            while !found.contains_key(&pc) {
                let ins = decode_at(data, pc)?;
                let (targets, falls_through) = ins.successors();
                for &target in &targets {
                    if target >= data.len() {
                        return Err(ScriptError::BadTarget { from: pc, target });
                    }
                }
                todo.extend(targets);
                let next = pc + ins.len;
                found.insert(pc, ins);
                if !falls_through {
                    break;
                }
                pc = next;
            }
        }
        let instructions: Vec<Instruction> = found.into_values().collect();
        for pair in instructions.windows(2) {
            if pair[0].offset + pair[0].len > pair[1].offset {
                return Err(ScriptError::Overlap {
                    first: pair[0].offset,
                    second: pair[1].offset,
                });
            }
        }
        Ok(Self { instructions })
    }

    /// One past the last byte of code.
    pub fn code_end(&self) -> usize {
        self.instructions
            .iter()
            .map(|i| i.offset + i.len)
            .max()
            .unwrap_or(0)
    }
}

impl fmt::Display for Script {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for ins in &self.instructions {
            writeln!(f, "{ins}")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reader(data: &[u8]) -> Reader<'_> {
        Reader {
            data,
            pos: 0,
            start: 0,
        }
    }

    #[test]
    fn numbers() {
        let cases: &[(&[u8], i32)] = &[
            (&[0x05], 5),
            (&[0x7F], 127),
            (&[0x83], 3),
            (&[0xC3], -3),
            (&[0x91, 0x21], 0x121),
            (&[0xA1, 0x02, 0x03], 0x10203),
            (&[0xF1, 0x02, 0x03, 0x04], -0x1020304),
        ];
        for &(bytes, want) in cases {
            let mut r = reader(bytes);
            assert_eq!(r.num().unwrap(), want, "{bytes:02x?}");
            assert_eq!(r.pos, bytes.len());
        }
        assert!(reader(&[0x90]).num().is_err());
    }

    #[test]
    fn expressions() {
        // w38 != 0, then a skipped byte.
        let mut r = reader(&[0x43, 0x26, 0x44, 0x00, 0x35, 0x99, 0x00]);
        let e = r.expr().unwrap();
        assert_eq!(e.to_string(), "w38 0 != ?99");
        assert_eq!(BinOp::Lt.apply(1, 2), -1);
        assert_eq!(BinOp::Div.apply(1, 0), 0);
    }

    #[test]
    fn strings() {
        // "P00_0" XORed with 0x5A, 0x59, ...
        let name: Vec<u8> = b"P00_0"
            .iter()
            .enumerate()
            .map(|(i, &b)| b ^ (0x5A - i as u8))
            .collect();
        let mut data = vec![name.len() as u8];
        data.extend_from_slice(&name);
        assert_eq!(reader(&data).name().unwrap(), "P00_0");

        // マ, {name 1}, A, {font 2}
        let words = [0x837Du16, 0x1081, 0x0041, 0x0182];
        let mut data = vec![8u8];
        for (i, w) in words.iter().enumerate() {
            data.extend_from_slice(&(w ^ (0x5A5A + i as u16)).to_le_bytes());
        }
        let text = reader(&data).text().unwrap();
        assert_eq!(text.to_string(), "\"マ{name 1}A{font 2}\"");
        assert_eq!(text.plain(), "マA");
    }

    #[test]
    fn markup_round_trips() {
        let text = Text(vec![
            TextPart::NameChar(3, 0),
            TextPart::Char('、'),
            TextPart::Name(1),
            TextPart::Spacing(-2),
            TextPart::Char('{'),
            TextPart::Char('\\'),
            TextPart::Char('"'),
            TextPart::Raw(0x00FF),
        ]);
        let markup = text.markup();
        assert_eq!(
            markup,
            "{namechar 3 0}、{name 1}{spacing -2}\\{\\\\\"{raw 0x00ff}"
        );
        assert_eq!(Text::from_markup(&markup), Ok(text.clone()));
        assert_eq!(text.name_tags(), ["{name 1}", "{namechar 3 0}"]);
        assert_eq!(Text::from_markup("¡Hola!").unwrap().plain(), "¡Hola!");
        assert!(matches!(
            Text::from_markup("a{name"),
            Err(MarkupError::Unclosed { at: 1 })
        ));
        assert!(matches!(
            Text::from_markup("{nombre 1}"),
            Err(MarkupError::Tag { .. })
        ));
        assert!(matches!(
            Text::from_markup("{name 1 2}"),
            Err(MarkupError::Tag { .. })
        ));
        assert!(matches!(
            Text::from_markup("a\\b"),
            Err(MarkupError::Escape { at: 1 })
        ));
    }

    #[test]
    fn follows_control_flow() {
        let data = [
            0x03, 0x06, 0x43, 0x01, 0x00, // 0: jf 7, w1
            0x60, 0x02, // 5: set f2, 0
            0x00, // 7: end
            0xEE, 0xEE, // padding
        ];
        let script = Script::parse(&data).unwrap();
        let offsets: Vec<_> = script.instructions.iter().map(|i| i.offset).collect();
        assert_eq!(offsets, [0, 5, 7]);
        assert_eq!(script.code_end(), 8);
        assert_eq!(script.instructions[0].to_string(), "000000  jf 000007, w1");
    }

    #[test]
    fn subroutines_and_commands() {
        let name: Vec<u8> = b"BG"
            .iter()
            .enumerate()
            .map(|(i, &b)| b ^ (0x5A - i as u8))
            .collect();
        let mut data = vec![0x52, 7, 1, 0x02, 0x0A, 0x53, 7, 0xA2, 2];
        data.extend_from_slice(&name);
        data.push(0x00);
        let script = Script::parse(&data).unwrap();
        let text: Vec<String> = script.instructions.iter().map(|i| i.to_string()).collect();
        assert_eq!(
            text,
            [
                "000000  sub 7 (1), end 000005",
                "000004  ret",
                "000005  gosub 7",
                "000007  load_bg 'BG'",
                "00000b  end",
            ]
        );
    }

    #[test]
    fn rejects_bad_scripts() {
        assert_eq!(
            Script::parse(&[0x01, 0x7F]),
            Err(ScriptError::BadTarget {
                from: 0,
                target: 0x80
            })
        );
        assert_eq!(
            Script::parse(&[0x04, 0x44]),
            Err(ScriptError::Truncated { at: 0 })
        );
        // A jump into the middle of an instruction.
        assert!(matches!(
            Script::parse(&[0x02, 0x03, 0x44, 0x01, 0x00, 0x00]),
            Err(ScriptError::Overlap { .. })
        ));
        assert_eq!(
            Script::parse(&[0xD8]).unwrap().instructions[0].op,
            Op::Invalid(0xD8)
        );
    }
}
