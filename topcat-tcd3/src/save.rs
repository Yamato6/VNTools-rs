//! Start-up list (`AO_VO.TSD`), global system data (`SAVE\SYSTEM.DAT`) and
//! save slots (`SAVE\SAVEnnn.DAT`).
//!
//! None of these are encrypted as a whole; the engine only hides a few
//! fields by adding a per-index constant. Every reader here has a matching
//! writer, so a file read and written back is byte for byte the same.

use crate::lz;
use thiserror::Error;

/// Errors produced while reading these files.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum SaveError {
    #[error("file is {got} bytes, expected {expected}")]
    Size { got: usize, expected: usize },
    #[error("signature is not {0:?}")]
    Signature(&'static str),
    #[error("version {0}, expected 100")]
    Version(u32),
    #[error("start-up record at byte {0} is not terminated")]
    Unterminated(usize),
    #[error("thumbnail: {0}")]
    Thumbnail(String),
}

/// A stored name: Shift-JIS up to the first NUL.
pub fn c_str(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    encoding_rs::SHIFT_JIS.decode(&bytes[..end]).0.into_owned()
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

fn put_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn words<const N: usize>(b: &[u8], at: usize) -> [u32; N] {
    std::array::from_fn(|i| u32_at(b, at + 4 * i))
}

/// Adds `step * i` to word `i` (wrapping); `step` is negated to undo it.
fn shift_words(words: &mut [u32], step: u32) {
    for (i, w) in words.iter_mut().enumerate() {
        *w = w.wrapping_add(step.wrapping_mul(i as u32));
    }
}

/// Adds `step * i` to byte `i`.
fn shift_bytes(bytes: &mut [u8], step: u8) {
    for (i, b) in bytes.iter_mut().enumerate() {
        *b = b.wrapping_add(step.wrapping_mul(i as u8));
    }
}

/// Adds `step * k` to every byte (`k` is the record index).
fn shift_all(bytes: &mut [u8], step: u8, k: usize) {
    let add = step.wrapping_mul(k as u8);
    for b in bytes {
        *b = b.wrapping_add(add);
    }
}

// ---------------------------------------------------------------------------
// AO_VO.TSD

/// Record key of a pack name in the start-up list.
pub const STARTUP_PACK: u8 = 10;

/// `AO_VO.TSD` (`Tsd_LoadStartup`, `0x431910`): the file is named after the
/// executable. Every byte is rotated right by one; the result is a list of
/// `key, NUL-terminated name` records ended by a zero key. Key 10 names a
/// pack (`.TCD` is appended), opened in order; keys 1–4 name the folders
/// the engine puts in front of a file name without a `\` (1 scripts, 2
/// system, 3 images, 4 sound; `Path_WithFolder`, `0x435bb0`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Startup {
    /// `(key, name)` in file order.
    pub records: Vec<(u8, String)>,
}

impl Startup {
    pub fn parse(data: &[u8]) -> Result<Self, SaveError> {
        let plain: Vec<u8> = data.iter().map(|b| b.rotate_right(1)).collect();
        let mut records = Vec::new();
        let mut at = 0;
        while at < plain.len() && plain[at] != 0 {
            let key = plain[at];
            let rest = &plain[at + 1..];
            let end = rest
                .iter()
                .position(|&b| b == 0)
                .ok_or(SaveError::Unterminated(at))?;
            records.push((key, String::from_utf8_lossy(&rest[..end]).into_owned()));
            at += end + 2;
        }
        Ok(Self { records })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut plain = Vec::new();
        for (key, name) in &self.records {
            plain.push(*key);
            plain.extend_from_slice(name.as_bytes());
            plain.push(0);
        }
        plain.push(0);
        plain.iter().map(|b| b.rotate_left(1)).collect()
    }

    /// Pack names, in the order the engine opens them.
    pub fn packs(&self) -> impl Iterator<Item = &str> {
        self.records
            .iter()
            .filter(|(k, _)| *k == STARTUP_PACK)
            .map(|(_, n)| n.as_str())
    }

    /// The folder name for key 1–4.
    pub fn folder(&self, key: u8) -> Option<&str> {
        self.records
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, n)| n.as_str())
    }
}

// ---------------------------------------------------------------------------
// SYSTEM.DAT

