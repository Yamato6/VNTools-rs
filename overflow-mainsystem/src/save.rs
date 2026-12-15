//! Save files, written by `scrth.dll` (`CScrTh`) into `SAVE\`.
//!
//! * `SYSTEM.BIN`: the system bits, a raw 0x2300-byte buffer
//!   (`FUN_100070d0` writes it, `FUN_10007160` reads it).
//! * `SISGO<nn>.BIN`: a saved game ([`Save`], written by `FUN_1000cd60`,
//!   read by `FUN_1000b4b0`).
//! * `<script>.BIT`: 0x200 bytes of read-message bits for one script, named
//!   after the script running when the game was saved ([`Save::bit_file`]).
//! * `SISGO<nn>.HIS`: the message history (`CURRENT.HIS` at the time of
//!   saving) followed by 8 bytes ([`History`]).
//!
//! The engine writes every field with no padding. Fixed text buffers are
//! UTF-16LE (0x80 bytes) or ANSI (14 bytes) and are kept as raw bytes so a
//! file rebuilds exactly; [`utf16_field`] and [`ansi_field`] read them.
//! Offsets in the field docs are `CScrTh` members.

use thiserror::Error;

/// Size of the system bits (`SYSTEM.BIN`) and of the copy in each save.
pub const SYSTEM_SIZE: usize = 0x2300;
/// Size of a `.BIT` file.
pub const BIT_SIZE: usize = 0x200;
/// Size of a fixed UTF-16 text field.
pub const TEXT_SIZE: usize = 0x80;
/// Size of a name field (ANSI).
pub const NAME_SIZE: usize = 14;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum SaveError {
    #[error("save ends early at offset {0:#x}")]
    Truncated(usize),
    #[error("{count} entries in a list of at most {max} at offset {offset:#x}")]
    TooMany {
        count: u32,
        max: usize,
        offset: usize,
    },
    #[error("{0} bytes left after the end of the save")]
    Trailing(usize),
    #[error("the list of named values does not end with two zero bytes")]
    BadEnd,
}

/// Reads a fixed UTF-16LE buffer up to its first NUL.
pub fn utf16_field(raw: &[u8]) -> String {
    let units: Vec<u16> = raw
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|&u| u != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

/// Reads a fixed ANSI buffer up to its first NUL (bytes, Shift-JIS on a
/// Japanese system).
pub fn ansi_field(raw: &[u8]) -> &[u8] {
    raw.split(|&b| b == 0).next().unwrap_or(&[])
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn bytes(&mut self, n: usize) -> Result<&'a [u8], SaveError> {
        let s = self
            .data
            .get(self.pos..self.pos + n)
            .ok_or(SaveError::Truncated(self.pos))?;
        self.pos += n;
        Ok(s)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], SaveError> {
        Ok(self.bytes(N)?.try_into().unwrap())
    }

    fn u32(&mut self) -> Result<u32, SaveError> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    fn i32(&mut self) -> Result<i32, SaveError> {
        Ok(i32::from_le_bytes(self.array()?))
    }

    fn u16(&mut self) -> Result<u16, SaveError> {
        Ok(u16::from_le_bytes(self.array()?))
    }

    fn count(&mut self, max: usize) -> Result<usize, SaveError> {
        let offset = self.pos;
        let count = self.u32()?;
        if count as usize > max {
            return Err(SaveError::TooMany { count, max, offset });
        }
        Ok(count as usize)
    }

    fn u32s<const N: usize>(&mut self) -> Result<[u32; N], SaveError> {
        let mut out = [0; N];
        for v in &mut out {
            *v = self.u32()?;
        }
        Ok(out)
    }
}

/// A picture placed on a layer: its position and file name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed {
    pub x: i32,
    pub y: i32,
    /// UTF-16 file name, 0x80 bytes.
    pub name: [u8; TEXT_SIZE],
}

impl Placed {
    pub fn name(&self) -> String {
        utf16_field(&self.name)
    }
}

/// A list of placed pictures and the index of the current one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Layer {
    pub current: u32,
    pub pictures: Vec<Placed>,
}

/// A character sprite on screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sprite {
    pub placed: Placed,
    /// The character number (`chr_set`'s first argument), which picks the
    /// voice that moves its mouth.
    pub character: u32,
}

