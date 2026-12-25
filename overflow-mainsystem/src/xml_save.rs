//! Saves of サマー・ラディッシュ・バケーション！！: `SAVE\GLOBAL.DAT` and
//! `SAVE\LOCALnnnn.DAT`, written by `SCRIPT.mod` into streams the host
//! opens (`ENGINE.INI` `[SaveFile]` names the files).
//!
//! * [`GlobalData`]: the `GLOBAL` variables and, per script file, its
//!   `GSCRIPT` flags (the "already read" and "already chosen" marks).
//!   Host message `0x13` writes it (`Global_Save` `0x1000e220`), `0x15`
//!   reads it (`Global_Load` `0x1000f260`).
//! * [`LocalData`]: a game, as the list of steps the interpreter recorded
//!   (resource positions, calls, checkpoints with the `LOCAL`s that
//!   changed).
//!   Message `0x14` writes it (`History_Save` `0x10001e20`), `0x16` reads
//!   it (`History_Load` `0x10004e70`).
//!
//! Both are little-endian, with UTF-16LE text after a `u16` length in
//! units, and end with a 4-byte mark (`GLBL`, `BKLG`) that the loaders
//! check first, by seeking to 4 bytes before the end.

use std::collections::BTreeMap;

use thiserror::Error;

/// Last 4 bytes of `GLOBAL.DAT` (`0x10021760`).
pub const GLOBAL_MARK: &[u8; 4] = b"GLBL";
/// Last 4 bytes of a `LOCALnnnn.DAT` (`0x1002126c`).
pub const LOCAL_MARK: &[u8; 4] = b"BKLG";
/// Longest name the loaders accept, in UTF-16 units.
pub const MAX_NAME: usize = 0xFFF;
/// Ends a list of names or keys.
const END: u16 = 0xFFFF;
/// Ends the records of a [`LocalData`].
const LOCAL_END: u16 = 0x8000;

#[derive(Debug, Clone, Error, PartialEq, Eq)]
pub enum XmlSaveError {
    #[error("the file does not end with {0:?}")]
    NoMark(&'static str),
    #[error("save ends early at offset {0:#x}")]
    Truncated(usize),
    #[error("name of {len} units at offset {offset:#x} (the engine stops at {MAX_NAME})")]
    LongName { len: usize, offset: usize },
    #[error("{0} bytes between the end of the data and the mark")]
    Trailing(usize),
}

/// A value as `SCRIPT.mod` saves it (`Value_Write` `0x10005e90`,
/// `Value_Read` `0x100060e0`): a `u16` tag, then its data.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// `INT`. Written as the tag alone, `0x8000 | (n & 0x7FFF)`, when
    /// -0x4000 <= n < 0x4000; otherwise tag 1 and an `i32`.
    Int(i32),
    /// Tag 2: `STR`, `u16` length then UTF-16 units.
    Str(String),
    /// Tag 3: `BOOL`, a `u32` (the engine tests it against 0).
    Bool(u32),
    /// Tag 4: `FLOAT`, the bits of an `f32`.
    Float(u32),
    /// Any other tag below `0x8000` (0 for `NIL`): no data.
    Nil(u16),
}

