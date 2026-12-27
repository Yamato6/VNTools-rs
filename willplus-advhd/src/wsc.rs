//! `.wsc` scripts (the `WSC` members of `Rio.arc`).
//!
//! Every byte is rotated left by two bits; once decrypted a script is a run
//! of instructions, one opcode byte and its little-endian arguments, ended by
//! `0xFF` and a short tail. Each opcode has a fixed layout (see [`layout`]),
//! so a script is walked from start to end without knowing what the opcodes
//! do. Two kinds of fields hold addresses and must be relocated when a text
//! changes size: the absolute target of `0x06` (jump) and the size of the
//! block `0x01` (if) skips.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;

use thiserror::Error;

/// Opcode of a conditional block: `u8, u16, u16, u32 block size, u8`.
pub const OP_IF: u8 = 0x01;
/// Opcode of a choice menu.
pub const OP_CHOICE: u8 = 0x02;
/// Opcode of an absolute jump: `u32 target, u8`.
pub const OP_JUMP: u8 = 0x06;
/// Opcode of a message: `u16 id, u8, u8, text`.
pub const OP_MESSAGE: u8 = 0x41;
/// Opcode of a message with the speaker's name: `u16 id, u8, u8, u8, name, text`.
pub const OP_NAMED_MESSAGE: u8 = 0x42;
/// Opcode of a scene title.
pub const OP_TITLE: u8 = 0xE0;
/// Opcode that ends the script; the bytes after it are its tail.
pub const OP_END: u8 = 0xFF;
/// Bytes after the text of each choice.
pub const CHOICE_TAIL: usize = 11;

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum WscError {
    #[error("unknown opcode {op:#04X} at {addr:#X}")]
    UnknownOpcode { op: u8, addr: usize },
    #[error("instruction {op:#04X} at {addr:#X} runs past the end of the script")]
    Truncated { op: u8, addr: usize },
    #[error("instruction {op:#04X} at {addr:#X} has a string with no terminating NUL")]
    UnterminatedString { op: u8, addr: usize },
    #[error("the script does not end with 0xFF")]
    NoEnd,
    #[error(
        "the jump at {addr:#X} points to {target:#X}, which is not the start of an instruction"
    )]
    BadTarget { addr: usize, target: u64 },
    #[error("the script grew past 4 GiB")]
    TooLarge,
}

/// Decrypts a script as stored in the pack (rotates each byte right by 2).
pub fn decrypt(data: &[u8]) -> Vec<u8> {
    data.iter().map(|b| b.rotate_right(2)).collect()
}

/// Encrypts a script for the pack (rotates each byte left by 2).
pub fn encrypt(data: &[u8]) -> Vec<u8> {
    data.iter().map(|b| b.rotate_left(2)).collect()
}

/// The argument layout of an opcode, one letter per field:
/// `B`, `H`, `I` integers of 1, 2 and 4 bytes; `s` a NUL-terminated string
/// that is not shown to the player (file names); `m` message, `n` speaker's
/// name, `t` scene title; `J` u32 absolute target; `K` u32 size of the block
/// that follows; `C` a choice menu (`u16 n`, then n × `u16 id, text, 11
/// bytes`); `E` end of the script. Found by walking all 324 scripts of
/// CROSS†CHANNEL: each is read to its end and every jump lands on an
/// instruction.
pub fn layout(op: u8) -> Option<&'static str> {
    Some(match op {
        0x01 => "BHHKB",
        0x02 => "C",
        0x03 => "BHI",
        0x04 => "",
        0x06 => "JB",
        0x07 | 0x09 | 0x50 | 0x54 => "s",
        0x0A | 0x55 | 0x83 | 0x89 | 0x8B | 0x8D | 0x8E | 0xAB | 0xE2 => "B",
        0x0B => "HBH",
        0x0D => "HBI",
        0x21 => "HBBHIs",
        0x22 | 0x45 | 0x4F => "BHB",
        0x23 => "BHIBBs",
        0x25 => "BBBHHIs",
        0x26 | 0x47 | 0x52 | 0x69 | 0x74 | 0x85 | 0xB3 | 0xBD | 0xE4 => "H",
        0x41 => "HBBm",
        0x42 => "HBBBnm",
        0x43 => "HIs",
        0x46 => "BIIs",
        0x48 => "BIIHs",
        0x49 | 0xB8 | 0xB9 => "BH",
        0x4A => "BHHB",
        0x4D => "BHIIH",
        0x51 | 0x65 => "HHB",
        0x61 => "Bs",
        0x64 => "BHHHB",
        0x66 => "BHHHBHIII",
        0x67 => "HHI",
        0x68 => "HHHHB",
        0x72 => "HI",
        0x82 | 0x8C => "HB",
        0xA1 => "BHI",
        0xB2 => "Hs",
        0xB4 => "IIHH",
        0xE0 => "t",
        0xFF => "E",
        _ => return None,
    })
}

