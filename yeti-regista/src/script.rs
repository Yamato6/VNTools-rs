//! The scripts of `sn.bin`: Yeti LZSS around a pak of 353 entries, 352
//! scripts and a table of their tails.
//!
//! A script starts with a header whose first u32 is where its code starts
//! (4 in most scripts). The code is a run of instructions, one opcode byte
//! and its little-endian arguments, and ends with `0x05` (return); then come
//! 16 bytes of tail and zeros up to a multiple of 16. Each opcode has a fixed
//! layout, so a script is walked from start to end without knowing what the
//! opcodes do. Fields that hold addresses (jump targets, and the entry points
//! some headers list) are moved when a text changes size.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;

use thiserror::Error;

use crate::pak;

/// Bytes of tail after a script's code.
pub const TRAILER: usize = 16;
/// Scripts are padded with zeros to a multiple of this.
pub const ALIGN: usize = 16;
/// Opcode that ends a script's code (return).
pub const OP_RETURN: u8 = 0x05;
/// Opcode of a switch: `u16, u16 n`, then n × `u16, u32 target`.
pub const OP_SWITCH: u8 = 0x0E;
/// Opcode of a voice: `u16, u16 v`, then 0 more bytes, or 1 when `v` is
/// `0xFFFF`.
pub const OP_VOICE: u8 = 0x44;
/// Opcode of a speaker's name: `u16 k`, 2 more bytes unless `k` is `0x0D`,
/// then the name.
pub const OP_NAME: u8 = 0x47;

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum ScriptError {
    #[error("not a sn.bin script pak")]
    NotASnBin,
    #[error("not a script")]
    NotAScript,
    #[error("unknown opcode {op:#04X} at {addr:#X}")]
    UnknownOpcode { op: u8, addr: usize },
    #[error("instruction {op:#04X} at {addr:#X} runs past the end of the script")]
    Truncated { op: u8, addr: usize },
    #[error("the end of the code was not found")]
    NoEnd,
    #[error("a jump points to {target:#X}, which is not the start of an instruction")]
    BadTarget { target: u32 },
    #[error("the script grew past 4 GiB")]
    TooLarge,
}

/// What a field holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    /// u32 absolute target of a jump (0: none).
    Jump,
    /// Text of a message.
    Message,
    /// Speaker's name.
    Name,
    /// Text of a choice.
    Choice,
    /// A string the player does not read as text (opcode `0x85`).
    Str,
}

impl FieldKind {
    /// A string the player reads (message, name, choice).
    pub fn is_text(self) -> bool {
        matches!(
            self,
            FieldKind::Message | FieldKind::Name | FieldKind::Choice
        )
    }
}

/// One field of an instruction that is not a plain number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub kind: FieldKind,
    /// Offset in the script.
    pub pos: usize,
    /// Size in bytes, the terminating NUL of a string included.
    pub size: usize,
    /// The target of a jump; 0 for strings.
    pub value: u32,
}

/// One instruction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Instr {
    pub addr: usize,
    pub op: u8,
    /// Offset just past the instruction.
    pub end: usize,
    pub fields: Vec<Field>,
}

/// The argument bytes after the opcode, for opcodes of a fixed size.
fn fixed_size(op: u8) -> Option<usize> {
    Some(match op {
        0x00 | 0x05 | 0x1B | 0x1C | 0x2A | 0x2B | 0x2E | 0x33 | 0x37 | 0x59 | 0x5A | 0x5F
        | 0x70 | 0x87 | 0x8D | 0xFF => 0,
        0x2C | 0x2F | 0x3B | 0x3C | 0x48 | 0x4A | 0x53 | 0x66 | 0x69 | 0x6B | 0x82 | 0x84
        | 0x8A => 2,
        0x36 => 3,
        0x02
        | 0x04
        | 0x10..=0x18
        | 0x1A
        | 0x22
        | 0x25
        | 0x2D
        | 0x39
        | 0x3A
        | 0x43
        | 0x49
        | 0x4B
        | 0x4F
        | 0x56
        | 0x6A
        | 0x6E
        | 0x72
        | 0x75
        | 0x7B
        | 0x80
        | 0x83
        | 0x8B => 4,
        0x1D | 0x20 | 0x21 | 0x24 | 0x4C | 0x51 | 0x6F | 0x71 | 0x74 | 0x81 | 0x8F => 6,
        0x19 | 0x23 | 0x42 => 8,
        0x1E | 0x30 | 0x34 | 0x68 | 0x8E => 10,
        0x1F | 0x8C => 12,
        0x6C => 16,
        _ => return None,
    })
}

