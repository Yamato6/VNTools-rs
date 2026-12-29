//! OverflowADV3 scripts (`.obj`): the layout as the engine loader reads it
//! (`FUN_0040438c` in `OF_ADV3.EXE`), the instruction set of the script VM
//! (`FUN_00404694`), the names of the `sys` handlers and a disassembler.
//! Notes are in `FORMATS.md`.
//!
//! ```text
//! [STACKFile: header, 32 bytes, optional]
//! u32  table_offset     function table; code starts after it
//! u16  string_count     at offset 4
//! (u32 offset, u16 length) × string_count
//!                       from offset 6; length includes the NUL
//! strings               Shift-JIS, NUL-terminated, before the function table
//! ...
//! u32  table_size       at table_offset; 4 + 8 × functions
//! function × n         8 bytes each (see `Function`)
//! u32 × k              instructions, up to the last 4 bytes
//! u16  id              script id
//! u16  version         3 in every file checked
//! ```
//!
//! Every instruction is a little-endian `u32`: opcode in bits 24-31, an
//! operand mode in bits 16-23 and a 16-bit value in bits 0-15 (see
//! [`Instruction`]). Operands of mode `80` (text) and `05` (expression)
//! index the string table.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use overflow_adv2::script::decode_text;
use thiserror::Error;

/// Tag of the optional header that the loader skips.
pub const STACK_HEADER: &[u8] = b"STACKFile:";
/// Size of the optional header.
pub const STACK_HEADER_SIZE: usize = 32;

/// Errors produced while reading a script.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ScriptError {
    /// The file ends before a field it must contain.
    #[error("script ends early ({0})")]
    Truncated(&'static str),
    /// The layout does not add up.
    #[error("bad script layout: {0}")]
    BadLayout(String),
}

/// One exported function (8 bytes in the file).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Function {
    /// Global function number (`+0`), the operand of `usr`.
    pub number: u8,
    /// Argument count (`+2`, `i16`): the number of `push` instructions that
    /// precede each `usr` call of this function (checked in `tests/scripts.rs`).
    pub params: i16,
    /// Entry instruction (`+4`, `u16`): `usr` starts executing here.
    pub entry: u16,
    /// One past the last instruction of the function (`+6`, `u16`).
    pub end: u16,
}

/// A parsed script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Script {
    /// Script id (`u16` four bytes before the end).
    pub id: u16,
    /// Format version (`u16`, the last two bytes).
    pub version: u16,
    /// The string table: each entry's bytes (Shift-JIS), without the NUL.
    pub strings: Vec<Vec<u8>>,
    pub functions: Vec<Function>,
    /// Raw instruction words, as `u32`.
    pub instructions: Vec<u32>,
    /// Texts replacing string table entries (translations), see
    /// [`Script::set_text`].
    pub(crate) overrides: BTreeMap<u16, String>,
}

/// The operations of the script VM (bits 24-31 of an instruction).
///
/// The numbers match OverflowADV2's, but the VM is a different program
/// (`FUN_00404694` in `OF_ADV3.EXE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opcode {
    /// `00`: end the script and return to the engine.
    Halt,
    /// `07`: start of a function. The engine's dispatcher has no case for
    /// it, so it does nothing.
    Begin,
    /// `08`: end of a function. Like `Begin`, it does nothing.
    End,
    /// `01`: jump by the relative operand.
    Jump,
    /// `02`: jump if the accumulator is non-zero.
    JumpIfTrue,
    /// `03`: jump if the accumulator is zero.
    JumpIfFalse,
    /// `04`: return from a `usr` call.
    Return,
    /// `05`: call `sys` handler `n` with `k` arguments (operand [`Operand::Pair`]).
    Sys,
    /// `06`: call script function `n` (see [`Function`]).
    Usr,
    /// `09`: append the accumulator to the text log, when it is a string.
    Text,
    /// `0A`: clear the text log.
    ClearText,
    /// `10`: store the accumulator into the variable named by the operand.
    Store,
    /// `11`: load the operand into the accumulator.
    Load,
    /// `20`: push the accumulator onto the stack.
    Push,
    /// `21`: pop as many values as the operand says; the last one popped
    /// goes to the accumulator.
    Pop,
}