/// Size of the `TSD` header in front of the system data.
pub const HEADER_SIZE: usize = 0x1C;
/// Size of the system data block (`0x4dcf40`…`0x4e84ac`).
pub const SYSTEM_DATA_SIZE: usize = 0xB56C;
/// Size of a save state (`State_Snapshot`, `0x408690`).
pub const STATE_SIZE: usize = 0x2A8C;
/// Size of a save slot's header.
pub const SLOT_HEADER_SIZE: usize = 0x40;

const SYS_STEP: u32 = 0x025E_61AC;
const Z_STEP: u32 = 0x1E5A_2907;
const VAR_STEP: u32 = 0x62A9_3E55;
const FLAG_STEP: u32 = 0x46FD_CA10;

/// The 28-byte header of `SYSTEM.DAT` (`0x4e84c0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TsdHeader {
    /// Always 100; any other value makes the engine rebuild the file.
    pub version: u32,
    /// 302 in this release (🔶 build number).
    pub build: u32,
    /// Size of the system data block (`0xB56C`).
    pub system_size: u32,
    /// `SLOT_HEADER_SIZE + state_size`.
    pub slot_size: u32,
    /// Size of a save state (`0x2A8C`).
    pub state_size: u32,
    /// Bytes between the state and the thumbnail in a slot (0).
    pub extra: u32,
}

impl TsdHeader {
    fn parse(b: &[u8]) -> Result<Self, SaveError> {
        if &b[..4] != b"TSD\0" {
            return Err(SaveError::Signature("TSD"));
        }
        let h = Self {
            version: u32_at(b, 4),
            build: u32_at(b, 8),
            system_size: u32_at(b, 12),
            slot_size: u32_at(b, 16),
            state_size: u32_at(b, 20),
            extra: u32_at(b, 24),
        };
        if h.version != 100 {
            return Err(SaveError::Version(h.version));
        }
        Ok(h)
    }

    fn write(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(b"TSD\0");
        for v in [
            self.version,
            self.build,
            self.system_size,
            self.slot_size,
            self.state_size,
            self.extra,
        ] {
            put_u32(out, v);
        }
    }
}

/// Indexes into [`SystemData::settings`] (the config block at `0x4e84e0`).
pub mod setting {
    /// 1 once the opening movie (`TITLE.DAT`) has played; later starts
    /// show only the logo (`Title_LogoAndMovie`, `0x433b60`).
    pub const MOVIE_SEEN: usize = 0;
    /// Music volume, 0–100 (slots 8–15).
    pub const BGM_VOLUME: usize = 1;
    /// Voice volume, 0–100 (slots 0–7).
    pub const VOICE_VOLUME: usize = 2;
    /// Sound effect volume, 0–100 (slots 16–23).
    pub const SE_VOLUME: usize = 3;
    /// Mute flags of the three volumes.
    pub const BGM_MUTE: usize = 4;
    pub const VOICE_MUTE: usize = 5;
    pub const SE_MUTE: usize = 6;
    /// Skip mode (🔶 which text it skips).
    pub const SKIP: usize = 8;
    /// Text delay, 0–100 (default 30); the config slider shows
    /// `100 − value`, and the message drawing reads it.
    pub const TEXT_DELAY: usize = 9;
    /// 0–100, default 50: sets two waits, 100 and 500 ms at 50, 0 and 0
    /// at 0, 300 and 1500 at 100 (`0x417520`; 🔶 auto mode).
    pub const AUTO_WAIT: usize = 10;
    /// Message window opacity in percent, default 70.
    pub const WINDOW_OPACITY: usize = 11;
    /// When 0, reaching an unread line stops skipping (`ReadFlag_MarkLine`).
    pub const SKIP_UNREAD: usize = 14;
    /// 0 horizontal window (`NOR1`), 1 vertical writing (`NOR2`).
    pub const VERTICAL_TEXT: usize = 16;
    /// Number of entries in [`SystemData::scenes`](super::SystemData::scenes).
    pub const SCENE_COUNT: usize = 23;
}

/// One of the 200 reserved records (no code reads them besides the save
/// and load of `SYSTEM.DAT`). The name is stored with `0x25 * index`
/// added to every byte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub values: [u32; 3],
    pub name: [u8; 32],
}

