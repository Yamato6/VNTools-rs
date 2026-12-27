//! The Yeti/Regista engine (CROSS†CHANNEL -Final Complete-): `vntools yeti ...`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

use clap::Subcommand;
use criware::Cpk;
use yeti_regista::{lzss, unpack_member};

use crate::safe_member_path;

mod images;
mod scripts;

#[derive(Subcommand)]
pub enum Command {
    /// List the members of a .cpk pack with their sizes.
    List {
        /// Path to a .cpk pack.
        pack: PathBuf,
    },
    /// Extract every member decompressed (CRILAYLA or Yeti LZSS) as
    /// <id>.bin; the packs have no file names, only IDs.
    Extract {
        /// Path to a .cpk pack.
        pack: PathBuf,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
        /// Only these IDs: a list of numbers and ranges, e.g. `0-40,100`.
        #[arg(long, value_parser = parse_ids)]
        ids: Option<BTreeSet<u64>>,
        /// Write the XTX textures as PNG, named as `images` names them
        /// (<id>.png, <id>_<entry>.png…), and the rest of their paks as
        /// <id>_<entry>.bin.
        #[arg(long)]
        png: bool,
    },
    /// Extract the textures of a .cpk pack, or of every texture pack of
    /// the game's data folder, as PNG in <output>/<pack>/ (<id>.png,
    /// <id>_<entry>.png…; other pak entries as .bin). Writes _images.json
    /// for `images-pack`.
    Images {
        /// The game's data folder or one .cpk pack.
        source: PathBuf,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
        /// Skip the members already done (listed in <pack>/_progreso.txt)
        /// and the PNG already written.
        #[arg(long)]
        resume: bool,
        /// Only these IDs, added to an earlier extraction.
        #[arg(long, value_parser = parse_ids)]
        ids: Option<BTreeSet<u64>>,
        /// Members converted at the same time (default: half the cores).
        #[arg(long)]
        workers: Option<usize>,
        /// PNG compression, 0-9; the pixels are the same at every level.
        #[arg(long, default_value_t = images::DEFAULT_PNG_LEVEL, value_parser = clap::value_parser!(u8).range(0..=9))]
        png_level: u8,
    },
    /// Write a copy of a .cpk pack with the textures whose PNG were edited
    /// since `images` wrote them (told by the SHA-1 in _images.json). Each
    /// texture keeps its format and size: ARGB4444 rounds to 4 bits per
    /// channel, DXT5 re-encodes only the 4×4 blocks that changed.
    ImagesPack {
        /// The original .cpk pack.
        original: PathBuf,
        /// The pack's folder written by `images` (<output>/<pack>), or the
        /// output folder of the whole extraction.
        folder: PathBuf,
        /// The .cpk pack to write (may be the original; replaced only once
        /// it is complete).
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Convert the textures of <id>.bin files written by `extract` (one
    /// file or a folder) to PNG, named as `images` names them.
    BinPng {
        /// A .bin file or a folder of them.
        source: PathBuf,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Convert a loose XTX texture (font48.xtx) to PNG.
    Xtx {
        /// The .xtx file.
        texture: PathBuf,
        /// The PNG to write.
        #[arg(short, long)]
        output: PathBuf,
        /// Write each channel as a grey picture (<name>_a/_r/_g/_b.png):
        /// font48.xtx keeps a glyph sheet in each.
        #[arg(long)]
        split: bool,
    },
    /// Extract the sound of bgm, se and vo.cpk (or of one pack) as
    /// <output>/<pack>/<id>.hca, and as .wav when vgmstream-cli is on the
    /// PATH or next to vntools.
    Audio {
        /// The game's data folder or one .cpk pack.
        source: PathBuf,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
        /// Do not convert to WAV.
        #[arg(long)]
        no_wav: bool,
        /// Conversions at the same time (default: half the cores).
        #[arg(long)]
        workers: Option<usize>,
    },
    /// Write a listing of each script of sn.bin as <output>/<NNN>.txt:
    /// one instruction per line, jump targets as labels.
    Disasm {
        /// The game's sn.bin.
        sn: PathBuf,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Export the scripts' text for translation, check or apply a
    /// translation, or import the text files of the Python VNTools.
    #[command(subcommand)]
    Text(TextCommand),
    /// Write a copy of a .cpk pack with the <id>.bin (as `extract` wrote
    /// them) or <id>.hca files of a folder that differ from the original.
    /// Members that were Yeti LZSS are compressed again; the rest are
    /// stored uncompressed. An unchanged folder gives the same pack.
    Pack {
        /// The original .cpk pack.
        original: PathBuf,
        /// Folder with <id>.bin or <id>.hca files.
        folder: PathBuf,
        /// The .cpk pack to write (may be the original; replaced only once
        /// it is complete).
        #[arg(short, long)]
        output: PathBuf,
    },
}

#[derive(Subcommand)]
pub enum TextCommand {
    /// Write one PO file per script with text (<NNN>.po): its messages,
    /// speakers' names and choices, ready for translation.
    Export {
        /// The game's sn.bin.
        sn: PathBuf,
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
    /// files (<NNN>.txt, ID|0xADDRESS|TEXT) filled in as translations.
    ImportTxt {
        /// The original sn.bin the text files were made from.
        sn: PathBuf,
        /// Folder with the <NNN>.txt files.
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
        /// The game's sn.bin.
        sn: PathBuf,
        /// Folder with the translated PO files.
        translation: PathBuf,
        /// Character map of a patched font (`á=ｱ` per line).
        #[arg(long)]
        charmap: Option<PathBuf>,
        /// Keep every text at its original size (padded with spaces or
        /// cut), so no code moves. Script 000 is always written this way.
        #[arg(long)]
        fixed: bool,
    },
    /// Write a copy of sn.bin with the translations applied, moving jumps
    /// after texts that changed size, compressed again. Texts whose
    /// translation has a problem keep the original (see `check`).
    Apply {
        /// The game's sn.bin.
        sn: PathBuf,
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
        /// cut), so no code moves. Script 000 is always written this way.
        #[arg(long)]
        fixed: bool,
    },
}

pub fn run(command: Command) -> Result<(), String> {
    match command {
        Command::List { pack } => list(&pack),
        Command::Extract {
            pack,
            output,
            ids,
            png,
        } => extract(&pack, &output, ids.as_ref(), png),
        Command::Images {
            source,
            output,
            resume,
            ids,
            workers,
            png_level,
        } => images::images(
            &source,
            &output,
            &images::ImagesOptions {
                resume,
                workers,
                png_level,
                ids,
            },
        ),
        Command::ImagesPack {
            original,
            folder,
            output,
        } => images::images_pack(&original, &folder, &output),
        Command::BinPng { source, output } => {
            images::bin_png(&source, &output, images::DEFAULT_PNG_LEVEL)
        }
        Command::Xtx {
            texture,
            output,
            split,
        } => images::xtx_to_png(&texture, &output, split),
        Command::Audio {
            source,
            output,
            no_wav,
            workers,
        } => images::audio(&source, &output, !no_wav, workers),
        Command::Pack {
            original,
            folder,
            output,
        } => pack(&original, &folder, &output),
        Command::Disasm { sn, output } => scripts::disasm(&sn, &output),
        Command::Text(TextCommand::Export {
            sn,
            output,
            lang,
            charmap,
            force,
        }) => scripts::text_export(&sn, &output, &lang, charmap.as_deref(), force),
        Command::Text(TextCommand::ImportTxt {
            sn,
            txt,
            output,
            lang,
            charmap,
            force,
        }) => scripts::text_import_txt(&sn, &txt, &output, &lang, charmap.as_deref(), force),
        Command::Text(TextCommand::Check {
            sn,
            translation,
            charmap,
            fixed,
        }) => scripts::text_check(&sn, &translation, charmap.as_deref(), fixed),
        Command::Text(TextCommand::Apply {
            sn,
            translation,
            output,
            charmap,
            fixed,
        }) => scripts::text_apply(&sn, &translation, &output, charmap.as_deref(), fixed),
    }
}

pub(crate) fn open(path: &Path) -> Result<Cpk<BufReader<File>>, String> {
    Cpk::open(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn list(path: &Path) -> Result<(), String> {
    let cpk = open(path)?;
    let mode = cpk.mode().map_or("?".to_owned(), |m| m.to_string());
    println!(
        "{}: CpkMode {mode}, {} members, align {}",
        path.display(),
        cpk.entries().len(),
        cpk.align()
    );
    let mut total = 0;
    for entry in cpk.entries() {
        let mark = if entry.compressed() { "CRILAYLA" } else { "" };
        println!("{:<12} {:>12}  {mark}", entry.path, entry.size);
        total += entry.size;
    }
    println!("total: {total} bytes");
    Ok(())
}

/// `0-40,100` → {0, 1, …, 40, 100}.
pub(crate) fn parse_ids(text: &str) -> Result<BTreeSet<u64>, String> {
    let number = |s: &str| {
        s.trim()
            .parse::<u64>()
            .map_err(|_| format!("{s:?} is not an ID"))
    };
    let mut ids = BTreeSet::new();
    for part in text.split(',') {
        match part.split_once('-') {
            Some((a, b)) => {
                let (a, b) = (number(a)?, number(b)?);
                if b < a || b - a > 1_000_000 {
                    return Err(format!("bad range {part:?}"));
                }
                ids.extend(a..=b);
            }
            None => {
                ids.insert(number(part)?);
            }
        }
    }
    Ok(ids)
}

fn extract(
    path: &Path,
    output: &Path,
    ids: Option<&BTreeSet<u64>>,
    png: bool,
) -> Result<(), String> {
    let mut cpk = open(path)?;
    let entries = cpk.entries().to_vec();
    let mut count = 0;
    for entry in &entries {
        if ids.is_some_and(|ids| entry.id.is_none_or(|id| !ids.contains(&id))) {
            continue;
        }
        let Some((dirs, file)) = safe_member_path(&entry.path) else {
            eprintln!("warning: skipped {:?}: not a safe file name", entry.path);
            continue;
        };
        let stored = cpk
            .read(entry)
            .map_err(|e| format!("{}: {e}", entry.path))?;
        let (data, _) = unpack_member(stored, entry.compressed());
        let folder = dirs.iter().fold(output.to_path_buf(), |p, d| p.join(d));
        fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        if png && let Some(id) = entry.id {
            let written = images::extract_member_png(&data, id, &folder, images::DEFAULT_PNG_LEVEL)
                .map_err(|e| format!("{}: {e}", entry.path))?;
            if let Some(written) = written {
                count += written;
                continue;
            }
        }
        let target = folder.join(file);
        fs::write(&target, data).map_err(|e| format!("{}: {e}", target.display()))?;
        count += 1;
    }
    println!(
        "extracted {count} files from {} members to {}",
        entries.len(),
        output.display()
    );
    Ok(())
}

/// Writes `output.tmp` with `write`; [`finish_temporary`] renames it into
/// place. Nothing is left behind on failure.
pub(crate) fn write_temporary(
    output: &Path,
    write: impl FnOnce(&mut BufWriter<File>) -> Result<(), String>,
) -> Result<PathBuf, String> {
    let mut temporary = output.as_os_str().to_owned();
    temporary.push(".tmp");
    let temporary = PathBuf::from(temporary);
    let result = (|| {
        let file = File::create(&temporary).map_err(|e| format!("{}: {e}", temporary.display()))?;
        let mut out = BufWriter::new(file);
        write(&mut out)?;
        out.flush()
            .map_err(|e| format!("{}: {e}", temporary.display()))
    })();
    match result {
        Ok(()) => Ok(temporary),
        Err(e) => {
            let _ = fs::remove_file(&temporary);
            Err(e)
        }
    }
}

pub(crate) fn finish_temporary(temporary: &Path, output: &Path) -> Result<(), String> {
    fs::rename(temporary, output).map_err(|e| {
        let _ = fs::remove_file(temporary);
        format!("{}: {e}", output.display())
    })
}

fn pack(original: &Path, folder: &Path, output: &Path) -> Result<(), String> {
    let mut cpk = open(original)?;
    let entries = cpk.entries().to_vec();
    let mut replace = BTreeMap::new();
    for entry in &entries {
        let Some(id) = entry.id else { continue };
        let Some(path) = ["bin", "hca"]
            .iter()
            .map(|ext| folder.join(format!("{id:05}.{ext}")))
            .find(|p| p.is_file())
        else {
            continue;
        };
        let new = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let stored = cpk
            .read(entry)
            .map_err(|e| format!("{}: {e}", entry.path))?;
        let (old, lzss) = unpack_member(stored, entry.compressed());
        if new != old {
            let data = if lzss {
                lzss::encode(&new).map_err(|e| format!("{}: {e}", path.display()))?
            } else {
                new
            };
            println!(
                "  replaced: {}",
                path.file_name().unwrap_or_default().to_string_lossy()
            );
            replace.insert(id, data);
        }
    }
    let temporary = write_temporary(output, |out| {
        cpk.write_itoc(out, &replace)
            .map_err(|e| format!("{}: {e}", original.display()))
    })?;
    // The original is closed first, so it may be the output.
    drop(cpk);
    finish_temporary(&temporary, output)?;
    println!(
        "pack written: {} ({} replaced, {} members in total)",
        output.display(),
        replace.len(),
        entries.len()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_lists_and_ranges() {
        let ids = parse_ids("0-3, 10,7").unwrap();
        assert_eq!(ids.into_iter().collect::<Vec<_>>(), [0, 1, 2, 3, 7, 10]);
        assert!(parse_ids("5-2").is_err());
        assert!(parse_ids("x").is_err());
        assert!(parse_ids("0-99999999").is_err());
    }
}
