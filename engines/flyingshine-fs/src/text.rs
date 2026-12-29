//! The translatable text of the scripts, and translations as PO files.
//!
//! Every text line and every `>` line is one message: the engine starts a
//! new row for each script line and wraps it by itself. A message's context
//! is `<script>:<line>`, the 1-based line number as `vntools fs disasm`
//! lists it, and its `msgid` is the original text, so stale translations
//! are detected ([`Translation::apply`]).
//!
//! The engine cuts a text at the first `/` found at an even byte offset
//! (counted after the `>` of a `>` line): the rest is a note for the
//! writers, never shown. It is left out of the `msgid`, listed in a
//! comment, and kept after the translation when the script is rebuilt.
//!
//! # Encoding a translation
//!
//! The engine draws text two bytes at a time, one cell per two bytes, so a
//! translation is written into the script ([`encode_text`]) as:
//!
//! * Shift-JIS (code page 932); a character it lacks is an error;
//! * single-byte characters (ASCII, half-width kana) two to a cell: a run of
//!   them of odd length gets a space after it, so every double-byte
//!   character starts at an even offset;
//! * `/` becomes `／`, since a `/` at an even offset would cut the text;
//! * in a text line, a first character that would make the engine read the
//!   line as a command or skip it (`GO`, `TP`, `IF`, `$`, a digit, `>`,
//!   `:`…) becomes its full-width form.
//!
//! Shift-JIS has no accented Latin letters, `¿` or `¡`. They are an error
//! unless the translation is folded ([`fold`]): then each character
//! Shift-JIS lacks is replaced by its plain form where there is one.

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;

use vntools_po::{Catalog, Message};

use crate::script::{MAX_LINE, MAX_SCRIPT, Script, Statement};

/// How a text is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// A plain text line (`Cmd_Text`).
    Text,
    /// A `>` line, shown in another window style (`Cmd_TextGt`).
    TextGt,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Text => "text",
            Kind::TextGt => "text>",
        }
    }
}

/// One translatable text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEntry {
    /// 1-based line number in the script.
    pub line: usize,
    pub kind: Kind,
    /// The text shown, decoded from Shift-JIS (the note left out).
    pub text: String,
    /// The note, from its `/` on, as stored (empty if none).
    pub note: Vec<u8>,
    /// For a text line written `name「…」`, the name.
    pub speaker: Option<String>,
}

/// The script key of a member name: its stem, lowercased.
pub fn script_key(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let stem = match base.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => base,
    };
    stem.to_lowercase()
}

/// Decodes Shift-JIS (code page 932).
pub fn decode(bytes: &[u8]) -> String {
    encoding_rs::SHIFT_JIS
        .decode_without_bom_handling(bytes)
        .0
        .into_owned()
}

/// Splits a text at the first `/` at an even offset: (shown, note).
pub fn split_note(text: &[u8]) -> (&[u8], &[u8]) {
    let at = (0..text.len())
        .step_by(2)
        .find(|&i| text[i] == b'/')
        .unwrap_or(text.len());
    text.split_at(at)
}

/// The speaker of a line written `name「…」` or `name『…』` (the whole
/// line): a prefix of at most six characters without spaces or
/// punctuation.
fn speaker(text: &str) -> Option<String> {
    let open = text.find(['「', '『'])?;
    let name = &text[..open];
    let plain = !name.is_empty()
        && text.ends_with(['」', '』'])
        && name.chars().count() <= 6
        && !name
            .chars()
            .any(|c| c.is_whitespace() || "。、…―！？「」『』（）".contains(c));
    plain.then(|| name.to_string())
}

/// The texts of a script, in line order.
pub fn entries(script: &Script) -> Vec<TextEntry> {
    let mut out = Vec::new();
    for (i, line) in script.lines.iter().enumerate() {
        let (kind, text) = match line.statement() {
            Statement::Text(t) => (Kind::Text, t),
            Statement::TextGt(t) => (Kind::TextGt, t),
            _ => continue,
        };
        let (shown, note) = split_note(text);
        let text = decode(shown);
        let speaker = match kind {
            Kind::Text => speaker(&text),
            Kind::TextGt => None,
        };
        out.push(TextEntry {
            line: i + 1,
            kind,
            text,
            note: note.to_vec(),
            speaker,
        });
    }
    out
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
    for entry in entries(script) {
        let mut comments = vec![entry.kind.name().to_string()];
        if let Some(speaker) = &entry.speaker {
            comments.push(format!("speaker: {speaker}"));
        }
        if !entry.note.is_empty() {
            comments.push(format!("note (kept, never shown): {}", decode(&entry.note)));
        }
        catalog.messages.push(Message {
            context: Some(format!("{key}:{}", entry.line)),
            id: entry.text,
            extracted_comments: comments,
            references: vec![format!("{name}:{}", entry.line)],
            ..Message::default()
        });
    }
    catalog
}

