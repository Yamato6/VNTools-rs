//! GIGA's NeXAS engine (マジこい！): `vntools nexas ...`.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Path, PathBuf};

use clap::{Subcommand, ValueEnum};
use giga_nexas::pac::{encode_name, unique_paths};
use giga_nexas::{Compression, Entry, Member, Pac, PacWriter};

use crate::{finish_temporary, is_inside, safe_member_path, write_temporary};

#[derive(Subcommand)]
pub enum Command {
    /// List the members of a .pac pack with their sizes.
    List {
        /// Path to a .pac pack.
        pack: PathBuf,
        /// Only members whose name contains this text (any case).
        #[arg(short, long)]
        filter: Option<String>,
    },
    /// Extract a .pac pack, or every pack of the game folder, to
    /// <output>/<pack>/. Where a pack repeats a name, the first member
    /// keeps it and the rest get a number (day10~2.png).
    Extract {
        /// The game folder or one .pac pack.
        source: PathBuf,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
        /// Only members whose name contains this text (any case).
        #[arg(short, long)]
        filter: Option<String>,
    },
    /// Pack a folder and its subfolders into a .pac. Files starting with
    /// `_` are left out.
    Pack {
        /// Folder with the files.
        folder: PathBuf,
        /// The .pac pack to write.
        #[arg(short, long)]
        output: PathBuf,
        /// Follow this pack, which `folder` was extracted from: same order,
        /// names and compression, with new files at the end. Unchanged
        /// members are copied as they are, so an unedited folder gives the
        /// same pack. It may be the output.
        #[arg(long, conflicts_with = "compression")]
        like: Option<PathBuf>,
        /// How to compress the members without --like.
        #[arg(long, value_enum, default_value_t = Method::None)]
        compression: Method,
    },
}

#[derive(Clone, Copy, ValueEnum)]
pub enum Method {
    None,
    Lzss,
    Huffman,
    Zlib,
    ZlibIfSmaller,
}

impl From<Method> for Compression {
    fn from(method: Method) -> Self {
        match method {
            Method::None => Compression::None,
            Method::Lzss => Compression::Lzss,
            Method::Huffman => Compression::Huffman,
            Method::Zlib => Compression::Zlib,
            Method::ZlibIfSmaller => Compression::ZlibIfSmaller,
        }
    }
}

pub fn run(command: Command) -> Result<(), String> {
    match command {
        Command::List { pack, filter } => list(&pack, filter.as_deref()),
        Command::Extract {
            source,
            output,
            filter,
        } => extract(&source, &output, filter.as_deref()),
        Command::Pack {
            folder,
            output,
            like: Some(original),
            ..
        } => pack_like(&folder, &original, &output),
        Command::Pack {
            folder,
            output,
            like: None,
            compression,
        } => pack(&folder, &output, compression.into()),
    }
}

