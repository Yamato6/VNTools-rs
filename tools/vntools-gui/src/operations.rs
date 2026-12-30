//! What can be done with the games of each engine: the commands of
//! `vntools` with their options, and the calls that a task takes.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::browse::Category;
use crate::list::Place;
use crate::texts::Texts;
use crate::worker::{GameInfo, PackInfo};

type Name = fn(&Texts) -> &'static str;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Extract,
    Repack,
    /// Translations and the listings of the scripts.
    Text,
}

/// What comes before the output in a call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    /// The game folder or one pack; the command makes a folder per pack.
    Game,
    /// One pack. Each one gets its folder here.
    Pack,
    /// The game folder, whose files are named `<pack>/<name>`.
    Files,
    /// The pack that the files came from.
    Original,
    /// The folder with the files.
    Folder,
    /// The game folder, for the original files.
    Originals,
    /// What has the text of the game: a pack, a file or the game folder.
    Source,
    /// The folder with the PO files.
    Translation,
    /// The folder with the text files of the Python VNTools.
    TextFiles,
}

/// What an operation writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Writes {
    /// It only tells what it finds.
    Nothing,
    Folder,
    /// One file, with this extension.
    File(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Check,
    /// Checked at the start.
    Checked,
    /// From, to, and what it is without the option, if that is a number.
    Number(u32, u32, Option<u32>),
    Choice(&'static [&'static str]),
    Text,
    /// The path of a file.
    File,
    /// Checked at the start; its value is the original pack.
    Original,
}

pub struct Setting {
    pub flag: &'static str,
    pub name: Name,
    pub control: Control,
}

pub struct Operation {
    /// Of the engine, as `browse` calls it.
    engine: &'static str,
    pub action: Action,
    pub name: Name,
    /// The command of `vntools`.
    command: &'static [&'static str],
    pub inputs: &'static [Input],
    pub settings: &'static [Setting],
    pub writes: Writes,
    /// Added to the name of the folder proposed for the files, so that those
    /// of operations that do not go together are kept apart.
    pub folder: &'static str,
    /// The files that it is for, where another is better for the rest.
    fits: &'static [Category],
}

const fn check(flag: &'static str, name: Name) -> Setting {
    Setting {
        flag,
        name,
        control: Control::Check,
    }
}

const RESUME: Setting = check("--resume", |t| t.resume);
const RAW: Setting = check("--raw", |t| t.raw);
const ADD_NEW: Setting = check("--add-new", |t| t.add_new);
const PATCH: Setting = check("--patch", |t| t.patch);
const ALLOW_RESIZE: Setting = check("--allow-resize", |t| t.allow_resize);
const NO_COMPOSED: Setting = check("--no-composed", |t| t.no_composed);
const CONVERT: Setting = Setting {
    flag: "--convert",
    name: |t| t.convert,
    control: Control::Checked,
};
const PNG: Setting = Setting {
    flag: "--png",
    name: |t| t.png_instead,
    control: Control::Checked,
};
const WAV: Setting = Setting {
    flag: "--wav",
    name: |t| t.wav,
    control: Control::Checked,
};
const WORKERS: Setting = Setting {
    flag: "--workers",
    name: |t| t.workers,
    control: Control::Number(1, 64, None),
};
const PNG_LEVEL: Setting = Setting {
    flag: "--png-level",
    name: |t| t.png_level,
    control: Control::Number(0, 9, Some(1)),
};
const LIKE: Setting = Setting {
    flag: "--like",
    name: |t| t.like,
    control: Control::Original,
};
const KEY: Setting = Setting {
    flag: "--key",
    name: |t| t.key,
    control: Control::Text,
};

const LANG: Setting = Setting {
    flag: "--lang",
    name: |t| t.lang,
    control: Control::Text,
};
const CHARMAP: Setting = Setting {
    flag: "--charmap",
    name: |t| t.charmap,
    control: Control::File,
};
const REFERENCE: Setting = Setting {
    flag: "--reference",
    name: |t| t.reference,
    control: Control::File,
};
const WITH_REFERENCE: Setting = check("--reference", |t| t.with_reference);
const WITHOUT: Setting = Setting {
    flag: "--without",
    name: |t| t.without,
    control: Control::Text,
};
const FIXED: Setting = check("--fixed", |t| t.fixed);
const FOLD: Setting = check("--fold", |t| t.fold);
const REPLACE_PO: Setting = check("--force", |t| t.replace_po);
const REPLACE_LOOSE: Setting = check("--force", |t| t.replace_loose);

/// Of the PO files.
pub const TEXT_FOLDER: &str = " (text)";
/// Of the files as they are in the packs.
pub const RAW_FOLDER: &str = " (raw)";

const PICTURES: &[Category] = &[Category::Picture, Category::Sound];
const ANY: &[Category] = &Category::ALL;

const EXTRACT: Operation = Operation {
    engine: "",
    action: Action::Extract,
    name: |t| t.extract_files,
    command: &[],
    inputs: &[Input::Game],
    settings: &[],
    writes: Writes::Folder,
    folder: "",
    fits: ANY,
};

const REPACK: Operation = Operation {
    action: Action::Repack,
    name: |t| t.repack_edited,
    inputs: &[Input::Original, Input::Folder],
    ..EXTRACT
};

const PACK: Operation = Operation {
    action: Action::Repack,
    name: |t| t.pack_folder,
    inputs: &[Input::Folder],
    folder: RAW_FOLDER,
    ..EXTRACT
};

const TEXT_EXPORT: Operation = Operation {
    action: Action::Text,
    name: |t| t.text_export,
    inputs: &[Input::Source],
    folder: TEXT_FOLDER,
    ..EXTRACT
};

const TEXT_CHECK: Operation = Operation {
    name: |t| t.text_check,
    inputs: &[Input::Source, Input::Translation],
    writes: Writes::Nothing,
    ..TEXT_EXPORT
};

const TEXT_APPLY: Operation = Operation {
    name: |t| t.text_apply,
    inputs: &[Input::Source, Input::Translation],
    ..TEXT_EXPORT
};

