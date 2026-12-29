//! The text a script shows to the player, found by following the code.
//!
//! A `text` instruction (opcode `09`) logs the accumulator when it holds a
//! string table entry. The log is shown by a `sys` handler:
//!
//! * `sys 01` (`text_show`) shows dialogue. The speaker set by the last
//!   `sys 05` before it is shown with the dialogue.
//! * `sys 07`, `sys 09` and `sys 0b` show choices.
//!
//! Some handlers take text as an argument ([`sys_argument_role`]): the
//! speaker of `sys 05`, the titles of `sys 12` and `sys 19` (shown in the
//! save slots) and the scene names of `sys e4`.
//!
//! Strings passed to a script function (`usr`) are followed too: a
//! [`Library`] knows which parameters of `lib.obj`'s and `sub.obj`'s
//! functions end up shown (`lib`'s `usr 21` picks one of two speakers,
//! for one). Strings that are only loaded (file names, voice ids, effects)
//! are never shown, so they are not text.
//!
//! A translation is keyed by script and string table index. Each entry keeps
//! the original text it was made from, so a translation made for another
//! version of the script is detected instead of being applied.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::path::Path;

use overflow_adv2::text::{placeholders, script_key};
use vntools_po::Catalog;

use crate::script::{Opcode, Operand, Script};

/// How a string is shown to the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Role {
    /// A message shown by `sys 01`.
    Dialogue,
    /// An option of a choice (`sys 07`, `sys 09`, `sys 0b`).
    Choice,
    /// The speaker's name (the second argument of `sys 05`).
    Speaker,
    /// A section or chapter title (`sys 12`, `sys 19`) or a scene's name
    /// (`sys e4`), shown with saves.
    Title,
}

impl Role {
    pub fn name(self) -> &'static str {
        match self {
            Self::Dialogue => "dialogue",
            Self::Choice => "choice",
            Self::Speaker => "speaker",
            Self::Title => "title",
        }
    }
}

impl fmt::Display for Role {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// The text role of argument `arg` (0-based, oldest first) of `sys`
/// handler `number`.
pub fn sys_argument_role(number: u8, arg: usize) -> Option<Role> {
    Some(match (number, arg) {
        (0x05, 1) => Role::Speaker,
        (0x12 | 0x19, 0) => Role::Title,
        (0xe4, 1) => Role::Title,
        _ => return None,
    })
}

/// The functions scripts call with `usr`, and which of their parameters
/// are shown as text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Library {
    /// Parameter count of each function.
    params: HashMap<u8, usize>,
    /// Text parameters of each function (0-based, oldest first).
    roles: HashMap<u8, BTreeMap<usize, Role>>,
}