/// A `Manpu` slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manpu {
    pub x: i32,
    pub y: i32,
    pub running: u32,
    pub sequence: u32,
    /// UTF-16 `.MANP` file name, 0x80 bytes.
    pub file: [u8; TEXT_SIZE],
}

impl Default for Manpu {
    fn default() -> Self {
        Self {
            x: 0,
            y: 0,
            running: 0,
            sequence: 0,
            file: [0; TEXT_SIZE],
        }
    }
}

/// The flag buffer of `SYSTEM.BIN` and of each save: bit arrays, bit `n % 8`
/// of byte `n / 8` of their region.
///
/// | Bytes          | Bits                                    | On saving |
/// |----------------|-----------------------------------------|-----------|
/// | `0x000..0x080` | system bits 0..0x3FF (`Setsysbit`)      | ORed      |
/// | `0x080..`      | flags (`Setflag`, `Getflag`, `Resetflag`) | kept    |
/// | `0x100..0x180` | flags 0x400.. (`Setrcflag n` sets 0x400 + n) | ORed |
/// | `0x180..0x280` | choices seen (`FUN_10007bc0`)           | ORed      |
/// | `0x300..0x1300`| not traced                              | copied    |
///
/// "On saving" is what `FUN_10009390` does to `SYSTEM.BIN` with a game's
/// buffer: the persistent regions are merged in, the rest stays per game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Flags<'a>(pub &'a [u8]);

impl Flags<'_> {
    fn bit(&self, base: usize, n: u32) -> bool {
        self.0
            .get(base + n as usize / 8)
            .is_some_and(|b| b & (1 << (n % 8)) != 0)
    }

    /// `Getsysbit n` (n below 0x400).
    pub fn system(&self, n: u32) -> bool {
        n < 0x400 && self.bit(0, n)
    }

    /// `Getflag n`.
    pub fn flag(&self, n: u32) -> bool {
        self.bit(0x80, n)
    }

    /// Whether option `n` of a choice was ever picked.
    pub fn choice_seen(&self, n: u32) -> bool {
        self.bit(0x180, n)
    }

    /// The set bits of a region, as numbers.
    fn set(&self, range: std::ops::Range<usize>) -> Vec<u32> {
        let bytes = self.0.get(range).unwrap_or(&[]);
        (0..bytes.len() as u32 * 8)
            .filter(|&n| bytes[n as usize / 8] & (1 << (n % 8)) != 0)
            .collect()
    }

    /// The system bits that are set.
    pub fn systems_set(&self) -> Vec<u32> {
        self.set(0..0x80)
    }

    /// The flags that are set (`Setrcflag n` shows as 0x400 + n).
    pub fn flags_set(&self) -> Vec<u32> {
        self.set(0x80..0x180)
    }

    /// The choice options that were picked.
    pub fn choices_seen(&self) -> Vec<u32> {
        self.set(0x180..0x280)
    }
}

/// A saved game (`SISGO<nn>.BIN`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Save {
    /// The date as the C runtime's `_strdate` gives it: month, day, year
    /// (two digits).
    pub date: [u16; 3],
    /// Hours, minutes, seconds (`_strtime`).
    pub time: [u16; 3],
    /// Four ANSI names of 14 bytes (`+0x57c0`, `+0x57ce`, `+0x57dc`,
    /// `+0x57ea`); the second and fourth replace `*1` and `*2` in messages.
    pub names: [[u8; NAME_SIZE]; 4],
    /// Background pictures (`+0x264`, `+100`; current `+0x570c`), at most 4.
    pub backgrounds: Layer,
    /// Second picture list (`+0x484`, `+0x284`; current `+0x5764`), at most 4.
    pub overlays: Layer,
    /// The eight `Manpu` slots (`.MANP` animations): position
    /// (`DAT_10056b38`), whether running (`DAT_10056b78`), sequence
    /// (`DAT_10056ba0`) and file (`DAT_10060048`).
    pub manpu: [Manpu; 8],
    /// Character sprites (`+0x8a4`, `+0x4a4`, `+0x8e4`), at most 8.
    pub sprites: Vec<Sprite>,
    /// The running script's file (`+0x904`), and two more texts (`+0x984`,
    /// `+0xa04`).
    pub texts: [[u8; TEXT_SIZE]; 3],
    /// Words `+0xa84` to `+0xa9c`.
    pub words: [u32; 7],
    /// 0x100 bytes at `+0xaa0` and at `+0xba0`.
    pub blocks: [[u8; 0x100]; 2],
    pub word_ca4: u32,
    /// 0x100 bytes at `+0xca8`.
    pub block_ca8: [u8; 0x100],
    pub word_12f0: u32,
    /// The flags ([`Flags`]), the same layout as `SYSTEM.BIN`.
    pub flags: Vec<u8>,
    pub word_1304: u32,
    pub word_1318: u32,
    /// The script machine's values (`+0x1310`, 8 bytes each); value 31's
    /// second word is the instruction pointer.
    pub values: Vec<[u32; 2]>,
    /// Named values (a `std::map` of ANSI names, `+0x132c`).
    pub named: Vec<(Vec<u8>, u32)>,
}