impl Opcode {
    /// The opcode for a byte, or `None` for the bytes the VM does not use.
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

    /// The name used in disassembly.
    pub fn mnemonic(self) -> &'static str {
        match self {
            Self::Halt => "halt",
            Self::Begin => "begin",
            Self::End => "end",
            Self::Jump => "jmp",
            Self::JumpIfTrue => "jt",
            Self::JumpIfFalse => "jf",
            Self::Return => "ret",
            Self::Sys => "sys",
            Self::Usr => "usr",
            Self::Text => "text",
            Self::ClearText => "cleartext",
            Self::Store => "store",
            Self::Load => "load",
            Self::Push => "push",
            Self::Pop => "pop",
        }
    }
}

/// A decoded operand (`FUN_00404694` reads it from the mode byte, bits
/// 16-23, and the 16-bit value).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operand {
    /// Mode `00`: the value 0.
    Zero,
    /// Mode `01`: the value 1.
    One,
    /// Mode `02`: the high byte of the value (the `usr` number).
    High(u8),
    /// Mode `03`: the whole 16-bit value.
    Number(u16),
    /// Mode `04`: `sys` handler number (high byte) and argument count (low byte).
    Pair(u8, u8),
    /// Mode `05`: the value of the expression in string table entry `n`.
    Expression(u16),
    /// Mode `10`: a forward jump of `n` instructions, from the next one.
    Forward(u16),
    /// Mode `11`: a backward jump of `n` instructions, from the next one.
    Backward(u16),
    /// Mode `20`: a variable. Bits 12-15 are its class; class `5` is a
    /// saved global (`SAVEFL.SAV`), the low 12 bits are its slot. Other
    /// classes are not saved. Classes `6` and up are an error in the engine,
    /// so they decode as [`Operand::Unknown`].
    Variable(u16),
    /// Modes `40`-`45`: a stack slot. Even modes count from the top (slot 1
    /// is the top value); odd modes read `slot` entries above the top
    /// (`FUN_0040503f`), stale memory that no shipped script reads.
    Stack { mode: u8, slot: u16 },
    /// Mode `80`: string table entry `n` of this script's id.
    String(u16),
    /// Any other mode (the engine reports an error for it).
    Unknown { mode: u8, value: u16 },
}

impl Operand {
    /// Decodes the operand from its mode byte and 16-bit value.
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
            0x20 if value >> 12 < 6 => Self::Variable(value),
            0x40..=0x45 => Self::Stack { mode, slot: value },
            0x80 => Self::String(value),
            _ => Self::Unknown { mode, value },
        }
    }
}

/// One instruction: opcode, operand mode and 16-bit value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Instruction {
    /// Bits 24-31.
    pub opcode: u8,
    /// Bits 16-23.
    pub mode: u8,
    /// Bits 0-15.
    pub value: u16,
}

impl Instruction {
    /// Splits an instruction word into its fields.
    pub fn from_word(word: u32) -> Self {
        Self {
            opcode: (word >> 24) as u8,
            mode: (word >> 16) as u8,
            value: word as u16,
        }
    }

    /// The operation, or `None` for an opcode the VM does not use.
    pub fn op(&self) -> Option<Opcode> {
        Opcode::from_byte(self.opcode)
    }

    /// The decoded operand.
    pub fn operand(&self) -> Operand {
        Operand::decode(self.mode, self.value)
    }

