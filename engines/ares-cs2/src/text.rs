//! The text of the scripts, and translations as PO files.
//!
//! The texts of a script are its messages and speakers' names, and those that
//! some commands show: scene titles (`scene <title>`, `str 155 <title>`) and
//! the choices after `select` or `fselect` (`0 ama06a <choice>`).
//!
//! Each is one PO message: its context is `<script>:<line>`
//! (`ama04.cst:29`), and its `msgid` is the original text, so stale
//! translations are detected ([`Translation::apply`]). A speaker's name is
//! one message for all its lines in the script, with the first one as
//! context.
//!
//! A translation is written as Shift-JIS (code page 932), through a
//! character map first if one is given ([`CharMap`]). It may have any
//! length: the script refers to its lines by number.
//!
//! Messages hold codes such as `\n`, a line break, or `\@`, which goes on
//! with the next text. [`Translation::apply`] reports a translation whose
//! codes differ from the original's, except for those of the layout
//! ([`codes`]).
//!
//! It also reports what the game would not show whole: a title or choice
//! that its command splits ([`argument`]), and texts too long for the
//! engine's buffers, which it reads as UTF-8.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::path::Path;

pub use vntools_po::charmap::CharMap;
use vntools_po::charmap::encode_sjis;
use vntools_po::{Catalog, Message};

use crate::cst::{Cst, Kind, decode_text};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextKind {
    Message,
    /// The name of a speaker.
    Name,
    /// The title of a scene, or another text that `str` keeps.
    Title,
    Choice,
}

/// One text of a script.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextEntry {
    /// The lines that have it, in order: one, or several for a name.
    pub lines: Vec<usize>,
    pub kind: TextKind,
    /// Decoded from Shift-JIS.
    pub text: String,
    /// Bytes of the line before the text: the rest of its command.
    pub prefix: usize,
    /// For a message: the name before it.
    pub speaker: Option<String>,
    /// For a message: the voice played with it.
    pub voice: Option<String>,
}

/// Splits after the first word and the spaces that follow. Those are ASCII,
/// which no Shift-JIS character has inside.
fn next_word(text: &[u8]) -> (&[u8], &[u8]) {
    let end = text.iter().position(|&b| b == b' ').unwrap_or(text.len());
    let (word, rest) = text.split_at(end);
    let spaces = rest.iter().take_while(|&&b| b == b' ').count();
    (word, &rest[spaces..])
}

fn is_number(word: &[u8]) -> bool {
    !word.is_empty() && word.iter().all(u8::is_ascii_digit)
}

/// The title a command shows, if it does.
fn title(command: &[u8]) -> Option<&[u8]> {
    let title = match next_word(command) {
        (b"scene", title) => title,
        // It also keeps names of files, all in ASCII.
        (b"str", rest) => match next_word(rest) {
            (number, text) if is_number(number) && !text.is_ascii() => text,
            _ => return None,
        },
        _ => return None,
    };
    (!title.is_empty()).then_some(title)
}

/// The text of a line that follows `select`: a number, a scene and the text.
fn choice(command: &[u8]) -> Option<&[u8]> {
    let (number, rest) = next_word(command);
    let (_, text) = next_word(rest);
    (is_number(number) && !text.is_empty()).then_some(text)
}

/// Every text of a script, by its first line.
pub fn entries(script: &Cst) -> Vec<TextEntry> {
    let mut entries: Vec<TextEntry> = Vec::new();
    let mut names: HashMap<&[u8], usize> = HashMap::new();
    let (mut speaker, mut voice) = (None, None);
    let mut in_select = false;
    for (i, line) in script.lines.iter().enumerate() {
        let text = &line.text[..];
        let mut add = |kind, text: &[u8], speaker, voice| {
            entries.push(TextEntry {
                lines: vec![i],
                kind,
                text: decode_text(text),
                prefix: line.text.len() - text.len(),
                speaker,
                voice,
            });
        };
        if line.kind == Kind::Command {
            let (command, rest) = next_word(text);
            match command {
                b"pcm" => {
                    let (mut file, rest) = next_word(rest);
                    // `pcm 1 FILE`; but `pcm 0 fade 10` names no file.
                    if is_number(file) {
                        file = next_word(rest).0;
                    }
                    if !matches!(file, b"" | b"end" | b"fade") && !is_number(file) {
                        voice = Some(decode_text(file));
                    }
                }
                b"select" | b"fselect" => {
                    in_select = true;
                    continue;
                }
                _ => {}
            }
            if in_select {
                if let Some(text) = choice(text) {
                    add(TextKind::Choice, text, None, None);
                    continue;
                }
                in_select = false;
            }
            if let Some(text) = title(text) {
                add(TextKind::Title, text, None, None);
            }
            continue;
        }
        in_select = false;
        match line.kind {
            Kind::Name => {
                speaker = (!text.is_empty()).then(|| decode_text(text));
                if text.is_empty() {
                    continue;
                }
                if let Some(&index) = names.get(text) {
                    entries[index].lines.push(i);
                } else {
                    add(TextKind::Name, text, None, None);
                    names.insert(text, entries.len() - 1);
                }
            }
            Kind::Text => {
                let voice = voice.take();
                if !text.is_empty() {
                    add(TextKind::Message, text, speaker.clone(), voice);
                }
                // The next text goes on with this one.
                if !decode_text(text).ends_with("\\@") {
                    speaker = None;
                }
            }
            _ => {}
        }
    }
    entries
}

