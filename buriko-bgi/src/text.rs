//! The text of the scripts, and translations as PO files.
//!
//! The texts of a script are its messages, the names of their speakers and
//! the choices. A few lines are said by several characters at once: their
//! texts and names count as messages and names too. Any other string with
//! characters that are not ASCII is given as well; those in ASCII are names
//! of files.
//!
//! Each is one PO message: its context is `<script>:<string>`
//! (`tos00010:52`), the number of the string among those the script pushes
//! ([`Script::pushes`]), and its `msgid` is the original text, so stale
//! translations are detected ([`Translation::apply`]). A speaker's name is
//! one message for all its lines in the script, with the first one as
//! context.
//!
//! A translation is written as Shift-JIS (code page 932), through a
//! character map first if one is given ([`CharMap`]). It may have any
//! length.
//!
//! Messages may hold `<R reading>word</R>`, a reading over a word, and end
//! in `&`. [`Translation::apply`] reports a translation with broken marks.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::path::Path;

pub use vntools_po::charmap::CharMap;
use vntools_po::charmap::encode_sjis;
use vntools_po::txt::unescape;
use vntools_po::{Catalog, Message};

use crate::script::{FUNCTION, MESSAGE, PUSH, PUSH_STRING, Script, decode_text};

/// Before a choice's text goes on the stack of choices.
const STORE: u32 = 0x09;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextKind {
    Message,
    /// The name of a speaker.
    Name,
    Choice,
    /// Another string that is not ASCII.
    Other,
}

/// One text of a script.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextEntry {
    /// The numbers of the strings that have it, in order: one, or several
    /// for a name.
    pub numbers: Vec<usize>,
    pub kind: TextKind,
    /// Decoded from Shift-JIS.
    pub text: String,
    /// For a message: the name shown with it.
    pub speaker: Option<String>,
    /// For a message: the voice played before it.
    pub voice: Option<String>,
}

/// Every text of a script, by its first string.
pub fn entries(script: &Script) -> Vec<TextEntry> {
    let instructions = script.instructions();
    let mut entries: Vec<TextEntry> = Vec::new();
    let mut names: HashMap<&[u8], usize> = HashMap::new();
    let (mut speaker, mut voice) = (None, None);
    let mut function: &[u8] = b"";
    let mut number = 0;
    for (i, instruction) in instructions.iter().enumerate() {
        let Some(offset) = instruction.string() else {
            continue;
        };
        let text = script.string(offset);
        if instruction.operation == FUNCTION {
            function = text;
        }
        if instruction.operation != PUSH_STRING {
            continue;
        }
        let this = number;
        number += 1;

        let next = |n: usize| instructions.get(i + n);
        let is = |n: usize, operation| next(n).is_some_and(|i| i.operation == operation);
        let together = function == b"PrintMultiMessage";
        let kind = if is(1, MESSAGE) {
            TextKind::Message
        } else if is(1, PUSH_STRING) && is(2, MESSAGE) {
            TextKind::Name
        } else if text.is_ascii() || text.iter().any(|&b| b < 0x20) {
            if function == b"Voice" {
                voice = Some(decode_text(text));
            }
            continue;
        } else if next(1).is_some_and(|i| i.operation == STORE && i.operands() == [2]) {
            TextKind::Choice
        } else if together && is(1, PUSH_STRING) {
            TextKind::Message
        } else if together && is(1, PUSH) {
            TextKind::Name
        } else {
            TextKind::Other
        };
        if text.is_empty() {
            continue;
        }
        let mut entry = TextEntry {
            numbers: vec![this],
            kind,
            text: decode_text(text),
            speaker: None,
            voice: None,
        };
        match kind {
            TextKind::Name => {
                if !together {
                    speaker = Some(entry.text.clone());
                }
                if let Some(&index) = names.get(text) {
                    entries[index].numbers.push(this);
                    continue;
                }
                names.insert(text, entries.len());
            }
            TextKind::Message if together => {
                // Its name is the string after it.
                let name = next(1).and_then(|i| i.string());
                entry.speaker = name.map(|name| decode_text(script.string(name)));
            }
            TextKind::Message => {
                entry.speaker = speaker.take();
                entry.voice = voice.take();
            }
            TextKind::Choice | TextKind::Other => {}
        }
        entries.push(entry);
    }
    entries
}

