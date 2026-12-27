//! WillPlus' AdvHD engine (CROSS†CHANNEL, WillPlus edition): `vntools advhd ...`.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};

use clap::Subcommand;
use willplus_advhd::arc::sort_members;
use willplus_advhd::{Arc, ArcWriter, Entry, NewMember};

use crate::safe_file_name;

mod images;
mod scripts;

#[derive(Subcommand)]
pub enum Command {
    /// List the members of an .arc pack with their sizes.
    List {
        /// Path to an .arc pack.
        pack: PathBuf,
        /// Only list members whose file name contains this text (case-insensitive).
        #[arg(short, long)]
        filter: Option<String>,
    },
    /// Extract members unchanged as NAME.ext (WIP and MSK stay WIPF pictures).
    Extract {
        /// Path to an .arc pack.
        pack: PathBuf,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
        /// Only extract members whose file name contains this text (case-insensitive).
        #[arg(short, long)]
        filter: Option<String>,
    },
    /// Pack every NAME.ext file of a folder into an .arc pack, sorted as the
    /// game's packs are, so an unchanged folder gives the same pack. Files
    /// starting with `_` are skipped.
    Pack {
        /// Folder to pack.
        folder: PathBuf,
        /// The .arc pack to write (replaced only once it is complete).
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Extract the pictures of an .arc pack, or of every pack of the game
    /// folder, as PNG in <output>/<pack>/: masks (MSK) become transparency,
    /// WIP frames NAME_000.png…, other members are copied unchanged.
    /// Writes _images.json for `images-pack`.
    Images {
        /// The game folder or one .arc pack.
        source: PathBuf,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
        /// Skip the pictures already done (listed in <pack>/_progreso.txt).
        #[arg(long)]
        resume: bool,
        /// Also copy the sound of Bgm, Se and Voice.arc as .ogg.
        #[arg(long)]
        audio: bool,
        /// Do not apply the masks: save the picture and NAME_msk.png apart.
        #[arg(long)]
        no_alpha: bool,
        /// Pictures converted at the same time (default: half the cores).
        #[arg(long)]
        workers: Option<usize>,
        /// PNG compression, 0-9; the pixels are the same at every level.
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u8).range(0..=9))]
        png_level: u8,
    },
    /// Write a copy of an .arc pack with the pictures edited since `images`
    /// extracted them (by the SHA-1 in _images.json); the rest is copied.
    ImagesPack {
        /// The original .arc pack.
        original: PathBuf,
        /// The output of `images` (or its folder for this pack).
        images: PathBuf,
        /// The .arc pack to write (replaced only once it is complete).
        #[arg(short, long)]
        output: PathBuf,
        /// Allow pictures of another size than the original.
        #[arg(long)]
        allow_resize: bool,
    },
    /// Copy the .ogg files of Bgm, Se and Voice.arc (or of one pack) to
    /// <output>/<pack>/.
    Audio {
        /// The game folder or one .arc pack.
        source: PathBuf,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
    },
    /// List the .wsc scripts of Rio.arc (or one extracted .wsc file) as
    /// <output>/<NAME>.txt: one instruction per line with its arguments,
    /// strings decoded, labels where jumps land.
    Disasm {
        /// Rio.arc or a .wsc file.
        source: PathBuf,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
        /// Character map of a patched font (`á=ｱ` per line): texts show
        /// the originals of its replacements.
        #[arg(long)]
        charmap: Option<PathBuf>,
    },
    /// Export the scripts' text for translation, check or apply a
    /// translation, or import the text files of the Python VNTools.
    #[command(subcommand)]
    Text(TextCommand),
}

