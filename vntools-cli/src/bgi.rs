//! The BGI / Ethornell engine (大図書館の羊飼い): `vntools bgi ...`.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Path, PathBuf};

use buriko_bgi::{Arc, Entry, HEAD_SIZE, Kind, Version, is_packed, unpack_head};
use clap::{Args, Subcommand};

mod files;
mod scripts;

use files::ExtractOptions;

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
    /// <output>/<pack>/: pictures as PNG, sounds as .ogg and the rest
    /// decompressed. The loose files of the game folder (those of a patch,
    /// which the game takes before the packs) go to <output>/loose_files/.
    /// `_files.json` lets `repack` find the edited files.
    Extract {
        /// The game folder or one .arc pack.
        source: PathBuf,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
        /// Only members whose name contains this text (any case); they are
        /// added to an earlier extraction.
        #[arg(short, long)]
        filter: Option<String>,
        /// Continue an extraction that was interrupted.
        #[arg(long)]
        resume: bool,
        /// Only decompress: no PNG, .ogg or added extensions.
        #[arg(long)]
        raw: bool,
        /// Leave out the loose files of the game folder.
        #[arg(long)]
        no_loose: bool,
        /// Threads to use (half the cores by default).
        #[arg(long)]
        workers: Option<usize>,
    },
    /// Write a copy of a .arc with the files edited since `extract`.
    /// Pictures must keep their size. The other members are copied as they
    /// are.
    Repack {
        /// The pack the files came from.
        original: PathBuf,
        /// The folder `extract` wrote, or the one of the pack inside it.
        folder: PathBuf,
        /// The .arc pack to write. It may be the original.
        #[arg(short, long)]
        output: PathBuf,
        /// Add the files of the folder that are not in the pack: .png as
        /// pictures and .ogg as sounds, without the extension.
        #[arg(long)]
        add_new: bool,
    },
    /// Pack the files of a folder into a .arc: .png as pictures and .ogg as
    /// sounds, without the extension. Files starting with `_` are left out.
    Pack {
        /// Folder with the files.
        folder: PathBuf,
        /// The .arc pack to write.
        #[arg(short, long)]
        output: PathBuf,
        /// Follow this pack: same version, order and compressed members,
        /// with new files at the end. An unedited folder gives the same
        /// pack. It may be the output. Without it only pictures are
        /// compressed.
        #[arg(long)]
        like: Option<PathBuf>,
    },
    /// Join the two parts of each music track, NAME_head.ogg and
    /// NAME_loop.ogg (the part that repeats), into NAME.ogg for listening.
    JoinLoops {
        /// Folder with the extracted music.
        folder: PathBuf,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
    },
    /// List the instructions of the scripts, one .txt per script.
    Disasm {
        /// data01000.arc, or a single script.
        source: PathBuf,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
        /// Only scripts whose name contains this text (any case).
        #[arg(short, long)]
        filter: Option<String>,
    },
    /// The text of the scripts, for translation, as PO files.
    #[command(subcommand)]
    Text(TextCommand),
}

/// What every way of reading the text takes.
#[derive(Args)]
pub struct TextSource {
    /// data01000.arc, or a single script.
    source: PathBuf,
    /// Character map of a patched font (`á=ｱ` per line): what the
    /// translation writes, and what the game's files hold for it.
    #[arg(long)]
    charmap: Option<PathBuf>,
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
    /// The same scripts in another version, such as a translation: a pack,
    /// a script, or a folder of loose ones (such as the game folder with a
    /// patch). Their text is added to each message as a comment.
    #[arg(long)]
    reference: Option<PathBuf>,
    /// Overwrite PO files that already exist.
    #[arg(long)]
    force: bool,
}

