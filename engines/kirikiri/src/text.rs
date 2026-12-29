//! The text of the games that keep it in scene databases (KAGEX), and
//! translations as PO files.
//!
//! Three [`Database`] files hold it, not the `.ks` scripts:
//!
//! - `scene.sdb`: the characters' names, the scripts, and their scenes with
//!   their titles;
//! - `scenedata.sdb`: the lines and the choices of each scene;
//! - `scenepatch.sdb`: tables as those of `scenedata.sdb`. The lines of a
//!   scene that has any here are all read from here; so are its choices.
//!
//! Each text has a [`Key`], which is the context of its PO message:
//!
//! | Key | Text |
//! |---|---|
//! | `S<scene>` | title of a scene |
//! | `T<scene>.<line>` | line |
//! | `N<scene>.<line>` | name shown in a line instead of the character's |
//! | `C<scene>.<number>` | choice |
//! | `M<number>` | name of a character |
//!
//! A shown name is one message for all its lines in the script, with the
//! first one as context. The `msgid` is the original text, so stale
//! translations are detected.
//!
//! The game looks a character up in `envinit.tjs` by the `M` name, for its
//! voice, its sprites, and its `nameAlias`, the name that is shown. So a
//! translation of one is reported unless `envinit.tjs` has it too.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::path::Path;
use std::str::FromStr;

use thiserror::Error;
use vntools_po::txt::unescape;
use vntools_po::{Catalog, Message};

use crate::sqlite::{Database, SqliteError, Table, Value};

/// The databases, by the names of their files.
pub const SCENE_DB: &str = "scene.sdb";
pub const DATA_DB: &str = "scenedata.sdb";
pub const PATCH_DB: &str = "scenepatch.sdb";

/// The name of the characters' names among those of the scripts.
pub const NAMES: &str = "_names";

#[derive(Debug, Error)]
pub enum TextError {
    #[error("{0}: {1}")]
    Database(&'static str, SqliteError),
    #[error("{0} has no table {1} with a column {2}")]
    Missing(&'static str, &'static str, &'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TextKind {
    Title,
    Line,
    /// The name shown in a line.
    ShownName,
    Choice,
    /// The name of a character.
    Name,
}

impl TextKind {
    const LETTERS: [(char, TextKind); 5] = [
        ('S', TextKind::Title),
        ('T', TextKind::Line),
        ('N', TextKind::ShownName),
        ('C', TextKind::Choice),
        ('M', TextKind::Name),
    ];

    /// Whether its keys have a second number.
    fn is_in_scene(self) -> bool {
        !matches!(self, TextKind::Title | TextKind::Name)
    }
}

/// The place of a text in the databases.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Key {
    pub kind: TextKind,
    /// The scene, or the number of a character's name.
    pub id: i64,
    /// Its number in the scene; 0 for titles and names.
    pub index: i64,
}

impl Key {
    fn new(kind: TextKind, id: i64, index: i64) -> Self {
        Self { kind, id, index }
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let letter = (TextKind::LETTERS.iter()).find(|(_, kind)| *kind == self.kind);
        write!(f, "{}{}", letter.map_or('?', |(c, _)| *c), self.id)?;
        if self.kind.is_in_scene() {
            write!(f, ".{}", self.index)?;
        }
        Ok(())
    }
}

impl FromStr for Key {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, ()> {
        let mut chars = text.chars();
        let letter = chars.next().ok_or(())?;
        let (_, kind) = *(TextKind::LETTERS.iter())
            .find(|(c, _)| *c == letter)
            .ok_or(())?;
        let (id, index) = match (kind.is_in_scene(), chars.as_str().split_once('.')) {
            (true, Some((id, index))) => (id, index),
            (false, None) => (chars.as_str(), "0"),
            _ => return Err(()),
        };
        let number = |text: &str| text.parse().map_err(drop);
        Ok(Self::new(kind, number(id)?, number(index)?))
    }
}

/// The databases as the game loads them.
#[derive(Clone, Debug, PartialEq)]
pub struct Databases {
    pub scene: Database,
    pub data: Database,
    pub patch: Option<Database>,
}

impl Databases {
    pub fn parse(scene: &[u8], data: &[u8], patch: Option<&[u8]>) -> Result<Self, TextError> {
        let parse = |name, data| Database::parse(data).map_err(|e| TextError::Database(name, e));
        Ok(Self {
            scene: parse(SCENE_DB, scene)?,
            data: parse(DATA_DB, data)?,
            patch: patch.map(|patch| parse(PATCH_DB, patch)).transpose()?,
        })
    }
}

/// A table and the places of some of its columns.
fn columns<'a, const N: usize>(
    file: &'static str,
    db: &'a Database,
    table: &'static str,
    names: [&'static str; N],
) -> Result<(&'a Table, [usize; N]), TextError> {
    let missing = |name| TextError::Missing(file, table, name);
    let found = db.table(table).ok_or(missing(names[0]))?;
    let mut places = [0; N];
    for (place, name) in places.iter_mut().zip(names) {
        *place = found.column(name).ok_or(missing(name))?;
    }
    Ok((found, places))
}

/// One text of a script.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextEntry {
    /// Where it is: one key, or several for a shown name.
    pub keys: Vec<Key>,
    pub text: String,
    /// For a line: the name shown with it.
    pub speaker: Option<String>,
    /// For a line: the file of its voice.
    pub voice: Option<String>,
}