/// What is wrong with the marks of a translation.
fn broken_marks(original: &str, text: &str) -> Option<&'static str> {
    if original.ends_with('&') != text.ends_with('&') {
        return Some(if original.ends_with('&') {
            "the & at the end is missing"
        } else {
            "ends in &, which the original does not"
        });
    }
    let mut rest = text;
    while let Some(at) = rest.find("<R ").into_iter().chain(rest.find("</R>")).min() {
        let inside = rest[at..]
            .strip_prefix("<R ")
            .and_then(|rest| rest.split_once('>'))
            .and_then(|(_, rest)| rest.split_once("</R>"))
            .filter(|(word, _)| !word.contains("<R "));
        match inside {
            Some((_, after)) => rest = after,
            None => return Some("a reading is not <R reading>word</R>"),
        }
    }
    None
}

/// Why a translation cannot be written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EncodeError {
    /// Characters Shift-JIS lacks (after the character map).
    Unmappable(String),
    /// A NUL, which would end the text, or another control character.
    Control(char),
    /// Only spaces, in a choice.
    Blank,
}

impl fmt::Display for EncodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unmappable(chars) => write!(f, "Shift-JIS has no {chars:?}"),
            Self::Control(c) => write!(f, "holds a control character, {c:?}"),
            Self::Blank => f.write_str("a choice cannot be empty"),
        }
    }
}

/// A translation as Shift-JIS, and whether the character map changed it.
/// Line breaks are the only control characters it may have.
pub fn encode(text: &str, charmap: Option<&CharMap>) -> Result<(Vec<u8>, bool), EncodeError> {
    let (text, replaced) = match charmap {
        Some(map) => map.apply(text),
        None => (text.to_owned(), Vec::new()),
    };
    if let Some(c) = text.chars().find(|c| c.is_ascii_control() && *c != '\n') {
        return Err(EncodeError::Control(c));
    }
    if let Some(bytes) = encode_sjis(&text) {
        return Ok((bytes, !replaced.is_empty()));
    }
    let mut missing = String::new();
    for c in text.chars() {
        if encode_sjis(c.encode_utf8(&mut [0; 4])).is_none() && !missing.contains(c) {
            missing.push(c);
        }
    }
    Err(EncodeError::Unmappable(missing))
}

/// A text as the translator writes it.
fn shown(text: &str, charmap: Option<&CharMap>) -> String {
    match charmap {
        Some(map) => map.reverse(text),
        None => text.to_owned(),
    }
}

fn context(member: &str, entry: &TextEntry) -> String {
    format!("{member}:{}", entry.numbers[0])
}

/// Builds the PO catalog of a script, with empty translations. With a
/// character map, the text shows the originals of its replacements.
/// `language` goes to the `Language` header (may be empty).
pub fn export(member: &str, script: &Script, language: &str, charmap: Option<&CharMap>) -> Catalog {
    let mut catalog = Catalog {
        header_comments: vec![format!("Text of {member}, extracted by vntools.")],
        ..Catalog::default()
    };
    for (field, value) in [
        ("Project-Id-Version", member),
        ("MIME-Version", "1.0"),
        ("Content-Type", "text/plain; charset=UTF-8"),
        ("Content-Transfer-Encoding", "8bit"),
        ("Language", language),
        ("X-Generator", "vntools"),
    ] {
        catalog.set_header_field(field, value);
    }
    for entry in entries(script) {
        let mut comments = Vec::new();
        match entry.kind {
            TextKind::Message => {}
            TextKind::Name => {
                comments.push(format!("speaker's name, in {} lines", entry.numbers.len()))
            }
            TextKind::Choice => comments.push("choice".to_owned()),
            TextKind::Other => comments.push("other text".to_owned()),
        }
        if let Some(speaker) = &entry.speaker {
            comments.push(format!("spoken by {}", shown(speaker, charmap)));
        }
        if let Some(voice) = &entry.voice {
            comments.push(format!("voice: {voice}"));
        }
        catalog.messages.push(Message {
            context: Some(context(member, &entry)),
            id: shown(&entry.text, charmap),
            extracted_comments: comments,
            ..Message::default()
        });
    }
    catalog
}

