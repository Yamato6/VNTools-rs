//! The text of マジカル★ユニティー and its translation.
//!
//! The game has no scripts: its text is the quiz (`QUIZ/DATA.INI`,
//! [`Quiz`]) and the lines of the stage scenes, which live in the game
//! module (`module\M-UNITY.sdll`, [`GameModule`]). Each gives one PO file:
//!
//! * `data.po`: every question and answer. A question is one message, its
//!   display lines (`QUESTION0..2`) joined with `\n` and the empty ones at
//!   the end left out; the game shows each line as it is, so a translation
//!   gives its own line breaks, three lines at most. The context is the
//!   profile's section and key: `data:QUIZ0001/QUESTION`,
//!   `data:QUIZ0001/ANSER0` (`ANSER0` is the right answer).
//! * `m-unity.po`: the scene lines and the speakers' names. The context is
//!   the address of the string in the module, in hex: `m-unity:1001d2a4`. A
//!   speaker's name is one message for all its lines (as D32), at the
//!   address of its first line.
//!
//! The `msgid` is the original text, so a translation made for other text
//! is detected instead of being applied.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;

use vntools_po::{Catalog, Message};

use crate::quiz::{ANSWERS, QUESTION_LINES, Quiz, section_name};
use crate::stages::GameModule;
use crate::text::Progress;

/// The key of the quiz in translations (`DATA.INI`).
pub const QUIZ_KEY: &str = "data";
/// The key of the game module in translations (`M-UNITY.sdll`).
pub const MODULE_KEY: &str = "m-unity";

/// What a text is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// A quiz question, in display lines.
    Question,
    /// Answer `n` of a question; 0 is the right one.
    Answer(usize),
    /// A spoken line of a scene.
    Dialogue,
    /// A speaker's name.
    Speaker,
}

/// A text the player sees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text {
    /// The PO context: `data:QUIZ0001/ANSER0`, `m-unity:1001d2a4`.
    pub context: String,
    pub kind: Kind,
    /// The original, as written in the PO files.
    pub text: String,
    /// Notes for the translator.
    pub comments: Vec<String>,
    /// Where it is: `DATA.INI:QUIZ0001`, `M-UNITY.sdll:stage 1`.
    pub reference: String,
}

/// The question of `lines` as one text: the lines joined with `\n`, the
/// empty ones at the end left out.
pub fn question_text(lines: &[String]) -> String {
    let used = lines
        .iter()
        .rposition(|l| !l.is_empty())
        .map_or(0, |i| i + 1);
    lines[..used].join("\n")
}

/// The display lines of a question text, the reverse of
/// [`question_text`]; `None` when it has more than [`QUESTION_LINES`].
pub fn question_lines(text: &str) -> Option<[String; QUESTION_LINES]> {
    let mut lines: [String; QUESTION_LINES] = Default::default();
    let mut parts = text.split('\n');
    for line in &mut lines {
        *line = parts.next().unwrap_or("").to_owned();
    }
    parts.next().is_none().then_some(lines)
}

fn quiz_context(n: usize, key: &str) -> String {
    format!("{QUIZ_KEY}:{}/{key}", section_name(n))
}

fn module_context(address: u32) -> String {
    format!("{MODULE_KEY}:{address:08x}")
}

/// The texts of the quiz, question by question.
pub fn quiz_texts(quiz: &Quiz) -> Vec<Text> {
    let mut texts = Vec::new();
    for (n, q) in quiz.questions.iter().enumerate() {
        let reference = format!("DATA.INI:{}", section_name(n));
        texts.push(Text {
            context: quiz_context(n, "QUESTION"),
            kind: Kind::Question,
            text: question_text(&q.lines),
            comments: vec![format!(
                "question, in up to {QUESTION_LINES} lines; each line is shown as it is"
            )],
            reference: reference.clone(),
        });
        for (k, answer) in q.answers.iter().enumerate() {
            let note = if k == 0 { " (the right one)" } else { "" };
            texts.push(Text {
                context: quiz_context(n, &format!("ANSER{k}")),
                kind: Kind::Answer(k),
                text: answer.clone(),
                comments: vec![format!("answer {k}{note}")],
                reference: reference.clone(),
            });
        }
    }
    texts
}

