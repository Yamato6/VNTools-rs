//! Save slots (`SAVEDATA\SAVEDATAnn.DAT`), written by `0x414f20` and read by
//! `Save_ReadSlot` (`0x4150d0`). A slot is a 32-byte header and the
//! snapshot of the saved variables that the last `checkpoint` took.
//!
//! The slot's label in `MAINSYS.INI` (`SaveTimeNN`) carries two checks of
//! the block, and a slot loads only when both match: see [`Stamp`].

use std::ops::Range;

use thiserror::Error;

/// Bytes of the header: the constant text and the byte sum.
pub const HEADER_SIZE: usize = 0x20;
/// Bytes of the variable snapshot (`0x8c66f4` after `Vars_Init`).
pub const BLOCK_SIZE: usize = 0x600;
/// Bytes of a slot file.
pub const FILE_SIZE: usize = HEADER_SIZE + BLOCK_SIZE;
/// File number of the automatic save (slot −1 in the engine).
pub const AUTO_SLOT: u8 = 99;

/// The header text the engine writes (`0x421eb8`, Shift-JIS
/// `このFILEはSAVEデーターです。` padded with two NULs). It is not checked
/// when the slot is read.
pub const HEADER_TEXT: [u8; 30] = *b"\x82\xb1\x82\xcc\x46\x49\x4c\x45\x82\xcd\x53\x41\x56\x45\x83\x66\x81\x5b\x83\x5e\x81\x5b\x82\xc5\x82\xb7\x81\x42\0\0";

/// Bit variables `f0`–`f4095`, one bit each, lowest bit first.
pub const FLAGS: Range<usize> = 0x000..0x200;
/// Byte variables `b0`–`b511` (also read as signed `c`).
pub const BYTES: Range<usize> = 0x200..0x400;
/// Word variables `w0`–`w255`, little-endian `i16`.
pub const WORDS: Range<usize> = 0x400..0x600;
/// `f1024`–`f4095`: kept across saves. Every slot read ORs them into a
/// global copy, and every load ORs that copy back.
pub const GLOBAL_FLAGS: Range<usize> = 0x080..0x200;

/// Byte variable holding the playthroughs finished (`b21`); the engine
/// takes it from the automatic save.
pub const PLAYTHROUGHS: usize = 21;
/// Byte variable written into the label after the byte sum (`b20`): the
/// chapter, named in the save dialog by [`CHAPTERS`].
pub const LABEL_BYTE: usize = 20;

/// The save dialog's chapter names, indexed by `b20` (pointer table built
/// in `0x414a40`, strings `0x421e7c` down to `0x421e28`). The scripts set
/// `b20` to 0 in `PRO.OBJ`, to *n* in `FIRSTn.OBJ` / `FASAn.OBJ` (*n* = 1–7)
/// and to 10 in `EPI1.OBJ`; 8 and 9 are never set.
pub const CHAPTERS: [&str; 11] = [
    "プロローグ",
    "初日",
    "二日目",
    "三日目",
    "四日目",
    "五日目",
    "六日目",
    "七日目",
    "八日目",
    "九日目",
    "エピローグ",
];

/// Errors produced while reading a slot.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SaveError {
    /// The file is shorter than [`FILE_SIZE`].
    #[error("{0} bytes is shorter than a save slot ({FILE_SIZE})")]
    Truncated(usize),
}

/// Name of the file of a slot: 0–19, or [`AUTO_SLOT`].
pub fn file_name(slot: u8) -> String {
    format!("SAVEDATA{slot:02}.DAT")
}

/// One slot file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Save {
    /// The header text as stored (normally [`HEADER_TEXT`]).
    pub text: [u8; 30],
    /// The byte sum stored in the header.
    pub stored_sum: u16,
    /// The variable snapshot.
    pub block: [u8; BLOCK_SIZE],
}

impl Save {
    /// A slot for a snapshot, with the engine's header and the sum filled
    /// in.
    pub fn new(block: [u8; BLOCK_SIZE]) -> Self {
        let mut save = Self {
            text: HEADER_TEXT,
            stored_sum: 0,
            block,
        };
        save.seal();
        save
    }

    /// Reads a slot file. Bytes past [`FILE_SIZE`] are ignored, as the
    /// engine reads only that many.
    pub fn parse(data: &[u8]) -> Result<Self, SaveError> {
        if data.len() < FILE_SIZE {
            return Err(SaveError::Truncated(data.len()));
        }
        Ok(Self {
            text: data[..30].try_into().unwrap(),
            stored_sum: u16::from_le_bytes([data[30], data[31]]),
            block: data[HEADER_SIZE..FILE_SIZE].try_into().unwrap(),
        })
    }