impl Library {
    /// Builds the library from the scripts that define functions.
    pub fn from_scripts<'a>(scripts: impl IntoIterator<Item = &'a Script>) -> Self {
        let scripts: Vec<&Script> = scripts
            .into_iter()
            .filter(|s| !s.functions.is_empty())
            .collect();
        let mut library = Self::default();
        for script in &scripts {
            for f in &script.functions {
                library
                    .params
                    .insert(f.number, usize::try_from(f.params).unwrap_or(0));
            }
        }
        // Functions call each other: repeat until nothing new is learnt.
        loop {
            let mut changed = false;
            for script in &scripts {
                for (function, roles) in trace(script, &library).params {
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

/// One translatable string table entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEntry {
    /// String table index.
    pub index: u16,
    /// Every way the string is shown, in [`Role`] order.
    pub roles: Vec<Role>,
    /// Instruction where the string is first used.
    pub first_use: usize,
    /// For dialogue, the string table entry of the speaker shown with it
    /// (`None` for narration).
    pub speaker: Option<u16>,
}

/// Where a value on the simulated stack came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Source {
    /// A string table entry.
    Str(u16),
    /// Parameter `n` (0-based, oldest first) of function `f`.
    Param(u8, usize),
    Other,
}

#[derive(Default)]
struct Trace {
    /// Uses of each string table entry: roles, first instruction, speaker.
    strings: BTreeMap<u16, (BTreeSet<Role>, usize, Option<u16>)>,
    /// Text roles found for function parameters.
    params: HashMap<u8, BTreeMap<usize, Role>>,
}

impl Trace {
    fn record(&mut self, source: Source, role: Role, pc: usize, speaker: Option<u16>) {
        match source {
            Source::Str(n) => {
                let entry = self
                    .strings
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

/// Reads the stack entry `slot` counts from the top (slot 1 is the top).
fn from_top(stack: &[Source], slot: u16) -> Source {
    usize::from(slot)
        .checked_sub(1)
        .and_then(|depth| stack.len().checked_sub(depth + 1))
        .map_or(Source::Other, |at| stack[at])
}

/// Follows the code in order, keeping track of where each value on the
/// stack came from. The compiler balances pushes and pops around every
/// call, so a linear walk sees the right arguments.
fn trace(script: &Script, library: &Library) -> Trace {
    let entries: HashMap<usize, (u8, usize)> = script
        .functions
        .iter()
        .map(|f| {
            (
                usize::from(f.entry),
                (f.number, usize::try_from(f.params).unwrap_or(0)),
            )
        })
        .collect();
    let mut out = Trace::default();
    let mut acc = Source::Other;
    let mut stack: Vec<Source> = Vec::new();
    let mut log: Vec<(Source, usize)> = Vec::new();
    let mut speaker: Option<u16> = None;

    for (pc, ins) in script.decoded().into_iter().enumerate() {
        if let Some(&(number, params)) = entries.get(&pc) {
            // A function's stack holds its arguments, then its return
            // address (`usr`, `FUN_00404694`): `stack[-2]` is the last
            // argument.
            stack = (0..params).map(|p| Source::Param(number, p)).collect();
            stack.push(Source::Other);
            log.clear();
        }
        match (ins.op(), ins.operand()) {
            (Some(Opcode::Load), operand) => {
                acc = match operand {
                    Operand::String(n) => Source::Str(n),
                    Operand::Stack { mode, slot } if mode % 2 == 0 => from_top(&stack, slot),
                    _ => Source::Other,
                };
            }
            (Some(Opcode::Push), _) => stack.push(acc),
            (Some(Opcode::Pop), Operand::Number(n)) => {
                let keep = stack.len().saturating_sub(usize::from(n));
                let removed = stack.split_off(keep);
                acc = removed.last().copied().unwrap_or(Source::Other);
            }
            (Some(Opcode::Text), _) => {
                if acc != Source::Other {
                    log.push((acc, pc));
                }
            }
            (Some(Opcode::ClearText), _) => log.clear(),
            (Some(Opcode::Sys), Operand::Pair(number, argc)) => {
                let argc = usize::from(argc);
                let args = &stack[stack.len().saturating_sub(argc)..];
                // Arguments missing from the stack count from the left.
                let first = argc - args.len();
                for (i, &source) in args.iter().enumerate() {
                    if let Some(role) = sys_argument_role(number, first + i) {
                        out.record(source, role, pc, None);
                    }
                }
                if number == 0x05 {
                    speaker = match (argc, args.get(1)) {
                        (2, Some(&Source::Str(n))) => Some(n),
                        _ => None,
                    };
                }
                match number {
                    0x01 => {
                        // An empty speaker is narration: no name is shown.
                        let shown_by = speaker
                            .take()
                            .filter(|&n| script.string(n).is_some_and(|s| !s.is_empty()));
                        for (source, at) in log.drain(..) {
                            out.record(source, Role::Dialogue, at, shown_by);
                        }
                    }
                    0x07 | 0x09 | 0x0b => {
                        for (source, at) in log.drain(..) {
                            out.record(source, Role::Choice, at, None);
                        }
                    }
                    _ => {}
                }
            }
            (Some(Opcode::Usr), Operand::High(function)) => {
                let params = library.params.get(&function).copied().unwrap_or(0);
                let args = &stack[stack.len().saturating_sub(params)..];
                let first = params - args.len();
                for (i, &source) in args.iter().enumerate() {
                    if let Some(role) = library.parameter_role(function, first + i) {
                        if role == Role::Speaker
                            && let Source::Str(n) = source
                        {
                            speaker = Some(n);
                        }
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
        .strings
        .into_iter()
        .filter(|(n, _)| script.string(*n).is_some_and(|s| !s.is_empty()))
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
    UnknownEntry { script: String, index: u16 },
    /// The original text changed: the translation was made for another
    /// version of the script. It is not counted as translated.
    Stale {
        script: String,
        index: u16,
        expected: String,
        found: String,
    },
    /// The translation does not keep the original's placeholders. It is
    /// counted anyway.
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
    scripts: BTreeMap<String, BTreeMap<u16, Translated>>,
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
    /// case (`HIRO01.OBJ` and `hiro01` are the same script).
    pub fn insert(&mut self, script: &str, index: u16, source: String, text: String) {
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
            // A line break typed in a PO editor is the engine's `\n`
            // marker.
            let text = m.string.replace("\r\n", "\n").replace('\n', "\\n");
            self.insert(script, index, m.id.clone(), text);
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
    fn visit(
        &self,
        name: &str,
        script: &mut Script,
        library: &Library,
        apply: bool,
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
            if apply {
                script.set_text(index, t.text.clone());
            }
            progress.translated += 1;
        }
        (progress, issues)
    }

    /// Checks the translations of `name` against `script`.
    pub fn check(&self, name: &str, script: &Script, library: &Library) -> (Progress, Vec<Issue>) {
        let mut copy = script.clone();
        self.visit(name, &mut copy, library, false)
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
        self.visit(name, script, library, true)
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

    /// One instruction word: opcode, mode, value.
    fn word(op: u8, mode: u8, value: u16) -> u32 {
        u32::from(op) << 24 | u32::from(mode) << 16 | u32::from(value)
    }

    fn load_str(n: u16) -> u32 {
        word(0x11, 0x80, n)
    }

    fn push() -> u32 {
        word(0x20, 0, 0)
    }

    fn pop(n: u16) -> u32 {
        word(0x21, 0x03, n)
    }

    fn text() -> u32 {
        word(0x09, 0, 0)
    }

    /// `sys id` with `argc` arguments, which the script pops itself.
    fn sys(id: u8, argc: u8) -> u32 {
        word(0x05, 0x04, u16::from(id) << 8 | u16::from(argc))
    }

    /// A script whose string table holds `strings` and whose code is `code`.
    fn script(strings: &[&str], code: Vec<u32>) -> Script {
        Script {
            id: 1,
            version: 3,
            strings: strings.iter().map(|s| s.as_bytes().to_vec()).collect(),
            functions: Vec::new(),
            instructions: code,
            overrides: BTreeMap::new(),
        }
    }

    /// `sys 05` with the mode 4 and the speaker `speaker`, as the engine's
    /// scripts do before a message.
    fn analyze_plain(script: &Script) -> Vec<TextEntry> {
        analyze(script, &Library::default())
    }

    fn speaker_then(speaker: u16) -> Vec<u32> {
        vec![
            word(0x11, 0x03, 4),
            push(),
            load_str(speaker),
            push(),
            sys(0x05, 2),
            pop(2),
        ]
    }

    #[test]
    fn dialogue_takes_the_speaker_set_before_it() {
        let mut code = speaker_then(0);
        code.extend([load_str(1), text(), sys(0x01, 0)]);
        let found = analyze_plain(&script(&["【神楽】", "はぁーあ"], code));
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].index, 0);
        assert_eq!(found[0].roles, vec![Role::Speaker]);
        assert_eq!(found[1].index, 1);
        assert_eq!(found[1].roles, vec![Role::Dialogue]);
        assert_eq!(found[1].speaker, Some(0));
    }

    #[test]
    fn an_empty_speaker_is_narration() {
        let mut code = speaker_then(1);
        code.extend([load_str(0), text(), sys(0x01, 0)]);
        let found = analyze_plain(&script(&["はい", ""], code));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].index, 0);
        assert_eq!(found[0].speaker, None);
    }

    #[test]
    fn loaded_strings_are_not_text_until_logged() {
        let code = vec![load_str(0), sys(0x01, 0), load_str(1), text(), sys(0x01, 0)];
        let found = analyze_plain(&script(&["se001", "hello"], code));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].index, 1);
    }

    #[test]
    fn clear_text_drops_the_log() {
        let code = vec![
            load_str(0),
            text(),
            word(0x0a, 0, 0),
            load_str(1),
            text(),
            sys(0x01, 0),
        ];
        let found = analyze_plain(&script(&["gone", "shown"], code));
        assert_eq!(found.iter().map(|e| e.index).collect::<Vec<_>>(), [1]);
    }

    #[test]
    fn choices_are_shown_by_sys_09() {
        let code = vec![
            load_str(0),
            text(),
            load_str(1),
            text(),
            word(0x11, 0x03, 0),
            push(),
            sys(0x09, 1),
            pop(1),
        ];
        let found = analyze_plain(&script(&["はい", "いいえ"], code));
        assert_eq!(found.len(), 2);
        assert!(found.iter().all(|e| e.roles == vec![Role::Choice]));
    }

    #[test]
    fn stack_slots_carry_strings() {
        // Push "hi", push 0, then read the slot two from the top: "hi".
        let code = vec![
            load_str(0),
            push(),
            word(0x11, 0x03, 0),
            push(),
            word(0x11, 0x40, 2),
            text(),
            sys(0x01, 0),
        ];
        let found = analyze_plain(&script(&["hi"], code));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].roles, vec![Role::Dialogue]);
    }

    #[test]
    fn strings_passed_to_functions_are_followed() {
        // usr 21 (one parameter) sets it as the speaker: sys 05 (4, p0).
        let mut s = script(
            &["【ありす】", "えへへ", "se01"],
            vec![
                load_str(0),
                push(),
                word(0x06, 0x02, 21 << 8),
                pop(1),
                load_str(1),
                text(),
                sys(0x01, 0),
                load_str(2),
                word(0x04, 0, 0),
                // usr 21: its argument, then the return address.
                word(0x11, 0x03, 4),
                push(),
                word(0x11, 0x40, 3),
                push(),
                sys(0x05, 2),
                pop(2),
                word(0x04, 0, 0),
            ],
        );
        s.functions = vec![crate::script::Function {
            number: 21,
            params: 1,
            entry: 9,
            end: 16,
        }];
        let library = Library::from_scripts([&s]);
        assert_eq!(library.text_parameters(), vec![(21, 0, Role::Speaker)]);
        let found = analyze(&s, &library);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].roles, vec![Role::Speaker]);
        assert_eq!(found[1].roles, vec![Role::Dialogue]);
        assert_eq!(found[1].speaker, Some(0));
    }

    #[test]
    fn translations_replace_the_text_only() {
        let mut s = script(
            &["yes", "no"],
            vec![load_str(0), text(), load_str(1), text(), sys(0x07, 0)],
        );
        let mut t = Translation::new();
        t.insert("main", 0, "yes".into(), "sí".into());
        let (progress, issues) = t.apply("main.obj", &mut s, &Library::default());
        assert_eq!(progress.translated, 1);
        assert!(issues.is_empty());
        assert_eq!(s.text(0).as_deref(), Some("sí"));
        assert_eq!(s.string(0), Some(&b"yes"[..]));
        assert_eq!(s.original_text(0).as_deref(), Some("yes"));
    }

    #[test]
    fn translations_are_checked_against_the_original() {
        let s = script(
            &["yes", "no", ""],
            vec![load_str(0), text(), load_str(1), text(), sys(0x07, 0)],
        );
        let mut t = Translation::new();
        t.insert("MAIN.OBJ", 0, "yes".into(), "Si $N0".into());
        t.insert("main", 1, "nope".into(), "No".into());
        t.insert("main", 2, String::new(), "x".into());
        let (progress, issues) = t.check("main.obj", &s, &Library::default());
        assert_eq!(
            progress,
            Progress {
                total: 2,
                translated: 1
            }
        );
        assert!(
            issues
                .iter()
                .any(|i| matches!(i, Issue::Stale { index: 1, .. }))
        );
        assert!(
            issues
                .iter()
                .any(|i| matches!(i, Issue::UnknownEntry { index: 2, .. }))
        );
        assert_eq!(t.unknown_scripts(["main.obj"]), Vec::new());
        assert_eq!(
            t.unknown_scripts(["other.obj"]),
            vec![Issue::UnknownScript {
                script: "main".into()
            }]
        );
    }
}
