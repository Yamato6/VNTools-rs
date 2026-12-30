//! The text of the scripts and tables, and translations as PO files.
//!
//! The texts of a script are the strings its functions show
//! ([`Script::texts`]); those of a table, the cells that do not look like
//! file names or identifiers. Each is one PO message: its context is
//! `<member>:<string>` (`ACT_A_OP.bin:12`) or `<member>:<row>:<column>`
//! (`Bgm.dat:0:1`), and its `msgid` is the original text, so stale
//! translations are detected ([`Translation::apply`]).
//!
//! A translation is written as Shift-JIS (code page 932), through a
//! character map first if one is given ([`CharMap`]). It may have any
//! length: the code names strings by index.
//!
//! Messages hold codes: `@n` breaks the line, `@v` names the voice, `@h`
//! the face… [`Translation::apply`] reports a translation whose codes,
//! line breaks aside, differ from the original's.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::path::Path;
use std::str::FromStr;

pub use vntools_po::charmap::CharMap;
use vntools_po::charmap::encode_sjis;
use vntools_po::txt::unescape;
use vntools_po::{Catalog, Message};

use crate::dat::{Cell, Table};
use crate::reader::{FormatError, decode_text};
use crate::script::{Script, TextKind};

/// A member that holds text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Document {
    Script(Script),
    Table(Table),
}

impl Document {
    /// Whether members with this extension, in lower case, may hold text.
    pub fn has_text(extension: &str) -> bool {
        matches!(extension, "bin" | "dat")
    }

    /// Reads a `.bin` or, with any other extension, a `.dat`.
    pub fn parse(extension: &str, data: &[u8]) -> Result<Self, FormatError> {
        if extension == "bin" {
            Script::parse(data).map(Self::Script)
        } else {
            Table::parse(data).map(Self::Table)
        }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        match self {
            Self::Script(script) => script.to_bytes(),
            Self::Table(table) => table.to_bytes(),
        }
    }

    fn get(&self, key: Key) -> Option<&Vec<u8>> {
        match (self, key) {
            (Self::Script(script), Key::String(i)) => script.strings.get(i),
            (Self::Table(table), Key::Cell(row, column)) => {
                match table.rows.get(row)?.get(column)? {
                    Cell::Text(text) => Some(text),
                    Cell::Number(_) | Cell::Byte(_) => None,
                }
            }
            _ => None,
        }
    }

    fn set(&mut self, key: Key, text: Vec<u8>) {
        match (self, key) {
            (Self::Script(script), Key::String(i)) => script.strings[i] = text,
            (Self::Table(table), Key::Cell(row, column)) => {
                table.rows[row][column] = Cell::Text(text);
            }
            _ => {}
        }
    }
}

/// Where a text is in its member.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Key {
    /// Index of a script's string.
    String(usize),
    /// Row and column of a table.
    Cell(usize, usize),
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::String(i) => write!(f, "{i}"),
            Self::Cell(row, column) => write!(f, "{row}:{column}"),
        }
    }
}

impl FromStr for Key {
    type Err = std::num::ParseIntError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(match s.split_once(':') {
            Some((row, column)) => Self::Cell(row.parse()?, column.parse()?),
            None => Self::String(s.parse()?),
        })
    }
}

/// The strings that some script shows, and as what.
pub type KnownTexts = HashMap<Vec<u8>, TextKind>;

/// Collects the strings that `documents` show. マジこい！S also gives some
/// of them, such as the protagonist's name, to functions not known to show
/// text; [`entries`] finds those by this.
pub fn known_texts<'a>(documents: impl IntoIterator<Item = &'a Document>) -> KnownTexts {
    let mut known = KnownTexts::new();
    for document in documents {
        if let Document::Script(script) = document {
            for (i, kind) in script.texts() {
                known.entry(script.strings[i].clone()).or_insert(kind);
            }
        }
    }
    known
}

/// One text of a member.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextEntry {
    pub key: Key,
    /// `None` in tables.
    pub kind: Option<TextKind>,
    /// Decoded from Shift-JIS.
    pub text: String,
    /// For a message: the name given with it.
    pub speaker: Option<String>,
}

/// Every text of a member, in order.
pub fn entries(document: &Document, known: &KnownTexts) -> Vec<TextEntry> {
    match document {
        Document::Script(script) => script_entries(script, known),
        Document::Table(table) => table_entries(table),
    }
}

