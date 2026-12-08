//! TOPCAT's TCD3 engine (果てしなく青い、この空の下で…。): `vntools tcd3 ...`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use clap::Subcommand;
use topcat_tcd3::script::{Body, Names};
use topcat_tcd3::text::{self, Translation};
use topcat_tcd3::{Entry, Kind, Pack, Script, spd, tct};

use crate::adv2::{percent, write_png};
use crate::safe_file_name;

#[derive(Subcommand)]
pub enum Command {
    /// Show the sections of a .TCD pack and a per-directory summary.
    Info {
        /// Path to a .TCD pack.
        pack: PathBuf,
    },
    /// List the members of a pack.
    List {
        /// Path to a .TCD pack.
        pack: PathBuf,
        /// Only list members whose name contains this text (case-insensitive).
        #[arg(short, long)]
        filter: Option<String>,
    },
    /// Extract members into a folder (one subfolder per pack directory),
    /// as stored or converted.
    Extract {
        /// Path to a .TCD pack.
        pack: PathBuf,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
        /// Only extract members whose name contains this text (case-insensitive).
        #[arg(short, long)]
        filter: Option<String>,
        /// Convert instead of copying: .SPD images to PNG, .TCT scripts
        /// to their unpacked bytecode (.bin).
        #[arg(short, long)]
        convert: bool,
    },
    /// Disassemble every script of DATA2.TCD (one <name>.txt per script),
    /// naming variables from INIT's FW_INIT and labels from the pack.
    Disasm {
        /// Path to DATA2.TCD.
        pack: PathBuf,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Export the scripts' text for translation, or check a translation.
    #[command(subcommand)]
    Text(TextCommand),
}

#[derive(Subcommand)]
pub enum TextCommand {
    /// Write one PO file per script with the text shown to the player
    /// (messages, speaker names, choices), ready for translation.
    Export {
        /// Path to DATA2.TCD.
        pack: PathBuf,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
        /// Language code for the PO headers (e.g. es, en, pt_BR).
        #[arg(short, long, default_value = "")]
        lang: String,
        /// Overwrite PO files that already exist.
        #[arg(long)]
        force: bool,
    },
    /// Check a folder of translated PO files against the game: stale or
    /// unknown entries, malformed markup, and progress.
    Check {
        /// Path to DATA2.TCD.
        pack: PathBuf,
        /// Folder with the translated PO files.
        translation: PathBuf,
    },
}

pub fn run(command: Command) -> Result<(), String> {
    match command {
        Command::Info { pack } => info(&pack),
        Command::List { pack, filter } => list(&pack, filter.as_deref()),
        Command::Extract {
            pack,
            output,
            filter,
            convert,
        } => extract(&pack, &output, filter.as_deref(), convert),
        Command::Disasm { pack, output } => disasm(&pack, &output),
        Command::Text(TextCommand::Export {
            pack,
            output,
            lang,
            force,
        }) => text_export(&pack, &output, &lang, force),
        Command::Text(TextCommand::Check { pack, translation }) => text_check(&pack, &translation),
    }
}

fn open(path: &Path) -> Result<Pack<std::io::BufReader<fs::File>>, String> {
    Pack::open(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn matches(entry: &Entry, filter: Option<&str>) -> bool {
    filter.is_none_or(|f| entry.name.to_lowercase().contains(&f.to_lowercase()))
}

fn info(path: &Path) -> Result<(), String> {
    let pack = open(path)?;
    println!("pack:    {}", path.display());
    println!("members: {}", pack.count());
    for s in pack.sections() {
        println!(
            ".{} section: {} files in {} directories, index at {:#x}, names {}/{} bytes",
            s.kind.extension(),
            s.file_count,
            s.dir_count,
            s.index_offset,
            s.dir_name_len,
            s.file_name_len,
        );
        if s.kind == Kind::Tct {
            println!("  labels: {} of {} bytes", s.label_count, s.label_len);
        }
    }
    let mut by_dir: BTreeMap<&str, (usize, u64)> = BTreeMap::new();
    for entry in pack.entries() {
        let slot = by_dir.entry(entry.dir.as_str()).or_default();
        slot.0 += 1;
        slot.1 += entry.size;
    }
    println!("by directory:");
    for (dir, (count, bytes)) in by_dir {
        println!("  {dir:<10} {count:>6} members {bytes:>12} bytes");
    }
    Ok(())
}

fn list(path: &Path, filter: Option<&str>) -> Result<(), String> {
    let pack = open(path)?;
    println!("{:<36} {:>12} {:>10}", "name", "offset", "size");
    for entry in pack.entries().iter().filter(|e| matches(e, filter)) {
        println!(
            "{:<36} {:>#12x} {:>10}",
            entry.name, entry.offset, entry.size
        );
    }
    Ok(())
}

/// `output\DIR\SUBDIR`, refusing names that could escape `output`.
fn member_dir(output: &Path, entry: &Entry) -> Result<PathBuf, String> {
    let mut dir = output.to_path_buf();
    for part in entry.dir.split('\\') {
        let part = safe_file_name(part)
            .ok_or_else(|| format!("refusing unsafe directory {:?}", entry.dir))?;
        dir.push(part);
    }
    Ok(dir)
}

fn extract(path: &Path, output: &Path, filter: Option<&str>, convert: bool) -> Result<(), String> {
    let mut pack = open(path)?;
    let entries: Vec<Entry> = pack
        .entries()
        .iter()
        .filter(|e| matches(e, filter))
        .cloned()
        .collect();
    for entry in &entries {
        let dir = member_dir(output, entry)?;
        fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let stem = safe_file_name(&entry.stem)
            .ok_or_else(|| format!("refusing unsafe member name {:?}", entry.name))?;
        let data = pack
            .read(entry)
            .map_err(|e| format!("{}: {e}", entry.name))?;
        if convert && entry.kind == Kind::Spd {
            let image = spd::decode(&data).map_err(|e| format!("{}: {e}", entry.name))?;
            write_png(&dir.join(format!("{stem}.png")), &image, None)
                .map_err(|e| format!("{}: {e}", entry.name))?;
        } else if convert && entry.kind == Kind::Tct {
            let code = tct::unpack(&data).map_err(|e| format!("{}: {e}", entry.name))?;
            let target = dir.join(format!("{stem}.bin"));
            fs::write(&target, code).map_err(|e| format!("{}: {e}", target.display()))?;
        } else {
            let target = dir.join(format!("{stem}.{}", entry.kind.extension()));
            fs::write(&target, data).map_err(|e| format!("{}: {e}", target.display()))?;
        }
    }
    println!(
        "extracted {} members to {}",
        entries.len(),
        output.display()
    );
    Ok(())
}

/// The open pack and every script in it, parsed.
type Scripts = (Pack<std::io::BufReader<fs::File>>, Vec<(Entry, Script)>);

/// Every script of a pack, parsed, as `(entry, script)`.
fn read_scripts(path: &Path) -> Result<Scripts, String> {
    let mut pack = open(path)?;
    let entries: Vec<Entry> = pack
        .entries()
        .iter()
        .filter(|e| e.kind == Kind::Tct)
        .cloned()
        .collect();
    let mut scripts = Vec::new();
    for entry in entries {
        let data = pack
            .read(&entry)
            .map_err(|e| format!("{}: {e}", entry.name))?;
        let code = tct::unpack(&data).map_err(|e| format!("{}: {e}", entry.name))?;
        let script = Script::parse(&code).map_err(|e| format!("{}: {e}", entry.name))?;
        scripts.push((entry, script));
    }
    Ok((pack, scripts))
}

fn disasm(path: &Path, output: &Path) -> Result<(), String> {
    let (pack, scripts) = read_scripts(path)?;
    let variables = scripts
        .iter()
        .find(|(e, _)| e.stem == "INIT")
        .map(|(_, s)| s.variable_names())
        .unwrap_or_default();
    let labels = pack.labels().cloned().unwrap_or_default();
    let names = Names {
        variables: &variables,
        labels: &labels.names,
    };
    fs::create_dir_all(output).map_err(|e| format!("{}: {e}", output.display()))?;
    for (entry, script) in &scripts {
        let stem = safe_file_name(&entry.stem)
            .ok_or_else(|| format!("refusing unsafe member name {:?}", entry.name))?;
        let mut text = String::new();
        for record in &script.records {
            for (label, offset) in labels.of_script(entry.index as usize) {
                if offset as usize == record.offset {
                    text.push_str(&format!("*{label}\n"));
                }
            }
            text.push_str(&record.disassemble(&names));
            text.push('\n');
        }
        let target = output.join(format!("{stem}.txt"));
        fs::write(&target, text).map_err(|e| format!("{}: {e}", target.display()))?;
    }
    let unused = scripts
        .iter()
        .flat_map(|(_, s)| &s.records)
        .filter(|r| matches!(r.body, Body::Args(_)) && r.keyword() == "?")
        .count();
    println!(
        "disassembled {} scripts to {} ({unused} records with unknown opcodes)",
        scripts.len(),
        output.display()
    );
    Ok(())
}

fn text_export(pack: &Path, output: &Path, lang: &str, force: bool) -> Result<(), String> {
    let (_, scripts) = read_scripts(pack)?;
    let speakers = text::speaker_names(scripts.iter().map(|(_, s)| s));
    let catalogs = scripts
        .iter()
        .map(|(entry, script)| {
            let file = output.join(format!("{}.po", text::script_key(&entry.name)));
            (file, text::export(&entry.name, script, &speakers, lang))
        })
        .collect();
    crate::write_catalogs(output, catalogs, force)
}

fn text_check(pack: &Path, dir: &Path) -> Result<(), String> {
    let (_, scripts) = read_scripts(pack)?;
    let speakers = text::speaker_names(scripts.iter().map(|(_, s)| s));
    let (translation, mut issues) =
        Translation::load_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    issues.extend(translation.unknown_scripts(scripts.iter().map(|(e, _)| e.name.as_str())));

    let (mut total, mut translated) = (0, 0);
    let mut rows = Vec::new();
    for (entry, script) in &scripts {
        let (_, progress, found) = translation.apply(&entry.name, script, &speakers);
        total += progress.total;
        translated += progress.translated;
        if progress.translated > 0 {
            rows.push((text::script_key(&entry.name), progress));
        }
        issues.extend(found);
    }
    for issue in &issues {
        eprintln!("{issue}");
    }
    for (key, p) in &rows {
        println!(
            "{key:<12} {:>5} / {:<5} {:>3}%",
            p.translated,
            p.total,
            percent(p.translated, p.total)
        );
    }
    println!(
        "translated {translated} of {total} texts ({}%) in {} scripts",
        percent(translated, total),
        rows.len()
    );
    if issues.is_empty() {
        Ok(())
    } else {
        Err(format!("{} problems found", issues.len()))
    }
}
