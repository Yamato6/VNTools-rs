//! The KiriKiri 2 engine (ノーブル☆ワークス): `vntools krkr ...`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Path, PathBuf};

use clap::Subcommand;
use kirikiri::xp3::adler32;
use kirikiri::{Entry, Kind, LoadOrder, Xp3, Xp3Writer};

use crate::{
    check_output, files_in, finish_temporary, is_packable, read_file, safe_member_path,
    write_atomic, write_temporary,
};

#[derive(Subcommand)]
pub enum Command {
    /// List the members of a .xp3 pack with their kinds and sizes.
    List {
        /// Path to a .xp3 pack.
        pack: PathBuf,
        /// Only members whose name contains this text (any case).
        #[arg(short, long)]
        filter: Option<String>,
    },
    /// Extract a .xp3 pack, or every pack of the game folder, to
    /// <output>/<pack>/, checking every member's checksum.
    Extract {
        /// The game folder or one .xp3 pack.
        source: PathBuf,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
        /// Only members whose name contains this text (any case).
        #[arg(short, long)]
        filter: Option<String>,
    },
    /// Pack the files of a folder into a .xp3. Files and folders starting
    /// with `_` are left out, unless the pack to follow has them.
    Pack {
        /// Folder with the files.
        folder: PathBuf,
        /// The .xp3 pack to write.
        #[arg(short, long)]
        output: PathBuf,
        /// Follow this pack: same header and order, unedited members as they
        /// are, and new files at the end. An unedited folder gives the same
        /// pack. It may be the output.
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

type Pack = Xp3<BufReader<File>>;

fn open(path: &Path) -> Result<Pack, String> {
    Xp3::open(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn matches(name: &str, filter: Option<&str>) -> bool {
    filter.is_none_or(|f| name.to_lowercase().contains(&f.to_lowercase()))
}

/// The name as a path with `/`.
fn path_name(entry: &Entry) -> String {
    entry.name.replace('\\', "/")
}

/// Shown for the packs with [`Entry::is_notice`].
fn print_notice() {
    println!(
        "note: the authors ask in these packs not to extract them. Use the files only with your \
         own copy of the game, and do not share them."
    );
}

fn list(path: &Path, filter: Option<&str>) -> Result<(), String> {
    let mut pack = open(path)?;
    let entries = pack.entries().to_vec();
    let mut kinds: BTreeMap<Kind, usize> = BTreeMap::new();
    let mut lines = Vec::new();
    let mut total = 0;
    let members = || entries.iter().filter(|entry| !entry.is_notice());
    for entry in members() {
        let head =
            (pack.read_head(entry, Kind::HEAD_SIZE)).map_err(|e| format!("{}: {e}", entry.name))?;
        let kind = Kind::detect(&entry.name, &head);
        *kinds.entry(kind).or_default() += 1;
        if matches(&entry.name, filter) {
            let packed = if entry.is_compressed() { "packed" } else { "" };
            let line = format!(
                "{:<40} {:<6} {:>12}  {packed}",
                entry.name,
                kind.name(),
                entry.size
            );
            lines.push(line.trim_end().to_owned());
            total += entry.size;
        }
    }
    let count = members().count();
    let kinds: Vec<String> = (kinds.iter())
        .map(|(kind, n)| format!("{n} {}", kind.name()))
        .collect();
    println!("{}: {count} members ({})", path.display(), kinds.join(", "));
    for line in lines {
        println!("{line}");
    }
    println!("total: {total} bytes");
    if count < entries.len() {
        print_notice();
    }
    Ok(())
}

/// The pack itself, or the packs of the game folder: the game's own and then
/// the patches, in the order they load.
fn find_packs(source: &Path) -> Result<Vec<PathBuf>, String> {
    if source.is_file() {
        return Ok(vec![source.to_owned()]);
    }
    let error = |e: std::io::Error| format!("{}: {e}", source.display());
    let mut names = Vec::new();
    for item in fs::read_dir(source).map_err(error)? {
        let item = item.map_err(error)?;
        if let (Ok(name), true) = (item.file_name().into_string(), item.path().is_file()) {
            names.push(name);
        }
    }
    let order = LoadOrder::new(&names);
    for name in &order.ignored {
        eprintln!("warning: {name}: the game does not load it, as a patch before it is missing");
    }
    let packs: Vec<PathBuf> = [order.base, order.patches, order.ignored]
        .iter()
        .flatten()
        .map(|name| source.join(name))
        .collect();
    if packs.is_empty() {
        return Err(format!("{}: no .xp3 packs", source.display()));
    }
    Ok(packs)
}

fn extract(source: &Path, output: &Path, filter: Option<&str>) -> Result<(), String> {
    let (mut errors, mut has_notice) = (0, false);
    for path in find_packs(source)? {
        let mut pack = open(&path)?;
        let mut entries = pack.entries().to_vec();
        let all = entries.len();
        entries.retain(|entry| !entry.is_notice());
        has_notice |= entries.len() < all;
        let folder = output.join(path.file_stem().unwrap_or_default());
        let mut names = HashSet::new();
        let mut written = 0;
        for entry in &entries {
            if !matches(&entry.name, filter) {
                continue;
            }
            match extract_member(&mut pack, entry, &folder, &mut names) {
                Ok(()) => written += 1,
                Err(e) => {
                    eprintln!("error: {}: {e}", entry.name);
                    errors += 1;
                }
            }
        }
        if written > 0 {
            println!(
                "extracted {written} of {} to {}",
                entries.len(),
                folder.display()
            );
        }
    }
    if has_notice {
        print_notice();
    }
    match errors {
        0 => Ok(()),
        n => Err(format!("{n} members could not be extracted")),
    }
}

fn extract_member(
    pack: &mut Pack,
    entry: &Entry,
    folder: &Path,
    names: &mut HashSet<String>,
) -> Result<(), String> {
    let file = path_name(entry);
    if safe_member_path(&file).is_none() {
        return Err("not a safe file name".to_owned());
    }
    if !names.insert(file.to_lowercase()) {
        return Err("repeated name".to_owned());
    }
    let data = pack.read(entry).map_err(|e| e.to_string())?;
    let target = folder.join(&file);
    let parent = target.parent().unwrap_or(folder);
    fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    write_atomic(&target, &data)
}

/// Whether a file has the contents of a member.
fn is_unedited(pack: &mut Pack, entry: &Entry, data: &[u8]) -> bool {
    entry.size == data.len() as u64
        && entry.adler.is_none_or(|adler| adler == adler32(data))
        // One that cannot be read is replaced.
        && pack.read(entry).is_ok_and(|original| original == data)
}

fn pack(folder: &Path, output: &Path, like: Option<&Path>) -> Result<(), String> {
    check_output(output, folder)?;
    let mut original = like.map(open).transpose()?;
    let entries = (original.as_ref()).map_or(Vec::new(), |pack| pack.entries().to_vec());
    let places: HashSet<String> = (entries.iter())
        .map(|entry| path_name(entry).to_lowercase())
        .collect();
    let mut files = files_in(folder)?;
    files.retain(|(name, _)| is_packable(name) || places.contains(&name.to_lowercase()));
    if files.is_empty() {
        return Err(format!("{}: no files to pack", folder.display()));
    }
    let (replaced, new): (Vec<_>, Vec<_>) =
        (files.into_iter()).partition(|(name, _)| places.contains(&name.to_lowercase()));
    let replaced: HashMap<String, PathBuf> = (replaced.into_iter())
        .map(|(name, path)| (name.to_lowercase(), path))
        .collect();

    let (mut members, mut edited, mut missing) = (0, 0, 0);
    let temporary = write_temporary(output, |out| {
        let mut writer = match &mut original {
            Some(original) => Xp3Writer::like(out, original),
            None => Xp3Writer::new(out),
        }
        .map_err(|e| e.to_string())?;
        if let Some(original) = &mut original {
            for entry in &entries {
                let error = |e: kirikiri::Xp3Error| format!("{}: {e}", entry.name);
                if entry.is_notice() {
                    writer.copy(original, entry).map_err(error)?;
                    continue;
                }
                let Some(path) = replaced.get(&path_name(entry).to_lowercase()) else {
                    missing += 1;
                    continue;
                };
                let data = read_file(path)?;
                if is_unedited(original, entry, &data) {
                    writer.copy(original, entry).map_err(error)?;
                } else {
                    println!("  edited: {}", entry.name);
                    writer.add(&entry.name, entry.flags, &data).map_err(error)?;
                    edited += 1;
                }
                members += 1;
            }
        }
        for (name, path) in &new {
            if like.is_some() {
                println!("  added: {name}");
            }
            let data = read_file(path)?;
            writer
                .add(name, 0, &data)
                .map_err(|e| format!("{name}: {e}"))?;
            members += 1;
        }
        writer.finish().map(drop).map_err(|e| e.to_string())
    })?;
    // It may be the output.
    drop(original);
    finish_temporary(&temporary, output)?;

    let followed = match like {
        Some(_) => format!(" ({edited} edited, {} added)", new.len()),
        None => String::new(),
    };
    println!(
        "packed {members} members into {}{followed}",
        output.display()
    );
    if missing > 0 {
        println!("{missing} members of the original have no file and were left out");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, members: &[(&str, &[u8])]) {
        let mut writer = Xp3Writer::new(File::create(path).unwrap()).unwrap();
        for (name, data) in members {
            writer.add(name, 0x8000_0000, data).unwrap();
        }
        writer.finish().unwrap();
    }

    fn read(path: &Path) -> Vec<(String, Vec<u8>)> {
        let mut pack = open(path).unwrap();
        let entries = pack.entries().to_vec();
        (entries.iter())
            .map(|e| (e.name.clone(), pack.read(e).unwrap()))
            .collect()
    }

    #[test]
    fn files_go_back_into_the_pack() {
        let folder = std::env::temp_dir().join(format!("vntools-krkr-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let game = folder.join("game");
        fs::create_dir_all(&game).unwrap();
        let (original, output) = (game.join("data.xp3"), folder.join("new.xp3"));
        let notice = "$$$ This is a protected archive. $$$.txt";
        let mut members: Vec<(&str, &[u8])> = vec![
            ("sys/B.tjs", &[b'x'; 100]),
            (notice, b"notice"),
            ("_loop/a.ogg", b"OggS"),
            ("a.txt", b"text"),
        ];
        write(&original, &members);
        write(&game.join("patch.xp3"), &[("a.txt", b"patched")]);
        fs::write(game.join("other.txt"), "").unwrap();

        let files = folder.join("out");
        extract(&game, &files, None).unwrap();
        let names: Vec<_> = (files_in(&files).unwrap().into_iter())
            .map(|(name, _)| name)
            .collect();
        assert_eq!(
            names,
            [
                "data/_loop/a.ogg",
                "data/a.txt",
                "data/sys/B.tjs",
                "patch/a.txt"
            ]
        );
        let files = files.join("data");
        pack(&files, &output, Some(&original)).unwrap();
        assert!(fs::read(&output).unwrap() == fs::read(&original).unwrap());

        fs::write(files.join("sys/B.tjs"), "edited").unwrap();
        fs::write(files.join("new.txt"), "new").unwrap();
        fs::write(files.join("_mine.txt"), "left out").unwrap();
        fs::remove_file(files.join("a.txt")).unwrap();
        members[0].1 = b"edited";
        members[3] = ("new.txt", b"new");
        let expected: Vec<_> = (members.iter())
            .map(|(name, data)| ((*name).to_owned(), data.to_vec()))
            .collect();
        // The output may be the pack to follow.
        pack(&files, &original, Some(&original)).unwrap();
        assert_eq!(read(&original), expected);
        assert_eq!(open(&original).unwrap().entries()[0].flags, 0x8000_0000);

        pack(&files, &output, None).unwrap();
        let names: Vec<_> = read(&output).into_iter().map(|(name, _)| name).collect();
        assert_eq!(names, ["new.txt", "sys/B.tjs"]);
        fs::remove_dir_all(&folder).unwrap();
    }
}
