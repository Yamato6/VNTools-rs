//! The text of the `.wsc` scripts, and translations as PO files.
//!
//! The texts are the messages, speakers' names, scene titles and choices
//! of a script ([`FieldKind::is_text`]). Each is one PO message: its
//! context is `<script>:<n>`, where `n` counts the texts of the script in
//! file order (the `ID` of the Python tool's text files), and its `msgid`
//! is the original text, so stale translations are detected
//! ([`Translation::apply`]).
//!
//! # Encoding a translation
//!
//! A translation is written as Shift-JIS (code page 932), through a
//! character map first if one is given ([`CharMap`]). A text may grow: the
//! jumps of the script are relocated ([`Script::rebuild`]). In fixed mode
//! every text keeps its size instead (padded with spaces or cut), so no
//! code moves.
//!
//! Messages carry the engine's `%` codes (every one ends in `%K%P`);
//! [`Translation::apply`] reports a translation whose codes differ from
//! the original's.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::path::Path;

pub use vntools_po::charmap::CharMap;
use vntools_po::charmap::encode_sjis;
pub use vntools_po::txt::read_txt;
use vntools_po::{Catalog, Message};

use crate::wsc::{FieldKind, Script, WscError, decode_text};

/// One text of a script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEntry {
    /// Number among the script's texts, in file order.
    pub index: usize,
    pub kind: FieldKind,
    /// Offset of the text in the decrypted script.
    pub addr: usize,
    /// Size of the original, its NUL included.
    pub size: usize,
    /// The text, decoded from Shift-JIS.
    pub text: String,
    /// For a message after a speaker's name: the name.
    pub speaker: Option<String>,
}

/// The script key of a member or file name: its stem, lowercased.
pub fn script_key(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let stem = match base.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => base,
    };
    stem.to_lowercase()
}

/// Every text of a script, in file order.
pub fn entries(script: &Script) -> Vec<TextEntry> {
    let mut out: Vec<TextEntry> = Vec::new();
    for ins in script.instrs() {
        let mut speaker = None;
        for f in ins.fields.iter().filter(|f| f.kind.is_text()) {
            let text = decode_text(script.bytes(f));
            out.push(TextEntry {
                index: out.len(),
                kind: f.kind,
                addr: f.pos,
                size: f.size,
                text: text.clone(),
                speaker: if f.kind == FieldKind::Message {
                    speaker.take()
                } else {
                    None
                },
            });
            if f.kind == FieldKind::Name {
                speaker = Some(text);
            }
        }
    }
    out
}

/// The `%` codes of a text in order: `%` and the capital letters and
/// digits after it (`%K`, `%P`, `%XS48`).
pub fn codes(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    for (at, _) in text.match_indices('%') {
        let rest = &text[at + 1..];
        let len = rest
            .find(|c: char| !(c.is_ascii_uppercase() || c.is_ascii_digit()))
            .unwrap_or(rest.len());
        if len > 0 {
            out.push(&text[at..at + 1 + len]);
        }
    }
    out
}

/// Why a translation cannot be written into a script.
#[derive(Debug, Clone, PartialEq, Eq)]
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

/// A translation as written into a script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Encoded {
    /// The bytes, without the NUL.
    pub bytes: Vec<u8>,
    /// Originals the character map replaced.
    pub replaced: Vec<String>,
    /// The text that did not fit (fixed mode), if any.
    pub lost: Option<String>,
    /// Whether spaces were added (fixed mode).
    pub padded: bool,
}

/// Writes a translation as Shift-JIS: the character map first, then in
/// fixed mode (`fixed` = the original's size, NUL included) cut at a
/// character boundary and padded with spaces to that size.
pub fn encode(
    text: &str,
    charmap: Option<&CharMap>,
    fixed: Option<usize>,
) -> Result<Encoded, EncodeError> {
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
    if text.contains('\0') {
        return Err(EncodeError::Nul);
    }
    let Some(size) = fixed else {
        return Ok(Encoded {
            bytes: encode_sjis(&text).unwrap_or_default(),
            replaced,
            lost: None,
            padded: false,
        });
    };
    let limit = size.saturating_sub(1);
    let mut bytes = Vec::with_capacity(limit);
    let mut lost = None;
    for (at, c) in text.char_indices() {
        let one = encode_sjis(c.encode_utf8(&mut [0; 4])).unwrap_or_default();
        if bytes.len() + one.len() > limit {
            lost = Some(text[at..].to_string());
            break;
        }
        bytes.extend_from_slice(&one);
    }
    let padded = bytes.len() < limit;
    bytes.resize(limit, b' ');
    Ok(Encoded {
        bytes,
        replaced,
        lost,
        padded,
    })
}

