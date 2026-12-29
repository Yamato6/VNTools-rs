//! The translatable text of the scripts, and translations as PO files.
//!
//! Texts are arguments of three commands: `text` (dialogue and narration),
//! `speaker` (the name above the window) and `choice_add` (menu entries).
//! Texts made only of control codes (`{effect 10}{font 10}`) are not
//! translatable and are left out.
//!
//! The speaker of a line is not next to it: scripts store a character
//! number in a variable and call a subroutine of `DEFINE.OBJ` (`eval 11`,
//! `store w16`, `gosub 4`) that compares it (`jf ..., w16 11 ==`) and runs
//! `speaker "【るり香】"`. [`Speakers::from_scripts`] learns those tables
//! and [`analyze`] follows the calls to name the speaker of each line.
//!
//! A translation is a set of PO catalogs, one per script. Each message's
//! context is `<script>:<offset>`, the offset of the instruction in hex as
//! `vntools lpp disasm` prints it (`common4:000041`), and its `msgid` is
//! the original text in the markup of [`Text::markup`], so stale
//! translations can be detected ([`Translation::apply`]).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;

pub use overflow_adv2::text::script_key;
use vntools_po::{Catalog, Message};

use crate::script::{Arg, BinOp, Expr, Op, Script, Text, Token, Var, VarKind};

/// Opcodes of the commands that carry a translatable text.
const TEXT: u8 = 0x80;
const SPEAKER: u8 = 0x84;
const CHOICE_ADD: u8 = 0x86;

/// How a text is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Role {
    /// `text`: dialogue or narration.
    Dialogue,
    /// `speaker`: a name shown above the window.
    Speaker,
    /// `choice_add`: a menu entry.
    Choice,
}

impl Role {
    fn from_code(code: u8) -> Option<Self> {
        Some(match code {
            TEXT => Self::Dialogue,
            SPEAKER => Self::Speaker,
            CHOICE_ADD => Self::Choice,
            _ => return None,
        })
    }

    /// Name used in the PO comments.
    pub fn name(self) -> &'static str {
        match self {
            Self::Dialogue => "dialogue",
            Self::Speaker => "speaker",
            Self::Choice => "choice",
        }
    }
}

/// The speaker subroutines: `(subroutine, variable kind, variable index,
/// value)` to the name the subroutine shows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Speakers {
    names: BTreeMap<(u8, VarKind, i32, i32), Text>,
}

impl Speakers {
    /// Finds, inside subroutines, `jf <skip>, <var> <n> ==` followed by
    /// `speaker <name>`.
    pub fn from_scripts<'a>(scripts: impl IntoIterator<Item = &'a Script>) -> Self {
        let mut names = BTreeMap::new();
        for script in scripts {
            let mut subs: Vec<(u8, usize)> = Vec::new();
            for pair in script.instructions.windows(2) {
                let (ins, next) = (&pair[0], &pair[1]);
                subs.retain(|&(_, end)| ins.offset < end);
                match &ins.op {
                    Op::Sub { id, end, .. } => subs.push((*id, *end)),
                    Op::JumpIf {
                        when: false, cond, ..
                    } => {
                        let (Some(&(sub, _)), Some((var, value)), Some(name)) =
                            (subs.last(), compares(cond), command_text(&next.op, SPEAKER))
                        else {
                            continue;
                        };
                        names
                            .entry((sub, var.kind, var.index, value))
                            .or_insert_with(|| name.clone());
                    }
                    _ => {}
                }
            }
        }
        Self { names }
    }

    /// Whether no speaker subroutine was found.
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    fn is_speaker_sub(&self, sub: u8) -> bool {
        self.names.keys().any(|k| k.0 == sub)
    }

    /// The name subroutine `sub` shows given the known variable values.
    fn lookup(&self, sub: u8, vars: &BTreeMap<(VarKind, i32), i32>) -> Option<&Text> {
        self.names
            .iter()
            .find(|((s, kind, index, value), _)| {
                *s == sub && vars.get(&(*kind, *index)) == Some(value)
            })
            .map(|(_, name)| name)
    }
}

/// `<var> <n> ==`.
fn compares(cond: &Expr) -> Option<(Var, i32)> {
    match cond.0.as_slice() {
        [Token::Var(v), Token::Imm(n), Token::Op(BinOp::Eq)] => Some((*v, *n)),
        _ => None,
    }
}