/// What a field holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    U8,
    U16,
    U32,
    /// A string the player never sees (a file name).
    Str,
    /// Text of a message.
    Message,
    /// Speaker's name.
    Name,
    /// Scene title.
    Title,
    /// Text of a choice.
    Choice,
    /// u32 absolute target of a jump.
    Jump,
    /// u32 size of the block that follows the instruction.
    Block,
}

impl FieldKind {
    /// A string the player reads (message, name, title, choice).
    pub fn is_text(self) -> bool {
        matches!(
            self,
            FieldKind::Message | FieldKind::Name | FieldKind::Title | FieldKind::Choice
        )
    }

    /// Any NUL-terminated string.
    pub fn is_string(self) -> bool {
        self == FieldKind::Str || self.is_text()
    }

    /// A field that holds an address and is relocated on rebuild.
    pub fn is_address(self) -> bool {
        matches!(self, FieldKind::Jump | FieldKind::Block)
    }
}

/// One argument of an instruction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub kind: FieldKind,
    /// Offset in the decrypted script.
    pub pos: usize,
    /// Size in bytes, the terminating NUL of a string included.
    pub size: usize,
    /// The value of an integer or address field; 0 for strings.
    pub value: u32,
}

/// One instruction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Instr {
    pub addr: usize,
    pub op: u8,
    /// Offset just past the instruction (the end of the script for `0xFF`).
    pub end: usize,
    pub fields: Vec<Field>,
}

impl Instr {
    /// Where an address field leads: the target of a jump, or the end of
    /// the block an `if` skips.
    pub fn target(&self, field: &Field) -> u64 {
        match field.kind {
            FieldKind::Block => self.end as u64 + u64::from(field.value),
            _ => u64::from(field.value),
        }
    }

    /// The name used in listings.
    pub fn name(&self) -> String {
        match self.op {
            OP_IF => "if".into(),
            OP_JUMP => "jmp".into(),
            OP_MESSAGE => "msg".into(),
            OP_NAMED_MESSAGE => "msgname".into(),
            OP_CHOICE => "choice".into(),
            OP_TITLE => "title".into(),
            op => format!("op_{op:02X}"),
        }
    }
}

/// A decrypted, parsed script.
#[derive(Clone, Debug)]
pub struct Script {
    data: Vec<u8>,
    instrs: Vec<Instr>,
}

impl Script {
    /// Parses a script as stored in the pack.
    pub fn from_encrypted(data: &[u8]) -> Result<Self, WscError> {
        Self::parse(decrypt(data))
    }

    /// Parses a decrypted script.
    pub fn parse(data: Vec<u8>) -> Result<Self, WscError> {
        let instrs = parse_instrs(&data)?;
        Ok(Script { data, instrs })
    }

    /// The decrypted bytes.
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    pub fn instrs(&self) -> &[Instr] {
        &self.instrs
    }

