//! Readers for the data formats of Overflow's modular engine, used by
//! 妹でいこう！ (Imouto de Ikou!, PlentyOfPretty, 2002). `MainSystem.exe` only
//! loads modules: each subsystem is a DLL in `module\` (`FileSystem.mod`,
//! `ScriptSystem.mod`, `GObj_*.mod`, ...), and its data is in `.CMP` packs.
//!
//! Format notes live in `FORMATS.md` next to this crate. Addresses refer to
//! the modules of the shipped install (`FileSystem.mod` timestamp
//! `0x3df421a2`, 2002-12-09).

pub mod graphic;
pub mod ini;
pub mod lz;
pub mod pack;
pub mod quiz;
pub mod save;
pub mod script;
pub mod stages;
pub mod text;
pub mod unity_text;
pub mod xml_save;
pub mod xml_script;

pub use graphic::{AnimPart, Bgd, Cgd, Chr, Cmap, Image, ImageError, Manp, SeqOp, Seqs};
pub use ini::{IniError, Profile, WorkFile};
pub use pack::{Entry, Pack, PackError, PackGroup};
pub use quiz::{Question, Quiz, QuizError};
pub use save::{Flags, History, HistoryKind, HistoryRecord, Save, SaveError, SavedHistory};
pub use script::{Insn, Script, ScriptError};
pub use stages::{GameModule, StagesError};
pub use text::{Role, TextEntry, Translation, XmlTextEntry};
pub use xml_save::{GlobalData, LocalData, XmlSaveError};
pub use xml_script::{XmlScript, XmlScriptError};