fn describe(kind: FieldKind) -> Option<&'static str> {
    match kind {
        FieldKind::Name => Some("speaker's name"),
        FieldKind::Title => Some("scene title"),
        FieldKind::Choice => Some("choice"),
        _ => None,
    }
}

/// Builds the PO catalog for one script (`name`, its file name such as
/// `CCA0001.wsc`), with empty translations. With a character map, the
/// text shows the originals of its replacements. `language` goes to the
/// `Language` header (may be empty).
pub fn export(name: &str, script: &Script, language: &str, charmap: Option<&CharMap>) -> Catalog {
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
    let shown = |text: String| match charmap {
        Some(map) => map.reverse(&text),
        None => text,
    };
    for entry in entries(script) {
        let mut comments: Vec<String> =
            describe(entry.kind).map(String::from).into_iter().collect();
        if let Some(speaker) = entry.speaker {
            comments.push(format!("spoken by {}", shown(speaker)));
        }
        catalog.messages.push(Message {
            context: Some(format!("{key}:{}", entry.index)),
            id: shown(entry.text),
            extracted_comments: comments,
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
    /// A translation for a text the script does not have.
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
    /// The translation was cut to fit (fixed mode); it is applied without
    /// `lost`.
    Cut {
        script: String,
        index: usize,
        limit: usize,
        lost: String,
    },
    /// The translation's `%` codes differ from the original's. It is
    /// applied.
    Codes {
        script: String,
        index: usize,
        expected: String,
        found: String,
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
            Self::Codes {
                script,
                index,
                expected,
                found,
            } => write!(
                f,
                "{script}:{index}: codes {found:?} differ from the original's {expected:?}"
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

/// What applying a script's translation did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Progress {
    /// Texts of the script.
    pub total: usize,
    /// Texts with a translation that was applied.
    pub translated: usize,
    /// Of those, texts now longer, shorter, cut, padded with spaces, or
    /// with characters the map replaced.
    pub grew: usize,
    pub shrank: usize,
    pub cut: usize,
    pub padded: usize,
    pub replaced: usize,
}

impl std::ops::AddAssign for Progress {
    fn add_assign(&mut self, o: Self) {
        self.total += o.total;
        self.translated += o.translated;
        self.grew += o.grew;
        self.shrank += o.shrank;
        self.cut += o.cut;
        self.padded += o.padded;
        self.replaced += o.replaced;
    }
}

/// A script with its translation written in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Applied {
    /// The decrypted script.
    pub data: Vec<u8>,
    /// Jump targets and block sizes that moved.
    pub relocated: usize,
    pub progress: Progress,
    pub issues: Vec<Issue>,
}

/// Translations for a game, keyed by script and text number.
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

    /// Whether the translation has texts for a script.
    pub fn has_script(&self, name: &str) -> bool {
        self.scripts.contains_key(&script_key(name))
    }

    /// `script` (named `name`) with its translations written in, through
    /// the character map if one is given, and in fixed mode if `fixed`.
    /// Stale or unwritable translations are skipped and reported; cut
    /// ones and ones whose `%` codes changed are applied and reported. A
    /// translation equal to the script's text leaves it as it is.
    pub fn apply(
        &self,
        name: &str,
        script: &Script,
        charmap: Option<&CharMap>,
        fixed: bool,
    ) -> Result<Applied, WscError> {
        let key = script_key(name);
        let found = entries(script);
        let mut progress = Progress {
            total: found.len(),
            ..Progress::default()
        };
        let mut issues = Vec::new();
        let mut replacements = BTreeMap::new();
        let texts = self.scripts.get(&key);
        for (&index, t) in texts.into_iter().flatten() {
            let Some(entry) = found.get(index) else {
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
            if t.text == entry.text {
                progress.translated += 1;
                continue;
            }
            let encoded = match encode(&t.text, charmap, fixed.then_some(entry.size)) {
                Ok(encoded) => encoded,
                Err(error) => {
                    issues.push(Issue::Encoding {
                        script: key.clone(),
                        index,
                        error,
                    });
                    continue;
                }
            };
            progress.translated += 1;
            let (expected, got) = (codes(&shown), codes(&t.text));
            if expected != got {
                issues.push(Issue::Codes {
                    script: key.clone(),
                    index,
                    expected: expected.concat(),
                    found: got.concat(),
                });
            }
            if let Some(lost) = &encoded.lost {
                progress.cut += 1;
                issues.push(Issue::Cut {
                    script: key.clone(),
                    index,
                    limit: entry.size - 1,
                    lost: lost.clone(),
                });
            }
            let new_size = encoded.bytes.len() + 1;
            progress.grew += usize::from(new_size > entry.size);
            progress.shrank += usize::from(new_size < entry.size);
            progress.padded += usize::from(encoded.padded);
            progress.replaced += usize::from(!encoded.replaced.is_empty());
            replacements.insert(entry.addr, encoded.bytes);
        }
        let (data, relocated) = script.rebuild(&replacements)?;
        Ok(Applied {
            data,
            relocated,
            progress,
            issues,
        })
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

/// Fills an exported catalog of `script` with the texts of a Python text
/// file (by address, see [`read_txt`]). A text equal to the original (or
/// to the catalog's `msgid`) stays untranslated. Returns warnings for
/// addresses that are not a text of the script.
pub fn fill_from_txt(
    catalog: &mut Catalog,
    script: &Script,
    texts: &BTreeMap<u32, String>,
) -> Vec<String> {
    let found = entries(script);
    let by_addr: HashMap<usize, &TextEntry> = found.iter().map(|e| (e.addr, e)).collect();
    let by_context: HashMap<&str, usize> = catalog
        .messages
        .iter()
        .enumerate()
        .filter_map(|(i, m)| Some((m.context.as_deref()?.rsplit_once(':')?.1, i)))
        .collect();
    let mut warnings = Vec::new();
    let mut updates = Vec::new();
    for (&addr, text) in texts {
        let Some(entry) = by_addr.get(&(addr as usize)) else {
            warnings.push(format!("0x{addr:08X}: not the address of a text"));
            continue;
        };
        if *text == entry.text {
            continue;
        }
        if let Some(&i) = by_context.get(entry.index.to_string().as_str()) {
            updates.push((i, text));
        }
    }
    for (i, text) in updates {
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

    fn sjis(text: &str) -> Vec<u8> {
        encoding_rs::SHIFT_JIS.encode(text).0.into_owned()
    }

    /// title, named message, plain message, jump over the choice to the end.
    fn script() -> Script {
        let mut d = vec![0xE0];
        d.extend(sjis("題\0")); // 0x00..0x04
        d.extend([0x42, 1, 0, 0, 0, 0]);
        d.extend(sjis("少女\0こんにちは%K%P\0")); // 0x04..
        d.extend([0x41, 2, 0, 0, 0]);
        d.extend(sjis("はい%K%P\0"));
        let jump = d.len();
        d.extend([0x06, 0, 0, 0, 0, 0]);
        d.extend([0x02, 1, 0, 1, 0]);
        d.extend(sjis("行く\0"));
        d.extend([0; 11]);
        let end = d.len() as u32;
        d[jump + 1..jump + 5].copy_from_slice(&end.to_le_bytes());
        d.push(0xFF);
        Script::parse(d).unwrap()
    }

    #[test]
    fn entries_and_export() {
        let s = script();
        let found = entries(&s);
        let kinds: Vec<_> = found.iter().map(|e| e.kind).collect();
        use FieldKind::*;
        assert_eq!(kinds, [Title, Name, Message, Message, Choice]);
        assert_eq!(found[2].speaker.as_deref(), Some("少女"));
        assert_eq!(found[3].speaker, None);
        assert_eq!(found[2].text, "こんにちは%K%P");

        let catalog = export("CCA0001.wsc", &s, "es", None);
        let m = &catalog.messages[2];
        assert_eq!(m.context.as_deref(), Some("cca0001:2"));
        assert_eq!(m.extracted_comments, ["spoken by 少女"]);
        assert_eq!(
            m.references,
            [format!("CCA0001.wsc:0x{:08X}", found[2].addr)]
        );
        assert_eq!(catalog.messages[1].extracted_comments, ["speaker's name"]);
    }

    #[test]
    fn codes_in_order() {
        assert_eq!(
            codes("%FF%LC　a%XS48難。%XE%K%P 100%"),
            ["%FF", "%LC", "%XS48", "%XE", "%K", "%P"]
        );
    }

    #[test]
    fn encoding() {
        let e = encode("Hola", None, None).unwrap();
        assert_eq!(
            (e.bytes.as_slice(), e.padded, e.lost),
            (&b"Hola"[..], false, None)
        );
        let e = encode("Hola", None, Some(7)).unwrap();
        assert_eq!((e.bytes.as_slice(), e.padded), (&b"Hola  "[..], true));
        let e = encode("あいう", None, Some(6)).unwrap();
        assert_eq!((e.bytes, e.lost.as_deref()), (sjis("あい "), Some("う")));
        assert_eq!(
            encode("ñandú", None, None).unwrap_err(),
            EncodeError::Unmappable("ñú".into())
        );
        let map = CharMap::parse("ñ=ｱ\nú=ｲ\n").unwrap();
        let e = encode("ñandú", Some(&map), None).unwrap();
        assert_eq!(e.bytes, sjis("ｱandｲ"));
        assert_eq!(e.replaced, ["ñ", "ú"]);
        assert_eq!(encode("a\0b", None, None).unwrap_err(), EncodeError::Nul);
    }

    #[test]
    fn apply_relocates_and_reports() {
        let s = script();
        let mut catalog = export("CCA0001.wsc", &s, "es", None);
        catalog.messages[2].string = "¡Hola a todos!%K%P".into(); // ¡ is not Shift-JIS
        catalog.messages[3].string = "Sí, claro".into();
        catalog.messages[4].string = "Ir a la azotea".into();
        catalog.messages[0].id = "otro".into(); // stale
        catalog.messages[0].string = "Title".into();
        let mut t = Translation::new();
        assert!(t.add_catalog("a.po", &catalog).is_empty());
        let map = CharMap::parse("í=ｱ\n").unwrap();
        let applied = t.apply("CCA0001.wsc", &s, Some(&map), false).unwrap();
        let p = applied.progress;
        assert_eq!((p.total, p.translated, p.grew, p.replaced), (5, 2, 2, 1));
        assert_eq!(applied.relocated, 1);
        assert_eq!(applied.issues.len(), 3, "{:?}", applied.issues);
        assert!(matches!(applied.issues[0], Issue::Stale { index: 0, .. }));
        assert!(matches!(
            applied.issues[1],
            Issue::Encoding { index: 2, .. }
        ));
        assert!(matches!(applied.issues[2], Issue::Codes { index: 3, .. }));
        let out = Script::parse(applied.data).unwrap();
        let texts: Vec<_> = entries(&out).into_iter().map(|e| e.text).collect();
        assert_eq!(
            texts,
            [
                "題",
                "少女",
                "こんにちは%K%P",
                "Sｱ, claro",
                "Ir a la azotea"
            ]
        );

        // Fixed mode: same size, no jump moves.
        let applied = t.apply("CCA0001.wsc", &s, Some(&map), true).unwrap();
        assert_eq!(applied.data.len(), s.data().len());
        assert_eq!(applied.relocated, 0);
        assert_eq!(applied.progress.cut, 2);
    }

    #[test]
    fn python_text_files() {
        let s = script();
        let found = entries(&s);
        let texts = BTreeMap::from([
            (found[3].addr as u32, "Sí%K%P".to_string()),
            (found[0].addr as u32, "題".to_string()),
            (2, "x".to_string()),
        ]);
        let mut catalog = export("CCA0001.wsc", &s, "es", None);
        let warnings = fill_from_txt(&mut catalog, &s, &texts);
        assert_eq!(warnings, ["0x00000002: not the address of a text"]);
        let strings: Vec<_> = catalog.messages.iter().map(|m| m.string.as_str()).collect();
        assert_eq!(strings, ["", "", "", "Sí%K%P", ""]);
    }
}