/// `SAVE\SYSTEM.DAT` (`SystemData_Transfer`, `0x41d090`): what outlives a
/// play-through. Values are decoded (the hiding constants removed).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemData {
    pub header: TsdHeader,
    /// Last slot saved per save book (`slot << 16 | slot within the
    /// book`, `-1` for none; 🔶 book = `0x4659c4`).
    pub last_slots: [u32; 3],
    /// The configuration, see [`setting`].
    pub settings: [u32; 100],
    /// `SYS` variables (`0x5302e0`), stored minus `0x25E61AC * i`.
    pub sys_vars: [u32; 50],
    /// `Z` flag words (`0x5303c0`), stored minus `0x1E5A2907 * i`.
    pub z_flags: [u32; 10],
    /// One bit per `SET_GM` entry, set when the CG is shown
    /// (`CgSeen_Mark`, `0x4105b0`).
    pub cg_seen: [u32; 32],
    /// One bit per global source line, set when it is read
    /// (`ReadFlag_MarkLine`, `0x40bbc0`).
    pub read_lines: Vec<u8>,
    pub records: Vec<Record>,
    /// Scenes visited (`0x4e74ac`), as [`scene_id`] numbers, in the order
    /// they were left; the first [`setting::SCENE_COUNT`] entries are used.
    /// The `SC` handler (`0x413380`) appends the scene it leaves when the
    /// scene is not listed yet; entering a scene that is not listed sets
    /// the unread bit (2) of `0x4f87b8`. Labels that are not scene names
    /// (`INITIALIZE`, `INIT_WORK`) are not listed; the prologue
    /// `S0-R0-00-A` is scene 0. The engine does not check the count
    /// against the 1024 entries.
    pub scenes: Vec<u32>,
}

const READ_LINES_SIZE: usize = 0x8000;
const RECORDS: usize = 200;
const SCENES: usize = 0x400;

impl SystemData {
    pub fn parse(data: &[u8]) -> Result<Self, SaveError> {
        let expected = HEADER_SIZE + SYSTEM_DATA_SIZE;
        if data.len() != expected {
            return Err(SaveError::Size {
                got: data.len(),
                expected,
            });
        }
        let header = TsdHeader::parse(data)?;
        let b = &data[HEADER_SIZE..];
        let mut sys_vars: [u32; 50] = words(b, 0x19C);
        shift_words(&mut sys_vars, SYS_STEP);
        let mut z_flags: [u32; 10] = words(b, 0x264);
        shift_words(&mut z_flags, Z_STEP);
        let mut at = 0x30C + READ_LINES_SIZE;
        let records = (0..RECORDS)
            .map(|i| {
                let mut name: [u8; 32] = b[at + 12..at + 44].try_into().unwrap();
                shift_all(&mut name, 0x25u8.wrapping_neg(), i);
                let r = Record {
                    values: words(b, at),
                    name,
                };
                at += 44;
                r
            })
            .collect();
        Ok(Self {
            header,
            last_slots: words(b, 0),
            settings: words(b, 0x0C),
            sys_vars,
            z_flags,
            cg_seen: words(b, 0x28C),
            read_lines: b[0x30C..0x30C + READ_LINES_SIZE].to_vec(),
            records,
            scenes: (0..SCENES).map(|i| u32_at(b, at + 4 * i)).collect(),
        })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(HEADER_SIZE + SYSTEM_DATA_SIZE);
        self.header.write(&mut out);
        let mut sys = self.sys_vars;
        shift_words(&mut sys, SYS_STEP.wrapping_neg());
        let mut z = self.z_flags;
        shift_words(&mut z, Z_STEP.wrapping_neg());
        for w in self
            .last_slots
            .iter()
            .chain(&self.settings)
            .chain(&sys)
            .chain(&z)
            .chain(&self.cg_seen)
        {
            put_u32(&mut out, *w);
        }
        out.extend_from_slice(&self.read_lines);
        for (i, r) in self.records.iter().enumerate() {
            for v in r.values {
                put_u32(&mut out, v);
            }
            let mut name = r.name;
            shift_all(&mut name, 0x25, i);
            out.extend_from_slice(&name);
        }
        self.scenes.iter().for_each(|v| put_u32(&mut out, *v));
        out
    }

    /// Whether global source line `line` has been read.
    pub fn line_read(&self, line: usize) -> bool {
        self.read_lines
            .get(line / 8)
            .is_some_and(|b| b & (1 << (line % 8)) != 0)
    }

