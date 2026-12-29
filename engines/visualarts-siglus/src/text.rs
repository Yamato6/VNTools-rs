//! The text of the scenes, and translations as PO files.
//!
//! The texts of a scene are its messages, the names of their speakers, and
//! the strings that it gives to commands: choices, titles, messages on a
//! telephone, but also words that the scene only compares. Those in ASCII
//! without spaces (`cg_mr01_0101`), the names of scenes and the marks of a
//! state (`【Marika】_st_0108`) are not text, and neither are empty strings,
//! which patches leave where a message took several.
//!
//! Each is one PO message: its context is `<scene>:<string>`
//! (`a共通_0531:24`), the number of the string in the scene, and its `msgid`
//! is the original text, so stale translations are detected
//! ([`Translation::apply`]). A speaker's name is one message for all its
//! lines in the scene, with the first one as context.
//!
//! A translation may have any length and any character that the game's font
//! has. A character map ([`CharMap`]) can replace those of a patched font.
//!
//! Texts may hold `％Ａ` and `％Ｂ`, which the game changes to the family and
//! given name of the main character, and `#N`, a line break in the messages
//! on a telephone, which start with the sender (`【Marika】`).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::path::Path;

pub use vntools_po::charmap::CharMap;
use vntools_po::txt::unescape;
use vntools_po::{Catalog, Message};

use crate::scene::{EQUAL, INTEGER, NOT_EQUAL, Operation, Scene};

/// A voice is played by the number of its archive times this, plus its
/// number there.
const VOICES_PER_ARCHIVE: i32 = 100_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextKind {
    Message,
    /// The name of a speaker.
    Name,
    /// A string given to a command.
    Other,
    /// One that the scene compares with a value, such as a day of the week.
    Compared,
}

/// One text of a scene.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextEntry {
    /// The numbers of the strings that have it, in the order of the scene:
    /// one, or several for a name.
    pub numbers: Vec<usize>,
    pub kind: TextKind,
    pub text: String,
    /// For a message: the name shown with it.
    pub speaker: Option<String>,
    /// For a message: the voice played with it, `z0605_00026` for number 26
    /// of `koe/z0605.ovk`.
    pub voice: Option<String>,
}

/// What a scene's text is told from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Game {
    /// The names of all the scenes, which are given to commands too.
    pub scenes: HashSet<String>,
    /// The numbers of the voices in each archive. Without any, every number
    /// that could be a voice is taken for one.
    pub voices: HashMap<i32, HashSet<i32>>,
}

impl Game {
    fn is_voice(&self, value: i32) -> bool {
        let (archive, number) = (value / VOICES_PER_ARCHIVE, value % VOICES_PER_ARCHIVE);
        let is_there = |numbers: &HashSet<i32>| numbers.contains(&number);
        value >= VOICES_PER_ARCHIVE
            && (self.voices.is_empty() || self.voices.get(&archive).is_some_and(is_there))
    }

    /// Whether a string given to a command is not text.
    fn is_identifier(&self, text: &str) -> bool {
        let is_mark = text.rsplit_once("_st_").is_some_and(|(_, number)| {
            !number.is_empty() && number.chars().all(|c| c.is_ascii_digit())
        });
        // `SR` or `Sora` may be shown, `sora` or `SR01` are files.
        let is_token = text.chars().all(|c| c.is_ascii_graphic())
            && !(text.chars().all(|c| c.is_ascii_alphabetic())
                && text.chars().any(|c| c.is_ascii_uppercase()));
        is_mark || is_token || self.scenes.contains(text)
    }
}