const TEXT_IMPORT: Operation = Operation {
    name: |t| t.text_import,
    inputs: &[Input::Source, Input::TextFiles],
    ..TEXT_EXPORT
};

const LISTING: Operation = Operation {
    name: |t| t.listing,
    folder: " (listing)",
    ..TEXT_EXPORT
};

const ALL: &[Operation] = &[
    Operation {
        engine: "AdvHD",
        name: |t| t.extract_pictures,
        command: &["advhd", "images"],
        settings: &[
            RESUME,
            check("--audio", |t| t.audio),
            check("--no-alpha", |t| t.no_alpha),
            PNG_LEVEL,
            WORKERS,
        ],
        fits: PICTURES,
        ..EXTRACT
    },
    Operation {
        engine: "AdvHD",
        name: |t| t.extract_raw,
        command: &["advhd", "extract"],
        inputs: &[Input::Pack],
        folder: RAW_FOLDER,
        fits: ANY,
        ..EXTRACT
    },
    Operation {
        engine: "AdvHD",
        name: |t| t.repack_pictures,
        command: &["advhd", "images-pack"],
        settings: &[ALLOW_RESIZE],
        writes: Writes::File("arc"),
        ..REPACK
    },
    Operation {
        engine: "AdvHD",
        command: &["advhd", "pack"],
        writes: Writes::File("arc"),
        ..PACK
    },
    Operation {
        engine: "BGI / Ethornell",
        command: &["bgi", "extract"],
        settings: &[RESUME, RAW, check("--no-loose", |t| t.no_loose), WORKERS],
        ..EXTRACT
    },
    Operation {
        engine: "BGI / Ethornell",
        command: &["bgi", "repack"],
        settings: &[ADD_NEW],
        writes: Writes::File("arc"),
        ..REPACK
    },
    Operation {
        engine: "BGI / Ethornell",
        command: &["bgi", "pack"],
        settings: &[LIKE],
        writes: Writes::File("arc"),
        ..PACK
    },
    Operation {
        engine: "CatSystem2",
        command: &["cs2", "extract"],
        settings: &[RESUME, RAW, WORKERS, KEY],
        ..EXTRACT
    },
    Operation {
        engine: "CatSystem2",
        command: &["cs2", "repack"],
        settings: &[PATCH, ADD_NEW, KEY],
        writes: Writes::File("int"),
        ..REPACK
    },
    Operation {
        engine: "CatSystem2",
        command: &["cs2", "pack"],
        settings: &[LIKE, KEY],
        writes: Writes::File("int"),
        ..PACK
    },
    Operation {
        engine: "FS",
        command: &["fs", "extract"],
        inputs: &[Input::Pack],
        ..EXTRACT
    },
    Operation {
        engine: "FS",
        command: &["fs", "pack"],
        settings: &[Setting {
            flag: "--mode",
            name: |t| t.mode,
            control: Control::Choice(&["PackOnly", "PackPlus"]),
        }],
        writes: Writes::File("pd"),
        folder: "",
        ..PACK
    },
    Operation {
        engine: "FVP",
        command: &["fvp", "extract"],
        inputs: &[Input::Pack],
        settings: &[
            Setting {
                flag: "--png",
                name: |t| t.png_copies,
                control: Control::Checked,
            },
            check("--no-ext", |t| t.no_ext),
        ],
        ..EXTRACT
    },
    Operation {
        engine: "FVP",
        action: Action::Repack,
        name: |t| t.encode_png,
        command: &["fvp", "encode"],
        inputs: &[Input::Folder],
        ..EXTRACT
    },
    Operation {
        engine: "FVP",
        command: &["fvp", "pack"],
        writes: Writes::File("bin"),
        folder: "",
        ..PACK
    },
    Operation {
        engine: "KiriKiri 2",
        command: &["krkr", "extract"],
        settings: &[RESUME, RAW, NO_COMPOSED, WORKERS],
        ..EXTRACT
    },
    Operation {
        engine: "KiriKiri 2",
        name: |t| t.make_patch,
        command: &["krkr", "patch"],
        inputs: &[Input::Folder],
        writes: Writes::File("xp3"),
        ..REPACK
    },
    Operation {
        engine: "KiriKiri 2",
        command: &["krkr", "pack"],
        settings: &[LIKE],
        writes: Writes::File("xp3"),
        ..PACK
    },
    Operation {
        engine: "NeXAS",
        command: &["nexas", "extract"],
        settings: &[
            RESUME,
            RAW,
            check("--sprites", |t| t.sprites),
            check("--no-extras", |t| t.no_extras),
            WORKERS,
        ],
        ..EXTRACT
    },
    Operation {
        engine: "NeXAS",
        command: &["nexas", "repack"],
        settings: &[PATCH, ADD_NEW, ALLOW_RESIZE],
        writes: Writes::File("pac"),
        ..REPACK
    },
    Operation {
        engine: "NeXAS",
        command: &["nexas", "pack"],
        settings: &[
            LIKE,
            Setting {
                flag: "--compression",
                name: |t| t.compression,
                control: Control::Choice(&["none", "lzss", "huffman", "zlib", "zlib-except-media"]),
            },
        ],
        writes: Writes::File("pac"),
        ..PACK
    },
    Operation {
        engine: "SiglusEngine",
        command: &["siglus", "extract"],
        inputs: &[Input::Files],
        settings: &[RESUME, NO_COMPOSED, WORKERS],
        ..EXTRACT
    },
    Operation {
        engine: "SiglusEngine",
        command: &["siglus", "pack"],
        inputs: &[Input::Folder, Input::Originals],
        ..REPACK
    },
    Operation {
        engine: "Yeti / Regista",
        name: |t| t.extract_pictures,
        command: &["yeti", "images"],
        settings: &[RESUME, PNG_LEVEL, WORKERS],
        fits: &[Category::Picture],
        ..EXTRACT
    },
    Operation {
        engine: "Yeti / Regista",
        name: |t| t.extract_sound,
        command: &["yeti", "audio"],
        settings: &[check("--no-wav", |t| t.no_wav), WORKERS],
        folder: RAW_FOLDER,
        fits: &[Category::Sound],
        ..EXTRACT
    },
    Operation {
        engine: "Yeti / Regista",
        name: |t| t.extract_raw,
        command: &["yeti", "extract"],
        inputs: &[Input::Pack],
        settings: &[check("--png", |t| t.png_instead)],
        folder: RAW_FOLDER,
        fits: ANY,
        ..EXTRACT
    },
    Operation {
        engine: "Yeti / Regista",
        name: |t| t.repack_pictures,
        command: &["yeti", "images-pack"],
        writes: Writes::File("cpk"),
        ..REPACK
    },
    Operation {
        engine: "Yeti / Regista",
        name: |t| t.pack_folder,
        command: &["yeti", "pack"],
        writes: Writes::File("cpk"),
        folder: RAW_FOLDER,
        ..REPACK
    },
    Operation {
        engine: "AdvHD",
        command: &["advhd", "text", "export"],
        settings: &[LANG, CHARMAP, REPLACE_PO],
        ..TEXT_EXPORT
    },
    Operation {
        engine: "AdvHD",
        command: &["advhd", "text", "check"],
        settings: &[FIXED, CHARMAP],
        ..TEXT_CHECK
    },
    Operation {
        engine: "AdvHD",
        command: &["advhd", "text", "apply"],
        settings: &[FIXED, CHARMAP],
        writes: Writes::File("arc"),
        ..TEXT_APPLY
    },
    Operation {
        engine: "AdvHD",
        command: &["advhd", "text", "import-txt"],
        settings: &[LANG, CHARMAP, REPLACE_PO],
        ..TEXT_IMPORT
    },
    Operation {
        engine: "AdvHD",
        command: &["advhd", "disasm"],
        settings: &[CHARMAP],
        ..LISTING
    },
    Operation {
        engine: "BGI / Ethornell",
        command: &["bgi", "text", "export"],
        settings: &[LANG, CHARMAP, REFERENCE, REPLACE_PO],
        ..TEXT_EXPORT
    },
    Operation {
        engine: "BGI / Ethornell",
        command: &["bgi", "text", "check"],
        settings: &[CHARMAP],
        ..TEXT_CHECK
    },
    Operation {
        engine: "BGI / Ethornell",
        command: &["bgi", "text", "apply"],
        settings: &[CHARMAP],
        writes: Writes::File("arc"),
        ..TEXT_APPLY
    },
    Operation {
        engine: "BGI / Ethornell",
        command: &["bgi", "text", "apply", "--loose"],
        settings: &[REPLACE_LOOSE, CHARMAP],
        name: |t| t.text_apply_loose,
        writes: Writes::Folder,
        ..TEXT_APPLY
    },
    Operation {
        engine: "BGI / Ethornell",
        command: &["bgi", "text", "import-txt"],
        settings: &[LANG, CHARMAP, REFERENCE, REPLACE_PO],
        ..TEXT_IMPORT
    },
    Operation {
        engine: "BGI / Ethornell",
        command: &["bgi", "disasm"],
        ..LISTING
    },
    Operation {
        engine: "CatSystem2",
        command: &["cs2", "text", "export"],
        settings: &[LANG, CHARMAP, KEY, REPLACE_PO],
        ..TEXT_EXPORT
    },
    Operation {
        engine: "CatSystem2",
        command: &["cs2", "text", "check"],
        settings: &[CHARMAP, KEY],
        ..TEXT_CHECK
    },
    Operation {
        engine: "CatSystem2",
        command: &["cs2", "text", "apply"],
        settings: &[PATCH, CHARMAP, KEY],
        writes: Writes::File("int"),
        ..TEXT_APPLY
    },
    Operation {
        engine: "CatSystem2",
        command: &["cs2", "text", "import-txt"],
        settings: &[LANG, CHARMAP, KEY, REPLACE_PO],
        ..TEXT_IMPORT
    },
    Operation {
        engine: "CatSystem2",
        command: &["cs2", "disasm"],
        settings: &[KEY],
        ..LISTING
    },
    Operation {
        engine: "FS",
        command: &["fs", "text", "export"],
        settings: &[LANG, REPLACE_PO],
        ..TEXT_EXPORT
    },
    Operation {
        engine: "FS",
        command: &["fs", "text", "check"],
        settings: &[FOLD],
        ..TEXT_CHECK
    },
    Operation {
        engine: "FS",
        command: &["fs", "text", "apply"],
        settings: &[FOLD],
        writes: Writes::File("pd"),
        ..TEXT_APPLY
    },
    Operation {
        engine: "FS",
        command: &["fs", "disasm"],
        ..LISTING
    },
    Operation {
        engine: "FVP",
        command: &["fvp", "text", "export"],
        settings: &[LANG, CHARMAP, REPLACE_PO],
        ..TEXT_EXPORT
    },
    Operation {
        engine: "FVP",
        command: &["fvp", "text", "check"],
        settings: &[FIXED, CHARMAP],
        ..TEXT_CHECK
    },
    Operation {
        engine: "FVP",
        command: &["fvp", "text", "apply"],
        settings: &[FIXED, CHARMAP],
        writes: Writes::File("hcb"),
        ..TEXT_APPLY
    },
    Operation {
        engine: "FVP",
        command: &["fvp", "text", "import-txt"],
        settings: &[LANG, CHARMAP, REPLACE_PO],
        ..TEXT_IMPORT
    },
    Operation {
        engine: "FVP",
        command: &["fvp", "disasm"],
        settings: &[CHARMAP],
        writes: Writes::File("txt"),
        ..LISTING
    },
    Operation {
        engine: "KiriKiri 2",
        command: &["krkr", "text", "export"],
        settings: &[LANG, WITHOUT, WITH_REFERENCE, REPLACE_PO],
        ..TEXT_EXPORT
    },
    Operation {
        engine: "KiriKiri 2",
        command: &["krkr", "text", "check"],
        settings: &[WITHOUT],
        ..TEXT_CHECK
    },
    Operation {
        engine: "KiriKiri 2",
        command: &["krkr", "text", "apply"],
        settings: &[WITHOUT],
        writes: Writes::File("xp3"),
        ..TEXT_APPLY
    },
    Operation {
        engine: "KiriKiri 2",
        command: &["krkr", "text", "import-txt"],
        settings: &[LANG, WITHOUT, WITH_REFERENCE, REPLACE_PO],
        ..TEXT_IMPORT
    },
    Operation {
        engine: "NeXAS",
        command: &["nexas", "text", "export"],
        settings: &[LANG, CHARMAP, REFERENCE, REPLACE_PO],
        ..TEXT_EXPORT
    },
    Operation {
        engine: "NeXAS",
        command: &["nexas", "text", "check"],
        settings: &[CHARMAP],
        ..TEXT_CHECK
    },
    Operation {
        engine: "NeXAS",
        command: &["nexas", "text", "apply"],
        settings: &[PATCH, CHARMAP],
        writes: Writes::File("pac"),
        ..TEXT_APPLY
    },
    Operation {
        engine: "NeXAS",
        command: &["nexas", "text", "import-txt"],
        settings: &[LANG, CHARMAP, REFERENCE, REPLACE_PO],
        ..TEXT_IMPORT
    },
    Operation {
        engine: "NeXAS",
        command: &["nexas", "disasm"],
        ..LISTING
    },
    Operation {
        engine: "SiglusEngine",
        command: &["siglus", "text", "export"],
        settings: &[LANG, CHARMAP, REFERENCE, REPLACE_PO],
        ..TEXT_EXPORT
    },
    Operation {
        engine: "SiglusEngine",
        command: &["siglus", "text", "check"],
        settings: &[CHARMAP],
        ..TEXT_CHECK
    },
    Operation {
        engine: "SiglusEngine",
        command: &["siglus", "text", "apply"],
        settings: &[CHARMAP],
        writes: Writes::File("pck"),
        ..TEXT_APPLY
    },
    Operation {
        engine: "SiglusEngine",
        command: &["siglus", "text", "import-txt"],
        settings: &[LANG, CHARMAP, REFERENCE, REPLACE_PO],
        ..TEXT_IMPORT
    },
    Operation {
        engine: "SiglusEngine",
        command: &["siglus", "disasm"],
        ..LISTING
    },
    Operation {
        engine: "Yeti / Regista",
        command: &["yeti", "text", "export"],
        settings: &[LANG, CHARMAP, REPLACE_PO],
        ..TEXT_EXPORT
    },
    Operation {
        engine: "Yeti / Regista",
        command: &["yeti", "text", "check"],
        settings: &[FIXED, CHARMAP],
        ..TEXT_CHECK
    },
    Operation {
        engine: "Yeti / Regista",
        command: &["yeti", "text", "apply"],
        settings: &[FIXED, CHARMAP],
        writes: Writes::File("bin"),
        ..TEXT_APPLY
    },
    Operation {
        engine: "Yeti / Regista",
        command: &["yeti", "text", "import-txt"],
        settings: &[LANG, CHARMAP, REPLACE_PO],
        ..TEXT_IMPORT
    },
    Operation {
        engine: "Yeti / Regista",
        command: &["yeti", "disasm"],
        ..LISTING
    },
    Operation {
        engine: "Large PonPon",
        command: &["lpp", "extract"],
        inputs: &[Input::Pack],
        settings: &[CONVERT],
        ..EXTRACT
    },
    Operation {
        engine: "Large PonPon",
        command: &["lpp", "text", "export"],
        settings: &[LANG, REPLACE_PO],
        ..TEXT_EXPORT
    },
    Operation {
        engine: "Large PonPon",
        command: &["lpp", "text", "check"],
        ..TEXT_CHECK
    },
    Operation {
        engine: "Large PonPon",
        command: &["lpp", "disasm"],
        ..LISTING
    },
    Operation {
        engine: "Overflow MainSystem",
        command: &["mainsystem", "extract"],
        inputs: &[Input::Pack],
        settings: &[CONVERT],
        ..EXTRACT
    },
    Operation {
        engine: "Overflow MainSystem",
        command: &["mainsystem", "text", "export"],
        settings: &[LANG, REPLACE_PO],
        ..TEXT_EXPORT
    },
    Operation {
        engine: "Overflow MainSystem",
        command: &["mainsystem", "text", "check"],
        ..TEXT_CHECK
    },
    Operation {
        engine: "Overflow MainSystem",
        command: &["mainsystem", "disasm"],
        ..LISTING
    },
    Operation {
        engine: "OverflowADV2",
        command: &["adv2", "extract"],
        inputs: &[Input::Pack],
        settings: &[PNG, WAV],
        ..EXTRACT
    },
    Operation {
        engine: "OverflowADV2",
        command: &["adv2", "text", "export"],
        settings: &[LANG, REPLACE_PO],
        ..TEXT_EXPORT
    },
    Operation {
        engine: "OverflowADV2",
        command: &["adv2", "text", "check"],
        ..TEXT_CHECK
    },
    Operation {
        engine: "OverflowADV2",
        command: &["adv2", "disasm"],
        ..LISTING
    },
    Operation {
        engine: "OverflowADV3",
        command: &["adv3", "extract"],
        inputs: &[Input::Pack],
        settings: &[PNG, WAV],
        ..EXTRACT
    },
    Operation {
        engine: "OverflowADV3",
        command: &["adv3", "text", "export"],
        settings: &[LANG, REPLACE_PO],
        ..TEXT_EXPORT
    },
    Operation {
        engine: "OverflowADV3",
        command: &["adv3", "text", "check"],
        ..TEXT_CHECK
    },
    Operation {
        engine: "OverflowADV3",
        command: &["adv3", "disasm"],
        ..LISTING
    },
    Operation {
        engine: "TOPCAT TCD3",
        command: &["tcd3", "extract"],
        inputs: &[Input::Pack],
        settings: &[CONVERT],
        ..EXTRACT
    },
    Operation {
        engine: "TOPCAT TCD3",
        command: &["tcd3", "text", "export"],
        settings: &[LANG, REPLACE_PO],
        ..TEXT_EXPORT
    },
    Operation {
        engine: "TOPCAT TCD3",
        command: &["tcd3", "text", "check"],
        ..TEXT_CHECK
    },
    Operation {
        engine: "TOPCAT TCD3",
        command: &["tcd3", "disasm"],
        ..LISTING
    },
];