fn script_entries(script: &Script, known: &KnownTexts) -> Vec<TextEntry> {
    let mut speakers: HashMap<usize, String> = HashMap::new();
    for block in [&script.init, &script.code] {
        let mut speaker = None;
        for u in script.string_uses(block) {
            match script.kind_of(&u) {
                Some(TextKind::Name) => {
                    let name = &script.strings[u.string];
                    speaker = (!name.is_empty()).then(|| decode_text(name));
                }
                Some(TextKind::Message) => {
                    if let Some(speaker) = speaker.take() {
                        speakers.entry(u.string).or_insert(speaker);
                    }
                }
                _ => {}
            }
        }
    }
    let texts = script.texts();
    script
        .strings
        .iter()
        .enumerate()
        .filter(|(_, string)| !string.is_empty())
        .filter_map(|(i, string)| {
            let kind = *texts.get(&i).or_else(|| known.get(string))?;
            Some(TextEntry {
                key: Key::String(i),
                kind: Some(kind),
                text: decode_text(string),
                speaker: speakers.remove(&i).filter(|_| kind == TextKind::Message),
            })
        })
        .collect()
}

fn table_entries(table: &Table) -> Vec<TextEntry> {
    let mut out = Vec::new();
    for (r, row) in table.rows.iter().enumerate() {
        for (c, cell) in row.iter().enumerate() {
            let Cell::Text(text) = cell else { continue };
            let text = decode_text(text);
            if !text.is_empty() && !is_identifier(&text) {
                out.push(TextEntry {
                    key: Key::Cell(r, c),
                    kind: None,
                    text,
                    speaker: None,
                });
            }
        }
    }
    out
}

/// Whether a cell looks like a file name, a number or an identifier.
fn is_identifier(text: &str) -> bool {
    const EXTENSIONS: [&str; 13] = [
        "png", "bmp", "jpg", "bin", "dat", "spm", "ogg", "nmv", "mpg", "exe", "pac", "txt", "fil",
    ];
    let is_file = text.rsplit_once('.').is_some_and(|(stem, extension)| {
        !stem.is_empty()
            && stem
                .chars()
                .all(|c| c.is_alphanumeric() || "_-. \\/".contains(c))
            && EXTENSIONS.contains(&extension.to_ascii_lowercase().as_str())
    });
    is_file
        || text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        || text.chars().all(|c| c.is_ascii_digit() || c == '.')
}

/// The `@` codes of a text in order, but for `@n`, since a translation may
/// break its lines elsewhere. They are read as the game does (0x469CA0):
/// a letter it does not know is text, and so is `@@`, an `@`. Of the ruby
/// code, `@rtext@reading@`, only `@r` is given: the rest is to translate.
pub fn codes(text: &str) -> Vec<&str> {
    let digits = |tail: &str, most: usize| {
        let digits = tail.bytes().take(most);
        digits.take_while(u8::is_ascii_digit).count()
    };
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(found) = text[at..].find('@') {
        let start = at + found;
        at = start + 1;
        let Some(letter) = text[at..].chars().next() else {
            break;
        };
        let tail = &text[at + letter.len_utf8()..];
        // How far the code goes on after its letter.
        let len = match letter {
            '@' | 'n' => {
                at += 1;
                continue;
            }
            'v' | 'h' | 'H' => tail
                .bytes()
                .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
                .count(),
            's' | 't' | 'w' => digits(tail, 4),
            'o' => digits(tail, 3),
            'f' | 'i' | 'm' => digits(tail, 2),
            'g' => tail.chars().next().map_or(0, char::len_utf8),
            'a' | 'c' | 'd' | 'e' | 'k' | 'l' | 'p' | 'r' => 0,
            _ => continue,
        };
        at += 1 + len;
        out.push(&text[start..at]);
        if letter == 'r' {
            // Past the two `@` that end the text and its reading.
            let ends = text[at..].match_indices('@').nth(1);
            at = ends.map_or(text.len(), |(end, _)| at + end + 1);
        }
    }
    out
}

/// Why a translation cannot be written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EncodeError {
    /// Characters Shift-JIS lacks (after the character map).
    Unmappable(String),
    /// A NUL, which would end the string.
    Nul,
}

