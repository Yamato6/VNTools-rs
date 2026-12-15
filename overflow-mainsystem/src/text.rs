//! The text a script shows to the player, and its translation.
//!
//! Text is passed to `scrth.dll` commands as string constants:
//!
//! * `chr_set` sets the speaker: `chr_set face [name [mode]]`. The name
//!   (`【久志】`) is shown above the next message; without one the message
//!   is narration.
//! * `Setmes text [voice [voice]]` shows a message; `message N` (opcode 21)
//!   before it numbers the message for the read flags and the history.
//! * `Setsel text id [text id ...]` shows a choice. Each option has a
//!   number unique in the game, marked in the flags once picked; the index
//!   of the pick lands in `system[32]`.
//!
//! The compiler gives every pushed string its own table entry, so a
//! translation is keyed by script and string table index. Each entry keeps
//! the original text it was made from, so a translation made for another
//! version of the script is detected instead of being applied.
//!
//! `*1` and `*2` in a message are replaced by the hero's family and given
//! names (吉住 and 久志 by default, which the player can change); a
//! translation should keep them.
//! The engine turns text into the system's ANSI code page (Shift-JIS on a
//! Japanese system) before drawing it and wraps lines itself.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;

use vntools_po::{Catalog, Message};

use crate::script::{Insn, Script};

/// How a string is shown to the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Role {
    /// A message (`Setmes`).
    Dialogue,
    /// An option of a choice (`Setsel`).
    Choice,
    /// The speaker's name (`chr_set`).
    Speaker,
}

impl Role {
    pub fn name(self) -> &'static str {
        match self {
            Self::Dialogue => "dialogue",
            Self::Choice => "choice",
            Self::Speaker => "speaker",
        }
    }
}

impl fmt::Display for Role {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// The text role of argument `arg` (0-based after the command name) of
/// command `command`.
pub fn argument_role(command: &str, arg: usize) -> Option<Role> {
    match (command, arg) {
        ("Setmes", 0) => Some(Role::Dialogue),
        ("chr_set", 1) => Some(Role::Speaker),
        ("Setsel", n) if n % 2 == 0 => Some(Role::Choice),
        _ => None,
    }
}

/// A string a script shows to the player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEntry {
    /// Index in the script's string table.
    pub index: u32,
    pub role: Role,
    /// The instruction that pushes the string.
    pub insn: usize,
    /// For dialogue, the string table index of the speaker's name.
    pub speaker: Option<u32>,
    /// For dialogue, the number given by the last `message` before it.
    pub message: Option<u32>,
}

/// The strings `script` shows to the player, in code order.
pub fn analyze(script: &Script) -> Vec<TextEntry> {
    let args = script.call_args();
    let mut entries = Vec::new();
    let mut seen = BTreeSet::new();
    let (mut speaker, mut message) = (None, None);
    for (i, insn) in script.insns().enumerate() {
        if let Insn::Message(n) = insn {
            message = Some(n);
            continue;
        }
        let Some(args) = &args[i] else { continue };
        let Some(command) = args.first().and_then(|&h| script.command_from_head(h)) else {
            continue;
        };
        if command == "chr_set" {
            speaker = None;
        }
        for (arg, &at) in args[1..].iter().enumerate() {
            let Some(role) = argument_role(command, arg) else {
                continue;
            };
            let Some(index) = script.pushed_string(at) else {
                continue;
            };
            if role == Role::Speaker {
                speaker = Some(index);
            }
            if !seen.insert(index) {
                continue;
            }
            let dialogue = role == Role::Dialogue;
            entries.push(TextEntry {
                index,
                role,
                insn: at,
                speaker: speaker.filter(|_| dialogue),
                message: message.filter(|_| dialogue),
            });
        }
    }
    entries
}

/// The key of a script in translations: its file stem, lowercase
/// (`txt\711fu.scr` and `711FU` are the same script).
pub fn script_key(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let stem = match base.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => base,
    };
    stem.to_lowercase()
}

/// The name placeholders (`*1`, `*2`) of a text, sorted.
pub fn placeholders(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut found: Vec<String> = chars
        .windows(2)
        .filter(|w| w[0] == '*' && w[1].is_ascii_digit())
        .map(|w| w.iter().collect())
        .collect();
    found.sort();
    found
}