    /// The scenes visited, as many as [`setting::SCENE_COUNT`] says.
    pub fn scenes_visited(&self) -> &[u32] {
        let n = (self.settings[setting::SCENE_COUNT] as usize).min(self.scenes.len());
        &self.scenes[..n]
    }

    /// Number of lines marked read.
    pub fn lines_read(&self) -> u32 {
        self.read_lines.iter().map(|b| b.count_ones()).sum()
    }
}

// ---------------------------------------------------------------------------
// SAVEnnn.DAT

/// The 64-byte header of a save slot (`0x4f5b40`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotHeader {
    /// 100 once the slot is written completely.
    pub version: u32,
    /// Local time of the save (`SaveSlot_StampTime`, `0x41d4c0`).
    pub year: u32,
    pub month: u32,
    pub day: u32,
    pub weekday: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    /// The season being played, 0 始業式, 1 spring, 2 summer, 3 autumn,
    /// 4 winter, 5 the extra story: `0x52fbfc − 1`, which the title's
    /// season select sets to the row chosen (`0x409a24`) and a load sets
    /// back from this word (`SaveLoad_Screen`).
    pub season: u32,
    /// Words 9–15; word 11 is the thumbnail's unpacked size.
    pub rest: [u32; 7],
}

/// Indexes into [`State::info`] (state words 1–9, `State_Snapshot`).
/// A load stages them (`State_Restore`) and applies them in `0x4144e0`.
pub mod info {
    /// Always 0 when saved; nothing reads it back.
    pub const ZERO: usize = 0;
    /// Byte offset of the current statement in the script (`0x5322f0`).
    /// Not used by a load, which seeks by [`LINE`].
    pub const PC: usize = 1;
    /// Source line of the current statement (`0x52ffd8`); a load jumps to
    /// the statement with this line number (`Vm_Jump`, `0x40b720`).
    pub const LINE: usize = 2;
    /// First line of the message page on screen (`0x52ffdc`). When it
    /// differs from [`LINE`], a load runs again the message blocks of the
    /// last history record to fill the window (`0x411130`).
    pub const PAGE_LINE: usize = 3;
    /// Picture layers in use (`0x52f0b8`).
    pub const LAYERS: usize = 4;
    /// Session without the cockpit (`0x52f0dc`); always 0 in the game.
    /// A load stages it in `0x520184`, and only a 1 there makes the game
    /// start (`0x40c330`) set it: sound keeps playing, `SYS00` is 0 so
    /// `INIT` skips building the windows, the cockpit buttons are not
    /// built and the shortcut keys do nothing (`0x4164e0`). Nothing else
    /// sets it, so the game's own saves hold 0.
    pub const NO_COCKPIT: usize = 5;
    /// `CALL` depth, 0–3 (`0x4f8814`).
    pub const CALL_DEPTH: usize = 6;
    /// Message window (`0x52f0ec`): a load keeps 3 and otherwise picks 1
    /// or 2 from [`setting::VERTICAL_TEXT`](super::setting::VERTICAL_TEXT).
    pub const WINDOW: usize = 7;
    /// `IF` nesting depth (`0x532320`).
    pub const IF_DEPTH: usize = 8;
}

/// The scene number of a label such as `S1-R0-01-A`
/// (`0x413380`): the digits at 1, 4, 6 and 7 read as one number, times
/// 100, plus the letter at 9 minus `'A'`. `None` when those places are
/// not digits (the engine then stores −2).
pub fn scene_id(label: &str) -> Option<u32> {
    let b = label.as_bytes();
    let digits = [1, 4, 6, 7].map(|i| b.get(i).copied().filter(u8::is_ascii_digit));
    let mut n = 0u32;
    for d in digits {
        n = n * 10 + u32::from(d? - b'0');
    }
    // The engine adds the byte at 9 (whatever it is) and the constant
    // folds in 'A' and the digits' ASCII bias.
    let letter = u32::from(b.get(9).copied().unwrap_or(0));
    Some((n * 100 + letter).wrapping_sub(u32::from(b'A')))
}

/// A named entry with numbers in front, as the state stores layers, call
/// frames and sound channels. Names are decoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named<const N: usize, const L: usize> {
    pub values: [u32; N],
    pub name: [u8; L],
}