    /// The file's bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(FILE_SIZE);
        out.extend_from_slice(&self.text);
        out.extend_from_slice(&self.stored_sum.to_le_bytes());
        out.extend_from_slice(&self.block);
        out
    }

    /// Stores the block's current sum in the header.
    pub fn seal(&mut self) {
        self.stored_sum = self.sum();
    }

    /// Sum of the block's bytes, kept to 16 bits.
    pub fn sum(&self) -> u16 {
        self.block
            .iter()
            .fold(0u16, |acc, &b| acc.wrapping_add(u16::from(b)))
    }

    /// XOR of the block's bytes mod 60: the label's "seconds".
    pub fn check(&self) -> u8 {
        self.block.iter().fold(0u8, |acc, &b| acc ^ b) % 60
    }

    /// Whether a label's checks accept this slot, as `Save_ReadSlot` tests
    /// them: the stored sum, the computed sum and the XOR.
    pub fn matches(&self, stamp: &Stamp) -> bool {
        let sum = i32::from(self.sum());
        i32::from(self.stored_sum) == stamp.sum
            && sum == stamp.sum
            && i32::from(self.check()) == stamp.check
    }

    /// The label the engine would write for this slot at the given time
    /// (`%04d年%02d月%02d日%02d時%02d分%02d秒%05d:%02d`).
    pub fn label(&self, year: u16, month: u8, day: u8, hour: u8, minute: u8) -> String {
        format!(
            "{year:04}年{month:02}月{day:02}日{hour:02}時{minute:02}分{:02}秒{:05}:{:02}",
            self.check(),
            self.sum(),
            self.byte(LABEL_BYTE)
        )
    }

    /// `fN`; false past `f4095`.
    pub fn flag(&self, n: usize) -> bool {
        n < FLAGS.len() * 8 && self.block[FLAGS.start + n / 8] & (1 << (n % 8)) != 0
    }

    /// Sets or clears `fN`; ignored past `f4095`. Call [`Save::seal`]
    /// after changing the block.
    pub fn set_flag(&mut self, n: usize, on: bool) {
        if n < FLAGS.len() * 8 {
            let byte = &mut self.block[FLAGS.start + n / 8];
            if on {
                *byte |= 1 << (n % 8);
            } else {
                *byte &= !(1 << (n % 8));
            }
        }
    }

    /// `bN`; 0 past `b511`.
    pub fn byte(&self, n: usize) -> u8 {
        self.block
            .get(BYTES.start + n)
            .filter(|_| n < BYTES.len())
            .copied()
            .unwrap_or(0)
    }

    /// `wN`; 0 past `w255`.
    pub fn word(&self, n: usize) -> i16 {
        if n >= WORDS.len() / 2 {
            return 0;
        }
        let at = WORDS.start + n * 2;
        i16::from_le_bytes([self.block[at], self.block[at + 1]])
    }

    /// Every `f` variable that is set.
    pub fn flags_set(&self) -> Vec<usize> {
        (0..FLAGS.len() * 8).filter(|&n| self.flag(n)).collect()
    }

    /// The script to resume in (`b0`–`b15`, set by `goto_script`: the name
    /// and `.OBJ`, NUL-padded); `None` when empty, as in a slot never
    /// written.
    pub fn script(&self) -> Option<String> {
        let raw = &self.block[BYTES.start..BYTES.start + 16];
        let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
        (end > 0).then(|| encoding_rs::SHIFT_JIS.decode(&raw[..end]).0.into_owned())
    }

    /// The pc to resume at, from the script's start (`b16`–`b19`, stored by
    /// `checkpoint`).
    pub fn resume_pc(&self) -> u32 {
        let at = BYTES.start + 16;
        u32::from_le_bytes(self.block[at..at + 4].try_into().unwrap())
    }

    /// Playthroughs finished (`b21`).
    pub fn playthroughs(&self) -> u8 {
        self.byte(PLAYTHROUGHS)
    }

    /// Whether the block is all zeros: a slot never written.
    pub fn is_blank(&self) -> bool {
        self.block.iter().all(|&b| b == 0)
    }
}

/// The values the engine takes from a `SaveTimeNN` label. They are read
/// from fixed byte offsets of the Shift-JIS text by `0x414a40` (every
/// slot, then file 99), two or five ASCII digits each, without checking
/// that they are digits: `value = Σ (byte − '0') · 10^k`. A slot (0–19)
/// that fails the checks gets its label cleared, so it shows as empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    pub year: i32,
    pub month: i32,
    pub day: i32,
    pub hour: i32,
    pub minute: i32,
    /// The "seconds": XOR of the block's bytes mod 60.
    pub check: i32,
    /// Sum of the block's bytes.
    pub sum: i32,
    /// `b20` when it was saved.
    pub label_byte: i32,
}

impl Stamp {
    /// Reads a label. The engine's buffer is 64 bytes and NUL-filled, so a
    /// short label reads as zero bytes; an empty label gives a negative
    /// sum that no slot matches.
    pub fn parse(label: &str) -> Self {
        let (bytes, _, _) = encoding_rs::SHIFT_JIS.encode(label);
        let at = |i: usize| i32::from(bytes.get(i).copied().unwrap_or(0)) - i32::from(b'0');
        let digits = |range: Range<usize>| range.fold(0, |acc, i| acc * 10 + at(i));
        Self {
            year: digits(0..4),
            month: digits(6..8),
            day: digits(10..12),
            hour: digits(14..16),
            minute: digits(18..20),
            check: digits(22..24),
            sum: digits(26..31),
            label_byte: digits(32..34),
        }
    }

