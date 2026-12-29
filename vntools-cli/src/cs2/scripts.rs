//! The scripts: `disasm` and `text`.

use std::collections::HashMap;
use std::path::Path;

use ares_cs2::Cst;
use ares_cs2::text::{self, Progress, Translation};

use super::files::{New, check_patch, write_edited};
use super::{KeyOption, Pack, TextOutput, TextSource, matches, open};
use crate::adv2::percent;
use crate::{progress, read_charmap, read_file, read_text, text_file, write_atomic};

/// The scripts of a pack, or a single one taken out of it.
struct Source {
    pack: Option<Pack>,
    /// Place in the pack, name and contents.
    scripts: Vec<(usize, String, Cst)>,
}

/// `filter` only applies to packs.
fn read_scripts(path: &Path, filter: Option<&str>, key: &KeyOption) -> Result<Source, String> {
    let is_script = path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("cst"));
    if is_script {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let script =
            Cst::parse(&read_file(path)?).map_err(|e| format!("{}: {e}", path.display()))?;
        return Ok(Source {
            pack: None,
            scripts: vec![(0, name.into_owned(), script)],
        });
    }
    let mut pack = open(path, key)?;
    let mut scripts = Vec::new();
    for (i, entry) in pack.entries().to_vec().iter().enumerate() {
        if entry.extension() != "cst" || !matches(entry, filter) {
            continue;
        }
        let data = pack
            .read(entry)
            .map_err(|e| format!("{}: {e}", entry.name))?;
        match Cst::parse(&data) {
            Ok(script) => scripts.push((i, entry.name.clone(), script)),
            Err(e) => eprintln!("warning: skipped {}: {e}", entry.name),
        }
    }
    if scripts.is_empty() {
        return Err(format!("{}: no .cst scripts to read", path.display()));
    }
    Ok(Source {
        pack: Some(pack),
        scripts,
    })
}

/// A listing of every script, `<output>/<name>.txt`.
pub fn disasm(
    source: &Path,
    output: &Path,
    filter: Option<&str>,
    key: &KeyOption,
) -> Result<(), String> {
    let scripts = read_scripts(source, filter, key)?.scripts;
    std::fs::create_dir_all(output).map_err(|e| format!("{}: {e}", output.display()))?;
    for (_, name, script) in &scripts {
        let file = output.join(text_file(name, "txt")?);
        write_atomic(&file, script.listing().as_bytes())?;
    }
    println!("listed {} scripts in {}", scripts.len(), output.display());
    Ok(())
}

/// One PO file per script with text. With `txt`, a folder of the Python
/// tool's text files, those are filled in as translations.
pub fn text_export(
    source: &TextSource,
    txt: Option<&Path>,
    output: &TextOutput,
) -> Result<(), String> {
    let charmap = read_charmap(source.charmap.as_deref())?;
    let scripts = read_scripts(&source.source, None, &source.key)?.scripts;
    let (mut files, mut lines, mut imported) = (0, 0, 0);
    let mut catalogs = Vec::new();
    for (_, name, script) in &scripts {
        let mut catalog = text::export(name, script, &output.lang, charmap.as_ref());
        if let Some(txt) = txt {
            let path = txt.join(text_file(name, "txt")?);
            if path.is_file() {
                let (read, mut warnings) = text::read_txt(&read_text(&path)?);
                files += 1;
                lines += read.len();
                let filled = text::fill_from_txt(&mut catalog, script, read, charmap.as_ref());
                warnings.extend(filled);
                for warning in warnings {
                    eprintln!("warning: {}: {warning}", path.display());
                }
                let translated = catalog.messages.iter().filter(|m| m.is_translated());
                imported += translated.count();
            }
        }
        catalogs.push((output.output.join(text_file(name, "po")?), catalog));
    }
    if let Some(txt) = txt.filter(|_| files == 0) {
        return Err(format!("{}: no text files of these scripts", txt.display()));
    }
    crate::write_catalogs(&output.output, catalogs, output.force)?;
    if txt.is_some() {
        println!(
            "{files} text files, {lines} lines read, {imported} texts differ from the game and were imported"
        );
    }
    Ok(())
}

/// The scripts that the translation in `dir` changes, by their place in the
/// pack, after reporting its problems and progress; and how many problems.
fn translate(
    scripts: &[(usize, String, Cst)],
    source: &TextSource,
    dir: &Path,
) -> Result<(HashMap<usize, New>, usize), String> {
    let charmap = read_charmap(source.charmap.as_deref())?;
    let (translation, mut issues) =
        Translation::load_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    issues.extend(translation.unknown_members(scripts.iter().map(|(_, name, _)| name.as_str())));
    let mut total = Progress::default();
    let mut changed = HashMap::new();
    for (i, name, script) in scripts {
        let applied = translation.apply(name, script, charmap.as_ref());
        let progress = &applied.progress;
        progress::script(name, progress.translated, progress.total);
        total += applied.progress;
        issues.extend(applied.issues);
        if applied.script != *script {
            changed.insert(*i, New::Data(applied.script.to_bytes()));
        }
    }
    progress::problems(&issues);
    println!(
        "translated {} of {} texts ({}%) in {} scripts, {} with mapped characters",
        total.translated,
        total.total,
        percent(total.translated, total.total),
        changed.len(),
        total.replaced
    );
    Ok((changed, issues.len()))
}