/// The operations of an engine, the main one first.
pub fn of(engine: &str, action: Action) -> Vec<&'static Operation> {
    (ALL.iter())
        .filter(|o| o.engine == engine && o.action == action)
        .collect()
}

/// What an extraction takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Game,
    Pack(usize),
    Chosen,
}

/// The values of the settings of an operation, as text: empty for the
/// command's own, and `x` for what is checked.
pub type Values = Vec<String>;

/// One call to `vntools`.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Call {
    pub args: Vec<OsString>,
    /// The names for `--members`, which go in a file.
    pub members: Option<Vec<String>>,
    /// The file that it writes, if it is one.
    pub file: Option<PathBuf>,
}

/// What the user asks for.
pub struct Task<'a> {
    pub operation: &'static Operation,
    pub game: &'a GameInfo,
    pub scope: Scope,
    pub chosen: &'a BTreeSet<Place>,
    pub original: Option<usize>,
    /// What has the text.
    pub source: PathBuf,
    pub folder: PathBuf,
    pub output: PathBuf,
    pub values: &'a [String],
}

impl Operation {
    pub fn is_for(&self, category: Category) -> bool {
        self.fits.contains(&category)
    }

    pub fn defaults(&self) -> Values {
        let value = |setting: &Setting| match setting.control {
            Control::Checked | Control::Original => "x".to_owned(),
            _ => String::new(),
        };
        self.settings.iter().map(value).collect()
    }

