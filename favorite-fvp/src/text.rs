//! The text of an `.hcb` script, and translations as PO files.
//!
//! Every non-empty `pushstring` is one message. Its context is
//! `<script>:<n>`, where `n` counts the `pushstring` instructions of the
//! script in file order (the `[STR_n]` of `vntools fvp disasm`), and its
//! `msgid` is the original text, so stale translations are detected
//! ([`Translation::apply`]). Strings are not only dialogue: file names,
//! resource names and debug messages are pushed the same way, so each
//! message says in a comment which `call` or `syscall` takes it.
//!
//! # Encoding a translation
//!
//! A translation is written as Shift-JIS (code page 932), at most
//! [`MAX_TEXT`] bytes, cut at a character boundary when longer. The script
//! writes its line breaks as `~`; a control character is an error.
//!
//! Shift-JIS has no accented Latin letters. A character map ([`CharMap`],
//! the format of the Python VNTools: `á=ｱ` per line) writes them as
//! characters it has, which a patched font draws as the accented letter.
//! Text exported with a map shows the accented letters again.
//!
//! In fixed mode every string keeps the size it had (padded with spaces or
//! cut), so no code moves; otherwise [`crate::Hcb::to_bytes`] relocates the
//! code after a string that changed size.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::path::Path;

use vntools_po::{Catalog, Message};

use crate::hcb::{
    Hcb, MAX_STRING, OP_CALL, OP_INITSTACK, OP_PUSHSTRING, OP_SYSCALL, Operand, Sysdesc,
};

/// Longest text a string holds: its payload ends in a NUL.
pub const MAX_TEXT: usize = MAX_STRING - 1;

/// One string of the script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEntry {
    /// Number among the script's strings, in file order.
    pub index: usize,
    /// Index of its `pushstring` in [`Hcb::instrs`].
    pub instr: usize,
    /// Address in the file read.
    pub addr: u32,
    /// The text, decoded from Shift-JIS, without its NUL.
    pub text: String,
    /// The `call FUNCTION_n` or `syscall Name` that takes it: the first
    /// call after it in the same function, if any.
    pub consumer: Option<String>,
}

/// The script key of a file name: its stem, lowercased.
pub fn script_key(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let stem = match base.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => base,
    };
    stem.to_lowercase()
}

/// Decodes a string payload: Shift-JIS without its final NULs.
pub fn decode(payload: &[u8]) -> String {
    let end = payload.iter().rposition(|&b| b != 0).map_or(0, |i| i + 1);
    encoding_rs::SHIFT_JIS
        .decode_without_bom_handling(&payload[..end])
        .0
        .into_owned()
}

/// Every string of a script (the empty ones too), in file order.
pub fn entries(hcb: &Hcb) -> Vec<TextEntry> {
    let functions: HashMap<u32, usize> = hcb
        .instrs
        .iter()
        .filter(|i| i.opcode == OP_INITSTACK)
        .enumerate()
        .map(|(n, i)| (i.addr, n))
        .collect();
    let syscalls = Sysdesc::parse(&hcb.sysdesc).map(|s| s.syscalls).ok();
    let mut out: Vec<TextEntry> = Vec::new();
    let mut pending = 0;
    for (n, instr) in hcb.instrs.iter().enumerate() {
        let consumer = match (instr.opcode, &instr.operand) {
            (OP_PUSHSTRING, Operand::String(s)) => {
                out.push(TextEntry {
                    index: out.len(),
                    instr: n,
                    addr: instr.addr,
                    text: decode(s),
                    consumer: None,
                });
                continue;
            }
            (OP_CALL, Operand::X32(t)) => Some(match functions.get(t) {
                Some(f) => format!("call FUNCTION_{f}"),
                None => format!("call 0x{t:08X}"),
            }),
            (OP_SYSCALL, Operand::I16(v)) => {
                let name = syscalls
                    .as_ref()
                    .and_then(|s| s.get(*v as u16 as usize))
                    .map(|c| c.name.clone());
                Some(format!("syscall {}", name.unwrap_or_else(|| v.to_string())))
            }
            // ret, ret2 and the start of a function end the search.
            (OP_INITSTACK | 0x04 | 0x05, _) => None,
            _ => continue,
        };
        for entry in &mut out[pending..] {
            entry.consumer.clone_from(&consumer);
        }
        pending = out.len();
    }
    out
}