impl fmt::Display for EncodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unmappable(chars) => write!(f, "Shift-JIS has no {chars:?}"),
            Self::Nul => f.write_str("holds a NUL character"),
        }
    }
}

/// A translation as Shift-JIS, and whether the character map changed it.
pub fn encode(text: &str, charmap: Option<&CharMap>) -> Result<(Vec<u8>, bool), EncodeError> {
    let (text, replaced) = match charmap {
        Some(map) => map.apply(text),
        None => (text.to_owned(), Vec::new()),
    };
    if text.contains('\0') {
        return Err(EncodeError::Nul);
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

fn context(member: &str, key: Key) -> String {
    format!("{member}:{key}")
}

/// Builds the PO catalog of a member, with empty translations. With a
/// character map, the text shows the originals of its replacements.
/// `language` goes to the `Language` header (may be empty).
pub fn export(
    member: &str,
    document: &Document,
    known: &KnownTexts,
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
    for entry in entries(document, known) {
        let mut comments = Vec::new();
        match entry.kind {
            None | Some(TextKind::Message) => {}
            Some(TextKind::Name) => comments.push("speaker's name".to_owned()),
            Some(kind) => comments.push(kind.name().to_owned()),
        }
        if let Some(speaker) = entry.speaker {
            comments.push(format!("spoken by {}", shown(&speaker, charmap)));
        }
        catalog.messages.push(Message {
            context: Some(context(member, entry.key)),
            id: shown(&entry.text, charmap),
            extracted_comments: comments,
            ..Message::default()
        });
    }
    catalog
}

/// The key of a message exported by [`export`].
fn message_key(message: &Message) -> Option<(&str, Key)> {
    let (member, key) = message.context.as_deref()?.split_once(':')?;
    (!member.is_empty()).then_some((member, key.parse().ok()?))
}

/// Adds to each message, as a comment, the text that another version of its
/// member has in the same place. Refuses a script with another number of
/// strings, as they would not match.
pub fn add_reference(
    catalog: &mut Catalog,
    document: &Document,
    reference: &Document,
) -> Result<(), String> {
    if let (Document::Script(a), Document::Script(b)) = (document, reference) {
        if a.strings.len() != b.strings.len() {
            return Err(format!(
                "the reference has {} strings and the script {}; not used",
                b.strings.len(),
                a.strings.len()
            ));
        }
    }
    for message in &mut catalog.messages {
        let text = message_key(message).and_then(|(_, key)| reference.get(key));
        if let Some(text) = text {
            let text = decode_text(text).replace(['\r', '\n'], " ");
            message
                .extracted_comments
                .push(format!("reference: {text}"));
        }
    }
    Ok(())
}

/// Reads a text file of the Python VNTools' NeXAS Tools, `STRING|TEXT` or
/// `ROW:COLUMN|TEXT` per line with `\n`, `\r` and `\\` escaped. Blank lines
/// and comments (`#`) are skipped. Returns the texts, a later line winning,
/// and warnings for lines that could not be read.
pub fn read_txt(text: &str) -> (BTreeMap<Key, String>, Vec<String>) {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut texts = BTreeMap::new();
    let mut warnings = Vec::new();
    for (n, line) in text.lines().enumerate() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parsed = line
            .split_once('|')
            .and_then(|(key, text)| Some((key.trim().parse().ok()?, unescape(text))));
        match parsed {
            Some((key, text)) => {
                texts.insert(key, text);
            }
            None => warnings.push(format!("line {}: not NUMBER|TEXT", n + 1)),
        }
    }
    (texts, warnings)
}

/// Fills an exported catalog with the texts of a Python text file. One equal
/// to the original stays untranslated. `charmap` is the one of the export.
/// Returns warnings for keys that are not in the catalog.
pub fn fill_from_txt(
    catalog: &mut Catalog,
    mut texts: BTreeMap<Key, String>,
    charmap: Option<&CharMap>,
) -> Vec<String> {
    for message in &mut catalog.messages {
        let text = message_key(message).and_then(|(_, key)| texts.remove(&key));
        if let Some(text) = text {
            if text != message.id && shown(&text, charmap) != message.id {
                message.string = text;
            }
        }
    }
    texts
        .keys()
        .map(|key| format!("{key}: not a text of the file"))
        .collect()
}

/// A problem found in a translation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Issue {
    /// A PO file could not be read or parsed.
    File { file: String, error: String },
    /// A message whose context is not one [`export`] writes.
    BadContext { file: String, context: String },
    /// A translation for a member that is not there.
    UnknownMember { member: String },
    /// A translation for a text the member does not have.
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
    /// The translation's codes differ from the original's. It is applied.
    Codes {
        context: String,
        expected: String,
        found: String,
    },
}