/// The texts of the stage scenes, in play order: each line the first time
/// its string comes, and each speaker's name at its first line.
pub fn module_texts(module: &GameModule) -> Vec<Text> {
    let mut lines_of: BTreeMap<&str, usize> = BTreeMap::new();
    for line in module.scenes().flat_map(|s| &s.lines) {
        *lines_of.entry(line.speaker.as_str()).or_default() += 1;
    }
    let mut texts = Vec::new();
    let (mut seen, mut speakers) = (BTreeSet::new(), BTreeSet::new());
    for (i, stage) in module.stages.iter().enumerate() {
        let reference = format!("M-UNITY.sdll:stage {}", i + 1);
        for line in stage.scenes().flat_map(|s| &s.lines) {
            if speakers.insert(line.speaker.as_str()) {
                let count = lines_of[line.speaker.as_str()];
                texts.push(Text {
                    context: module_context(line.speaker_address),
                    kind: Kind::Speaker,
                    text: line.speaker.clone(),
                    comments: vec![format!("speaker's name, in {count} lines")],
                    reference: reference.clone(),
                });
            }
            if seen.insert(line.text_address) {
                let mut comments =
                    vec!["dialogue".to_owned(), format!("speaker: {}", line.speaker)];
                comments.extend(line.voice.as_ref().map(|v| format!("voice {v}")));
                texts.push(Text {
                    context: module_context(line.text_address),
                    kind: Kind::Dialogue,
                    text: line.text.clone(),
                    comments,
                    reference: reference.clone(),
                });
            }
        }
    }
    texts
}

/// A PO catalog of `texts`, with empty translations.
fn catalog(name: &str, key: &str, language: &str, texts: Vec<Text>) -> Catalog {
    let mut catalog = Catalog {
        header_comments: vec![format!("Text of {name}, extracted by vntools.")],
        ..Catalog::default()
    };
    for (field, value) in [
        ("Project-Id-Version", key),
        ("MIME-Version", "1.0"),
        ("Content-Type", "text/plain; charset=UTF-8"),
        ("Content-Transfer-Encoding", "8bit"),
        ("Language", language),
        ("X-Generator", "vntools"),
    ] {
        catalog.set_header_field(field, value);
    }
    catalog.messages = texts
        .into_iter()
        .map(|t| Message {
            context: Some(t.context),
            id: t.text,
            extracted_comments: t.comments,
            references: vec![t.reference],
            ..Message::default()
        })
        .collect();
    catalog
}

/// The PO catalog of the quiz (`data.po`). `language` goes to the
/// `Language` header (may be empty).
pub fn export_quiz(quiz: &Quiz, language: &str) -> Catalog {
    catalog("DATA.INI", QUIZ_KEY, language, quiz_texts(quiz))
}

/// The PO catalog of the scenes (`m-unity.po`).
pub fn export_module(module: &GameModule, language: &str) -> Catalog {
    catalog("M-UNITY.sdll", MODULE_KEY, language, module_texts(module))
}

/// A problem found in a translation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Issue {
    /// A PO file that could not be read or parsed.
    File { file: String, error: String },
    /// A message without a context.
    NoContext { file: String },
    /// A translation for a text the game does not have.
    UnknownEntry { context: String },
    /// The original text changed; not counted as translated.
    Stale {
        context: String,
        expected: String,
        found: String,
    },
    /// A question translated in more than three lines; not applied.
    TooManyLines { context: String, lines: usize },
    /// A line break where the game shows one line. It is counted anyway.
    LineBreak { context: String },
}

impl fmt::Display for Issue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File { file, error } => write!(f, "{file}: {error}"),
            Self::NoContext { file } => write!(f, "{file}: a message has no context"),
            Self::UnknownEntry { context } => write!(f, "{context}: not a text of the game"),
            Self::Stale {
                context,
                expected,
                found,
            } => write!(
                f,
                "{context}: original changed (translated {expected:?}, game has {found:?}); not counted"
            ),
            Self::TooManyLines { context, lines } => write!(
                f,
                "{context}: {lines} lines, a question has {QUESTION_LINES} at most; not counted"
            ),
            Self::LineBreak { context } => write!(
                f,
                "{context}: line break in the translation (the game shows one line)"
            ),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Translated {
    source: String,
    text: String,
}