    /// The instruction a jump at `pc` goes to, or `None` if this is not a
    /// jump with a relative operand. A target equal to the number of
    /// instructions is the end of the script: the engine reads the trailer
    /// there, whose top byte is the version's high byte (0), which is `halt`.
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
    /// Parses a decompressed `.obj` member.
    pub fn parse(data: &[u8]) -> Result<Self, ScriptError> {
        let data = if data.len() > STACK_HEADER_SIZE && data.starts_with(STACK_HEADER) {
            &data[STACK_HEADER_SIZE..]
        } else {
            data
        };

        let table = u32_at(data, 0, "table offset")? as usize;
        let count = usize::from(u16_at(data, 4, "string count")?);
        let records_end = 6 + 6 * count;
        if records_end > table {
            return Err(ScriptError::BadLayout(format!(
                "{count} strings do not fit before the function table at {table}"
            )));
        }
        let mut strings = Vec::with_capacity(count);
        for i in 0..count {
            let at = 6 + 6 * i;
            let offset = u32_at(data, at, "string record")? as usize;
            let len = usize::from(u16_at(data, at + 4, "string record")?);
            let bytes = offset
                .checked_add(len)
                .filter(|&end| offset >= records_end && end <= table)
                .and_then(|end| data.get(offset..end))
                .ok_or_else(|| ScriptError::BadLayout(format!("string {i} out of place")))?;
            let Some((0, body)) = bytes.split_last() else {
                return Err(ScriptError::BadLayout(format!(
                    "string {i} is not NUL-terminated"
                )));
            };
            strings.push(body.to_vec());
        }
        let table_size = u32_at(data, table, "table size")? as usize;
        if table_size < 4 || (table_size - 4) % 8 != 0 {
            return Err(ScriptError::BadLayout(format!(
                "function table size {table_size}"
            )));
        }
        let code_start = table
            .checked_add(table_size)
            .filter(|&c| c + 4 <= data.len())
            .ok_or_else(|| ScriptError::BadLayout(format!("table at {table} past the file")))?;

        let code_end = data.len() - 4;
        if (code_end - code_start) % 4 != 0 {
            return Err(ScriptError::BadLayout(format!(
                "code is {} bytes, not a multiple of 4",
                code_end - code_start
            )));
        }

        let mut functions = Vec::with_capacity((table_size - 4) / 8);
        for k in 0..(table_size - 4) / 8 {
            let at = table + 4 + 8 * k;
            functions.push(Function {
                number: data[at],
                params: u16_at(data, at + 2, "function")? as i16,
                entry: u16_at(data, at + 4, "function")?,
                end: u16_at(data, at + 6, "function")?,
            });
        }

        let instructions: Vec<u32> = data[code_start..code_end]
            .chunks_exact(4)
            .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect();
        for f in &functions {
            if f.entry as usize > instructions.len() || f.end as usize > instructions.len() {
                return Err(ScriptError::BadLayout(format!(
                    "function {} outside the code",
                    f.number
                )));
            }
        }

        Ok(Self {
            id: u16_at(data, data.len() - 4, "script id")?,
            version: u16_at(data, data.len() - 2, "version")?,
            strings,
            functions,
            instructions,
            overrides: BTreeMap::new(),
        })
    }

    /// The instructions, decoded.
    pub fn decoded(&self) -> Vec<Instruction> {
        self.instructions
            .iter()
            .map(|&w| Instruction::from_word(w))
            .collect()
    }

    /// String table entry `n`, as stored in the file.
    pub fn string(&self, n: u16) -> Option<&[u8]> {
        self.strings.get(usize::from(n)).map(Vec::as_slice)
    }

    /// String table entry `n` as text, decoded from Shift-JIS (see
    /// [`overflow_adv2::script::decode_text`]), or its replacement.
    pub fn text(&self, n: u16) -> Option<String> {
        let original = self.string(n)?;
        Some(match self.overrides.get(&n) {
            Some(text) => text.clone(),
            None => decode_text(original),
        })
    }

