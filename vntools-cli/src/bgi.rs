//! The BGI / Ethornell engine (大図書館の羊飼い): `vntools bgi ...`.

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Path, PathBuf};

use buriko_bgi::arc::encode_name;
use buriko_bgi::{
    Arc, ArcWriter, Entry, HEAD_SIZE, Kind, NewMember, Version, dsc, is_packed, unpack, unpack_head,
};
use clap::Subcommand;

use crate::{
    check_output, files_in, finish_temporary, is_packable, read_file, safe_member_path,
    write_atomic, write_temporary,
};

#[derive(Subcommand)]
pub enum Command {
    /// List the members of a .arc pack with their kinds and sizes.
    List {
        /// Path to a .arc pack.
        pack: PathBuf,
        /// Only members whose name contains this text (any case).
        #[arg(short, long)]
        filter: Option<String>,
    },
    /// Extract a .arc pack, or every pack of the game folder, to
    /// <output>/<pack>/. Members are decompressed.
    Extract {
        /// The game folder or one .arc pack.
        source: PathBuf,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
        /// Only members whose name contains this text (any case).
        #[arg(short, long)]
        filter: Option<String>,
    },
    /// Pack the files of a folder into a .arc. Files starting with `_` are
    /// left out.
    Pack {
        /// Folder with the files.
        folder: PathBuf,
        /// The .arc pack to write.
        #[arg(short, long)]
        output: PathBuf,
        /// Follow this pack: same version, order and compressed members,
        /// with new files at the end. An unedited folder gives the same
        /// pack. It may be the output. Without it nothing is compressed.
        #[arg(long)]
        like: Option<PathBuf>,
    },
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
            like,
        } => pack(&folder, &output, like.as_deref()),
    }
}

type Pack = Arc<BufReader<File>>;