impl TextEntry {
    fn new(key: Key, text: &str) -> Self {
        Self {
            keys: vec![key],
            text: text.to_owned(),
            speaker: None,
            voice: None,
        }
    }

    pub fn key(&self) -> Key {
        self.keys[0]
    }
}

/// The texts of a `.ks` script, or the characters' names ([`NAMES`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Script {
    /// Without `.ks`.
    pub name: String,
    pub entries: Vec<TextEntry>,
}

struct Line {
    index: i64,
    name: i64,
    shown: Option<String>,
    text: String,
    voice: Option<String>,
}

type Choices = Vec<(i64, String)>;

/// The text the game shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameText {
    /// The characters' names, and then the scripts in the order of their
    /// first scenes. Empty texts are left out.
    pub scripts: Vec<Script>,
}

fn read_lines(
    file: &'static str,
    db: &Database,
    lines: &mut BTreeMap<i64, Vec<Line>>,
) -> Result<(), TextError> {
    let names = ["scene", "idx", "name", "disp", "text", "voice"];
    let (table, [scene, index, name, shown, text, voice]) = columns(file, db, "text", names)?;
    let mut read: BTreeMap<i64, Vec<Line>> = BTreeMap::new();
    for row in &table.rows {
        let get = |column| table.get(row, column);
        let Some(scene) = get(scene).as_integer() else {
            continue;
        };
        // Any row of a scene hides the lines it had.
        let lines = read.entry(scene).or_default();
        let Some(index) = get(index).as_integer() else {
            continue;
        };
        let voice = match get(voice) {
            Value::Text(voice) => Some(voice.clone()),
            // The files of several voices, among other data.
            _ => None,
        };
        lines.push(Line {
            index,
            name: get(name).as_integer().unwrap_or(0),
            shown: get(shown).to_text().filter(|shown| !shown.is_empty()),
            text: get(text).to_text().unwrap_or_default(),
            voice: voice.filter(|voice| !voice.is_empty()),
        });
    }
    for lines in read.values_mut() {
        lines.sort_by_key(|line| line.index);
    }
    lines.extend(read);
    Ok(())
}

fn read_choices(
    file: &'static str,
    db: &Database,
    choices: &mut BTreeMap<i64, Choices>,
) -> Result<(), TextError> {
    let (table, [scene, index, text]) = columns(file, db, "next", ["scene", "idx", "text"])?;
    let mut read: BTreeMap<i64, Choices> = BTreeMap::new();
    for row in &table.rows {
        let get = |column| table.get(row, column);
        let Some(scene) = get(scene).as_integer() else {
            continue;
        };
        // A scene without choices here hides those it had, too.
        let choices = read.entry(scene).or_default();
        let Some(index) = get(index).as_integer() else {
            continue;
        };
        choices.extend(get(text).to_text().map(|text| (index, text)));
    }
    for choices in read.values_mut() {
        choices.sort_by_key(|(index, _)| *index);
    }
    choices.extend(read);
    Ok(())
}