/// The script and string of a message exported by [`export`].
fn message_key(message: &Message) -> Option<(&str, usize)> {
    let (member, number) = message.context.as_deref()?.rsplit_once(':')?;
    (!member.is_empty()).then_some((member, number.parse().ok()?))
}

/// Adds to each message, as a comment, the text that another version of the
/// script has in the same place. Refuses a script with another number of
/// strings, as they would not match.
pub fn add_reference(
    catalog: &mut Catalog,
    script: &Script,
    reference: &Script,
) -> Result<(), String> {
    let (ours, theirs) = (script.pushes().len(), reference.pushes());
    if ours != theirs.len() {
        return Err(format!(
            "the reference has {} strings and the script {ours}; not used",
            theirs.len()
        ));
    }
    for message in &mut catalog.messages {
        let offset = message_key(message)
            .and_then(|(_, number)| theirs.get(number))
            .and_then(|&index| reference.instructions()[index].string());
        if let Some(offset) = offset {
            let text = decode_text(reference.string(offset)).replace(['\r', '\n'], " ");
            message
                .extracted_comments
                .push(format!("reference: {text}"));
        }
    }
    Ok(())
}

/// Reads a text file of the Python VNTools' BGI Tools, `STRING|TEXT` per
/// line with `\n`, `\r` and `\\` escaped. Blank lines and comments (`#`)
/// are skipped. Returns the texts, a later line winning, and warnings for
/// lines that could not be read.
pub fn read_txt(text: &str) -> (BTreeMap<usize, String>, Vec<String>) {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut texts = BTreeMap::new();
    let mut warnings = Vec::new();
    for (n, line) in text.lines().enumerate() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parsed = line
            .split_once('|')
            .and_then(|(number, text)| Some((number.trim().parse().ok()?, unescape(text))));
        match parsed {
            Some((number, text)) => {
                texts.insert(number, text);
            }
            None => warnings.push(format!("line {}: not STRING|TEXT", n + 1)),
        }
    }
    (texts, warnings)
}

/// Fills the catalog that [`export`] gave for `script`, with the same
/// `charmap`, with the texts of a Python text file. One equal to the
/// original stays untranslated. A name takes the first translation of its
/// lines. Returns warnings for what cannot be kept.
pub fn fill_from_txt(
    catalog: &mut Catalog,
    script: &Script,
    mut texts: BTreeMap<usize, String>,
    charmap: Option<&CharMap>,
) -> Vec<String> {
    let mut warnings = Vec::new();
    for (message, entry) in catalog.messages.iter_mut().zip(entries(script)) {
        for number in &entry.numbers {
            let Some(text) = texts.remove(number) else {
                continue;
            };
            if text == message.id || shown(&text, charmap) == message.id {
                continue;
            }
            if text.is_empty() {
                warnings.push(format!("{number}: empty; the original is kept"));
            } else if message.string.is_empty() {
                message.string = text;
            } else if message.string != text {
                warnings.push(format!(
                    "{number}: {} is {text:?} here and {:?} before, which is used",
                    message.id, message.string
                ));
            }
        }
    }
    let unknown = texts.keys();
    warnings.extend(unknown.map(|number| format!("{number}: not a text of the script")));
    warnings
}

