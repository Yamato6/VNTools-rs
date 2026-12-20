//! The translatable text of the scripts, and translations as PO files.
//!
//! Every string a script uses lives in its pool and is referenced by
//! index, so a translation replaces pool entries and leaves the bytecode
//! alone. The pool also holds file names, voice ids and expressions, so
//! [`analyze`] follows each string to the engine function that consumes
//! it and keeps the ones shown to the player (see [`Role`]).
//!
//! Strings also reach the engine through the shared functions of
//! `pmail.obj` (`usr`): [`Library::from_scripts`] finds which parameters
//! of those functions end up as text.
//!
//! A translation is a set of PO catalogs, one per script. Each message's
//! context is `<script>:<pool index>` (`hiro01:35`) and its `msgid` is the
//! original text, so stale translations can be detected
//! ([`Translation::apply`]).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::path::Path;

use vntools_po::{Catalog, Message};

use crate::pack::Layout;
use crate::script::{Opcode, Operand, Script};

/// How a string is shown to the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Role {
    /// A message (`text` then `sys 01`).
    Dialogue,
    /// An option of a choice (`text` then `sys 07`).
    Choice,
    /// The speaker's name (`sys 05`), like `【$N0】`.
    Speaker,
    /// A history-only entry (`sys 04`).
    History,
    /// The in-game date (`sys 12`).
    Date,
    /// The branch label in the window title and save slots (`sys 19`).
    Chapter,
    /// A text label on the screen (`sys 34`).
    Label,
    /// The taskbar clock of the in-game PC (`sys 50`).
    Clock,
    /// A chat line (`sys a0`, `a2`, `a4`).
    Chat,
    /// A mail line (`sys b0`, `b2`).
    Mail,
    /// A letter paragraph (`sys c2`).
    Letter,
    /// A quiz question or one of its answers (build 201, `sys 51`).
    Quiz,
    /// A word of the typing game, with its reading as ruby `<漢字:かな>`
    /// (build 201, `sys 91`).
    Typing,
}

impl Role {
    pub fn name(self) -> &'static str {
        match self {
            Self::Dialogue => "dialogue",
            Self::Choice => "choice",
            Self::Speaker => "speaker",
            Self::History => "history",
            Self::Date => "date",
            Self::Chapter => "chapter",
            Self::Label => "label",
            Self::Clock => "clock",
            Self::Chat => "chat",
            Self::Mail => "mail",
            Self::Letter => "letter",
            Self::Quiz => "quiz",
            Self::Typing => "typing",
        }
    }
}

impl fmt::Display for Role {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// The text role of argument `arg` (0-based, oldest first) of Pure Mail's
/// engine function `number` (see `FORMATS.md`).
pub fn sys_argument_role(number: u8, arg: usize) -> Option<Role> {
    Some(match (number, arg) {
        (0x04, 1) => Role::History,
        (0x05, 1) => Role::Speaker,
        (0x12, 0) => Role::Date,
        (0x19, 0) => Role::Chapter,
        (0x34, 0) => Role::Label,
        (0x50, 0) => Role::Clock,
        (0xa0 | 0xa2 | 0xa4, 1) => Role::Chat,
        (0xb0 | 0xb2, 1) => Role::Mail,
        (0xc2, 1) => Role::Letter,
        _ => return None,
    })
}

/// [`sys_argument_role`] for the engine build that a pack [`Layout`]
/// belongs to. Build 201 has no clock; it adds the quiz and typing tables.
pub fn sys_argument_role_in(layout: Layout, number: u8, arg: usize) -> Option<Role> {
    match (layout, number, arg) {
        (Layout::Adv2, ..) => sys_argument_role(number, arg),
        (Layout::Adv201, 0x50, _) => None,
        // Question, then answers 1 to 4.
        (Layout::Adv201, 0x51, 1..=5) => Some(Role::Quiz),
        (Layout::Adv201, 0x91, 1) => Some(Role::Typing),
        (Layout::Adv201, ..) => sys_argument_role(number, arg),
    }
}

/// How the engine function `number` uses the text logged before it:
/// shown with a role, dropped (`Some(None)`), or left alone (`None`).
fn logged_text_role(layout: Layout, number: u8) -> Option<Option<Role>> {
    Some(match (layout, number) {
        (_, 0x01) => Some(Role::Dialogue),
        (_, 0x07) => Some(Role::Choice),
        (Layout::Adv201, 0xe8 | 0xea | 0xec..=0xef | 0xb4..=0xb6) => Some(Role::Dialogue),
        (Layout::Adv201, 0x09) => Some(Role::Choice),
        // Alternative spellings of the line just shown, never on screen.
        (Layout::Adv201, 0x0a) => None,
        _ => return None,
    })
}

/// The functions scripts call with `usr`, and which of their parameters
/// are shown as text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Library {
    /// The engine build, which decides the engine functions' roles.
    layout: Layout,
    /// Parameter count of each function.
    params: HashMap<u8, usize>,
    /// Text parameters of each function (0-based, oldest first).
    roles: HashMap<u8, BTreeMap<usize, Role>>,
}

