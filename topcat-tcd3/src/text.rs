//! The translatable text of the scripts, and translations as PO files.
//!
//! Three kinds of text are shown to the player:
//!
//! * messages: a text record holding a `SET_NAME` name starts one, and it
//!   runs over the following text records (one per source line) up to the
//!   next name record or the first record that is not text (see
//!   `FORMATS.md`, "Messages");
//! * speaker names, the first argument of `SET_NAME` (all in `INIT`);
//! * choices, the first argument of `CASE`.
//!
//! A translation is a set of PO catalogs, one per script. Each message's
//! context is `<script>:<offset>`, the offset in hex of the record that
//! holds the text (for a message, its name record) as `vntools tcd3
//! disasm` lists them, and its `msgid` is the original in the markup below,
//! so stale translations can be detected ([`Translation::apply`]).
//!
//! # Markup
//!
//! A message is its source lines joined with `\n`. The voice (`@TALK`,
//! always first after the name) is not part of the text: it is listed in a
//! comment and kept from the original. The final `@LF` (wait for a click,
//! new page) is left out too and put back when a translation is applied.
//! Inside a line:
//!
//! * `[reading,text]` is ruby and `[text]` puts emphasis dots on the text;
//! * `@NAME` or `@NAME(arg, …)` is an inline command (`@CR`, `@FS(22)`,
//!   `@FSE`…); arguments are integers or `"strings"`;
//! * `\\`, `\[`, `\]`, `\@` and (inside brackets) `\,` stand for the
//!   characters themselves.
//!
//! Translations are kept as Unicode ([`Piece`]), so they are not limited to
//! the characters Shift-JIS can encode.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};
use std::path::Path;

pub use overflow_adv2::text::script_key;
use thiserror::Error;
use vntools_po::{Catalog, Message};

use crate::pack::decode_sjis;
use crate::script::{Arg, Body, Chunk, InlineCommand, Record, Script, Token, inline_name};

/// Opcodes of the records that carry text.
const TEXT: u16 = 0;
const SELECT: u16 = 4;
const CASE_SUB: u16 = 1;
const SET_NAME: u16 = 58;
/// Inline command codes handled apart.
const LF: u8 = 2;
const TALK: u8 = 17;

/// How a text is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Role {
    /// A message: dialogue or narration.
    Dialogue,
    /// A `SET_NAME` name, shown above the message window.
    Speaker,
    /// A `CASE` entry of a choice.
    Choice,
}

impl Role {
    /// Name used in the PO comments.
    pub fn name(self) -> &'static str {
        match self {
            Self::Dialogue => "dialogue",
            Self::Speaker => "speaker",
            Self::Choice => "choice",
        }
    }
}

/// An argument of an inline command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandArg {
    Int(i32),
    Str(String),
}

/// One piece of a line of text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    Text(String),
    /// `[reading,text]`: the reading drawn small above the text.
    Ruby {
        reading: String,
        text: String,
    },
    /// `[text]`: an emphasis dot above each character.
    Emphasis(String),
    /// `@NAME(args)`: an inline command (code as in
    /// [`crate::script::inline_name`]).
    Command {
        code: u8,
        args: Vec<CommandArg>,
    },
}

/// One line of a message (one source line, one text record).
pub type Line = Vec<Piece>;

/// A message as the engine shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialogueMessage {
    /// Offset of the name record.
    pub offset: usize,
    /// Index of the name record in [`Script::records`]; the lines are the
    /// records after it, up to `end` (exclusive).
    pub first_record: usize,
    pub end_record: usize,
    /// The `SET_NAME` name (`ＭＥＳ` for narration).
    pub speaker: String,
    /// The `@TALK` voice file, without extension (`VO\YUU\YUU_…`).
    pub voice: Option<String>,
    /// The lines, without the voice, the final `@LF` and empty lines after
    /// it.
    pub lines: Vec<Line>,
    /// Whether the message ended with `@LF` (new page after the click).
    pub page_break: bool,
}