/// A problem found in a translation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Issue {
    /// A PO file could not be read or parsed.
    File { file: String, error: String },
    /// A message whose context is not one [`export`] writes.
    BadContext { file: String, context: String },
    /// A translation for a script that is not there.
    UnknownMember { member: String },
    /// A translation for a string that is no text, or not a name's first
    /// one.
    UnknownEntry { context: String },
    /// The original text changed: the translation was made for another
    /// version. It is not applied.
    Stale {
        context: String,
        expected: String,
        found: String,
    },
    /// The translation cannot be written. It is not applied.
    Encoding { context: String, error: EncodeError },
    /// Its marks are not as they should be. It is applied.
    Marks {
        context: String,
        problem: &'static str,
    },
}

impl fmt::Display for Issue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File { file, error } => write!(f, "{file}: {error}"),
            Self::BadContext { file, context } => {
                write!(f, "{file}: context {context:?} is not <script>:<string>")
            }
            Self::UnknownMember { member } => write!(f, "{member}: no such script"),
            Self::UnknownEntry { context } => write!(f, "{context}: not a text of the script"),
            Self::Stale {
                context,
                expected,
                found,
            } => write!(
                f,
                "{context}: original changed (translated {expected:?}, game has {found:?}); skipped"
            ),
            Self::Encoding { context, error } => write!(f, "{context}: {error}; skipped"),
            Self::Marks { context, problem } => write!(f, "{context}: {problem}"),
        }
    }
}

/// What applying a translation did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    /// Texts of the script.
    pub total: usize,
    /// Texts with a translation that was applied.
    pub translated: usize,
    /// Of those, texts with characters the map replaced.
    pub replaced: usize,
}

impl std::ops::AddAssign for Progress {
    fn add_assign(&mut self, other: Self) {
        self.total += other.total;
        self.translated += other.translated;
        self.replaced += other.replaced;
    }
}

/// A script with its translation written in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Applied {
    pub script: Script,
    pub progress: Progress,
    pub issues: Vec<Issue>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Translated {
    /// The original the translation was made from (`msgid`).
    source: String,
    text: String,
}

/// Translations by script and string.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Translation {
    members: BTreeMap<String, BTreeMap<usize, Translated>>,
}

