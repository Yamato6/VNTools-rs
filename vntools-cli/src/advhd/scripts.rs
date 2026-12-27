//! The `.wsc` scripts of `Rio.arc`: `disasm` and `text`.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};

use willplus_advhd::Script;
use willplus_advhd::arc::write_arc;
use willplus_advhd::text::{self, CharMap, Progress, Translation};
use willplus_advhd::wsc;

use crate::adv2::percent;
use crate::safe_file_name;

/// One script: its name in the pack (`CCA0001`), its file name
/// (`CCA0001.wsc`) and the script.
pub struct ScriptFile {
    pub name: String,
    pub file: String,
    pub script: Script,
}

fn is_wsc(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("wsc"))
}

/// The scripts of `Rio.arc` (every `WSC` member) or of one extracted
/// `.wsc` file.
pub fn read_scripts(path: &Path) -> Result<Vec<ScriptFile>, String> {
    if is_wsc(path) {
        let data = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let file = path
            .file_name()
            .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
        let name = file.rsplit_once('.').map_or(&*file, |(s, _)| s).to_owned();
        let script =
            Script::from_encrypted(&data).map_err(|e| format!("{}: {e}", path.display()))?;
        return Ok(vec![ScriptFile { name, file, script }]);
    }
    let mut arc = super::open(path)?;
    let entries: Vec<_> = arc
        .entries()
        .iter()
        .filter(|e| e.ext.eq_ignore_ascii_case("WSC"))
        .cloned()
        .collect();
    if entries.is_empty() {
        return Err(format!("{}: no .wsc scripts in this pack", path.display()));
    }
    let mut scripts = Vec::with_capacity(entries.len());
    for entry in entries {
        let data = arc.read(&entry).map_err(|e| e.to_string())?;
        let script = Script::from_encrypted(&data).map_err(|e| format!("{}: {e}", entry.name))?;
        scripts.push(ScriptFile {
            file: entry.file_name(),
            name: entry.name,
            script,
        });
    }
    Ok(scripts)
}

fn read_text(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn read_charmap(path: Option<&Path>) -> Result<Option<CharMap>, String> {
    path.map(|p| CharMap::parse(&read_text(p)?).map_err(|e| format!("{}: {e}", p.display())))
        .transpose()
}

/// Writes `<output>/<NAME>.txt`, the listing of each script.
pub fn disasm(path: &Path, output: &Path, charmap: Option<&Path>) -> Result<(), String> {
    let scripts = read_scripts(path)?;
    let charmap = read_charmap(charmap)?;
    fs::create_dir_all(output).map_err(|e| format!("{}: {e}", output.display()))?;
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for s in &scripts {
        let file = safe_file_name(&s.name)
            .ok_or_else(|| format!("refusing unsafe script name {:?}", s.name))?;
        for ins in s.script.instrs() {
            *counts.entry(ins.name()).or_default() += 1;
        }
        let listing = s.script.listing(|t| match &charmap {
            Some(map) => map.reverse(&t),
            None => t,
        });
        let target = output.join(format!("{file}.txt"));
        fs::write(&target, listing).map_err(|e| format!("{}: {e}", target.display()))?;
    }
    println!(
        "disassembled {} scripts to {}",
        scripts.len(),
        output.display()
    );
    let mut counts: Vec<_> = counts.into_iter().collect();
    counts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    for (name, count) in counts {
        println!("{count:>8}  {name}");
    }
    Ok(())
}

fn po_file(output: &Path, s: &ScriptFile) -> Result<PathBuf, String> {
    let key = text::script_key(&s.file);
    let key = safe_file_name(&key).ok_or_else(|| format!("refusing unsafe script name {key:?}"))?;
    Ok(output.join(format!("{key}.po")))
}

/// One PO file per script with text.
pub fn text_export(
    path: &Path,
    output: &Path,
    lang: &str,
    charmap: Option<&Path>,
    force: bool,
) -> Result<(), String> {
    let scripts = read_scripts(path)?;
    let charmap = read_charmap(charmap)?;
    let mut catalogs = Vec::new();
    for s in &scripts {
        let catalog = text::export(&s.file, &s.script, lang, charmap.as_ref());
        catalogs.push((po_file(output, s)?, catalog));
    }
    crate::write_catalogs(output, catalogs, force)
}

/// The export, with the texts of the Python tool's `<NAME>.txt` files of
/// `txt_dir` filled in as translations.
pub fn text_import_txt(
    path: &Path,
    txt_dir: &Path,
    output: &Path,
    lang: &str,
    charmap: Option<&Path>,
    force: bool,
) -> Result<(), String> {
    let scripts = read_scripts(path)?;
    let charmap = read_charmap(charmap)?;
    let mut txt_files: BTreeMap<String, PathBuf> = BTreeMap::new();
    for item in fs::read_dir(txt_dir).map_err(|e| format!("{}: {e}", txt_dir.display()))? {
        let p = item
            .map_err(|e| format!("{}: {e}", txt_dir.display()))?
            .path();
        if p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("txt")) {
            txt_files.insert(text::script_key(&p.to_string_lossy()), p);
        }
    }
    let (mut lines, mut imported, mut files) = (0, 0, 0);
    let mut catalogs = Vec::new();
    for s in &scripts {
        let mut catalog = text::export(&s.file, &s.script, lang, charmap.as_ref());
        if let Some(txt) = txt_files.remove(&text::script_key(&s.file)) {
            files += 1;
            let (texts, warnings) = text::read_txt(&read_text(&txt)?);
            for w in warnings {
                eprintln!("{}: {w}", txt.display());
            }
            lines += texts.len();
            for w in text::fill_from_txt(&mut catalog, &s.script, &texts) {
                eprintln!("warning: {}: {w}", txt.display());
            }
            imported += catalog
                .messages
                .iter()
                .filter(|m| m.is_translated())
                .count();
        }
        catalogs.push((po_file(output, s)?, catalog));
    }
    for txt in txt_files.values() {
        eprintln!("warning: {}: no such script", txt.display());
    }
    crate::write_catalogs(output, catalogs, force)?;
    println!(
        "{files} text files, {lines} lines read, {imported} differ from the scripts and were imported"
    );
    Ok(())
}