#[derive(Subcommand)]
pub enum TextCommand {
    /// Write one PO file per script with its messages, speakers' names,
    /// scene titles and choices, ready for translation.
    Export {
        /// Rio.arc or a .wsc file.
        source: PathBuf,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
        /// Language code for the PO header (e.g. es, en, pt_BR).
        #[arg(short, long, default_value = "")]
        lang: String,
        /// Character map of a patched font (`á=ｱ` per line): the scripts'
        /// replacements are exported as their originals.
        #[arg(long)]
        charmap: Option<PathBuf>,
        /// Overwrite PO files that already exist.
        #[arg(long)]
        force: bool,
    },
    /// Export as `export` does, with the texts of the Python VNTools' text
    /// files (<NAME>.txt, ID|0xADDRESS|TEXT) filled in as translations.
    ImportTxt {
        /// The original Rio.arc (or .wsc file) the text files were made from.
        source: PathBuf,
        /// Folder with the <NAME>.txt files.
        txt: PathBuf,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
        /// Language code for the PO header (e.g. es, en, pt_BR).
        #[arg(short, long, default_value = "")]
        lang: String,
        /// Character map of a patched font, as for `export`.
        #[arg(long)]
        charmap: Option<PathBuf>,
        /// Overwrite PO files that already exist.
        #[arg(long)]
        force: bool,
    },
    /// Check a folder of translated PO files against the scripts: stale or
    /// unknown entries, text Shift-JIS cannot hold, texts cut to fit,
    /// changed % codes, and progress.
    Check {
        /// Rio.arc or a .wsc file.
        source: PathBuf,
        /// Folder with the translated PO files.
        translation: PathBuf,
        /// Character map of a patched font (`á=ｱ` per line).
        #[arg(long)]
        charmap: Option<PathBuf>,
        /// Keep every text at its original size (padded with spaces or
        /// cut), so no code moves.
        #[arg(long)]
        fixed: bool,
    },
    /// Write a copy of Rio.arc (or of a .wsc file) with the translations
    /// applied, moving jumps after texts that changed size. Texts whose
    /// translation has a problem keep the original (see `check`).
    Apply {
        /// Rio.arc or a .wsc file.
        source: PathBuf,
        /// Folder with the translated PO files.
        translation: PathBuf,
        /// The file to write (may be the input; replaced only once it is
        /// complete).
        #[arg(short, long)]
        output: PathBuf,
        /// Character map of a patched font (`á=ｱ` per line).
        #[arg(long)]
        charmap: Option<PathBuf>,
        /// Keep every text at its original size (padded with spaces or
        /// cut), so no code moves.
        #[arg(long)]
        fixed: bool,
    },
}

pub fn run(command: Command) -> Result<(), String> {
    match command {
        Command::List { pack, filter } => list(&pack, filter.as_deref()),
        Command::Extract {
            pack,
            output,
            filter,
        } => extract(&pack, &output, filter.as_deref()),
        Command::Pack { folder, output } => pack(&folder, &output),
        Command::Images {
            source,
            output,
            resume,
            audio,
            no_alpha,
            workers,
            png_level,
        } => images::images(
            &source,
            &output,
            &images::ImagesOptions {
                resume,
                audio,
                compose: !no_alpha,
                workers,
                png_level,
            },
        ),
        Command::ImagesPack {
            original,
            images,
            output,
            allow_resize,
        } => images::images_pack(&original, &images, &output, allow_resize),
        Command::Audio { source, output } => images::audio(&source, &output),
        Command::Disasm {
            source,
            output,
            charmap,
        } => scripts::disasm(&source, &output, charmap.as_deref()),
        Command::Text(TextCommand::Export {
            source,
            output,
            lang,
            charmap,
            force,
        }) => scripts::text_export(&source, &output, &lang, charmap.as_deref(), force),
        Command::Text(TextCommand::ImportTxt {
            source,
            txt,
            output,
            lang,
            charmap,
            force,
        }) => scripts::text_import_txt(&source, &txt, &output, &lang, charmap.as_deref(), force),
        Command::Text(TextCommand::Check {
            source,
            translation,
            charmap,
            fixed,
        }) => scripts::text_check(&source, &translation, charmap.as_deref(), fixed),
        Command::Text(TextCommand::Apply {
            source,
            translation,
            output,
            charmap,
            fixed,
        }) => scripts::text_apply(&source, &translation, &output, charmap.as_deref(), fixed),
    }
}