impl Value {
    pub fn as_int(&self) -> Option<i32> {
        match self {
            Value::Int(n) => Some(*n),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_float(&self) -> Option<f32> {
        match self {
            Value::Float(bits) => Some(f32::from_bits(*bits)),
            _ => None,
        }
    }

    fn read(r: &mut Reader) -> Result<Self, XmlSaveError> {
        let tag = r.u16()?;
        Ok(if tag & 0x8000 != 0 {
            if tag & 0x4000 == 0 {
                Value::Int(i32::from(tag & 0x3FFF))
            } else {
                Value::Int((u32::from(tag) | 0xFFFF_8000) as i32)
            }
        } else {
            match tag {
                1 => Value::Int(r.i32()?),
                2 => {
                    let len = usize::from(r.u16()?);
                    Value::Str(r.text(len)?)
                }
                3 => Value::Bool(r.u32()?),
                4 => Value::Float(r.u32()?),
                _ => Value::Nil(tag),
            }
        })
    }

    fn write(&self, out: &mut Vec<u8>) {
        match self {
            Value::Int(n) if (-0x4000..0x4000).contains(n) => {
                put_u16(out, 0x8000 | (*n as u16 & 0x7FFF));
            }
            Value::Int(n) => {
                put_u16(out, 1);
                out.extend_from_slice(&n.to_le_bytes());
            }
            Value::Str(s) => {
                put_u16(out, 2);
                put_text(out, s);
            }
            Value::Bool(v) => {
                put_u16(out, 3);
                out.extend_from_slice(&v.to_le_bytes());
            }
            Value::Float(bits) => {
                put_u16(out, 4);
                out.extend_from_slice(&bits.to_le_bytes());
            }
            Value::Nil(tag) => put_u16(out, *tag),
        }
    }
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], XmlSaveError> {
        let end = self
            .pos
            .checked_add(n)
            .filter(|&e| e <= self.data.len())
            .ok_or(XmlSaveError::Truncated(self.pos))?;
        let bytes = &self.data[self.pos..end];
        self.pos = end;
        Ok(bytes)
    }

    fn u16(&mut self) -> Result<u16, XmlSaveError> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    fn u32(&mut self) -> Result<u32, XmlSaveError> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn i32(&mut self) -> Result<i32, XmlSaveError> {
        Ok(self.u32()? as i32)
    }

    fn text(&mut self, len: usize) -> Result<String, XmlSaveError> {
        let units: Vec<u16> = self
            .take(len * 2)?
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        Ok(String::from_utf16_lossy(&units))
    }

    /// A name after its length, which the caller has read.
    fn name(&mut self, len: u16) -> Result<String, XmlSaveError> {
        let len = usize::from(len);
        if len > MAX_NAME {
            return Err(XmlSaveError::LongName {
                len,
                offset: self.pos - 2,
            });
        }
        self.text(len)
    }
}

fn put_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn put_text(out: &mut Vec<u8>, s: &str) {
    let units: Vec<u16> = s.encode_utf16().collect();
    put_u16(out, units.len() as u16);
    for u in units {
        put_u16(out, u);
    }
}

/// Checks the mark and returns the data before it.
fn body<'a>(data: &'a [u8], mark: &'static [u8; 4]) -> Result<&'a [u8], XmlSaveError> {
    data.strip_suffix(mark.as_slice())
        .ok_or(XmlSaveError::NoMark(
            std::str::from_utf8(mark).unwrap_or(""),
        ))
}

/// Named values until `0xFFFF` (`VarTable_Read` `0x10007780`, written by
/// `VarTable_Write` `0x10006770` in name order).
fn read_named(r: &mut Reader) -> Result<Vec<(String, Value)>, XmlSaveError> {
    let mut list = Vec::new();
    loop {
        let len = r.u16()?;
        if len == END {
            return Ok(list);
        }
        let name = r.name(len)?;
        list.push((name, Value::read(r)?));
    }
}

fn write_named(out: &mut Vec<u8>, list: &[(String, Value)]) {
    for (name, value) in list {
        put_text(out, name);
        value.write(out);
    }
    put_u16(out, END);
}

/// The `GSCRIPT` flags of one script file.
#[derive(Debug, Clone, PartialEq)]
pub struct FlagTable {
    /// `<file>.v%08X`: the file name and the version it was loaded with
    /// (`ScriptFile_SetName` `0x100139e0`), e.g. `PRORO.v02000000`.
    pub key: String,
    /// Flag number and value, in number order. A flag that was never set
    /// is absent.
    pub flags: Vec<(u16, Value)>,
}

impl FlagTable {
    /// The file name and version of [`FlagTable::key`].
    pub fn file_and_version(&self) -> Option<(&str, u32)> {
        let (file, version) = self.key.rsplit_once(".v")?;
        Some((file, u32::from_str_radix(version, 16).ok()?))
    }

