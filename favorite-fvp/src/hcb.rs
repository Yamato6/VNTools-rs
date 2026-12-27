//! `.hcb` scripts: the bytecode of the engine's stack machine and its
//! `sysdesc` (entry point, global counts, window title, syscall table).
//!
//! ```text
//! u32 sysdesc offset (the end of the code)
//! code: instructions, one opcode byte and its operand
//! sysdesc
//! ```
//!
//! Jumps, calls and the function pointers given to `ThreadStart` are
//! absolute addresses in the file, so a text that changes size moves the
//! code after it: [`Hcb::to_bytes`] relocates them.

use encoding_rs::SHIFT_JIS;
use thiserror::Error;

/// Highest opcode; a byte above it is kept as a one-byte [`Operand::Raw`].
pub const LAST_OPCODE: u8 = 0x27;
/// `initstack`: the first instruction of every function.
pub const OP_INITSTACK: u8 = 0x01;
/// `call`, absolute address of a function.
pub const OP_CALL: u8 = 0x02;
/// `syscall`, index in the sysdesc's syscall table.
pub const OP_SYSCALL: u8 = 0x03;
/// `jmp`, absolute address.
pub const OP_JMP: u8 = 0x06;
/// `jmpcond`, absolute address.
pub const OP_JMPCOND: u8 = 0x07;
/// `pushint` with a 32-bit operand.
pub const OP_PUSHINT32: u8 = 0x0A;
/// `pushfloat`, the bits of an f32.
pub const OP_PUSHFLOAT: u8 = 0x0D;
/// `pushstring`: length byte, then that many Shift-JIS bytes ending in NUL.
pub const OP_PUSHSTRING: u8 = 0x0E;
/// Longest `pushstring` payload, NUL included (its length is one byte).
pub const MAX_STRING: usize = 255;
/// The syscall whose second argument is a function address.
pub const THREAD_START: &str = "ThreadStart";

#[derive(Debug, Error, PartialEq, Eq)]
pub enum HcbError {
    #[error("file of {0} bytes is too small for an .hcb script")]
    TooSmall(usize),
    #[error("code ends at {code_end:#x}, outside the file of {len:#x} bytes")]
    BadCodeEnd { code_end: u32, len: usize },
    #[error("instruction at {addr:#x} runs past the end of the code")]
    Truncated { addr: u32 },
    #[error("string at {addr:#x} has {len} bytes, more than {MAX_STRING}")]
    StringTooLong { addr: u32, len: usize },
    #[error("instruction at {addr:#x} has the wrong operand for opcode {opcode:#04x}")]
    WrongOperand { addr: u32, opcode: u8 },
    #[error("{what} at {addr:#x} points to {target:#x}, which is not an instruction")]
    BadTarget {
        what: &'static str,
        addr: u32,
        target: u32,
    },
    #[error("the code would pass 4 GiB")]
    TooLarge,
    #[error("sysdesc: {0}")]
    Sysdesc(&'static str),
}

/// What follows an opcode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    None,
    /// An address (`call`, `jmp`, `jmpcond`) or a float's bits (`pushfloat`).
    X32,
    I32,
    I16,
    I8,
    I8I8,
    /// Length byte and bytes.
    String,
    /// Not an opcode: the byte alone.
    Raw,
}