/// Translations of マジカル★ユニティー, keyed by PO context.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Translation {
    texts: BTreeMap<String, Translated>,
}

impl Translation {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.texts.is_empty()
    }

    /// Adds one translated text.
    pub fn insert(&mut self, context: &str, source: String, text: String) {
        self.texts
            .insert(context.to_owned(), Translated { source, text });
    }

    /// Adds the translated messages of a catalog; untranslated and fuzzy
    /// ones are skipped. `file` names the catalog in issues.
    pub fn add_catalog(&mut self, file: &str, catalog: &Catalog) -> Vec<Issue> {
        let mut issues = Vec::new();
        for m in &catalog.messages {
            let Some(context) = m.context.as_deref().filter(|c| !c.is_empty()) else {
                issues.push(Issue::NoContext { file: file.into() });
                continue;
            };
            if m.is_translated() {
                self.insert(context, m.id.clone(), m.string.replace("\r\n", "\n"));
            }
        }
        issues
    }

    /// Loads every `.po` file in a folder (not its subfolders), in name
    /// order.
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

    /// Goes through the translations of the file `key` against `texts`:
    /// counts them, finds their problems, and calls `apply` with the ones
    /// that can be applied.
    fn visit(
        &self,
        key: &str,
        texts: &[Text],
        mut apply: impl FnMut(&Text, &str),
    ) -> (Progress, Vec<Issue>) {
        let by_context: BTreeMap<&str, &Text> =
            texts.iter().map(|t| (t.context.as_str(), t)).collect();
        let mut progress = Progress {
            total: texts.len(),
            translated: 0,
        };
        let mut issues = Vec::new();
        let prefix = format!("{key}:");
        for (context, t) in self.texts.iter().filter(|(c, _)| c.starts_with(&prefix)) {
            let Some(&text) = by_context.get(context.as_str()) else {
                issues.push(Issue::UnknownEntry {
                    context: context.clone(),
                });
                continue;
            };
            if text.text != t.source {
                issues.push(Issue::Stale {
                    context: context.clone(),
                    expected: t.source.clone(),
                    found: text.text.clone(),
                });
                continue;
            }
            let lines = t.text.split('\n').count();
            if text.kind == Kind::Question {
                if lines > QUESTION_LINES {
                    issues.push(Issue::TooManyLines {
                        context: context.clone(),
                        lines,
                    });
                    continue;
                }
            } else if lines > 1 {
                issues.push(Issue::LineBreak {
                    context: context.clone(),
                });
            }
            apply(text, &t.text);
            progress.translated += 1;
        }
        (progress, issues)
    }

    /// Checks the translations of the quiz.
    pub fn check_quiz(&self, quiz: &Quiz) -> (Progress, Vec<Issue>) {
        self.visit(QUIZ_KEY, &quiz_texts(quiz), |_, _| {})
    }

    /// Replaces the quiz's texts with their translations; those that cannot
    /// be applied are skipped and reported.
    pub fn apply_quiz(&self, quiz: &mut Quiz) -> (Progress, Vec<Issue>) {
        let texts = quiz_texts(quiz);
        let mut changes = Vec::new();
        let result = self.visit(QUIZ_KEY, &texts, |text, translated| {
            changes.push((text.context.clone(), text.kind, translated.to_owned()));
        });
        for (context, kind, translated) in changes {
            let Some(n) = question_number(&context) else {
                continue;
            };
            let question = &mut quiz.questions[n];
            match kind {
                Kind::Question => {
                    if let Some(lines) = question_lines(&translated) {
                        question.lines = lines;
                    }
                }
                Kind::Answer(k) if k < ANSWERS => question.answers[k] = translated,
                _ => {}
            }
        }
        result
    }

    /// Checks the translations of the scenes.
    pub fn check_module(&self, module: &GameModule) -> (Progress, Vec<Issue>) {
        self.visit(MODULE_KEY, &module_texts(module), |_, _| {})
    }

    /// Replaces the scenes' lines and names with their translations; a
    /// name's translation goes to all its lines.
    pub fn apply_module(&self, module: &mut GameModule) -> (Progress, Vec<Issue>) {
        let texts = module_texts(module);
        let (mut names, mut lines) = (BTreeMap::new(), BTreeMap::new());
        let result = self.visit(MODULE_KEY, &texts, |text, translated| {
            let changes = if text.kind == Kind::Speaker {
                &mut names
            } else {
                &mut lines
            };
            changes.insert(
                text.context.clone(),
                (text.text.clone(), translated.to_owned()),
            );
        });
        let names: BTreeMap<String, String> = names.into_values().collect();
        for stage in &mut module.stages {
            let scenes = stage.commands.iter_mut().filter_map(|c| match c {
                crate::stages::Command::Scene { scene, .. } => Some(scene),
                _ => None,
            });
            for scene in scenes.chain(stage.time_over_scene.as_mut()) {
                for line in &mut scene.lines {
                    if let Some(name) = names.get(&line.speaker) {
                        line.speaker = name.clone();
                    }
                    if let Some((_, text)) = lines.get(&module_context(line.text_address)) {
                        line.text = text.clone();
                    }
                }
            }
        }
        result
    }

    /// Issues for translations of files that are neither the quiz nor the
    /// module.
    pub fn unknown_files(&self) -> Vec<Issue> {
        let known = [QUIZ_KEY, MODULE_KEY].map(|k| format!("{k}:"));
        self.texts
            .keys()
            .filter(|c| !known.iter().any(|k| c.starts_with(k.as_str())))
            .map(|c| Issue::UnknownEntry { context: c.clone() })
            .collect()
    }
}

