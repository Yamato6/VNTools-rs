//! The `.wsc` scripts of `Rio.arc`: `disasm`.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use willplus_advhd::Script;

use crate::safe_file_name;

/// The scripts of `Rio.arc` (every `WSC` member) or of one extracted
/// `.wsc` file, as `(name, script)`.
pub fn read_scripts(path: &Path) -> Result<Vec<(String, Script)>, String> {
    let is_wsc = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("wsc"));
    if is_wsc {
        let data = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let name = path
            .file_stem()
            .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
        let script =
            Script::from_encrypted(&data).map_err(|e| format!("{}: {e}", path.display()))?;
        return Ok(vec![(name, script)]);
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
        scripts.push((entry.name, script));
    }
    Ok(scripts)
}

/// Writes `<output>/<NAME>.txt`, the listing of each script.
pub fn disasm(path: &Path, output: &Path) -> Result<(), String> {
    let scripts = read_scripts(path)?;
    fs::create_dir_all(output).map_err(|e| format!("{}: {e}", output.display()))?;
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for (name, script) in &scripts {
        let file =
            safe_file_name(name).ok_or_else(|| format!("refusing unsafe script name {name:?}"))?;
        for ins in script.instrs() {
            *counts.entry(ins.name()).or_default() += 1;
        }
        let target = output.join(format!("{file}.txt"));
        fs::write(&target, script.listing(|t| t))
            .map_err(|e| format!("{}: {e}", target.display()))?;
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