/// A character map: each original (one or more characters) is written as
/// its replacement, which a patched font draws as the original. Longer
/// originals are tried first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CharMap {
    /// Longest original first; equal lengths in file order.
    pairs: Vec<(String, String)>,
    /// The same pairs the other way round, for exported text.
    reverse: Vec<(String, String)>,
    /// The pairs in file order (a repeated original keeps its first place
    /// and its last replacement).
    in_order: Vec<(String, String)>,
}

impl CharMap {
    /// Reads a map in the Python VNTools' format: `original=replacement`
    /// per line, the first `=` after the first character splitting them
    /// (so `==X` maps `=`); blank lines and lines starting with `#` are
    /// skipped. A replacement must exist in Shift-JIS.
    pub fn parse(text: &str) -> Result<CharMap, String> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let mut pairs: Vec<(String, String)> = Vec::new();
        for (n, line) in text.lines().enumerate() {
            let n = n + 1;
            if line.trim().is_empty() || line.trim_start().starts_with('#') {
                continue;
            }
            let first = line.chars().next().map_or(0, char::len_utf8);
            let Some(at) = line[first..].find('=').map(|i| i + first) else {
                return Err(format!(
                    "character map, line {n}: expected 'original=replacement'"
                ));
            };
            let (src, dst) = (&line[..at], &line[at + 1..]);
            if dst.is_empty() {
                return Err(format!("character map, line {n}: empty pair"));
            }
            if encode_sjis(dst).is_none() {
                return Err(format!(
                    "character map, line {n}: {dst:?} does not exist in Shift-JIS"
                ));
            }
            match pairs.iter_mut().find(|(s, _)| s == src) {
                Some(pair) => pair.1 = dst.to_string(),
                None => pairs.push((src.to_string(), dst.to_string())),
            }
        }
        let mut reverse: Vec<(String, String)> = Vec::new();
        for (src, dst) in &pairs {
            match reverse.iter_mut().find(|(d, _)| d == dst) {
                Some(pair) => pair.1.clone_from(src),
                None => reverse.push((dst.clone(), src.clone())),
            }
        }
        let by_length = |p: &Vec<(String, String)>| {
            let mut p = p.clone();
            p.sort_by_key(|(k, _)| std::cmp::Reverse(k.chars().count()));
            p
        };
        Ok(CharMap {
            pairs: by_length(&pairs),
            reverse: by_length(&reverse),
            in_order: pairs,
        })
    }

    pub fn is_empty(&self) -> bool {
        self.pairs.is_empty()
    }

    /// `(original, replacement)` pairs in file order.
    pub fn pairs_in_order(&self) -> &[(String, String)] {
        &self.in_order
    }

    fn replace(pairs: &[(String, String)], text: &str, used: &mut Vec<String>) -> String {
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        'outer: while let Some(c) = rest.chars().next() {
            for (from, to) in pairs {
                if let Some(after) = rest.strip_prefix(from.as_str()) {
                    out.push_str(to);
                    if !used.contains(from) {
                        used.push(from.clone());
                    }
                    rest = after;
                    continue 'outer;
                }
            }
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
        out
    }

    /// A translation as written into the script, and the originals that
    /// were replaced.
    pub fn apply(&self, text: &str) -> (String, Vec<String>) {
        let mut used = Vec::new();
        let out = Self::replace(&self.pairs, text, &mut used);
        used.sort();
        (out, used)
    }

    /// A script's text as the translator writes it (replacements turned
    /// back into their originals).
    pub fn reverse(&self, text: &str) -> String {
        Self::replace(&self.reverse, text, &mut Vec::new())
    }
}

