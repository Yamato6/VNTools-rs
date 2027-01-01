//! GIGA's NeXAS engine (マジこい！): `vntools nexas ...`.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Path, PathBuf};

use clap::{Args, Subcommand, ValueEnum};
use giga_nexas::pac::{encode_name, unique_paths};
use giga_nexas::{Compression, Entry, Member, Pac, PacWriter};

use crate::members::MemberOptions;
use crate::{check_output, files_in, finish_temporary, is_packable, read_file, write_temporary};

mod files;
mod scripts;
pub(crate) mod visual;

use files::Category;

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
    /// <output>/<pack>/, with the masks (.fil) as PNG. Where a pack repeats
    /// a name, the first member keeps it and the rest get a number
    /// (day10#2.png). Each sprite (.spm) is also put together as PNG, a
    /// picture per pattern (a face on its body), in `_sprites`. `_files.json`
    /// lets `repack` find the edited files.
    Extract {
        /// The game folder or one .pac pack.
        source: PathBuf,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
        #[command(flatten)]
        members: MemberOptions,
        /// Only these kinds of file, separated by commas.
        #[arg(long, value_enum, value_delimiter = ',')]
        only: Vec<Category>,
        /// Continue an extraction that was interrupted.
        #[arg(long)]
        resume: bool,
        /// Keep the masks as .fil.
        #[arg(long)]
        raw: bool,
        /// Leave out the files that are only to look at: sprites as JSON
        /// (_spm), .dat tables as CSV (_csv), .nmv frames (_frames) and the
        /// event pictures that are a part of another, completed as the game
        /// shows them (_composed), and the sprites put together (_sprites).
        #[arg(long)]
        no_extras: bool,
        /// Do not put the sprites (.spm) together as PNG in _sprites, nor the
        /// event pictures that are a part of another in _composed.
        #[arg(long)]
        no_composed: bool,
        /// Threads to use (half the cores by default).
        #[arg(long)]
        workers: Option<usize>,
    },
    /// Write a copy of a .pac with the files edited since `extract`. The
    /// other members are copied as they are.
    Repack {
        /// The pack the files came from.
        original: PathBuf,
        /// The folder `extract` wrote, or the one of the pack inside it.
        folder: PathBuf,
        /// The .pac pack to write. It may be the original, without --patch.
        #[arg(short, long)]
        output: PathBuf,
        /// Write only the changed and added members, for a patch pack. The
        /// game loads Update.pac to Update5.pac; the highest number wins.
        #[arg(long)]
        patch: bool,
        /// Add the files of the folder that are not in the pack.
        #[arg(long)]
        add_new: bool,
        /// Allow pictures of another size than the original.
        #[arg(long)]
        allow_resize: bool,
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
    /// Write a listing of each .bin script as <output>/<name>.txt: its
    /// variables and scenes, then one instruction per line with its strings
    /// and what is known of it.
    Disasm {
        /// Script.pac or an extracted .bin file.
        source: PathBuf,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
        /// Only scripts of the pack whose name contains this text (any
        /// case).
        #[arg(short, long)]
        filter: Option<String>,
    },
    /// Export the text of the scripts (.bin) and tables (.dat) for
    /// translation, check or apply a translation, or import the text files
    /// of the Python VNTools.
    #[command(subcommand)]
    Text(TextCommand),
}

/// What every way of reading the text takes.
#[derive(Args)]
pub struct TextSource {
    /// Script.pac, Config.pac, or an extracted .bin or .dat file.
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
    /// The same pack or file in another version, such as a translation:
    /// its text is added to each message as a comment.
    #[arg(long)]
    reference: Option<PathBuf>,
    /// Overwrite PO files that already exist.
    #[arg(long)]
    force: bool,
}