    /// The chapter name of [`Self::label_byte`], or `None` outside the
    /// table (the engine does not check the index).
    pub fn chapter(&self) -> Option<&'static str> {
        usize::try_from(self.label_byte)
            .ok()
            .and_then(|i| CHAPTERS.get(i).copied())
    }

    /// The line the save dialog lists for a slot whose label loads
    /// (`0x414a40`, format `0x421dfc`): the time with space-padded fields,
    /// the hero's names when saved (`SaveName0NN`, `SaveName1NN`) and the
    /// chapter. `None` when the chapter is outside the table.
    pub fn caption(&self, family: &str, given: &str) -> Option<String> {
        Some(format!(
            "{:4}年{:2}月{:2}日{:2}時{:2}分【{family} {given}】「{}」",
            self.year,
            self.month,
            self.day,
            self.hour,
            self.minute,
            self.chapter()?
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Save {
        let mut block = [0u8; BLOCK_SIZE];
        block[BYTES.start..BYTES.start + 10].copy_from_slice(b"ENDING.OBJ");
        block[BYTES.start + 16..BYTES.start + 20].copy_from_slice(&0x1234u32.to_le_bytes());
        block[BYTES.start + LABEL_BYTE] = 7;
        block[BYTES.start + PLAYTHROUGHS] = 2;
        block[WORDS.start + 2 * 128..WORDS.start + 2 * 128 + 2]
            .copy_from_slice(&(-5i16).to_le_bytes());
        let mut save = Save::new(block);
        save.set_flag(4000, true);
        save.set_flag(9, true);
        save.seal();
        save
    }

    #[test]
    fn header_text_is_the_engine_string() {
        let (text, _, bad) = encoding_rs::SHIFT_JIS.decode(&HEADER_TEXT[..28]);
        assert!(!bad);
        assert_eq!(text, "このFILEはSAVEデーターです。");
    }

    #[test]
    fn round_trip() {
        let save = sample();
        let bytes = save.to_bytes();
        assert_eq!(bytes.len(), FILE_SIZE);
        assert_eq!(Save::parse(&bytes).unwrap(), save);
        let mut longer = bytes.clone();
        longer.push(0xFF);
        assert_eq!(Save::parse(&longer).unwrap(), save);
        assert_eq!(
            Save::parse(&bytes[..FILE_SIZE - 1]),
            Err(SaveError::Truncated(FILE_SIZE - 1))
        );
    }

    #[test]
    fn variables() {
        let save = sample();
        assert_eq!(save.script().as_deref(), Some("ENDING.OBJ"));
        assert_eq!(save.resume_pc(), 0x1234);
        assert_eq!(save.playthroughs(), 2);
        assert_eq!(save.word(128), -5);
        assert_eq!(save.flags_set(), vec![9, 4000]);
        assert_eq!(save.block[1], 0x02);
        assert!(GLOBAL_FLAGS.contains(&(4000 / 8)));
        assert!(!save.flag(4096));
        assert_eq!(save.byte(512), 0);
        assert_eq!(save.word(256), 0);
        assert!(!save.is_blank());
    }

    #[test]
    fn blank_slot() {
        let save = Save::new([0; BLOCK_SIZE]);
        assert!(save.is_blank());
        assert_eq!(save.script(), None);
        assert_eq!(save.stored_sum, 0);
        // The engine's empty label does not load even a blank slot.
        assert!(!save.matches(&Stamp::parse("")));
    }

    #[test]
    fn label_round_trip() {
        let save = sample();
        let label = save.label(1999, 12, 3, 21, 5);
        let stamp = Stamp::parse(&label);
        assert_eq!(
            stamp,
            Stamp {
                year: 1999,
                month: 12,
                day: 3,
                hour: 21,
                minute: 5,
                check: i32::from(save.check()),
                sum: i32::from(save.sum()),
                label_byte: 7,
            }
        );
        assert!(save.matches(&stamp));
        assert_eq!(stamp.chapter(), Some("七日目"));
        assert_eq!(
            stamp.caption("伊能", "歩").as_deref(),
            Some("1999年12月 3日21時 5分【伊能 歩】「七日目」")
        );
        let past = Stamp {
            label_byte: 11,
            ..stamp
        };
        assert_eq!(past.caption("伊能", "歩"), None);

        let mut changed = save.clone();
        changed.block[0x300] = 1;
        assert!(!changed.matches(&stamp), "stale stored sum");
        changed.seal();
        assert!(!changed.matches(&stamp), "sum changed");
    }

    #[test]
    fn sum_wraps_at_16_bits() {
        let save = Save::new([0xFF; BLOCK_SIZE]);
        assert_eq!(save.sum(), (0xFF * BLOCK_SIZE % 0x10000) as u16);
        assert_eq!(save.check(), 0);
    }
}