/// The plain form of a character Shift-JIS lacks: Latin letters without
/// their accents, inverted marks dropped, typographic quotes and dashes as
/// ASCII. `None` if there is none.
fn plain(c: char) -> Option<&'static str> {
    Some(match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => "a",
        'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' | 'Ā' | 'Ă' | 'Ą' => "A",
        'ç' | 'ć' | 'č' => "c",
        'Ç' | 'Ć' | 'Č' => "C",
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ę' | 'ě' => "e",
        'È' | 'É' | 'Ê' | 'Ë' | 'Ē' | 'Ę' | 'Ě' => "E",
        'ì' | 'í' | 'î' | 'ï' | 'ī' => "i",
        'Ì' | 'Í' | 'Î' | 'Ï' | 'Ī' => "I",
        'ñ' | 'ń' | 'ň' => "n",
        'Ñ' | 'Ń' | 'Ň' => "N",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ő' => "o",
        'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ø' | 'Ō' | 'Ő' => "O",
        'ù' | 'ú' | 'û' | 'ü' | 'ū' | 'ů' | 'ű' => "u",
        'Ù' | 'Ú' | 'Û' | 'Ü' | 'Ū' | 'Ů' | 'Ű' => "U",
        'ý' | 'ÿ' => "y",
        'Ý' | 'Ÿ' => "Y",
        'š' | 'ś' => "s",
        'Š' | 'Ś' => "S",
        'ž' | 'ź' | 'ż' => "z",
        'Ž' | 'Ź' | 'Ż' => "Z",
        'ł' => "l",
        'Ł' => "L",
        'ř' => "r",
        'Ř' => "R",
        'ď' => "d",
        'Ď' => "D",
        'ť' => "t",
        'Ť' => "T",
        'æ' => "ae",
        'Æ' => "AE",
        'œ' => "oe",
        'Œ' => "OE",
        'ß' => "ss",
        '¿' | '¡' => "",
        '«' | '»' | '“' | '”' | '„' => "\"",
        '‘' | '’' | '‚' => "'",
        '–' | '—' => "-",
        _ => return None,
    })
}

/// A translation with every character Shift-JIS lacks replaced by its
/// plain form, where there is one (`¿Señor?` → `Senor?`); characters with
/// no plain form are left for [`encode_text`] to report.
pub fn fold(text: &str) -> std::borrow::Cow<'_, str> {
    if text.chars().all(|c| encode_char(c).is_some()) {
        return std::borrow::Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match (encode_char(c), plain(c)) {
            (None, Some(p)) => out.push_str(p),
            _ => out.push(c),
        }
    }
    std::borrow::Cow::Owned(out)
}

/// Why a translation cannot be written into a script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EncodeError {
    /// Characters Shift-JIS lacks.
    Unmappable(String),
    /// A line break: one message is one line (the engine wraps by itself).
    LineBreak,
}

impl fmt::Display for EncodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unmappable(chars) => write!(f, "Shift-JIS has no {chars:?}"),
            Self::LineBreak => f.write_str("holds a line break (one message is one line)"),
        }
    }
}

/// The full-width form of an ASCII character, if it has one.
fn full_width(c: char) -> Option<char> {
    match c {
        ' ' => Some('\u{3000}'),
        '!'..='~' => char::from_u32(c as u32 - 0x21 + 0xff01),
        _ => None,
    }
}

/// Shift-JIS bytes of one character, if it has them.
fn encode_char(c: char) -> Option<Vec<u8>> {
    let mut buf = [0u8; 4];
    let (bytes, _, errors) = encoding_rs::SHIFT_JIS.encode(c.encode_utf8(&mut buf));
    (!errors).then(|| bytes.into_owned())
}