    /// Whether its folder can be the one of the whole extraction.
    pub fn finds_folder(&self) -> bool {
        self.folder.is_empty()
            && (self.inputs != [Input::Folder] || self.command == ["krkr", "patch"])
    }

    /// Whether it is told not to convert the files.
    pub fn is_raw(&self, values: &[String]) -> bool {
        (self.settings.iter().zip(values)).any(|(s, v)| s.flag == RAW.flag && !v.is_empty())
    }

    /// What the folder that it takes has.
    pub fn folder_name(&self, texts: &Texts) -> &'static str {
        match self.inputs.last() {
            Some(Input::Translation) => texts.po_folder,
            Some(Input::TextFiles) => texts.txt_folder,
            _ => texts.folder,
        }
    }

    pub fn is_encoder(&self) -> bool {
        self.command == ["fvp", "encode"]
    }

    /// The name for the pack that it writes: the original's or, for a patch,
    /// the next one that the game would load.
    pub fn file_name(&self, game: &GameInfo, original: &str, values: &[String]) -> String {
        let is_patch = matches!(self.command, ["krkr", "patch"] | ["krkr", "text", "apply"])
            || (self.settings.iter().zip(values))
                .any(|(s, v)| s.flag == "--patch" && !v.is_empty());
        if !is_patch {
            return original.to_owned();
        }
        let names: BTreeSet<String> = game.packs.iter().map(|p| p.name.to_lowercase()).collect();
        let mut patches: Vec<String> = match self.engine {
            "KiriKiri 2" => (1..100)
                .map(|n| match n {
                    1 => "patch.xp3".to_owned(),
                    n => format!("patch{n}.xp3"),
                })
                .collect(),
            "CatSystem2" => (0..100).map(|n| format!("update{n:02}.int")).collect(),
            _ => ["Update.pac".to_owned()]
                .into_iter()
                .chain((2..=5).map(|n| format!("Update{n}.pac")))
                .collect(),
        };
        // After the last one there is, as the highest wins.
        let last = patches
            .iter()
            .rposition(|p| names.contains(&p.to_lowercase()));
        let next = last.map_or(0, |last| last + 1).min(patches.len() - 1);
        patches.swap_remove(next)
    }
}