impl Translation {
    /// Adds the translated messages of a catalog. Untranslated and fuzzy
    /// messages are skipped. `file` names the catalog in issues.
    pub fn add_catalog(&mut self, file: &str, catalog: &Catalog) -> Vec<Issue> {
        let mut issues = Vec::new();
        for message in &catalog.messages {
            let Some((member, number)) = message_key(message) else {
                issues.push(Issue::BadContext {
                    file: file.to_owned(),
                    context: message.context.clone().unwrap_or_default(),
                });
                continue;
            };
            if message.is_translated() {
                let translated = Translated {
                    source: message.id.clone(),
                    text: message.string.clone(),
                };
                let texts = self.members.entry(member.to_owned()).or_default();
                texts.insert(number, translated);
            }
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

    /// Issues for translated scripts that are not among `members`.
    pub fn unknown_members<'a>(&self, members: impl IntoIterator<Item = &'a str>) -> Vec<Issue> {
        let known: Vec<&str> = members.into_iter().collect();
        self.members
            .keys()
            .filter(|member| !known.contains(&member.as_str()))
            .map(|member| Issue::UnknownMember {
                member: member.clone(),
            })
            .collect()
    }

    /// A script with its translations written in. Stale or unwritable ones
    /// are skipped and reported; those with broken marks are applied and
    /// reported. A translation equal to the original changes nothing.
    pub fn apply(&self, member: &str, script: &Script, charmap: Option<&CharMap>) -> Applied {
        let entries = entries(script);
        let mut progress = Progress {
            total: entries.len(),
            ..Progress::default()
        };
        let mut issues = Vec::new();
        let mut strings = BTreeMap::new();
        let by_number: HashMap<usize, &TextEntry> = entries
            .iter()
            .map(|entry| (entry.numbers[0], entry))
            .collect();
        for (number, translated) in self.members.get(member).into_iter().flatten() {
            let Some(entry) = by_number.get(number) else {
                let context = format!("{member}:{number}");
                issues.push(Issue::UnknownEntry { context });
                continue;
            };
            let context = context(member, entry);
            let source = shown(&entry.text, charmap);
            if source != translated.source {
                issues.push(Issue::Stale {
                    context,
                    expected: translated.source.clone(),
                    found: source,
                });
                continue;
            }
            if translated.text == source || translated.text == entry.text {
                progress.translated += 1;
                continue;
            }
            let encoded = if entry.kind == TextKind::Choice && translated.text.trim().is_empty() {
                Err(EncodeError::Blank)
            } else {
                encode(&translated.text, charmap)
            };
            let (bytes, replaced) = match encoded {
                Ok(encoded) => encoded,
                Err(error) => {
                    issues.push(Issue::Encoding { context, error });
                    continue;
                }
            };
            if let Some(problem) = broken_marks(&source, &translated.text) {
                issues.push(Issue::Marks { context, problem });
            }
            progress.translated += 1;
            progress.replaced += usize::from(replaced);
            strings.extend(entry.numbers.iter().map(|&number| (number, bytes.clone())));
        }
        Applied {
            script: script.with_strings(&strings),
            progress,
            issues,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::script::build;

    fn sample() -> Script {
        let data = build(&[
            (FUNCTION, &[Err("Voice")]),
            (PUSH_STRING, &[Err("tos0001")]),
            (FUNCTION, &[Err("PrintMessage")]),
            (PUSH_STRING, &[Err("筧")]),
            (PUSH_STRING, &[Err("「はい」")]),
            (MESSAGE, &[]),
            (PUSH_STRING, &[Err("Narration ＡＢ&")]),
            (MESSAGE, &[]),
            (PUSH_STRING, &[Err("筧")]),
            (PUSH_STRING, &[Err("<R よ>読</R>む")]),
            (MESSAGE, &[]),
            (PUSH_STRING, &[Err("選ぶ")]),
            (STORE, &[Ok(2)]),
            (PUSH_STRING, &[Err("file")]),
            (STORE, &[Ok(2)]),
            (FUNCTION, &[Err("PrintMultiMessage")]),
            (PUSH_STRING, &[Err("「は？」")]),
            (PUSH_STRING, &[Err("鈴木")]),
            (PUSH, &[Ok(0)]),
            (FUNCTION, &[Err("Title")]),
            (PUSH_STRING, &[Err("題")]),
        ]);
        Script::parse(&data).unwrap()
    }

    fn translate(script: &Script, pairs: &[(&str, &str, &str)]) -> Applied {
        let message = |(context, id, string): &(&str, &str, &str)| Message {
            context: Some((*context).to_owned()),
            id: (*id).to_owned(),
            string: (*string).to_owned(),
            ..Message::default()
        };
        let catalog = Catalog {
            messages: pairs.iter().map(message).collect(),
            ..Catalog::default()
        };
        let mut translation = Translation::default();
        assert_eq!(translation.add_catalog("a.po", &catalog), []);
        let charmap = CharMap::parse("á=ｱ\n").unwrap();
        translation.apply("a", script, Some(&charmap))
    }

    #[test]
    fn texts_have_their_kind_speaker_and_voice() {
        let found: Vec<_> = entries(&sample())
            .into_iter()
            .map(|e| (e.numbers, e.kind, e.text, e.speaker, e.voice))
            .collect();
        let entry = |numbers: &[usize], kind, text: &str, speaker: &str, voice: &str| {
            let some = |s: &str| (!s.is_empty()).then(|| s.to_owned());
            (
                numbers.to_vec(),
                kind,
                text.to_owned(),
                some(speaker),
                some(voice),
            )
        };
        use TextKind::*;
        assert_eq!(
            found,
            [
                entry(&[1, 4], Name, "筧", "", ""),
                entry(&[2], Message, "「はい」", "筧", "tos0001"),
                entry(&[3], Message, "Narration ＡＢ&", "", ""),
                entry(&[5], Message, "<R よ>読</R>む", "筧", ""),
                entry(&[6], Choice, "選ぶ", "", ""),
                entry(&[8], Message, "「は？」", "鈴木", ""),
                entry(&[9], Name, "鈴木", "", ""),
                entry(&[10], Other, "題", "", ""),
            ]
        );
    }

    #[test]
    fn translations_are_written_to_every_line() {
        let script = sample();
        let applied = translate(
            &script,
            &[
                ("a:1", "筧", "Kakei"),
                ("a:2", "「はい」", "Sí"),
                ("a:3", "Narration ＡＢ&", "Allá"),
                ("a:4", "筧", "Kakei"),
                ("a:5", "<R よ>読</R>む", "<R a>b"),
                ("a:6", "選ぶ", " "),
                ("a:8", "old", "new"),
                ("a:10", "題", "Title"),
            ],
        );
        let issues: Vec<String> = applied.issues.iter().map(Issue::to_string).collect();
        assert_eq!(
            issues,
            [
                "a:2: Shift-JIS has no \"í\"; skipped",
                "a:3: the & at the end is missing",
                "a:4: not a text of the script",
                "a:5: a reading is not <R reading>word</R>",
                "a:6: a choice cannot be empty; skipped",
                "a:8: original changed (translated \"old\", game has \"「は？」\"); skipped",
            ]
        );
        assert_eq!(
            applied.progress,
            Progress {
                total: 8,
                translated: 4,
                replaced: 1
            }
        );
        let new = applied.script;
        assert_eq!(Script::parse(new.as_bytes()).unwrap(), new);
        let strings: Vec<String> = (new.pushes().iter())
            .map(|&i| decode_text(new.string(new.instructions()[i].string().unwrap())))
            .collect();
        assert_eq!(strings[1], "Kakei");
        assert_eq!(strings[4], "Kakei");
        assert_eq!(strings[3], "Allｱ");
        assert_eq!(strings[10], "Title");
        assert_eq!(translate(&script, &[("a:1", "筧", "筧")]).script, script);
    }

    #[test]
    fn marks() {
        assert_eq!(broken_marks("a", "<R x>y</R>, <R z>w</R>"), None);
        for bad in ["<R x", "x</R>", "<R x>y<R z>w</R>"] {
            assert!(broken_marks("a", bad).is_some(), "{bad}");
        }
        assert!(broken_marks("a", "b&").is_some());
    }

    #[test]
    fn python_text_files_fill_the_catalog() {
        let script = sample();
        let (texts, mut warnings) = read_txt(
            "# voice: tos0001\n0001|Kakei\n0002|a\\nb\n0003|Narration ＡＢ&\n0004|Kyou\n0005|\n0099|x\nbad\n",
        );
        let mut catalog = export("a", &script, "es", None);
        warnings.extend(fill_from_txt(&mut catalog, &script, texts, None));
        assert_eq!(
            warnings,
            [
                "line 8: not STRING|TEXT",
                "4: 筧 is \"Kyou\" here and \"Kakei\" before, which is used",
                "5: empty; the original is kept",
                "99: not a text of the script",
            ]
        );
        let translated = catalog.messages.iter().filter(|m| m.is_translated());
        let strings: Vec<&str> = translated.map(|m| &m.string[..]).collect();
        assert_eq!(strings, ["Kakei", "a\nb"]);
    }

    #[test]
    fn a_reference_is_added_as_comments() {
        let script = sample();
        let other = translate(&script, &[("a:6", "選ぶ", "Choose")]).script;
        let mut catalog = export("a", &script, "", None);
        add_reference(&mut catalog, &script, &other).unwrap();
        assert_eq!(
            catalog.messages[4].extracted_comments,
            ["choice", "reference: Choose"]
        );
        let short = Script::parse(&build(&[(PUSH_STRING, &[Err("x")])])).unwrap();
        assert!(add_reference(&mut catalog, &script, &short).is_err());
    }
}