fn encode_chars(chars: impl Iterator<Item = char>) -> Result<Vec<u8>, EncodeError> {
    let mut out = Vec::new();
    let mut run = 0usize;
    let mut missing = String::new();
    for c in chars {
        if matches!(c, '\r' | '\n') {
            return Err(EncodeError::LineBreak);
        }
        let c = if c == '/' { '／' } else { c };
        let Some(bytes) = encode_char(c) else {
            if !missing.contains(c) {
                missing.push(c);
            }
            continue;
        };
        if bytes.len() == 1 {
            run += 1;
        } else {
            if run % 2 == 1 {
                out.push(b' ');
            }
            run = 0;
        }
        out.extend_from_slice(&bytes);
    }
    if run % 2 == 1 {
        out.push(b' ');
    }
    if missing.is_empty() {
        Ok(out)
    } else {
        Err(EncodeError::Unmappable(missing))
    }
}

/// The bytes a translation takes in a script (without the `>` of a `>`
/// line); see the module documentation. Always of even length.
pub fn encode_text(text: &str, kind: Kind) -> Result<Vec<u8>, EncodeError> {
    let bytes = encode_chars(text.chars())?;
    if kind == Kind::TextGt || matches!(Statement::parse(&bytes), Statement::Text(_)) {
        return Ok(bytes);
    }
    let mut chars = text.chars();
    let first = chars.next().and_then(full_width);
    match first {
        Some(first) => encode_chars(std::iter::once(first).chain(chars)),
        None => Ok(bytes),
    }
}

/// A problem found in a translation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Issue {
    /// A PO file could not be read or parsed.
    File { file: String, error: String },
    /// A message whose context is not `<script>:<line>`.
    BadContext { file: String, context: String },
    /// A translation for a script the game does not have.
    UnknownScript { script: String },
    /// A translation for a line that holds no text.
    UnknownEntry { script: String, line: usize },
    /// The original text changed: the translation was made for another
    /// version of the script. It is not applied.
    Stale {
        script: String,
        line: usize,
        expected: String,
        found: String,
    },
    /// The translation cannot be written as Shift-JIS on one line. It is
    /// not applied.
    Encoding {
        script: String,
        line: usize,
        error: EncodeError,
    },
    /// The rebuilt line is longer than the engine reads. It is not applied.
    LineTooLong {
        script: String,
        line: usize,
        bytes: usize,
    },
    /// The rebuilt script is larger than the engine's buffer.
    ScriptTooLarge { script: String, bytes: usize },
}

impl fmt::Display for Issue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File { file, error } => write!(f, "{file}: {error}"),
            Self::BadContext { file, context } => {
                write!(f, "{file}: context {context:?} is not <script>:<line>")
            }
            Self::UnknownScript { script } => write!(f, "{script}: no such script"),
            Self::UnknownEntry { script, line } => {
                write!(f, "{script}:{line}: not a text line of the script")
            }
            Self::Stale {
                script,
                line,
                expected,
                found,
            } => write!(
                f,
                "{script}:{line}: original changed (translated {expected:?}, game has {found:?}); skipped"
            ),
            Self::Encoding {
                script,
                line,
                error,
            } => write!(f, "{script}:{line}: {error}; skipped"),
            Self::LineTooLong {
                script,
                line,
                bytes,
            } => write!(
                f,
                "{script}:{line}: {bytes} bytes, the engine reads at most {MAX_LINE}; skipped"
            ),
            Self::ScriptTooLarge { script, bytes } => write!(
                f,
                "{script}: rebuilt script is {bytes} bytes, the engine holds at most {MAX_SCRIPT}"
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

/// Progress of a script's translation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Progress {
    /// Translatable texts.
    pub total: usize,
    /// Texts with a translation that was applied.
    pub translated: usize,
    /// Of those, texts changed by folding (see [`fold`]).
    pub folded: usize,
}