/// Shift-JIS bytes of a text, if it has them all.
fn encode_sjis(text: &str) -> Option<Vec<u8>> {
    let (bytes, _, errors) = encoding_rs::SHIFT_JIS.encode(text);
    (!errors).then(|| bytes.into_owned())
}

/// Why a translation cannot be written into a script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EncodeError {
    /// Characters Shift-JIS lacks (after the character map).
    Unmappable(String),
    /// A line break or other control character.
    Control,
    /// Fixed mode, and the original string has no room (no NUL).
    NoRoom,
}

impl fmt::Display for EncodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unmappable(chars) => write!(f, "Shift-JIS has no {chars:?}"),
            Self::Control => f.write_str("holds a control character (write a line break as ~)"),
            Self::NoRoom => f.write_str("the original string has no room (fixed mode)"),
        }
    }
}

/// A translation written as a string payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Encoded {
    /// The payload, NUL included.
    pub payload: Vec<u8>,
    /// Originals the character map replaced.
    pub replaced: Vec<String>,
    /// The text that did not fit, if any.
    pub lost: Option<String>,
    /// Whether spaces were added (fixed mode).
    pub padded: bool,
}

/// Writes a translation as a string payload: the character map first,
/// then Shift-JIS, cut at a character boundary to [`MAX_TEXT`] bytes, or in
/// fixed mode to the original's size (`fixed` = the original payload's
/// length, NUL included) and padded to it with spaces.
pub fn encode(
    text: &str,
    charmap: Option<&CharMap>,
    fixed: Option<usize>,
) -> Result<Encoded, EncodeError> {
    if fixed == Some(0) {
        return Err(EncodeError::NoRoom);
    }
    if text.chars().any(char::is_control) {
        return Err(EncodeError::Control);
    }
    let (text, replaced) = match charmap {
        Some(map) => map.apply(text),
        None => (text.to_string(), Vec::new()),
    };
    let mut missing = String::new();
    for c in text.chars() {
        if encode_sjis(c.encode_utf8(&mut [0; 4])).is_none() && !missing.contains(c) {
            missing.push(c);
        }
    }
    if !missing.is_empty() {
        return Err(EncodeError::Unmappable(missing));
    }
    let limit = fixed.map_or(MAX_TEXT, |size| size - 1);
    let mut payload = Vec::with_capacity(text.len() + 1);
    let mut lost = None;
    for (at, c) in text.char_indices() {
        let bytes = encode_sjis(c.encode_utf8(&mut [0; 4])).unwrap_or_default();
        if payload.len() + bytes.len() > limit {
            lost = Some(text[at..].to_string());
            break;
        }
        payload.extend_from_slice(&bytes);
    }
    let padded = fixed.is_some() && payload.len() < limit;
    payload.resize(
        payload.len().max(if fixed.is_some() { limit } else { 0 }),
        b' ',
    );
    payload.push(0);
    Ok(Encoded {
        payload,
        replaced,
        lost,
        padded,
    })
}

