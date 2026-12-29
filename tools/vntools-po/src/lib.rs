//! A small reader and writer for gettext PO files.
//!
//! PO is the format translation tools understand (Poedit, Weblate,
//! Crowdin, OmegaT, Lokalize), so the engines in VNTools-rs export their
//! text as PO catalogs and read translations back from them.
//!
//! Supported: the header entry, `msgctxt`, `msgid`, `msgstr`, multi-line
//! strings, translator comments (`# `), extracted comments (`#.`),
//! references (`#:`), flags (`#,`) and obsolete entries (`#~`, skipped).
//! Plural forms (`msgid_plural`, `msgstr[n]`) are rejected: game scripts
//! do not need them.

use std::fmt::Write as _;

pub mod charmap;
pub mod txt;

pub use charmap::CharMap;

use thiserror::Error;

/// A parse error, with the 1-based line where it was found.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("line {line}: {message}")]
pub struct PoError {
    pub line: usize,
    pub message: String,
}

/// One translatable message.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Message {
    /// `msgctxt`: tells apart messages with the same source text. The
    /// engines store the location of the text here.
    pub context: Option<String>,
    /// `msgid`: the source text.
    pub id: String,
    /// `msgstr`: the translation; empty when untranslated.
    pub string: String,
    /// `# ` lines, written by translators.
    pub translator_comments: Vec<String>,
    /// `#.` lines, written by the extractor (role, speaker...).
    pub extracted_comments: Vec<String>,
    /// `#:` references, one per item.
    pub references: Vec<String>,
    /// `#,` flags, such as `fuzzy`.
    pub flags: Vec<String>,
}

impl Message {
    /// Whether the translation is marked as needing review. Fuzzy
    /// translations are not used, like gettext does.
    pub fn is_fuzzy(&self) -> bool {
        self.flags.iter().any(|f| f == "fuzzy")
    }

    /// Whether the message has a usable translation.
    pub fn is_translated(&self) -> bool {
        !self.string.is_empty() && !self.is_fuzzy()
    }
}

/// A PO file: the header and its messages, in file order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Catalog {
    /// Header fields (`Name: value`), in order.
    pub header: Vec<(String, String)>,
    /// Comments written above the header entry.
    pub header_comments: Vec<String>,
    pub messages: Vec<Message>,
}

impl Catalog {
    /// The value of a header field (case-insensitive name).
    pub fn header_field(&self, name: &str) -> Option<&str> {
        self.header
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    /// Sets a header field, replacing an existing one.
    pub fn set_header_field(&mut self, name: &str, value: &str) {
        match self
            .header
            .iter_mut()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
        {
            Some((_, v)) => *v = value.into(),
            None => self.header.push((name.into(), value.into())),
        }
    }

    /// Parses a PO file.
    pub fn parse(text: &str) -> Result<Self, PoError> {
        Parser::default().run(text)
    }

    /// Writes the catalog as a PO file.
    pub fn write(&self) -> String {
        let mut out = String::new();
        for c in &self.header_comments {
            write_comment(&mut out, "#", c);
        }
        let header: String = self
            .header
            .iter()
            .map(|(k, v)| format!("{k}: {v}\n"))
            .collect();
        write_field(&mut out, "msgid", "");
        write_field(&mut out, "msgstr", &header);
        for m in &self.messages {
            out.push('\n');
            for c in &m.translator_comments {
                write_comment(&mut out, "#", c);
            }
            for c in &m.extracted_comments {
                write_comment(&mut out, "#.", c);
            }
            if !m.references.is_empty() {
                let _ = writeln!(out, "#: {}", m.references.join(" "));
            }
            if !m.flags.is_empty() {
                let _ = writeln!(out, "#, {}", m.flags.join(", "));
            }
            if let Some(context) = &m.context {
                write_field(&mut out, "msgctxt", context);
            }
            write_field(&mut out, "msgid", &m.id);
            write_field(&mut out, "msgstr", &m.string);
        }
        out
    }
}

fn write_comment(out: &mut String, marker: &str, text: &str) {
    for line in text.split('\n') {
        if line.is_empty() {
            let _ = writeln!(out, "{marker}");
        } else {
            let _ = writeln!(out, "{marker} {line}");
        }
    }
}

/// Writes `keyword "text"`, split after each newline like gettext does.
fn write_field(out: &mut String, keyword: &str, text: &str) {
    let parts: Vec<&str> = text.split_inclusive('\n').collect();
    if parts.len() <= 1 {
        let _ = writeln!(out, "{keyword} \"{}\"", escape(text));
    } else {
        let _ = writeln!(out, "{keyword} \"\"");
        for part in parts {
            let _ = writeln!(out, "\"{}\"", escape(part));
        }
    }
}

/// Escapes a string for a PO quoted literal.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out
}