/// Bytes before the u32 target, for the jump opcodes.
fn jump_skip(op: u8) -> Option<usize> {
    match op {
        0x01 | 0x03 => Some(0),
        0x0C | 0x0D => Some(2),
        0x06..=0x0B => Some(4),
        _ => None,
    }
}

/// Bytes before the string and its kind, for the opcodes that end with one.
fn string_op(op: u8) -> Option<(usize, FieldKind)> {
    match op {
        0x45 | 0x86 => Some((4, FieldKind::Message)),
        0x85 => Some((4, FieldKind::Str)),
        0x90 => Some((2, FieldKind::Name)),
        _ => None,
    }
}

fn u16_at(d: &[u8], q: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        d.get(q..q.checked_add(2)?)?.try_into().ok()?,
    ))
}

fn u32_at(d: &[u8], q: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        d.get(q..q.checked_add(4)?)?.try_into().ok()?,
    ))
}

fn is_known(op: u8) -> bool {
    fixed_size(op).is_some()
        || jump_skip(op).is_some()
        || string_op(op).is_some()
        || matches!(op, OP_NAME | OP_VOICE | OP_SWITCH | 0x31 | 0x32)
}

fn push_jump(d: &[u8], q: usize, fields: &mut Vec<Field>) -> Option<usize> {
    let value = u32_at(d, q)?;
    fields.push(Field {
        kind: FieldKind::Jump,
        pos: q,
        size: 4,
        value,
    });
    Some(q + 4)
}

fn push_string(d: &[u8], q: usize, kind: FieldKind, fields: &mut Vec<Field>) -> Option<usize> {
    let len = d.get(q..)?.iter().position(|&b| b == 0)?;
    fields.push(Field {
        kind,
        pos: q,
        size: len + 1,
        value: 0,
    });
    Some(q + len + 1)
}

/// The end of the arguments of a known opcode whose arguments start at
/// `q`; `None` when they run past the data.
fn arguments(d: &[u8], op: u8, mut q: usize, fields: &mut Vec<Field>) -> Option<usize> {
    if let Some(size) = fixed_size(op) {
        Some(q + size)
    } else if let Some(skip) = jump_skip(op) {
        push_jump(d, q + skip, fields)
    } else if let Some((skip, kind)) = string_op(op) {
        push_string(d, q + skip, kind, fields)
    } else if op == OP_NAME {
        let skip = if u16_at(d, q)? == 0x0D { 2 } else { 4 };
        push_string(d, q + skip, FieldKind::Name, fields)
    } else if op == OP_VOICE {
        Some(q + if u16_at(d, q + 2)? == 0xFFFF { 5 } else { 4 })
    } else if op == OP_SWITCH {
        let count = u16_at(d, q + 2)?;
        q += 4;
        for _ in 0..count {
            q = push_jump(d, q + 2, fields)?;
        }
        Some(q)
    } else {
        // 0x31, 0x32: u8, u8, u8 n, 3 bytes, n × (6 bytes, u32 target, text).
        let count = *d.get(q + 2)?;
        q += 6;
        for _ in 0..count {
            q = push_jump(d, q + 6, fields)?;
            q = push_string(d, q, FieldKind::Choice, fields)?;
        }
        Some(q)
    }
}

/// Reads the instruction at `p`.
fn parse_instr(d: &[u8], p: usize) -> Result<Instr, ScriptError> {
    let op = d[p];
    if !is_known(op) {
        return Err(ScriptError::UnknownOpcode { op, addr: p });
    }
    let mut fields = Vec::new();
    match arguments(d, op, p + 1, &mut fields) {
        Some(end) if end <= d.len() => Ok(Instr {
            addr: p,
            op,
            end,
            fields,
        }),
        _ => Err(ScriptError::Truncated { op, addr: p }),
    }
}