impl Library {
    /// Builds the library from the scripts that export functions (in Pure
    /// Mail, only `pmail.obj`).
    pub fn from_scripts<'a>(scripts: impl IntoIterator<Item = &'a Script>) -> Self {
        Self::from_scripts_in(scripts, Layout::Adv2)
    }

    /// [`Library::from_scripts`] for the engine build that a pack
    /// [`Layout`] belongs to (in Pleasure Box, `pbox.obj` and `sub.obj`
    /// export functions).
    pub fn from_scripts_in<'a>(
        scripts: impl IntoIterator<Item = &'a Script>,
        layout: Layout,
    ) -> Self {
        let scripts: Vec<&Script> = scripts
            .into_iter()
            .filter(|s| !s.functions.is_empty())
            .collect();
        let mut library = Self {
            layout,
            ..Self::default()
        };
        for script in &scripts {
            for f in &script.functions {
                library
                    .params
                    .insert(f.index, usize::try_from(f.params).unwrap_or(0));
            }
        }
        // Functions call each other: repeat until nothing new is learnt.
        loop {
            let mut changed = false;
            for script in &scripts {
                let found = trace(script, &library).params;
                for (function, roles) in found {
                    let known = library.roles.entry(function).or_default();
                    for (param, role) in roles {
                        changed |= known.insert(param, role).is_none();
                    }
                }
            }
            if !changed {
                return library;
            }
        }
    }

    /// The engine build the library was made for.
    pub fn layout(&self) -> Layout {
        self.layout
    }

    /// The text role of parameter `param` of function `function`.
    pub fn parameter_role(&self, function: u8, param: usize) -> Option<Role> {
        self.roles.get(&function)?.get(&param).copied()
    }

    /// Every text parameter, as `(function, parameter, role)`.
    pub fn text_parameters(&self) -> Vec<(u8, usize, Role)> {
        let mut out: Vec<_> = self
            .roles
            .iter()
            .flat_map(|(&f, roles)| roles.iter().map(move |(&p, &r)| (f, p, r)))
            .collect();
        out.sort();
        out
    }
}

/// One translatable pool entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEntry {
    /// Pool index.
    pub index: u16,
    /// Every way the string is shown, in [`Role`] order.
    pub roles: Vec<Role>,
    /// Instruction where the string is first used.
    pub first_use: usize,
    /// For dialogue, the pool entry of the speaker set when the string is
    /// first shown (`None` when the speaker name is empty: narration).
    pub speaker: Option<u16>,
}

/// Where a value on the simulated stack came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Source {
    Pool(u16),
    /// Parameter `n` (0-based, oldest first) of the function being traced.
    Param(u8, usize),
    Other,
}