/// Names as the Python VNTools writes them; meanings are in FORMATS.md.
const OPCODES: [(&str, Kind); LAST_OPCODE as usize + 1] = [
    ("nop", Kind::None),
    ("initstack", Kind::I8I8),
    ("call", Kind::X32),
    ("syscall", Kind::I16),
    ("ret", Kind::None),
    ("ret2", Kind::None),
    ("jmp", Kind::X32),
    ("jmpcond", Kind::X32),
    ("pushtrue", Kind::None),
    ("pushfalse", Kind::None),
    ("pushint", Kind::I32),
    ("pushint", Kind::I16),
    ("pushint", Kind::I8),
    ("pushfloat", Kind::X32),
    ("pushstring", Kind::String),
    ("pushglobal", Kind::I16),
    ("pushstack", Kind::I8),
    ("unk_11", Kind::I16),
    ("unk_12", Kind::I8),
    ("pushtop", Kind::None),
    ("pushtemp", Kind::None),
    ("popglobal", Kind::I16),
    ("copystack", Kind::I8),
    ("unk_17", Kind::I16),
    ("unk_18", Kind::I8),
    ("neg", Kind::None),
    ("add", Kind::None),
    ("sub", Kind::None),
    ("mul", Kind::None),
    ("div", Kind::None),
    ("mod", Kind::None),
    ("test", Kind::None),
    ("logand", Kind::None),
    ("logor", Kind::None),
    ("eq", Kind::None),
    ("neq", Kind::None),
    ("gt", Kind::None),
    ("le", Kind::None),
    ("lt", Kind::None),
    ("ge", Kind::None),
];

/// Name of an opcode, or `None` for a raw byte.
pub fn opcode_name(opcode: u8) -> Option<&'static str> {
    OPCODES.get(opcode as usize).map(|o| o.0)
}