impl GameText {
    pub fn new(dbs: &Databases) -> Result<Self, TextError> {
        let numbered = |table: &'static str, value: &'static str| {
            let (table, [id, value]) = columns(SCENE_DB, &dbs.scene, table, ["id", value])?;
            let rows = table.rows.iter().filter_map(|row| {
                let id = table.get(row, id).as_integer()?;
                Some((id, table.get(row, value).to_text().unwrap_or_default()))
            });
            Ok(rows.collect::<BTreeMap<i64, String>>())
        };
        let names = numbered("name", "name")?;
        let storages = numbered("storage", "name")?;
        let titles = numbered("scene", "title")?;
        let (mut lines, mut choices) = (BTreeMap::new(), BTreeMap::new());
        for (file, db) in [(DATA_DB, Some(&dbs.data)), (PATCH_DB, dbs.patch.as_ref())] {
            if let Some(db) = db {
                read_lines(file, db, &mut lines)?;
                read_choices(file, db, &mut choices)?;
            }
        }

        // The scenes of each script, and those of no script on their own.
        let (table, [id, storage]) = columns(SCENE_DB, &dbs.scene, "scene", ["id", "storage"])?;
        let mut order: Vec<String> = Vec::new();
        let mut scenes: HashMap<String, Vec<i64>> = HashMap::new();
        let mut add = |script: Option<&String>, scene: i64| {
            let script = script.filter(|name| !name.is_empty());
            let script = script.map_or_else(|| format!("scene_{scene}"), |name| stem(name));
            let scenes = scenes.entry(script.clone()).or_default();
            if scenes.is_empty() {
                order.push(script);
            }
            scenes.push(scene);
        };
        let mut known = BTreeSet::new();
        for row in &table.rows {
            let Some(id) = table.get(row, id).as_integer() else {
                continue;
            };
            known.insert(id);
            let storage = table.get(row, storage).as_integer();
            add(storage.and_then(|storage| storages.get(&storage)), id);
        }
        let others: BTreeSet<i64> = lines.keys().chain(choices.keys()).copied().collect();
        for &scene in others.difference(&known) {
            add(None, scene);
        }

        let entry = |kind, id, text: &str| TextEntry::new(Key::new(kind, id, 0), text);
        let mut scripts = vec![Script {
            name: NAMES.to_owned(),
            entries: (names.iter())
                .map(|(&id, name)| entry(TextKind::Name, id, name))
                .collect(),
        }];
        for name in order {
            let mut entries: Vec<TextEntry> = Vec::new();
            let mut shown_names: HashMap<&str, usize> = HashMap::new();
            for &scene in &scenes[&name] {
                if let Some(title) = titles.get(&scene) {
                    entries.push(entry(TextKind::Title, scene, title));
                }
                for line in lines.get(&scene).into_iter().flatten() {
                    if let Some(shown) = &line.shown {
                        let key = Key::new(TextKind::ShownName, scene, line.index);
                        if let Some(&at) = shown_names.get(shown.as_str()) {
                            entries[at].keys.push(key);
                        } else {
                            shown_names.insert(shown, entries.len());
                            entries.push(TextEntry::new(key, shown));
                        }
                    }
                    let speaker = line.shown.as_ref().or_else(|| names.get(&line.name));
                    entries.push(TextEntry {
                        speaker: speaker.filter(|name| !name.is_empty()).cloned(),
                        voice: line.voice.clone(),
                        ..TextEntry::new(Key::new(TextKind::Line, scene, line.index), &line.text)
                    });
                }
                for (index, choice) in choices.get(&scene).into_iter().flatten() {
                    let key = Key::new(TextKind::Choice, scene, *index);
                    entries.push(TextEntry::new(key, choice));
                }
            }
            scripts.push(Script { name, entries });
        }
        for script in &mut scripts {
            script.entries.retain(|entry| !entry.text.is_empty());
        }
        scripts.retain(|script| !script.entries.is_empty());
        Ok(Self { scripts })
    }

    pub fn entries(&self) -> impl Iterator<Item = &TextEntry> {
        self.scripts.iter().flat_map(|script| &script.entries)
    }

    /// Every text by each of its keys.
    pub fn by_key(&self) -> HashMap<Key, &str> {
        self.entries()
            .flat_map(|entry| entry.keys.iter().map(|&key| (key, entry.text.as_str())))
            .collect()
    }
}

/// The name of a script without its extension.
fn stem(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem.to_owned(),
        _ => name.to_owned(),
    }
}

/// Whether `envinit.tjs`, decoded, has a character with this name.
pub fn has_character(envinit: &str, name: &str) -> bool {
    let key = format!("\"{name}\"");
    envinit.lines().any(|line| {
        let line = line.split("//").next().unwrap_or(line);
        (line.split_once(&key)).is_some_and(|(_, rest)| rest.trim_start().starts_with("=>"))
    })
}

/// Builds the PO catalog of a script, with empty translations. `language`
/// goes to the `Language` header (may be empty). With the `reference` texts
/// of another version ([`GameText::by_key`]), those that differ are added as
/// comments.
pub fn export(script: &Script, language: &str, reference: &HashMap<Key, &str>) -> Catalog {
    let mut catalog = Catalog {
        header_comments: vec![format!("Text of {}, extracted by vntools.", script.name)],
        ..Catalog::default()
    };
    if script.name == NAMES {
        catalog.header_comments.push(
            "The game finds a character's voice and sprites by these names in envinit.tjs: \
             to change only the name it shows, give the character a nameAlias there."
                .to_owned(),
        );
    }
    for (field, value) in [
        ("Project-Id-Version", script.name.as_str()),
        ("MIME-Version", "1.0"),
        ("Content-Type", "text/plain; charset=UTF-8"),
        ("Content-Transfer-Encoding", "8bit"),
        ("Language", language),
        ("X-Generator", "vntools"),
    ] {
        catalog.set_header_field(field, value);
    }
    let one_line = |text: &str| text.replace(['\r', '\n'], " ");
    for entry in &script.entries {
        let key = entry.key();
        let mut comments = Vec::new();
        match key.kind {
            TextKind::Line => {}
            TextKind::Title => comments.push("title of the scene".to_owned()),
            TextKind::ShownName => {
                comments.push(format!("speaker's name, in {} lines", entry.keys.len()));
            }
            TextKind::Choice => comments.push("choice".to_owned()),
            TextKind::Name => comments.push("name of a character".to_owned()),
        }
        if let Some(speaker) = &entry.speaker {
            comments.push(format!("spoken by {}", one_line(speaker)));
        }
        if let Some(voice) = &entry.voice {
            comments.push(format!("voice: {}", one_line(voice)));
        }
        if let Some(text) = reference.get(&key).filter(|text| **text != entry.text) {
            comments.push(format!("reference: {}", one_line(text)));
        }
        catalog.messages.push(Message {
            context: Some(key.to_string()),
            id: entry.text.clone(),
            extracted_comments: comments,
            ..Message::default()
        });
    }
    catalog
}