#[derive(Default)]
struct Trace {
    /// Uses of each pool entry: roles, first instruction, speaker.
    pool: BTreeMap<u16, (BTreeSet<Role>, usize, Option<u16>)>,
    /// Text roles found for function parameters.
    params: HashMap<u8, BTreeMap<usize, Role>>,
}

impl Trace {
    fn record(&mut self, source: Source, role: Role, pc: usize, speaker: Option<u16>) {
        match source {
            Source::Pool(n) => {
                let entry = self
                    .pool
                    .entry(n)
                    .or_insert_with(|| (BTreeSet::new(), pc, None));
                if role == Role::Dialogue && !entry.0.contains(&Role::Dialogue) {
                    entry.2 = speaker;
                }
                entry.0.insert(role);
            }
            Source::Param(function, param) => {
                self.params
                    .entry(function)
                    .or_default()
                    .entry(param)
                    .or_insert(role);
            }
            Source::Other => {}
        }
    }
}

/// Follows the code in order, keeping track of where each value on the
/// stack came from. The compiler balances pushes and pops around every
/// call, so a linear walk sees the right arguments.
fn trace(script: &Script, library: &Library) -> Trace {
    let mut out = Trace::default();
    let mut acc = Source::Other;
    let mut stack: Vec<Source> = Vec::new();
    let mut log: Vec<Source> = Vec::new();
    let mut speaker: Option<u16> = None;

    for (pc, ins) in script.code.iter().enumerate() {
        let Some(op) = ins.op() else { continue };
        match (op, ins.operand()) {
            (Opcode::Begin, Operand::High(n)) => {
                // Inside a function the stack holds its arguments, then
                // one more value (the return frame): `stack[-2]` is the
                // last argument.
                let params = script
                    .functions
                    .iter()
                    .find(|f| f.index == n)
                    .map_or(0, |f| usize::try_from(f.params).unwrap_or(0));
                stack = (0..params).map(|p| Source::Param(n, p)).collect();
                stack.push(Source::Other);
                log.clear();
            }
            (Opcode::End, _) => {
                stack.clear();
                log.clear();
            }
            (Opcode::Load, operand) => {
                acc = match operand {
                    Operand::Pool(n) => Source::Pool(n),
                    Operand::Stack { mode, slot } if mode % 2 == 0 => usize::from(slot)
                        .checked_sub(1)
                        .and_then(|from_top| stack.len().checked_sub(from_top + 1))
                        .map_or(Source::Other, |at| stack[at]),
                    _ => Source::Other,
                };
            }
            (Opcode::Push, _) => stack.push(acc),
            (Opcode::Pop, Operand::Number(n)) => {
                let keep = stack.len().saturating_sub(usize::from(n));
                stack.truncate(keep);
                acc = Source::Other;
            }
            (Opcode::Text, _) => log.push(acc),
            (Opcode::ClearText, _) => log.clear(),
            (Opcode::Sys, Operand::Pair(number, argc)) => {
                let argc = usize::from(argc);
                let args = &stack[stack.len().saturating_sub(argc)..];
                // Arguments missing from the stack count from the left.
                let first = argc - args.len();
                for (i, &source) in args.iter().enumerate() {
                    if let Some(role) = sys_argument_role_in(library.layout, number, first + i) {
                        out.record(source, role, pc, speaker);
                    }
                }
                if number == 0x05 {
                    speaker = match args.get(1) {
                        Some(&Source::Pool(n)) => script
                            .pool
                            .get(usize::from(n))
                            .filter(|t| !t.is_empty())
                            .map(|_| n),
                        _ => None,
                    };
                }
                match logged_text_role(library.layout, number) {
                    Some(Some(role)) => {
                        for source in log.drain(..) {
                            out.record(source, role, pc, speaker);
                        }
                    }
                    Some(None) => log.clear(),
                    None => {}
                }
            }
            (Opcode::Usr, Operand::High(function)) => {
                let params = library.params.get(&function).copied().unwrap_or(0);
                let args = &stack[stack.len().saturating_sub(params)..];
                let first = params - args.len();
                for (i, &source) in args.iter().enumerate() {
                    if let Some(role) = library.parameter_role(function, first + i) {
                        out.record(source, role, pc, speaker);
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// The translatable strings of a script, in order of first use. Empty
/// strings are left out.
pub fn analyze(script: &Script, library: &Library) -> Vec<TextEntry> {
    let mut entries: Vec<TextEntry> = trace(script, library)
        .pool
        .into_iter()
        .filter(|(n, _)| {
            script
                .pool
                .get(usize::from(*n))
                .is_some_and(|t| !t.is_empty())
        })
        .map(|(index, (roles, first_use, speaker))| TextEntry {
            index,
            roles: roles.into_iter().collect(),
            first_use,
            speaker,
        })
        .collect();
    entries.sort_by_key(|e| (e.first_use, e.index));
    entries
}

/// The name scripts are keyed by: the file stem, lower case
/// (`hiro01.obj` and `HIRO01.OBJ` are both `hiro01`).
pub fn script_key(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let stem = match base.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => base,
    };
    stem.to_lowercase()
}

/// Builds the PO catalog for one script, with empty translations.
/// `language` goes to the `Language` header (may be empty).
pub fn export(name: &str, script: &Script, library: &Library, language: &str) -> Catalog {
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
    for entry in analyze(script, library) {
        let Some(text) = script.original_text(entry.index) else {
            continue;
        };
        let roles: Vec<&str> = entry.roles.iter().map(|r| r.name()).collect();
        let mut comments = vec![roles.join(", ")];
        if let Some(speaker) = entry.speaker.and_then(|n| script.original_text(n)) {
            comments.push(format!("speaker: {speaker}"));
        }
        catalog.messages.push(Message {
            context: Some(format!("{key}:{}", entry.index)),
            id: text,
            extracted_comments: comments,
            references: vec![format!("{name}:{}", entry.first_use)],
            ..Message::default()
        });
    }
    catalog
}

/// The placeholders of a text that the engine expands (`$N0`, `$H0`: the
/// hero's names), sorted.
pub fn placeholders(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    for (i, _) in text.match_indices('$') {
        let letters = bytes[i + 1..]
            .iter()
            .take_while(|b| b.is_ascii_alphabetic())
            .count();
        let digits = bytes[i + 1 + letters..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count();
        if letters > 0 && digits > 0 {
            out.push(text[i..i + 1 + letters + digits].to_string());
        }
    }
    out.sort();
    out
}

/// A problem found in a translation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Issue {
    /// A PO file could not be read or parsed.
    File { file: String, error: String },
    /// A message whose context is not `<script>:<index>`.
    BadContext { file: String, context: String },
    /// A translation for a script the game does not have.
    UnknownScript { script: String },
    /// A translation for a pool entry the script does not have, or that is
    /// not shown to the player.
    UnknownEntry { script: String, index: u16 },
    /// The original text changed: the translation was made for another
    /// version of the script. It is not applied.
    Stale {
        script: String,
        index: u16,
        expected: String,
        found: String,
    },
    /// The translation does not keep the original's placeholders. It is
    /// applied anyway.
    Placeholders {
        script: String,
        index: u16,
        original: Vec<String>,
        translated: Vec<String>,
    },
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
                "{script}:{index}: original changed (translated {expected:?}, game has {found:?}); skipped"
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
        }
    }
}

/// A translated text.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Translated {
    /// The original the translation was made from (`msgid`).
    source: String,
    text: String,
}

/// Translations for a game, keyed by script and pool index.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Translation {
    scripts: BTreeMap<String, BTreeMap<u16, Translated>>,
}

/// Progress of a script's translation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Progress {
    /// Translatable strings.
    pub total: usize,
    /// Strings with a translation that was applied.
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

    /// Adds the translated messages of a catalog. Untranslated and fuzzy
    /// messages are skipped. `file` names the catalog in issues.
    pub fn add_catalog(&mut self, file: &str, catalog: &Catalog) -> Vec<Issue> {
        let mut issues = Vec::new();
        for m in &catalog.messages {
            let context = m.context.as_deref().unwrap_or("");
            let parsed = context
                .rsplit_once(':')
                .and_then(|(s, i)| Some((s, i.parse::<u16>().ok()?)))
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
            self.scripts.entry(script_key(script)).or_default().insert(
                index,
                Translated {
                    source: m.id.clone(),
                    // A line break typed in a PO editor is the engine's
                    // `\n` marker.
                    text: m.string.replace("\r\n", "\n").replace('\n', "\\n"),
                },
            );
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

    /// Replaces the texts of `script` (named `name`) with their
    /// translations. Translations whose original no longer matches are
    /// skipped; the others are applied, and problems are returned.
    pub fn apply(
        &self,
        name: &str,
        script: &mut Script,
        library: &Library,
    ) -> (Progress, Vec<Issue>) {
        let key = script_key(name);
        let entries = analyze(script, library);
        let mut progress = Progress {
            total: entries.len(),
            translated: 0,
        };
        let mut issues = Vec::new();
        let Some(texts) = self.scripts.get(&key) else {
            return (progress, issues);
        };
        let shown: BTreeSet<u16> = entries.iter().map(|e| e.index).collect();
        for (&index, t) in texts {
            let Some(found) = script
                .original_text(index)
                .filter(|_| shown.contains(&index))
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
            script.set_text(index, t.text.clone());
            progress.translated += 1;
        }
        (progress, issues)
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

    /// Builds a script with the given pool, functions and code.
    fn build(pool: &[&[u8]], functions: &[[u8; 8]], code: &[u32]) -> Script {
        let header = 4 + pool.len() * 4;
        let mut data = vec![0u8; header];
        let mut offset = header;
        let mut strings = Vec::new();
        for (i, s) in pool.iter().enumerate() {
            let len = s.len() + 1;
            data[4 + i * 4..6 + i * 4].copy_from_slice(&(offset as u16).to_le_bytes());
            data[6 + i * 4..8 + i * 4].copy_from_slice(&(len as u16).to_le_bytes());
            strings.extend_from_slice(s);
            strings.push(0);
            offset += len;
        }
        data.extend_from_slice(&strings);
        let pool_end = data.len() as u16;
        data[0..2].copy_from_slice(&pool_end.to_le_bytes());
        data[2..4].copy_from_slice(&(pool.len() as u16).to_le_bytes());
        data.extend_from_slice(&(4 + 8 * functions.len() as u32).to_le_bytes());
        for f in functions {
            data.extend_from_slice(f);
        }
        for w in code {
            data.extend_from_slice(&w.to_le_bytes());
        }
        data.extend_from_slice(&1u16.to_le_bytes());
        data.extend_from_slice(&3u16.to_le_bytes());
        Script::parse(&data).unwrap()
    }

    const PUSH: u32 = 0x2001_0000;
    const TEXT: u32 = 0x0900_0000;
    fn load_pool(n: u16) -> u32 {
        0x1180_0000 | u32::from(n)
    }
    fn load_number(n: u16) -> u32 {
        0x1103_0000 | u32::from(n)
    }
    fn sys(n: u8, argc: u8) -> u32 {
        0x0504_0000 | (u32::from(n) << 8) | u32::from(argc)
    }
    fn pop(n: u16) -> u32 {
        0x2103_0000 | u32::from(n)
    }

    /// A scene: speaker, a message with its voice, a background, a choice.
    fn scene() -> Script {
        let pool: [&[u8]; 7] = [
            b"\x81y$N0\x81z", // 0 【$N0】
            b"Hi $N0",        // 1 message
            b"VA001",         // 2 its voice
            b"",              // 3 voice variant
            b"BG01",          // 4 background
            b"Yes",           // 5 choice
            b"No",            // 6 choice
        ];
        build(
            &pool,
            &[],
            &[
                load_number(2),
                PUSH,
                load_pool(0),
                PUSH,
                sys(0x05, 2),
                pop(2),
                load_pool(1),
                TEXT,
                load_pool(2),
                load_pool(3),
                sys(0x01, 0),
                load_pool(4),
                PUSH,
                sys(0x30, 1),
                pop(1),
                load_pool(5),
                TEXT,
                load_pool(6),
                TEXT,
                0x1120_0005, // load $5
                PUSH,
                sys(0x07, 1),
                pop(1),
                0,
            ],
        )
    }

    #[test]
    fn finds_the_text_shown_to_the_player() {
        let entries = analyze(&scene(), &Library::default());
        let summary: Vec<(u16, Vec<Role>)> =
            entries.iter().map(|e| (e.index, e.roles.clone())).collect();
        assert_eq!(
            summary,
            [
                (0, vec![Role::Speaker]),
                (1, vec![Role::Dialogue]),
                (5, vec![Role::Choice]),
                (6, vec![Role::Choice]),
            ]
        );
        assert_eq!(entries[1].speaker, Some(0));
    }

    #[test]
    fn uses_the_roles_of_build_201() {
        let pool: [&[u8]; 9] = [
            b"shown",    // 0 message_6
            b"dropped",  // 1 discard_message
            b"Q",        // 2 quiz question
            b"A1",       // 3 answers
            b"A2",       // 4
            b"A3",       // 5
            b"A4",       // 6
            b"<k:kana>", // 7 typing word
            b"12:00",    // 8 0x50: Pure Mail's clock
        ];
        let mut code = vec![
            load_pool(0),
            TEXT,
            sys(0xef, 0),
            load_pool(1),
            TEXT,
            sys(0x0a, 0),
            load_number(1),
            PUSH,
        ];
        for n in 2..=6 {
            code.extend([load_pool(n), PUSH]);
        }
        code.extend([load_number(1), PUSH, sys(0x51, 7), pop(7)]);
        code.extend([
            load_number(1),
            PUSH,
            load_pool(7),
            PUSH,
            load_number(0),
            PUSH,
        ]);
        code.extend([
            sys(0x91, 3),
            pop(3),
            load_pool(8),
            PUSH,
            sys(0x50, 1),
            pop(1),
        ]);
        let script = build(&pool, &[], &code);
        let roles = |library: &Library| -> Vec<(u16, Role)> {
            analyze(&script, library)
                .iter()
                .map(|e| (e.index, e.roles[0]))
                .collect()
        };

        let library = Library::from_scripts_in([], Layout::Adv201);
        let mut expected = vec![(0, Role::Dialogue)];
        expected.extend((2..=6).map(|n| (n, Role::Quiz)));
        expected.push((7, Role::Typing));
        assert_eq!(roles(&library), expected);

        // Pure Mail has none of these functions, only its clock.
        assert_eq!(roles(&Library::default()), [(8, Role::Clock)]);
    }

    #[test]
    fn learns_the_text_parameters_of_functions() {
        // usr 9 (3 params) shows its second argument as a chat line:
        // begin; push 1; load stack[-4]; push; sys a0 2; pop 2; ret; end.
        let library_script = build(
            &[],
            &[[9, 0, 3, 0, 1, 0, 8, 0]],
            &[
                0x0702_0900,
                load_number(1),
                PUSH,
                0x1140_0004,
                PUSH,
                sys(0xa0, 2),
                pop(2),
                0x0400_0000,
                0x0800_0000,
            ],
        );
        let library = Library::from_scripts([&library_script]);
        assert_eq!(library.text_parameters(), [(9, 1, Role::Chat)]);

        let caller = build(
            &[b"x", b"hello", b"y"],
            &[],
            &[
                load_pool(0),
                PUSH,
                load_pool(1),
                PUSH,
                load_pool(2),
                PUSH,
                0x0602_0900,
                pop(3),
            ],
        );
        let entries = analyze(&caller, &library);
        assert_eq!(entries.len(), 1);
        assert_eq!((entries[0].index, entries[0].roles[0]), (1, Role::Chat));
    }

    #[test]
    fn exports_and_applies_a_translation() {
        let library = Library::default();
        let catalog = export("SCENE.OBJ", &scene(), &library, "es");
        assert_eq!(catalog.header_field("Language"), Some("es"));
        assert_eq!(catalog.messages.len(), 4);
        let message = &catalog.messages[1];
        assert_eq!(message.context.as_deref(), Some("scene:1"));
        assert_eq!(message.id, "Hi $N0");
        assert_eq!(message.extracted_comments, ["dialogue", "speaker: 【$N0】"]);
        assert_eq!(message.references, ["SCENE.OBJ:10"]);

        // Round trip through the file format.
        let mut catalog = Catalog::parse(&catalog.write()).unwrap();
        catalog.messages[1].string = "Hola $N0\nadiós".into();
        catalog.messages[2].string = "Sí".into();
        catalog.messages[2].flags.push("fuzzy".into());
        catalog.messages[3].string = "No $H0".into();

        let mut translation = Translation::new();
        assert!(translation.add_catalog("es.po", &catalog).is_empty());
        let mut script = scene();
        let (progress, issues) = translation.apply("scene.obj", &mut script, &library);
        assert_eq!(
            progress,
            Progress {
                total: 4,
                translated: 2
            }
        );
        assert_eq!(
            issues,
            [Issue::Placeholders {
                script: "scene".into(),
                index: 6,
                original: vec![],
                translated: vec!["$H0".into()],
            }]
        );
        assert_eq!(script.text(1).as_deref(), Some("Hola $N0\\nadiós"));
        assert_eq!(script.text(5).as_deref(), Some("Yes"));
        assert_eq!(script.text(2).as_deref(), Some("VA001"));
    }

    #[test]
    fn rejects_stale_and_unknown_translations() {
        let mut catalog = Catalog::default();
        for (context, id) in [
            ("scene:1", "Hello $N0"),
            ("scene:4", "BG01"),
            ("scene", "x"),
            ("other:1", "x"),
        ] {
            catalog.messages.push(Message {
                context: Some(context.into()),
                id: id.into(),
                string: "t".into(),
                ..Message::default()
            });
        }
        let mut translation = Translation::new();
        let issues = translation.add_catalog("es.po", &catalog);
        assert!(matches!(issues[..], [Issue::BadContext { .. }]));
        assert_eq!(
            translation.unknown_scripts(["SCENE.OBJ"]),
            [Issue::UnknownScript {
                script: "other".into()
            }]
        );

        let mut script = scene();
        let (progress, issues) = translation.apply("scene.obj", &mut script, &Library::default());
        assert_eq!(progress.translated, 0);
        assert!(matches!(
            issues[..],
            [
                Issue::Stale { index: 1, .. },
                Issue::UnknownEntry { index: 4, .. }
            ]
        ));
        assert_eq!(script.text(1).as_deref(), Some("Hi $N0"));
    }

    #[test]
    fn finds_placeholders_and_script_keys() {
        assert_eq!(placeholders("【$N0】と$H0、$12 $"), ["$H0", "$N0"]);
        assert_eq!(script_key("PACK/HIRO01.OBJ"), "hiro01");
        assert_eq!(script_key("pm709k1.OBJ"), "pm709k1");
        assert_eq!(script_key("noext"), "noext");
    }
}
