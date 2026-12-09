//! OverflowADV3 scripts (`.obj`), layout as the engine loader reads it
//! (`FUN_0040438c` in `OF_ADV3.EXE`). Notes are in `FORMATS.md`.
//!
//! ```text
//! [STACKFile: header, 32 bytes, optional]
//! u32  table_offset     function table; code starts after it
//! u16  field            at offset 4; meaning unknown
//! ...
//! u32  table_size       at table_offset; 4 + 8 × functions
//! function × n         8 bytes each (see `Function`)
//! u32 × k              instructions, up to the last 4 bytes
//! u16  id              script id
//! u16  version         3 in every file checked
//! ```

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
    /// Global function number (`+0`).
    pub number: u8,
    /// Parameter count (`+2`, `i16`).
    pub params: i16,
    /// Entry instruction (`+4`, `u16`).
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
    /// Field at offset 4, not yet understood.
    pub field4: u16,
    pub functions: Vec<Function>,
    /// Raw instruction words, as `u32`.
    pub instructions: Vec<u32>,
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
        let field4 = u16_at(data, 4, "field at 4")?;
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
            field4,
            functions,
            instructions,
        })
    }
}
