//! Ares' CatSystem2 engine (グリザイアの果実): `vntools cs2 ...`.

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Path, PathBuf};

use ares_cs2::int::encode_name;
use ares_cs2::{
    Encryption, Entry, Int, IntError, IntWriter, Passphrase, find_passphrase, key,
    key_from_passphrase,
};
use clap::{Args, Subcommand};

use crate::{check_output, files_in, finish_temporary, is_packable, read_file, write_temporary};

mod files;
mod scripts;

use files::{Category, ExtractOptions};

#[derive(Subcommand)]
pub enum Command {
    /// Show the game's passphrase and the key it gives.
    Key {
        /// The game folder or its .exe.
        source: PathBuf,
    },
    /// List the members of a .int pack with their sizes.
    List {
        /// Path to a .int pack.
        pack: PathBuf,
        /// Only members whose name contains this text (any case).
        #[arg(short, long)]
        filter: Option<String>,
        #[command(flatten)]
        key: KeyOption,
    },
    /// Extract a .int pack, or every pack of the game folder, to
    /// <output>/<pack>/, with the pictures (.hg3) as PNG: NAME.png, or
    /// NAME_00.png, NAME_01.png... if it has several frames. `_files.json`
    /// lets `repack` find the edited files.
    Extract {
        /// The game folder or one .int pack.
        source: PathBuf,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
        /// Only members whose name contains this text (any case); they are
        /// added to an earlier extraction.
        #[arg(short, long)]
        filter: Option<String>,
        /// Only these kinds of file, separated by commas.
        #[arg(long, value_enum, value_delimiter = ',')]
        only: Vec<Category>,
        /// Continue an extraction that was interrupted.
        #[arg(long)]
        resume: bool,
        /// Keep the pictures as .hg3.
        #[arg(long)]
        raw: bool,
        /// Threads to use (half the cores by default).
        #[arg(long)]
        workers: Option<usize>,
        #[command(flatten)]
        key: KeyOption,
    },
    /// Write a copy of a .int with the files edited since `extract`,
    /// encrypted like it. Pictures must keep their size. The other members
    /// are copied as they are.
    Repack {
        /// The pack the files came from.
        original: PathBuf,
        /// The folder `extract` wrote, or the one of the pack inside it.
        folder: PathBuf,
        /// The .int pack to write. It may be the original, without --patch.
        #[arg(short, long)]
        output: PathBuf,
        /// Write only the changed and added members, not encrypted, for a patch
        /// pack. The game loads every update??.int (update00 to update99)
        /// beside it before its own packs; the highest number wins.
        #[arg(long)]
        patch: bool,
        /// Add the files of the folder that are not in the pack.
        #[arg(long)]
        add_new: bool,
        #[command(flatten)]
        key: KeyOption,
    },
    /// Pack a folder and its subfolders into a .int. Files starting with
    /// `_` are left out.
    Pack {
        /// Folder with the files.
        folder: PathBuf,
        /// The .int pack to write.
        #[arg(short, long)]
        output: PathBuf,
        /// Follow this pack: same order and encryption, with new files at
        /// the end. An unedited folder gives the same pack. It may be the
        /// output. Without it the pack is not encrypted.
        #[arg(long)]
        like: Option<PathBuf>,
        #[command(flatten)]
        key: KeyOption,
    },
    /// List the lines of the scripts, one .txt per script.
    Disasm {
        /// scene.int, or an extracted .cst script.
        source: PathBuf,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
        /// Only scripts whose name contains this text (any case).
        #[arg(short, long)]
        filter: Option<String>,
        #[command(flatten)]
        key: KeyOption,
    },
    /// The text of the scripts, for translation, as PO files.
    #[command(subcommand)]
    Text(TextCommand),
}

/// What every way of reading the text takes.
#[derive(Args)]
pub struct TextSource {
    /// scene.int, or an extracted .cst script.
    source: PathBuf,
    /// Character map of a patched font (`á=ｱ` per line): what the
    /// translation writes, and what the game's files hold for it.
    #[arg(long)]
    charmap: Option<PathBuf>,
    #[command(flatten)]
    key: KeyOption,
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
    /// Overwrite PO files that already exist.
    #[arg(long)]
    force: bool,
}