/// A save state (`State_Snapshot`, `0x408690`; read back by
/// `State_Restore`, `0x408ac0`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct State {
    /// Words 1–9 (word 0 is the state size), see [`info`].
    pub info: [u32; 9],
    /// The current script, `folder\name`.
    pub script: [u8; 32],
    /// Script variables (`0x531100`), stored minus `0x62A93E55 * i`.
    pub vars: Vec<u32>,
    /// Flag words `S` (`0x531e20`), stored plus `0x46FDCA10 * i`.
    pub flags: Vec<u32>,
    /// The 32 picture layers (`0x51dc80`): 13 words and a 64-byte file
    /// name stored plus `0x25 * byte index`.
    pub layers: Vec<Named<13, 64>>,
    /// `CALL` frames (`0x4f5f00`): the line to return to, the pack's
    /// script index or −1 for a script named by path, and a 32-byte
    /// script name stored plus `0x11 * frame`. `RET` resets a frame to
    /// −1, −1 and zeros (`0x40e850`).
    pub calls: Vec<Named<2, 32>>,
    /// 0xC08 bytes: `1`, the number of history records walked, then the
    /// newest 0xC00 bytes of the message history chain. A record is
    /// `link, window, n, script, n words` (written by `0x40bd70`), `link`
    /// being the word index of the record before, `window` 1 for the
    /// `NOR` windows and 2 for the `EVENT` one, `script` the pack index of
    /// the script, and the words the byte offsets of the message blocks
    /// (name records) on one page.
    pub history: Vec<u8>,
    /// The 32 sound channels (`0x4b9b60`): 8 words and a 32-byte file
    /// name stored plus `0x3D * byte index`.
    pub sounds: Vec<Named<8, 32>>,
    /// 100 words from `0x52f100`, stored minus `0x62A93E55 * i`. Word 0
    /// is the current scene ([`scene_id`] of the last label); the engine
    /// only ever clears, saves and loads the others, so they are 0.
    pub locals: Vec<u32>,
}

impl State {
    fn parse(b: &[u8]) -> Self {
        let mut script: [u8; 32] = b[0x28..0x48].try_into().unwrap();
        shift_bytes(&mut script, 0x11u8.wrapping_neg());
        let mut vars: Vec<u32> = (0..256).map(|i| u32_at(b, 0x48 + 4 * i)).collect();
        shift_words(&mut vars, VAR_STEP);
        let mut flags: Vec<u32> = (0..99).map(|i| u32_at(b, 0x448 + 4 * i)).collect();
        shift_words(&mut flags, FLAG_STEP.wrapping_neg());
        let layers = (0..32)
            .map(|i| {
                let at = 0x5D4 + 116 * i;
                let mut name: [u8; 64] = b[at + 52..at + 116].try_into().unwrap();
                shift_bytes(&mut name, 0x25u8.wrapping_neg());
                Named {
                    values: words(b, at),
                    name,
                }
            })
            .collect();
        let calls = (0..4)
            .map(|i| {
                let at = 0x1454 + 40 * i;
                let mut name: [u8; 32] = b[at + 8..at + 40].try_into().unwrap();
                shift_all(&mut name, 0x11u8.wrapping_neg(), i);
                Named {
                    values: words(b, at),
                    name,
                }
            })
            .collect();
        let sounds = (0..32)
            .map(|i| {
                let at = 0x20FC + 64 * i;
                let mut name: [u8; 32] = b[at + 32..at + 64].try_into().unwrap();
                shift_bytes(&mut name, 0x3Du8.wrapping_neg());
                Named {
                    values: words(b, at),
                    name,
                }
            })
            .collect();
        let mut locals: Vec<u32> = (0..100).map(|i| u32_at(b, 0x28FC + 4 * i)).collect();
        shift_words(&mut locals, VAR_STEP);
        Self {
            info: std::array::from_fn(|i| u32_at(b, 4 + 4 * i)),
            script,
            vars,
            flags,
            layers,
            calls,
            history: b[0x14F4..0x20FC].to_vec(),
            sounds,
            locals,
        }
    }