/// The codes of a text in order, but for those of its layout, which a
/// translation may change: `\n` (line break), `\f` (font, up to `\fn`) and
/// `\p` (place). A code is a backslash, a character and, for `\w`, a number
/// that ends in `;`. `$str60` shows what `str 60` keeps.
pub fn codes(text: &str) -> Vec<&str> {
    let digits = |tail: &str| tail.bytes().take_while(u8::is_ascii_digit).count();
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find(['\\', '$']) {
        rest = &rest[at..];
        let mut chars = rest.chars();
        let len = if chars.next() == Some('$') {
            match rest.strip_prefix("$str").map(digits) {
                None | Some(0) => {
                    rest = &rest[1..];
                    continue;
                }
                Some(n) => 4 + n,
            }
        } else {
            match chars.next() {
                Some('n' | 'f' | 'p') => {
                    rest = &rest[2..];
                    continue;
                }
                Some('w') => {
                    let end = 2 + digits(&rest[2..]);
                    end + usize::from(rest[end..].starts_with(';'))
                }
                Some(other) => 1 + other.len_utf8(),
                None => 1,
            }
        };
        out.push(&rest[..len]);
        rest = &rest[len..];
    }
    out
}

/// Why a translation cannot be written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EncodeError {
    /// Characters Shift-JIS lacks (after the character map).
    Unmappable(String),
    /// A NUL, which would end the line, or another control character.
    Control(char),
    /// Only spaces, in a title or choice.
    Blank,
}

impl fmt::Display for EncodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unmappable(chars) => write!(f, "Shift-JIS has no {chars:?}"),
            Self::Control('\n') => {
                f.write_str("holds a line break, which is written as a backslash and an n")
            }
            Self::Control(c) => write!(f, "holds a control character, {c:?}"),
            Self::Blank => f.write_str("titles and choices cannot be empty"),
        }
    }
}

