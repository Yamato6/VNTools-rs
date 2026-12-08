//! TOPCAT's TCD3 engine (果てしなく青い、この空の下で…。): `vntools tcd3 ...`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use clap::Subcommand;
use topcat_tcd3::{Entry, Kind, Pack, spd, tct};

use crate::adv2::write_png;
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