/// What may have the text of a game, the most likely first.
pub fn text_sources(game: &GameInfo) -> Vec<PathBuf> {
    let folder = packs_folder(game).unwrap_or(&game.path);
    let in_folder = |is_wanted: &dyn Fn(&str) -> bool| {
        let items = std::fs::read_dir(folder).into_iter().flatten();
        let mut files: Vec<PathBuf> = items.filter_map(|item| Some(item.ok()?.path())).collect();
        files.retain(|path| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            path.is_file() && is_wanted(&name.to_lowercase())
        });
        files.sort();
        files
    };
    match game.engine {
        // It is in the databases of several packs.
        "KiriKiri 2" => vec![folder.to_owned()],
        "FVP" => in_folder(&|name| name.ends_with(".hcb")),
        "Yeti / Regista" => in_folder(&|name| name == "sn.bin"),
        _ => {
            let scripts = |pack: &PackInfo| {
                let members = pack.members.iter();
                members.filter(|m| m.category == Category::Script).count()
            };
            let packs = game.packs.iter().filter(|pack| !pack.is_loose);
            let packs = packs.map(|pack| (scripts(pack), pack));
            let mut packs: Vec<_> = packs.filter(|&(count, _)| count > 0).collect();
            // The game's own first, and then those that may be a translation's.
            let main = [
                "data01000.arc",
                "rio.arc",
                "scene.int",
                "script.pac",
                "script.pd",
            ];
            packs.sort_by_key(|&(count, pack)| {
                let is_main = main.contains(&&pack.name.to_lowercase()[..]);
                (!is_main, std::cmp::Reverse(count))
            });
            packs.iter().map(|(_, pack)| pack.path.clone()).collect()
        }
    }
}

/// The folder that has the packs, if it is one.
pub fn packs_folder(game: &GameInfo) -> Option<&Path> {
    let packs = game.packs.iter().filter(|pack| !pack.is_loose);
    let mut parents = packs.map(|pack| pack.path.parent());
    let first = parents.next()??;
    parents.all(|parent| parent == Some(first)).then_some(first)
}

