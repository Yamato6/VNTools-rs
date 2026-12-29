//! What the program remembers: the language and the games opened, in
//! `settings.json` of the user's configuration folder.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use serde_json::{Value, json};

use crate::texts::Language;

const MAX_RECENT: usize = 12;
const DEFAULT_VOLUME: u8 = 70;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recent {
    pub path: PathBuf,
    pub engine: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub language: Language,
    /// The last one opened first.
    pub recent: Vec<Recent>,
    /// Where the files of the games go, each in a folder of its own.
    pub output: Option<PathBuf>,
    /// Of the sounds, out of 100.
    pub volume: u8,
    /// They are heard as soon as they are chosen.
    pub plays_alone: bool,
    /// The folder of PO files chosen for each source of text, until the
    /// program ends.
    pub translations: HashMap<PathBuf, PathBuf>,
    /// Where they are kept. Without it nothing is saved.
    file: Option<PathBuf>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings::parse("")
    }
}

fn file() -> Option<PathBuf> {
    let variable = |name| std::env::var_os(name).map(PathBuf::from);
    let folder = if cfg!(windows) {
        variable("APPDATA")?
    } else if cfg!(target_os = "macos") {
        variable("HOME")?.join("Library/Application Support")
    } else {
        variable("XDG_CONFIG_HOME").or_else(|| Some(variable("HOME")?.join(".config")))?
    };
    Some(folder.join("VNTools").join("settings.json"))
}

impl Settings {
    /// The saved ones; what is missing or damaged takes its default.
    pub fn load() -> Self {
        let file = file();
        let text = file.as_ref().and_then(|file| fs::read_to_string(file).ok());
        Settings {
            file,
            ..Settings::parse(&text.unwrap_or_default())
        }
    }

    pub fn save(&self) -> Result<(), String> {
        let Some(file) = &self.file else {
            return Ok(());
        };
        let folder = file.parent().unwrap_or(file);
        let error = |e: std::io::Error| format!("{}: {e}", file.display());
        fs::create_dir_all(folder).map_err(error)?;
        // Through another file, so that a failure keeps the old one.
        let temporary = file.with_extension("tmp");
        fs::write(&temporary, self.to_json()).map_err(error)?;
        fs::rename(&temporary, file).map_err(error)
    }

    fn parse(text: &str) -> Self {
        let value: Value = serde_json::from_str(text).unwrap_or_default();
        let language = value["language"].as_str().and_then(Language::from_code);
        let recent = value["recent"].as_array().into_iter().flatten();
        let recent = recent.filter_map(|game| {
            Some(Recent {
                path: PathBuf::from(game["path"].as_str()?),
                engine: game["engine"].as_str().unwrap_or_default().to_owned(),
            })
        });
        Settings {
            language: language.unwrap_or_default(),
            recent: recent.take(MAX_RECENT).collect(),
            output: value["output"].as_str().map(PathBuf::from),
            volume: (value["volume"].as_u64())
                .map_or(DEFAULT_VOLUME, |volume| volume.min(100) as u8),
            plays_alone: value["plays_alone"].as_bool().unwrap_or_default(),
            translations: HashMap::new(),
            file: None,
        }
    }

    fn to_json(&self) -> String {
        // A path that is not Unicode cannot be written, so it is left out.
        let recent = self.recent.iter().filter_map(|game| {
            let path = game.path.to_str()?;
            Some(json!({ "path": path, "engine": game.engine }))
        });
        let value = json!({
            "language": self.language.code(),
            "recent": recent.collect::<Vec<_>>(),
            "volume": self.volume,
            "plays_alone": self.plays_alone,
            "output": self.output.as_ref().and_then(|path| path.to_str()),
        });
        format!("{value:#}\n")
    }

    /// The folder for the files of the games.
    pub fn output_folder(&self) -> PathBuf {
        let home = || std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"));
        (self.output.clone()).unwrap_or_else(|| {
            let home = home().map_or_else(std::env::temp_dir, PathBuf::from);
            home.join("VNTools")
        })
    }

    /// Puts a game first in the list.
    pub fn remember(&mut self, path: PathBuf, engine: &str) {
        self.recent.retain(|game| game.path != path);
        let engine = engine.to_owned();
        self.recent.insert(0, Recent { path, engine });
        self.recent.truncate(MAX_RECENT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_come_back() {
        let mut settings = Settings {
            language: Language::Spanish,
            output: Some(PathBuf::from("D:/out")),
            volume: 0,
            plays_alone: true,
            ..Settings::default()
        };
        for i in 0..MAX_RECENT + 3 {
            settings.remember(PathBuf::from(format!("C:/ゲーム/{i}")), "FS");
        }
        settings.remember(PathBuf::from("C:/ゲーム/9"), "FVP");
        assert_eq!(settings.recent.len(), MAX_RECENT);
        assert_eq!(settings.recent[0].engine, "FVP");
        assert_eq!(Settings::parse(&settings.to_json()), settings);
    }

    #[test]
    fn damaged_settings_are_defaults() {
        for text in ["", "[]", "{\"language\": 3, \"recent\": [1, {}]}"] {
            assert_eq!(Settings::parse(text), Settings::default(), "{text}");
        }
    }
}