/// Builds the PO catalog for one script, with empty translations.
/// `language` goes to the `Language` header (may be empty).
pub fn export(name: &str, script: &Script, language: &str) -> Catalog {
    let key = script_key(name);
    let mut catalog = Catalog {
        header_comments: vec![format!("Text of {name}, extracted by vntools.")],
        ..Catalog::default()
    };
    for (field, value) in [
        ("Project-Id-Version", key.as_str()),
        ("MIME-Version", "1.0"),
        ("Content-Type", "text/plain; charset=UTF-8"),
        ("Content-Transfer-Encoding", "8bit"),
        ("Language", language),
        ("X-Generator", "vntools"),
    ] {
        catalog.set_header_field(field, value);
    }
    for entry in analyze(script) {
        let Some(original) = script.strings.get(entry.index as usize) else {
            continue;
        };
        let mut comments = vec![entry.role.name().to_owned()];
        if let Some(speaker) = entry.speaker.and_then(|n| script.strings.get(n as usize)) {
            comments.push(format!("speaker: {speaker}"));
        }
        if let Some(n) = entry.message {
            comments.push(format!("message {n}"));
        }
        catalog.messages.push(Message {
            context: Some(format!("{key}:{}", entry.index)),
            id: original.clone(),
            extracted_comments: comments,
            references: vec![format!("{name}:{}", entry.insn)],
            ..Message::default()
        });
    }
    catalog
}

/// A problem found in a translation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Issue {
    /// A PO file that could not be read or parsed.
    File { file: String, error: String },
    /// A message whose context is not `<script>:<index>`.
    BadContext { file: String, context: String },
    /// A translation for a script the game does not have.
    UnknownScript { script: String },
    /// A translation for a string the script does not show to the player.
    UnknownEntry { script: String, index: u32 },
    /// The original text changed: the translation was made for another
    /// version of the script. It is not counted as translated.
    Stale {
        script: String,
        index: u32,
        expected: String,
        found: String,
    },
    /// The translation does not keep the original's name placeholders. It
    /// is counted anyway.
    Placeholders {
        script: String,
        index: u32,
        original: Vec<String>,
        translated: Vec<String>,
    },
    /// The translation has a line break, which the engine does not handle
    /// (it wraps lines itself). It is counted anyway.
    LineBreak { script: String, index: u32 },
}

impl fmt::Display for Issue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File { file, error } => write!(f, "{file}: {error}"),
            Self::BadContext { file, context } => {
                write!(f, "{file}: context {context:?} is not <script>:<index>")
            }
            Self::UnknownScript { script } => write!(f, "{script}: no such script"),
            Self::UnknownEntry { script, index } => {
                write!(f, "{script}:{index}: not a text of the script")
            }
            Self::Stale {
                script,
                index,
                expected,
                found,
            } => write!(
                f,
                "{script}:{index}: original changed (translated {expected:?}, game has {found:?}); not counted"
            ),
            Self::Placeholders {
                script,
                index,
                original,
                translated,
            } => write!(
                f,
                "{script}:{index}: placeholders {translated:?} differ from the original's {original:?}"
            ),
            Self::LineBreak { script, index } => write!(
                f,
                "{script}:{index}: line break in the translation (the engine wraps lines itself)"
            ),
        }
    }
}

/// A translated string.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Translated {
    /// The original the translation was made from.
    source: String,
    text: String,
}

/// Translations of a game, keyed by script (see [`script_key`]) and string
/// table index.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Translation {
    scripts: BTreeMap<String, BTreeMap<u32, Translated>>,
}

/// How much of a script is translated.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Progress {
    /// Translatable strings.
    pub total: usize,
    /// Strings with a translation that matches the original.
    pub translated: usize,
}

impl Translation {
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether no translation was loaded.
    pub fn is_empty(&self) -> bool {
        self.scripts.is_empty()
    }

    /// The scripts that have translations (keys, see [`script_key`]).
    pub fn scripts(&self) -> impl Iterator<Item = &str> {
        self.scripts.keys().map(String::as_str)
    }

    /// Adds one translated string. `script` is the script's name in any
    /// case (`711FU.scr` and `711fu` are the same script).
    pub fn insert(&mut self, script: &str, index: u32, source: String, text: String) {
        self.scripts
            .entry(script_key(script))
            .or_default()
            .insert(index, Translated { source, text });
    }