/// The text argument of `op` if it is the command `code`.
fn command_text(op: &Op, code: u8) -> Option<&Text> {
    match op {
        Op::Command { code: c, args } if *c == code => args.iter().find_map(|a| match a {
            Arg::Text(t) => Some(t),
            _ => None,
        }),
        _ => None,
    }
}

/// Whether a text has something to translate (not only control codes or
/// blanks).
fn is_translatable(text: &Text) -> bool {
    !text.plain().trim().is_empty()
}

/// One translatable text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEntry {
    /// Offset of the instruction that holds it.
    pub offset: usize,
    pub role: Role,
    pub text: Text,
    /// For dialogue, the name shown when it is reached (`None` for
    /// narration or when it is not known).
    pub speaker: Option<Text>,
}

/// The translatable texts of a script, in address order. Speakers are
/// followed along the code in address order, which is how the scripts are
/// written (each line sets its speaker right before it).
pub fn analyze(script: &Script, speakers: &Speakers) -> Vec<TextEntry> {
    let mut entries = Vec::new();
    let mut vars: BTreeMap<(VarKind, i32), i32> = BTreeMap::new();
    let mut last_eval = None;
    let mut speaker: Option<Text> = None;
    for ins in &script.instructions {
        match &ins.op {
            Op::Eval(e) => {
                last_eval = match e.0.as_slice() {
                    [Token::Imm(n)] => Some(*n),
                    _ => None,
                };
            }
            Op::Store(var) => match last_eval {
                Some(n) => {
                    vars.insert((var.kind, var.index), n);
                }
                None => {
                    vars.remove(&(var.kind, var.index));
                }
            },
            Op::Set { var, value } => {
                vars.insert((var.kind, var.index), i32::from(*value));
            }
            Op::Gosub(id) if speakers.is_speaker_sub(*id) => {
                speaker = speakers
                    .lookup(*id, &vars)
                    .filter(|t| is_translatable(t))
                    .cloned();
            }
            Op::Command { code, .. } => {
                let (Some(role), Some(text)) =
                    (Role::from_code(*code), command_text(&ins.op, *code))
                else {
                    continue;
                };
                if is_translatable(text) {
                    entries.push(TextEntry {
                        offset: ins.offset,
                        role,
                        text: text.clone(),
                        speaker: speaker.clone().filter(|_| role == Role::Dialogue),
                    });
                }
            }
            _ => {}
        }
    }
    entries
}

/// Builds the PO catalog for one script, with empty translations.
/// `language` goes to the `Language` header (may be empty).
pub fn export(name: &str, script: &Script, speakers: &Speakers, language: &str) -> Catalog {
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
    for entry in analyze(script, speakers) {
        let mut comments = vec![entry.role.name().to_string()];
        if let Some(speaker) = &entry.speaker {
            comments.push(format!("speaker: {}", speaker.markup()));
        }
        catalog.messages.push(Message {
            context: Some(format!("{key}:{:06x}", entry.offset)),
            id: entry.text.markup(),
            extracted_comments: comments,
            references: vec![format!("{name}:{:06x}", entry.offset)],
            ..Message::default()
        });
    }
    catalog
}

/// A problem found in a translation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Issue {
    /// A PO file could not be read or parsed.
    File { file: String, error: String },
    /// A message whose context is not `<script>:<hex offset>`.
    BadContext { file: String, context: String },
    /// A translation for a script the game does not have.
    UnknownScript { script: String },
    /// A translation for an offset that holds no translatable text.
    UnknownEntry { script: String, offset: usize },
    /// The original text changed: the translation was made for another
    /// version of the script. It is not applied.
    Stale {
        script: String,
        offset: usize,
        expected: String,
        found: String,
    },
    /// The translation has a malformed tag. It is not applied.
    Markup {
        script: String,
        offset: usize,
        error: String,
    },
    /// The translation does not keep the original's name tags. It is
    /// applied anyway.
    Placeholders {
        script: String,
        offset: usize,
        original: Vec<String>,
        translated: Vec<String>,
    },
}