    /// The bytes of a string field, without its NUL.
    pub fn bytes(&self, field: &Field) -> &[u8] {
        &self.data[field.pos..field.pos + field.size - 1]
    }

    /// The bytes after the final `0xFF`.
    pub fn tail(&self) -> &[u8] {
        let end = self.instrs.last().map_or(0, |i| i.addr);
        &self.data[(end + 1).min(self.data.len())..]
    }

    /// Every text field the player reads (messages, names, titles,
    /// choices), in file order.
    pub fn texts(&self) -> impl Iterator<Item = &Field> {
        self.instrs
            .iter()
            .flat_map(|i| &i.fields)
            .filter(|f| f.kind.is_text())
    }

    /// A readable listing: one instruction per line, `label_XXXXX:` before
    /// each instruction a jump or block leads to, strings decoded from
    /// Shift-JIS and quoted. `map` changes the text fields before they are
    /// shown (for a character table); strings that are not text are shown
    /// as they are.
    pub fn listing(&self, map: impl Fn(String) -> String) -> String {
        let mut labels: HashMap<u64, String> = HashMap::new();
        for ins in &self.instrs {
            for f in ins.fields.iter().filter(|f| f.kind.is_address()) {
                let target = ins.target(f);
                labels
                    .entry(target)
                    .or_insert_with(|| format!("label_{target:05X}"));
            }
        }
        let mut out = String::new();
        for ins in &self.instrs {
            if let Some(label) = labels.get(&(ins.addr as u64)) {
                let _ = writeln!(out, "{label}:");
            }
            if ins.op == OP_END {
                let tail: Vec<String> = self.tail().iter().map(|b| format!("{b:02x}")).collect();
                let _ = writeln!(out, "  {:05X}  end  ; tail: {}", ins.addr, tail.join(" "));
                break;
            }
            let args: Vec<String> = ins
                .fields
                .iter()
                .map(|f| {
                    if f.kind.is_address() {
                        labels[&ins.target(f)].clone()
                    } else if f.kind.is_string() {
                        let mut text = decode_text(self.bytes(f));
                        if f.kind.is_text() {
                            text = map(text);
                        }
                        format!("\"{}\"", escape_text(&text).replace('"', "\\\""))
                    } else {
                        f.value.to_string()
                    }
                })
                .collect();
            let _ = writeln!(
                out,
                "  {:05X}  {} {}",
                ins.addr,
                ins.name(),
                args.join(", ")
            );
        }
        out
    }

    /// Rebuilds the decrypted script with some text fields replaced, keyed
    /// by the field's offset, each value the new bytes without the NUL.
    /// Jump targets and block sizes are moved to where their instructions
    /// end up. Returns the script and how many address fields changed.
    pub fn rebuild(
        &self,
        replacements: &BTreeMap<usize, Vec<u8>>,
    ) -> Result<(Vec<u8>, usize), WscError> {
        let data = &self.data;
        let mut out = Vec::with_capacity(data.len());
        let mut moved: HashMap<u64, usize> = HashMap::with_capacity(self.instrs.len() + 1);
        let mut patches = Vec::new();
        for ins in &self.instrs {
            moved.insert(ins.addr as u64, out.len());
            let mut p = ins.addr;
            for f in &ins.fields {
                if f.kind.is_text() {
                    out.extend_from_slice(&data[p..f.pos]);
                    match replacements.get(&f.pos) {
                        Some(new) => {
                            out.extend_from_slice(new);
                            out.push(0);
                        }
                        None => out.extend_from_slice(&data[f.pos..f.pos + f.size]),
                    }
                    p = f.pos + f.size;
                } else if f.kind.is_address() {
                    out.extend_from_slice(&data[p..f.pos]);
                    patches.push((out.len(), ins, f));
                    out.extend_from_slice(&data[f.pos..f.pos + 4]);
                    p = f.pos + 4;
                }
            }
            out.extend_from_slice(&data[p..ins.end]);
        }
        moved.insert(data.len() as u64, out.len());
        if u32::try_from(out.len()).is_err() {
            return Err(WscError::TooLarge);
        }

        let mut relocated = 0;
        for (offset, ins, f) in patches {
            let target = ins.target(f);
            let bad = || WscError::BadTarget {
                addr: ins.addr,
                target,
            };
            let new_target = *moved.get(&target).ok_or_else(bad)?;
            let new = match f.kind {
                FieldKind::Block => new_target - moved[&(ins.end as u64)],
                _ => new_target,
            } as u32;
            if new != f.value {
                relocated += 1;
            }
            out[offset..offset + 4].copy_from_slice(&new.to_le_bytes());
        }
        Ok((out, relocated))
    }
}