/// A parsed script.
#[derive(Clone, Debug)]
pub struct Script {
    data: Vec<u8>,
    code_start: usize,
    code_end: usize,
    instrs: Vec<Instr>,
    entries: Vec<usize>,
}

impl Script {
    /// Parses a script. Its code ends with `0x05`, the 16-byte tail and
    /// zeros up to a multiple of 16; since some scripts end with `05 05`
    /// and a tail may start with `05`, `trailer` (the script's row of the
    /// tail table, see [`trailers`]) settles where. Without it the code
    /// ends as late as it can.
    pub fn parse(data: &[u8], trailer: Option<&[u8]>) -> Result<Script, ScriptError> {
        let len = data.len();
        if len < 4 + TRAILER || len % ALIGN != 0 {
            return Err(ScriptError::NotAScript);
        }
        let start = u32_at(data, 0).unwrap() as usize;
        if !(4..len).contains(&start) {
            return Err(ScriptError::NotAScript);
        }
        let ends: HashSet<usize> = (start.max(len - TRAILER - ALIGN + 1)..=len - TRAILER)
            .filter(|&e| {
                data[e + TRAILER..].iter().all(|&b| b == 0)
                    && trailer.is_none_or(|t| data[e..e + TRAILER] == *t)
            })
            .collect();
        let mut instrs: Vec<Instr> = Vec::new();
        let mut found = None;
        let mut p = start;
        let at_end = |p: usize, instrs: &[Instr]| {
            ends.contains(&p) && instrs.last().is_some_and(|i| i.op == OP_RETURN)
        };
        while p < len - TRAILER {
            if at_end(p, &instrs) {
                found = Some((p, instrs.len()));
            }
            match parse_instr(data, p) {
                Ok(ins) => {
                    p = ins.end;
                    instrs.push(ins);
                }
                Err(_) if found.is_some() => break,
                Err(e) => return Err(e),
            }
        }
        if at_end(p, &instrs) {
            found = Some((p, instrs.len()));
        }
        let (code_end, count) = found.ok_or(ScriptError::NoEnd)?;
        instrs.truncate(count);
        let entries = header_entries(data, start, &instrs);
        Ok(Script {
            data: data.to_vec(),
            code_start: start,
            code_end,
            instrs,
            entries,
        })
    }

    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// Where the code starts (the header's first u32).
    pub fn code_start(&self) -> usize {
        self.code_start
    }

    /// Where the code ends and the tail starts.
    pub fn code_end(&self) -> usize {
        self.code_end
    }

    pub fn instrs(&self) -> &[Instr] {
        &self.instrs
    }

    /// The offsets of the header's u32 entry points into the code (see
    /// [`header_entries`]).
    pub fn entries(&self) -> &[usize] {
        &self.entries
    }

    /// The 16 bytes of tail after the code.
    pub fn tail(&self) -> &[u8] {
        &self.data[self.code_end..self.code_end + TRAILER]
    }

    /// The bytes of a string field, without its NUL.
    pub fn bytes(&self, field: &Field) -> &[u8] {
        &self.data[field.pos..field.pos + field.size - 1]
    }

    /// Every text field the player reads (messages, names, choices), in
    /// file order.
    pub fn texts(&self) -> impl Iterator<Item = &Field> {
        self.instrs
            .iter()
            .flat_map(|i| &i.fields)
            .filter(|f| f.kind.is_text())
    }