/// Builds the PO catalog for one script, with empty translations. With a
/// character map, the text shows the originals of its replacements.
/// `language` goes to the `Language` header (may be empty).
pub fn export(name: &str, hcb: &Hcb, language: &str, charmap: Option<&CharMap>) -> Catalog {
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
    for entry in entries(hcb) {
        if entry.text.is_empty() {
            continue;
        }
        let text = match charmap {
            Some(map) => map.reverse(&entry.text),
            None => entry.text,
        };
        catalog.messages.push(Message {
            context: Some(format!("{key}:{}", entry.index)),
            id: text,
            extracted_comments: entry
                .consumer
                .map(|c| format!("used by {c}"))
                .into_iter()
                .collect(),
            references: vec![format!("{name}:0x{:08X}", entry.addr)],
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
    /// A message whose context is not `<script>:<n>`.
    BadContext { file: String, context: String },
    /// A translation for a script the game does not have.
    UnknownScript { script: String },
    /// A translation for a string the script does not have (or an empty
    /// one).
    UnknownEntry { script: String, index: usize },
    /// The original text changed: the translation was made for another
    /// version of the script. It is not applied.
    Stale {
        script: String,
        index: usize,
        expected: String,
        found: String,
    },
    /// The translation cannot be written. It is not applied.
    Encoding {
        script: String,
        index: usize,
        error: EncodeError,
    },
    /// The translation was cut to fit; it is applied without `lost`.
    Cut {
        script: String,
        index: usize,
        limit: usize,
        lost: String,
    },
}

impl fmt::Display for Issue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File { file, error } => write!(f, "{file}: {error}"),
            Self::BadContext { file, context } => {
                write!(f, "{file}: context {context:?} is not <script>:<n>")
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
                "{script}:{index}: original changed (translated {expected:?}, game has {found:?}); skipped"
            ),
            Self::Encoding {
                script,
                index,
                error,
            } => write!(f, "{script}:{index}: {error}; skipped"),
            Self::Cut {
                script,
                index,
                limit,
                lost,
            } => write!(f, "{script}:{index}: cut to {limit} bytes, lost {lost:?}"),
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

/// What applying a script's translation did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Progress {
    /// Non-empty strings (the messages of an export).
    pub total: usize,
    /// Strings with a translation that was applied.
    pub translated: usize,
    /// Of those, strings now longer, shorter, cut, padded with spaces, or
    /// with characters the map replaced.
    pub grew: usize,
    pub shrank: usize,
    pub cut: usize,
    pub padded: usize,
    pub replaced: usize,
}

/// Translations for a game, keyed by script and string number.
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

    /// Adds the translated messages of a catalog. Untranslated and fuzzy
    /// messages are skipped. `file` names the catalog in issues.
    pub fn add_catalog(&mut self, file: &str, catalog: &Catalog) -> Vec<Issue> {
        let mut issues = Vec::new();
        for m in &catalog.messages {
            let context = m.context.as_deref().unwrap_or("");
            let parsed = context
                .rsplit_once(':')
                .and_then(|(s, n)| Some((s, n.parse::<usize>().ok()?)))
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
            self.scripts.entry(script_key(script)).or_default().insert(
                index,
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

    /// `hcb` (named `name`) with its translations written in, through the
    /// character map if one is given, and in fixed mode if `fixed`. Stale
    /// or unwritable translations are skipped and reported; cut ones are
    /// applied and reported. A translation equal to the script's text
    /// leaves the string as it is.
    pub fn apply(
        &self,
        name: &str,
        hcb: &Hcb,
        charmap: Option<&CharMap>,
        fixed: bool,
    ) -> (Hcb, Progress, Vec<Issue>) {
        let key = script_key(name);
        let found = entries(hcb);
        let mut progress = Progress {
            total: found.iter().filter(|e| !e.text.is_empty()).count(),
            ..Progress::default()
        };
        let mut out = hcb.clone();
        let mut issues = Vec::new();
        let Some(texts) = self.scripts.get(&key) else {
            return (out, progress, issues);
        };
        for (&index, t) in texts {
            let Some(entry) = found.get(index).filter(|e| !e.text.is_empty()) else {
                issues.push(Issue::UnknownEntry {
                    script: key.clone(),
                    index,
                });
                continue;
            };
            let shown = match charmap {
                Some(map) => map.reverse(&entry.text),
                None => entry.text.clone(),
            };
            if shown != t.source {
                issues.push(Issue::Stale {
                    script: key.clone(),
                    index,
                    expected: t.source.clone(),
                    found: shown,
                });
                continue;
            }
            progress.translated += 1;
            if t.text == entry.text {
                continue;
            }
            let instr = &mut out.instrs[entry.instr];
            let Operand::String(old) = &instr.operand else {
                unreachable!("entries() lists pushstring operands only");
            };
            let encoded = match encode(&t.text, charmap, fixed.then_some(old.len())) {
                Ok(encoded) => encoded,
                Err(error) => {
                    progress.translated -= 1;
                    issues.push(Issue::Encoding {
                        script: key.clone(),
                        index,
                        error,
                    });
                    continue;
                }
            };
            if let Some(lost) = &encoded.lost {
                progress.cut += 1;
                issues.push(Issue::Cut {
                    script: key.clone(),
                    index,
                    limit: if fixed { old.len() - 1 } else { MAX_TEXT },
                    lost: lost.clone(),
                });
            } else if encoded.payload.len() > old.len() {
                progress.grew += 1;
            }
            if encoded.payload.len() < old.len() {
                progress.shrank += 1;
            }
            progress.padded += usize::from(encoded.padded);
            progress.replaced += usize::from(!encoded.replaced.is_empty());
            instr.operand = Operand::String(encoded.payload);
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

/// Reads a text file of the Python VNTools (`ID|0xADDRESS|TEXT` per line,
/// the address of the string in the original script, `\n`, `\r` and `\\`
/// escaped). Blank lines and lines starting with `#` or `<` (comments and
/// `<part>` tags) are skipped. Returns the texts by address (a later line
/// wins) and warnings for lines that could not be read.
pub fn read_txt(text: &str) -> (BTreeMap<u32, String>, Vec<String>) {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut texts = BTreeMap::new();
    let mut warnings = Vec::new();
    for (n, line) in text.split('\n').enumerate() {
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() || line.starts_with('#') || line.trim_start().starts_with('<') {
            continue;
        }
        let mut parts = line.splitn(3, '|');
        let (Some(id), Some(addr), Some(body)) = (parts.next(), parts.next(), parts.next()) else {
            warnings.push(format!("line {}: not ID|ADDRESS|TEXT", n + 1));
            continue;
        };
        let addr = match addr.get(..2) {
            Some(p) if p.eq_ignore_ascii_case("0x") => u32::from_str_radix(&addr[2..], 16).ok(),
            _ => addr.parse().ok(),
        };
        let (Some(addr), Ok(_)) = (addr, id.parse::<i64>()) else {
            warnings.push(format!("line {}: bad ID or address", n + 1));
            continue;
        };
        texts.insert(addr, unescape(body));
    }
    (texts, warnings)
}

/// Undoes the Python VNTools' escapes: `\n`, `\r`, `\\`; any other
/// backslash is kept.
fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// Fills an exported catalog of `hcb` with the texts of Python text files
/// (by address, see [`read_txt`]). A text equal to the original (or to
/// the catalog's `msgid`) stays untranslated. Returns warnings for
/// addresses that are not a string of the script, and for texts given to
/// empty strings (they are not exported).
pub fn fill_from_txt(
    catalog: &mut Catalog,
    hcb: &Hcb,
    texts: &BTreeMap<u32, String>,
) -> Vec<String> {
    let found = entries(hcb);
    let by_addr: HashMap<u32, &TextEntry> = found.iter().map(|e| (e.addr, e)).collect();
    let mut by_context: HashMap<String, usize> = HashMap::new();
    for (i, m) in catalog.messages.iter().enumerate() {
        if let Some(n) = m.context.as_deref().and_then(|c| c.rsplit_once(':')) {
            by_context.insert(n.1.to_string(), i);
        }
    }
    let mut warnings = Vec::new();
    for (addr, text) in texts {
        let Some(entry) = by_addr.get(addr) else {
            warnings.push(format!("0x{addr:08X}: not the address of a string"));
            continue;
        };
        if *text == entry.text {
            continue;
        }
        let Some(&i) = by_context.get(&entry.index.to_string()) else {
            warnings.push(format!(
                "0x{addr:08X}: text for an empty string, which is not exported"
            ));
            continue;
        };
        let message = &mut catalog.messages[i];
        if *text != message.id {
            message.string.clone_from(text);
        }
    }
    warnings
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hcb::Instr;

    fn sjis(text: &str) -> Vec<u8> {
        encoding_rs::SHIFT_JIS.encode(text).0.into_owned()
    }

    fn payload(text: &str) -> Operand {
        let mut p = sjis(text);
        p.push(0);
        Operand::String(p)
    }

    /// A function that shows two strings, then calls itself with a third.
    fn script() -> Hcb {
        let mut code = vec![0u8; 4];
        let mut push = |opcode: u8, operand: &[u8]| {
            code.push(opcode);
            code.extend_from_slice(operand);
        };
        let string = |text: &str| {
            let p = match payload(text) {
                Operand::String(p) => p,
                _ => unreachable!(),
            };
            [&[p.len() as u8][..], &p].concat()
        };
        push(OP_INITSTACK, &[0, 0]);
        push(OP_PUSHSTRING, &string("こんにちは"));
        push(OP_PUSHSTRING, &string(""));
        push(OP_SYSCALL, &0u16.to_le_bytes());
        push(OP_PUSHSTRING, &string("bg01"));
        push(OP_CALL, &4u32.to_le_bytes());
        push(0x04, &[]);
        let end = code.len() as u32;
        code[..4].copy_from_slice(&end.to_le_bytes());
        // Sysdesc: entry, globals, game mode, title, one syscall, no second table.
        code.extend_from_slice(&4u32.to_le_bytes());
        code.extend_from_slice(&[0, 0, 0, 0, 14, 0, 1, b'T']);
        code.extend_from_slice(&[1, 0, 1, 4, b'S', b'h', b'o', b'w', 0, 0]);
        Hcb::parse(&code).unwrap()
    }

    #[test]
    fn entries_and_consumers() {
        let hcb = script();
        let e = entries(&hcb);
        let got: Vec<_> = e
            .iter()
            .map(|e| (e.index, e.text.as_str(), e.consumer.as_deref()))
            .collect();
        assert_eq!(
            got,
            [
                (0, "こんにちは", Some("syscall Show")),
                (1, "", Some("syscall Show")),
                (2, "bg01", Some("call FUNCTION_0")),
            ]
        );
        let catalog = export("Game.hcb", &hcb, "es", None);
        let ids: Vec<_> = catalog
            .messages
            .iter()
            .map(|m| (m.context.as_deref().unwrap(), m.id.as_str()))
            .collect();
        assert_eq!(ids, [("game:0", "こんにちは"), ("game:2", "bg01")]);
        assert_eq!(
            catalog.messages[0].extracted_comments,
            ["used by syscall Show"]
        );
    }

    #[test]
    fn charmaps() {
        let map = CharMap::parse("\u{feff}# accents\ná=ｱ\n\né=ｲ\n==＝\nll=ｳ\nl=ｴ\n").unwrap();
        assert_eq!(map.apply("Él está allí, =").0, "Éｴ estｱ aｳí, ＝");
        let (text, used) = map.apply("allá");
        assert_eq!(
            (text.as_str(), used),
            ("aｳｱ", vec!["ll".into(), "á".into()])
        );
        assert_eq!(map.reverse("aｳｱ"), "allá");
        assert!(CharMap::parse("x\n").unwrap_err().contains("line 1"));
        assert!(CharMap::parse("a=\n").unwrap_err().contains("empty"));
        assert!(CharMap::parse("a=ñ\n").unwrap_err().contains("Shift-JIS"));
    }

    #[test]
    fn encoding() {
        let e = encode("Hola", None, None).unwrap();
        assert_eq!(e.payload, b"Hola\0");
        // Cut at a character boundary.
        let long = "あ".repeat(130);
        let e = encode(&long, None, None).unwrap();
        assert_eq!(e.payload.len(), 255);
        assert_eq!(e.lost.as_deref(), Some("あああ"));
        let e = encode(&format!("a{long}"), None, None).unwrap();
        assert_eq!(e.payload.len(), 254);
        // Fixed: padded or cut to the original size.
        let e = encode("ab", None, Some(5)).unwrap();
        assert_eq!((e.payload.as_slice(), e.padded), (&b"ab  \0"[..], true));
        let e = encode("abcdef", None, Some(5)).unwrap();
        assert_eq!(
            (e.payload.as_slice(), e.lost.as_deref()),
            (&b"abcd\0"[..], Some("ef"))
        );
        assert_eq!(encode("x", None, Some(0)), Err(EncodeError::NoRoom));
        assert_eq!(encode("a\nb", None, None), Err(EncodeError::Control));
        assert_eq!(
            encode("ñandú", None, None),
            Err(EncodeError::Unmappable("ñú".into()))
        );
        let map = CharMap::parse("ñ=ｱ\nú=ｲ\n").unwrap();
        let e = encode("ñandú", Some(&map), None).unwrap();
        assert_eq!(e.payload, [sjis("ｱandｲ"), vec![0]].concat());
        assert_eq!(e.replaced, ["ñ", "ú"]);
    }

    #[test]
    fn apply_relocates() {
        let hcb = script();
        let mut catalog = export("game.hcb", &hcb, "en", None);
        catalog.messages[0].string = "Hello there".into();
        catalog.messages[1].id = "changed".into();
        catalog.messages[1].string = "bg02".into();
        let mut translation = Translation::new();
        assert!(translation.add_catalog("x.po", &catalog).is_empty());
        let (out, progress, issues) = translation.apply("GAME.hcb", &hcb, None, false);
        assert_eq!(
            (progress.total, progress.translated, progress.grew),
            (2, 1, 1)
        );
        assert!(matches!(issues[..], [Issue::Stale { index: 2, .. }]));
        let (bytes, relocation) = out.to_bytes().unwrap();
        assert!(relocation.moved);
        let back = Hcb::parse(&bytes).unwrap();
        assert_eq!(entries(&back)[0].text, "Hello there");
        assert_eq!(back.instrs.last().map(|i: &Instr| i.opcode), Some(0x04));

        // Fixed mode keeps the layout.
        let (out, progress, _) = translation.apply("game.hcb", &hcb, None, true);
        assert_eq!(progress.cut, 1);
        let (bytes, relocation) = out.to_bytes().unwrap();
        assert!(!relocation.moved);
        assert_eq!(bytes.len(), hcb.to_bytes().unwrap().0.len());
    }

    #[test]
    fn python_text_files() {
        let (texts, warnings) = read_txt(
            "\u{feff}# Part: 1\n<part name=\"a\">\n0000|0x0000000A|Hi\\nthere\\\\ \\t\r\n0001|zz|x\nbad\n",
        );
        assert_eq!(texts.get(&10).map(String::as_str), Some("Hi\nthere\\ \\t"));
        assert_eq!(warnings.len(), 2);

        let hcb = script();
        let addr = entries(&hcb)[0].addr;
        let bg = entries(&hcb)[2].addr;
        let texts = BTreeMap::from([
            (addr, "Hello".to_string()),
            (bg, "bg01".to_string()),
            (1, "x".into()),
        ]);
        let mut catalog = export("game.hcb", &hcb, "en", None);
        let warnings = fill_from_txt(&mut catalog, &hcb, &texts);
        assert_eq!(warnings, ["0x00000001: not the address of a string"]);
        let strings: Vec<_> = catalog.messages.iter().map(|m| m.string.as_str()).collect();
        assert_eq!(strings, ["Hello", ""]);
        // The empty string is not exported: only a text for it is reported.
        let empty = entries(&hcb)[1].addr;
        let texts = BTreeMap::from([(empty, String::new())]);
        assert!(fill_from_txt(&mut catalog, &hcb, &texts).is_empty());
        let texts = BTreeMap::from([(empty, "x".to_string())]);
        assert_eq!(fill_from_txt(&mut catalog, &hcb, &texts).len(), 1);
    }
}