/// Operand kind of an opcode.
pub fn opcode_kind(opcode: u8) -> Kind {
    OPCODES.get(opcode as usize).map_or(Kind::Raw, |o| o.1)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Operand {
    None,
    X32(u32),
    I32(i32),
    I16(i16),
    I8(i8),
    I8I8(i8, i8),
    /// The bytes after the length byte, NUL included.
    String(Vec<u8>),
    Raw,
}

impl Operand {
    fn kind(&self) -> Kind {
        match self {
            Operand::None => Kind::None,
            Operand::X32(_) => Kind::X32,
            Operand::I32(_) => Kind::I32,
            Operand::I16(_) => Kind::I16,
            Operand::I8(_) => Kind::I8,
            Operand::I8I8(..) => Kind::I8I8,
            Operand::String(_) => Kind::String,
            Operand::Raw => Kind::Raw,
        }
    }

    /// Bytes after the opcode.
    fn size(&self) -> usize {
        match self {
            Operand::None | Operand::Raw => 0,
            Operand::X32(_) | Operand::I32(_) => 4,
            Operand::I16(_) | Operand::I8I8(..) => 2,
            Operand::I8(_) => 1,
            Operand::String(s) => 1 + s.len(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Instr {
    /// Address in the file it was read from.
    pub addr: u32,
    pub opcode: u8,
    pub operand: Operand,
}

impl Instr {
    pub fn name(&self) -> Option<&'static str> {
        opcode_name(self.opcode)
    }

    /// Bytes it takes, opcode included.
    pub fn size(&self) -> usize {
        1 + self.operand.size()
    }

    /// Target of a `call`, `jmp` or `jmpcond`.
    pub fn jump_target(&self) -> Option<u32> {
        match (self.opcode, &self.operand) {
            (OP_CALL | OP_JMP | OP_JMPCOND, Operand::X32(t)) => Some(*t),
            _ => None,
        }
    }

    /// Payload of a `pushstring`, NUL included.
    pub fn string(&self) -> Option<&[u8]> {
        match (self.opcode, &self.operand) {
            (OP_PUSHSTRING, Operand::String(s)) => Some(s),
            _ => None,
        }
    }
}

/// A parsed `.hcb` script.
#[derive(Clone, Debug, PartialEq)]
pub struct Hcb {
    /// In file order; `addr` is where each was read, which stays the key
    /// for relocation however the operands are changed.
    pub instrs: Vec<Instr>,
    /// The sysdesc offset of the file read.
    code_end: u32,
    /// The sysdesc as stored; its first u32 is the entry point.
    pub sysdesc: Vec<u8>,
}

/// What [`Hcb::to_bytes`] moved.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Relocation {
    /// Whether any instruction changed size (otherwise nothing is patched).
    pub moved: bool,
    /// `call`, `jmp` and `jmpcond` targets rewritten.
    pub jumps: usize,
    /// Function addresses pushed for `ThreadStart` rewritten.
    pub function_pointers: usize,
    /// Whether the sysdesc's entry point was rewritten.
    pub entry_point: bool,
}

impl Hcb {
    pub fn parse(data: &[u8]) -> Result<Hcb, HcbError> {
        if data.len() < 4 {
            return Err(HcbError::TooSmall(data.len()));
        }
        let code_end = u32::from_le_bytes(data[..4].try_into().unwrap());
        if code_end < 4 || code_end as usize > data.len() {
            return Err(HcbError::BadCodeEnd {
                code_end,
                len: data.len(),
            });
        }
        let code = &data[..code_end as usize];
        let mut instrs = Vec::new();
        let mut pos = 4;
        while pos < code.len() {
            let addr = pos as u32;
            let opcode = code[pos];
            let rest = &code[pos + 1..];
            let need = |n: usize| {
                rest.get(..n)
                    .ok_or(HcbError::Truncated { addr })
                    .map(|b| b.to_vec())
            };
            let operand = match opcode_kind(opcode) {
                Kind::None => Operand::None,
                Kind::Raw => Operand::Raw,
                Kind::X32 => Operand::X32(u32::from_le_bytes(need(4)?.try_into().unwrap())),
                Kind::I32 => Operand::I32(i32::from_le_bytes(need(4)?.try_into().unwrap())),
                Kind::I16 => Operand::I16(i16::from_le_bytes(need(2)?.try_into().unwrap())),
                Kind::I8 => Operand::I8(need(1)?[0] as i8),
                Kind::I8I8 => {
                    let b = need(2)?;
                    Operand::I8I8(b[0] as i8, b[1] as i8)
                }
                Kind::String => {
                    let len = *rest.first().ok_or(HcbError::Truncated { addr })? as usize;
                    Operand::String(need(1 + len)?[1..].to_vec())
                }
            };
            let instr = Instr {
                addr,
                opcode,
                operand,
            };
            pos += instr.size();
            instrs.push(instr);
        }
        Ok(Hcb {
            instrs,
            code_end,
            sysdesc: data[code_end as usize..].to_vec(),
        })
    }

    /// End of the code in the file read (its sysdesc offset).
    pub fn code_end(&self) -> u32 {
        self.code_end
    }

    /// The sysdesc's first u32: the address of the first function to run.
    pub fn entry_point(&self) -> Option<u32> {
        Some(u32::from_le_bytes(
            self.sysdesc.get(..4)?.try_into().unwrap(),
        ))
    }

    /// Instruction index at an original address.
    pub fn index_at(&self, addr: u32) -> Option<usize> {
        self.instrs.binary_search_by_key(&addr, |i| i.addr).ok()
    }

    /// Indexes of the `pushint` (32-bit) instructions that pass a function
    /// to `ThreadStart`: the ones followed at once by that syscall. Other
    /// 32-bit integers can equal a function's address by chance (voice
    /// numbers do), so they are never treated as addresses.
    pub fn function_pointers(&self) -> Result<Vec<usize>, HcbError> {
        let sysdesc = Sysdesc::parse(&self.sysdesc)?;
        let Some(thread_start) = sysdesc.syscalls.iter().position(|s| s.name == THREAD_START)
        else {
            return Ok(Vec::new());
        };
        Ok(self
            .instrs
            .windows(2)
            .enumerate()
            .filter(|(_, w)| {
                w[0].opcode == OP_PUSHINT32
                    && w[1].opcode == OP_SYSCALL
                    && w[1].operand == Operand::I16(thread_start as i16)
            })
            .map(|(i, _)| i)
            .collect())
    }

    /// Writes the script. When an instruction changed size, the jump and
    /// call targets, the `ThreadStart` function pointers and the entry point
    /// are moved to the new addresses.
    pub fn to_bytes(&self) -> Result<(Vec<u8>, Relocation), HcbError> {
        let mut new_addrs = Vec::with_capacity(self.instrs.len());
        let mut pos = 4u64;
        let mut moved = false;
        for instr in &self.instrs {
            if instr.operand.kind() != opcode_kind(instr.opcode) {
                return Err(HcbError::WrongOperand {
                    addr: instr.addr,
                    opcode: instr.opcode,
                });
            }
            if let Operand::String(s) = &instr.operand
                && s.len() > MAX_STRING
            {
                return Err(HcbError::StringTooLong {
                    addr: instr.addr,
                    len: s.len(),
                });
            }
            moved |= pos != instr.addr as u64;
            new_addrs.push(pos as u32);
            pos += instr.size() as u64;
        }
        if pos > u32::MAX as u64 {
            return Err(HcbError::TooLarge);
        }
        let new_end = pos as u32;
        let old_end = self.code_end();
        moved |= new_end != old_end;

        let mut reloc = Relocation {
            moved,
            ..Relocation::default()
        };
        // Where each instruction's address operand points after the move.
        let mut targets: Vec<Option<u32>> = vec![None; self.instrs.len()];
        let mut sysdesc = self.sysdesc.clone();
        if moved {
            let map = |target: u32, what: &'static str, addr: u32| {
                if target == old_end {
                    return Ok(new_end);
                }
                self.index_at(target)
                    .map(|i| new_addrs[i])
                    .ok_or(HcbError::BadTarget { what, addr, target })
            };
            for (i, instr) in self.instrs.iter().enumerate() {
                if let Some(target) = instr.jump_target() {
                    targets[i] = Some(map(target, "jump", instr.addr)?);
                    reloc.jumps += 1;
                }
            }
            for i in self.function_pointers()? {
                let instr = &self.instrs[i];
                let Operand::I32(target) = instr.operand else {
                    unreachable!()
                };
                targets[i] = Some(map(target as u32, "function pointer", instr.addr)?);
                reloc.function_pointers += 1;
            }
            let entry = self
                .entry_point()
                .ok_or(HcbError::Sysdesc("shorter than its entry point"))?;
            let new_entry = map(entry, "entry point", old_end)?;
            sysdesc[..4].copy_from_slice(&new_entry.to_le_bytes());
            reloc.entry_point = true;
        }

        let mut out = Vec::with_capacity(new_end as usize + sysdesc.len());
        out.extend_from_slice(&new_end.to_le_bytes());
        for (instr, target) in self.instrs.iter().zip(&targets) {
            out.push(instr.opcode);
            match (&instr.operand, target) {
                (Operand::X32(_), Some(t)) => out.extend_from_slice(&t.to_le_bytes()),
                (Operand::I32(_), Some(t)) => out.extend_from_slice(&t.to_le_bytes()),
                (Operand::None | Operand::Raw, _) => {}
                (Operand::X32(v), None) => out.extend_from_slice(&v.to_le_bytes()),
                (Operand::I32(v), None) => out.extend_from_slice(&v.to_le_bytes()),
                (Operand::I16(v), _) => out.extend_from_slice(&v.to_le_bytes()),
                (Operand::I8(v), _) => out.push(*v as u8),
                (Operand::I8I8(a, b), _) => out.extend_from_slice(&[*a as u8, *b as u8]),
                (Operand::String(s), _) => {
                    out.push(s.len() as u8);
                    out.extend_from_slice(s);
                }
            }
        }
        out.extend_from_slice(&sysdesc);
        Ok((out, reloc))
    }
}

/// A syscall of the sysdesc table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Syscall {
    /// Arguments it takes from the stack.
    pub args: u8,
    pub name: String,
}

/// The fields of a sysdesc.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sysdesc {
    pub entry_point: u32,
    /// Globals kept in the saves (🔶 name from the order; the two counts add
    /// up to the highest global index + 1).
    pub non_volatile_globals: u16,
    pub volatile_globals: u16,
    /// 🔶 Screen mode (14 in 星空のメモリア HD).
    pub game_mode: u16,
    pub title: String,
    pub syscalls: Vec<Syscall>,
    /// Second table, same layout (empty in the shipped script).
    pub custom_syscalls: Vec<Syscall>,
    /// Bytes after the tables (none in the shipped script).
    pub trailing: usize,
}