/// Reads a text file of the Python VNTools' KiriKiri Tools, `KEY|TEXT` per
/// line with `\n`, `\r` and `\\` escaped. Blank lines and comments (`#`)
/// are skipped. Returns the texts, a later line winning, and warnings for
/// lines that could not be read.
pub fn read_txt(text: &str) -> (BTreeMap<Key, String>, Vec<String>) {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut texts = BTreeMap::new();
    let mut warnings = Vec::new();
    for (n, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let parsed = (line.split_once('|'))
            .and_then(|(key, text)| Some((key.trim().parse().ok()?, unescape(text))));
        match parsed {
            Some((key, text)) => {
                texts.insert(key, text);
            }
            None => warnings.push(format!("line {}: not KEY|TEXT", n + 1)),
        }
    }
    (texts, warnings)
}

/// Fills the catalog that [`export`] gave for `script` with the texts of
/// Python text files, and takes them out of `texts`. One equal to the
/// original stays untranslated. A shown name takes the first translation of
/// its lines. Returns warnings for what cannot be kept.
pub fn fill_from_txt(
    catalog: &mut Catalog,
    script: &Script,
    texts: &mut BTreeMap<Key, String>,
) -> Vec<String> {
    let mut warnings = Vec::new();
    for (message, entry) in catalog.messages.iter_mut().zip(&script.entries) {
        for key in &entry.keys {
            let Some(text) = texts.remove(key) else {
                continue;
            };
            if text == message.id {
                continue;
            }
            if text.is_empty() {
                warnings.push(format!("{key}: empty; the original is kept"));
            } else if message.string.is_empty() {
                message.string = text;
            } else if message.string != text {
                warnings.push(format!(
                    "{key}: {} is {text:?} here and {:?} before, which is used",
                    message.id, message.string
                ));
            }
        }
    }
    warnings
}

/// What is wrong with the codes of a translation: `%` and digits set the
/// size of the letters, and `[reading]` goes over the next letter.
fn broken_codes(original: &str, text: &str) -> Option<&'static str> {
    let mut rest = text;
    while let Some(at) = rest.find('%') {
        rest = &rest[at + 1..];
        if !rest.starts_with(|c: char| c.is_ascii_digit()) && !original.contains('%') {
            return Some("% starts a code, and is not shown; write ％");
        }
    }
    let mut rest = text;
    while let Some((_, after)) = rest.split_once('[') {
        match after.split_once(']') {
            Some((_, after)) => rest = after,
            None => return Some("[ starts a reading, and there is no ]"),
        }
    }
    if text.contains('\\') && !original.contains('\\') {
        return Some("\\ starts a code, and is not shown; write ＼");
    }
    None
}

/// A problem found in a translation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Issue {
    /// A PO file could not be read or parsed.
    File { file: String, error: String },
    /// A message whose context is not one [`export`] writes.
    BadContext { file: String, context: String },
    /// A translation for a text that is not in the game, or not a shown
    /// name's first one.
    UnknownEntry { key: Key },
    /// Two translations of one text. The first is used.
    Repeated { file: String, key: Key },
    /// The original text changed: the translation was made for another
    /// version. It is not applied.
    Stale {
        key: Key,
        expected: String,
        found: String,
    },
    /// It holds a control character. It is not applied.
    Control { key: Key, character: char },
    /// It has only spaces. It is not applied.
    Blank { key: Key },
    /// Its codes are not as they should be. It is applied.
    Codes { key: Key, problem: &'static str },
    /// A character's name that `envinit.tjs` does not have, when it had the
    /// original. It is applied.
    LostCharacter { key: Key, name: String },
    /// Two characters end with one name, which joins them. It is applied.
    SameName { key: Key, name: String },
}

impl fmt::Display for Issue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File { file, error } => write!(f, "{file}: {error}"),
            Self::BadContext { file, context } => {
                write!(f, "{file}: context {context:?} is not the key of a text")
            }
            Self::UnknownEntry { key } => write!(f, "{key}: not a text of the game"),
            Self::Repeated { file, key } => {
                write!(
                    f,
                    "{file}: {key} was translated before; this one is not used"
                )
            }
            Self::Stale {
                key,
                expected,
                found,
            } => write!(
                f,
                "{key}: original changed (translated {expected:?}, game has {found:?}); skipped"
            ),
            Self::Control { key, character } => {
                write!(
                    f,
                    "{key}: holds a control character, {character:?}; skipped"
                )
            }
            Self::Blank { key } => write!(f, "{key}: only spaces; skipped"),
            Self::Codes { key, problem } => write!(f, "{key}: {problem}"),
            Self::LostCharacter { key, name } => write!(
                f,
                "{key}: envinit.tjs has no {name:?}, so the character loses its voice and \
                 sprites; to change only the name shown, use nameAlias there"
            ),
            Self::SameName { key, name } => {
                write!(f, "{key}: another character is also {name:?}")
            }
        }
    }
}

