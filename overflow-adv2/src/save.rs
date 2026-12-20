//! Global save state of build 201 (Pleasure Box): the `SAVE\*99.SAV` files.
//!
//! Pleasure Box has no save slots; the engine keeps one global state that it
//! loads at startup and writes back in the engine functions `54`, `96` and
//! `d5` and after its data-save dialog. Layouts and meanings come from `pleasure.exe` (see the section
//! "Build 201 save state" of `FORMATS.md`):
//!
//! * `SAVEFL99.SAV`: 4096 `u32` slots, the script's engine variables ([`Flags`]).
//! * `SAVERD99.SAV`: messages and choices already seen ([`ReadRecord`]).
//! * `SAVESW99.SAV`: choices already picked ([`SwitchRecord`]).
//! * `SAVETM99.SAV`: the first 8 bytes of the script pack ([`stamp_matches`]).

use thiserror::Error;

/// Bytes of `SAVEFL99.SAV` (`SaveFlags` writes exactly this many).
pub const FLAG_BLOCK: usize = 0x4000;
/// Number of `u32` slots in the flag block.
pub const FLAG_SLOTS: usize = FLAG_BLOCK / 4;
/// Bytes per record of `SAVERD99.SAV`.
pub const READ_RECORD: usize = 5;
/// Bytes per record of `SAVESW99.SAV`.
pub const SWITCH_RECORD: usize = 7;
/// Records `AddSwitchRecord` keeps; when full it starts again from 0.
pub const SWITCH_CAPACITY: usize = 1000;
/// Bytes of `SAVETM99.SAV`.
pub const STAMP_LEN: usize = 8;
/// Operand class (bits 12-15) of a script variable kept in the flag block.
pub const GLOBAL_CLASS: u16 = 5;
/// First slot of Pure Mail's scene list (`unlock_scene`, `sys d7`, sets
/// `0xC00 + n`). Build 201 sets this slot at every startup; its scripts
/// never call `d7`.
pub const SCENE_BASE: usize = 0xC00;

/// Errors produced while reading a save file.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SaveError {
    /// The size is not a whole number of records.
    #[error("{len} bytes is not a multiple of {record}")]
    BadRecords { len: usize, record: usize },
    /// The flag block is larger than the engine's buffer.
    #[error("flag block of {0} bytes is larger than {FLAG_BLOCK}")]
    FlagsTooLarge(usize),
    /// More switch records than the engine can hold.
    #[error("{0} switch records, the engine holds {SWITCH_CAPACITY}")]
    TooManySwitches(usize),
}

/// The flag block (`SAVEFL99.SAV`). `LoadFlags` copies the file into a
/// static buffer that starts zeroed, so a short file leaves the remaining
/// slots at 0.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Flags {
    slots: Vec<u32>,
}

impl Default for Flags {
    fn default() -> Self {
        Self {
            slots: vec![0; FLAG_SLOTS],
        }
    }
}

impl Flags {
    /// Reads a flag block of at most [`FLAG_BLOCK`] bytes.
    pub fn parse(data: &[u8]) -> Result<Self, SaveError> {
        if data.len() > FLAG_BLOCK {
            return Err(SaveError::FlagsTooLarge(data.len()));
        }
        let mut block = data.to_vec();
        block.resize(FLAG_BLOCK, 0);
        let slots = block
            .chunks_exact(4)
            .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect();
        Ok(Self { slots })
    }

    /// The block as the engine writes it: always [`FLAG_BLOCK`] bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.slots.iter().flat_map(|v| v.to_le_bytes()).collect()
    }

    /// Value stored in a slot. For [`engine_slot`]s the game reads its own
    /// state instead, so the stored value is not what scripts see.
    pub fn get(&self, slot: usize) -> Option<u32> {
        self.slots.get(slot).copied()
    }

    /// Stores a value; false if the slot is out of range.
    pub fn set(&mut self, slot: usize, value: u32) -> bool {
        match self.slots.get_mut(slot) {
            Some(s) => {
                *s = value;
                true
            }
            None => false,
        }
    }

    /// Slots holding a value other than 0, in order.
    pub fn nonzero(&self) -> impl Iterator<Item = (usize, u32)> + '_ {
        self.slots
            .iter()
            .enumerate()
            .filter(|(_, v)| **v != 0)
            .map(|(i, v)| (i, *v))
    }
}