    /// Whether flag `n` is set (a non-zero value).
    pub fn is_set(&self, n: u16) -> bool {
        self.flags
            .iter()
            .any(|(k, v)| *k == n && !matches!(v, Value::Int(0) | Value::Bool(0) | Value::Nil(_)))
    }
}

/// `SAVE\GLOBAL.DAT`.
///
/// ```text
/// globals   { u16 len, name, value }...  u16 0xFFFF
/// tables    { u16 len, key, { u16 flag, value }...  u16 0xFFFF }...  u16 0xFFFF
/// "GLBL"
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct GlobalData {
    /// `GLOBAL` variables, in name order (UTF-16 unit order).
    pub globals: Vec<(String, Value)>,
    /// One table per script file that set a flag, in key order.
    pub tables: Vec<FlagTable>,
}

impl GlobalData {
    pub fn parse(data: &[u8]) -> Result<Self, XmlSaveError> {
        let body = body(data, GLOBAL_MARK)?;
        let mut r = Reader { data: body, pos: 0 };
        let globals = read_named(&mut r)?;
        let mut tables = Vec::new();
        loop {
            let len = r.u16()?;
            if len == END {
                break;
            }
            let key = r.name(len)?;
            // `FlagTable_Read` (`0x10006fe0`).
            let mut flags = Vec::new();
            loop {
                let n = r.u16()?;
                if n == END {
                    break;
                }
                flags.push((n, Value::read(&mut r)?));
            }
            tables.push(FlagTable { key, flags });
        }
        if r.pos != body.len() {
            return Err(XmlSaveError::Trailing(body.len() - r.pos));
        }
        Ok(Self { globals, tables })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        write_named(&mut out, &self.globals);
        for table in &self.tables {
            put_text(&mut out, &table.key);
            for (n, value) in &table.flags {
                put_u16(&mut out, *n);
                value.write(&mut out);
            }
            put_u16(&mut out, END);
        }
        put_u16(&mut out, END);
        out.extend_from_slice(GLOBAL_MARK);
        out
    }

    pub fn global(&self, name: &str) -> Option<&Value> {
        self.globals.iter().find(|(n, _)| n == name).map(|(_, v)| v)
    }

    /// The flags of a script file (any version).
    pub fn flags(&self, file: &str) -> Option<&FlagTable> {
        self.tables
            .iter()
            .find(|t| t.file_and_version().is_some_and(|(f, _)| f == file))
    }
}

/// Where a call or checkpoint is: the script file, the block label (empty
/// for the top of the file) and the file's version (see
/// [`FlagTable::key`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub file: String,
    pub label: String,
    pub version: u32,
}

impl Place {
    /// `History_ReadPlace` (`0x10001140`), written by
    /// `History_WritePlace` (`0x10001cd0`).
    fn read(r: &mut Reader) -> Result<Self, XmlSaveError> {
        let len = usize::from(r.u16()?);
        let file = r.text(len)?;
        let len = usize::from(r.u16()?);
        let label = r.text(len)?;
        Ok(Self {
            file,
            label,
            version: r.u32()?,
        })
    }

    fn write(&self, out: &mut Vec<u8>) {
        put_text(out, &self.file);
        put_text(out, &self.label);
        out.extend_from_slice(&self.version.to_le_bytes());
    }
}

/// One recorded step. The kind is a `u16`; kinds from `0x8000` are read as
/// negative numbers.
#[derive(Debug, Clone, PartialEq)]
pub enum Record {
    /// Below `0x8000`: the number of a `RESOURCE` that ran
    /// (`RecordResourcePosition` `0x100047f0`).
    Resource(u16),
    /// `0xFFF0` (-16): a choice, sent with host message `0x0D`
    /// (`History_RecordChoice` `0x100045c0`); a replay takes the choice from
    /// here instead of asking. `SELECT` (`Fn_SELECT` `0x1000ada0` in
    /// `Message.sdll`) sends one; `START` records one with `0, 0` before its
    /// `NAMEENTRY` (from its `UNISELECT`, not traced).
    Choice {
        /// Bit `k` set when choice `k` is enabled (inferred from `3` after a
        /// two-choice `SELECT`).
        enabled: i32,
        /// The choice taken, from 0.
        choice: i32,
    },
    /// `0xFFFC` (-4): back from a `CALL` (`History_RecordReturn`
    /// `0x10004340`).
    Return(Place),
    /// `0xFFFD` (-3): a `CALL` into a file (`History_RecordCall`
    /// `0x100040b0`, from `Call_Execute`).
    Call(Place),
    /// `0xFFFE` (-2): a file started (`History_RecordCheckpoint`
    /// `0x10003e10`, from the run loop `0x10010000`, at the first file and
    /// at each `JUMP` to a file), with the `LOCAL` variables that are new or
    /// changed since the checkpoint before (`0x100074f0`); loading a game
    /// applies those of every checkpoint in order.
    Checkpoint {
        place: Place,
        locals: Vec<(String, Value)>,
    },
    /// `0xFFFF` (-1): `GAMESTART` ran, or host message `0x1D` ran a script
    /// (`History_RecordRestart` `0x10003c40`).
    Restart,
    /// Any other kind from `0x8000`: the loader reads no data for it.
    Other(u16),
}