/// The question number of a quiz context (`data:QUIZ0001/ANSER0` → 1).
fn question_number(context: &str) -> Option<usize> {
    let rest = context.strip_prefix(QUIZ_KEY)?.strip_prefix(":QUIZ")?;
    rest.split_once('/')?.0.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quiz::Question;
    use crate::stages::{Command, Line, Scene, Stage};

    fn quiz() -> Quiz {
        let mut quiz = Quiz::default();
        quiz.questions = vec![
            Question {
                lines: ["赤い彗".into(), "星は？".into(), String::new()],
                answers: ["a".into(), "b".into(), "c".into(), "d".into()],
            },
            Question {
                lines: ["一行".into(), String::new(), String::new()],
                answers: ["1".into(), "2".into(), "3".into(), "4".into()],
            },
        ];
        quiz
    }

    fn line(speaker: &str, speaker_address: u32, text: &str, text_address: u32) -> Line {
        Line {
            speaker: speaker.into(),
            text: text.into(),
            speaker_address,
            text_address,
            voice: Some("v".into()),
            lip_sync: false,
            sound: None,
        }
    }

    fn module() -> GameModule {
        let scene = |lines| Scene {
            sprite: None,
            background: None,
            lines,
        };
        GameModule {
            stages: vec![Stage {
                background: None,
                commands: vec![Command::Scene {
                    timed: true,
                    scene: scene(vec![
                        line("【A】", 0x100, "おはよう", 0x200),
                        line("【B】", 0x110, "やあ", 0x210),
                        line("【A】", 0x100, "じゃあ", 0x220),
                    ]),
                }],
                time_over_command: Some(0),
                time_over_scene: Some(scene(vec![line("【A】", 0x100, "おはよう", 0x200)])),
            }],
        }
    }

    #[test]
    fn question_lines_join_and_split() {
        let lines = ["a".to_owned(), String::new(), "c".to_owned()];
        assert_eq!(question_text(&lines), "a\n\nc");
        assert_eq!(question_lines("a\n\nc"), Some(lines));
        assert_eq!(
            question_text(&["x".into(), String::new(), String::new()]),
            "x"
        );
        assert_eq!(
            question_text(&[String::new(), String::new(), String::new()]),
            ""
        );
        assert_eq!(question_lines("1\n2\n3\n4"), None);
    }

    #[test]
    fn quiz_catalog() {
        let catalog = export_quiz(&quiz(), "en");
        assert_eq!(catalog.messages.len(), 10);
        let m = &catalog.messages[0];
        assert_eq!(m.context.as_deref(), Some("data:QUIZ0000/QUESTION"));
        assert_eq!(m.id, "赤い彗\n星は？");
        assert_eq!(m.references, ["DATA.INI:QUIZ0000"]);
        let m = &catalog.messages[6];
        assert_eq!(m.context.as_deref(), Some("data:QUIZ0001/ANSER0"));
        assert_eq!(m.extracted_comments, ["answer 0 (the right one)"]);
        assert_eq!(question_number("data:QUIZ0012/ANSER3"), Some(12));
    }

    #[test]
    fn applies_quiz() {
        let mut quiz = quiz();
        let mut t = Translation::new();
        t.insert(
            "data:QUIZ0000/QUESTION",
            "赤い彗\n星は？".into(),
            "Red\ncomet?".into(),
        );
        t.insert("data:QUIZ0000/ANSER0", "a".into(), "A\nB".into());
        t.insert("data:QUIZ0000/ANSER1", "old".into(), "B".into());
        t.insert("data:QUIZ0001/QUESTION", "一行".into(), "1\n2\n3\n4".into());
        t.insert("data:QUIZ0009/ANSER0", "x".into(), "y".into());
        t.insert("other:1", "x".into(), "y".into());

        let (progress, issues) = t.apply_quiz(&mut quiz);
        assert_eq!(
            progress,
            Progress {
                total: 10,
                translated: 2
            }
        );
        assert_eq!(quiz.questions[0].lines, ["Red", "comet?", ""]);
        assert_eq!(quiz.questions[0].answers[..2], ["A\nB", "b"]);
        assert_eq!(quiz.questions[1].lines[0], "一行");
        assert_eq!(issues.len(), 4);
        assert!(issues.contains(&Issue::LineBreak {
            context: "data:QUIZ0000/ANSER0".into()
        }));
        assert!(issues.contains(&Issue::TooManyLines {
            context: "data:QUIZ0001/QUESTION".into(),
            lines: 4
        }));
        assert!(issues.contains(&Issue::UnknownEntry {
            context: "data:QUIZ0009/ANSER0".into()
        }));
        assert!(issues.iter().any(|i| matches!(i, Issue::Stale { .. })));
        assert_eq!(
            t.unknown_files(),
            [Issue::UnknownEntry {
                context: "other:1".into()
            }]
        );
    }

    #[test]
    fn module_catalog_and_apply() {
        let mut module = module();
        let catalog = export_module(&module, "en");
        let found: Vec<(&str, &str)> = catalog
            .messages
            .iter()
            .map(|m| (m.context.as_deref().unwrap(), m.id.as_str()))
            .collect();
        assert_eq!(
            found,
            [
                ("m-unity:00000100", "【A】"),
                ("m-unity:00000200", "おはよう"),
                ("m-unity:00000110", "【B】"),
                ("m-unity:00000210", "やあ"),
                ("m-unity:00000220", "じゃあ"),
            ]
        );
        assert_eq!(
            catalog.messages[0].extracted_comments,
            ["speaker's name, in 3 lines"]
        );
        assert_eq!(
            catalog.messages[1].extracted_comments,
            ["dialogue", "speaker: 【A】", "voice v"]
        );

        let mut catalog = catalog;
        catalog.messages[0].string = "[A]".into();
        catalog.messages[1].string = "Morning".into();
        let mut t = Translation::new();
        assert!(
            t.add_catalog("m-unity.po", &Catalog::parse(&catalog.write()).unwrap())
                .is_empty()
        );
        let (progress, issues) = t.apply_module(&mut module);
        assert!(issues.is_empty());
        assert_eq!(progress.translated, 2);
        let lines: Vec<(&str, &str)> = module
            .scenes()
            .flat_map(|s| &s.lines)
            .map(|l| (l.speaker.as_str(), l.text.as_str()))
            .collect();
        assert_eq!(
            lines,
            [
                ("[A]", "Morning"),
                ("【B】", "やあ"),
                ("[A]", "じゃあ"),
                ("[A]", "Morning"),
            ]
        );
    }
}