fn open(path: &Path) -> Result<Arc<std::io::BufReader<File>>, String> {
    Arc::open(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn matches(entry: &Entry, filter: Option<&str>) -> bool {
    filter.is_none_or(|f| entry.file_name().to_lowercase().contains(&f.to_lowercase()))
}

fn list(path: &Path, filter: Option<&str>) -> Result<(), String> {
    let arc = open(path)?;
    let entries = arc.entries();
    let mut types: Vec<(&str, usize)> = Vec::new();
    for entry in entries {
        match types.last_mut() {
            Some((ext, n)) if *ext == entry.ext => *n += 1,
            _ => types.push((&entry.ext, 1)),
        }
    }
    let types: Vec<String> = types.iter().map(|(ext, n)| format!("{n} {ext}")).collect();
    println!(
        "{}: {} members ({})",
        path.display(),
        entries.len(),
        types.join(", ")
    );
    let mut total = 0;
    for entry in entries.iter().filter(|e| matches(e, filter)) {
        println!("{:<18} {:>12}", entry.file_name(), entry.size);
        total += entry.size;
    }
    println!("total: {total} bytes");
    Ok(())
}

fn extract(path: &Path, output: &Path, filter: Option<&str>) -> Result<(), String> {
    let mut arc = open(path)?;
    let entries = arc.entries().to_vec();
    fs::create_dir_all(output).map_err(|e| format!("{}: {e}", output.display()))?;
    let mut count = 0;
    for entry in entries.iter().filter(|e| matches(e, filter)) {
        let file = entry.file_name();
        let Some(file) = safe_file_name(&file) else {
            eprintln!("warning: skipped {file:?}: not a safe file name");
            continue;
        };
        let data = arc.read(entry).map_err(|e| e.to_string())?;
        let target = output.join(file);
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

/// The `NAME.ext` files of a folder that can go in a pack: a stem and an
/// extension of one to four ASCII letters or digits, not starting with `_`.
fn packable_files(folder: &Path) -> Result<BTreeMap<(String, String), PathBuf>, String> {
    let mut files = BTreeMap::new();
    let read = fs::read_dir(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    for item in read {
        let item = item.map_err(|e| format!("{}: {e}", folder.display()))?;
        if !item.file_type().map_err(|e| e.to_string())?.is_file() {
            continue;
        }
        let path = item.path();
        let Some(file) = item.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let Some((stem, ext)) = file.rsplit_once('.') else {
            continue;
        };
        if file.starts_with('_')
            || stem.is_empty()
            || ext.is_empty()
            || ext.len() > 4
            || !ext.bytes().all(|b| b.is_ascii_alphanumeric())
        {
            continue;
        }
        let key = (stem.to_owned(), ext.to_ascii_uppercase());
        if let Some(other) = files.insert(key, path.clone()) {
            return Err(format!(
                "{} and {} would be the same member",
                other.display(),
                path.display()
            ));
        }
    }
    Ok(files)
}

fn pack(folder: &Path, output: &Path) -> Result<(), String> {
    let files = packable_files(folder)?;
    if files.is_empty() {
        return Err(format!("{}: no NAME.ext files to pack", folder.display()));
    }
    if let (Ok(folder), Some(parent)) = (
        folder.canonicalize(),
        output.parent().and_then(|p| {
            let p = if p.as_os_str().is_empty() {
                Path::new(".")
            } else {
                p
            };
            p.canonicalize().ok()
        }),
    ) && parent.starts_with(&folder)
    {
        return Err("the output pack cannot be inside the folder being packed".to_owned());
    }
    let mut members = Vec::new();
    for ((name, ext), path) in &files {
        let size = fs::metadata(path)
            .map_err(|e| format!("{}: {e}", path.display()))?
            .len();
        members.push(NewMember {
            name: name.clone(),
            ext: ext.clone(),
            size,
        });
    }
    sort_members(&mut members);

    let mut temporary = output.as_os_str().to_owned();
    temporary.push(".tmp");
    let temporary = PathBuf::from(temporary);
    let result = (|| {
        let out = File::create(&temporary).map_err(|e| format!("{}: {e}", temporary.display()))?;
        let order: Vec<(String, String)> = members
            .iter()
            .map(|m| (m.name.clone(), m.ext.clone()))
            .collect();
        let mut writer = ArcWriter::new(BufWriter::new(out), members).map_err(|e| e.to_string())?;
        for key in &order {
            let path = &files[key];
            let data = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
            writer
                .write_member(&data)
                .map_err(|e| format!("{}: {e}", path.display()))?;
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