/// Reads one quoted literal (`"..."`), returning its unescaped value.
fn unquote(literal: &str, line: usize) -> Result<String, PoError> {
    let err = |message: &str| PoError {
        line,
        message: message.into(),
    };
    let inner = literal
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .filter(|_| literal.len() >= 2)
        .ok_or_else(|| err("expected a quoted string"))?;
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some('\\') => out.push('\\'),
                Some('"') => out.push('"'),
                Some('a') => out.push('\u{7}'),
                Some('b') => out.push('\u{8}'),
                Some('f') => out.push('\u{c}'),
                Some('v') => out.push('\u{b}'),
                Some(other) => return Err(err(&format!("unknown escape \\{other}"))),
                None => return Err(err("string ends with a backslash")),
            },
            '"' => return Err(err("unescaped quote inside a string")),
            c => out.push(c),
        }
    }
    Ok(out)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Context,
    Id,
    Str,
}

#[derive(Default)]
struct Parser {
    catalog: Catalog,
    current: Message,
    /// The field the last string belongs to (continuation lines append).
    field: Option<Field>,
    has_id: bool,
    has_str: bool,
    /// Line of the current entry's first line, for error messages.
    start: usize,
}

impl Parser {
    fn run(mut self, text: &str) -> Result<Catalog, PoError> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        for (i, raw) in text.lines().enumerate() {
            let line_no = i + 1;
            let line = raw.trim();
            if line.is_empty() {
                continue;
            }
            if let Some(rest) = line.strip_prefix('#') {
                if self.field.is_some() {
                    self.finish()?;
                }
                if self.start == 0 {
                    self.start = line_no;
                }
                self.comment(rest);
                continue;
            }
            let (keyword, rest) = match line.find(|c: char| c.is_whitespace()) {
                _ if line.starts_with('"') => ("", line),
                Some(at) => (&line[..at], line[at..].trim_start()),
                None => (line, ""),
            };
            match keyword {
                "" => {
                    let value = unquote(rest, line_no)?;
                    match self.field {
                        Some(Field::Context) => {
                            self.current
                                .context
                                .get_or_insert_default()
                                .push_str(&value);
                        }
                        Some(Field::Id) => self.current.id.push_str(&value),
                        Some(Field::Str) => self.current.string.push_str(&value),
                        None => {
                            return Err(PoError {
                                line: line_no,
                                message: "string outside an entry".into(),
                            });
                        }
                    }
                }
                "msgctxt" => {
                    if self.field.is_some() {
                        self.finish()?;
                    }
                    if self.start == 0 {
                        self.start = line_no;
                    }
                    self.current.context = Some(unquote(rest, line_no)?);
                    self.field = Some(Field::Context);
                }
                "msgid" => {
                    if matches!(self.field, Some(Field::Id | Field::Str)) {
                        self.finish()?;
                    }
                    if self.start == 0 {
                        self.start = line_no;
                    }
                    self.current.id = unquote(rest, line_no)?;
                    self.has_id = true;
                    self.field = Some(Field::Id);
                }
                "msgstr" => {
                    if self.field != Some(Field::Id) {
                        return Err(PoError {
                            line: line_no,
                            message: "msgstr without msgid".into(),
                        });
                    }
                    self.current.string = unquote(rest, line_no)?;
                    self.has_str = true;
                    self.field = Some(Field::Str);
                }
                k if k == "msgid_plural" || k.starts_with("msgstr[") => {
                    return Err(PoError {
                        line: line_no,
                        message: "plural forms are not supported".into(),
                    });
                }
                other => {
                    return Err(PoError {
                        line: line_no,
                        message: format!("unknown keyword {other:?}"),
                    });
                }
            }
        }
        if self.field.is_some() || self.start != 0 {
            self.finish()?;
        }
        Ok(self.catalog)
    }

    fn comment(&mut self, rest: &str) {
        let (kind, text) = match rest.chars().next() {
            Some(c @ ('.' | ':' | ',' | '~' | '|')) => (c, rest[1..].trim()),
            _ => (' ', rest.strip_prefix(' ').unwrap_or(rest)),
        };
        let m = &mut self.current;
        match kind {
            '.' => m.extracted_comments.push(text.into()),
            ':' => m
                .references
                .extend(text.split_whitespace().map(String::from)),
            ',' => m.flags.extend(
                text.split(',')
                    .map(str::trim)
                    .filter(|f| !f.is_empty())
                    .map(String::from),
            ),
            // Obsolete entries and previous strings are dropped.
            '~' | '|' => {}
            _ => m.translator_comments.push(text.into()),
        }
    }

    fn finish(&mut self) -> Result<(), PoError> {
        let message = std::mem::take(&mut self.current);
        let (has_id, has_str) = (self.has_id, self.has_str);
        let start = self.start;
        self.field = None;
        self.has_id = false;
        self.has_str = false;
        self.start = 0;
        if !has_id {
            // Comments with no entry (such as obsolete entries).
            return Ok(());
        }
        if !has_str {
            return Err(PoError {
                line: start,
                message: "entry without msgstr".into(),
            });
        }
        if message.id.is_empty() && message.context.is_none() {
            if !self.catalog.header.is_empty() || !self.catalog.messages.is_empty() {
                return Err(PoError {
                    line: start,
                    message: "second header entry".into(),
                });
            }
            self.catalog.header_comments = message.translator_comments;
            self.catalog.header = message
                .string
                .lines()
                .filter_map(|l| l.split_once(':'))
                .map(|(k, v)| (k.trim().into(), v.trim().into()))
                .collect();
        } else {
            self.catalog.messages.push(message);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"# Spanish translation
msgid ""
msgstr ""
"Content-Type: text/plain; charset=UTF-8\n"
"Language: es\n"

#. dialogue
#. speaker: 【奈川】
#: hiro01.obj:24
msgctxt "hiro01:35"
msgid "しかもドアの窓には"
msgstr "Y encima, en la ventana"

# check the tone
#, fuzzy
msgctxt "hiro01:36"
msgid ""
"line one\n"
"\\nmarker \"quoted\""
msgstr "una"

#~ msgid "old"
#~ msgstr "viejo"
"#;

    #[test]
    fn parses_header_and_messages() {
        let catalog = Catalog::parse(SAMPLE).unwrap();
        assert_eq!(catalog.header_comments, ["Spanish translation"]);
        assert_eq!(catalog.header_field("language"), Some("es"));
        assert_eq!(catalog.messages.len(), 2);

        let first = &catalog.messages[0];
        assert_eq!(first.context.as_deref(), Some("hiro01:35"));
        assert_eq!(first.id, "しかもドアの窓には");
        assert_eq!(first.string, "Y encima, en la ventana");
        assert_eq!(first.extracted_comments, ["dialogue", "speaker: 【奈川】"]);
        assert_eq!(first.references, ["hiro01.obj:24"]);
        assert!(first.is_translated());

        let second = &catalog.messages[1];
        assert_eq!(second.id, "line one\n\\nmarker \"quoted\"");
        assert_eq!(second.translator_comments, ["check the tone"]);
        assert!(second.is_fuzzy());
        assert!(!second.is_translated());
    }

    #[test]
    fn round_trips() {
        let catalog = Catalog::parse(SAMPLE).unwrap();
        let again = Catalog::parse(&catalog.write()).unwrap();
        assert_eq!(catalog, again);
    }

    #[test]
    fn writes_multi_line_strings_like_gettext() {
        let catalog = Catalog {
            messages: vec![Message {
                id: "a\nb".into(),
                ..Message::default()
            }],
            ..Catalog::default()
        };
        assert!(catalog.write().contains("msgid \"\"\n\"a\\n\"\n\"b\"\n"));
    }

    #[test]
    fn reports_errors_with_line_numbers() {
        let err = Catalog::parse("msgid \"a\"\nmsgstr \"b\\q\"\n").unwrap_err();
        assert_eq!(err.line, 2);
        let err = Catalog::parse("msgid \"a\"\n\nmsgid \"b\"\nmsgstr \"\"\n").unwrap_err();
        assert_eq!(err.message, "entry without msgstr");
        assert!(Catalog::parse("msgid \"a\"\nmsgid_plural \"b\"\n").is_err());
        assert!(Catalog::parse("msgstr \"a\"\n").is_err());
        assert!(Catalog::parse("\"loose\"\n").is_err());
        assert!(Catalog::parse("msgid \"a\nmsgstr \"\"\n").is_err());
    }

    #[test]
    fn accepts_a_byte_order_mark_and_crlf() {
        let catalog = Catalog::parse("\u{feff}msgid \"a\"\r\nmsgstr \"b\"\r\n").unwrap();
        assert_eq!(catalog.messages[0].string, "b");
    }
}