/// Every script with its translation applied, as `(name, decrypted
/// script)`, after reporting issues and progress. Also returns the number
/// of issues.
fn translate(
    scripts: &[ScriptFile],
    one_file: bool,
    dir: &Path,
    charmap: Option<&Path>,
    fixed: bool,
) -> Result<(Vec<Vec<u8>>, usize), String> {
    let charmap = read_charmap(charmap)?;
    let (translation, mut issues) =
        Translation::load_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    // One .wsc file: the other scripts' PO files are not unknown.
    if !one_file {
        issues.extend(translation.unknown_scripts(scripts.iter().map(|s| s.file.as_str())));
    }
    let (mut total, mut relocated, mut changed) = (Progress::default(), 0, 0);
    let mut out = Vec::with_capacity(scripts.len());
    for s in scripts {
        if !translation.has_script(&s.file) {
            total.total += text::entries(&s.script).len();
            out.push(s.script.data().to_vec());
            continue;
        }
        let applied = translation
            .apply(&s.file, &s.script, charmap.as_ref(), fixed)
            .map_err(|e| {
                format!(
                    "{}: {e}{}",
                    s.file,
                    if fixed { "" } else { " (try --fixed)" }
                )
            })?;
        total += applied.progress;
        relocated += applied.relocated;
        changed += usize::from(applied.data != s.script.data());
        issues.extend(applied.issues);
        out.push(applied.data);
    }
    for issue in &issues {
        eprintln!("{issue}");
    }
    println!(
        "translated {} of {} texts ({}%) in {changed} scripts: {} grew, {} shrank, {} cut, {} padded, {} with mapped characters; {relocated} jumps relocated",
        total.translated,
        total.total,
        percent(total.translated, total.total),
        total.grew,
        total.shrank,
        total.cut,
        total.padded,
        total.replaced
    );
    Ok((out, issues.len()))
}

pub fn text_check(
    path: &Path,
    dir: &Path,
    charmap: Option<&Path>,
    fixed: bool,
) -> Result<(), String> {
    let scripts = read_scripts(path)?;
    let (_, issues) = translate(&scripts, is_wsc(path), dir, charmap, fixed)?;
    if issues == 0 {
        Ok(())
    } else {
        Err(format!("{issues} problems found"))
    }
}

/// Writes `Rio.arc` (every member, the scripts translated) or one `.wsc`.
pub fn text_apply(
    path: &Path,
    dir: &Path,
    output: &Path,
    charmap: Option<&Path>,
    fixed: bool,
) -> Result<(), String> {
    let scripts = read_scripts(path)?;
    let (translated, issues) = translate(&scripts, is_wsc(path), dir, charmap, fixed)?;
    let mut name = output.file_name().unwrap_or_default().to_os_string();
    name.push(".tmp");
    let tmp = output.with_file_name(name);
    let written = if is_wsc(path) {
        let data = wsc::encrypt(&translated[0]);
        fs::write(&tmp, &data).map_err(|e| format!("{}: {e}", tmp.display()))?;
        data.len() as u64
    } else {
        let mut by_name: BTreeMap<&str, Vec<u8>> = scripts
            .iter()
            .zip(&translated)
            .map(|(s, data)| (s.name.as_str(), wsc::encrypt(data)))
            .collect();
        let mut arc = super::open(path)?;
        let mut members = Vec::new();
        for entry in arc.entries().to_vec() {
            let translated = if entry.ext.eq_ignore_ascii_case("WSC") {
                by_name.remove(entry.name.as_str())
            } else {
                None
            };
            let data = match translated {
                Some(data) => data,
                None => arc.read(&entry).map_err(|e| e.to_string())?,
            };
            members.push((entry.name, entry.ext, data));
        }
        let file = File::create(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
        write_arc(BufWriter::new(file), &members).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            e.to_string()
        })?;
        fs::metadata(&tmp).map_or(0, |m| m.len())
    };
    fs::rename(&tmp, output).map_err(|e| format!("{}: {e}", output.display()))?;
    println!(
        "wrote {} ({written} bytes){}",
        output.display(),
        if issues > 0 {
            format!("; {issues} problems (see above)")
        } else {
            String::new()
        }
    );
    Ok(())
}