    fn write(&self, out: &mut Vec<u8>) {
        let start = out.len();
        put_u32(out, STATE_SIZE as u32);
        for v in self.info {
            put_u32(out, v);
        }
        let mut script = self.script;
        shift_bytes(&mut script, 0x11);
        out.extend_from_slice(&script);
        let mut vars = self.vars.clone();
        shift_words(&mut vars, VAR_STEP.wrapping_neg());
        let mut flags = self.flags.clone();
        shift_words(&mut flags, FLAG_STEP);
        for w in vars.iter().chain(&flags) {
            put_u32(out, *w);
        }
        for l in &self.layers {
            l.values.iter().for_each(|v| put_u32(out, *v));
            let mut name = l.name;
            shift_bytes(&mut name, 0x25);
            out.extend_from_slice(&name);
        }
        for (i, c) in self.calls.iter().enumerate() {
            c.values.iter().for_each(|v| put_u32(out, *v));
            let mut name = c.name;
            shift_all(&mut name, 0x11, i);
            out.extend_from_slice(&name);
        }
        out.extend_from_slice(&self.history);
        for s in &self.sounds {
            s.values.iter().for_each(|v| put_u32(out, *v));
            let mut name = s.name;
            shift_bytes(&mut name, 0x3D);
            out.extend_from_slice(&name);
        }
        let mut locals = self.locals.clone();
        shift_words(&mut locals, VAR_STEP.wrapping_neg());
        locals.iter().for_each(|v| put_u32(out, *v));
        debug_assert_eq!(out.len() - start, STATE_SIZE);
    }

    /// The records of [`State::history`], oldest first; the walk stops at
    /// the first record with no words or that runs past the block.
    pub fn history_records(&self) -> Vec<HistoryRecord> {
        let words: Vec<u32> = (8..self.history.len())
            .step_by(4)
            .map(|at| u32_at(&self.history, at))
            .collect();
        let mut records = Vec::new();
        let mut i = 0;
        while i + 4 <= words.len() {
            let n = words[i + 2] as usize;
            let end = i + 4 + n;
            if n == 0 || end > words.len() {
                break;
            }
            records.push(HistoryRecord {
                link: words[i],
                window: words[i + 1],
                script: words[i + 3],
                offsets: words[i + 4..end].to_vec(),
            });
            i = end;
        }
        records
    }
}

/// One page of the message history (`0x40bd70`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryRecord {
    /// Word index of the record before in the engine's chain.
    pub link: u32,
    /// 1 for the `NOR` windows, 2 for the `EVENT` one.
    pub window: u32,
    /// Pack index of the script.
    pub script: u32,
    /// Byte offsets of the page's message blocks (their name records).
    pub offsets: Vec<u32>,
}

/// Thumbnail size: 160×120 BGR, rows top-down.
pub const THUMB_WIDTH: usize = 160;
pub const THUMB_HEIGHT: usize = 120;

/// The thumbnail block after the state: `"TCTH"`, packed size, unpacked
/// size, then the LZ of [`crate::lz`] (`Thumb_Pack`, `0x41d7a0`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thumbnail {
    pub packed: Vec<u8>,
    pub unpacked_size: u32,
}

impl Thumbnail {
    /// The pixels, BGR, rows top-down.
    pub fn bgr(&self) -> Result<Vec<u8>, SaveError> {
        lz::unpack(&self.packed, self.unpacked_size as usize)
            .map_err(|e| SaveError::Thumbnail(e.to_string()))
    }
}

/// `SAVE\SAVEnnn.DAT` (`SaveSlot_Transfer`, `0x41dcf0`): slot `n − 1`.
/// Slots are `index + (page + book × 10) × 10`; slot `300 + book` is the
/// quick save (🔶 book).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveSlot {
    pub header: SlotHeader,
    pub state: State,
    pub thumbnail: Option<Thumbnail>,
}