impl Sysdesc {
    pub fn parse(data: &[u8]) -> Result<Sysdesc, HcbError> {
        let mut r = Reader { data, pos: 0 };
        let entry_point = r.u32()?;
        let non_volatile_globals = r.u16()?;
        let volatile_globals = r.u16()?;
        let game_mode = r.u16()?;
        let title = r.string()?;
        let syscalls = r.syscalls()?;
        let custom_syscalls = if r.pos < data.len() {
            r.syscalls()?
        } else {
            Vec::new()
        };
        Ok(Sysdesc {
            entry_point,
            non_volatile_globals,
            volatile_globals,
            game_mode,
            title,
            syscalls,
            custom_syscalls,
            trailing: data.len() - r.pos,
        })
    }
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], HcbError> {
        let b = self
            .data
            .get(self.pos..self.pos + n)
            .ok_or(HcbError::Sysdesc("ends inside a field"))?;
        self.pos += n;
        Ok(b)
    }

    fn u8(&mut self) -> Result<u8, HcbError> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16, HcbError> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }

    fn u32(&mut self) -> Result<u32, HcbError> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }

    /// Length byte (NUL included) and Shift-JIS text.
    fn string(&mut self) -> Result<String, HcbError> {
        let len = self.u8()? as usize;
        Ok(decode(self.take(len)?))
    }

    fn syscalls(&mut self) -> Result<Vec<Syscall>, HcbError> {
        let count = self.u16()?;
        (0..count)
            .map(|_| {
                let args = self.u8()?;
                let name = self.string()?;
                Ok(Syscall { args, name })
            })
            .collect()
    }
}