pub fn text_check(source: &TextSource, dir: &Path) -> Result<(), String> {
    let scripts = read_scripts(&source.source, None, &source.key)?.scripts;
    match translate(&scripts, source, dir)?.1 {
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
        check_patch(&source.source, output)?;
    }
    let Source { pack, scripts } = read_scripts(&source.source, None, &source.key)?;
    if patch && pack.is_none() {
        return Err("--patch needs a pack as the source".to_owned());
    }
    let (changed, issues) = translate(&scripts, source, dir)?;
    if issues > 0 {
        println!("{issues} problems (see above)");
    }
    if changed.is_empty() {
        println!("no text changed: nothing was written");
        return Ok(());
    }
    if let Some(pack) = pack {
        return write_edited(pack, &changed, &[], patch, output);
    }
    for new in changed.values() {
        if let New::Data(data) = new {
            write_atomic(output, data)?;
        }
    }
    println!("wrote {}", output.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs::{self, File};

    use ares_cs2::IntWriter;
    use ares_cs2::cst::{Kind, Line};

    use super::*;

    fn script(texts: [&str; 2]) -> Cst {
        let line = |text: &str| Line {
            mark: 1,
            kind: Kind::Text,
            text: text.into(),
        };
        Cst {
            blocks: Vec::new(),
            lines: texts.map(line).to_vec(),
        }
    }

    #[test]
    fn a_translation_goes_into_the_pack_and_a_single_script() {
        let folder = std::env::temp_dir().join(format!("vntools-cst-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let file = |name: &str| folder.join(name);
        let members = [
            ("a.cst", script(["one", "two"]).to_bytes()),
            ("b.cst", script(["three", "four"]).to_bytes()),
            ("c.txt", b"no script".to_vec()),
        ];
        let table = members
            .each_ref()
            .map(|(name, data)| (name.as_bytes().to_vec(), data.len() as u32));
        let pack = File::create(file("scene.int")).unwrap();
        let mut writer = IntWriter::new(pack, &table, None).unwrap();
        for (_, data) in &members {
            writer.write(&data[..]).unwrap();
        }
        writer.finish().unwrap();
        fs::write(file("a.cst"), &members[0].1).unwrap();

        fs::create_dir(file("txt")).unwrap();
        fs::write(file("txt/a.cst.txt"), "0000|one\n0001|dos\n").unwrap();
        let source = |name: &str| TextSource {
            source: file(name),
            charmap: None,
            key: KeyOption { passphrase: None },
        };
        let po = file("po");
        let output = TextOutput {
            output: po.clone(),
            lang: "es".to_owned(),
            force: false,
        };
        text_export(&source("scene.int"), Some(&file("txt")), &output).unwrap();
        assert!(po.join("b.cst.po").is_file());
        assert!(text_export(&source("scene.int"), None, &output).is_err());
        text_check(&source("scene.int"), &po).unwrap();

        let key = KeyOption { passphrase: None };
        let apply = |from: &str, to: &str, patch| text_apply(&source(from), &po, &file(to), patch);
        apply("scene.int", "update50.int", true).unwrap();
        let mut patch = open(&file("update50.int"), &key).unwrap();
        let only = patch.entries().to_vec();
        assert_eq!(only.len(), 1);
        assert_eq!(only[0].name, "a.cst");
        let translated = Cst::parse(&patch.read(&only[0]).unwrap()).unwrap();
        assert_eq!(translated, script(["one", "dos"]));
        drop(patch);
        assert!(apply("scene.int", "scene.int", true).is_err());
        assert!(apply("a.cst", "update51.int", true).is_err());

        // Over the original.
        apply("scene.int", "scene.int", false).unwrap();
        let mut pack = open(&file("scene.int"), &key).unwrap();
        let entries = pack.entries().to_vec();
        let edited = Cst::parse(&pack.read(&entries[0]).unwrap()).unwrap();
        assert_eq!(edited, script(["one", "dos"]));
        for i in [1, 2] {
            assert_eq!(pack.read(&entries[i]).unwrap(), members[i].1);
        }

        apply("a.cst", "new.cst", false).unwrap();
        let new = fs::read(file("new.cst")).unwrap();
        assert_eq!(Cst::parse(&new).unwrap(), edited);

        disasm(&file("a.cst"), &file("list"), None, &key).unwrap();
        assert!(file("list/a.cst.txt").is_file());
        drop(pack);
        fs::remove_dir_all(&folder).unwrap();
    }
}