impl SaveSlot {
    pub fn parse(data: &[u8]) -> Result<Self, SaveError> {
        let min = SLOT_HEADER_SIZE + STATE_SIZE;
        if data.len() < min {
            return Err(SaveError::Size {
                got: data.len(),
                expected: min,
            });
        }
        let h: [u32; 16] = words(data, 0);
        if h[0] != 100 {
            return Err(SaveError::Version(h[0]));
        }
        let header = SlotHeader {
            version: h[0],
            year: h[1],
            month: h[2],
            day: h[3],
            weekday: h[4],
            hour: h[5],
            minute: h[6],
            second: h[7],
            season: h[8],
            rest: h[9..].try_into().unwrap(),
        };
        let state = State::parse(&data[SLOT_HEADER_SIZE..min]);
        let tail = &data[min..];
        let thumbnail = if tail.len() >= 12 {
            if &tail[..4] != b"TCTH" {
                return Err(SaveError::Signature("TCTH"));
            }
            let packed_size = u32_at(tail, 4) as usize;
            let packed = tail
                .get(12..12 + packed_size)
                .ok_or(SaveError::Thumbnail("packed data is cut short".into()))?
                .to_vec();
            Some(Thumbnail {
                packed,
                unpacked_size: u32_at(tail, 8),
            })
        } else {
            None
        };
        Ok(Self {
            header,
            state,
            thumbnail,
        })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let h = &self.header;
        let mut out = Vec::new();
        for v in [
            h.version, h.year, h.month, h.day, h.weekday, h.hour, h.minute, h.second, h.season,
        ]
        .iter()
        .chain(&h.rest)
        {
            put_u32(&mut out, *v);
        }
        self.state.write(&mut out);
        if let Some(t) = &self.thumbnail {
            out.extend_from_slice(b"TCTH");
            put_u32(&mut out, t.packed.len() as u32);
            put_u32(&mut out, t.unpacked_size);
            out.extend_from_slice(&t.packed);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_round_trips() {
        let s = Startup {
            records: vec![
                (1, "TXT".into()),
                (3, "GD".into()),
                (STARTUP_PACK, "DATA2".into()),
                (STARTUP_PACK, "DATA".into()),
            ],
        };
        let bytes = s.to_bytes();
        assert_eq!(Startup::parse(&bytes).unwrap(), s);
        assert_eq!(s.packs().collect::<Vec<_>>(), ["DATA2", "DATA"]);
        assert_eq!(s.folder(3), Some("GD"));
    }

    #[test]
    fn scene_ids_follow_the_label_handler() {
        // 0x413380: digits 1, 4, 6, 7 times 100, plus the letter at 9
        // minus 'A'.
        assert_eq!(scene_id("S1-R0-01-A"), Some(100_100));
        assert_eq!(scene_id("S1-R0-00-A"), Some(100_000));
        assert_eq!(scene_id("S4-R2-13-C"), Some(4_213 * 100 + 2));
        assert_eq!(scene_id("INITIALIZE"), None);
        assert_eq!(scene_id("S1"), None);
    }

    #[test]
    fn slot_round_trips() {
        let mut data = Vec::new();
        for v in [100u32, 2009, 11, 2, 1, 12, 34, 56, 7] {
            put_u32(&mut data, v);
        }
        data.resize(SLOT_HEADER_SIZE, 0);
        let mut state = vec![0u8; STATE_SIZE];
        state[..4].copy_from_slice(&(STATE_SIZE as u32).to_le_bytes());
        for (i, b) in state.iter_mut().enumerate().skip(4) {
            *b = (i * 7) as u8;
        }
        data.extend_from_slice(&state);
        let pixels = vec![0x40u8; THUMB_WIDTH * THUMB_HEIGHT * 3];
        // A literal byte, then runs of 18 bytes copied from 1 back.
        let mut items: Vec<Option<u16>> = vec![None];
        let mut produced = 1;
        while produced < pixels.len() {
            let n = (pixels.len() - produced).min(18);
            items.push(Some((1u16 << 4) | (n as u16 - 3)));
            produced += n;
        }
        let mut packed = Vec::new();
        for group in items.chunks(8) {
            packed.push(
                group
                    .iter()
                    .enumerate()
                    .fold(0u8, |f, (bit, item)| f | (u8::from(item.is_none()) << bit)),
            );
            for item in group {
                match item {
                    None => packed.push(0x40),
                    Some(w) => packed.extend_from_slice(&w.to_le_bytes()),
                }
            }
        }
        data.extend_from_slice(b"TCTH");
        put_u32(&mut data, packed.len() as u32);
        put_u32(&mut data, pixels.len() as u32);
        data.extend_from_slice(&packed);

        let slot = SaveSlot::parse(&data).unwrap();
        assert_eq!(slot.header.year, 2009);
        assert_eq!(slot.state.layers.len(), 32);
        assert_eq!(slot.thumbnail.as_ref().unwrap().bgr().unwrap(), pixels);
        assert_eq!(slot.to_bytes(), data);
    }
}
