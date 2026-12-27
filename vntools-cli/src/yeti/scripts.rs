//! The scripts of `sn.bin`: `disasm` and `text`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use yeti_regista::lzss;
use yeti_regista::script::{self, Script};
use yeti_regista::text::{self, CharMap, FIXED_ONLY, Progress, Translation, script_name};

use crate::adv2::percent;

/// A decompressed `sn.bin`: every entry as stored (the tail table last)
/// and the scripts parsed, by index.
pub struct SnBin {
    pub entries: Vec<Vec<u8>>,
    pub scripts: Vec<(usize, Script)>,
}

/// Reads and parses a `sn.bin` file.
pub fn read_sn(path: &Path) -> Result<SnBin, String> {
    let err = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    let packed = fs::read(path).map_err(|e| err(&e))?;
    let data = lzss::decode(&packed).map_err(|e| err(&e))?;
    let entries = script::read_sn(&data).map_err(|e| err(&e))?;
    let tails = script::trailers(&entries);
    let last = entries.len().saturating_sub(1);
    let mut scripts = Vec::with_capacity(last);
    for (i, data) in entries.iter().enumerate() {
        match Script::parse(data, tails[i]) {
            Ok(s) => scripts.push((i, s)),
            Err(_) if i == last => {}
            Err(e) => {
                return Err(format!(
                    "{}: script {}: {e}",
                    path.display(),
                    script_name(i)
                ));
            }
        }
    }
    Ok(SnBin {
        entries: entries.iter().map(|e| e.to_vec()).collect(),
        scripts,
    })
}

/// A listing of every script, `<output>/<NNN>.txt`.
pub fn disasm(path: &Path, output: &Path) -> Result<(), String> {
    let sn = read_sn(path)?;
    fs::create_dir_all(output).map_err(|e| format!("{}: {e}", output.display()))?;
    for (i, s) in &sn.scripts {
        let target = output.join(format!("{}.txt", script_name(*i)));
        fs::write(&target, s.listing()).map_err(|e| format!("{}: {e}", target.display()))?;
    }
    println!(
        "disassembled {} scripts to {}",
        sn.scripts.len(),
        output.display()
    );
    Ok(())
}

fn read_text(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn read_charmap(path: Option<&Path>) -> Result<Option<CharMap>, String> {
    path.map(|p| CharMap::parse(&read_text(p)?).map_err(|e| format!("{}: {e}", p.display())))
        .transpose()
}

fn po_file(output: &Path, index: usize) -> PathBuf {
    output.join(format!("{}.po", script_name(index)))
}

/// One PO file per script with text, `<output>/<NNN>.po`.
pub fn text_export(
    path: &Path,
    output: &Path,
    lang: &str,
    charmap: Option<&Path>,
    force: bool,
) -> Result<(), String> {
    let sn = read_sn(path)?;
    let charmap = read_charmap(charmap)?;
    let catalogs = sn
        .scripts
        .iter()
        .map(|(i, s)| {
            (
                po_file(output, *i),
                text::export(*i, s, lang, charmap.as_ref()),
            )
        })
        .collect();
    crate::write_catalogs(output, catalogs, force)
}

/// The export, with the texts of the Python tool's `<NNN>.txt` files of
/// `txt_dir` filled in as translations.
pub fn text_import_txt(
    path: &Path,
    txt_dir: &Path,
    output: &Path,
    lang: &str,
    charmap: Option<&Path>,
    force: bool,
) -> Result<(), String> {
    let sn = read_sn(path)?;
    let charmap = read_charmap(charmap)?;
    let mut txt_files: BTreeMap<String, PathBuf> = BTreeMap::new();
    for item in fs::read_dir(txt_dir).map_err(|e| format!("{}: {e}", txt_dir.display()))? {
        let p = item
            .map_err(|e| format!("{}: {e}", txt_dir.display()))?
            .path();
        if p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("txt")) {
            let stem = p
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            txt_files.insert(stem, p);
        }
    }
    let (mut lines, mut imported, mut files) = (0, 0, 0);
    let mut catalogs = Vec::new();
    for (i, s) in &sn.scripts {
        let mut catalog = text::export(*i, s, lang, charmap.as_ref());
        if let Some(txt) = txt_files.remove(&script_name(*i)) {
            files += 1;
            let (texts, warnings) = text::read_txt(&read_text(&txt)?);
            for w in warnings {
                eprintln!("{}: {w}", txt.display());
            }
            lines += texts.len();
            for w in text::fill_from_txt(&mut catalog, s, &texts) {
                eprintln!("warning: {}: {w}", txt.display());
            }
            imported += catalog
                .messages
                .iter()
                .filter(|m| m.is_translated())
                .count();
        }
        catalogs.push((po_file(output, *i), catalog));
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

/// Every entry of `sn.bin` with the translation applied, after reporting
/// issues and progress. Also returns the number of issues.
fn translate(
    sn: &SnBin,
    dir: &Path,
    charmap: Option<&Path>,
    fixed: bool,
) -> Result<(Vec<Vec<u8>>, usize), String> {
    let charmap = read_charmap(charmap)?;
    let (translation, mut issues) =
        Translation::load_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    issues.extend(translation.unknown_scripts(sn.scripts.iter().map(|(i, _)| *i)));
    let (mut total, mut relocated, mut changed) = (Progress::default(), 0, 0);
    let mut out = sn.entries.clone();
    for (i, s) in &sn.scripts {
        if !translation.has_script(*i) {
            total.total += text::entries(s).len();
            continue;
        }
        if !fixed && FIXED_ONLY.contains(i) {
            println!(
                "note: {}: debug menu script, rebuilt with fixed size",
                script_name(*i)
            );
        }
        let applied = translation
            .apply(*i, s, charmap.as_ref(), fixed)
            .map_err(|e| {
                format!(
                    "{}: {e}{}",
                    script_name(*i),
                    if fixed { "" } else { " (try --fixed)" }
                )
            })?;
        total += applied.progress;
        relocated += applied.relocated;
        changed += usize::from(applied.data != s.data());
        issues.extend(applied.issues);
        out[*i] = applied.data;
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
    let sn = read_sn(path)?;
    let (_, issues) = translate(&sn, dir, charmap, fixed)?;
    if issues == 0 {
        Ok(())
    } else {
        Err(format!("{issues} problems found"))
    }
}

/// Writes `sn.bin` with the translations applied, compressed again.
pub fn text_apply(
    path: &Path,
    dir: &Path,
    output: &Path,
    charmap: Option<&Path>,
    fixed: bool,
) -> Result<(), String> {
    let sn = read_sn(path)?;
    let (translated, issues) = translate(&sn, dir, charmap, fixed)?;
    let entries: Vec<&[u8]> = translated.iter().map(Vec::as_slice).collect();
    let data = script::build_sn(&entries).map_err(|e| format!("{}: {e}", output.display()))?;
    let packed = lzss::encode(&data).map_err(|e| format!("{}: {e}", output.display()))?;
    crate::write_atomic(output, &packed)?;
    println!(
        "wrote {} ({} bytes){}",
        output.display(),
        packed.len(),
        if issues > 0 {
            format!("; {issues} problems (see above)")
        } else {
            String::new()
        }
    );
    Ok(())
}