#[derive(Subcommand)]
pub enum TextCommand {
    /// Write one PO file per script or table with text (<name>.po):
    /// messages, speakers' names, choices and scene titles, or the cells
    /// that do not look like file names.
    Export {
        #[command(flatten)]
        source: TextSource,
        #[command(flatten)]
        output: TextOutput,
    },
    /// Export as `export` does, with the texts of the Python VNTools' text
    /// files (<name>.txt, NUMBER|TEXT) filled in as translations.
    ImportTxt {
        #[command(flatten)]
        source: TextSource,
        /// Folder with the <name>.txt files.
        txt: PathBuf,
        #[command(flatten)]
        output: TextOutput,
    },
    /// Check a folder of translated PO files: stale or unknown entries,
    /// text Shift-JIS cannot hold, changed @ codes, and progress.
    Check {
        #[command(flatten)]
        source: TextSource,
        /// Folder with the translated PO files.
        translation: PathBuf,
    },
    /// Write a copy of the pack (or file) with the translations applied.
    /// Texts whose translation has a problem keep the original (see
    /// `check`).
    Apply {
        #[command(flatten)]
        source: TextSource,
        /// Folder with the translated PO files.
        translation: PathBuf,
        /// The file to write. It may be the original, without --patch.
        #[arg(short, long)]
        output: PathBuf,
        /// Write only the changed members, for a patch pack. The game loads
        /// Update.pac to Update5.pac; the highest number wins.
        #[arg(long)]
        patch: bool,
    },
}

#[derive(Clone, Copy, ValueEnum)]
pub enum Method {
    None,
    Lzss,
    Huffman,
    Zlib,
    /// zlib, but sounds, PNG, fonts and movies stored as they are.
    #[value(alias = "zlib-if-smaller")]
    ZlibExceptMedia,
}

impl From<Method> for Compression {
    fn from(method: Method) -> Self {
        match method {
            Method::None => Compression::None,
            Method::Lzss => Compression::Lzss,
            Method::Huffman => Compression::Huffman,
            Method::Zlib => Compression::Zlib,
            Method::ZlibExceptMedia => Compression::ZlibExceptMedia,
        }
    }
}

pub fn run(command: Command) -> Result<(), String> {
    match command {
        Command::List { pack, filter } => list(&pack, filter.as_deref()),
        Command::Extract {
            source,
            output,
            members,
            only,
            resume,
            raw,
            no_extras,
            no_composed,
            workers,
        } => files::extract(
            &source,
            &output,
            &files::ExtractOptions {
                members: members.read()?,
                only,
                resume,
                convert: !raw,
                extras: !no_extras,
                composed: !no_composed,
                workers,
            },
        ),
        Command::Repack {
            original,
            folder,
            output,
            patch,
            add_new,
            allow_resize,
        } => files::repack(
            &original,
            &folder,
            &output,
            &files::RepackOptions {
                patch,
                add_new,
                allow_resize,
            },
        ),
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
                patch,
            } => scripts::text_apply(&source, &translation, &output, patch),
        },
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

/// `pack` takes files as they are, so a converted mask would go in as a PNG
/// that the game does not look for.
fn refuse_converted<'a>(mut names: impl Iterator<Item = &'a String>) -> Result<(), String> {
    match names.find(|name| name.to_lowercase().ends_with(files::MASK_SUFFIX)) {
        Some(name) => Err(format!(
            "{name} is a converted mask: use `repack`, or `extract --raw` before `pack`"
        )),
        None => Ok(()),
    }
}

fn member_count(count: usize) -> Result<u32, String> {
    u32::try_from(count).map_err(|_| "too many files for a pack".to_owned())
}

fn pack(folder: &Path, output: &Path, compression: Compression) -> Result<(), String> {
    check_output(output, folder)?;
    let mut files = files_in(folder)?;
    files.retain(|(name, _)| is_packable(name));
    refuse_converted(files.iter().map(|(name, _)| name))?;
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
    refuse_converted(added.iter().map(|(name, _)| name))?;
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