impl Save {
    pub fn parse(data: &[u8]) -> Result<Self, SaveError> {
        let mut r = Reader { data, pos: 0 };
        let date = [r.u16()?, r.u16()?, r.u16()?];
        let time = [r.u16()?, r.u16()?, r.u16()?];
        let names = [r.array()?, r.array()?, r.array()?, r.array()?];
        let layer = |r: &mut Reader| -> Result<Layer, SaveError> {
            let n = r.count(4)?;
            let current = r.u32()?;
            let mut pictures = Vec::with_capacity(n);
            for _ in 0..n {
                let (x, y) = (r.i32()?, r.i32()?);
                pictures.push(Placed {
                    x,
                    y,
                    name: r.array()?,
                });
            }
            Ok(Layer { current, pictures })
        };
        let backgrounds = layer(&mut r)?;
        let overlays = layer(&mut r)?;
        let mut manpu: [Manpu; 8] = Default::default();
        for m in &mut manpu {
            m.x = r.i32()?;
            m.y = r.i32()?;
        }
        for m in &mut manpu {
            m.running = r.u32()?;
        }
        for m in &mut manpu {
            m.sequence = r.u32()?;
        }
        for m in &mut manpu {
            m.file = r.array()?;
        }
        let n = r.count(8)?;
        let mut sprites = Vec::with_capacity(n);
        for _ in 0..n {
            let (x, y) = (r.i32()?, r.i32()?);
            let name = r.array()?;
            let character = r.u32()?;
            sprites.push(Sprite {
                placed: Placed { x, y, name },
                character,
            });
        }
        let texts = [r.array()?, r.array()?, r.array()?];
        let words = r.u32s()?;
        let blocks = [r.array()?, r.array()?];
        let word_ca4 = r.u32()?;
        let block_ca8 = r.array()?;
        let word_12f0 = r.u32()?;
        let flags = r.bytes(SYSTEM_SIZE)?.to_vec();
        let word_1304 = r.u32()?;
        let word_1318 = r.u32()?;
        let n = r.count(data.len() / 8)?;
        let mut values = Vec::with_capacity(n);
        for _ in 0..n {
            values.push([r.u32()?, r.u32()?]);
        }
        let n = r.count(data.len())?;
        let mut named = Vec::with_capacity(n);
        for _ in 0..n {
            let rest = &data[r.pos.min(data.len())..];
            let len = rest
                .iter()
                .position(|&b| b == 0)
                .ok_or(SaveError::Truncated(data.len()))?;
            let name = r.bytes(len)?.to_vec();
            r.bytes(1)?;
            named.push((name, r.u32()?));
        }
        if r.bytes(2)? != [0, 0] {
            return Err(SaveError::BadEnd);
        }
        if r.pos != data.len() {
            return Err(SaveError::Trailing(data.len() - r.pos));
        }
        Ok(Self {
            date,
            time,
            names,
            backgrounds,
            overlays,
            manpu,
            sprites,
            texts,
            words,
            blocks,
            word_ca4,
            block_ca8,
            word_12f0,
            flags,
            word_1304,
            word_1318,
            values,
            named,
        })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for v in self.date.iter().chain(&self.time) {
            out.extend_from_slice(&v.to_le_bytes());
        }
        for n in &self.names {
            out.extend_from_slice(n);
        }
        let u32 = |out: &mut Vec<u8>, v: u32| out.extend_from_slice(&v.to_le_bytes());
        for layer in [&self.backgrounds, &self.overlays] {
            u32(&mut out, layer.pictures.len() as u32);
            u32(&mut out, layer.current);
            for p in &layer.pictures {
                u32(&mut out, p.x as u32);
                u32(&mut out, p.y as u32);
                out.extend_from_slice(&p.name);
            }
        }
        for m in &self.manpu {
            u32(&mut out, m.x as u32);
            u32(&mut out, m.y as u32);
        }
        for m in &self.manpu {
            u32(&mut out, m.running);
        }
        for m in &self.manpu {
            u32(&mut out, m.sequence);
        }
        for m in &self.manpu {
            out.extend_from_slice(&m.file);
        }
        u32(&mut out, self.sprites.len() as u32);
        for s in &self.sprites {
            u32(&mut out, s.placed.x as u32);
            u32(&mut out, s.placed.y as u32);
            out.extend_from_slice(&s.placed.name);
            u32(&mut out, s.character);
        }
        for t in &self.texts {
            out.extend_from_slice(t);
        }
        for w in self.words {
            u32(&mut out, w);
        }
        for b in &self.blocks {
            out.extend_from_slice(b);
        }
        u32(&mut out, self.word_ca4);
        out.extend_from_slice(&self.block_ca8);
        u32(&mut out, self.word_12f0);
        out.extend_from_slice(&self.flags);
        u32(&mut out, self.word_1304);
        u32(&mut out, self.word_1318);
        u32(&mut out, self.values.len() as u32);
        for v in self.values.iter().flatten() {
            u32(&mut out, *v);
        }
        u32(&mut out, self.named.len() as u32);
        for (name, value) in &self.named {
            out.extend_from_slice(name);
            out.push(0);
            u32(&mut out, *value);
        }
        out.extend_from_slice(&[0, 0]);
        out
    }