/// One translatable text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEntry {
    /// Offset of the record that holds it (the name record of a message).
    pub offset: usize,
    pub role: Role,
    /// The text in markup.
    pub text: String,
    /// For dialogue, the name shown above it.
    pub speaker: Option<String>,
    /// For dialogue, the voice file.
    pub voice: Option<String>,
}

fn chunks(record: &Record) -> Option<Vec<&Chunk>> {
    match &record.body {
        Body::Text(chunks) => Some(
            chunks
                .iter()
                .filter(|c| !matches!(c, Chunk::LineBreak | Chunk::End))
                .collect(),
        ),
        _ => None,
    }
}

fn arg_string(arg: &Arg) -> Option<String> {
    match arg {
        Arg::Str(bytes) => Some(decode_sjis(bytes)),
        _ => None,
    }
}

fn command_arg(arg: &Arg) -> Option<CommandArg> {
    match arg {
        Arg::Str(bytes) => Some(CommandArg::Str(decode_sjis(bytes))),
        Arg::Expr(tokens) => match tokens.as_slice() {
            [Token::Int(n)] => Some(CommandArg::Int(*n)),
            _ => None,
        },
        Arg::Omitted => None,
    }
}

/// The pieces of a text chunk; `None` for a command with arguments the
/// markup cannot hold (expressions), which the game does not have.
fn piece(chunk: &Chunk) -> Option<Piece> {
    Some(match chunk {
        Chunk::Text(bytes) => Piece::Text(decode_sjis(bytes)),
        Chunk::Inline { code, args } => match (*code, args.as_slice()) {
            (InlineCommand::R, [reading, text]) => Piece::Ruby {
                reading: arg_string(reading)?,
                text: arg_string(text)?,
            },
            (InlineCommand::S, [text]) => Piece::Emphasis(arg_string(text)?),
            (code, args) => Piece::Command {
                code,
                args: args.iter().map(command_arg).collect::<Option<_>>()?,
            },
        },
        Chunk::LineBreak | Chunk::End => return None,
    })
}

/// The `SET_NAME` names of a set of scripts (they all live in `INIT`).
pub fn speaker_names<'a>(scripts: impl IntoIterator<Item = &'a Script>) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for record in scripts.into_iter().flat_map(|s| &s.records) {
        if let (SET_NAME, Body::Args(args)) = (record.opcode, &record.body)
            && let Some(name) = args.first().and_then(arg_string)
        {
            names.insert(name);
        }
    }
    names
}

/// The messages of a script, in order. `speakers` are the `SET_NAME`
/// names ([`speaker_names`]). Text records that start no message (which the
/// game does not have) are left out.
pub fn messages(script: &Script, speakers: &BTreeSet<String>) -> Vec<DialogueMessage> {
    let records = &script.records;
    let name_of = |k: usize| -> Option<String> {
        match chunks(&records[k])?.as_slice() {
            [Chunk::Text(t)] => Some(decode_sjis(t)).filter(|n| speakers.contains(n)),
            _ => None,
        }
    };
    let mut out = Vec::new();
    let mut k = 0;
    while k < records.len() {
        let Some(speaker) = (records[k].opcode == TEXT).then(|| name_of(k)).flatten() else {
            k += 1;
            continue;
        };
        let mut end = k + 1;
        while end < records.len() && records[end].opcode == TEXT && name_of(end).is_none() {
            end += 1;
        }
        let mut voice = None;
        let mut lines: Vec<Line> = Vec::new();
        let mut ok = true;
        for (n, record) in records[k + 1..end].iter().enumerate() {
            let mut line = Line::new();
            for (i, chunk) in chunks(record).unwrap_or_default().into_iter().enumerate() {
                if let Chunk::Inline { code: TALK, args } = chunk
                    && n == 0
                    && i == 0
                    && let [arg] = args.as_slice()
                    && let Some(file) = arg_string(arg)
                {
                    voice = Some(file);
                    continue;
                }
                match piece(chunk) {
                    // Empty text chunks (one record has them) draw nothing.
                    Some(Piece::Text(t)) if t.is_empty() => {}
                    Some(p) => line.push(p),
                    None => ok = false,
                }
            }
            if !(n == 0 && voice.is_some() && line.is_empty()) {
                lines.push(line);
            }
        }
        // The final `@LF`, and anything after it that draws nothing: empty
        // records and repeated `@LF`s, which the engine folds into one
        // (`Msg_Build` case 2). One message of the game has `@LF` twice.
        let mut page_break = false;
        loop {
            match lines.last_mut() {
                Some(last) if last.is_empty() => {
                    lines.pop();
                }
                Some(last) if matches!(last.last(), Some(Piece::Command { code: LF, args }) if args.is_empty()) =>
                {
                    last.pop();
                    page_break = true;
                }
                _ => break,
            }
        }
        if ok {
            out.push(DialogueMessage {
                offset: records[k].offset,
                first_record: k,
                end_record: end,
                speaker,
                voice,
                lines,
                page_break,
            });
        }
        k = end;
    }
    out
}