/// Shift-JIS text up to its first NUL.
pub fn decode(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    SHIFT_JIS
        .decode_without_bom_handling(&bytes[..end])
        .0
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sysdesc with `entry` and the syscalls `Print` (1) and `ThreadStart` (2).
    fn sysdesc(entry: u32) -> Vec<u8> {
        let mut s = entry.to_le_bytes().to_vec();
        s.extend_from_slice(&[1, 0, 2, 0, 14, 0]);
        s.extend_from_slice(&[3, b'T', b'x', 0]);
        s.extend_from_slice(&[2, 0]);
        s.extend_from_slice(&[1, 6]);
        s.extend_from_slice(b"Print\0");
        s.extend_from_slice(&[2, 12]);
        s.extend_from_slice(b"ThreadStart\0");
        s.extend_from_slice(&[0, 0]);
        s
    }

    /// main: initstack; pushint 1; pushint32 <thread>; syscall ThreadStart;
    /// pushstring "ab"; syscall Print; jmp end; end: ret.
    /// thread: initstack; pushint32 <thread> (not a pointer); ret.
    fn sample() -> Vec<u8> {
        let mut code = vec![0u8; 4];
        code.extend_from_slice(&[0x01, 0, 0]); // 4 main
        code.extend_from_slice(&[0x0C, 1]); // 7
        code.extend_from_slice(&[0x0A, 0, 0, 0, 0]); // 9 pointer, patched
        code.extend_from_slice(&[0x03, 1, 0]); // 14 ThreadStart
        code.extend_from_slice(&[0x0E, 3, b'a', b'b', 0]); // 17
        code.extend_from_slice(&[0x03, 0, 0]); // 22 Print
        code.extend_from_slice(&[0x06, 0, 0, 0, 0]); // 25 jmp 30
        code.push(0x04); // 30 ret
        code.extend_from_slice(&[0x01, 0, 0]); // 31 thread
        code.extend_from_slice(&[0x0A, 31, 0, 0, 0]); // 34 equal by chance
        code.push(0x04); // 39 ret
        code[10..14].copy_from_slice(&31u32.to_le_bytes());
        code[26..30].copy_from_slice(&30u32.to_le_bytes());
        let end = code.len() as u32;
        code[..4].copy_from_slice(&end.to_le_bytes());
        code.extend_from_slice(&sysdesc(4));
        code
    }

    #[test]
    fn round_trip() {
        let data = sample();
        let hcb = Hcb::parse(&data).unwrap();
        assert_eq!(hcb.instrs.len(), 11);
        assert_eq!(hcb.code_end(), 40);
        assert_eq!(hcb.function_pointers().unwrap(), vec![2]);
        let (bytes, reloc) = hcb.to_bytes().unwrap();
        assert_eq!(bytes, data);
        assert!(!reloc.moved);
        let s = Sysdesc::parse(&hcb.sysdesc).unwrap();
        assert_eq!((s.entry_point, s.title.as_str()), (4, "Tx"));
        assert_eq!(s.syscalls[1].name, THREAD_START);
        assert_eq!(s.trailing, 0);
    }

    #[test]
    fn longer_string_relocates() {
        let mut hcb = Hcb::parse(&sample()).unwrap();
        hcb.instrs[4].operand = Operand::String(b"abcd\0".to_vec());
        let (bytes, reloc) = hcb.to_bytes().unwrap();
        assert_eq!(
            reloc,
            Relocation {
                moved: true,
                jumps: 1,
                function_pointers: 1,
                entry_point: true
            }
        );
        let new = Hcb::parse(&bytes).unwrap();
        assert_eq!(new.code_end(), 42);
        assert_eq!(new.instrs[2].operand, Operand::I32(33)); // pointer moved
        assert_eq!(new.instrs[6].jump_target(), Some(32));
        assert_eq!(new.instrs[9].operand, Operand::I32(31)); // chance value kept
        assert_eq!(new.instrs[4].string(), Some(&b"abcd\0"[..]));
        assert_eq!(new.entry_point(), Some(4));
    }

    #[test]
    fn last_string_growing_moves_the_entry_point() {
        // Found by fuzzing: a change to the last instruction alone must
        // still count as a move.
        let mut data = vec![6, 0, 0, 0, 0x0E, 0];
        data.extend_from_slice(&sysdesc(6));
        let mut hcb = Hcb::parse(&data).unwrap();
        hcb.instrs[0].operand = Operand::String(b"x".to_vec());
        let (bytes, reloc) = hcb.to_bytes().unwrap();
        assert!(reloc.moved);
        assert_eq!(Hcb::parse(&bytes).unwrap().entry_point(), Some(7));
    }

    #[test]
    fn bad_jump_is_refused_only_when_code_moves() {
        let mut data = sample();
        data[26..30].copy_from_slice(&29u32.to_le_bytes());
        let mut hcb = Hcb::parse(&data).unwrap();
        assert_eq!(hcb.to_bytes().unwrap().0, data);
        hcb.instrs[4].operand = Operand::String(b"a\0".to_vec());
        assert!(matches!(
            hcb.to_bytes(),
            Err(HcbError::BadTarget { what: "jump", .. })
        ));
    }

    #[test]
    fn errors() {
        assert_eq!(Hcb::parse(&[1, 2]), Err(HcbError::TooSmall(2)));
        assert!(matches!(
            Hcb::parse(&[9, 0, 0, 0]),
            Err(HcbError::BadCodeEnd { .. })
        ));
        assert_eq!(
            Hcb::parse(&[7, 0, 0, 0, 0x0A, 1, 2]),
            Err(HcbError::Truncated { addr: 4 })
        );
        let raw = Hcb::parse(&[5, 0, 0, 0, 0xFF]).unwrap();
        assert_eq!(raw.instrs[0].operand, Operand::Raw);
        let mut hcb = Hcb::parse(&sample()).unwrap();
        hcb.instrs[4].operand = Operand::String(vec![b'x'; 256]);
        assert!(matches!(
            hcb.to_bytes(),
            Err(HcbError::StringTooLong { .. })
        ));
        hcb.instrs[4].operand = Operand::I8(0);
        assert!(matches!(hcb.to_bytes(), Err(HcbError::WrongOperand { .. })));
    }
}