    /// The running script's file name.
    pub fn script(&self) -> String {
        utf16_field(&self.texts[0])
    }

    /// The `.BIT` file saved with this game: the script's name after its
    /// last `/` with the extension replaced by `.BIT` (`FUN_1000cd60`).
    pub fn bit_file(&self) -> String {
        let script = self.script();
        let base = script.rsplit_once('/').map_or(script.as_str(), |(_, b)| b);
        let stem = base.rsplit_once('.').map_or(base, |(s, _)| s);
        format!("{stem}.BIT")
    }

    /// `MM/DD/YY-hh:mm:ss`, as the load screen shows a slot.
    pub fn timestamp(&self) -> String {
        let [m, d, y] = self.date;
        let [h, mi, s] = self.time;
        format!("{m:02}/{d:02}/{y:02}-{h:02}:{mi:02}:{s:02}")
    }
}

/// `SISGO<nn>.HIS`: the history at the time of saving, then two words
/// (`u16 0`, `u16` from `+0x1ecc`, and one less than `+0x1ed0`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct History {
    /// `CURRENT.HIS` as it was.
    pub current: Vec<u8>,
    pub reserved: u16,
    pub entry: u16,
    pub last: u32,
}

impl History {
    pub fn parse(data: &[u8]) -> Result<Self, SaveError> {
        let split = data
            .len()
            .checked_sub(8)
            .ok_or(SaveError::Truncated(data.len()))?;
        let tail = &data[split..];
        Ok(Self {
            current: data[..split].to_vec(),
            reserved: u16::from_le_bytes([tail[0], tail[1]]),
            entry: u16::from_le_bytes([tail[2], tail[3]]),
            last: u32::from_le_bytes(tail[4..].try_into().unwrap()),
        })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = self.current.clone();
        out.extend_from_slice(&self.reserved.to_le_bytes());
        out.extend_from_slice(&self.entry.to_le_bytes());
        out.extend_from_slice(&self.last.to_le_bytes());
        out
    }
}

