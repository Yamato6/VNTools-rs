//! Favorite's FVP engine (星空のメモリア): `vntools fvp ...`.

use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};

use clap::Subcommand;
use favorite_fvp::{Entry, Kind, NewMember, Pack, PackWriter};
use serde_json::{Map, Value, json};

use crate::to_json;

/// Written next to extracted members: each file's member name, read back by
/// `pack`. Same file and layout as the Python VNTools, so folders extracted
/// by either tool repack with the other.
const INFO_FILE: &str = "_bininfo.json";

#[derive(Subcommand)]
pub enum Command {
    /// List the members of a .bin pack with what they hold.
    List {
        /// Path to a .bin pack.
        pack: PathBuf,
        /// Only list members whose name contains this text (case-insensitive).
        #[arg(short, long)]
        filter: Option<String>,
    },
    /// Extract members as NNNN_<name> (plus .ogg, .wav… when recognised),
    /// with _bininfo.json (the member names) for `pack`.
    Extract {
        /// Path to a .bin pack.
        pack: PathBuf,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
        /// Only extract members whose name contains this text (case-insensitive).
        #[arg(short, long)]
        filter: Option<String>,
        /// Do not add extensions to recognised members.
        #[arg(long)]
        no_ext: bool,
    },
    /// Pack the files of a folder into a .bin pack, in the order of their
    /// NNNN_ prefix. Names come from _bininfo.json, or are the file names
    /// without the prefix.
    Pack {
        /// Folder to pack.
        folder: PathBuf,
        /// The .bin pack to write (replaced only once it is complete).
        #[arg(short, long)]
        output: PathBuf,
    },
}

pub fn run(command: Command) -> Result<(), String> {
    match command {
        Command::List { pack, filter } => list(&pack, filter.as_deref()),
        Command::Extract {
            pack,
            output,
            filter,
            no_ext,
        } => extract(&pack, &output, filter.as_deref(), !no_ext),
        Command::Pack { folder, output } => pack(&folder, &output),
    }
}