    /// A readable listing, the Python VNTools' `--listing`: the code start,
    /// one instruction per line (`op_XX`, raw argument bytes in hex,
    /// `label_XXXXX` for targets, strings decoded and quoted, ` | ` between
    /// them), `label_XXXXX:` before each instruction a jump leads to, and
    /// the tail.
    pub fn listing(&self) -> String {
        let labels: HashMap<u32, String> = self
            .instrs
            .iter()
            .flat_map(|i| &i.fields)
            .filter(|f| f.kind == FieldKind::Jump && f.value != 0)
            .map(|f| (f.value, format!("label_{:05X}", f.value)))
            .collect();
        let d = &self.data;
        let mut out = format!("# code start: 0x{:X}\n", self.code_start);
        for ins in &self.instrs {
            if let Some(label) = u32::try_from(ins.addr).ok().and_then(|a| labels.get(&a)) {
                let _ = writeln!(out, "{label}:");
            }
            let mut parts = Vec::new();
            let mut p = ins.addr + 1;
            for f in &ins.fields {
                if p < f.pos {
                    parts.push(hex(&d[p..f.pos]));
                }
                if f.kind == FieldKind::Jump {
                    parts.push(labels.get(&f.value).map_or("0".into(), Clone::clone));
                } else {
                    let text = escape_text(&decode_text(self.bytes(f)));
                    parts.push(format!("\"{}\"", text.replace('"', "\\\"")));
                }
                p = f.pos + f.size;
            }
            if p < ins.end {
                parts.push(hex(&d[p..ins.end]));
            }
            let _ = writeln!(
                out,
                "  {:05X}  op_{:02X} {}",
                ins.addr,
                ins.op,
                parts.join(" | ")
            );
        }
        let _ = writeln!(out, "# tail: {}", hex(self.tail()));
        out
    }

    /// Rebuilds the script with some text fields replaced, keyed by the
    /// field's offset, each value the new bytes without the NUL. Jump
    /// targets and the header's entry points move to where their
    /// instructions end up; the header and the tail are kept and the
    /// script is padded again to a multiple of 16. Returns the script and
    /// how many addresses changed.
    pub fn rebuild(
        &self,
        replacements: &BTreeMap<usize, Vec<u8>>,
    ) -> Result<(Vec<u8>, usize), ScriptError> {
        let d = &self.data;
        let mut out = d[..self.code_start].to_vec();
        let mut moved: HashMap<u32, usize> = HashMap::with_capacity(self.instrs.len() + 1);
        let mut patches: Vec<(usize, u32)> = self
            .entries
            .iter()
            .map(|&q| (q, u32_at(d, q).unwrap()))
            .collect();
        for ins in &self.instrs {
            moved.insert(ins.addr as u32, out.len());
            let mut p = ins.addr;
            for f in &ins.fields {
                out.extend_from_slice(&d[p..f.pos]);
                match replacements.get(&f.pos) {
                    Some(new) if f.kind.is_text() => {
                        out.extend_from_slice(new);
                        out.push(0);
                    }
                    _ => {
                        if f.kind == FieldKind::Jump && f.value != 0 {
                            patches.push((out.len(), f.value));
                        }
                        out.extend_from_slice(&d[f.pos..f.pos + f.size]);
                    }
                }
                p = f.pos + f.size;
            }
            out.extend_from_slice(&d[p..ins.end]);
        }
        moved.insert(self.code_end as u32, out.len());
        out.extend_from_slice(self.tail());
        out.resize(out.len().next_multiple_of(ALIGN), 0);
        if u32::try_from(out.len()).is_err() {
            return Err(ScriptError::TooLarge);
        }
        let mut relocated = 0;
        for (offset, target) in patches {
            let new = *moved
                .get(&target)
                .ok_or(ScriptError::BadTarget { target })? as u32;
            if new != target {
                relocated += 1;
            }
            out[offset..offset + 4].copy_from_slice(&new.to_le_bytes());
        }
        Ok((out, relocated))
    }
}

/// The entry points a script's header lists: from offset 4, the u32 words
/// before the code that are either below the code start (they point into
/// the header itself, which holds code of its own in a few scripts, and do
/// not move) or the start of an instruction of the code. The first word
/// that is neither ends the list. Returns the offsets of the words that
/// point into the code: they move with it on rebuild. In the game they
/// always follow a `0x05` or a jump, as entry points do.
pub fn header_entries(data: &[u8], code_start: usize, instrs: &[Instr]) -> Vec<usize> {
    let starts: HashSet<usize> = instrs.iter().map(|i| i.addr).collect();
    let mut entries = Vec::new();
    let mut q = 4;
    while q + 4 <= code_start {
        let word = u32_at(data, q).unwrap() as usize;
        if starts.contains(&word) {
            entries.push(q);
        } else if word >= code_start {
            break;
        }
        q += 4;
    }
    entries
}