/// Whether message `n` is marked read in a `.BIT` file: `message n`
/// (opcode 21, `runscrmod.dll` `FUN_10001f50`) sets bit `n % 8` of byte
/// `n / 8`.
pub fn message_read(bits: &[u8], n: u32) -> bool {
    bits.get(n as usize / 8)
        .is_some_and(|b| b & (1 << (n % 8)) != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: &str) -> [u8; TEXT_SIZE] {
        let mut out = [0; TEXT_SIZE];
        for (i, u) in s.encode_utf16().enumerate() {
            out[i * 2..i * 2 + 2].copy_from_slice(&u.to_le_bytes());
        }
        out
    }

    fn sample() -> Save {
        let mut name = [0; NAME_SIZE];
        name[..4].copy_from_slice("久志".as_bytes()[..4].try_into().unwrap());
        Save {
            date: [12, 15, 26],
            time: [13, 5, 9],
            names: [[0; NAME_SIZE], name, [0; NAME_SIZE], [0; NAME_SIZE]],
            backgrounds: Layer {
                current: 0,
                pictures: vec![Placed {
                    x: 0,
                    y: 0,
                    name: text("BGDATA/op01c.BGD"),
                }],
            },
            overlays: Layer::default(),
            manpu: Default::default(),
            sprites: vec![Sprite {
                placed: Placed {
                    x: -10,
                    y: 4,
                    name: text("CHRDATA/STyuma01aq.CHR"),
                },
                character: 11,
            }],
            texts: [text("SCRIPT/711fu.scr"), [0; TEXT_SIZE], [0; TEXT_SIZE]],
            words: [7; 7],
            blocks: [[0; 0x100]; 2],
            word_ca4: 0,
            block_ca8: [0; 0x100],
            word_12f0: 0,
            flags: vec![0; SYSTEM_SIZE],
            word_1304: 0,
            word_1318: 0,
            values: vec![[1, 2], [3, 4]],
            named: vec![(b"flag".to_vec(), 5)],
        }
    }

    #[test]
    fn round_trip() {
        let save = sample();
        let bytes = save.to_bytes();
        assert_eq!(Save::parse(&bytes).unwrap(), save);
        assert_eq!(save.script(), "SCRIPT/711fu.scr");
        assert_eq!(save.bit_file(), "711fu.BIT");
        assert_eq!(save.timestamp(), "12/15/26-13:05:09");
        assert_eq!(save.sprites[0].placed.name(), "CHRDATA/STyuma01aq.CHR");
        assert_eq!(ansi_field(&save.names[1]), &"久志".as_bytes()[..4]);
    }

    #[test]
    fn errors() {
        let bytes = sample().to_bytes();
        assert_eq!(
            Save::parse(&bytes[..bytes.len() - 1]),
            Err(SaveError::Truncated(bytes.len() - 2))
        );
        let mut long = bytes.clone();
        long.push(0);
        assert_eq!(Save::parse(&long), Err(SaveError::Trailing(1)));
        let mut many = bytes;
        many[12 + 4 * NAME_SIZE] = 5;
        assert!(matches!(
            Save::parse(&many),
            Err(SaveError::TooMany { count: 5, .. })
        ));
    }

    #[test]
    fn flags() {
        let mut buf = vec![0u8; SYSTEM_SIZE];
        buf[0] = 0b100;
        buf[0x80 + 1] = 1;
        buf[0x100] = 2;
        buf[0x180] = 1;
        let f = Flags(&buf);
        assert!(f.system(2) && !f.system(1) && !f.system(0x400));
        assert!(f.flag(8) && f.flag(0x401));
        assert!(f.choice_seen(0));
        assert_eq!(f.systems_set(), [2]);
        assert_eq!(f.flags_set(), [8, 0x401]);
        assert_eq!(f.choices_seen(), [0]);
    }

    #[test]
    fn history_and_bits() {
        let h = History {
            current: vec![1, 2, 3],
            reserved: 0,
            entry: 4,
            last: 9,
        };
        assert_eq!(History::parse(&h.to_bytes()).unwrap(), h);
        assert!(message_read(&[0b10], 1));
        assert!(!message_read(&[0b10], 0));
        assert!(!message_read(&[], 3));
    }
}