fn open(path: &Path) -> Result<Pack<std::io::BufReader<File>>, String> {
    Pack::open(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn matches(entry: &Entry, filter: Option<&str>) -> bool {
    filter.is_none_or(|f| entry.name.to_lowercase().contains(&f.to_lowercase()))
}

fn list(path: &Path, filter: Option<&str>) -> Result<(), String> {
    let mut pack = open(path)?;
    let entries = pack.entries().to_vec();
    println!("{}: {} members", path.display(), entries.len());
    let mut total = 0;
    for (index, entry) in entries.iter().enumerate() {
        if !matches(entry, filter) {
            continue;
        }
        let head = pack.read_prefix(entry, 4).map_err(|e| e.to_string())?;
        let kind = Kind::detect(&head).map_or("", Kind::name);
        println!("{index:04} {:>10}  {kind:<5} {}", entry.size, entry.name);
        total += entry.size;
    }
    println!("total: {total} bytes");
    Ok(())
}

/// The file name a member is extracted to: its table index, its name with
/// the characters Windows forbids replaced, and an extension if asked.
fn output_name(index: usize, entry: &Entry, data: &[u8], extension: bool) -> String {
    let name: String = entry
        .name
        .chars()
        .map(|c| {
            if matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c < ' ' {
                '_'
            } else {
                c
            }
        })
        .collect();
    let ext = match Kind::detect(data) {
        Some(kind) if extension => kind.extension(),
        _ => "",
    };
    format!("{index:04}_{name}{ext}")
}

/// The `names` map of `_bininfo.json` (file name → member name), if any.
fn read_names(folder: &Path) -> Map<String, Value> {
    fs::read_to_string(folder.join(INFO_FILE))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|value| value.get("names")?.as_object().cloned())
        .unwrap_or_default()
}

fn extract(
    path: &Path,
    output: &Path,
    filter: Option<&str>,
    extension: bool,
) -> Result<(), String> {
    let mut pack = open(path)?;
    let entries = pack.entries().to_vec();
    fs::create_dir_all(output).map_err(|e| format!("{}: {e}", output.display()))?;
    // Members extracted before into the same folder keep their names.
    let mut names = read_names(output);
    let mut count = 0;
    for (index, entry) in entries.iter().enumerate() {
        if !matches(entry, filter) {
            continue;
        }
        let data = pack.read(entry).map_err(|e| e.to_string())?;
        let file = output_name(index, entry, &data, extension);
        let target = output.join(&file);
        fs::write(&target, data).map_err(|e| format!("{}: {e}", target.display()))?;
        names.insert(file, json!(entry.name));
        count += 1;
    }
    let info_path = output.join(INFO_FILE);
    fs::write(&info_path, to_json(&json!({ "names": names })))
        .map_err(|e| format!("{}: {e}", info_path.display()))?;
    println!(
        "extracted {count} of {} members to {}",
        entries.len(),
        output.display()
    );
    Ok(())
}

/// Splits `NNNN_rest` (four or more digits) into the number and the rest.
fn split_prefix(file: &str) -> Option<(u64, &str)> {
    let (digits, rest) = file.split_once('_')?;
    if digits.len() < 4 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((digits.parse().ok()?, rest))
}

fn pack(folder: &Path, output: &Path) -> Result<(), String> {
    let names = read_names(folder);
    let mut files = Vec::new();
    let read = fs::read_dir(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    for item in read {
        let item = item.map_err(|e| format!("{}: {e}", folder.display()))?;
        let path = item.path();
        if !item.file_type().map_err(|e| e.to_string())?.is_file() {
            continue;
        }
        let file = item
            .file_name()
            .into_string()
            .map_err(|_| format!("{}: name is not Unicode", path.display()))?;
        if file != INFO_FILE {
            files.push((file, path));
        }
    }
    if files.is_empty() {
        return Err(format!("{}: no files to pack", folder.display()));
    }
    // Prefixed files first, by number, then the others by name.
    files.sort_by(|(a, _), (b, _)| {
        let key = |f: &str| match split_prefix(f) {
            Some((n, _)) => (0, n),
            None => (1, 0),
        };
        key(a).cmp(&key(b)).then_with(|| a.cmp(b))
    });

    let mut members = Vec::new();
    for (file, path) in &files {
        let name = match names.get(file).and_then(Value::as_str) {
            Some(name) => name.to_owned(),
            None => split_prefix(file)
                .map_or(file.as_str(), |(_, rest)| rest)
                .to_owned(),
        };
        let size = fs::metadata(path)
            .map_err(|e| format!("{}: {e}", path.display()))?
            .len();
        members.push(NewMember { name, size });
    }

    let mut temporary = output.as_os_str().to_owned();
    temporary.push(".tmp");
    let temporary = PathBuf::from(temporary);
    let result = (|| {
        let out = File::create(&temporary).map_err(|e| format!("{}: {e}", temporary.display()))?;
        let mut writer =
            PackWriter::new(BufWriter::new(out), members).map_err(|e| e.to_string())?;
        for (file, path) in &files {
            let data = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
            writer
                .write_member(&data)
                .map_err(|e| format!("{file}: {e}"))?;
        }
        writer.finish().map_err(|e| e.to_string())?;
        fs::rename(&temporary, output).map_err(|e| format!("{}: {e}", output.display()))
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result?;
    println!("packed {} members into {}", files.len(), output.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefixes() {
        assert_eq!(split_prefix("0012_BG001_000"), Some((12, "BG001_000")));
        assert_eq!(split_prefix("12345_a.ogg"), Some((12345, "a.ogg")));
        assert_eq!(split_prefix("012_a"), None);
        assert_eq!(split_prefix("BG001_000"), None);
        let entry = Entry {
            name: "a/b:c".to_owned(),
            name_offset: 0,
            offset: 0,
            size: 0,
        };
        assert_eq!(output_name(3, &entry, b"OggS", true), "0003_a_b_c.ogg");
        assert_eq!(output_name(3, &entry, b"OggS", false), "0003_a_b_c");
        assert_eq!(output_name(3, &entry, b"hzc1", true), "0003_a_b_c");
    }
}