/// A translation as Shift-JIS, and whether the character map changed it.
pub fn encode(text: &str, charmap: Option<&CharMap>) -> Result<(Vec<u8>, bool), EncodeError> {
    let (text, replaced) = match charmap {
        Some(map) => map.apply(text),
        None => (text.to_owned(), Vec::new()),
    };
    if let Some(c) = text.chars().find(char::is_ascii_control) {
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

/// The length of the group in parentheses that `text` starts with, up to
/// the one that closes it or the end.
fn group_len(text: &[u8]) -> usize {
    let mut depth = 0;
    for (i, b) in text.iter().enumerate() {
        match b {
            b'(' => depth += 1,
            b')' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return i + 1;
        }
    }
    text.len()
}

/// An argument of a command as the game takes it; 0 is the command's name.
///
/// Arguments are split at spaces, but not inside parentheses. A parenthesis
/// right after an ASCII letter starts another argument, and `(:The text)`
/// stands for `The text`.
pub fn argument(command: &str, index: usize) -> Option<String> {
    let bytes = command.as_bytes();
    let mut arguments = vec![Vec::new()];
    // The last character copied outside parentheses.
    let mut last = 0u8;
    // Nothing was copied since the last space.
    let mut fresh = true;
    let mut at = 0;
    while at < bytes.len() {
        let argument = arguments.last_mut()?;
        match bytes[at] {
            b' ' => {
                if !fresh {
                    arguments.push(Vec::new());
                }
                fresh = true;
                last = 0;
                at += 1;
            }
            b'(' => {
                let group = &bytes[at..at + group_len(&bytes[at..])];
                at += group.len();
                // The last character goes even if it closes nothing.
                let text = match group {
                    [b'(', b':', text @ .., _] => text,
                    _ => group,
                };
                fresh = false;
                if last.is_ascii_alphabetic() {
                    arguments.push(text.to_vec());
                } else {
                    argument.extend_from_slice(text);
                }
            }
            byte => {
                argument.push(byte);
                fresh = false;
                last = byte;
                at += 1;
            }
        }
    }
    // An empty one ends the list.
    let mut arguments = arguments.into_iter().take_while(|a| !a.is_empty());
    let argument = arguments.nth(index)?;
    Some(String::from_utf8_lossy(&argument).into_owned())
}

/// The most characters of a line that the game reads.
const MAX_LINE: usize = 259;

/// What keeps the game from showing a translation whole. `line` is all the
/// text of its line, and `text` the part translated.
fn display_issues(context: &str, kind: TextKind, line: &str, text: &str) -> Vec<Issue> {
    let mut issues = Vec::new();
    let mut long = |length, limit, unit| {
        if length > limit {
            issues.push(Issue::Long {
                context: context.to_owned(),
                length,
                limit,
                unit,
            });
        }
    };
    long(line.encode_utf16().count(), MAX_LINE, "characters");
    // The argument that is shown, and the size of its buffer less its NUL.
    let (index, limit) = match kind {
        TextKind::Message | TextKind::Name => return issues,
        TextKind::Title if line.starts_with("scene ") => (1, 0x3f),
        TextKind::Title => (2, 0xff),
        TextKind::Choice => (2, 0x7f),
    };
    let shown = argument(line, index).unwrap_or_default();
    long(shown.len(), limit, "bytes of UTF-8");
    let grouped = text.strip_prefix("(:").and_then(|t| t.strip_suffix(')'));
    if shown != text && Some(&shown[..]) != grouped {
        issues.push(Issue::Cut {
            context: context.to_owned(),
            shown,
        });
    }
    issues
}

/// A text as the translator writes it.
fn shown(text: &str, charmap: Option<&CharMap>) -> String {
    match charmap {
        Some(map) => map.reverse(text),
        None => text.to_owned(),
    }
}

fn context(member: &str, entry: &TextEntry) -> String {
    format!("{member}:{}", entry.lines[0])
}

/// Builds the PO catalog of a script, with empty translations. With a
/// character map, the text shows the originals of its replacements.
/// `language` goes to the `Language` header (may be empty).
pub fn export(member: &str, script: &Cst, language: &str, charmap: Option<&CharMap>) -> Catalog {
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
                comments.push(format!("speaker's name, in {} lines", entry.lines.len()));
            }
            TextKind::Title => comments.push("title".to_owned()),
            TextKind::Choice => comments.push("choice".to_owned()),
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

/// The script and line of a message exported by [`export`].
fn message_key(message: &Message) -> Option<(&str, usize)> {
    let (member, line) = message.context.as_deref()?.rsplit_once(':')?;
    (!member.is_empty()).then_some((member, line.parse().ok()?))
}

/// Reads a text file of the Python VNTools' CatSystem2 Tools, `LINE|TEXT`
/// per line. Blank lines and comments (`#`) are skipped. Returns the texts,
/// a later line winning, and warnings for lines that could not be read.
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
            .and_then(|(line, text)| Some((line.trim().parse().ok()?, text.to_owned())));
        match parsed {
            Some((line, text)) => {
                texts.insert(line, text);
            }
            None => warnings.push(format!("line {}: not LINE|TEXT", n + 1)),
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
    script: &Cst,
    mut texts: BTreeMap<usize, String>,
    charmap: Option<&CharMap>,
) -> Vec<String> {
    let mut warnings = Vec::new();
    for (message, entry) in catalog.messages.iter_mut().zip(entries(script)) {
        for line in &entry.lines {
            let Some(text) = texts.remove(line) else {
                continue;
            };
            if text == message.id || shown(&text, charmap) == message.id {
                continue;
            }
            if text.is_empty() {
                warnings.push(format!("{line}: empty; the original is kept"));
            } else if message.string.is_empty() {
                message.string = text;
            } else if message.string != text {
                warnings.push(format!(
                    "{line}: {} is {text:?} here and {:?} before, which is used",
                    message.id, message.string
                ));
            }
        }
    }
    warnings.extend(
        texts
            .keys()
            .map(|line| format!("{line}: not a text of the script")),
    );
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
    /// A translation for a line that is no text, or not a name's first one.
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
    /// The game shows only a part of a title or choice, because it splits
    /// it ([`argument`]). It is applied.
    Cut { context: String, shown: String },
    /// Longer than the game can read; the rest is lost or garbled. It is
    /// applied.
    Long {
        context: String,
        length: usize,
        limit: usize,
        unit: &'static str,
    },
}

impl fmt::Display for Issue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File { file, error } => write!(f, "{file}: {error}"),
            Self::BadContext { file, context } => {
                write!(f, "{file}: context {context:?} is not <script>:<line>")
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
            Self::Codes {
                context,
                expected,
                found,
            } => write!(
                f,
                "{context}: codes \"{found}\" differ from the original's \"{expected}\""
            ),
            Self::Cut { context, shown } => write!(
                f,
                "{context}: the game shows only {shown:?}; write the text as (:The text)"
            ),
            Self::Long {
                context,
                length,
                limit,
                unit,
            } => write!(
                f,
                "{context}: {length} {unit}, and the game reads up to {limit}"
            ),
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
    pub script: Cst,
    pub progress: Progress,
    pub issues: Vec<Issue>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Translated {
    /// The original the translation was made from (`msgid`).
    source: String,
    text: String,
}

/// Translations by script and line.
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
            let Some((member, line)) = message_key(message) else {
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
                texts.insert(line, translated);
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
    /// are skipped and reported; those with other problems are applied and
    /// reported. A translation equal to the original leaves its bytes as
    /// they are.
    pub fn apply(&self, member: &str, script: &Cst, charmap: Option<&CharMap>) -> Applied {
        let entries = entries(script);
        let mut applied = Applied {
            script: script.clone(),
            progress: Progress {
                total: entries.len(),
                ..Progress::default()
            },
            issues: Vec::new(),
        };
        let Applied {
            script,
            progress,
            issues,
        } = &mut applied;
        let by_line: HashMap<usize, &TextEntry> = entries
            .iter()
            .map(|entry| (entry.lines[0], entry))
            .collect();
        for (line, translated) in self.members.get(member).into_iter().flatten() {
            let Some(entry) = by_line.get(line) else {
                let context = format!("{member}:{line}");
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
            let in_command = matches!(entry.kind, TextKind::Title | TextKind::Choice);
            let encoded = if in_command && translated.text.trim().is_empty() {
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
            let (expected, found) = (codes(&source), codes(&translated.text));
            if expected != found {
                issues.push(Issue::Codes {
                    context: context.clone(),
                    expected: expected.concat(),
                    found: found.concat(),
                });
            }
            let mut line = script.lines[*line].text[..entry.prefix].to_vec();
            line.extend_from_slice(&bytes);
            issues.extend(display_issues(
                &context,
                entry.kind,
                &decode_text(&line),
                &decode_text(&bytes),
            ));
            progress.translated += 1;
            progress.replaced += usize::from(replaced);
            for &line in &entry.lines {
                let text = &mut script.lines[line].text;
                text.truncate(entry.prefix);
                text.extend_from_slice(&bytes);
            }
        }
        applied
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cst::Line;

    fn script() -> Cst {
        let lines = [
            (Kind::Command, "scene 軽い女？　重い女？"),
            (Kind::Command, "str 155 軽い女？　重い女？"),
            (Kind::Command, "str 50 bg03"),
            (Kind::Command, "pcm AMA_ama_001_001"),
            (Kind::Name, "天音"),
            (Kind::Text, "「ん？　\\@"),
            (Kind::Command, "pcm 0 fade 10"),
            (Kind::Text, "なに？」"),
            (Kind::Wait, ""),
            (Kind::Text, "地の文\\n"),
            (Kind::Name, "天音"),
            (Kind::Text, ""),
            (Kind::Command, "fselect"),
            (Kind::Command, "0 ama06a 逃げる"),
            (Kind::Command, "1 ama06b  別れる"),
            (Kind::Command, "wait"),
            (Kind::Command, "0 ama06a 逃げる"),
        ];
        Cst {
            blocks: Vec::new(),
            lines: lines
                .map(|(kind, text)| Line {
                    mark: 1,
                    kind,
                    text: encode_sjis(text).unwrap(),
                })
                .to_vec(),
        }
    }

    #[test]
    fn a_voice_may_come_after_a_number() {
        let voice = |command: &str| {
            let line = |kind, text: &str| Line {
                mark: 1,
                kind,
                text: text.into(),
            };
            let script = Cst {
                blocks: Vec::new(),
                lines: vec![line(Kind::Command, command), line(Kind::Text, "a")],
            };
            entries(&script).remove(0).voice
        };
        assert_eq!(voice("pcm A_001").as_deref(), Some("A_001"));
        assert_eq!(voice("pcm 1 A_001").as_deref(), Some("A_001"));
        for command in ["pcm", "pcm 0", "pcm 0 end 30", "pcm 0 fade 10"] {
            assert_eq!(voice(command), None, "{command}");
        }
    }

    #[test]
    fn scripts_are_exported() {
        let catalog = export("a.cst", &script(), "es", None);
        let found: Vec<_> = catalog
            .messages
            .iter()
            .map(|m| {
                let context = m.context.as_deref().unwrap();
                (context, m.id.as_str(), m.extracted_comments.join(", "))
            })
            .collect();
        let expected = [
            ("a.cst:0", "軽い女？　重い女？", "title"),
            ("a.cst:1", "軽い女？　重い女？", "title"),
            ("a.cst:4", "天音", "speaker's name, in 2 lines"),
            (
                "a.cst:5",
                "「ん？　\\@",
                "spoken by 天音, voice: AMA_ama_001_001",
            ),
            ("a.cst:7", "なに？」", "spoken by 天音"),
            ("a.cst:9", "地の文\\n", ""),
            ("a.cst:13", "逃げる", "choice"),
            ("a.cst:14", "別れる", "choice"),
        ];
        assert_eq!(found, expected.map(|(a, b, c)| (a, b, c.to_owned())));
    }

    #[test]
    fn codes_are_told_from_the_text() {
        assert_eq!(
            codes("\\fna\\n\\w0;b\\@$str60c$5\\pc\\r\\f+20;\\w12\\あ\\"),
            ["\\w0;", "\\@", "$str60", "\\r", "\\w12", "\\あ", "\\"]
        );
        assert!(codes("plain $strange \\fss text").is_empty());
    }

    #[test]
    fn arguments_are_split_as_in_the_game() {
        let choice = |text: &str| argument(&format!("0 ama06a {text}"), 2);
        for (text, shown) in [
            ("逃げる", "逃げる"),
            ("Help Sachi", "Help"),
            ("(:Help Sachi)", "Help Sachi"),
            ("Help_(First Day)", "Help_(First Day)"),
            ("Help(First)", "Help"),
            ("助(First)", "助(First)"),
            ("(:Help (the) Sachi)", "Help (the) Sachi"),
            ("(:Help) Sachi)", "Help"),
            ("(:Hi :))", "Hi :)"),
            ("(:Not closed", "Not close"),
        ] {
            assert_eq!(choice(text).as_deref(), Some(shown), "{text}");
        }
        assert_eq!(choice("(:)"), None);
        assert_eq!(argument("  wait  1 ", 1).as_deref(), Some("1"));
        assert_eq!(argument("wait 1 ", 2), None);
    }

    #[test]
    fn what_the_game_cannot_show_is_reported() {
        let issues = |kind, line: &str, text: &str| {
            display_issues("a.cst:0", kind, &format!("{line}{text}"), text)
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
        };
        let (title, choice) = (TextKind::Title, TextKind::Choice);
        for text in ["Paper_Tiger", "(:Paper Tiger)", "Howl_(First_Day)"] {
            assert!(issues(title, "scene ", text).is_empty());
            assert!(issues(title, "str 155 ", text).is_empty());
            assert!(issues(choice, "0 a ", text).is_empty());
        }
        assert_eq!(
            issues(title, "str 155 ", "Paper Tiger"),
            ["a.cst:0: the game shows only \"Paper\"; write the text as (:The text)"]
        );
        // Three bytes each.
        assert!(issues(title, "scene ", &"あ".repeat(21)).is_empty());
        assert_eq!(
            issues(title, "scene ", &"あ".repeat(22)),
            ["a.cst:0: 66 bytes of UTF-8, and the game reads up to 63"]
        );
        assert!(issues(choice, "0 a ", &"a".repeat(127)).is_empty());
        assert_eq!(issues(choice, "0 a ", &"a".repeat(128)).len(), 1);
        assert!(issues(TextKind::Message, "", &"a b".repeat(86)).is_empty());
        assert_eq!(
            issues(TextKind::Message, "", &"あ".repeat(260)),
            ["a.cst:0: 260 characters, and the game reads up to 259"]
        );
    }

    /// The export of the script with some messages translated.
    fn translated(texts: &[(usize, &str)]) -> Catalog {
        let mut catalog = export("a.cst", &script(), "", None);
        for &(i, text) in texts {
            catalog.messages[i].string = text.to_owned();
        }
        catalog
    }

    fn apply(catalog: &Catalog, charmap: Option<&CharMap>) -> Applied {
        // Through its file, as a translator would give it back.
        let catalog = Catalog::parse(&catalog.write()).unwrap();
        let mut translation = Translation::default();
        assert_eq!(translation.add_catalog("a.po", &catalog), []);
        assert_eq!(translation.unknown_members(["a.cst"]), []);
        assert_eq!(translation.unknown_members(["b.cst"]).len(), 1);
        translation.apply("a.cst", &script(), charmap)
    }

    #[test]
    fn translations_are_applied() {
        let catalog = translated(&[
            (0, "Light_or_heavy?"),
            (2, "Amane"),
            (3, "\\fnHm?\\@"),
            (5, "¿Qué?"),
            (6, "(:Run away)"),
        ]);
        let applied = apply(&catalog, None);
        assert_eq!(
            applied.issues,
            [Issue::Encoding {
                context: "a.cst:9".into(),
                error: EncodeError::Unmappable("¿é".into())
            }]
        );
        assert_eq!(
            (applied.progress.translated, applied.progress.total),
            (4, 8)
        );
        let back = Cst::parse(&applied.script.to_bytes()).unwrap();
        assert_eq!(back, applied.script);
        let mut expected = script();
        for (line, text) in [
            (0, "scene Light_or_heavy?"),
            (4, "Amane"),
            (5, "\\fnHm?\\@"),
            (10, "Amane"),
            (13, "0 ama06a (:Run away)"),
        ] {
            expected.lines[line].text = text.into();
        }
        assert_eq!(back, expected);

        let map = CharMap::parse("¿=ｱ\né=ｲ\n").unwrap();
        let applied = apply(&catalog, Some(&map));
        assert_eq!(applied.progress.replaced, 1);
        assert_eq!(applied.script.lines[9].text, encode_sjis("ｱQuｲ?").unwrap());
        // Only the line break is gone.
        assert_eq!(applied.issues, []);
    }

    #[test]
    fn problems_are_reported() {
        let mut catalog = translated(&[
            (0, "A title"),
            (1, "　"),
            (2, "x"),
            (3, "no code"),
            (4, "two\nlines"),
            (6, "Run away"),
            (7, "z"),
        ]);
        catalog.messages[2].id = "other".into();
        catalog.messages[7].context = Some("a.cst:16".into());
        let applied = apply(&catalog, None);
        assert!(
            matches!(
                applied.issues[..],
                [
                    Issue::Cut { .. },
                    Issue::Encoding {
                        error: EncodeError::Blank,
                        ..
                    },
                    Issue::Stale { .. },
                    Issue::Codes { .. },
                    Issue::Encoding {
                        error: EncodeError::Control('\n'),
                        ..
                    },
                    Issue::Cut { .. },
                    Issue::UnknownEntry { .. }
                ]
            ),
            "{:?}",
            applied.issues
        );
        assert_eq!(applied.progress.translated, 3);

        catalog.messages[0].context = Some("a.cst".into());
        let issues = Translation::default().add_catalog("a.po", &catalog);
        assert!(matches!(issues[..], [Issue::BadContext { .. }]));
    }

    #[test]
    fn python_text_files_fill_a_catalog() {
        let (texts, warnings) = read_txt(
            "\u{feff}# name\r\n0004|Amane\r\n0005|\n0007|なに？」\n0009|a\\nb|c\n0010|Ama\n0003|x\nbad\n",
        );
        assert_eq!(texts[&9], "a\\nb|c");
        assert_eq!(warnings, ["line 8: not LINE|TEXT"]);
        let mut catalog = translated(&[]);
        let warnings = fill_from_txt(&mut catalog, &script(), texts, None);
        assert_eq!(
            warnings,
            [
                "10: 天音 is \"Ama\" here and \"Amane\" before, which is used",
                "5: empty; the original is kept",
                "3: not a text of the script"
            ]
        );
        let strings: Vec<_> = catalog.messages.iter().map(|m| m.string.as_str()).collect();
        assert_eq!(strings, ["", "", "Amane", "", "", "a\\nb|c", "", ""]);
    }
}
