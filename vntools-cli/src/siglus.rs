//! The SiglusEngine (星織ユメミライ): `vntools siglus ...`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use clap::Subcommand;
use visualarts_siglus::{Key, Kind, ScenePck};

use crate::read_file;

mod files;

use files::{ExtractOptions, game_files};

/// The folders with the game's files. It has no packs but `Scene.pck`.
const FOLDERS: [&str; 7] = ["g00", "bgm", "koe", "wav", "mov", "dat", "gan"];

#[derive(Subcommand)]
pub enum Command {
    /// Tell what a game folder has: its files by kind, its scenes and its key.
    Detect {
        /// The game folder.
        game: PathBuf,
    },
    /// List the scenes of Scene.pck with their sizes.
    List {
        /// The game folder or a Scene.pck.
        source: PathBuf,
        /// Only scenes whose name contains this text (any case).
        #[arg(short, long)]
        filter: Option<String>,
    },
    /// Extract the game's files to a folder, with the folders of the game:
    /// pictures as PNG, sound as WAV, voices and movies as Ogg, tables as CSV
    /// (only to read) and the configuration as text. The pictures that come
    /// without a face are also saved complete, in `_composed`, with their
    /// first face. `_files.json` lets `pack` find the edited files.
    Extract {
        /// The game folder.
        game: PathBuf,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
        /// Only files whose path contains this text (any case); they are
        /// added to an earlier extraction.
        #[arg(short, long)]
        filter: Option<String>,
        /// Continue an extraction that was interrupted.
        #[arg(long)]
        resume: bool,
        /// Do not complete the pictures without a face.
        #[arg(long)]
        no_composed: bool,
        /// Threads to use (half the cores by default).
        #[arg(long)]
        workers: Option<usize>,
    },
    /// Write the pictures and the configuration edited since `extract` as
    /// files of the game, to copy over the game's own. Other files are not
    /// looked at.
    Pack {
        /// Folder with the extracted files.
        folder: PathBuf,
        /// The game folder, for the original files.
        game: PathBuf,
        /// Output folder (created if missing), which cannot be the game's.
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Find the game's 16-byte key from its scenes.
    Findkey {
        /// The game folder or a Scene.pck.
        source: PathBuf,
    },
}

pub fn run(command: Command) -> Result<(), String> {
    match command {
        Command::Detect { game } => detect(&game),
        Command::List { source, filter } => list(&source, filter.as_deref()),
        Command::Extract {
            game,
            output,
            filter,
            resume,
            no_composed,
            workers,
        } => files::extract(
            &game,
            &output,
            &ExtractOptions {
                filter,
                resume,
                compose: !no_composed,
                workers,
            },
        ),
        Command::Pack {
            folder,
            game,
            output,
        } => files::pack(&folder, &game, &output),
        Command::Findkey { source } => findkey(&source),
    }
}

/// What a folder has under a name, in any case.
fn find(folder: &Path, name: &str) -> Result<Option<PathBuf>, String> {
    let error = |e: std::io::Error| format!("{}: {e}", folder.display());
    for item in fs::read_dir(folder).map_err(error)? {
        let item = item.map_err(error)?;
        let found = item.file_name();
        if found.to_str().is_some_and(|f| f.eq_ignore_ascii_case(name)) {
            return Ok(Some(item.path()));
        }
    }
    Ok(None)
}

/// Opens a Scene.pck, or the one in the game folder.
fn open(source: &Path) -> Result<(PathBuf, ScenePck), String> {
    let path = if source.is_dir() {
        find(source, "Scene.pck")?
            .ok_or_else(|| format!("{}: there is no Scene.pck", source.display()))?
    } else {
        source.to_owned()
    };
    let pack =
        ScenePck::parse(read_file(&path)?).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok((path, pack))
}

fn hex(key: &Key) -> String {
    let bytes: Vec<String> = key.iter().map(|byte| format!("{byte:02X}")).collect();
    bytes.join(" ")
}

fn detect(game: &Path) -> Result<(), String> {
    let mut kinds: BTreeMap<Kind, usize> = BTreeMap::new();
    for (name, _) in game_files(game)? {
        *kinds.entry(Kind::of(&name)).or_default() += 1;
    }
    // Without its pack, the folder is not of this engine.
    let (path, pack) = open(game)?;
    println!(
        "{}: {} files",
        game.display(),
        kinds.values().sum::<usize>()
    );
    for (kind, count) in kinds {
        println!("  {count:>6} {}", kind.name());
    }
    println!("{}: {} scenes", path.display(), pack.names().len());
    match pack.key() {
        Some(key) => println!("key: {}", hex(key)),
        None => println!("no key"),
    }
    Ok(())
}

fn list(source: &Path, filter: Option<&str>) -> Result<(), String> {
    let (path, pack) = open(source)?;
    let filter = filter.map(str::to_lowercase);
    println!("{}: {} scenes", path.display(), pack.names().len());
    println!("{:<40} {:>10} {:>10}", "name", "packed", "size");
    let (mut count, mut total) = (0, 0);
    for (i, name) in pack.names().iter().enumerate() {
        if (filter.as_ref()).is_some_and(|f| !name.to_lowercase().contains(f)) {
            continue;
        }
        let error = |e| format!("{name}: {e}");
        let packed = pack.raw(i).map_err(error)?.len();
        let size = pack.scene(i).map_err(error)?.len();
        println!("{name:<40} {packed:>10} {size:>10}");
        count += 1;
        total += size;
    }
    println!("total: {count} scenes, {total} bytes");
    Ok(())
}

fn findkey(source: &Path) -> Result<(), String> {
    let (_, pack) = open(source)?;
    match pack.key() {
        Some(key) => println!("{}", hex(key)),
        None => println!("this Scene.pck does not use a key"),
    }
    Ok(())
}