/// Every text of a scene, in the order that it uses them.
pub fn entries(scene: &Scene, game: &Game) -> Vec<TextEntry> {
    let mut entries: Vec<TextEntry> = Vec::new();
    let mut seen = HashSet::new();
    let mut names: HashMap<String, usize> = HashMap::new();
    let mut add = |number: usize, kind, speaker, voice| {
        let text = scene.string(number).unwrap_or_default();
        if text.trim().is_empty() || !seen.insert(number) {
            return;
        }
        if kind == TextKind::Name {
            if let Some(&index) = names.get(&text) {
                entries[index].numbers.push(number);
                return;
            }
            names.insert(text.clone(), entries.len());
        }
        entries.push(TextEntry {
            numbers: vec![number],
            kind,
            text,
            speaker,
            voice,
        });
    };
    let (mut speaker, mut voice) = (None, None);
    // The strings given since the last command, and whether they are compared.
    let mut pushed: Vec<(usize, bool)> = Vec::new();
    let instructions = scene.instructions();
    for (i, instruction) in instructions.iter().enumerate() {
        match instruction.operation {
            Operation::Push { form, value } => {
                let string = instruction.string();
                if let Some(number) = string.filter(|&n| n < scene.string_count()) {
                    let next = instructions.get(i + 1).map(|next| &next.operation);
                    let compared = matches!(
                        next,
                        Some(Operation::Operate2 {
                            operator: EQUAL | NOT_EQUAL,
                            ..
                        })
                    );
                    pushed.push((number, compared));
                } else if form == INTEGER && game.is_voice(value) {
                    voice = Some(value);
                }
            }
            Operation::Name => {
                if let Some((number, _)) = pushed.pop() {
                    speaker = scene.string(number).filter(|name| !name.trim().is_empty());
                    add(number, TextKind::Name, None, None);
                }
                pushed.clear();
            }
            Operation::Text(_) => {
                if let Some((number, _)) = pushed.pop() {
                    let voice = voice.take().map(|voice| {
                        let archive = voice / VOICES_PER_ARCHIVE;
                        format!("z{archive:04}_{:05}", voice % VOICES_PER_ARCHIVE)
                    });
                    add(number, TextKind::Message, speaker.take(), voice);
                }
                pushed.clear();
            }
            Operation::Command { .. }
            | Operation::Gosub(..)
            | Operation::GosubString(..)
            | Operation::Return(_)
            | Operation::Assign { .. } => {
                for (number, compared) in pushed.drain(..) {
                    let text = scene.string(number).unwrap_or_default();
                    if !game.is_identifier(&text) {
                        let kind = if compared {
                            TextKind::Compared
                        } else {
                            TextKind::Other
                        };
                        add(number, kind, None, None);
                    }
                }
            }
            _ => {}
        }
    }
    entries
}

/// Why a translation cannot be written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EncodeError {
    /// A control character that no text has.
    Control(char),
}

impl fmt::Display for EncodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Control(c) => write!(f, "holds a control character, {c:?}"),
        }
    }
}