/// The translatable texts of a script, in record order.
pub fn analyze(script: &Script, speakers: &BTreeSet<String>) -> Vec<TextEntry> {
    let mut entries: Vec<TextEntry> = messages(script, speakers)
        .into_iter()
        .filter(|m| !is_blank(&m.lines))
        .map(|m| TextEntry {
            offset: m.offset,
            role: Role::Dialogue,
            text: lines_to_markup(&m.lines),
            speaker: Some(m.speaker),
            voice: m.voice,
        })
        .collect();
    for record in &script.records {
        let role = match (record.opcode, record.sub) {
            (SET_NAME, _) => Role::Speaker,
            (SELECT, CASE_SUB) => Role::Choice,
            _ => continue,
        };
        let Body::Args(args) = &record.body else {
            continue;
        };
        if let Some(text) = args.first().and_then(arg_string)
            && !text.trim().is_empty()
        {
            entries.push(TextEntry {
                offset: record.offset,
                role,
                text: escape_text(&text, false),
                speaker: None,
                voice: None,
            });
        }
    }
    entries.sort_by_key(|e| e.offset);
    entries
}

fn is_blank(lines: &[Line]) -> bool {
    lines.iter().flatten().all(|p| match p {
        Piece::Text(t) => t.trim().is_empty(),
        Piece::Command { .. } => true,
        Piece::Ruby { .. } | Piece::Emphasis(_) => false,
    })
}

/// Builds the PO catalog for one script, with empty translations.
/// `language` goes to the `Language` header (may be empty).
pub fn export(name: &str, script: &Script, speakers: &BTreeSet<String>, language: &str) -> Catalog {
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
            comments.push(format!("speaker: {speaker}"));
        }
        if let Some(voice) = &entry.voice {
            comments.push(format!("voice: {voice}"));
        }
        catalog.messages.push(Message {
            context: Some(format!("{key}:{:06x}", entry.offset)),
            id: entry.text,
            extracted_comments: comments,
            references: vec![format!("{name}:{:06x}", entry.offset)],
            ..Message::default()
        });
    }
    catalog
}