    /// String table entry `n` as the game ships it, ignoring replacements.
    pub fn original_text(&self, n: u16) -> Option<String> {
        self.string(n).map(decode_text)
    }

    /// Replaces the text of string table entry `n` (for translations).
    /// Only [`Script::text`] sees it: the bytes, which expressions, file
    /// names and voice ids are read from, stay as they are. Returns
    /// `false` if the entry does not exist.
    pub fn set_text(&mut self, n: u16, text: impl Into<String>) -> bool {
        if usize::from(n) >= self.strings.len() {
            return false;
        }
        self.overrides.insert(n, text.into());
        true
    }

    /// Whether entry `n` has a replacement.
    pub fn has_replacement(&self, n: u16) -> bool {
        self.overrides.contains_key(&n)
    }

    /// Drops every replacement set with [`Script::set_text`].
    pub fn clear_texts(&mut self) {
        self.overrides.clear();
    }
}

/// Names of the `sys` handlers, from the table in `FORMATS.md`. The
/// handler ids without a name are `None`.
pub fn sys_name(number: u8) -> Option<&'static str> {
    Some(match number {
        0x01 => "text_show",
        0x02 => "transition_if_state0",
        0x03 => "transition_if_state1",
        0x04 => "mark_read_record",
        0x05 => "set_text_state_triple",
        0x07 => "text_layout0_then_call",
        0x08 => "savesw_count_dec",
        0x09 => "choice_menu_store",
        0x0a => "text_clear_state1",
        0x0b => "choice_menu_autosave",
        0x10 => "load_script_string",
        0x11 => "reset_stage",
        0x12 => "title_queue_push_mode0",
        0x13 => "stage_init",
        0x14 => "stage_release",
        0x15 => "debug_messagebox_string",
        0x16 => "debug_messagebox_var",
        0x17 => "name_entry",
        0x18 => "clear_flags",
        0x19 => "title_queue_push_mode1",
        0x1a => "destroy_window",
        0x1b => "set_flag_bb5b4c_0",
        0x1c => "call_script",
        0x1d => "return_script",
        0x1e => "store_scene_value",
        0x20 => "menu_loop_run",
        0x21 => "wait_skippable",
        0x22 => "wait_scaled_skippable",
        0x23 => "wait_17ms_skippable",
        0x30 => "event_image_mark_seen",
        0x31 => "sprite_anim_add",
        0x33 => "result_banner",
        0x34 => "text_layer_insert",
        0x35 => "mark_movie_event",
        0x36 => "mark_event_seen",
        0x40 => "screen_transition",
        0x41 => "copy_frame_buffer",
        0x42 => "copy_frame_mode4",
        0x45 => "event_release_screen_fx",
        0x60 => "play_438ac6",
        0x61 => "audio_play_adps_vol",
        0x62 => "audio_play_adps_ch5_or_fade",
        0x63 => "audio_stop_current",
        0x64 => "audio_fade_channel2",
        0x65 => "wait_sfx2_busy_skippable",
        0x66 => "store_sfx2_busy",
        0x70 => "bgm_play_track",
        0x73 => "bgm_stop",
        0x74 => "bgm_fade",
        0x75 => "wait_bgm_busy_skippable",
        0x80 => "message_voice_line",
        0x83 => "wait_voice_busy",
        0x84 => "voice_fade_channel0",
        0x85 => "wait_voice_busy_skippable",
        0x88 => "audio_request_reset",
        0xd0 => "music_room",
        0xd1 => "gallery_open",
        0xd2 => "thumb_select",
        0xd3 => "ending_roll",
        0xd4 => "menu4_select_b",
        0xd5 => "menu4_select",
        0xd6 => "slot_queue_push",
        0xd7 => "mark_etc_seen",
        0xd8 => "set_stage_mode",
        0xd9 => "noop_loop",
        0xda => "noop_loop",
        0xdb => "select_with_time",
        0xdc => "select3",
        0xdd => "slideshow",
        0xde => "random_pick_unused",
        0xdf => "cg_grid",
        0xe0 => "open_popup_menu",
        0xe1 => "call_0bba",
        0xe2 => "call_0bbb",
        0xe3 => "stage_next_slot",
        0xe4 => "stage_set_string_slot",
        0xf0 => "menu_list_select",
        0xf1 => "text_input_to_operand",
        0xf2 => "text_input_show_event",
        0xf3 => "text_input_sprite_add",
        0xf4 => "open_display_settings",
        0xf5 => "noop",
        _ => return None,
    })
}

