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
    /// The extension of the file that it writes, or none for a folder.
    pub writes: Option<&'static str>,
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
    writes: None,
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
        writes: Some("arc"),
        ..REPACK
    },
    Operation {
        engine: "AdvHD",
        command: &["advhd", "pack"],
        writes: Some("arc"),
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
        writes: Some("arc"),
        ..REPACK
    },
    Operation {
        engine: "BGI / Ethornell",
        command: &["bgi", "pack"],
        settings: &[LIKE],
        writes: Some("arc"),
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
        writes: Some("int"),
        ..REPACK
    },
    Operation {
        engine: "CatSystem2",
        command: &["cs2", "pack"],
        settings: &[LIKE, KEY],
        writes: Some("int"),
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
        writes: Some("pd"),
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
        writes: Some("bin"),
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
        writes: Some("xp3"),
        ..REPACK
    },
    Operation {
        engine: "KiriKiri 2",
        command: &["krkr", "pack"],
        settings: &[LIKE],
        writes: Some("xp3"),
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
        writes: Some("pac"),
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
                control: Control::Choice(&["none", "lzss", "huffman", "zlib", "zlib-if-smaller"]),
            },
        ],
        writes: Some("pac"),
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
        writes: Some("cpk"),
        ..REPACK
    },
    Operation {
        engine: "Yeti / Regista",
        name: |t| t.pack_folder,
        command: &["yeti", "pack"],
        writes: Some("cpk"),
        folder: RAW_FOLDER,
        ..REPACK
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

    pub fn is_encoder(&self) -> bool {
        self.command == ["fvp", "encode"]
    }

    /// The name for the pack that it writes: the original's or, for a patch,
    /// the next one that the game would load.
    pub fn file_name(&self, game: &GameInfo, original: &str, values: &[String]) -> String {
        let is_patch = self.command == ["krkr", "patch"]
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

/// The folder that has the packs, if it is one.
pub fn packs_folder(game: &GameInfo) -> Option<&Path> {
    let mut parents = game.packs.iter().map(|pack| pack.path.parent());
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
        if self.output.as_os_str().is_empty() {
            return Err(missing(texts.output));
        }
        // Whole, so that a name that starts with a dash is not an option.
        let output = std::path::absolute(&self.output).map_err(|e| e.to_string())?;
        if is_in_game(&output, self.game) {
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
                // In one piece, as a value may start with a dash.
                _ => settings.push(format!("{}={value}", setting.flag).into()),
            }
        }
        let command = self.operation.command.iter().map(OsString::from);
        let call = |inputs: Vec<OsString>, output: &Path, members| Call {
            args: (command.clone())
                .chain(inputs)
                .chain(["--output".into(), output.as_os_str().to_owned()])
                .chain(settings.iter().cloned())
                .collect(),
            members,
            file: self.operation.writes.map(|_| output.to_owned()),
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
                    return Err(texts.nothing_to_extract.to_owned());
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
                        _ if self.folder.as_os_str().is_empty() => {
                            return Err(missing(texts.folder));
                        }
                        _ => {
                            let folder = std::path::absolute(&self.folder);
                            folder.map_err(|e| e.to_string())?.into()
                        }
                    });
                }
                vec![call(paths, &output, None)]
            }
        };
        if calls.is_empty() {
            return Err(texts.nothing_to_extract.to_owned());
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
            folder: "edited".into(),
            output: "out".into(),
            values,
        }
    }

    /// Every engine has both actions, and the commands take the settings.
    #[test]
    fn commands_take_their_settings() {
        for engine in browse::engine_names() {
            assert!(!of(engine, Action::Extract).is_empty(), "{engine}");
            assert!(!of(engine, Action::Repack).is_empty(), "{engine}");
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
        for operation in ALL {
            let mut command = vntools_cli::command();
            for name in operation.command {
                command = command.find_subcommand(name).unwrap().clone();
            }
            for option in command.get_arguments().filter(|a| !a.is_positional()) {
                let long = option.get_long().unwrap();
                let flag = format!("--{long}");
                let is_here = operation.settings.iter().any(|s| s.flag == flag);
                assert!(
                    is_here || left_out.contains(&long),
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
    }
}
