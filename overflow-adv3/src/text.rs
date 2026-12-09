//! The text a script shows to the player, found by following the code.
//!
//! A `text` instruction (opcode `09`) logs the accumulator when it holds a
//! string table entry. The log is shown by a `sys` handler:
//!
//! * `sys 01` (`text_show`) shows dialogue. The speaker set by the last
//!   `sys 05` before it is shown with the dialogue.
//! * `sys 07`, `sys 09` and `sys 0b` show choices.
//!
//! Strings that are only loaded (file names, voice ids, effects) are never
//! logged, so they are not text. The walk is linear, like the compiler's
//! code: a string passed to another function (`usr`) is not followed yet,
//! so some texts may be missing (see `FORMATS.md`).
//!
//! A translation is keyed by script and string table index. Each entry keeps
//! the original text it was made from, so a translation made for another
//! version of the script is detected instead of being applied.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use overflow_adv2::text::{placeholders, script_key};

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

/// What the accumulator or a stack entry holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Value {
    /// A string table entry.
    Str(u16),
    /// Anything else.
    Other,
}

/// Uses of one string table entry while the code is walked.
struct Use {
    roles: BTreeSet<Role>,
    first_use: usize,
    speaker: Option<u16>,
}

/// Reads the stack entry `slot` counts from the top (slot 1 is the top).
fn from_top(stack: &[Value], slot: u16) -> Value {
    usize::from(slot)
        .checked_sub(1)
        .and_then(|depth| stack.len().checked_sub(depth + 1))
        .map_or(Value::Other, |at| stack[at])
}

/// The translatable strings of a script, in order of first use. Empty
/// strings are left out.
pub fn analyze(script: &Script) -> Vec<TextEntry> {
    let mut uses: BTreeMap<u16, Use> = BTreeMap::new();
    let mut record = |n: u16, role: Role, at: usize, speaker: Option<u16>| {
        let entry = uses.entry(n).or_insert_with(|| Use {
            roles: BTreeSet::new(),
            first_use: at,
            speaker: None,
        });
        if role == Role::Dialogue && !entry.roles.contains(&Role::Dialogue) {
            entry.speaker = speaker;
        }
        entry.roles.insert(role);
    };

    let mut acc = Value::Other;
    let mut stack: Vec<Value> = Vec::new();
    let mut log: Vec<(u16, usize)> = Vec::new();
    let mut speaker: Option<u16> = None;

    for (pc, ins) in script.decoded().into_iter().enumerate() {
        match (ins.op(), ins.operand()) {
            (Some(Opcode::Load), operand) => {
                acc = match operand {
                    Operand::String(n) => Value::Str(n),
                    Operand::Stack { mode, slot } if mode % 2 == 0 => from_top(&stack, slot),
                    _ => Value::Other,
                };
            }
            (Some(Opcode::Push), _) => stack.push(acc),
            (Some(Opcode::Pop), Operand::Number(n)) => {
                let keep = stack.len().saturating_sub(usize::from(n));
                let removed = stack.split_off(keep);
                acc = removed.last().copied().unwrap_or(Value::Other);
            }
            (Some(Opcode::Text), _) => {
                if let Value::Str(n) = acc {
                    log.push((n, pc));
                }
            }
            (Some(Opcode::ClearText), _) => log.clear(),
            (Some(Opcode::Sys), Operand::Pair(number, argc)) => {
                let args = &stack[stack.len().saturating_sub(usize::from(argc))..];
                if number == 0x05 {
                    speaker = match (argc, args.get(1)) {
                        (2, Some(&Value::Str(n))) => {
                            record(n, Role::Speaker, pc, None);
                            Some(n)
                        }
                        _ => None,
                    };
                }
                match number {
                    0x01 => {
                        // An empty speaker is narration: no name is shown.
                        let shown_by = speaker
                            .take()
                            .filter(|&n| script.string(n).is_some_and(|s| !s.is_empty()));
                        for (n, at) in log.drain(..) {
                            record(n, Role::Dialogue, at, shown_by);
                        }
                    }
                    0x07 | 0x09 | 0x0b => {
                        for (n, at) in log.drain(..) {
                            record(n, Role::Choice, at, None);
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    let mut entries: Vec<TextEntry> = uses
        .into_iter()
        .filter(|(n, _)| script.string(*n).is_some_and(|s| !s.is_empty()))
        .map(|(index, u)| TextEntry {
            index,
            roles: u.roles.into_iter().collect(),
            first_use: u.first_use,
            speaker: u.speaker,
        })
        .collect();
    entries.sort_by_key(|e| (e.first_use, e.index));
    entries
}

/// A problem found in a translation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Issue {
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

    /// Adds one translated string. `script` is the script's name in any
    /// case (`HIRO01.OBJ` and `hiro01` are the same script).
    pub fn insert(&mut self, script: &str, index: u16, source: String, text: String) {
        self.scripts
            .entry(script_key(script))
            .or_default()
            .insert(index, Translated { source, text });
    }

    /// Checks the translations of `name` against `script`.
    pub fn check(&self, name: &str, script: &Script) -> (Progress, Vec<Issue>) {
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
        let shown: BTreeSet<u16> = entries.iter().map(|e| e.index).collect();
        for (&index, t) in texts {
            if !shown.contains(&index) {
                issues.push(Issue::UnknownEntry {
                    script: key.clone(),
                    index,
                });
                continue;
            }
            let found = script.text(index).unwrap_or_default();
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
        }
    }

    /// `sys 05` with the mode 4 and the speaker `speaker`, as the engine's
    /// scripts do before a message.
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
        let found = analyze(&script(&["【神楽】", "はぁーあ"], code));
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
        let found = analyze(&script(&["はい", ""], code));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].index, 0);
        assert_eq!(found[0].speaker, None);
    }

    #[test]
    fn loaded_strings_are_not_text_until_logged() {
        let code = vec![load_str(0), sys(0x01, 0), load_str(1), text(), sys(0x01, 0)];
        let found = analyze(&script(&["se001", "hello"], code));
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
        let found = analyze(&script(&["gone", "shown"], code));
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
        let found = analyze(&script(&["はい", "いいえ"], code));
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
        let found = analyze(&script(&["hi"], code));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].roles, vec![Role::Dialogue]);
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
        let (progress, issues) = t.check("main.obj", &s);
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
