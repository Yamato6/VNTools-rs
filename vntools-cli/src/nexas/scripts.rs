//! The scripts and tables: `disasm` and `text`.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Path, PathBuf};

use giga_nexas::pac::unique_paths;
use giga_nexas::script::Script;
use giga_nexas::text::{self, CharMap, Document, KnownTexts, Progress, Translation};
use giga_nexas::{Entry, Pac};

use super::files::{refuse_replacing, write_edited};
use super::{TextOutput, TextSource, matches, open, read_file};
use crate::adv2::percent;
use crate::{safe_member_path, write_atomic};

/// A pack, or a single file taken out of one.
struct Source {
    /// The pack and the names of all its members.
    pack: Option<(Pac<BufReader<File>>, Vec<String>)>,
    /// The members asked for: index in the pack, name and contents.
    members: Vec<(usize, String, Vec<u8>)>,
}

fn extension_of(name: &str) -> String {
    let extension = Path::new(name).extension().unwrap_or_default();
    extension.to_string_lossy().to_lowercase()
}

/// Reads the members `wanted` tells by their extension, or the file itself
/// if it has one of those. `filter` only applies to packs.
fn read_source(
    source: &Path,
    wanted: impl Fn(&str) -> bool,
    filter: Option<&str>,
) -> Result<Source, String> {
    let name = source.file_name().unwrap_or_default().to_string_lossy();
    if wanted(&extension_of(&name)) {
        return Ok(Source {
            pack: None,
            members: vec![(0, name.into_owned(), read_file(source)?)],
        });
    }
    let mut pac = open(source)?;
    let entries: Vec<Entry> = pac.entries().to_vec();
    let paths = unique_paths(&entries);
    let mut members = Vec::new();
    for (i, (entry, path)) in entries.iter().zip(&paths).enumerate() {
        if wanted(&entry.extension()) && matches(entry, filter) {
            let data = pac.read(entry).map_err(|e| format!("{path}: {e}"))?;
            members.push((i, path.clone(), data));
        }
    }
    if members.is_empty() {
        return Err(format!("{}: no scripts or tables", source.display()));
    }
    Ok(Source {
        pack: Some((pac, paths)),
        members,
    })
}

/// A listing of every script, `<output>/<name>.txt`.
pub fn disasm(source: &Path, output: &Path, filter: Option<&str>) -> Result<(), String> {
    let scripts = read_source(source, |extension| extension == "bin", filter)?.members;
    let mut failed = 0;
    for (_, name, data) in &scripts {
        let Some((folders, file)) = safe_member_path(name) else {
            eprintln!("error: {name:?}: not a safe file name");
            failed += 1;
            continue;
        };
        let script = match Script::parse(data) {
            Ok(script) => script,
            Err(e) => {
                eprintln!("error: {name}: {e}");
                failed += 1;
                continue;
            }
        };
        let folder = output.join(folders.join("/"));
        fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        write_atomic(
            &folder.join(format!("{file}.txt")),
            script.listing().as_bytes(),
        )?;
    }
    println!(
        "disassembled {} scripts to {}",
        scripts.len() - failed,
        output.display()
    );
    if failed > 0 {
        return Err(format!("{failed} scripts could not be listed"));
    }
    Ok(())
}

/// The scripts and tables of a source.
struct Texts {
    source: Source,
    /// By index in the pack, those that can be read.
    documents: Vec<(usize, String, Document)>,
    known: KnownTexts,
}

fn read_texts(path: &Path) -> Result<Texts, String> {
    let mut source = read_source(path, Document::has_text, None)?;
    let mut documents = Vec::new();
    for (i, name, data) in std::mem::take(&mut source.members) {
        match Document::parse(&extension_of(&name), &data) {
            Ok(document) => documents.push((i, name, document)),
            // Packs hold leftovers that are no tables.
            Err(e) if source.pack.is_some() => eprintln!("warning: skipped {name}: {e}"),
            Err(e) => return Err(format!("{name}: {e}")),
        }
    }
    let known = text::known_texts(documents.iter().map(|(_, _, document)| document));
    Ok(Texts {
        source,
        documents,
        known,
    })
}