/// A translation as the game gets it, and whether the character map changed
/// it.
pub fn encode(text: &str, charmap: Option<&CharMap>) -> Result<(String, bool), EncodeError> {
    let (text, replaced) = match charmap {
        Some(map) => map.apply(text),
        None => (text.to_owned(), Vec::new()),
    };
    // The game's texts have these three.
    let is_bad = |c: &char| c.is_ascii_control() && !matches!(c, '\n' | '\r' | '\t');
    match text.chars().find(is_bad) {
        Some(c) => Err(EncodeError::Control(c)),
        None => Ok((text, !replaced.is_empty())),
    }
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

/// Builds the PO catalog of a scene from its [`entries`], with empty
/// translations. With a character map, the text shows the originals of its
/// replacements. `language` goes to the `Language` header (may be empty).
pub fn export(
    member: &str,
    entries: &[TextEntry],
    language: &str,
    charmap: Option<&CharMap>,
) -> Catalog {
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
    for entry in entries {
        let mut comments = Vec::new();
        match entry.kind {
            TextKind::Message => {}
            TextKind::Name => {
                comments.push(format!("speaker's name, in {} lines", entry.numbers.len()));
            }
            TextKind::Other => comments.push("other text".to_owned()),
            TextKind::Compared => comments.push(
                "compared by the scene: translate it only together with the texts it is compared to"
                    .to_owned(),
            ),
        }
        if let Some(speaker) = &entry.speaker {
            comments.push(format!("spoken by {}", shown(speaker, charmap)));
        }
        if let Some(voice) = &entry.voice {
            comments.push(format!("voice: {voice}"));
        }
        catalog.messages.push(Message {
            context: Some(context(member, entry)),
            id: shown(&entry.text, charmap),
            extracted_comments: comments,
            ..Message::default()
        });
    }
    catalog
}

/// The scene and string of a message exported by [`export`].
fn message_key(message: &Message) -> Option<(&str, usize)> {
    let (member, number) = message.context.as_deref()?.rsplit_once(':')?;
    (!member.is_empty()).then_some((member, number.parse().ok()?))
}

/// Adds to each message, as a comment, the text that another version of the
/// scene has in the same place, if it is not the same. Refuses a scene with
/// another number of strings, as they would not match.
pub fn add_reference(
    catalog: &mut Catalog,
    scene: &Scene,
    reference: &Scene,
) -> Result<(), String> {
    let (ours, theirs) = (scene.string_count(), reference.string_count());
    if ours != theirs {
        return Err(format!(
            "the reference has {theirs} strings and the scene {ours}; not used"
        ));
    }
    for message in &mut catalog.messages {
        let Some((_, number)) = message_key(message) else {
            continue;
        };
        let text = reference.string(number);
        if let Some(text) = text.filter(|text| scene.string(number).as_ref() != Some(text)) {
            let text = text.replace(['\r', '\n'], " ");
            let comment = format!("reference: {}", text.trim_end());
            message.extracted_comments.push(comment);
        }
    }
    Ok(())
}

/// Reads a text file of the Python VNTools' Siglus Tools, `STRING|TEXT` per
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

/// Fills the catalog that [`export`] gave for these `entries` of `scene`,
/// with the same `charmap`, with the texts of a Python text file. One equal
/// to the original stays untranslated. A name takes the first translation of
/// its lines. Returns warnings for what cannot be kept.
pub fn fill_from_txt(
    catalog: &mut Catalog,
    scene: &Scene,
    entries: &[TextEntry],
    mut texts: BTreeMap<usize, String>,
    charmap: Option<&CharMap>,
) -> Vec<String> {
    let mut warnings = Vec::new();
    for (message, entry) in catalog.messages.iter_mut().zip(entries) {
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
    for (number, text) in texts {
        match scene.string(number) {
            // The Python tool lists empty strings too.
            Some(original) if original == text => {}
            Some(original) if original.trim().is_empty() => {
                warnings.push(format!("{number}: the original is empty; not imported"));
            }
            _ => warnings.push(format!("{number}: not a text of the scene")),
        }
    }
    warnings
}

/// A problem found in a translation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Issue {
    /// A PO file could not be read or parsed.
    File { file: String, error: String },
    /// A message whose context is not one [`export`] writes.
    BadContext { file: String, context: String },
    /// A translation for a scene that is not there.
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
}

impl fmt::Display for Issue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File { file, error } => write!(f, "{file}: {error}"),
            Self::BadContext { file, context } => {
                write!(f, "{file}: context {context:?} is not <scene>:<string>")
            }
            Self::UnknownMember { member } => write!(f, "{member}: no such scene"),
            Self::UnknownEntry { context } => write!(f, "{context}: not a text of the scene"),
            Self::Stale {
                context,
                expected,
                found,
            } => write!(
                f,
                "{context}: original changed (translated {expected:?}, game has {found:?}); skipped"
            ),
            Self::Encoding { context, error } => write!(f, "{context}: {error}; skipped"),
        }
    }
}

/// What applying a translation did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    /// Texts of the scene.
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

/// A scene with its translation written in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Applied {
    pub scene: Scene,
    pub progress: Progress,
    pub issues: Vec<Issue>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Translated {
    /// The original the translation was made from (`msgid`).
    source: String,
    text: String,
}

