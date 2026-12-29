//! The KiriKiri 2 engine (ノーブル☆ワークス): `vntools krkr ...`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Path, PathBuf};

use clap::{Args, Subcommand};
use kirikiri::patch::patch_number;
use kirikiri::xp3::adler32;
use kirikiri::{Entry, Kind, LoadOrder, Xp3, Xp3Writer};

use crate::members::MemberOptions;
use crate::{
    check_output, files_in, finish_temporary, is_packable, read_file, write_atomic, write_temporary,
};

pub(crate) mod files;
mod text;

use files::ExtractOptions;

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
    /// <output>/<pack>/: TLG pictures as PNG, PSB data also as .json (only to
    /// read), and the rest as it is. The layered sprites are also composed in
    /// `_composed`: every dress with the first face, in the smallest size.
    /// `_files.json` lets `patch` find the edited files.
    Extract {
        /// The game folder or one .xp3 pack.
        source: PathBuf,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
        #[command(flatten)]
        members: MemberOptions,
        /// Continue an extraction that was interrupted.
        #[arg(long)]
        resume: bool,
        /// Only the files as the pack has them: no PNG, .json or composed
        /// sprites.
        #[arg(long)]
        raw: bool,
        /// Do not compose the layered sprites. Of some members, they are only
        /// composed for the tables of layers that are in the list of
        /// `--members`.
        #[arg(long)]
        no_composed: bool,
        /// Threads to use (half the cores by default).
        #[arg(long)]
        workers: Option<usize>,
    },
    /// Write the files edited since `extract` as a patch pack, which the game
    /// loads over the others if it has the next free number (patch4.xp3 after
    /// patch3.xp3). Edited PNG files go back to TLG. If the patch exists, its
    /// other files are kept.
    Patch {
        /// Folder of a pack or of the whole extraction. Of a folder that is
        /// not from `extract`, every file is taken.
        folder: PathBuf,
        /// The .xp3 patch to write.
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Write a PSB file as JSON.
    Psb {
        /// Path to a .psb file.
        file: PathBuf,
        /// The .json file to write.
        #[arg(short, long)]
        output: PathBuf,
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
    /// The text of the game as PO files, for the games that keep it in scene
    /// databases (scene.sdb).
    #[command(subcommand)]
    Text(TextCommand),
}

/// What every way of reading the text takes.
#[derive(Args)]
pub struct TextSource {
    /// The game folder, whose patches count.
    source: PathBuf,
    /// Do not read the text of this pack, such as your own patch when the
    /// game has it (patch4.xp3). It can be given several times.
    #[arg(long, value_name = "PACK")]
    without: Vec<String>,
}

/// What writing PO files takes.
#[derive(Args)]
pub struct TextOutput {
    /// Output folder (created if missing).
    #[arg(short, long)]
    output: PathBuf,
    /// Language code for the PO header (e.g. es, en, pt_BR).
    #[arg(short, long, default_value = "")]
    lang: String,
    /// Add to each message, as a comment, the text without the last patch
    /// that changes it, such as the Japanese under a translation.
    #[arg(long)]
    reference: bool,
    /// Overwrite PO files that already exist.
    #[arg(long)]
    force: bool,
}

#[derive(Subcommand)]
pub enum TextCommand {
    /// Write one PO file per script (<name>.po): titles, lines, shown names
    /// (once per script) and choices; and the characters' names (_names.po).
    Export {
        #[command(flatten)]
        source: TextSource,
        #[command(flatten)]
        output: TextOutput,
    },
    /// Export as `export` does, with the texts of the Python VNTools' text
    /// files (<name>.txt, KEY|TEXT) filled in as translations.
    ImportTxt {
        #[command(flatten)]
        source: TextSource,
        /// Folder with the <name>.txt files.
        txt: PathBuf,
        #[command(flatten)]
        output: TextOutput,
    },
    /// Check a folder of translated PO files: stale or unknown entries,
    /// broken codes, characters' names the game would not find, and progress.
    Check {
        #[command(flatten)]
        source: TextSource,
        /// Folder with the translated PO files.
        translation: PathBuf,
    },
    /// Write the translations into a patch pack, which the game loads over
    /// the others if it has the next free number. If the patch exists, its
    /// text is replaced and its other files are kept.
    Apply {
        #[command(flatten)]
        source: TextSource,
        /// Folder with the translated PO files.
        translation: PathBuf,
        /// The .xp3 patch to write.
        #[arg(short, long)]
        output: PathBuf,
    },
}

pub fn run(command: Command) -> Result<(), String> {
    match command {
        Command::List { pack, filter } => list(&pack, filter.as_deref()),
        Command::Extract {
            source,
            output,
            members,
            resume,
            raw,
            no_composed,
            workers,
        } => {
            let members = members.read()?;
            let options = ExtractOptions {
                resume,
                convert: !raw,
                compose: !raw && !no_composed,
                members,
                workers,
            };
            files::extract(&source, &output, &options)
        }
        Command::Patch { folder, output } => files::patch(&folder, &output),
        Command::Psb { file, output } => {
            let json = files::psb_to_json(&read_file(&file)?);
            let json = json.map_err(|e| format!("{}: {e}", file.display()))?;
            write_atomic(&output, json.as_bytes())
        }
        Command::Pack {
            folder,
            output,
            like,
        } => pack(&folder, &output, like.as_deref()),
        Command::Text(command) => match command {
            TextCommand::Export { source, output } => text::export(&source, None, &output),
            TextCommand::ImportTxt {
                source,
                txt,
                output,
            } => text::export(&source, Some(&txt), &output),
            TextCommand::Check {
                source,
                translation,
            } => text::check(&source, &translation),
            TextCommand::Apply {
                source,
                translation,
                output,
            } => text::apply(&source, &translation, &output),
        },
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
/// the patches, in the order they load; and the patches that do not load.
fn load_order(source: &Path) -> Result<(Vec<PathBuf>, Vec<PathBuf>), String> {
    if source.is_file() {
        return Ok((vec![source.to_owned()], Vec::new()));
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
    let paths = |names: Vec<String>| names.into_iter().map(|name| source.join(name));
    let packs: Vec<PathBuf> = paths(order.base).chain(paths(order.patches)).collect();
    let ignored: Vec<PathBuf> = paths(order.ignored).collect();
    if packs.is_empty() && ignored.is_empty() {
        return Err(format!("{}: no .xp3 packs", source.display()));
    }
    Ok((packs, ignored))
}

/// Every pack of [`load_order`].
fn find_packs(source: &Path) -> Result<Vec<PathBuf>, String> {
    let (mut packs, ignored) = load_order(source)?;
    packs.extend(ignored);
    Ok(packs)
}

/// Warns of a patch with a name the game does not look for.
fn warn_patch_name(output: &Path) {
    let name = output.file_name().unwrap_or_default().to_string_lossy();
    if patch_number(&name).is_none() {
        eprintln!("warning: {name}: the game only loads patches named patch.xp3, patch2.xp3…");
    }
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
    let made = files::made_by_extract(folder)?;
    let original = like.map(open).transpose()?;
    let places: HashSet<String> = (original.iter().flat_map(Pack::entries))
        .map(|entry| path_name(entry).to_lowercase())
        .collect();
    let mut files = files_in(folder)?;
    files.retain(|(name, _)| {
        !made.contains(name) && (is_packable(name) || places.contains(&name.to_lowercase()))
    });
    if files.is_empty() {
        return Err(format!("{}: no files to pack", folder.display()));
    }
    let files = (files.into_iter())
        .map(|(name, path)| (name, Contents::File(path)))
        .collect();
    write_pack(original, files, false, output)
}

/// What goes into a pack.
enum Contents {
    File(PathBuf),
    Data(Vec<u8>),
}

impl Contents {
    fn read(self) -> Result<Vec<u8>, String> {
        match self {
            Contents::File(path) => read_file(&path),
            Contents::Data(data) => Ok(data),
        }
    }
}

/// Writes a pack with these files. With an original it follows it, with new
/// files at the end; its members without a file are left out unless
/// `keep_missing`. The output may be the original.
fn write_pack(
    mut original: Option<Pack>,
    files: Vec<(String, Contents)>,
    keep_missing: bool,
    output: &Path,
) -> Result<(), String> {
    let follows = original.is_some();
    let entries = (original.as_ref()).map_or(Vec::new(), |pack| pack.entries().to_vec());
    let places: HashSet<String> = (entries.iter())
        .map(|entry| path_name(entry).to_lowercase())
        .collect();
    let (replaced, new): (Vec<_>, Vec<_>) =
        (files.into_iter()).partition(|(name, _)| places.contains(&name.to_lowercase()));
    let mut replaced: HashMap<String, Contents> = (replaced.into_iter())
        .map(|(name, contents)| (name.to_lowercase(), contents))
        .collect();

    let (mut members, mut edited, mut missing, added) = (0, 0, 0, new.len());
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
                let data = match replaced.remove(&path_name(entry).to_lowercase()) {
                    Some(contents) => Some(contents.read()?),
                    None if keep_missing => None,
                    None => {
                        missing += 1;
                        continue;
                    }
                };
                match data {
                    Some(data) if !is_unedited(original, entry, &data) => {
                        println!("  edited: {}", entry.name);
                        writer.add(&entry.name, entry.flags, &data).map_err(error)?;
                        edited += 1;
                    }
                    _ => writer.copy(original, entry).map_err(error)?,
                }
                members += 1;
            }
        }
        for (name, contents) in new {
            if follows {
                println!("  added: {name}");
            }
            writer
                .add(&name, 0, &contents.read()?)
                .map_err(|e| format!("{name}: {e}"))?;
            members += 1;
        }
        writer.finish().map(drop).map_err(|e| e.to_string())
    })?;
    // It may be the output.
    drop(original);
    finish_temporary(&temporary, output)?;

    let followed = if follows {
        format!(" ({edited} edited, {added} added)")
    } else {
        String::new()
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
        let options = ExtractOptions {
            members: crate::members::Members::ALL,
            resume: false,
            convert: false,
            compose: false,
            workers: Some(2),
        };
        files::extract(&game, &files, &options).unwrap();
        let names: Vec<_> = (files_in(&files).unwrap().into_iter())
            .map(|(name, _)| name)
            .collect();
        assert_eq!(
            names,
            [
                "data/_files.json",
                "data/_loop/a.ogg",
                "data/a.txt",
                "data/sys/B.tjs",
                "patch/_files.json",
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