fn read_text(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn read_charmap(source: &TextSource) -> Result<Option<CharMap>, String> {
    let read = |path: &PathBuf| {
        CharMap::parse(&read_text(path)?).map_err(|e| format!("{}: {e}", path.display()))
    };
    source.charmap.as_ref().map(read).transpose()
}

/// The name of a member's text file, without folders.
fn text_file(name: &str, extension: &str) -> Result<String, String> {
    if safe_member_path(name).is_none() {
        return Err(format!("{name:?}: not a safe file name"));
    }
    Ok(format!("{}.{extension}", name.replace('/', "_")))
}

/// One PO file per member with text. With `txt`, a folder of the Python
/// tool's text files, those are filled in as translations.
pub fn text_export(
    source: &TextSource,
    txt: Option<&Path>,
    output: &TextOutput,
) -> Result<(), String> {
    let charmap = read_charmap(source)?;
    let texts = read_texts(&source.source)?;
    let reference = output.reference.as_deref().map(read_texts).transpose()?;
    let reference: HashMap<String, &Document> = reference
        .iter()
        .flat_map(|texts| &texts.documents)
        .map(|(_, name, document)| (name.to_lowercase(), document))
        .collect();
    let (mut files, mut lines, mut imported) = (0, 0, 0);
    let mut catalogs = Vec::new();
    for (_, name, document) in &texts.documents {
        let mut catalog =
            text::export(name, document, &texts.known, &output.lang, charmap.as_ref());
        if let Some(reference) = reference.get(&name.to_lowercase()) {
            if let Err(e) = text::add_reference(&mut catalog, document, reference) {
                eprintln!("warning: {name}: {e}");
            }
        }
        if let Some(path) = txt
            .map(|txt| Ok::<_, String>(txt.join(text_file(name, "txt")?)))
            .transpose()?
            .filter(|path| path.is_file())
        {
            let (read, mut warnings) = text::read_txt(&read_text(&path)?);
            files += 1;
            lines += read.len();
            warnings.extend(text::fill_from_txt(&mut catalog, read, charmap.as_ref()));
            for warning in warnings {
                eprintln!("warning: {}: {warning}", path.display());
            }
            imported += catalog
                .messages
                .iter()
                .filter(|m| m.is_translated())
                .count();
        }
        catalogs.push((output.output.join(text_file(name, "po")?), catalog));
    }
    if let Some(txt) = txt.filter(|_| files == 0) {
        return Err(format!(
            "{}: no text files of these scripts or tables",
            txt.display()
        ));
    }
    crate::write_catalogs(&output.output, catalogs, output.force)?;
    if txt.is_some() {
        println!(
            "{files} text files, {lines} lines read, {imported} differ from the game and were imported"
        );
    }
    Ok(())
}

/// The members that the translation in `dir` changes, by index in the pack,
/// after reporting its problems and progress; and how many problems.
fn translate(
    texts: &Texts,
    source: &TextSource,
    dir: &Path,
) -> Result<(HashMap<usize, Vec<u8>>, usize), String> {
    let charmap = read_charmap(source)?;
    let (translation, mut issues) =
        Translation::load_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    issues.extend(
        translation.unknown_members(texts.documents.iter().map(|(_, name, _)| name.as_str())),
    );
    let mut total = Progress::default();
    let mut changed = HashMap::new();
    for (i, name, document) in &texts.documents {
        let applied = translation.apply(name, document, &texts.known, charmap.as_ref());
        total += applied.progress;
        issues.extend(applied.issues);
        if applied.document != *document {
            changed.insert(*i, applied.document.to_bytes());
        }
    }
    for issue in &issues {
        eprintln!("{issue}");
    }
    println!(
        "translated {} of {} texts ({}%) in {} scripts and tables, {} with mapped characters",
        total.translated,
        total.total,
        percent(total.translated, total.total),
        changed.len(),
        total.replaced
    );
    Ok((changed, issues.len()))
}

pub fn text_check(source: &TextSource, dir: &Path) -> Result<(), String> {
    let texts = read_texts(&source.source)?;
    match translate(&texts, source, dir)?.1 {
        0 => Ok(()),
        issues => Err(format!("{issues} problems found")),
    }
}

pub fn text_apply(
    source: &TextSource,
    dir: &Path,
    output: &Path,
    patch: bool,
) -> Result<(), String> {
    if patch {
        refuse_replacing(&source.source, output)?;
    }
    let texts = read_texts(&source.source)?;
    if patch && texts.source.pack.is_none() {
        return Err("--patch needs a pack as the source".to_owned());
    }
    let (changed, issues) = translate(&texts, source, dir)?;
    if issues > 0 {
        println!("{issues} problems (see above)");
    }
    if changed.is_empty() {
        println!("no text changed: nothing was written");
        return Ok(());
    }
    match texts.source.pack {
        Some((pac, paths)) => write_edited(pac, &paths, &changed, &[], patch, output),
        None => {
            for data in changed.values() {
                write_atomic(output, data)?;
            }
            println!("wrote {}", output.display());
            Ok(())
        }
    }
}