impl Record {
    pub fn kind(&self) -> u16 {
        match self {
            Record::Resource(n) | Record::Other(n) => *n,
            Record::Choice { .. } => 0xFFF0,
            Record::Return(_) => 0xFFFC,
            Record::Call(_) => 0xFFFD,
            Record::Checkpoint { .. } => 0xFFFE,
            Record::Restart => 0xFFFF,
        }
    }
}

/// A `SAVE\LOCALnnnn.DAT`.
///
/// ```text
/// records   { u16 kind, data }...  u16 0x8000
/// "BKLG"
/// ```
///
/// The first bytes, `FE FF`, are the kind of the first checkpoint, not a
/// byte order mark.
#[derive(Debug, Clone, PartialEq)]
pub struct LocalData {
    pub records: Vec<Record>,
}

impl LocalData {
    pub fn parse(data: &[u8]) -> Result<Self, XmlSaveError> {
        let body = body(data, LOCAL_MARK)?;
        let mut r = Reader { data: body, pos: 0 };
        let mut records = Vec::new();
        loop {
            let kind = r.u16()?;
            let record = match kind {
                LOCAL_END => break,
                0..LOCAL_END => Record::Resource(kind),
                0xFFF0 => Record::Choice {
                    enabled: r.i32()?,
                    choice: r.i32()?,
                },
                0xFFFC => Record::Return(Place::read(&mut r)?),
                0xFFFD => Record::Call(Place::read(&mut r)?),
                0xFFFE => Record::Checkpoint {
                    place: Place::read(&mut r)?,
                    locals: read_named(&mut r)?,
                },
                0xFFFF => Record::Restart,
                _ => Record::Other(kind),
            };
            records.push(record);
        }
        if r.pos != body.len() {
            return Err(XmlSaveError::Trailing(body.len() - r.pos));
        }
        Ok(Self { records })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for record in &self.records {
            put_u16(&mut out, record.kind());
            match record {
                Record::Choice { enabled, choice } => {
                    out.extend_from_slice(&enabled.to_le_bytes());
                    out.extend_from_slice(&choice.to_le_bytes());
                }
                Record::Return(place) | Record::Call(place) => place.write(&mut out),
                Record::Checkpoint { place, locals } => {
                    place.write(&mut out);
                    write_named(&mut out, locals);
                }
                Record::Resource(_) | Record::Restart | Record::Other(_) => {}
            }
        }
        put_u16(&mut out, LOCAL_END);
        out.extend_from_slice(LOCAL_MARK);
        out
    }

    /// The last checkpoint: where the game restarts from, and every local
    /// at that point, by name. Each checkpoint holds only what changed, so
    /// they are applied in order (`History_ReplayTo` `0x10004930`).
    pub fn last_checkpoint(&self) -> Option<(&Place, BTreeMap<&str, &Value>)> {
        let mut last = None;
        let mut all = BTreeMap::new();
        for record in &self.records {
            if let Record::Checkpoint { place, locals } = record {
                last = Some(place);
                all.extend(locals.iter().map(|(name, value)| (name.as_str(), value)));
            }
        }
        last.map(|place| (place, all))
    }
}