#[derive(Subcommand)]
pub enum TextCommand {
    /// Write one PO file per script (<name>.po): messages, speakers' names
    /// (once per script), scene titles and choices.
    Export {
        #[command(flatten)]
        source: TextSource,
        #[command(flatten)]
        output: TextOutput,
    },
    /// Export as `export` does, with the texts of the Python VNTools' text
    /// files (<name>.txt, LINE|TEXT) filled in as translations.
    ImportTxt {
        #[command(flatten)]
        source: TextSource,
        /// Folder with the <name>.txt files.
        txt: PathBuf,
        #[command(flatten)]
        output: TextOutput,
    },
    /// Check a folder of translated PO files: stale or unknown entries,
    /// text Shift-JIS cannot hold, changed codes, spaces in titles and
    /// choices, and progress.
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
        /// The file to write. It may be the original, without --patch.
        #[arg(short, long)]
        output: PathBuf,
        /// Write only the changed members, not encrypted, for a patch
        /// pack. The game loads every update??.int (update00 to update99)
        /// beside it before its own packs; the highest number wins.
        #[arg(long)]
        patch: bool,
    },
}

#[derive(Args)]
pub struct KeyOption {
    /// The game's passphrase. By default it is read from the .exe or
    /// config\startup.xml beside the pack.
    #[arg(long = "key", value_name = "PASSPHRASE")]
    passphrase: Option<String>,
}

pub fn run(command: Command) -> Result<(), String> {
    match command {
        Command::Key { source } => show_key(&source),
        Command::List { pack, filter, key } => list(&pack, filter.as_deref(), &key),
        Command::Extract {
            source,
            output,
            filter,
            only,
            resume,
            raw,
            workers,
            key,
        } => {
            let options = ExtractOptions {
                filter,
                only,
                resume,
                convert: !raw,
                workers,
            };
            files::extract(&source, &output, &options, &key)
        }
        Command::Repack {
            original,
            folder,
            output,
            patch,
            add_new,
            key,
        } => files::repack(&original, &folder, &output, patch, add_new, &key),
        Command::Pack {
            folder,
            output,
            like,
            key,
        } => pack(&folder, &output, like.as_deref(), &key),
        Command::Disasm {
            source,
            output,
            filter,
            key,
        } => scripts::disasm(&source, &output, filter.as_deref(), &key),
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
                patch,
            } => scripts::text_apply(&source, &translation, &output, patch),
        },
    }
}

fn find_in(folder: &Path) -> Result<Passphrase, String> {
    find_passphrase(folder)
        .map_err(|e| format!("{}: {e}", folder.display()))?
        .ok_or_else(|| {
            format!(
                "no passphrase in the .exe files or config\\startup.xml of {}",
                folder.display()
            )
        })
}

fn key_of(passphrase: &str) -> Result<u32, String> {
    key_from_passphrase(passphrase)
        .ok_or_else(|| format!("the passphrase {passphrase:?} is not Shift-JIS text"))
}

fn show_key(source: &Path) -> Result<(), String> {
    let found = if source.is_file() {
        let text = key::passphrase_from_program(&read_file(source)?)
            .ok_or_else(|| format!("{}: no passphrase in its resources", source.display()))?;
        Passphrase {
            text,
            source: source.to_owned(),
        }
    } else {
        find_in(source)?
    };
    let key = key_of(&found.text)?;
    println!(
        "passphrase: {} (from {})",
        found.text,
        found.source.display()
    );
    println!("key: {key:#010x}");
    Ok(())
}

type Pack = Int<BufReader<File>>;

/// Opens a pack, looking for the passphrase beside it only if it is needed.
fn open(path: &Path, key: &KeyOption) -> Result<Pack, String> {
    open_with_key(path, key).map(|(pack, _)| pack)
}