/// Slot of a script variable operand, if it is an engine variable
/// (`GetVariable`, `SetVariable`: class 5, 12-bit index). `SetVariable`
/// keeps the low 16 bits of the value.
pub fn global_slot(operand: u16) -> Option<usize> {
    (operand >> 12 == GLOBAL_CLASS).then_some(usize::from(operand & 0xFFF))
}

/// True for the slots `GetFlag` answers from the engine's state (settings,
/// time of day, installed games) rather than from the block. Slot `0x24` is
/// stored; `LoadFlags` resets it to 0.
pub fn engine_slot(slot: usize) -> bool {
    slot <= 0x25 && slot != 0x24
}

/// Slot of scene `n` of the replay list (`unlock_scene`).
pub fn scene_slot(n: usize) -> Option<usize> {
    SCENE_BASE.checked_add(n).filter(|&s| s < FLAG_SLOTS)
}

/// One `SAVERD99.SAV` record: a message shown or a choice made. `script` is
/// the id in the script header and `string` its string table entry; the
/// engine compares only those two fields (`HasReadRecord`), and never writes
/// the fifth byte (0 in the saves seen so far).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadRecord {
    pub script: u16,
    pub string: u16,
    pub extra: u8,
}

impl ReadRecord {
    /// Reads a record from its 5 bytes.
    pub fn from_bytes(b: &[u8]) -> Option<Self> {
        (b.len() == READ_RECORD).then(|| Self {
            script: u16::from_le_bytes([b[0], b[1]]),
            string: u16::from_le_bytes([b[2], b[3]]),
            extra: b[4],
        })
    }

    /// The record's 5 bytes.
    pub fn to_bytes(self) -> [u8; READ_RECORD] {
        let [s0, s1] = self.script.to_le_bytes();
        let [t0, t1] = self.string.to_le_bytes();
        [s0, s1, t0, t1, self.extra]
    }
}

/// One `SAVESW99.SAV` record: a choice picked (`AddSwitchRecord`, called
/// by the choice menu with `flag` 1). `stamp` is the length of the trace
/// list (`PushTraceRecord`) at the time, so records keep their order. The
/// choice menu marks options that already have a record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SwitchRecord {
    pub script: u16,
    pub string: u16,
    pub flag: u8,
    pub stamp: u16,
}

impl SwitchRecord {
    /// Reads a record from its 7 bytes.
    pub fn from_bytes(b: &[u8]) -> Option<Self> {
        (b.len() == SWITCH_RECORD).then(|| Self {
            script: u16::from_le_bytes([b[0], b[1]]),
            string: u16::from_le_bytes([b[2], b[3]]),
            flag: b[4],
            stamp: u16::from_le_bytes([b[5], b[6]]),
        })
    }

    /// The record's 7 bytes.
    pub fn to_bytes(self) -> [u8; SWITCH_RECORD] {
        let [s0, s1] = self.script.to_le_bytes();
        let [t0, t1] = self.string.to_le_bytes();
        let [m0, m1] = self.stamp.to_le_bytes();
        [s0, s1, t0, t1, self.flag, m0, m1]
    }
}

fn records<T>(
    data: &[u8],
    record: usize,
    parse: impl Fn(&[u8]) -> Option<T>,
) -> Result<Vec<T>, SaveError> {
    if data.len() % record != 0 {
        return Err(SaveError::BadRecords {
            len: data.len(),
            record,
        });
    }
    Ok(data.chunks_exact(record).filter_map(parse).collect())
}

/// Reads `SAVERD99.SAV`.
pub fn parse_read(data: &[u8]) -> Result<Vec<ReadRecord>, SaveError> {
    records(data, READ_RECORD, ReadRecord::from_bytes)
}

/// Writes `SAVERD99.SAV`.
pub fn write_read(records: &[ReadRecord]) -> Vec<u8> {
    records.iter().flat_map(|r| r.to_bytes()).collect()
}

/// Reads `SAVESW99.SAV`.
pub fn parse_switch(data: &[u8]) -> Result<Vec<SwitchRecord>, SaveError> {
    let list = records(data, SWITCH_RECORD, SwitchRecord::from_bytes)?;
    if list.len() > SWITCH_CAPACITY {
        return Err(SaveError::TooManySwitches(list.len()));
    }
    Ok(list)
}