/// Slots of the save and load dialog (`SummerRadish.sdll`, not
/// `EasySaveLoad.sdll`, which the game does not load). Slot `n` is the file
/// `LOCAL%04d.DAT`; its line in the dialog is `Title%03d` and `Comment%03d`
/// under `[SaveData]` of the profile `CONFIG.INI` names (`SMRADISH.INI`).
pub mod slots {
    /// Slots the dialog lists: `0..SLOTS` (`SaveMenu_ListSlots`
    /// `0x10003530`).
    pub const SLOTS: u32 = 50;
    /// The quick save (`SaveMenu_QuickSave` `0x100027d0`, `SaveMenu_QuickSlot`
    /// `0x10002800`): listed first when loading, never when saving.
    pub const QUICK: u32 = 100;
    /// `AUTOSAVE n`, `n` in `0..10`, writes slot `AUTO + n`
    /// (`SaveMenu_AutoSave` `0x10002680`); no script calls it.
    pub const AUTO: u32 = 50;
    /// The local variable whose text ends the title
    /// (`SaveMenu_Save` `0x10002810`).
    pub const PROGRESS: &str = "進行状況";
    /// The end of the title when [`PROGRESS`] is empty or missing.
    pub const NO_PROGRESS: &str = "【状況データなし】";
    /// The end of the title of a quick save.
    pub const QUICK_PROGRESS: &str = "【クイックセーブ】";

    const WEEKDAYS: [&str; 7] = ["日", "月", "火", "水", "木", "金", "土"];

    /// A slot title as `SaveMenu_WriteTitle` (`0x10002420`) formats it:
    /// `%4d年%2d月%2d日(%s) %2d時%2d分　%s`, numbers padded with spaces
    /// (so `12時 5分`). `weekday` counts from Sunday = 0, as `GetLocalTime`.
    pub fn title(
        year: u16,
        month: u8,
        day: u8,
        weekday: u8,
        hour: u8,
        minute: u8,
        progress: &str,
    ) -> String {
        let w = WEEKDAYS[usize::from(weekday % 7)];
        format!("{year:4}年{month:2}月{day:2}日({w}) {hour:2}時{minute:2}分\u{3000}{progress}")
    }