/// Also gives the key, to open the pack again.
fn open_with_key(path: &Path, key: &KeyOption) -> Result<(Pack, Option<u32>), String> {
    let error = |e: IntError| format!("{}: {e}", path.display());
    let given = key.passphrase.as_deref().map(key_of).transpose()?;
    match Int::open(path, given) {
        Err(IntError::KeyRequired) => {
            let folder = path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            let found = find_in(folder)
                .map_err(|e| format!("{} is encrypted: {e}; give it with --key", path.display()))?;
            let key = Some(key_of(&found.text)?);
            Ok((Int::open(path, key).map_err(error)?, key))
        }
        other => Ok((other.map_err(error)?, given)),
    }
}

fn matches(entry: &Entry, filter: Option<&str>) -> bool {
    filter.is_none_or(|f| entry.name.to_lowercase().contains(&f.to_lowercase()))
}

fn list(path: &Path, filter: Option<&str>, key: &KeyOption) -> Result<(), String> {
    let pack = open(path, key)?;
    let mut types: BTreeMap<String, usize> = BTreeMap::new();
    for entry in pack.entries() {
        *types.entry(entry.extension()).or_default() += 1;
    }
    let types: Vec<String> = types.iter().map(|(ext, n)| format!("{n} {ext}")).collect();
    println!(
        "{}: {} members ({}), {}",
        path.display(),
        pack.entries().len(),
        types.join(", "),
        match pack.encryption() {
            Some(_) => "encrypted",
            None => "not encrypted",
        }
    );
    let mut total = 0;
    for entry in pack.entries().iter().filter(|e| matches(e, filter)) {
        println!("{:<44} {:>12}", entry.name, entry.size);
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
        let is_int = path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("int"));
        if is_int && path.is_file() {
            packs.push(path);
        }
    }
    if packs.is_empty() {
        return Err(format!("{}: no .int packs", source.display()));
    }
    packs.sort();
    Ok(packs)
}

fn pack(folder: &Path, output: &Path, like: Option<&Path>, key: &KeyOption) -> Result<(), String> {
    check_output(output, folder)?;
    let mut files = files_in(folder)?;
    files.retain(|(name, _)| is_packable(name));
    files::refuse_converted(folder)?;
    if files.is_empty() {
        return Err(format!("{}: no files to pack", folder.display()));
    }
    let mut encryption: Option<Encryption> = None;
    let (mut added, mut missing) = (0, 0);
    if let Some(like) = like {
        // It is closed right after, so it may be the output.
        let original = open(like, key)?;
        encryption = original.encryption().cloned();
        let order: HashMap<String, usize> = (original.entries().iter().enumerate())
            .map(|(i, e)| (e.name.replace('\\', "/").to_lowercase(), i))
            .collect();
        let place = |name: &str| order.get(&name.to_lowercase()).copied();
        // New files, already sorted by name, go last.
        files.sort_by_key(|(name, _)| place(name).unwrap_or(usize::MAX));
        for (name, _) in files.iter().filter(|(name, _)| place(name).is_none()) {
            println!("  added: {name}");
            added += 1;
        }
        missing = order.len() - (files.len() - added);
    }
    let members = files
        .iter()
        .map(|(name, path)| {
            let error = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
            let size = fs::metadata(path).map_err(|e| error(&e))?.len();
            let size = u32::try_from(size).map_err(|_| error(&"too large for a pack"))?;
            Ok((encode_name(name).map_err(|e| error(&e))?, size))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let temporary = write_temporary(output, |out| {
        let mut writer =
            IntWriter::new(out, &members, encryption.as_ref()).map_err(|e| e.to_string())?;
        for (_, path) in &files {
            let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
            writer
                .write(file)
                .map_err(|e| format!("{}: {e}", path.display()))?;
        }
        writer.finish().map(drop).map_err(|e| e.to_string())
    })?;
    finish_temporary(&temporary, output)?;
    println!(
        "packed {} members into {} ({})",
        files.len(),
        output.display(),
        match (like, &encryption) {
            (Some(_), Some(_)) => format!("encrypted like the original, {added} added"),
            (Some(_), None) => format!("not encrypted, {added} added"),
            _ => "not encrypted".to_owned(),
        }
    );
    if missing > 0 {
        println!("{missing} members of the original have no file and were left out");
    }
    Ok(())
}