impl fmt::Display for Issue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File { file, error } => write!(f, "{file}: {error}"),
            Self::BadContext { file, context } => write!(
                f,
                "{file}: context {context:?} is not <file>:<string> or <file>:<row>:<column>"
            ),
            Self::UnknownMember { member } => write!(f, "{member}: no such script or table"),
            Self::UnknownEntry { context } => write!(f, "{context}: not a text of the file"),
            Self::Stale {
                context,
                expected,
                found,
            } => write!(
                f,
                "{context}: original changed (translated {expected:?}, game has {found:?}); skipped"
            ),
            Self::Encoding { context, error } => write!(f, "{context}: {error}; skipped"),
            Self::Codes {
                context,
                expected,
                found,
            } => write!(
                f,
                "{context}: codes {found:?} differ from the original's {expected:?}"
            ),
        }
    }
}

/// What applying a translation did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    /// Texts of the member.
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

/// A member with its translation written in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Applied {
    pub document: Document,
    pub progress: Progress,
    pub issues: Vec<Issue>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Translated {
    /// The original the translation was made from (`msgid`).
    source: String,
    text: String,
}

/// Translations by member and key.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Translation {
    members: BTreeMap<String, BTreeMap<Key, Translated>>,
}

impl Translation {
    /// Adds the translated messages of a catalog. Untranslated and fuzzy
    /// messages are skipped. `file` names the catalog in issues.
    pub fn add_catalog(&mut self, file: &str, catalog: &Catalog) -> Vec<Issue> {
        let mut issues = Vec::new();
        for message in &catalog.messages {
            let Some((member, key)) = message_key(message) else {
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
                texts.insert(key, translated);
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
            if path.is_file()
                && path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("po"))
            {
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

    /// Issues for translated members that are not among `members`.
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

    /// A member with its translations written in. Stale or unwritable ones
    /// are skipped and reported; those whose codes changed are applied and
    /// reported. A translation equal to the original leaves its bytes as
    /// they are.
    pub fn apply(
        &self,
        member: &str,
        document: &Document,
        known: &KnownTexts,
        charmap: Option<&CharMap>,
    ) -> Applied {
        let originals: HashMap<Key, String> = entries(document, known)
            .into_iter()
            .map(|entry| (entry.key, entry.text))
            .collect();
        let mut applied = Applied {
            document: document.clone(),
            progress: Progress {
                total: originals.len(),
                ..Progress::default()
            },
            issues: Vec::new(),
        };
        let Applied {
            document,
            progress,
            issues,
        } = &mut applied;
        for (&key, translated) in self.members.get(member).into_iter().flatten() {
            let context = context(member, key);
            let Some(original) = originals.get(&key) else {
                issues.push(Issue::UnknownEntry { context });
                continue;
            };
            let source = shown(original, charmap);
            if source != translated.source {
                issues.push(Issue::Stale {
                    context,
                    expected: translated.source.clone(),
                    found: source,
                });
                continue;
            }
            if translated.text == source || translated.text == *original {
                progress.translated += 1;
                continue;
            }
            let (bytes, replaced) = match encode(&translated.text, charmap) {
                Ok(encoded) => encoded,
                Err(error) => {
                    issues.push(Issue::Encoding { context, error });
                    continue;
                }
            };
            let (expected, found) = (codes(&source), codes(&translated.text));
            if expected != found {
                issues.push(Issue::Codes {
                    context,
                    expected: expected.concat(),
                    found: found.concat(),
                });
            }
            progress.translated += 1;
            progress.replaced += usize::from(replaced);
            document.set(key, bytes);
        }
        applied
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dat::Column;
    use crate::script::{Instruction, Layout};

    fn sjis(text: &str) -> Vec<u8> {
        encode_sjis(text).unwrap()
    }

    /// Two messages, the second with no speaker, and a file name.
    fn script() -> Document {
        let strings = ["大和", "@v00010001「やあ」@n", "", "地の文", "a.png"];
        let mut code = Vec::new();
        for (string, call) in [
            (0, None),
            (1, Some(0x4_0159)),
            (2, None),
            (3, Some(0x4_0159)),
            (4, Some(0x1_0044)),
        ] {
            if string % 2 == 0 && string < 4 {
                for _ in 0..2 {
                    code.extend([(0, 0), (5, 0)]);
                }
            }
            code.extend([(0, string), (5, 1)]);
            code.extend(call.map(|arg| (7, arg)));
        }
        Document::Script(Script {
            layout: Layout::Single,
            init: Vec::new(),
            code: code
                .into_iter()
                .map(|(op, arg)| Instruction { op, arg })
                .collect(),
            strings: strings.map(sjis).to_vec(),
            rest: vec![0; 8],
        })
    }

    fn table() -> Document {
        let row = |a: &str, n| vec![Cell::Text(sjis(a)), Cell::Number(n)];
        Document::Table(Table {
            columns: vec![Column::Text, Column::Number],
            rows: vec![row("夢の終わり", 1), row("bgm01.ogg", 2)],
        })
    }

    #[test]
    fn scripts_and_tables_are_exported() {
        let catalog = export("a.bin", &script(), &KnownTexts::new(), "es", None);
        let found: Vec<_> = catalog
            .messages
            .iter()
            .map(|m| (m.context.as_deref().unwrap(), m.id.as_str()))
            .collect();
        assert_eq!(
            found,
            [
                ("a.bin:0", "大和"),
                ("a.bin:1", "@v00010001「やあ」@n"),
                ("a.bin:3", "地の文")
            ]
        );
        let comments = |i: usize| &catalog.messages[i].extracted_comments;
        assert_eq!(comments(0), &["speaker's name"]);
        assert_eq!(comments(1), &["spoken by 大和"]);
        assert!(comments(2).is_empty());

        let catalog = export("b.dat", &table(), &KnownTexts::new(), "", None);
        assert_eq!(catalog.messages.len(), 1);
        assert_eq!(catalog.messages[0].context.as_deref(), Some("b.dat:0:0"));
    }

    #[test]
    fn a_text_known_from_another_script_is_exported() {
        let known = KnownTexts::from([(b"a.png".to_vec(), TextKind::Name)]);
        let found = entries(&script(), &known);
        assert_eq!(found.last().unwrap().key, Key::String(4));
        assert_eq!(known_texts([&script(), &table()]).len(), 3);
    }

    #[test]
    fn identifiers_are_not_texts() {
        for text in ["日本 語.PNG", "dir\\a.fil", "MCSD-a_1", "1.25", "a.b.ogg"] {
            assert!(is_identifier(text), "{text}");
        }
        for text in ["Ver1.01.0", "Hello there", "夢", ".png", "「a」.png"] {
            assert!(!is_identifier(text), "{text}");
        }
    }

    #[test]
    fn codes_are_told_from_the_text() {
        assert_eq!(
            codes("@vA00010001_a@HS17_N「x」@n@s50501@kend@w05 @ @あ@a"),
            ["@vA00010001_a", "@HS17_N", "@s5050", "@k", "@w05", "@a"]
        );
        // `@@` and unknown letters are text; `@r` holds two texts.
        assert_eq!(
            codes("@@k@x@i25@t01234@o1005@m161@g外@r夢@k@あ@e@"),
            ["@i25", "@t0123", "@o100", "@m16", "@g外", "@r", "@e"]
        );
        // A Latin letter right after a name becomes part of it.
        assert_eq!(codes("@v00250003Hello"), ["@v00250003Hello"]);
    }

    /// The export of `document` with some messages translated.
    fn translated(member: &str, document: &Document, texts: &[(usize, &str)]) -> Catalog {
        let mut catalog = export(member, document, &KnownTexts::new(), "", None);
        for &(i, text) in texts {
            catalog.messages[i].string = text.to_owned();
        }
        catalog
    }

    #[test]
    fn translations_are_applied_and_checked() {
        let (script, table, known) = (script(), table(), KnownTexts::new());
        let mut translation = Translation::default();
        let texts = [
            (0, "Yamato"),
            (1, "@v00010001 A longer greeting@n"),
            (2, "ñandú"),
        ];
        let catalog = translated("a.bin", &script, &texts);
        // Through its file, as a translator would give it back.
        let catalog = Catalog::parse(&catalog.write()).unwrap();
        assert_eq!(translation.add_catalog("a.po", &catalog), []);
        translation.add_catalog("b.po", &translated("b.dat", &table, &[(0, "End")]));

        let applied = translation.apply("a.bin", &script, &known, None);
        assert_eq!(
            applied.issues,
            [Issue::Encoding {
                context: "a.bin:3".into(),
                error: EncodeError::Unmappable("ñú".into())
            }]
        );
        assert_eq!(
            (applied.progress.translated, applied.progress.total),
            (2, 3)
        );
        let back = Document::parse("bin", &applied.document.to_bytes()).unwrap();
        assert_eq!(back, applied.document);
        assert_eq!(back.get(Key::String(0)).unwrap(), b"Yamato");
        assert_eq!(back.get(Key::String(3)), script.get(Key::String(3)));

        let map = CharMap::parse("ñ=ｱ\nú=ｲ\n").unwrap();
        let applied = translation.apply("a.bin", &script, &known, Some(&map));
        assert_eq!((applied.issues.len(), applied.progress.replaced), (0, 1));

        let applied = translation.apply("b.dat", &table, &known, None);
        let back = Document::parse("dat", &applied.document.to_bytes()).unwrap();
        assert_eq!(back.get(Key::Cell(0, 0)).unwrap(), b"End");

        assert_eq!(translation.unknown_members(["a.bin", "b.dat"]), []);
        assert_eq!(translation.unknown_members(["a.bin"]).len(), 1);
    }

    #[test]
    fn stale_unknown_and_changed_codes_are_reported() {
        let script = script();
        let mut catalog = translated("a.bin", &script, &[(0, "x"), (1, "「y」"), (2, "z")]);
        catalog.messages[0].id = "other".into();
        catalog.messages[2].context = Some("a.bin:4".into());
        catalog.messages.push(Message {
            context: Some("a.bin".into()),
            ..Message::default()
        });
        let mut translation = Translation::default();
        assert!(matches!(
            translation.add_catalog("a.po", &catalog)[..],
            [Issue::BadContext { .. }]
        ));
        let applied = translation.apply("a.bin", &script, &KnownTexts::new(), None);
        assert!(matches!(
            applied.issues[..],
            [
                Issue::Stale { .. },
                Issue::Codes { .. },
                Issue::UnknownEntry { .. }
            ]
        ));
        assert_eq!(applied.progress.translated, 1);
    }

    #[test]
    fn python_text_files_fill_a_catalog() {
        let (texts, warnings) =
            read_txt("\u{feff}# name\r\n0000|Yamato\r\n#> x\n0003|地の文\n0009|a\\nb|c\nbad\n");
        assert_eq!(texts[&Key::String(9)], "a\nb|c");
        assert_eq!(warnings, ["line 6: not NUMBER|TEXT"]);
        let mut catalog = translated("a.bin", &script(), &[]);
        let warnings = fill_from_txt(&mut catalog, texts, None);
        assert_eq!(warnings, ["9: not a text of the file"]);
        assert_eq!(catalog.messages[0].string, "Yamato");
        assert_eq!(catalog.messages[2].string, "");

        let (texts, _) = read_txt("0000:00|End\n");
        let mut catalog = translated("b.dat", &table(), &[]);
        assert!(fill_from_txt(&mut catalog, texts, None).is_empty());
        assert_eq!(catalog.messages[0].string, "End");
    }

    #[test]
    fn a_reference_is_added_as_comments() {
        let original = script();
        let mut reference = original.clone();
        reference.set(Key::String(3), b"Narration".to_vec());
        let mut catalog = translated("a.bin", &original, &[]);
        add_reference(&mut catalog, &original, &reference).unwrap();
        assert_eq!(
            catalog.messages[2].extracted_comments,
            ["reference: Narration"]
        );
        if let Document::Script(script) = &mut reference {
            script.strings.pop();
        }
        assert!(add_reference(&mut catalog, &original, &reference).is_err());
    }
}