fn open(path: &Path) -> Result<Pac<BufReader<File>>, String> {
    Pac::open(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn matches(entry: &Entry, filter: Option<&str>) -> bool {
    filter.is_none_or(|f| entry.name.to_lowercase().contains(&f.to_lowercase()))
}

fn list(path: &Path, filter: Option<&str>) -> Result<(), String> {
    let pac = open(path)?;
    let entries = pac.entries();
    let mut types: BTreeMap<String, usize> = BTreeMap::new();
    for entry in entries {
        *types.entry(entry.extension()).or_default() += 1;
    }
    let types: Vec<String> = types.iter().map(|(ext, n)| format!("{n} {ext}")).collect();
    println!(
        "{}: {} members ({}), compression: {}{}",
        path.display(),
        entries.len(),
        types.join(", "),
        pac.compression(),
        if pac.has_plain_index() {
            ", older format"
        } else {
            ""
        }
    );
    let mut total = 0;
    for entry in entries.iter().filter(|e| matches(e, filter)) {
        println!("{:<44} {:>12} {:>12}", entry.name, entry.size, entry.stored);
        total += u64::from(entry.size);
    }
    println!("total: {total} bytes");
    Ok(())
}

/// The pack itself, or the packs of the game folder by name.
fn find_packs(source: &Path) -> Result<Vec<PathBuf>, String> {
    if source.is_file() {
        return Ok(vec![source.to_owned()]);
    }
    let read = fs::read_dir(source).map_err(|e| format!("{}: {e}", source.display()))?;
    let mut packs = Vec::new();
    for item in read {
        let path = item
            .map_err(|e| format!("{}: {e}", source.display()))?
            .path();
        if path.is_file()
            && path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("pac"))
        {
            packs.push(path);
        }
    }
    if packs.is_empty() {
        return Err(format!("{}: no .pac packs", source.display()));
    }
    packs.sort();
    Ok(packs)
}

fn extract(source: &Path, output: &Path, filter: Option<&str>) -> Result<(), String> {
    for path in find_packs(source)? {
        let mut pac = open(&path)?;
        let entries = pac.entries().to_vec();
        let folder = output.join(path.file_stem().unwrap_or_default());
        let mut count = 0;
        for (entry, file) in entries.iter().zip(unique_paths(&entries)) {
            if !matches(entry, filter) {
                continue;
            }
            let Some((dirs, file)) = safe_member_path(&file) else {
                eprintln!("warning: skipped {file:?}: not a safe file name");
                continue;
            };
            let data = pac
                .read(entry)
                .map_err(|e| format!("{}: {e}", path.display()))?;
            let folder = dirs.iter().fold(folder.clone(), |p, d| p.join(d));
            fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
            let target = folder.join(file);
            fs::write(&target, data).map_err(|e| format!("{}: {e}", target.display()))?;
            count += 1;
        }
        println!(
            "extracted {count} of {} members to {}",
            entries.len(),
            folder.display()
        );
    }
    Ok(())
}

/// The files of a folder and its subfolders, by their path in it (with `/`).
fn files_in(folder: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let mut files = Vec::new();
    let mut pending = vec![(String::new(), folder.to_owned())];
    while let Some((prefix, folder)) = pending.pop() {
        let read = fs::read_dir(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        for item in read {
            let item = item.map_err(|e| format!("{}: {e}", folder.display()))?;
            let path = item.path();
            let name = item
                .file_name()
                .into_string()
                .map_err(|_| format!("{}: the name is not valid Unicode", path.display()))?;
            let name = format!("{prefix}{name}");
            if path.is_dir() {
                pending.push((name + "/", path));
            } else {
                files.push((name, path));
            }
        }
    }
    files.sort_by_cached_key(|(name, _)| name.to_lowercase());
    Ok(files)
}

/// Whether a file that no original member claims should be packed.
fn is_packable(name: &str) -> bool {
    !name.split('/').any(|part| part.starts_with('_')) && !name.ends_with(".tmp")
}

fn read_file(path: &Path) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn member_count(count: usize) -> Result<u32, String> {
    u32::try_from(count).map_err(|_| "too many files for a pack".to_owned())
}

fn check_output(output: &Path, folder: &Path) -> Result<(), String> {
    if is_inside(output, folder) {
        return Err("the output pack cannot be inside the folder being packed".to_owned());
    }
    Ok(())
}

fn pack(folder: &Path, output: &Path, compression: Compression) -> Result<(), String> {
    check_output(output, folder)?;
    let mut files = files_in(folder)?;
    files.retain(|(name, _)| is_packable(name));
    if files.is_empty() {
        return Err(format!("{}: no files to pack", folder.display()));
    }
    let temporary = write_temporary(output, |out| {
        let mut writer = PacWriter::new(out, member_count(files.len())?, compression)
            .map_err(|e| e.to_string())?;
        for (name, path) in &files {
            write_file(&mut writer, name, path)?;
        }
        writer.finish().map(drop).map_err(|e| e.to_string())
    })?;
    finish_temporary(&temporary, output)?;
    println!("packed {} members into {}", files.len(), output.display());
    Ok(())
}

fn write_file<W: std::io::Write>(
    writer: &mut PacWriter<W>,
    name: &str,
    path: &Path,
) -> Result<(), String> {
    let name = encode_name(&name.replace('/', "\\")).map_err(|e| e.to_string())?;
    writer
        .write_member(&name, Member::Data(&read_file(path)?))
        .map_err(|e| format!("{}: {e}", path.display()))
}

fn pack_like(folder: &Path, original: &Path, output: &Path) -> Result<(), String> {
    check_output(output, folder)?;
    let mut pac = open(original)?;
    let mut files: BTreeMap<String, (String, PathBuf)> = files_in(folder)?
        .into_iter()
        .map(|(name, path)| (name.to_lowercase(), (name, path)))
        .collect();
    let entries = pac.entries().to_vec();
    let members: Vec<(&Entry, PathBuf)> = entries
        .iter()
        .zip(unique_paths(&entries))
        .filter_map(|(entry, name)| Some((entry, files.remove(&name.to_lowercase())?.1)))
        .collect();
    let missing = entries.len() - members.len();
    let added: Vec<(String, PathBuf)> = files
        .into_values()
        .filter(|(name, _)| is_packable(name))
        .collect();
    if members.is_empty() {
        return Err(format!(
            "{}: none of the members of {} are here",
            folder.display(),
            original.display()
        ));
    }
    let mut changed = 0;
    let temporary = write_temporary(output, |out| {
        let count = member_count(members.len() + added.len())?;
        let mut writer =
            PacWriter::new(out, count, pac.compression()).map_err(|e| e.to_string())?;
        for (entry, path) in &members {
            let new = read_file(path)?;
            let stored = pac.read_stored(entry).map_err(|e| e.to_string())?;
            let same = pac
                .unpack(entry, stored.clone())
                .is_ok_and(|old| old == new);
            let member = if same {
                Member::Stored {
                    bytes: &stored,
                    size: entry.size,
                }
            } else {
                println!("  replaced: {}", entry.name);
                changed += 1;
                Member::Data(&new)
            };
            writer
                .write_member(&entry.name_bytes, member)
                .map_err(|e| format!("{}: {e}", path.display()))?;
        }
        for (name, path) in &added {
            println!("  added: {name}");
            write_file(&mut writer, name, path)?;
        }
        writer.finish().map(drop).map_err(|e| e.to_string())
    })?;
    // The original is closed first, so it may be the output.
    drop(pac);
    finish_temporary(&temporary, output)?;
    println!(
        "packed {} members into {} ({changed} replaced, {} added)",
        members.len() + added.len(),
        output.display(),
        added.len()
    );
    if missing > 0 {
        println!("{missing} members of the original have no file and were left out");
    }
    Ok(())
}