pub fn stem(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((stem, _)) => stem,
        None => name,
    }
}

/// Whether `path`, which may not exist yet, is a folder of the game or is
/// inside.
fn is_in_game(path: &Path, game: &GameInfo) -> bool {
    let found = (path.ancestors()).find_map(|parent| parent.canonicalize().ok());
    let Some(found) = found else { return false };
    let folders = game.packs.iter().filter_map(|pack| pack.path.parent());
    let folders: BTreeSet<&Path> = folders.chain([game.path.as_path()]).collect();
    (folders.into_iter())
        .filter(|folder| folder.is_dir())
        .filter_map(|folder| folder.canonicalize().ok())
        .any(|folder| found.starts_with(folder))
}

impl Task<'_> {
    /// The packs to go through, each with the names of the members chosen.
    fn packs(&self) -> Vec<(&PackInfo, Option<Vec<String>>)> {
        let mut packs = self.all_packs();
        packs.retain(|(pack, _)| !pack.is_loose);
        packs
    }

    fn all_packs(&self) -> Vec<(&PackInfo, Option<Vec<String>>)> {
        match self.scope {
            Scope::Game => self.game.packs.iter().map(|pack| (pack, None)).collect(),
            Scope::Pack(pack) => (self.game.packs.get(pack).into_iter())
                .map(|pack| (pack, None))
                .collect(),
            Scope::Chosen => {
                let mut packs: BTreeMap<usize, Vec<String>> = BTreeMap::new();
                for &(pack, member) in self.chosen {
                    let name = self.game.packs[pack].members[member].name.clone();
                    packs.entry(pack).or_default().push(name);
                }
                (packs.into_iter())
                    .map(|(pack, names)| (&self.game.packs[pack], Some(names)))
                    .collect()
            }
        }
    }

    /// The calls to `vntools`, or what is missing for them.
    pub fn calls(&self, texts: &Texts) -> Result<Vec<Call>, String> {
        let missing = |what: &str| format!("{}: {what}", texts.missing);
        let has_output = self.operation.writes != Writes::Nothing;
        if has_output && self.output.as_os_str().is_empty() {
            return Err(missing(texts.output));
        }
        // Whole, so that a name that starts with a dash is not an option.
        let whole = |path: &Path| std::path::absolute(path).map_err(|e| e.to_string());
        let output = if has_output {
            whole(&self.output)?
        } else {
            PathBuf::new()
        };
        if has_output && is_in_game(&output, self.game) {
            return Err(texts.output_in_game.to_owned());
        }
        let original = || {
            let pack = self.original.and_then(|pack| self.game.packs.get(pack));
            pack.ok_or_else(|| missing(texts.original))
        };
        let mut settings: Vec<OsString> = Vec::new();
        for (setting, value) in self.operation.settings.iter().zip(self.values) {
            let value = value.trim();
            if value.is_empty() {
                continue;
            }
            match setting.control {
                Control::Check | Control::Checked => settings.push(setting.flag.into()),
                Control::Original => {
                    settings.extend([setting.flag.into(), original()?.path.clone().into()]);
                }
                Control::File => {
                    let path = whole(Path::new(value))?;
                    settings.extend([setting.flag.into(), path.into()]);
                }
                // In one piece, as a value may start with a dash.
                _ => settings.push(format!("{}={value}", setting.flag).into()),
            }
        }
        let command = self.operation.command.iter().map(OsString::from);
        let call = |inputs: Vec<OsString>, output: &Path, members| Call {
            args: (command.clone())
                .chain(inputs)
                .chain(
                    (has_output.then(|| ["--output".into(), output.as_os_str().to_owned()]))
                        .into_iter()
                        .flatten(),
                )
                .chain(settings.iter().cloned())
                .collect(),
            members,
            file: matches!(self.operation.writes, Writes::File(_)).then(|| output.to_owned()),
        };
        let nothing = || {
            let text = if self.all_packs().iter().any(|(pack, _)| pack.is_loose) {
                texts.only_loose
            } else {
                texts.nothing_to_extract
            };
            Err(text.to_owned())
        };
        let game = || packs_folder(self.game).unwrap_or(&self.game.path);
        let calls: Vec<Call> = match self.operation.inputs {
            [Input::Game] => match packs_folder(self.game) {
                Some(folder) if self.scope == Scope::Game && self.game.path.is_dir() => {
                    vec![call(vec![folder.into()], &output, None)]
                }
                _ => (self.packs().into_iter())
                    .map(|(pack, names)| call(vec![pack.path.clone().into()], &output, names))
                    .collect(),
            },
            [Input::Pack] => (self.packs().into_iter())
                .map(|(pack, names)| {
                    let output = output.join(stem(&pack.name));
                    call(vec![pack.path.clone().into()], &output, names)
                })
                .collect(),
            [Input::Files] => {
                let mut wanted = Vec::new();
                for (pack, names) in self.packs() {
                    if pack.path.is_dir() {
                        let all = || pack.members.iter().map(|m| m.name.clone()).collect();
                        let names = names.unwrap_or_else(all);
                        wanted.extend(names.iter().map(|name| format!("{}/{name}", pack.name)));
                    }
                }
                if wanted.is_empty() {
                    return nothing();
                }
                let names = (self.scope != Scope::Game).then_some(wanted);
                vec![call(vec![game().into()], &output, names)]
            }
            inputs => {
                let mut paths = Vec::new();
                for input in inputs {
                    paths.push(match input {
                        Input::Original => original()?.path.clone().into(),
                        Input::Originals => game().into(),
                        Input::Source if self.source.as_os_str().is_empty() => {
                            return Err(missing(texts.source));
                        }
                        Input::Source => whole(&self.source)?.into(),
                        _ if self.folder.as_os_str().is_empty() => {
                            return Err(missing(self.operation.folder_name(texts)));
                        }
                        _ => whole(&self.folder)?.into(),
                    });
                }
                vec![call(paths, &output, None)]
            }
        };
        if calls.is_empty() {
            return nothing();
        }
        for call in &calls {
            let args = [OsString::from("vntools")];
            let args = args.iter().chain(&call.args);
            if let Err(e) = vntools_cli::command().try_get_matches_from(args) {
                return Err(e.to_string());
            }
        }
        Ok(calls)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::browse::{self, Member};
    use crate::texts::Language;

    fn game(engine: &'static str, root: &Path, packs: &[(&str, &[&str])]) -> GameInfo {
        let packs = packs.iter().map(|(name, members)| PackInfo {
            name: (*name).to_owned(),
            path: root.join(name),
            members: (members.iter())
                .map(|name| Member {
                    name: (*name).to_owned(),
                    size: 1,
                    category: Category::Other,
                })
                .collect(),
            is_loose: false,
        });
        GameInfo {
            path: root.to_owned(),
            engine,
            packs: packs.collect(),
            warnings: Vec::new(),
        }
    }

    fn texts() -> &'static Texts {
        Language::English.texts()
    }

    fn task<'a>(
        operation: &'static Operation,
        game: &'a GameInfo,
        chosen: &'a BTreeSet<Place>,
        values: &'a [String],
    ) -> Task<'a> {
        Task {
            operation,
            game,
            scope: Scope::Game,
            chosen,
            original: Some(0),
            source: "script.x".into(),
            folder: "edited".into(),
            output: "out".into(),
            values,
        }
    }

    /// Every engine extracts and has text, and the commands take the settings.
    #[test]
    fn commands_take_their_settings() {
        for engine in browse::engine_names() {
            assert!(!of(engine, Action::Extract).is_empty(), "{engine}");
            // VNRevival reads the translations of the oldest ones as they are.
            let only_reads = of(engine, Action::Repack).is_empty();
            let texts = if only_reads { 3 } else { 4 };
            assert!(of(engine, Action::Text).len() >= texts, "{engine}");
        }
        let chosen = BTreeSet::new();
        for operation in ALL {
            let game = game(
                operation.engine,
                Path::new("no-such-game"),
                &[("a.x", &["b"])],
            );
            let defaults = operation.defaults();
            let names = operation.command.join(" ");
            let try_with = |values: &[String]| {
                // `Files` reads real folders only, so its calls have a test apart.
                if operation.inputs != [Input::Files] {
                    let calls = task(operation, &game, &chosen, values).calls(texts());
                    assert_eq!(calls.map_err(|e| format!("{names}: {e}")).unwrap().len(), 1);
                }
            };
            try_with(&defaults);
            for (i, setting) in operation.settings.iter().enumerate() {
                let mut values = vec![String::new(); defaults.len()];
                let tries: Vec<String> = match setting.control {
                    Control::Number(from, to, _) => vec![from.to_string(), to.to_string()],
                    Control::Choice(all) => all.iter().map(|&v| v.to_owned()).collect(),
                    Control::Text => vec!["-a b".to_owned()],
                    _ => vec!["x".to_owned()],
                };
                for value in tries {
                    values[i] = value;
                    try_with(&values);
                }
            }
        }
    }

    /// An option added to a command is offered here, or left out on purpose.
    #[test]
    fn no_option_is_forgotten() {
        // The list of the window chooses the files.
        let left_out = [
            "filter", "members", "only", "ids", "output", "help", // For one picture.
            "log", "x", "y", "count", "format",
        ];
        // Of no use to look at, or for a script without its pack.
        let left_out_of = [("adv2", "raw"), ("adv3", "raw"), ("adv2", "build-201")];
        // Those of a command that has an operation for one of its options.
        let path = |operation: &Operation| -> Vec<&str> {
            let words = operation.command.iter().copied();
            words.filter(|word| !word.starts_with("--")).collect()
        };
        for operation in ALL {
            let mut command = vntools_cli::command();
            for name in path(operation) {
                command = command.find_subcommand(name).unwrap().clone();
            }
            for option in command.get_arguments().filter(|a| !a.is_positional()) {
                let long = option.get_long().unwrap();
                let flag = format!("--{long}");
                let is_here = ALL.iter().filter(|o| path(o) == path(operation)).any(|o| {
                    o.command.contains(&&flag[..]) || o.settings.iter().any(|s| s.flag == flag)
                });
                assert!(
                    is_here
                        || left_out.contains(&long)
                        || left_out_of.contains(&(operation.command[0], long)),
                    "{:?} {flag}",
                    operation.command
                );
            }
        }
    }

    #[test]
    fn calls_follow_the_scope() {
        let root = std::env::temp_dir().join(format!("vntools-calls-{}", std::process::id()));
        std::fs::create_dir_all(root.join("g00")).unwrap();
        let chosen = BTreeSet::from([(0, 1), (1, 0)]);
        let names = |calls: &[Call]| -> Vec<Option<Vec<String>>> {
            calls.iter().map(|call| call.members.clone()).collect()
        };
        let list = |names: &[&str]| Some(names.iter().map(|&n| n.to_owned()).collect::<Vec<_>>());

        // One call for the whole game, or one for each pack.
        let bgi = game(
            "BGI / Ethornell",
            &root,
            &[("a.arc", &["1", "2"]), ("b.arc", &["3"])],
        );
        let operation = of(bgi.engine, Action::Extract)[0];
        let values = operation.defaults();
        let mut wanted = task(operation, &bgi, &chosen, &values);
        let calls = wanted.calls(texts()).unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].args[2], root.as_os_str());
        wanted.scope = Scope::Chosen;
        let calls = wanted.calls(texts()).unwrap();
        assert_eq!(names(&calls), [list(&["2"]), list(&["3"])]);
        assert_eq!(calls[1].args[2], root.join("b.arc").as_os_str());
        // Never in the game.
        wanted.output = root.join("new/folder");
        assert_eq!(wanted.calls(texts()).unwrap_err(), texts().output_in_game);

        // The files of the folders, by their path in the game.
        let siglus = game(
            "SiglusEngine",
            &root,
            &[("Scene.pck", &["s", "t"]), ("g00", &["x.g00", "a/y.g00"])],
        );
        let operation = of(siglus.engine, Action::Extract)[0];
        let values = operation.defaults();
        let mut wanted = task(operation, &siglus, &chosen, &values);
        assert_eq!(names(&wanted.calls(texts()).unwrap()), [None]);
        wanted.scope = Scope::Pack(1);
        let all = list(&["g00/x.g00", "g00/a/y.g00"]);
        assert_eq!(names(&wanted.calls(texts()).unwrap()), [all]);
        wanted.scope = Scope::Chosen;
        assert_eq!(
            names(&wanted.calls(texts()).unwrap()),
            [list(&["g00/x.g00"])]
        );
        wanted.scope = Scope::Pack(0);
        assert!(wanted.calls(texts()).is_err());

        // Loose files are left out, and told if there is nothing else.
        let mut bgi = bgi;
        bgi.packs[1].is_loose = true;
        bgi.packs[1].path = root.clone();
        let operation = of(bgi.engine, Action::Extract)[0];
        let values = operation.defaults();
        let mut wanted = task(operation, &bgi, &chosen, &values);
        assert_eq!(wanted.calls(texts()).unwrap()[0].args[2], root.as_os_str());
        wanted.scope = Scope::Chosen;
        assert_eq!(names(&wanted.calls(texts()).unwrap()), [list(&["2"])]);
        let loose = BTreeSet::from([(1, 0)]);
        wanted.chosen = &loose;
        assert_eq!(wanted.calls(texts()).unwrap_err(), texts().only_loose);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn patches_take_the_next_name() {
        let root = Path::new("no-such-game");
        let name = |engine, packs: &[(&str, &[&str])]| {
            let game = game(engine, root, packs);
            let operation = of(engine, Action::Repack)[0];
            let values = vec!["x".to_owned(); operation.settings.len()];
            operation.file_name(&game, "data.x", &values)
        };
        let packs: &[(&str, &[&str])] =
            &[("data.xp3", &[]), ("patch.xp3", &[]), ("Patch3.xp3", &[])];
        assert_eq!(name("KiriKiri 2", packs), "patch4.xp3");
        assert_eq!(name("KiriKiri 2", &[]), "patch.xp3");
        assert_eq!(name("CatSystem2", &[("update04.int", &[])]), "update05.int");
        assert_eq!(name("NeXAS", &[("Update5.pac", &[])]), "Update5.pac");
        assert_eq!(name("BGI / Ethornell", &[]), "data.x");
    }

    /// Extracts some files of every pack with every operation, through the
    /// program itself. Skipped without the variable of the game's folder and
    /// `VNTOOLS_GUI_PROGRAM`, the program.
    fn extract(variable: &str) {
        let program = std::env::var_os("VNTOOLS_GUI_PROGRAM");
        let (Some(folder), Some(program)) = (std::env::var_os(variable), program) else {
            return;
        };
        let opened = browse::Game::open(Path::new(&folder)).unwrap();
        let game = GameInfo::new(folder.into(), &opened);
        let root = std::env::temp_dir().join(format!("vntools-{variable}-{}", std::process::id()));
        for (i, operation) in of(game.engine, Action::Extract).into_iter().enumerate() {
            let mut chosen = BTreeSet::new();
            for (p, pack) in game.packs.iter().enumerate() {
                if pack.is_loose {
                    continue;
                }
                let small = pack.members.iter().enumerate();
                let small = small.filter(|(_, m)| operation.is_for(m.category) && m.size < 1 << 22);
                let small: Vec<usize> = small.map(|(i, _)| i).collect();
                chosen.extend(small.iter().step_by(small.len() / 3 + 1).map(|&m| (p, m)));
            }
            let values = operation.defaults();
            let output = root.join(i.to_string());
            let mut wanted = task(operation, &game, &chosen, &values);
            (wanted.scope, wanted.output) = (Scope::Chosen, output.clone());
            let calls = wanted.calls(texts()).unwrap();
            let count = calls.len();
            let mut job = crate::job::Job::start(program.clone().into(), calls, output, || {});
            job.wait();
            let mut pending = vec![job.output.clone()];
            let mut files = 0;
            while let Some(folder) = pending.pop() {
                for item in std::fs::read_dir(folder).unwrap() {
                    let path = item.unwrap().path();
                    let name = path.file_name().unwrap().to_string_lossy().into_owned();
                    if path.is_dir() {
                        pending.push(path);
                    } else if !name.starts_with('_') {
                        files += 1;
                    }
                }
            }
            let name = operation.command.join(" ");
            println!(
                "{name}: {} chosen, {count} calls, {files} files",
                chosen.len()
            );
            assert_eq!(
                job.outcome,
                Some(crate::job::Outcome::Done),
                "{:#?}",
                job.lines
            );
            // No more than what was chosen, but for pictures in several parts.
            assert!(files > 0 && files < chosen.len() * 60, "{files}");
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    macro_rules! extracts {
        ($($name:ident $variable:literal;)*) => {
            $(#[test]
            fn $name() {
                extract($variable);
            })*
        };
    }

    extracts! {
        extract_advhd "ADVHD_GAME_DIR";
        extract_bgi "BGI_GAME_DIR";
        extract_cs2 "CS2_GAME_DIR";
        extract_fs "FS_GAME_DIR";
        extract_fvp "FVP_GAME_DIR";
        extract_krkr "KRKR_GAME_DIR";
        extract_nexas "NEXAS_GAME_DIR";
        extract_siglus "SIGLUS_GAME_DIR";
        extract_yeti "YETI_GAME_DIR";
        extract_adv2 "ADV2_GAME_DIR";
        extract_adv3 "ADV3_GAME_DIR";
        extract_lpp "LPP_GAME_DIR";
        extract_mainsystem "MAINSYSTEM_GAME_DIR";
        extract_pbox "PBOX_GAME_DIR";
        extract_summer_radish "SUMMER_RADISH_GAME_DIR";
        extract_tcd3 "TCD3_GAME_DIR";
    }
}