fn format_operand(script: &Script, operand: Operand) -> String {
    match operand {
        Operand::Zero => "0".into(),
        Operand::One => "1".into(),
        Operand::High(n) => n.to_string(),
        Operand::Number(n) => format!("#{n}"),
        Operand::Pair(id, argc) => format!("{id:#04x}, {argc}"),
        Operand::Expression(n) => match script.text(n) {
            Some(text) => format!("expr[{n}] {text:?}"),
            None => format!("expr[{n}]"),
        },
        Operand::Forward(n) => format!("+{n}"),
        Operand::Backward(n) => format!("-{n}"),
        Operand::Variable(v) => {
            let (class, slot) = (v >> 12, v & 0xfff);
            if class == 5 {
                format!("g[{slot}]")
            } else {
                format!("v{class}[{slot}]")
            }
        }
        Operand::Stack { mode, slot } => {
            let sign = if mode % 2 == 0 { '-' } else { '+' };
            format!("stack[{sign}{slot}]")
        }
        Operand::String(n) => match script.text(n) {
            Some(text) => format!("str[{n}] {text:?}"),
            None => format!("str[{n}]"),
        },
        Operand::Unknown { mode, value } => format!("?{mode:02x}:{value:#06x}"),
    }
}

/// The operand text of one instruction in a listing.
fn operand_text(script: &Script, ins: Instruction, pc: usize) -> String {
    if let Some(target) = ins.jump_target(pc) {
        return if target == script.instructions.len() {
            "end".into()
        } else {
            format!("L{target:04}")
        };
    }
    match (ins.op(), ins.operand()) {
        (Some(Opcode::Sys), Operand::Pair(id, argc)) => match sys_name(id) {
            Some(name) => format!("{id:#04x} {name}, {argc}"),
            None => format!("{id:#04x}, {argc}"),
        },
        (
            Some(
                Opcode::Halt
                | Opcode::Begin
                | Opcode::End
                | Opcode::Return
                | Opcode::Text
                | Opcode::ClearText
                | Opcode::Push,
            ),
            Operand::Zero | Operand::One,
        ) => String::new(),
        (_, operand) => format_operand(script, operand),
    }
}

/// Produces a readable listing of a script: its functions, then the
/// instructions with a label on every jump target and a blank line before
/// every function entry.
pub fn disassemble(script: &Script) -> String {
    let code = script.decoded();
    let mut out = String::new();
    let _ = writeln!(
        out,
        "; script id {} (version {}), {} functions, {} instructions",
        script.id,
        script.version,
        script.functions.len(),
        code.len()
    );
    for f in &script.functions {
        let _ = writeln!(
            out,
            "; function usr {} ({} params): {:04}-{:04}",
            f.number, f.params, f.entry, f.end
        );
    }
    let targets: BTreeSet<usize> = code
        .iter()
        .enumerate()
        .filter_map(|(pc, ins)| ins.jump_target(pc))
        .collect();
    let entries: BTreeSet<usize> = script
        .functions
        .iter()
        .map(|f| usize::from(f.entry))
        .collect();

    for (pc, ins) in code.iter().enumerate() {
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
        let line = format!("{pc:04}  {mnemonic:<9} {}", operand_text(script, *ins, pc));
        let _ = writeln!(out, "{}", line.trim_end());
    }
    out
}