/// The scripts of a decompressed `sn.bin` (the last one is the tail table,
/// not a script).
pub fn read_sn(data: &[u8]) -> Result<Vec<&[u8]>, ScriptError> {
    if !pak::is_pak(data) {
        return Err(ScriptError::NotASnBin);
    }
    Ok(pak::entries(data))
}

/// The inverse of [`read_sn`], before Yeti LZSS: the table (offset, size,
/// 0, 0 per script) and the scripts one after another, as the Python
/// VNTools writes it and as the shipped file is laid out.
pub fn build_sn(scripts: &[&[u8]]) -> Result<Vec<u8>, ScriptError> {
    let mut out = vec![0u8; 16 * scripts.len()];
    for (i, s) in scripts.iter().enumerate() {
        let offset = u32::try_from(out.len()).map_err(|_| ScriptError::TooLarge)?;
        let size = u32::try_from(s.len()).map_err(|_| ScriptError::TooLarge)?;
        out[16 * i..16 * i + 4].copy_from_slice(&offset.to_le_bytes());
        out[16 * i + 4..16 * i + 8].copy_from_slice(&size.to_le_bytes());
        out.extend_from_slice(s);
    }
    u32::try_from(out.len()).map_err(|_| ScriptError::TooLarge)?;
    Ok(out)
}

/// The tail of each script, from the tail table (the last entry of
/// `sn.bin`): row `i` is script `i`'s 16 bytes.
pub fn trailers<'a>(scripts: &[&'a [u8]]) -> Vec<Option<&'a [u8]>> {
    let Some(table) = scripts.last() else {
        return Vec::new();
    };
    (0..scripts.len())
        .map(|i| table.get(TRAILER * i..TRAILER * (i + 1)))
        .collect()
}

/// Decodes the bytes of a string from Shift-JIS.
pub fn decode_text(raw: &[u8]) -> String {
    encoding_rs::SHIFT_JIS
        .decode_without_bom_handling(raw)
        .0
        .into_owned()
}

