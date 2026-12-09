//! Save state of OverflowADV3 (`SAVE\` folder). Layouts come from the engine
//! (`OF_ADV3.EXE`, see `FORMATS.md`). The meaning of the fields is not known
//! yet; this module only checks the sizes.

use thiserror::Error;

/// Bytes of the global flag block (`SAVEFL.SAV`). The engine writes exactly
/// this many bytes when it saves.
pub const FLAG_BLOCK: usize = 0x4000;
/// Bytes per record of `SAVERD.SAV` (read state).
pub const READ_RECORD: usize = 5;
/// Bytes per record of `SAVESW.SAV` (switch state).
pub const SWITCH_RECORD: usize = 7;

/// Errors produced while checking a save file.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SaveError {
    /// The size is not a whole number of records.
    #[error("{len} bytes is not a multiple of {record}")]
    BadRecords { len: usize, record: usize },
    /// The flag block is larger than the engine's buffer.
    #[error("flag block of {0} bytes is larger than {FLAG_BLOCK}")]
    FlagsTooLarge(usize),
}

/// Number of records in a `SAVERD.SAV` or `SAVESW.SAV` file.
pub fn record_count(data: &[u8], record: usize) -> Result<usize, SaveError> {
    if data.len() % record != 0 {
        return Err(SaveError::BadRecords {
            len: data.len(),
            record,
        });
    }
    Ok(data.len() / record)
}

/// Checks a `SAVEFL.SAV` file, which the engine loads as a block of at most
/// [`FLAG_BLOCK`] bytes.
pub fn check_flag_block(data: &[u8]) -> Result<(), SaveError> {
    if data.len() > FLAG_BLOCK {
        return Err(SaveError::FlagsTooLarge(data.len()));
    }
    Ok(())
}

/// Number of 32-bit slots in the flag block.
pub const FLAG_SLOTS: usize = FLAG_BLOCK / 4;
/// Operand class (bits 12–15) of a global variable in the flag block.
pub const GLOBAL_CLASS: u16 = 5;
/// First slot of the CG gallery table inside the flag block.
pub const GALLERY_BASE: usize = 0x216;
/// Rows and columns of the gallery table (`FUN_0040adb8`, `FUN_0040ae32`).
pub const GALLERY_ROWS: usize = 0x96;
pub const GALLERY_COLUMNS: usize = 0x14;

/// Slot in the flag block for a script operand, if the operand is a global
/// variable (`FUN_00405095`: class 5, 12-bit index).
pub fn global_slot(operand: u16) -> Option<usize> {
    (operand >> 12 == GLOBAL_CLASS).then_some(usize::from(operand & 0xFFF))
}

/// Slot of a CG gallery flag: `row` is the event row, `column` the variant.
pub fn gallery_slot(row: usize, column: usize) -> Option<usize> {
    (row < GALLERY_ROWS && column < GALLERY_COLUMNS)
        .then_some(GALLERY_BASE + row * GALLERY_COLUMNS + column)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn global_operands_map_to_flag_slots() {
        assert_eq!(global_slot(0x5000), Some(0));
        assert_eq!(global_slot(0x5FFF), Some(0xFFF));
        assert_eq!(global_slot(0x4FFF), None);
        assert_eq!(global_slot(0x0100), None);
        assert_eq!(FLAG_SLOTS, 4096);
    }

    #[test]
    fn gallery_slots_fit_in_the_block() {
        assert_eq!(gallery_slot(0, 0), Some(0x216));
        let last = gallery_slot(GALLERY_ROWS - 1, GALLERY_COLUMNS - 1).unwrap();
        assert!(last < FLAG_SLOTS);
        assert_eq!(gallery_slot(GALLERY_ROWS, 0), None);
        assert_eq!(gallery_slot(0, GALLERY_COLUMNS), None);
    }
}
