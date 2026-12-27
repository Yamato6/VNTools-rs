//! The Yeti/Regista engine (CROSS†CHANNEL -Final Complete-): `vntools yeti ...`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

use clap::Subcommand;
use criware::Cpk;
use yeti_regista::{lzss, unpack_member};

use crate::safe_member_path;

#[derive(Subcommand)]
pub enum Command {
    /// List the members of a .cpk pack with their sizes.
    List {
        /// Path to a .cpk pack.
        pack: PathBuf,
    },
    /// Extract every member decompressed (CRILAYLA or Yeti LZSS) as
    /// <id>.bin; the packs have no file names, only IDs.
    Extract {
        /// Path to a .cpk pack.
        pack: PathBuf,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
        /// Only these IDs: a list of numbers and ranges, e.g. `0-40,100`.
        #[arg(long, value_parser = parse_ids)]
        ids: Option<BTreeSet<u64>>,
    },
    /// Write a copy of a .cpk pack with the <id>.bin (as `extract` wrote
    /// them) or <id>.hca files of a folder that differ from the original.
    /// Members that were Yeti LZSS are compressed again; the rest are
    /// stored uncompressed. An unchanged folder gives the same pack.
    Pack {
        /// The original .cpk pack.
        original: PathBuf,
        /// Folder with <id>.bin or <id>.hca files.
        folder: PathBuf,
        /// The .cpk pack to write (may be the original; replaced only once
        /// it is complete).
        #[arg(short, long)]
        output: PathBuf,
    },
}

pub fn run(command: Command) -> Result<(), String> {
    match command {
        Command::List { pack } => list(&pack),
        Command::Extract { pack, output, ids } => extract(&pack, &output, ids.as_ref()),
        Command::Pack {
            original,
            folder,
            output,
        } => pack(&original, &folder, &output),
    }
}

pub(crate) fn open(path: &Path) -> Result<Cpk<BufReader<File>>, String> {
    Cpk::open(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn list(path: &Path) -> Result<(), String> {
    let cpk = open(path)?;
    let mode = cpk.mode().map_or("?".to_owned(), |m| m.to_string());
    println!(
        "{}: CpkMode {mode}, {} members, align {}",
        path.display(),
        cpk.entries().len(),
        cpk.align()
    );
    let mut total = 0;
    for entry in cpk.entries() {
        let mark = if entry.compressed() { "CRILAYLA" } else { "" };
        println!("{:<12} {:>12}  {mark}", entry.path, entry.size);
        total += entry.size;
    }
    println!("total: {total} bytes");
    Ok(())
}

/// `0-40,100` → {0, 1, …, 40, 100}.
pub(crate) fn parse_ids(text: &str) -> Result<BTreeSet<u64>, String> {
    let number = |s: &str| {
        s.trim()
            .parse::<u64>()
            .map_err(|_| format!("{s:?} is not an ID"))
    };
    let mut ids = BTreeSet::new();
    for part in text.split(',') {
        match part.split_once('-') {
            Some((a, b)) => {
                let (a, b) = (number(a)?, number(b)?);
                if b < a || b - a > 1_000_000 {
                    return Err(format!("bad range {part:?}"));
                }
                ids.extend(a..=b);
            }
            None => {
                ids.insert(number(part)?);
            }
        }
    }
    Ok(ids)
}

fn extract(path: &Path, output: &Path, ids: Option<&BTreeSet<u64>>) -> Result<(), String> {
    let mut cpk = open(path)?;
    let entries = cpk.entries().to_vec();
    let mut count = 0;
    for entry in &entries {
        if ids.is_some_and(|ids| entry.id.is_none_or(|id| !ids.contains(&id))) {
            continue;
        }
        let Some((dirs, file)) = safe_member_path(&entry.path) else {
            eprintln!("warning: skipped {:?}: not a safe file name", entry.path);
            continue;
        };
        let stored = cpk
            .read(entry)
            .map_err(|e| format!("{}: {e}", entry.path))?;
        let (data, _) = unpack_member(stored, entry.compressed());
        let folder = dirs.iter().fold(output.to_path_buf(), |p, d| p.join(d));
        fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        let target = folder.join(file);
        fs::write(&target, data).map_err(|e| format!("{}: {e}", target.display()))?;
        count += 1;
    }
    println!(
        "extracted {count} of {} members to {}",
        entries.len(),
        output.display()
    );
    Ok(())
}

/// Writes `output.tmp` with `write`; [`finish_temporary`] renames it into
/// place. Nothing is left behind on failure.
pub(crate) fn write_temporary(
    output: &Path,
    write: impl FnOnce(&mut BufWriter<File>) -> Result<(), String>,
) -> Result<PathBuf, String> {
    let mut temporary = output.as_os_str().to_owned();
    temporary.push(".tmp");
    let temporary = PathBuf::from(temporary);
    let result = (|| {
        let file = File::create(&temporary).map_err(|e| format!("{}: {e}", temporary.display()))?;
        let mut out = BufWriter::new(file);
        write(&mut out)?;
        out.flush()
            .map_err(|e| format!("{}: {e}", temporary.display()))
    })();
    match result {
        Ok(()) => Ok(temporary),
        Err(e) => {
            let _ = fs::remove_file(&temporary);
            Err(e)
        }
    }
}

pub(crate) fn finish_temporary(temporary: &Path, output: &Path) -> Result<(), String> {
    fs::rename(temporary, output).map_err(|e| {
        let _ = fs::remove_file(temporary);
        format!("{}: {e}", output.display())
    })
}

fn pack(original: &Path, folder: &Path, output: &Path) -> Result<(), String> {
    let mut cpk = open(original)?;
    let entries = cpk.entries().to_vec();
    let mut replace = BTreeMap::new();
    for entry in &entries {
        let Some(id) = entry.id else { continue };
        let Some(path) = ["bin", "hca"]
            .iter()
            .map(|ext| folder.join(format!("{id:05}.{ext}")))
            .find(|p| p.is_file())
        else {
            continue;
        };
        let new = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let stored = cpk
            .read(entry)
            .map_err(|e| format!("{}: {e}", entry.path))?;
        let (old, lzss) = unpack_member(stored, entry.compressed());
        if new != old {
            let data = if lzss {
                lzss::encode(&new).map_err(|e| format!("{}: {e}", path.display()))?
            } else {
                new
            };
            println!(
                "  replaced: {}",
                path.file_name().unwrap_or_default().to_string_lossy()
            );
            replace.insert(id, data);
        }
    }
    let temporary = write_temporary(output, |out| {
        cpk.write_itoc(out, &replace)
            .map_err(|e| format!("{}: {e}", original.display()))
    })?;
    // The original is closed first, so it may be the output.
    drop(cpk);
    finish_temporary(&temporary, output)?;
    println!(
        "pack written: {} ({} replaced, {} members in total)",
        output.display(),
        replace.len(),
        entries.len()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_lists_and_ranges() {
        let ids = parse_ids("0-3, 10,7").unwrap();
        assert_eq!(ids.into_iter().collect::<Vec<_>>(), [0, 1, 2, 3, 7, 10]);
        assert!(parse_ids("5-2").is_err());
        assert!(parse_ids("x").is_err());
        assert!(parse_ids("0-99999999").is_err());
    }
}