fn escape_text(text: &str, in_brackets: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '\\' | '[' | ']' | '@') || (in_brackets && c == ',') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Writes lines in the markup.
pub fn lines_to_markup(lines: &[Line]) -> String {
    let mut out = String::new();
    for (n, line) in lines.iter().enumerate() {
        if n > 0 {
            out.push('\n');
        }
        for piece in line {
            match piece {
                Piece::Text(t) => out.push_str(&escape_text(t, false)),
                Piece::Ruby { reading, text } => {
                    let _ = write!(
                        out,
                        "[{},{}]",
                        escape_text(reading, true),
                        escape_text(text, true)
                    );
                }
                Piece::Emphasis(t) => {
                    let _ = write!(out, "[{}]", escape_text(t, true));
                }
                Piece::Command { code, args } => {
                    out.push('@');
                    match inline_name(*code) {
                        Some(name) => out.push_str(name),
                        None => {
                            let _ = write!(out, "{code}");
                        }
                    }
                    if !args.is_empty() {
                        let list: Vec<String> = args
                            .iter()
                            .map(|a| match a {
                                CommandArg::Int(n) => n.to_string(),
                                CommandArg::Str(s) => {
                                    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
                                }
                            })
                            .collect();
                        let _ = write!(out, "({})", list.join(","));
                    }
                }
            }
        }
    }
    out
}

/// A markup error, with the character position in the text.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("markup at character {position}: {message}")]
pub struct MarkupError {
    pub position: usize,
    pub message: String,
}

/// Reads text in the markup.
pub fn parse_markup(text: &str) -> Result<Vec<Line>, MarkupError> {
    let chars: Vec<char> = text.chars().collect();
    let err = |position: usize, message: &str| MarkupError {
        position,
        message: message.into(),
    };
    let mut lines = vec![Line::new()];
    let mut buf = String::new();
    let mut i = 0;
    let flush = |buf: &mut String, line: &mut Line| {
        if !buf.is_empty() {
            line.push(Piece::Text(std::mem::take(buf)));
        }
    };
    while i < chars.len() {
        let c = chars[i];
        match c {
            '\\' => {
                let next = *chars.get(i + 1).ok_or_else(|| err(i, "lone \\"))?;
                if !matches!(next, '\\' | '[' | ']' | '@') {
                    return Err(err(i, "unknown escape"));
                }
                buf.push(next);
                i += 2;
            }
            '\n' => {
                flush(&mut buf, lines.last_mut().unwrap());
                lines.push(Line::new());
                i += 1;
            }
            '\r' => i += 1,
            ']' => return Err(err(i, "] without [")),
            '[' => {
                flush(&mut buf, lines.last_mut().unwrap());
                let start = i;
                let mut parts = vec![String::new()];
                i += 1;
                loop {
                    match chars.get(i) {
                        None | Some('\n') => return Err(err(start, "[ without ]")),
                        Some(']') => {
                            i += 1;
                            break;
                        }
                        Some(',') => parts.push(String::new()),
                        Some('\\') => {
                            let next = *chars.get(i + 1).ok_or_else(|| err(i, "lone \\"))?;
                            if !matches!(next, '\\' | '[' | ']' | '@' | ',') {
                                return Err(err(i, "unknown escape"));
                            }
                            parts.last_mut().unwrap().push(next);
                            i += 1;
                        }
                        Some('[') => return Err(err(i, "nested [")),
                        Some(&ch) => parts.last_mut().unwrap().push(ch),
                    }
                    i += 1;
                }
                if parts.iter().any(String::is_empty) {
                    return Err(err(start, "empty part in [ ]"));
                }
                let piece = match <[String; 2]>::try_from(parts) {
                    Ok([reading, text]) => Piece::Ruby { reading, text },
                    Err(parts) if parts.len() == 1 => {
                        Piece::Emphasis(parts.into_iter().next().unwrap())
                    }
                    Err(_) => return Err(err(start, "[ ] takes one or two parts")),
                };
                lines.last_mut().unwrap().push(piece);
            }
            '@' => {
                flush(&mut buf, lines.last_mut().unwrap());
                let start = i;
                i += 1;
                let name_start = i;
                while chars.get(i).is_some_and(char::is_ascii_uppercase) {
                    i += 1;
                }
                let name: String = chars[name_start..i].iter().collect();
                let code = (1..=0x34)
                    .find(|&code| inline_name(code) == Some(name.as_str()))
                    .ok_or_else(|| err(start, &format!("unknown command @{name}")))?;
                if matches!(code, InlineCommand::R | InlineCommand::S) {
                    return Err(err(start, "use [ ] for ruby and emphasis"));
                }
                let mut args = Vec::new();
                if chars.get(i) == Some(&'(') {
                    i += 1;
                    loop {
                        while chars.get(i) == Some(&' ') {
                            i += 1;
                        }
                        match chars.get(i) {
                            Some('"') => {
                                let mut s = String::new();
                                i += 1;
                                loop {
                                    match chars.get(i) {
                                        None | Some('\n') => {
                                            return Err(err(start, "unterminated string"));
                                        }
                                        Some('"') => break,
                                        Some('\\')
                                            if matches!(chars.get(i + 1), Some('"' | '\\')) =>
                                        {
                                            s.push(chars[i + 1]);
                                            i += 1;
                                        }
                                        Some(&ch) => s.push(ch),
                                    }
                                    i += 1;
                                }
                                i += 1;
                                args.push(CommandArg::Str(s));
                            }
                            _ => {
                                let num_start = i;
                                if chars.get(i) == Some(&'-') {
                                    i += 1;
                                }
                                while chars.get(i).is_some_and(char::is_ascii_digit) {
                                    i += 1;
                                }
                                let digits: String = chars[num_start..i].iter().collect();
                                let n = digits
                                    .parse()
                                    .map_err(|_| err(num_start, "expected a number or a string"))?;
                                args.push(CommandArg::Int(n));
                            }
                        }
                        while chars.get(i) == Some(&' ') {
                            i += 1;
                        }
                        match chars.get(i) {
                            Some(',') => i += 1,
                            Some(')') => {
                                i += 1;
                                break;
                            }
                            _ => return Err(err(start, "expected , or )")),
                        }
                    }
                }
                lines
                    .last_mut()
                    .unwrap()
                    .push(Piece::Command { code, args });
            }
            _ => {
                buf.push(c);
                i += 1;
            }
        }
    }
    flush(&mut buf, lines.last_mut().unwrap());
    Ok(lines)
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
    /// The translation's markup is malformed, or holds what its kind of
    /// text cannot (`@TALK`, a final `@LF`; markup in a name or a choice).
    /// It is not applied.
    Markup {
        script: String,
        offset: usize,
        error: String,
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
}

/// The translated texts of one script, by the offset of the record that
/// holds the original (the name record for a message). A message keeps
/// its speaker, voice and final `@LF` from the original; a name or a
/// choice is a single line of plain text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Applied {
    pub texts: BTreeMap<usize, (Role, Vec<Line>)>,
}