/// Escapes `\`, line feeds and carriage returns so a text fits on one line.
pub fn escape_text(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 3);
    for (i, b) in bytes.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        let _ = write!(out, "{b:02x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Header (code at 8, entry point 0x22), message, jump to the name,
    /// switch, two returns, name, choice back to the jump, return, a tail
    /// that starts with 05.
    const TAIL: [u8; TRAILER] = [
        5, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 1,
    ];

    fn sample() -> Vec<u8> {
        let mut d = vec![8, 0, 0, 0, 0x22, 0, 0, 0];
        d.extend_from_slice(&[0x45, 1, 2, 3, 4]); // 0x08
        d.extend_from_slice(b"ab\0");
        d.extend_from_slice(&[0x01, 0x22, 0, 0, 0]); // 0x10
        d.extend_from_slice(&[0x0E, 9, 9, 1, 0, 7, 7, 0x22, 0, 0, 0]); // 0x15 switch
        d.extend_from_slice(&[0x05, 0x05]); // 0x20
        d.extend_from_slice(&[0x47, 0x0D, 0]); // 0x22 name
        d.extend_from_slice(b"N\0");
        d.extend_from_slice(&[0x31, 1, 2, 1, 0, 0, 0]); // 0x27 choice
        d.extend_from_slice(&[0; 6]);
        d.extend_from_slice(&[0x10, 0, 0, 0]);
        d.extend_from_slice(b"yes\0");
        d.push(OP_RETURN); // 0x3C
        d.extend_from_slice(&TAIL);
        d.resize(d.len().next_multiple_of(ALIGN), 0);
        d
    }

    #[test]
    fn parses_fields_and_entries() {
        let d = sample();
        let s = Script::parse(&d, Some(&TAIL)).unwrap();
        assert_eq!(s.code_start(), 8);
        assert_eq!(s.code_end(), 0x3D);
        assert_eq!(s.entries(), [4]);
        let kinds: Vec<FieldKind> = s
            .instrs()
            .iter()
            .flat_map(|i| &i.fields)
            .map(|f| f.kind)
            .collect();
        use FieldKind::*;
        assert_eq!(kinds, [Message, Jump, Jump, Name, Jump, Choice]);
        assert_eq!(
            s.texts().map(|f| s.bytes(f)).collect::<Vec<_>>(),
            [&b"ab"[..], b"N", b"yes"]
        );
        assert_eq!(s.instrs().last().unwrap().op, OP_RETURN);
        assert_eq!(s.tail(), TAIL);
    }

    #[test]
    fn the_tail_table_settles_where_the_code_ends() {
        let d = sample();
        // Without it the code ends as late as it can: the tail's first 05
        // reads as one more return.
        let late = Script::parse(&d, None).unwrap();
        assert_eq!(late.code_end(), 0x3E);
        let early = Script::parse(&d, Some(&TAIL)).unwrap();
        assert_eq!(early.instrs().len(), late.instrs().len() - 1);
    }

    #[test]
    fn rebuild_moves_jumps_and_entries() {
        let d = sample();
        let s = Script::parse(&d, Some(&TAIL)).unwrap();
        assert_eq!(s.rebuild(&BTreeMap::new()).unwrap(), (d.clone(), 0));
        let first = s.texts().next().unwrap().pos;
        let replacements = BTreeMap::from([(first, b"abcd".to_vec())]);
        let (out, relocated) = s.rebuild(&replacements).unwrap();
        assert_eq!(relocated, 4); // entry, jump, switch, choice target
        let again = Script::parse(&out, Some(&TAIL)).unwrap();
        assert_eq!(again.bytes(again.texts().next().unwrap()), b"abcd");
        assert_eq!(u32_at(&out, 4), Some(0x24));
        let targets: Vec<u32> = again
            .instrs()
            .iter()
            .flat_map(|i| &i.fields)
            .filter(|f| f.kind == FieldKind::Jump)
            .map(|f| f.value)
            .collect();
        assert_eq!(targets, [0x24, 0x24, 0x12]);
        assert_eq!(out.len() % ALIGN, 0);
    }

    #[test]
    fn listing_matches_the_python_layout() {
        let s = Script::parse(&sample(), Some(&TAIL)).unwrap();
        let listing = s.listing();
        let lines: Vec<&str> = listing.lines().collect();
        assert_eq!(lines[0], "# code start: 0x8");
        assert_eq!(lines[1], "  00008  op_45 01 02 03 04 | \"ab\"");
        assert_eq!(lines[2], "label_00010:");
        assert_eq!(lines[3], "  00010  op_01 label_00022");
        assert_eq!(lines[4], "  00015  op_0E 09 09 01 00 07 07 | label_00022");
        assert_eq!(lines[5], "  00020  op_05 ");
        assert!(lines.contains(&"label_00022:"));
        assert!(lines.contains(
            &"  00027  op_31 01 02 01 00 00 00 00 00 00 00 00 00 | label_00010 | \"yes\""
        ));
        assert_eq!(
            *lines.last().unwrap(),
            "# tail: 05 aa aa aa aa aa aa aa aa aa aa aa aa aa aa 01"
        );
    }

    #[test]
    fn bad_scripts_are_errors() {
        assert_eq!(
            Script::parse(&[0; 15], None).unwrap_err(),
            ScriptError::NotAScript
        );
        let mut d = sample();
        d[8] = 0xFE;
        assert_eq!(
            Script::parse(&d, None).unwrap_err(),
            ScriptError::UnknownOpcode { op: 0xFE, addr: 8 }
        );
        let mut d = sample();
        d[0x11] = 0x23; // the jump lands inside an instruction
        let s = Script::parse(&d, None).unwrap();
        let replacements = BTreeMap::from([(s.texts().next().unwrap().pos, b"abc".to_vec())]);
        assert_eq!(
            s.rebuild(&replacements).unwrap_err(),
            ScriptError::BadTarget { target: 0x23 }
        );
    }

    #[test]
    fn sn_bin_round_trips() {
        let a = sample();
        let b = vec![1u8; 32];
        let data = build_sn(&[&a, &b]).unwrap();
        assert_eq!(read_sn(&data).unwrap(), [&a[..], &b[..]]);
        assert_eq!(trailers(&[&a, &b]), [Some(&b[..16]), Some(&b[16..])]);
        assert_eq!(read_sn(&[0; 8]).unwrap_err(), ScriptError::NotASnBin);
    }
}