fn parse_instrs(data: &[u8]) -> Result<Vec<Instr>, WscError> {
    let n = data.len();
    let mut instrs = Vec::new();
    let mut p = 0;
    while p < n {
        let op = data[p];
        let fmt = layout(op).ok_or(WscError::UnknownOpcode { op, addr: p })?;
        let truncated = WscError::Truncated { op, addr: p };
        let mut q = p + 1;
        let mut fields = Vec::new();
        let int = |q: usize, size: usize| -> Result<u32, WscError> {
            let bytes = data.get(q..q + size).ok_or(truncated.clone())?;
            Ok(bytes
                .iter()
                .rev()
                .fold(0u32, |acc, &b| (acc << 8) | u32::from(b)))
        };
        let string = |q: usize, kind: FieldKind| -> Result<Field, WscError> {
            let len = data
                .get(q..)
                .and_then(|rest| rest.iter().position(|&b| b == 0))
                .ok_or(WscError::UnterminatedString { op, addr: p })?;
            Ok(Field {
                kind,
                pos: q,
                size: len + 1,
                value: 0,
            })
        };
        for c in fmt.chars() {
            let (kind, size) = match c {
                'B' => (FieldKind::U8, 1),
                'H' => (FieldKind::U16, 2),
                'I' => (FieldKind::U32, 4),
                'J' => (FieldKind::Jump, 4),
                'K' => (FieldKind::Block, 4),
                's' | 'm' | 'n' | 't' => {
                    let kind = match c {
                        's' => FieldKind::Str,
                        'm' => FieldKind::Message,
                        'n' => FieldKind::Name,
                        _ => FieldKind::Title,
                    };
                    let field = string(q, kind)?;
                    q += field.size;
                    fields.push(field);
                    continue;
                }
                'C' => {
                    let count = int(q, 2)?;
                    fields.push(Field {
                        kind: FieldKind::U16,
                        pos: q,
                        size: 2,
                        value: count,
                    });
                    q += 2;
                    for _ in 0..count {
                        fields.push(Field {
                            kind: FieldKind::U16,
                            pos: q,
                            size: 2,
                            value: int(q, 2)?,
                        });
                        q += 2;
                        let field = string(q, FieldKind::Choice)?;
                        q += field.size + CHOICE_TAIL;
                        fields.push(field);
                    }
                    continue;
                }
                _ => {
                    // 'E': the rest of the script is the tail.
                    q = n;
                    continue;
                }
            };
            fields.push(Field {
                kind,
                pos: q,
                size,
                value: int(q, size)?,
            });
            q += size;
        }
        if q > n {
            return Err(truncated);
        }
        instrs.push(Instr {
            addr: p,
            op,
            end: q,
            fields,
        });
        p = q;
    }
    if instrs.last().is_none_or(|i| i.op != OP_END) {
        return Err(WscError::NoEnd);
    }
    Ok(instrs)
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

#[cfg(test)]
mod tests {
    use super::*;

    /// msg, if (skipping the jump), jmp back to 0, title, end + tail.
    fn sample() -> Vec<u8> {
        let mut d = vec![0x41, 0x01, 0x00, 0x00, 0x00];
        d.extend_from_slice(b"ab\0"); // 0x00..0x08
        d.extend_from_slice(&[0x01, 0, 0, 0, 0, 0, 6, 0, 0, 0, 0]); // 0x08..0x13, block 6
        d.extend_from_slice(&[0x06, 0, 0, 0, 0, 0]); // 0x13..0x19, jmp 0
        d.extend_from_slice(&[0xE0]);
        d.extend_from_slice(b"T\0"); // 0x19..0x1C
        d.extend_from_slice(&[0xFF, 1, 2, 3]);
        d
    }

    #[test]
    fn rotate_round_trip() {
        let all: Vec<u8> = (0..=255).collect();
        assert_eq!(decrypt(&encrypt(&all)), all);
        assert_eq!(encrypt(&[0x41]), [0x05]);
    }

    #[test]
    fn parse_and_list() {
        let script = Script::parse(sample()).unwrap();
        let ops: Vec<u8> = script.instrs().iter().map(|i| i.op).collect();
        assert_eq!(ops, [0x41, 0x01, 0x06, 0xE0, 0xFF]);
        assert_eq!(script.tail(), [1, 2, 3]);
        assert_eq!(script.texts().count(), 2);
        assert_eq!(
            script.listing(|t| t),
            "label_00000:\n  00000  msg 1, 0, 0, \"ab\"\n  00008  if 0, 0, 0, label_00019, 0\n  \
             00013  jmp label_00000, 0\nlabel_00019:\n  00019  title \"T\"\n  0001C  end  ; tail: 01 02 03\n"
        );
    }

    #[test]
    fn rebuild_relocates() {
        let script = Script::parse(sample()).unwrap();
        let (same, moved) = script.rebuild(&BTreeMap::new()).unwrap();
        assert_eq!((same, moved), (sample(), 0));

        // The message grows by 3: the jump to 0 stays, the block size stays
        // (the jump inside it keeps its size), the title moves.
        let (out, moved) = script
            .rebuild(&BTreeMap::from([(5, b"abcde".to_vec())]))
            .unwrap();
        assert_eq!(moved, 0);
        assert_eq!(out.len(), sample().len() + 3);
        let again = Script::parse(out).unwrap();
        assert_eq!(again.instrs()[3].addr, 0x1C);

        // A longer jump-only script: a jump past a growing message moves.
        let mut d = vec![0x06, 0x0B, 0, 0, 0, 0]; // jmp 0x0B
        d.extend_from_slice(&[0xE0]);
        d.extend_from_slice(b"abc\0"); // 0x06..0x0B
        d.push(0xFF);
        let script = Script::parse(d).unwrap();
        let (out, moved) = script
            .rebuild(&BTreeMap::from([(7, b"abcdef".to_vec())]))
            .unwrap();
        assert_eq!(moved, 1);
        assert_eq!(out[1..5], 0x0Eu32.to_le_bytes());
    }

    #[test]
    fn errors() {
        assert_eq!(
            Script::parse(vec![0x05]).unwrap_err(),
            WscError::UnknownOpcode { op: 5, addr: 0 }
        );
        assert_eq!(
            Script::parse(vec![0x06, 0]).unwrap_err(),
            WscError::Truncated { op: 6, addr: 0 }
        );
        assert_eq!(
            Script::parse(vec![0x07, b'a']).unwrap_err(),
            WscError::UnterminatedString { op: 7, addr: 0 }
        );
        assert_eq!(Script::parse(vec![0x04]).unwrap_err(), WscError::NoEnd);
        // Jump into the middle of an instruction.
        let script = Script::parse(vec![0x06, 1, 0, 0, 0, 0, 0xFF]).unwrap();
        assert_eq!(
            script.rebuild(&BTreeMap::new()).unwrap_err(),
            WscError::BadTarget { addr: 0, target: 1 }
        );
    }
}