    /// Adds the translated messages of a catalog. Untranslated and fuzzy
    /// messages are skipped. `file` names the catalog in issues.
    pub fn add_catalog(&mut self, file: &str, catalog: &Catalog) -> Vec<Issue> {
        let mut issues = Vec::new();
        for m in &catalog.messages {
            let context = m.context.as_deref().unwrap_or("");
            let parsed = context
                .rsplit_once(':')
                .and_then(|(s, i)| Some((s, i.parse::<u32>().ok()?)))
                .filter(|(s, _)| !s.is_empty());
            let Some((script, index)) = parsed else {
                issues.push(Issue::BadContext {
                    file: file.into(),
                    context: context.into(),
                });
                continue;
            };
            if !m.is_translated() {
                continue;
            }
            self.insert(script, index, m.id.clone(), m.string.replace("\r\n", "\n"));
        }
        issues
    }

    /// Loads every `.po` file in a folder (not its subfolders), in name
    /// order. Files that cannot be read are reported as issues.
    pub fn load_dir(dir: &Path) -> std::io::Result<(Self, Vec<Issue>)> {
        let mut files: Vec<_> = std::fs::read_dir(dir)?
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("po")))
            .collect();
        files.sort();
        let mut translation = Self::new();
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

    /// Goes through the translations of `name` against `script`: counts
    /// them and finds their problems, and with `apply` replaces the texts
    /// of the ones whose original still matches.
    fn visit(&self, name: &str, script: &mut Script, apply: bool) -> (Progress, Vec<Issue>) {
        let key = script_key(name);
        let entries = analyze(script);
        let mut progress = Progress {
            total: entries.len(),
            translated: 0,
        };
        let mut issues = Vec::new();
        let Some(texts) = self.scripts.get(&key) else {
            return (progress, issues);
        };
        let shown: BTreeSet<u32> = entries.iter().map(|e| e.index).collect();
        for (&index, t) in texts {
            let Some(found) = script
                .strings
                .get(index as usize)
                .filter(|_| shown.contains(&index))
                .cloned()
            else {
                issues.push(Issue::UnknownEntry {
                    script: key.clone(),
                    index,
                });
                continue;
            };
            if found != t.source {
                issues.push(Issue::Stale {
                    script: key.clone(),
                    index,
                    expected: t.source.clone(),
                    found,
                });
                continue;
            }
            let (original, translated) = (placeholders(&found), placeholders(&t.text));
            if original != translated {
                issues.push(Issue::Placeholders {
                    script: key.clone(),
                    index,
                    original,
                    translated,
                });
            }
            if t.text.contains('\n') {
                issues.push(Issue::LineBreak {
                    script: key.clone(),
                    index,
                });
            }
            if apply {
                script.strings[index as usize] = t.text.clone();
            }
            progress.translated += 1;
        }
        (progress, issues)
    }

    /// Checks the translations of `name` against `script`.
    pub fn check(&self, name: &str, script: &Script) -> (Progress, Vec<Issue>) {
        let mut copy = script.clone();
        self.visit(name, &mut copy, false)
    }

    /// Replaces the texts of `script` (named `name`) with their
    /// translations. Translations whose original no longer matches are
    /// skipped; the others are applied, and problems are returned.
    pub fn apply(&self, name: &str, script: &mut Script) -> (Progress, Vec<Issue>) {
        self.visit(name, script, true)
    }

    /// Issues for translated scripts that are not among `names`.
    pub fn unknown_scripts<'a>(&self, names: impl IntoIterator<Item = &'a str>) -> Vec<Issue> {
        let known: BTreeSet<String> = names.into_iter().map(script_key).collect();
        self.scripts
            .keys()
            .filter(|k| !known.contains(*k))
            .map(|k| Issue::UnknownScript { script: k.clone() })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push_str(id: u32) -> [u32; 3] {
        [2, 2, id]
    }

    fn push_int(n: u32) -> [u32; 3] {
        [2, 1, n]
    }

    fn call(n: u32) -> [u32; 3] {
        [16, n, 0]
    }

    const POP: [u32; 3] = [3, 0, 0];

    /// `chr_set 0 "【A】"`, `message 7`, `Setmes "*1、おはよう" "v1"`,
    /// `Setsel "はい" 10 "いいえ" 11`, then narration `chr_set 1`,
    /// `Setmes "…"`.
    fn script() -> Script {
        let strings = [
            "chr_set",      // 0
            "【A】",        // 1
            "Setmes",       // 2
            "*1、おはよう", // 3
            "v1",           // 4
            "Setsel",       // 5
            "はい",         // 6
            "いいえ",       // 7
            "chr_set",      // 8
            "Setmes",       // 9
            "…",            // 10
        ];
        Script {
            sources: vec!["txt\\a.tx2".into()],
            variables: Vec::new(),
            strings: strings.iter().map(|s| (*s).to_owned()).collect(),
            code: vec![
                push_str(0),
                push_int(0),
                push_str(1),
                call(3),
                POP,
                [21, 7, 0],
                push_str(2),
                push_str(3),
                push_str(4),
                call(3),
                POP,
                push_str(5),
                push_str(6),
                push_int(10),
                push_str(7),
                push_int(11),
                call(5),
                POP,
                push_str(8),
                push_int(1),
                call(2),
                POP,
                push_str(9),
                push_str(10),
                call(2),
                POP,
                [12, 0, 0],
            ],
        }
    }

    #[test]
    fn finds_text() {
        let s = script();
        let found: Vec<(u32, Role, Option<u32>, Option<u32>)> = analyze(&s)
            .iter()
            .map(|e| (e.index, e.role, e.speaker, e.message))
            .collect();
        assert_eq!(
            found,
            [
                (1, Role::Speaker, None, None),
                (3, Role::Dialogue, Some(1), Some(7)),
                (6, Role::Choice, None, None),
                (7, Role::Choice, None, None),
                (10, Role::Dialogue, None, Some(7)),
            ]
        );
        let catalog = export("txt\\A.scr", &s, "en");
        assert_eq!(catalog.messages.len(), 5);
        assert_eq!(catalog.messages[1].context.as_deref(), Some("a:3"));
        assert_eq!(
            catalog.messages[1].extracted_comments,
            ["dialogue", "speaker: 【A】", "message 7"]
        );
    }

    #[test]
    fn applies_and_reports() {
        let mut s = script();
        let mut t = Translation::new();
        t.insert("A.SCR", 3, "*1、おはよう".into(), "Morning, *1.".into());
        t.insert("a", 6, "はい".into(), "Yes\nindeed".into());
        t.insert("a", 7, "old".into(), "No".into());
        t.insert("a", 4, "v1".into(), "x".into());
        t.insert("a", 10, "…".into(), "*2...".into());
        t.insert("b", 1, "x".into(), "y".into());

        let (progress, issues) = t.apply("a.scr", &mut s);
        assert_eq!(
            progress,
            Progress {
                total: 5,
                translated: 3
            }
        );
        assert_eq!(s.strings[3], "Morning, *1.");
        assert_eq!(s.strings[7], "いいえ");
        assert_eq!(s.strings[4], "v1");
        assert!(issues.contains(&Issue::UnknownEntry {
            script: "a".into(),
            index: 4
        }));
        assert!(issues.contains(&Issue::LineBreak {
            script: "a".into(),
            index: 6
        }));
        assert!(
            issues
                .iter()
                .any(|i| matches!(i, Issue::Stale { index: 7, .. }))
        );
        assert!(
            issues
                .iter()
                .any(|i| matches!(i, Issue::Placeholders { index: 10, .. }))
        );
        assert_eq!(
            t.unknown_scripts(["a.scr"]),
            [Issue::UnknownScript { script: "b".into() }]
        );
    }

    #[test]
    fn catalog_round_trip() {
        let s = script();
        let mut catalog = export("a.scr", &s, "en");
        catalog.messages[1].string = "Morning, *1.".into();
        let text = catalog.write();
        let mut t = Translation::new();
        let issues = t.add_catalog("a.po", &Catalog::parse(&text).unwrap());
        assert!(issues.is_empty());
        let (progress, issues) = t.check("a.scr", &s);
        assert_eq!(progress.translated, 1);
        assert!(issues.is_empty());
    }
}