/// Writes `SAVESW99.SAV`.
pub fn write_switch(records: &[SwitchRecord]) -> Vec<u8> {
    records.iter().flat_map(|r| r.to_bytes()).collect()
}

/// Whether a `SAVETM99.SAV` stamp still belongs to the installed scripts.
/// `pack_head` is the start of `PACK\SUB.DAT` if it exists, otherwise of
/// `PACK\SCRIPT.DAT`. The engine compares only the first byte; when it
/// differs it deletes `SAVERD99`, `SAVESW99`, `SAVETM99` and every
/// `SAVE<kind><nn>.SAV`, then writes the new stamp. `SAVEFL99` is kept.
pub fn stamp_matches(stamp: &[u8], pack_head: &[u8]) -> bool {
    matches!((stamp.first(), pack_head.first()), (Some(a), Some(b)) if a == b)
}

/// Patch level shown in the title as `[n]`: the first stamp byte read as an
/// ASCII digit (`'0' + n`). The shipped script pack starts with 0, which
/// means no patch.
pub fn patch_level(stamp: &[u8]) -> Option<i32> {
    stamp
        .first()
        .filter(|&&b| b != 0)
        .map(|&b| i32::from(b) - i32::from(b'0'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_round_trip_and_pad() {
        let mut data = vec![0u8; 0x94];
        data[0x90] = 1;
        let flags = Flags::parse(&data).unwrap();
        assert_eq!(flags.get(0x24), Some(1));
        assert_eq!(flags.nonzero().collect::<Vec<_>>(), [(0x24, 1)]);
        let bytes = flags.to_bytes();
        assert_eq!(bytes.len(), FLAG_BLOCK);
        assert_eq!(Flags::parse(&bytes).unwrap(), flags);
        assert!(Flags::parse(&[0; FLAG_BLOCK + 1]).is_err());

        let mut flags = Flags::default();
        assert!(flags.set(FLAG_SLOTS - 1, 7));
        assert!(!flags.set(FLAG_SLOTS, 7));
        assert_eq!(flags.get(FLAG_SLOTS), None);
    }

    #[test]
    fn slots_of_variables_and_scenes() {
        assert_eq!(global_slot(0x5000), Some(0));
        assert_eq!(global_slot(0x5FFF), Some(0xFFF));
        assert_eq!(global_slot(0x4FFF), None);
        assert!(engine_slot(0) && engine_slot(0x23) && engine_slot(0x25));
        assert!(!engine_slot(0x24) && !engine_slot(0x26));
        assert_eq!(scene_slot(0), Some(0xC00));
        assert_eq!(scene_slot(0x3FF), Some(0xFFF));
        assert_eq!(scene_slot(0x400), None);
    }

    #[test]
    fn records_round_trip() {
        let read = [0x72, 0x06, 0x77, 0x02, 0];
        let r = ReadRecord::from_bytes(&read).unwrap();
        assert_eq!((r.script, r.string, r.extra), (0x672, 0x277, 0));
        assert_eq!(r.to_bytes(), read);
        assert_eq!(write_read(&parse_read(&read).unwrap()), read);
        assert!(parse_read(&[0; 6]).is_err());

        let switch = [1, 0, 2, 0, 1, 0x10, 0x00];
        let s = SwitchRecord::from_bytes(&switch).unwrap();
        assert_eq!((s.script, s.string, s.flag, s.stamp), (1, 2, 1, 0x10));
        assert_eq!(write_switch(&parse_switch(&switch).unwrap()), switch);
        assert_eq!(
            parse_switch(&vec![0; SWITCH_RECORD * (SWITCH_CAPACITY + 1)]),
            Err(SaveError::TooManySwitches(SWITCH_CAPACITY + 1))
        );
    }

    #[test]
    fn stamp_compares_the_first_byte() {
        let head = [0x00, 0xa8, 0xcd, 0x8c, 0x0b, 0x34, 0x2e, 0x09];
        assert!(stamp_matches(&head, &head));
        assert!(stamp_matches(&[0], &head));
        assert!(!stamp_matches(b"2", &head));
        assert!(!stamp_matches(&[], &head));
        assert_eq!(patch_level(&head), None);
        assert_eq!(patch_level(b"2abcdefg"), Some(2));
    }
}