/// Translations for a game, keyed by script and record offset.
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

    /// The translations of `script` (named `name`) that match its current
    /// text and parse. Stale or malformed ones are skipped and reported.
    pub fn apply(
        &self,
        name: &str,
        script: &Script,
        speakers: &BTreeSet<String>,
    ) -> (Applied, Progress, Vec<Issue>) {
        let key = script_key(name);
        let entries = analyze(script, speakers);
        let progress = Progress {
            total: entries.len(),
            translated: 0,
        };
        let mut applied = Applied::default();
        let mut issues = Vec::new();
        let Some(texts) = self.scripts.get(&key) else {
            return (applied, progress, issues);
        };
        let by_offset: BTreeMap<usize, &TextEntry> =
            entries.iter().map(|e| (e.offset, e)).collect();
        let mut progress = progress;
        for (&offset, t) in texts {
            let markup_issue = |error: String| Issue::Markup {
                script: key.clone(),
                offset,
                error,
            };
            let Some(entry) = by_offset.get(&offset) else {
                issues.push(Issue::UnknownEntry {
                    script: key.clone(),
                    offset,
                });
                continue;
            };
            if entry.text != t.source {
                issues.push(Issue::Stale {
                    script: key.clone(),
                    offset,
                    expected: t.source.clone(),
                    found: entry.text.clone(),
                });
                continue;
            }
            let lines = match parse_markup(&t.text) {
                Ok(lines) => lines,
                Err(e) => {
                    issues.push(markup_issue(e.to_string()));
                    continue;
                }
            };
            if let Some(error) = check_lines(entry.role, &lines) {
                issues.push(markup_issue(error.into()));
                continue;
            }
            applied.texts.insert(offset, (entry.role, lines));
            progress.translated += 1;
        }
        (applied, progress, issues)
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

/// What a translation may not hold, by role.
fn check_lines(role: Role, lines: &[Line]) -> Option<&'static str> {
    match role {
        Role::Dialogue => {
            let commands = lines.iter().flatten().filter_map(|p| match p {
                Piece::Command { code, .. } => Some(*code),
                _ => None,
            });
            for code in commands {
                if code == TALK {
                    return Some("@TALK is kept from the original; remove it");
                }
            }
            let ends_in_lf = lines
                .last()
                .and_then(|l| l.last())
                .is_some_and(|p| matches!(p, Piece::Command { code: LF, .. }));
            if ends_in_lf {
                return Some("the final @LF is kept from the original; remove it");
            }
            // After `@LF` the engine refuses text until another command
            // (`@LF@CR` and text is a page break inside the message).
            let mut after_lf = false;
            for piece in lines.iter().flatten() {
                match piece {
                    Piece::Command { code, .. } => after_lf = *code == LF,
                    _ if after_lf => {
                        return Some("text right after @LF; put @CR between them");
                    }
                    _ => {}
                }
            }
            None
        }
        Role::Speaker | Role::Choice => {
            let plain = lines.len() == 1 && lines[0].iter().all(|p| matches!(p, Piece::Text(_)));
            (!plain).then_some("names and choices are one line of plain text")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markup_round_trips() {
        let text =
            "「正士！」\n[ほむら,穂村][ゆうか,悠夏]だ。@CR\n@FS(22)大きい@FSE [点]\n\\[a\\]\\@\\\\";
        let lines = parse_markup(text).unwrap();
        assert_eq!(lines.len(), 4);
        assert_eq!(
            lines[1][0],
            Piece::Ruby {
                reading: "ほむら".into(),
                text: "穂村".into()
            }
        );
        assert_eq!(
            lines[2][0],
            Piece::Command {
                code: 4,
                args: vec![CommandArg::Int(22)]
            }
        );
        assert_eq!(lines[3], vec![Piece::Text("[a]@\\".into())]);
        assert_eq!(lines_to_markup(&lines), text);
    }

    #[test]
    fn command_strings_round_trip() {
        let text = "@TALK(\"VO\\\\YUU\\\\A \\\"b\\\"\")";
        let lines = parse_markup(text).unwrap();
        assert_eq!(
            lines[0][0],
            Piece::Command {
                code: TALK,
                args: vec![CommandArg::Str("VO\\YUU\\A \"b\"".into())]
            }
        );
        assert_eq!(lines_to_markup(&lines), text);
    }

    #[test]
    fn markup_errors() {
        for bad in [
            "[a", "a]", "[a,b,c]", "[,b]", "@NOPE", "@R", "@FS(x)", "\\q", "[a[b]]",
        ] {
            assert!(parse_markup(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn translations_are_checked_by_role() {
        let lf = |s: &str| parse_markup(s).unwrap();
        assert!(check_lines(Role::Dialogue, &lf("Hola.@CR\nAdiós.")).is_none());
        assert!(check_lines(Role::Dialogue, &lf("Hola.@LF")).is_some());
        assert!(check_lines(Role::Dialogue, &lf("@TALK(\"x\")Hola.")).is_some());
        assert!(check_lines(Role::Dialogue, &lf("A@LF\nB")).is_some());
        assert!(check_lines(Role::Choice, &lf("▽Elegir a Asuna")).is_none());
        assert!(check_lines(Role::Speaker, &lf("Masashi\nX")).is_some());
        assert!(check_lines(Role::Speaker, &lf("[a,b]")).is_some());
    }
}