/// Translations for a game, keyed by script and line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Translation {
    scripts: BTreeMap<String, BTreeMap<usize, Translated>>,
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
                .and_then(|(s, l)| Some((s, l.parse::<usize>().ok()?)))
                .filter(|(s, _)| !s.is_empty());
            let Some((script, line)) = parsed else {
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
                line,
                Translated {
                    source: m.id.clone(),
                    text: m.string.clone(),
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

    /// `script` (named `name`) with its translations written in. Each
    /// translated line keeps its line ending and its note; stale or
    /// unwritable translations are skipped and reported, and so is a
    /// rebuilt script too large for the engine (the script is still
    /// returned: the caller decides). With `fold`, translations are folded
    /// first ([`fold`]).
    pub fn apply(&self, name: &str, script: &Script, fold: bool) -> (Script, Progress, Vec<Issue>) {
        let key = script_key(name);
        let found = entries(script);
        let mut progress = Progress {
            total: found.len(),
            ..Progress::default()
        };
        let mut out = script.clone();
        let mut issues = Vec::new();
        let Some(texts) = self.scripts.get(&key) else {
            return (out, progress, issues);
        };
        let by_line: BTreeMap<usize, &TextEntry> = found.iter().map(|e| (e.line, e)).collect();
        for (&line, t) in texts {
            let Some(entry) = by_line.get(&line) else {
                issues.push(Issue::UnknownEntry {
                    script: key.clone(),
                    line,
                });
                continue;
            };
            if entry.text != t.source {
                issues.push(Issue::Stale {
                    script: key.clone(),
                    line,
                    expected: t.source.clone(),
                    found: entry.text.clone(),
                });
                continue;
            }
            let mut body = match entry.kind {
                Kind::Text => Vec::new(),
                Kind::TextGt => b">".to_vec(),
            };
            let text = if fold {
                self::fold(&t.text)
            } else {
                std::borrow::Cow::Borrowed(t.text.as_str())
            };
            let folded = text != t.text;
            match encode_text(&text, entry.kind) {
                Ok(bytes) => body.extend_from_slice(&bytes),
                Err(error) => {
                    issues.push(Issue::Encoding {
                        script: key.clone(),
                        line,
                        error,
                    });
                    continue;
                }
            }
            body.extend_from_slice(&entry.note);
            if body.len() > MAX_LINE {
                issues.push(Issue::LineTooLong {
                    script: key.clone(),
                    line,
                    bytes: body.len(),
                });
                continue;
            }
            out.lines[line - 1].body = body;
            progress.translated += 1;
            progress.folded += usize::from(folded);
        }
        // Line offsets follow the new lengths.
        let mut offset = 0;
        for line in &mut out.lines {
            line.offset = offset;
            offset += line.body.len() + line.end.bytes().len();
        }
        if offset > MAX_SCRIPT {
            issues.push(Issue::ScriptTooLarge {
                script: key.clone(),
                bytes: offset,
            });
        }
        (out, progress, issues)
    }

    /// Issues for translated scripts that are not among `names`.
    pub fn unknown_scripts<'a>(&self, names: impl IntoIterator<Item = &'a str>) -> Vec<Issue> {
        let known: std::collections::BTreeSet<String> = names.into_iter().map(script_key).collect();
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

    fn sjis(text: &str) -> Vec<u8> {
        encoding_rs::SHIFT_JIS.encode(text).0.into_owned()
    }

    #[test]
    fn notes_start_at_an_even_offset() {
        let line = sjis("あい/（淡々と）");
        let (shown, note) = split_note(&line);
        assert_eq!(decode(shown), "あい");
        assert_eq!(decode(note), "/（淡々と）");
        // At an odd offset a `/` is shown.
        assert_eq!(split_note(b"a/b"), (&b"a/b"[..], &b""[..]));
    }

    #[test]
    fn speakers() {
        assert_eq!(speaker("太一「……」").as_deref(), Some("太一"));
        assert_eq!(speaker("「……」"), None);
        assert_eq!(speaker("ふたつの球体が弾む。"), None);
        assert_eq!(speaker("俺は言った。「待て」"), None);
    }

    #[test]
    fn export_lists_text_and_gt_lines() {
        let data = sjis("TP\r\n太一「よし」/*\r\n>かくはん\r\nGL 1 a\r\n");
        let catalog = export("CCB1101.dsf", &Script::parse(&data), "es");
        let ids: Vec<_> = catalog
            .messages
            .iter()
            .map(|m| (m.context.as_deref().unwrap(), m.id.as_str()))
            .collect();
        assert_eq!(
            ids,
            [("ccb1101:2", "太一「よし」"), ("ccb1101:3", "かくはん")]
        );
        assert!(catalog.messages[0].extracted_comments[1].contains("太一"));
        assert!(catalog.messages[0].extracted_comments[2].ends_with("/*"));
    }

    #[test]
    fn encoding_pads_odd_single_byte_runs() {
        assert_eq!(encode_text("Hi", Kind::Text).unwrap(), b"Hi");
        assert_eq!(encode_text("Hey", Kind::Text).unwrap(), b"Hey ");
        let mixed = encode_text("Taichi「OK」", Kind::Text).unwrap();
        assert_eq!(mixed, sjis("Taichi「OK」"));
        let odd = encode_text("Tai「O」", Kind::Text).unwrap();
        assert_eq!(odd, sjis("Tai 「O 」"));
        assert_eq!(encode_text("a/b", Kind::Text).unwrap(), sjis("a ／b "));
        for text in ["Hey", "Tai「O」", "ｱｲｳ", "x", ""] {
            assert_eq!(encode_text(text, Kind::Text).unwrap().len() % 2, 0);
        }
    }

    #[test]
    fn encoding_keeps_text_lines_text() {
        // `GO`, a digit, `$`, `>`, `:` would make another statement.
        assert_eq!(
            encode_text("GO away", Kind::Text).unwrap(),
            sjis("ＧO away")
        );
        assert_eq!(encode_text("3 days", Kind::Text).unwrap(), sjis("３ days "));
        assert_eq!(encode_text(">_<", Kind::Text).unwrap(), sjis("＞_<"));
        assert_eq!(encode_text("Go", Kind::Text).unwrap(), b"Go");
        // A `>` line is text whatever it starts with.
        assert_eq!(encode_text("GO", Kind::TextGt).unwrap(), b"GO");
    }

    #[test]
    fn encoding_errors() {
        assert_eq!(encode_text("a\nb", Kind::Text), Err(EncodeError::LineBreak));
        assert_eq!(
            encode_text("ñandú ñ", Kind::Text),
            Err(EncodeError::Unmappable("ñú".into()))
        );
    }

    #[test]
    fn folding() {
        assert_eq!(fold("¿Señor? «Sí», dijo—ÁÉ"), "Senor? \"Si\", dijo-AE");
        // What Shift-JIS has is kept: `…`, `×`, Japanese.
        assert_eq!(fold("…×太一"), "…×太一");
        // No plain form: left for encode_text to report.
        assert_eq!(fold("ŋ"), "ŋ");

        let data = sjis("太一「よし」\r\n");
        let script = Script::parse(&data);
        let mut catalog = export("x.dsf", &script, "es");
        catalog.messages[0].string = "Taichi「¡Sí!」".into();
        let mut translation = Translation::new();
        translation.add_catalog("x.po", &catalog);
        let (_, progress, issues) = translation.apply("x.dsf", &script, false);
        assert_eq!((progress.translated, issues.len()), (0, 1));
        let (out, progress, issues) = translation.apply("x.dsf", &script, true);
        assert_eq!((progress.translated, progress.folded), (1, 1));
        assert!(issues.is_empty());
        assert_eq!(out.to_bytes(), sjis("Taichi「Si! 」\r\n"));
    }

    #[test]
    fn apply_rebuilds_lines() {
        let data = sjis("TP\r\n太一「よし」/*\r\n>かくはん\r\n見里「はい」\n");
        let script = Script::parse(&data);
        let mut catalog = export("x.dsf", &script, "en");
        catalog.messages[0].string = "Taichi「Okay」".into();
        catalog.messages[1].string = "Stir".into();
        catalog.messages[2].id = "changed".into();
        catalog.messages[2].string = "Misato「Yes」".into();
        let mut translation = Translation::new();
        assert!(translation.add_catalog("x.po", &catalog).is_empty());
        let (out, progress, issues) = translation.apply("X.dsf", &script, false);
        assert_eq!(
            progress,
            Progress {
                total: 3,
                translated: 2,
                folded: 0
            }
        );
        assert!(matches!(issues[..], [Issue::Stale { line: 4, .. }]));
        assert_eq!(
            out.to_bytes(),
            sjis("TP\r\nTaichi「Okay」/*\r\n>Stir\r\n見里「はい」\n")
        );
        assert_eq!(out.lines[2].offset, 4 + sjis("Taichi「Okay」/*\r\n").len());
    }
}