    /// The end of a title for the text of [`PROGRESS`].
    pub fn progress(text: Option<&str>) -> &str {
        match text {
            Some(t) if !t.is_empty() => t,
            _ => NO_PROGRESS,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(out: &mut Vec<u8>, s: &str) {
        put_text(out, s);
    }

    #[test]
    fn values_round_trip() {
        for v in [
            Value::Int(0),
            Value::Int(0x3FFF),
            Value::Int(-0x4000),
            Value::Int(-1),
            Value::Int(0x4000),
            Value::Int(-0x4001),
            Value::Int(i32::MIN),
            Value::Str("風見".into()),
            Value::Str(String::new()),
            Value::Bool(1),
            Value::Float(1.5f32.to_bits()),
            Value::Nil(0),
            Value::Nil(7),
        ] {
            let mut out = Vec::new();
            v.write(&mut out);
            let mut r = Reader { data: &out, pos: 0 };
            assert_eq!(Value::read(&mut r).unwrap(), v);
            assert_eq!(r.pos, out.len());
        }
        let mut out = Vec::new();
        Value::Int(-1).write(&mut out);
        assert_eq!(out, [0xFF, 0xFF]);
        let mut out = Vec::new();
        Value::Int(0x10000).write(&mut out);
        assert_eq!(out, [1, 0, 0, 0, 1, 0]);
    }

    #[test]
    fn global_layout() {
        let mut data = Vec::new();
        utf16(&mut data, "CG0080");
        data.extend_from_slice(&[0x01, 0x80]);
        data.extend_from_slice(&[0xFF, 0xFF]);
        utf16(&mut data, "PRORO.v02000000");
        data.extend_from_slice(&[0, 0, 0x01, 0x80, 2, 0, 0x00, 0x80, 0xFF, 0xFF]);
        data.extend_from_slice(&[0xFF, 0xFF]);
        data.extend_from_slice(b"GLBL");
        let g = GlobalData::parse(&data).unwrap();
        assert_eq!(g.global("CG0080"), Some(&Value::Int(1)));
        let t = g.flags("PRORO").unwrap();
        assert_eq!(t.file_and_version(), Some(("PRORO", 0x0200_0000)));
        assert!(t.is_set(0));
        assert!(!t.is_set(1));
        assert!(!t.is_set(2));
        assert_eq!(g.to_bytes(), data);

        assert_eq!(
            GlobalData::parse(&data[..data.len() - 1]),
            Err(XmlSaveError::NoMark("GLBL"))
        );
        assert_eq!(
            GlobalData::parse(&data[data.len() - 6..]),
            Err(XmlSaveError::Truncated(2))
        );
        let mut long = vec![0x00, 0x10];
        long.extend_from_slice(b"GLBL");
        assert!(matches!(
            GlobalData::parse(&long),
            Err(XmlSaveError::LongName { len: 0x1000, .. })
        ));
    }

    #[test]
    fn local_layout() {
        let mut data = vec![0xFE, 0xFF];
        utf16(&mut data, "START");
        data.extend_from_slice(&[0, 0, 0, 0, 0, 2]);
        utf16(&mut data, "RESULT");
        data.extend_from_slice(&[2, 0]);
        utf16(&mut data, "START");
        data.extend_from_slice(&[0xFF, 0xFF]);
        data.extend_from_slice(&[0xF0, 0xFF, 3, 0, 0, 0, 1, 0, 0, 0]);
        data.extend_from_slice(&[0xFF, 0xFF, 0x2C, 0x00, 0xF5, 0xFF]);
        data.extend_from_slice(&[0xFD, 0xFF]);
        utf16(&mut data, "SUB");
        utf16(&mut data, "A");
        data.extend_from_slice(&[0, 0, 0, 2, 0xFC, 0xFF, 0, 0, 0, 0, 1, 0, 0, 0]);
        data.extend_from_slice(&[0x00, 0x80]);
        data.extend_from_slice(b"BKLG");
        let l = LocalData::parse(&data).unwrap();
        assert_eq!(l.records.len(), 7);
        let (place, locals) = l.last_checkpoint().unwrap();
        assert_eq!(place.file, "START");
        assert_eq!(place.version, 0x0200_0000);
        assert_eq!(locals["RESULT"].as_str(), Some("START"));
        assert_eq!(
            l.records[1],
            Record::Choice {
                enabled: 3,
                choice: 1
            }
        );
        assert_eq!(l.records[2], Record::Restart);
        assert_eq!(l.records[3], Record::Resource(0x2C));
        assert_eq!(l.records[4], Record::Other(0xFFF5));
        assert!(matches!(&l.records[5], Record::Call(p) if p.label == "A"));
        assert!(matches!(&l.records[6], Record::Return(p) if p.version == 1));
        assert_eq!(l.to_bytes(), data);

        let mut gap = data.clone();
        gap.insert(gap.len() - 4, 0);
        assert_eq!(LocalData::parse(&gap), Err(XmlSaveError::Trailing(1)));
    }

    #[test]
    fn checkpoints_add_up() {
        let checkpoint = |file: &str, locals: &[(&str, i32)]| Record::Checkpoint {
            place: Place {
                file: file.into(),
                label: String::new(),
                version: 0x0200_0000,
            },
            locals: (locals.iter())
                .map(|&(name, n)| (name.to_string(), Value::Int(n)))
                .collect(),
        };
        let l = LocalData {
            records: vec![
                checkpoint("A", &[("x", 1), ("y", 2)]),
                Record::Resource(0),
                checkpoint("B", &[("x", 3)]),
            ],
        };
        let (place, locals) = l.last_checkpoint().unwrap();
        assert_eq!(place.file, "B");
        let want = [("x", &Value::Int(3)), ("y", &Value::Int(2))];
        assert_eq!(locals.into_iter().collect::<Vec<_>>(), want);
        assert_eq!(LocalData { records: vec![] }.last_checkpoint(), None);
    }

    #[test]
    fn slot_titles_follow_the_engine_format() {
        assert_eq!(
            slots::title(2026, 12, 24, 4, 12, 5, "プロローグ"),
            "2026年12月24日(木) 12時 5分\u{3000}プロローグ"
        );
        assert_eq!(
            slots::title(2004, 8, 5, 4, 9, 30, slots::progress(None)),
            "2004年 8月 5日(木)  9時30分\u{3000}【状況データなし】"
        );
        assert_eq!(slots::progress(Some("")), slots::NO_PROGRESS);
    }
}
