//! The scripts of `sn.bin`: `disasm`.

use std::fs;
use std::path::Path;

use yeti_regista::lzss;
use yeti_regista::script::{self, Script};

/// The name of script `index` in file names (`007`).
pub fn script_name(index: usize) -> String {
    format!("{index:03}")
}

/// The scripts of a `sn.bin` file, by index, the tail table left out.
pub fn read_scripts(path: &Path) -> Result<Vec<(usize, Script)>, String> {
    let err = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    let packed = fs::read(path).map_err(|e| err(&e))?;
    let data = lzss::decode(&packed).map_err(|e| err(&e))?;
    let scripts = script::read_sn(&data).map_err(|e| err(&e))?;
    let tails = script::trailers(&scripts);
    let last = scripts.len().saturating_sub(1);
    let mut out = Vec::with_capacity(last);
    for (i, data) in scripts.iter().enumerate() {
        match Script::parse(data, tails[i]) {
            Ok(s) => out.push((i, s)),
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
    Ok(out)
}

/// A listing of every script, `<output>/<NNN>.txt`.
pub fn disasm(path: &Path, output: &Path) -> Result<(), String> {
    let scripts = read_scripts(path)?;
    fs::create_dir_all(output).map_err(|e| format!("{}: {e}", output.display()))?;
    for (i, s) in &scripts {
        let target = output.join(format!("{}.txt", script_name(*i)));
        fs::write(&target, s.listing()).map_err(|e| format!("{}: {e}", target.display()))?;
    }
    println!(
        "disassembled {} scripts to {}",
        scripts.len(),
        output.display()
    );
    Ok(())
}