#[derive(Subcommand)]
pub enum TextCommand {
    /// Write one PO file per script (<name>.po): messages, speakers' names
    /// (once per script) and choices.
    Export {
        #[command(flatten)]
        source: TextSource,
        #[command(flatten)]
        output: TextOutput,
    },
    /// Export as `export` does, with the texts of the Python VNTools' text
    /// files (<name>.txt, STRING|TEXT) filled in as translations.
    ImportTxt {
        #[command(flatten)]
        source: TextSource,
        /// Folder with the <name>.txt files.
        txt: PathBuf,
        #[command(flatten)]
        output: TextOutput,
    },
    /// Check a folder of translated PO files: stale or unknown entries,
    /// text Shift-JIS cannot hold, broken marks, and progress.
    Check {
        #[command(flatten)]
        source: TextSource,
        /// Folder with the translated PO files.
        translation: PathBuf,
    },
    /// Write a copy of the pack (or script) with the translations applied.
    /// Texts whose translation cannot be written keep the original (see
    /// `check`).
    Apply {
        #[command(flatten)]
        source: TextSource,
        /// Folder with the translated PO files.
        translation: PathBuf,
        /// The file to write. It may be the original, without --loose.
        #[arg(short, long)]
        output: PathBuf,
        /// Write only the scripts that changed, as loose files in the output
        /// folder (created if missing). In the game folder, the game takes
        /// them before those of the pack.
        #[arg(long)]
        loose: bool,
        /// Overwrite loose files that already exist, such as a patch's.
        #[arg(long, requires = "loose")]
        force: bool,
    },
}

pub fn run(command: Command) -> Result<(), String> {
    match command {
        Command::List { pack, filter } => list(&pack, filter.as_deref()),
        Command::Extract {
            source,
            output,
            filter,
            resume,
            raw,
            no_loose,
            workers,
        } => {
            let options = ExtractOptions {
                filter,
                resume,
                convert: !raw,
                loose: !no_loose,
                workers,
            };
            files::extract(&source, &output, &options)
        }
        Command::Repack {
            original,
            folder,
            output,
            add_new,
        } => files::repack(&original, &folder, &output, add_new),
        Command::Pack {
            folder,
            output,
            like,
        } => files::pack(&folder, &output, like.as_deref()),
        Command::JoinLoops { folder, output } => join_loops(&folder, &output),
        Command::Disasm {
            source,
            output,
            filter,
        } => scripts::disasm(&source, &output, filter.as_deref()),
        Command::Text(command) => match command {
            TextCommand::Export { source, output } => scripts::text_export(&source, None, &output),
            TextCommand::ImportTxt {
                source,
                txt,
                output,
            } => scripts::text_export(&source, Some(&txt), &output),
            TextCommand::Check {
                source,
                translation,
            } => scripts::text_check(&source, &translation),
            TextCommand::Apply {
                source,
                translation,
                output,
                loose: false,
                ..
            } => scripts::text_apply(&source, &translation, &output),
            TextCommand::Apply {
                source,
                translation,
                output,
                loose: true,
                force,
            } => scripts::text_apply_loose(&source, &translation, &output, force),
        },
    }
}

type Pack = Arc<BufReader<File>>;

fn open(path: &Path) -> Result<Pack, String> {
    Arc::open(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn matches(name: &str, filter: Option<&str>) -> bool {
    filter.is_none_or(|f| name.to_lowercase().contains(&f.to_lowercase()))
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
        if matches(&entry.name, filter) {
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

/// The name as a path with `/`.
fn path_name(entry: &Entry) -> String {
    entry.name.replace('\\', "/")
}

fn join_loops(folder: &Path, output: &Path) -> Result<(), String> {
    let mut joined = 0;
    for (name, head) in crate::files_in(folder)? {
        let Some(track) = name.strip_suffix("_head.ogg") else {
            continue;
        };
        let rest = folder.join(format!("{track}_loop.ogg"));
        if track.contains('/') || !rest.is_file() {
            continue;
        }
        let mut ogg = crate::read_file(&head)?;
        ogg.extend(crate::read_file(&rest)?);
        fs::create_dir_all(output).map_err(|e| format!("{}: {e}", output.display()))?;
        crate::write_atomic(&output.join(format!("{track}.ogg")), &ogg)?;
        joined += 1;
    }
    println!("{joined} tracks joined in {}", output.display());
    Ok(())
}