/// Translations by scene and string.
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

    /// Issues for translated scenes that are not among `members`.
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

    /// A scene with its translations written in, given its [`entries`].
    /// Stale or unwritable ones are skipped and reported. A translation equal
    /// to the original changes nothing.
    pub fn apply(
        &self,
        member: &str,
        scene: &Scene,
        entries: &[TextEntry],
        charmap: Option<&CharMap>,
    ) -> Applied {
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
            let (text, replaced) = match encode(&translated.text, charmap) {
                Ok(encoded) => encoded,
                Err(error) => {
                    issues.push(Issue::Encoding { context, error });
                    continue;
                }
            };
            progress.translated += 1;
            progress.replaced += usize::from(replaced);
            strings.extend(entry.numbers.iter().map(|&number| (number, text.clone())));
        }
        Applied {
            scene: scene.with_strings(&strings),
            progress,
            issues,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::build;

    const STRINGS: [&str; 14] = [
        "Sora",
        "「Hi」",
        "It is ％Ｂ.\n\r",
        "Sora",
        "「Bye」",
        "",
        "cg_01",
        "【Marika】_st_0108",
        "Wake up",
        "月",
        "b真里花",
        "SR",
        "wait",
        "never used",
    ];

    fn sample() -> Scene {
        const COMMAND: &[i32] = &[0x30, 0, 0, 0, 0];
        let push = |n: i32| [2, 20, n];
        let voice = |n: i32| [2, 10, n];
        let code: Vec<Vec<i32>> = [
            &push(0)[..],
            &[0x32],
            &voice(60_500_026),
            &voice(99_900_001),
            &push(1),
            &[0x31, 0],
            &push(2),
            &[0x31, 1],
            &push(3),
            &[0x32],
            &push(4),
            &[0x31, 2],
            &push(5),
            &[0x31, 3],
            &push(6),
            &push(7),
            &push(8),
            COMMAND,
            &push(99),
            &push(9),
            // Compared: 0x22 and its operator, as a pop follows.
            &[0x22, 20, 20],
        ]
        .iter()
        .map(|values| values.to_vec())
        .collect();
        let code: Vec<&[i32]> = code.iter().map(Vec::as_slice).collect();
        let first = build(&code, &STRINGS, &[], b"");
        // The operator is a single byte, which `build` does not write.
        let size = u32::from_le_bytes(first[8..12].try_into().unwrap()) as usize;
        let rest = [&push(10)[..], &push(11), &push(12), COMMAND];
        let tail = build(&rest, &STRINGS, &[], b"");
        let tail_size = u32::from_le_bytes(tail[8..12].try_into().unwrap()) as usize;
        let mut code = first[0x84..0x84 + size].to_vec();
        code.push(EQUAL);
        code.extend(&tail[0x84..0x84 + tail_size]);
        // At the end of the file.
        let mut file = first;
        let place = file.len() as u32;
        file[4..8].copy_from_slice(&place.to_le_bytes());
        file[8..12].copy_from_slice(&(code.len() as u32).to_le_bytes());
        file.extend(code);
        Scene::parse(&file).unwrap()
    }

    fn game() -> Game {
        Game {
            scenes: HashSet::from(["b真里花".to_owned()]),
            voices: HashMap::from([(605, HashSet::from([26]))]),
        }
    }

    fn translate(pairs: &[(&str, &str, &str)]) -> Applied {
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
        let scene = sample();
        let entries = entries(&scene, &game());
        translation.apply("a", &scene, &entries, Some(&charmap))
    }

    #[test]
    fn texts_have_their_kind_speaker_and_voice() {
        let found: Vec<_> = entries(&sample(), &game())
            .into_iter()
            .map(|e| (e.numbers, e.kind, e.text, e.speaker, e.voice))
            .collect();
        let entry = |numbers: &[usize], kind, speaker: &str, voice: &str| {
            let some = |s: &str| (!s.is_empty()).then(|| s.to_owned());
            let text = STRINGS[numbers[0]].to_owned();
            (numbers.to_vec(), kind, text, some(speaker), some(voice))
        };
        use TextKind::*;
        assert_eq!(
            found,
            [
                entry(&[0, 3], Name, "", ""),
                entry(&[1], Message, "Sora", "z0605_00026"),
                entry(&[2], Message, "", ""),
                entry(&[4], Message, "Sora", ""),
                entry(&[8], Other, "", ""),
                entry(&[9], Compared, "", ""),
                entry(&[11], Other, "", ""),
            ]
        );
        // Without the archives, any number can be a voice.
        let voice = &entries(&sample(), &Game::default())[1].voice;
        assert_eq!(voice.as_deref(), Some("z0999_00001"));
    }

    #[test]
    fn identifiers() {
        let game = game();
        for text in ["cg_01", "wait", "A1", "(0,", "", "b真里花", "そら_st_1"] {
            assert!(game.is_identifier(text), "{text}");
        }
        for text in ["SR", "Sora", "a b", "月", "そら_st_", "ñ"] {
            assert!(!game.is_identifier(text), "{text}");
        }
    }

    #[test]
    fn translations_are_written_to_every_line() {
        let applied = translate(&[
            ("a:0", "Sora", "Cielo"),
            ("a:1", "「Hi」", "—¡Allá!"),
            ("a:2", "old", "new"),
            ("a:3", "Sora", "Cielo"),
            ("a:4", "「Bye」", "a\u{1}"),
            ("a:8", "Wake up", "Wake up"),
        ]);
        let issues: Vec<String> = applied.issues.iter().map(Issue::to_string).collect();
        assert_eq!(
            issues,
            [
                "a:2: original changed (translated \"old\", game has \"It is ％Ｂ.\\n\\r\"); skipped",
                "a:3: not a text of the scene",
                "a:4: holds a control character, '\\u{1}'; skipped",
            ]
        );
        assert_eq!(
            applied.progress,
            Progress {
                total: 7,
                translated: 3,
                replaced: 1
            }
        );
        let scene = Scene::parse(applied.scene.as_bytes()).unwrap();
        let string = |n| scene.string(n).unwrap();
        assert_eq!([string(0), string(3)], ["Cielo", "Cielo"]);
        assert_eq!(string(1), "—¡Allｱ!");
        assert_eq!(string(13), "never used");
        assert_eq!(translate(&[("a:0", "Sora", "Sora")]).scene, sample());
    }

    #[test]
    fn python_text_files_fill_the_catalog() {
        let scene = sample();
        let entries = entries(&scene, &game());
        let (texts, mut warnings) = read_txt(
            "# voice: z0605_00026\n00000|Cielo\n00001|a\\nb\n00002|It is ％Ｂ.\\n\\r\n\
             00003|Sky\n00004|\n00005|\n00006|x\n00099|x\nbad\n",
        );
        let mut catalog = export("a", &entries, "es", None);
        warnings.extend(fill_from_txt(&mut catalog, &scene, &entries, texts, None));
        assert_eq!(
            warnings,
            [
                "line 10: not STRING|TEXT",
                "3: Sora is \"Sky\" here and \"Cielo\" before, which is used",
                "4: empty; the original is kept",
                "6: not a text of the scene",
                "99: not a text of the scene",
            ]
        );
        let empty = BTreeMap::from([(5, "x".to_owned())]);
        assert_eq!(
            fill_from_txt(&mut catalog, &scene, &entries, empty, None),
            ["5: the original is empty; not imported"]
        );
        let translated = catalog.messages.iter().filter(|m| m.is_translated());
        let strings: Vec<&str> = translated.map(|m| &m.string[..]).collect();
        assert_eq!(strings, ["Cielo", "a\nb"]);
        // As a PO file holds them.
        assert_eq!(Catalog::parse(&catalog.write()).unwrap(), catalog);
    }

    #[test]
    fn a_reference_is_added_as_comments() {
        let scene = sample();
        let other = translate(&[("a:8", "Wake up", "起きて\n\r")]).scene;
        let mut catalog = export("a", &entries(&scene, &game()), "", None);
        add_reference(&mut catalog, &scene, &other).unwrap();
        assert_eq!(
            catalog.messages[4].extracted_comments,
            ["other text", "reference: 起きて"]
        );
        assert_eq!(catalog.messages[2].extracted_comments, [""; 0]);
        let short = Scene::parse(&build(&[], &["x"], &[], b"")).unwrap();
        assert!(add_reference(&mut catalog, &scene, &short).is_err());
    }
}