impl fmt::Display for Issue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File { file, error } => write!(f, "{file}: {error}"),
            Self::BadContext { file, context } => {
                write!(
                    f,
                    "{file}: context {context:?} is not <script>:<hex offset>"
                )
            }
            Self::UnknownScript { script } => write!(f, "{script}: no such script"),
            Self::UnknownEntry { script, offset } => {
                write!(f, "{script}:{offset:06x}: not a text of the script")
            }
            Self::Stale {
                script,
                offset,
                expected,
                found,
            } => write!(
                f,
                "{script}:{offset:06x}: original changed (translated {expected:?}, game has {found:?}); skipped"
            ),
            Self::Markup {
                script,
                offset,
                error,
            } => write!(f, "{script}:{offset:06x}: {error}; skipped"),
            Self::Placeholders {
                script,
                offset,
                original,
                translated,
            } => write!(
                f,
                "{script}:{offset:06x}: name tags {translated:?} differ from the original's {original:?}"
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

/// Translations for a game, keyed by script and instruction offset.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Translation {
    scripts: BTreeMap<String, BTreeMap<usize, Translated>>,
}

/// Progress of a script's translation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Progress {
    /// Translatable texts.
    pub total: usize,
    /// Texts with a translation that was applied.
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
                .and_then(|(s, o)| Some((s, usize::from_str_radix(o, 16).ok()?)))
                .filter(|(s, _)| !s.is_empty());
            let Some((script, offset)) = parsed else {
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
                offset,
                Translated {
                    source: m.id.clone(),
                    text: m.string.replace("\r\n", "\n"),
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
    /// translations, in the instructions themselves. Translations whose
    /// original no longer matches, or whose tags are malformed, are
    /// skipped; the others are applied, and problems are returned.
    pub fn apply(&self, name: &str, script: &mut Script) -> (Progress, Vec<Issue>) {
        let key = script_key(name);
        let entries = analyze(script, &Speakers::default());
        let mut progress = Progress {
            total: entries.len(),
            translated: 0,
        };
        let mut issues = Vec::new();
        let Some(texts) = self.scripts.get(&key) else {
            return (progress, issues);
        };
        let shown: BTreeSet<usize> = entries.iter().map(|e| e.offset).collect();
        for (&offset, t) in texts {
            let at = script
                .instructions
                .binary_search_by_key(&offset, |i| i.offset)
                .ok()
                .filter(|_| shown.contains(&offset));
            let slot = at.and_then(|at| text_arg(&mut script.instructions[at].op));
            let Some(slot) = slot else {
                issues.push(Issue::UnknownEntry {
                    script: key.clone(),
                    offset,
                });
                continue;
            };
            let found = slot.markup();
            if found != t.source {
                issues.push(Issue::Stale {
                    script: key.clone(),
                    offset,
                    expected: t.source.clone(),
                    found,
                });
                continue;
            }
            let translated = match Text::from_markup(&t.text) {
                Ok(text) => text,
                Err(e) => {
                    issues.push(Issue::Markup {
                        script: key.clone(),
                        offset,
                        error: e.to_string(),
                    });
                    continue;
                }
            };
            let (original, new) = (slot.name_tags(), translated.name_tags());
            if original != new {
                issues.push(Issue::Placeholders {
                    script: key.clone(),
                    offset,
                    original,
                    translated: new,
                });
            }
            *slot = translated;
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

/// The text argument of a text command.
fn text_arg(op: &mut Op) -> Option<&mut Text> {
    match op {
        Op::Command { code, args } if Role::from_code(*code).is_some() => {
            args.iter_mut().find_map(|a| match a {
                Arg::Text(t) => Some(t),
                _ => None,
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::script::{Instruction, TextPart, Value};

    fn text(s: &str) -> Text {
        Text::from_markup(s).unwrap()
    }

    fn ins(offset: usize, op: Op) -> Instruction {
        Instruction { offset, len: 1, op }
    }

    fn cmd(code: u8, args: Vec<Arg>) -> Op {
        Op::Command { code, args }
    }

    fn w16() -> Var {
        Var {
            kind: VarKind::I16,
            index: 16,
        }
    }

    /// DEFINE: sub 4 shows 【美咲】 for w16 == 12 and a blank for 1.
    fn define() -> Script {
        let jf = |offset, n| {
            ins(
                offset,
                Op::JumpIf {
                    target: 0,
                    when: false,
                    cond: Expr(vec![Token::Var(w16()), Token::Imm(n), Token::Op(BinOp::Eq)]),
                },
            )
        };
        Script {
            instructions: vec![
                ins(
                    0,
                    Op::Sub {
                        id: 4,
                        extra: 1,
                        end: 10,
                    },
                ),
                jf(1, 1),
                ins(2, cmd(SPEAKER, vec![Arg::Text(text(" "))])),
                ins(3, cmd(TEXT, vec![Arg::Text(text("{effect 10}{font 10}"))])),
                jf(4, 12),
                ins(5, cmd(SPEAKER, vec![Arg::Text(text("【美咲】"))])),
                ins(9, Op::Return),
                ins(10, Op::End),
            ],
        }
    }

    fn scene() -> Script {
        Script {
            instructions: vec![
                ins(0, Op::Eval(Expr(vec![Token::Imm(12)]))),
                ins(1, Op::Store(w16())),
                ins(2, Op::Gosub(4)),
                ins(3, cmd(TEXT, vec![Arg::Text(text("{name 1}さん！"))])),
                ins(
                    4,
                    Op::Set {
                        var: w16(),
                        value: true,
                    },
                ),
                ins(5, Op::Gosub(4)),
                ins(6, cmd(TEXT, vec![Arg::Text(text("……"))])),
                ins(
                    7,
                    cmd(
                        CHOICE_ADD,
                        vec![
                            Arg::Value(Value::Imm(0)),
                            Arg::Value(Value::Imm(0)),
                            Arg::Text(text("戻る")),
                        ],
                    ),
                ),
                ins(8, Op::End),
            ],
        }
    }

    #[test]
    fn finds_texts_and_speakers() {
        let define = define();
        let speakers = Speakers::from_scripts([&define]);
        assert_eq!(speakers.names.len(), 2);

        let defs = analyze(&define, &speakers);
        assert_eq!(defs.len(), 1, "blank and code-only texts are skipped");
        assert_eq!((defs[0].offset, defs[0].role), (5, Role::Speaker));

        let entries = analyze(&scene(), &speakers);
        let got: Vec<_> = entries
            .iter()
            .map(|e| (e.offset, e.role, e.speaker.as_ref().map(Text::markup)))
            .collect();
        assert_eq!(
            got,
            [
                (3, Role::Dialogue, Some("【美咲】".to_string())),
                (6, Role::Dialogue, None),
                (7, Role::Choice, None),
            ]
        );

        let catalog = export("SCENE.OBJ", &scene(), &speakers, "es");
        let m = &catalog.messages[0];
        assert_eq!(m.context.as_deref(), Some("scene:000003"));
        assert_eq!(m.id, "{name 1}さん！");
        assert_eq!(m.extracted_comments, ["dialogue", "speaker: 【美咲】"]);
    }

    #[test]
    fn applies_and_checks_translations() {
        let mut catalog = export("SCENE.OBJ", &scene(), &Speakers::default(), "es");
        catalog.messages[0].string = "¡{name 1}!".into();
        catalog.messages[1].string = "Hola {nombre}".into();
        catalog.messages[2].id = "otro".into();
        catalog.messages[2].string = "Volver".into();
        let mut extra = catalog.messages[0].clone();
        extra.context = Some("scene:000006x".into());
        catalog.messages.push(extra);

        let mut translation = Translation::new();
        let issues = translation.add_catalog("scene.po", &catalog);
        assert!(matches!(issues.as_slice(), [Issue::BadContext { .. }]));

        let mut script = scene();
        let (progress, issues) = translation.apply("scene.obj", &mut script);
        assert_eq!(
            progress,
            Progress {
                total: 3,
                translated: 1
            }
        );
        assert!(matches!(issues[0], Issue::Markup { offset: 6, .. }));
        assert!(matches!(issues[1], Issue::Stale { offset: 7, .. }));
        assert_eq!(
            command_text(&script.instructions[3].op, TEXT)
                .unwrap()
                .markup(),
            "¡{name 1}!"
        );

        let mut lost = Translation::new();
        catalog.messages[0].string = "Hola".into();
        lost.add_catalog("scene.po", &catalog);
        let (_, issues) = lost.apply("scene.obj", &mut scene());
        assert!(matches!(issues[0], Issue::Placeholders { offset: 3, .. }));
        assert_eq!(
            lost.unknown_scripts(["OTHER.OBJ"]),
            [Issue::UnknownScript {
                script: "scene".into()
            }]
        );
        assert!(matches!(
            text("a\\{b").0.as_slice(),
            [
                TextPart::Char('a'),
                TextPart::Char('{'),
                TextPart::Char('b')
            ]
        ));
    }
}