/// What applying a translation did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    /// Texts of the game.
    pub total: usize,
    /// Texts with a translation that was applied.
    pub translated: usize,
    /// Of those, the ones that differ from the original.
    pub changed: usize,
}

/// The new databases of a translated game.
#[derive(Clone, Debug, PartialEq)]
pub struct Applied {
    pub scene: Database,
    /// The scenes with changes, whole, and those the patch already had.
    pub patch: Database,
    pub progress: Progress,
    pub issues: Vec<Issue>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Translated {
    /// The original the translation was made from (`msgid`).
    source: String,
    text: String,
}

/// Translations by the key of their text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Translation {
    texts: BTreeMap<Key, Translated>,
}

impl Translation {
    /// Adds the translated messages of a catalog. Untranslated and fuzzy
    /// messages are skipped. `file` names the catalog in issues.
    pub fn add_catalog(&mut self, file: &str, catalog: &Catalog) -> Vec<Issue> {
        let mut issues = Vec::new();
        let file = || file.to_owned();
        for message in &catalog.messages {
            let context = message.context.as_deref().unwrap_or_default();
            let Ok(key) = context.parse::<Key>() else {
                issues.push(Issue::BadContext {
                    file: file(),
                    context: context.to_owned(),
                });
                continue;
            };
            if !message.is_translated() {
                continue;
            }
            if self.texts.contains_key(&key) {
                issues.push(Issue::Repeated { file: file(), key });
                continue;
            }
            let translated = Translated {
                source: message.id.clone(),
                text: message.string.clone(),
            };
            self.texts.insert(key, translated);
        }
        issues
    }

    /// Loads every `.po` file in a folder (not its subfolders), in name
    /// order. Files that cannot be read are reported as issues.
    pub fn load_dir(dir: &Path) -> std::io::Result<(Self, Vec<Issue>)> {
        let mut files = Vec::new();
        for item in std::fs::read_dir(dir)? {
            let path = item?.path();
            let extension = path.extension();
            if extension.is_some_and(|e| e.eq_ignore_ascii_case("po")) && path.is_file() {
                files.push(path);
            }
        }
        files.sort();
        let mut translation = Self::default();
        let mut issues = Vec::new();
        for path in files {
            let file = path.display().to_string();
            match std::fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|text| Catalog::parse(&text).map_err(|e| e.to_string()))
            {
                Ok(catalog) => issues.extend(translation.add_catalog(&file, &catalog)),
                Err(error) => issues.push(Issue::File { file, error }),
            }
        }
        Ok((translation, issues))
    }

    /// The databases with the translations written in. Stale or unwritable
    /// ones are skipped and reported. `envinit` is the decoded `envinit.tjs`
    /// of the game, to check the characters' names.
    pub fn apply(&self, dbs: &Databases, envinit: Option<&str>) -> Result<Applied, TextError> {
        let game = GameText::new(dbs)?;
        let by_key: HashMap<Key, &TextEntry> =
            game.entries().map(|entry| (entry.key(), entry)).collect();
        let mut progress = Progress {
            total: by_key.len(),
            ..Progress::default()
        };
        let mut issues = Vec::new();
        let mut changes: BTreeMap<Key, &str> = BTreeMap::new();
        for (&key, translated) in &self.texts {
            let Some(entry) = by_key.get(&key) else {
                issues.push(Issue::UnknownEntry { key });
                continue;
            };
            if entry.text != translated.source {
                issues.push(Issue::Stale {
                    key,
                    expected: translated.source.clone(),
                    found: entry.text.clone(),
                });
                continue;
            }
            let text = translated.text.as_str();
            if text != entry.text {
                if let Some(character) = (text.chars()).find(|c| c.is_control() && *c != '\n') {
                    issues.push(Issue::Control { key, character });
                    continue;
                }
                if text.trim().is_empty() {
                    issues.push(Issue::Blank { key });
                    continue;
                }
                if let Some(problem) = broken_codes(&entry.text, text) {
                    issues.push(Issue::Codes { key, problem });
                }
                progress.changed += 1;
                changes.extend(entry.keys.iter().map(|&key| (key, text)));
            }
            progress.translated += 1;
        }
        issues.extend(check_names(&game, &changes, envinit));

        let mut scene = dbs.scene.clone();
        let mut patch = (dbs.patch.clone()).unwrap_or_else(|| dbs.data.without_rows());
        let of = |kinds: &[TextKind]| -> Vec<(Key, &str)> {
            let changes = changes.iter().filter(|(key, _)| kinds.contains(&key.kind));
            changes.map(|(&key, &text)| (key, text)).collect()
        };
        for (kind, table, column) in [
            (TextKind::Name, "name", "name"),
            (TextKind::Title, "scene", "title"),
        ] {
            let changes: HashMap<i64, &str> = (of(&[kind]).into_iter())
                .map(|(key, text)| (key.id, text))
                .collect();
            let (_, [id, column]) = columns(SCENE_DB, &scene, table, ["id", column])?;
            let table = scene.table_mut(table).expect("a table with columns");
            for row in 0..table.rows.len() {
                let id = table.get(&table.rows[row], id).as_integer();
                if let Some(text) = id.and_then(|id| changes.get(&id)) {
                    table.set(row, column, Value::Text((*text).to_owned()));
                }
            }
        }
        let lines = of(&[TextKind::Line, TextKind::ShownName]);
        write_scenes(&dbs.data, &mut patch, "text", &lines)?;
        write_scenes(&dbs.data, &mut patch, "next", &of(&[TextKind::Choice]))?;
        Ok(Applied {
            scene,
            patch,
            progress,
            issues,
        })
    }
}