fn open(path: &Path) -> Result<Pack, String> {
    Arc::open(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn matches(entry: &Entry, filter: Option<&str>) -> bool {
    filter.is_none_or(|f| entry.name.to_lowercase().contains(&f.to_lowercase()))
}

fn list(path: &Path, filter: Option<&str>) -> Result<(), String> {
    let mut pack = open(path)?;
    let entries = pack.entries().to_vec();
    let mut kinds: BTreeMap<Kind, usize> = BTreeMap::new();
    let mut lines = Vec::new();
    let mut total = 0;
    for entry in &entries {
        let error = |e: &dyn std::fmt::Display| format!("{}: {e}", entry.name);
        let stored = pack.read_head(entry, HEAD_SIZE).map_err(|e| error(&e))?;
        let head = unpack_head(&stored, 32).map_err(|e| error(&e))?;
        let kind = Kind::detect(&head);
        *kinds.entry(kind).or_default() += 1;
        if matches(entry, filter) {
            let packed = if is_packed(&stored) { "packed" } else { "" };
            let line = format!(
                "{:<20} {:<7} {:>12}  {packed}",
                entry.name,
                kind.name(),
                entry.size
            );
            lines.push(line.trim_end().to_owned());
            total += u64::from(entry.size);
        }
    }
    let kinds: Vec<String> = (kinds.iter())
        .map(|(kind, n)| format!("{n} {}", kind.name()))
        .collect();
    println!(
        "{}: {} members ({}), version {}",
        path.display(),
        entries.len(),
        kinds.join(", "),
        match pack.version() {
            Version::V1 => 1,
            Version::V2 => 2,
        }
    );
    for line in lines {
        println!("{line}");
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
        let is_arc = path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("arc"));
        if is_arc && path.is_file() {
            packs.push(path);
        }
    }
    if packs.is_empty() {
        return Err(format!("{}: no .arc packs", source.display()));
    }
    packs.sort();
    Ok(packs)
}

fn extract(source: &Path, output: &Path, filter: Option<&str>) -> Result<(), String> {
    let mut errors = 0;
    for path in find_packs(source)? {
        let mut pack = open(&path)?;
        let folder = output.join(path.file_stem().unwrap_or_default());
        let mut entries = pack.entries().to_vec();
        entries.retain(|entry| matches(entry, filter));
        let mut written = 0;
        for entry in &entries {
            match extract_member(&mut pack, entry, &folder) {
                Ok(()) => written += 1,
                Err(e) => {
                    eprintln!("  {}: {e}", entry.name);
                    errors += 1;
                }
            }
        }
        if !entries.is_empty() {
            println!("{written} members to {}", folder.display());
        }
    }
    match errors {
        0 => Ok(()),
        _ => Err(format!("{errors} members could not be extracted")),
    }
}

/// The name as a path with `/`.
fn path_name(entry: &Entry) -> String {
    entry.name.replace('\\', "/")
}

fn extract_member(pack: &mut Pack, entry: &Entry, folder: &Path) -> Result<(), String> {
    let name = path_name(entry);
    safe_member_path(&name).ok_or("not a safe file name")?;
    let path = folder.join(name);
    let parent = path.parent().unwrap_or(folder);
    fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    let stored = pack.read_stored(entry).map_err(|e| e.to_string())?;
    write_atomic(&path, &unpack(&stored).map_err(|e| e.to_string())?)
}

/// Where a new pack takes a member's bytes from.
enum Source {
    File(PathBuf),
    /// The pack to follow.
    Original(Entry),
    Data(Vec<u8>),
}

fn pack(folder: &Path, output: &Path, like: Option<&Path>) -> Result<(), String> {
    check_output(output, folder)?;
    let mut files = files_in(folder)?;
    files.retain(|(name, _)| is_packable(name));
    if files.is_empty() {
        return Err(format!("{}: no files to pack", folder.display()));
    }
    let mut original = like.map(open).transpose()?;
    let version = original.as_ref().map_or(Version::V1, Arc::version);
    let entries = original
        .as_ref()
        .map_or(Vec::new(), |p| p.entries().to_vec());
    let order: HashMap<String, usize> = (entries.iter().enumerate())
        .map(|(i, entry)| (path_name(entry).to_lowercase(), i))
        .collect();
    let place = |name: &str| order.get(&name.to_lowercase()).copied();
    // New files, already sorted by name, go last.
    files.sort_by_key(|(name, _)| place(name).unwrap_or(usize::MAX));

    let mut added = 0;
    let mut members = Vec::with_capacity(files.len());
    let mut sources = Vec::with_capacity(files.len());
    for (name, path) in files {
        let error = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
        let too_large = || error(&"too large for a pack");
        let entry = place(&name).map(|i| &entries[i]);
        let mut source = None;
        if let (Some(entry), Some(original)) = (entry, &mut original) {
            source = packed_like(original, entry, &path)?;
        } else if like.is_some() {
            println!("  added: {name}");
            added += 1;
        }
        let source = source.unwrap_or_else(|| Source::File(path.clone()));
        let size = match &source {
            Source::File(path) => {
                let size = fs::metadata(path).map_err(|e| error(&e))?.len();
                u32::try_from(size).map_err(|_| too_large())?
            }
            Source::Original(entry) => entry.size,
            Source::Data(data) => u32::try_from(data.len()).map_err(|_| too_large())?,
        };
        members.push(match entry {
            Some(entry) => NewMember {
                size,
                ..NewMember::from(entry)
            },
            None => NewMember {
                name_bytes: encode_name(&name, version).map_err(|e| error(&e))?,
                size,
                extra: Default::default(),
            },
        });
        sources.push(source);
    }

    let temporary = write_temporary(output, |out| {
        let mut writer = ArcWriter::new(out, version, &members).map_err(|e| e.to_string())?;
        for source in &sources {
            match (source, &mut original) {
                (Source::File(path), _) => {
                    let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
                    writer.write(file)
                }
                (Source::Data(data), _) => writer.write(&data[..]),
                (Source::Original(entry), Some(original)) => {
                    original.stored(entry).and_then(|data| writer.write(data))
                }
                (Source::Original(_), None) => unreachable!("only with a pack to follow"),
            }
            .map_err(|e| e.to_string())?;
        }
        writer.finish().map(drop).map_err(|e| e.to_string())
    })?;
    // It may be the output.
    drop(original);
    finish_temporary(&temporary, output)?;
    let followed = match like {
        Some(_) => format!(", {added} added"),
        None => String::new(),
    };
    println!(
        "packed {} members into {}{followed}",
        members.len(),
        output.display()
    );
    let missing = entries.len() - (members.len() - added).min(entries.len());
    if like.is_some() && missing > 0 {
        println!("{missing} members of the original have no file and were left out");
    }
    Ok(())
}

/// A file for a member that the original compresses: the original's bytes
/// if it was not edited, or compressed. `None` takes the file as it is.
fn packed_like(original: &mut Pack, entry: &Entry, path: &Path) -> Result<Option<Source>, String> {
    let error = |e: &dyn std::fmt::Display| format!("{}: {e}", entry.name);
    let head = original
        .read_head(entry, HEAD_SIZE)
        .map_err(|e| error(&e))?;
    if !is_packed(&head) {
        return Ok(None);
    }
    let data = read_file(path)?;
    if is_packed(&data) {
        return Ok(None);
    }
    let stored = original.read_stored(entry).map_err(|e| error(&e))?;
    if unpack(&stored).is_ok_and(|unpacked| *unpacked == data) {
        return Ok(Some(Source::Original(entry.clone())));
    }
    let packed = dsc::pack(&data).map_err(|e| error(&e))?;
    Ok(Some(Source::Data(packed)))
}