fn check_names(
    game: &GameText,
    changes: &BTreeMap<Key, &str>,
    envinit: Option<&str>,
) -> Vec<Issue> {
    let mut issues = Vec::new();
    let mut used: HashMap<&str, usize> = HashMap::new();
    let names = || game.entries().filter(|e| e.key().kind == TextKind::Name);
    let new_name = |entry: &TextEntry| changes.get(&entry.key()).copied();
    for entry in names() {
        *used
            .entry(new_name(entry).unwrap_or(&entry.text))
            .or_default() += 1;
    }
    for entry in names() {
        let Some(name) = new_name(entry) else {
            continue;
        };
        let (key, name_used) = (entry.key(), used[name]);
        let name = name.to_owned();
        if envinit.is_some_and(|e| has_character(e, &entry.text) && !has_character(e, &name)) {
            let name = name.clone();
            issues.push(Issue::LostCharacter { key, name });
        }
        if name_used > 1 {
            issues.push(Issue::SameName { key, name });
        }
    }
    issues
}

/// Writes texts in a table of the patch. The scenes it does not have come
/// whole from `data` first, as the game reads each from a single database.
fn write_scenes(
    data: &Database,
    patch: &mut Database,
    name: &'static str,
    changes: &[(Key, &str)],
) -> Result<(), TextError> {
    if changes.is_empty() {
        return Ok(());
    }
    let needed = ["scene", "idx", "text"];
    let (table, [scene, index, text]) = columns(PATCH_DB, patch, name, needed)?;
    // Only the table of lines has it.
    let shown = table.column("disp");
    let scene_of = |table: &Table, row: usize, column| {
        let row = &table.rows[row];
        table.get(row, column).as_integer()
    };
    let present: BTreeSet<i64> = (0..table.rows.len())
        .filter_map(|row| scene_of(table, row, scene))
        .collect();
    let (source, [source_scene]) = columns(DATA_DB, data, name, ["scene"])?;
    let places: Vec<Option<usize>> = (table.columns.iter())
        .map(|column| source.column(column))
        .collect();
    let missing: BTreeSet<i64> = (changes.iter())
        .map(|(key, _)| key.id)
        .filter(|scene| !present.contains(scene))
        .collect();

    let table = patch.table_mut(name).expect("a table with columns");
    for row in 0..source.rows.len() {
        if scene_of(source, row, source_scene).is_some_and(|scene| missing.contains(&scene)) {
            let row = &source.rows[row];
            let values = places.iter().map(|place| match place {
                Some(place) => source.get(row, *place).clone(),
                None => Value::Null,
            });
            table.push(values.collect());
        }
    }
    let changes: HashMap<Key, &str> = changes.iter().copied().collect();
    for row in 0..table.rows.len() {
        let get = |column| scene_of(table, row, column);
        let (Some(id), Some(number)) = (get(scene), get(index)) else {
            continue;
        };
        let is_line = name == "text";
        let kind = if is_line {
            TextKind::Line
        } else {
            TextKind::Choice
        };
        let columns = [(kind, Some(text)), (TextKind::ShownName, shown)];
        for (kind, column) in columns {
            let new = changes.get(&Key::new(kind, id, number));
            if let (Some(new), Some(column)) = (new, column) {
                table.set(row, column, Value::Text((*new).to_owned()));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sqlite::tests::database;

    const DATA: [(&str, &str); 2] = [
        (
            "text",
            "CREATE TABLE text (scene INTEGER not null,idx INTEGER not null,name INTEGER,\
             disp STRING,text STRING,voice OCTET,PRIMARY KEY (scene,idx))",
        ),
        (
            "next",
            "CREATE TABLE next (scene INTEGER not null,idx INTEGER not null,next,text STRING,\
             PRIMARY KEY (scene, idx))",
        ),
    ];

    fn text(text: &str) -> Value {
        Value::Text(text.to_owned())
    }

    fn line(db: &mut Database, scene: i64, index: i64, name: i64, shown: &str, line: &str) {
        let shown = if shown.is_empty() {
            Value::Null
        } else {
            text(shown)
        };
        let [scene, index, name] = [scene, index, name].map(Value::Integer);
        let voice = text("v01");
        let row = vec![scene, index, name, shown, text(line), voice];
        db.table_mut("text").unwrap().push(row);
    }

    fn choice(db: &mut Database, scene: i64, index: i64, choice: Option<&str>) {
        let choice = choice.map_or(Value::Null, text);
        let row = vec![
            Value::Integer(scene),
            Value::Integer(index),
            Value::Integer(9),
            choice,
        ];
        db.table_mut("next").unwrap().push(row);
    }

    /// Two scripts: `a` with scenes 1 and 3, `b` with 2, which the patch
    /// replaces.
    fn game() -> Databases {
        let tables = [
            (
                "name",
                "CREATE TABLE name (id INTEGER PRIMARY KEY, name STRING not null)",
            ),
            (
                "storage",
                "CREATE TABLE storage (id INTEGER PRIMARY KEY, name STRING not null)",
            ),
            (
                "scene",
                "CREATE TABLE scene (id INTEGER PRIMARY KEY, storage INTEGER not null, \
                 title STRING)",
            ),
        ];
        let mut scene = database(1024, 2, &tables);
        for (table, names) in [("name", ["匠", "朱里"]), ("storage", ["a.ks", "b.ks"])] {
            for name in names {
                scene
                    .table_mut(table)
                    .unwrap()
                    .push(vec![Value::Null, text(name)]);
            }
        }
        for (storage, title) in [(1, text("９月")), (2, Value::Null), (1, Value::Null)] {
            let row = vec![Value::Null, Value::Integer(storage), title];
            scene.table_mut("scene").unwrap().push(row);
        }
        let mut data = database(1024, 2, &DATA);
        line(&mut data, 1, 0, 1, "", "一");
        line(&mut data, 1, 1, 2, "？？？", "二");
        line(&mut data, 2, 0, 0, "", "old");
        line(&mut data, 2, 1, 0, "", "gone");
        line(&mut data, 3, 0, 2, "？？？", "三\n四");
        choice(&mut data, 1, 0, Some("はい"));
        choice(&mut data, 2, 0, Some("hidden"));
        let mut patch = data.without_rows();
        line(&mut patch, 2, 0, 0, "", "new");
        choice(&mut patch, 2, 0, None);
        Databases {
            scene,
            data,
            patch: Some(patch),
        }
    }

    fn listed(dbs: &Databases) -> Vec<(String, Vec<(String, String)>)> {
        (GameText::new(dbs).unwrap().scripts.into_iter())
            .map(|script| {
                let entries = script.entries.into_iter();
                let entries = entries.map(|entry| (entry.key().to_string(), entry.text));
                (script.name, entries.collect())
            })
            .collect()
    }

    fn translation(texts: &[(&str, &str, &str)]) -> (Translation, Vec<Issue>) {
        let messages = texts.iter().map(|(key, id, string)| Message {
            context: Some((*key).to_owned()),
            id: (*id).to_owned(),
            string: (*string).to_owned(),
            ..Message::default()
        });
        let catalog = Catalog {
            messages: messages.collect(),
            ..Catalog::default()
        };
        let mut translation = Translation::default();
        let issues = translation.add_catalog("a.po", &catalog);
        (translation, issues)
    }

    #[test]
    fn keys_are_written_as_they_are_read() {
        for key in ["S1", "T12.3", "N1.0", "C4.1", "M7"] {
            assert_eq!(key.parse::<Key>().unwrap().to_string(), key);
        }
        for key in ["", "T1", "S1.2", "X1", "T1.a", "T1.2.3"] {
            assert!(key.parse::<Key>().is_err(), "{key}");
        }
    }

    #[test]
    fn the_patch_replaces_whole_scenes() {
        let game = listed(&game());
        let game: Vec<(&str, Vec<(&str, &str)>)> = (game.iter())
            .map(|(name, entries)| {
                let entries = entries
                    .iter()
                    .map(|(key, text)| (key.as_str(), text.as_str()));
                (name.as_str(), entries.collect())
            })
            .collect();
        assert_eq!(
            game,
            [
                ("_names", vec![("M1", "匠"), ("M2", "朱里")]),
                (
                    "a",
                    vec![
                        ("S1", "９月"),
                        ("T1.0", "一"),
                        ("N1.1", "？？？"),
                        ("T1.1", "二"),
                        ("C1.0", "はい"),
                        ("T3.0", "三\n四"),
                    ]
                ),
                ("b", vec![("T2.0", "new")]),
            ]
        );
    }

    #[test]
    fn a_damaged_row_of_the_patch_hides_its_scene() {
        let mut dbs = game();
        let patch = dbs.patch.as_mut().unwrap();
        line(patch, 1, 0, 1, "", "lost");
        choice(patch, 1, 0, Some("lost"));
        for name in ["text", "next"] {
            let table = patch.table_mut(name).unwrap();
            let (row, index) = (table.rows.len() - 1, table.column("idx").unwrap());
            table.set(row, index, text("?"));
        }
        // As the game does, which looks for the scene and not for its lines.
        let game = GameText::new(&dbs).unwrap();
        let mut keys = game.entries().flat_map(|entry| &entry.keys);
        assert!(!keys.any(|key| key.id == 1 && key.kind.is_in_scene()));
    }

    #[test]
    fn a_translation_moves_scenes_to_the_patch() {
        let dbs = game();
        let (translation, issues) = translation(&[
            ("T1.0", "一", "007"),
            ("N1.1", "？？？", "¿?"),
            ("C1.0", "はい", "Sí"),
            ("S1", "９月", "Septiembre"),
            ("M1", "匠", "Takumi"),
            ("T2.0", "new", "nuevo"),
        ]);
        assert_eq!(issues, []);
        let envinit = "\"匠\"  => %[],\n// \"Takumi\" => %[]";
        let applied = translation.apply(&dbs, Some(envinit)).unwrap();
        let lost = Issue::LostCharacter {
            key: "M1".parse().unwrap(),
            name: "Takumi".to_owned(),
        };
        assert_eq!(applied.issues, [lost]);
        assert_eq!(applied.progress.translated, 6);

        let written = Databases::parse(
            &applied.scene.to_bytes().unwrap(),
            &dbs.data.to_bytes().unwrap(),
            Some(&applied.patch.to_bytes().unwrap()),
        )
        .unwrap();
        let script = &GameText::new(&written).unwrap().scripts[1];
        let texts: Vec<&str> = script.entries.iter().map(|e| e.text.as_str()).collect();
        assert_eq!(texts, ["Septiembre", "007", "¿?", "二", "Sí", "三\n四"]);
        assert_eq!(script.entries[1].speaker.as_deref(), Some("Takumi"));
        // The lines of scene 3 moved for a name, and its choices did not.
        let patch = written.patch.unwrap();
        assert_eq!(patch.table("text").unwrap().rows.len(), 4);
        assert_eq!(patch.table("next").unwrap().rows.len(), 2);
        assert_eq!(
            patch.table("next").unwrap().rows[1].values[2],
            Value::Integer(9)
        );

        // A game without a patch.
        let dbs = Databases { patch: None, ..dbs };
        let applied = translation.apply(&dbs, None).unwrap();
        assert!(matches!(applied.issues[..], [Issue::Stale { .. }]));
        assert_eq!(applied.patch.table("text").unwrap().rows.len(), 3);
    }

    #[test]
    fn problems_are_reported() {
        let (translation, issues) = translation(&[
            ("T1.0", "一", "100% [a"),
            ("T1.0", "一", "again"),
            ("T1.1", "二", "a\tb"),
            ("T3.0", "三", "stale"),
            ("N3.0", "？？？", "not the first"),
            ("C1.0", "はい", " "),
            ("M1", "匠", "朱里"),
            ("X1", "x", "y"),
        ]);
        assert!(matches!(
            issues[..],
            [Issue::Repeated { .. }, Issue::BadContext { .. }]
        ));
        let applied = translation.apply(&game(), None).unwrap();
        let shown: Vec<String> = applied.issues.iter().map(Issue::to_string).collect();
        assert_eq!(shown.len(), 6, "{shown:#?}");
        assert_eq!(applied.progress.changed, 2);
        assert_eq!(broken_codes("%36あ", "%36a%0 100%"), None);
        assert_eq!(broken_codes("あ", "%36a%0[b]c"), None);
        assert!(broken_codes("あ", "[b] [c").is_some());
        assert!(broken_codes("あ", "a\\b").is_some());
    }

    #[test]
    fn python_text_files_fill_a_catalog() {
        let game = GameText::new(&game()).unwrap();
        let script = &game.scripts[1];
        let reference = HashMap::from([("T3.0".parse().unwrap(), "x\ny")]);
        let mut catalog = export(script, "es", &reference);
        let comments = &catalog.messages[5].extracted_comments;
        assert_eq!(
            comments[..],
            ["spoken by ？？？", "voice: v01", "reference: x y"]
        );
        let (mut texts, warnings) = read_txt(
            "\u{feff}# a.ks\n\n## scene 1\nS1|９月\nT1.0|uno\nT3.0|tres\\ncuatro\nN1.1|A\n\
             N3.0|B\nC1.0|\nT9.9|z\nbad\n",
        );
        assert_eq!(warnings, ["line 11: not KEY|TEXT"]);
        assert_eq!(fill_from_txt(&mut catalog, script, &mut texts).len(), 2);
        let strings: Vec<&str> = catalog.messages.iter().map(|m| m.string.as_str()).collect();
        assert_eq!(strings, ["", "uno", "A", "", "", "tres\ncuatro"]);
        assert_eq!(texts.len(), 1);
    }
}
