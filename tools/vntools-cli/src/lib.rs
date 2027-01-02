//! `vntools`: inspect, extract and repack visual novel game data.
//!
//! Each engine is a subcommand, e.g. `vntools adv2 list GRAPHIC.DAT`.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{CommandFactory, Parser, Subcommand};
use vntools_po::charmap::CharMap;

mod adv2;
mod adv3;
mod advhd;
mod avi;
mod bgi;
mod cs2;
mod flyingshine;
mod fvp;
mod krkr;
mod lpp;
mod mainsystem;
mod members;
mod mpeg;
mod nexas;
pub mod pictures;
pub mod progress;
mod sha1;
mod siglus;
mod tcd3;
mod wav;
mod yeti;

#[derive(Parser)]
#[command(name = "vntools", version, about)]
struct Cli {
    #[command(subcommand)]
    engine: Engine,
}

#[derive(Subcommand)]
enum Engine {
    /// OverflowADV2 engine (Pure Mail): .DAT packs.
    #[command(subcommand)]
    Adv2(adv2::Command),
    /// OverflowADV3 engine (Snow Radish Vacation): .DAT packs.
    #[command(subcommand)]
    Adv3(adv3::Command),
    /// WillPlus' AdvHD engine (CROSS†CHANNEL, WillPlus edition): .arc packs,
    /// WIPF pictures and sound.
    #[command(subcommand)]
    Advhd(advhd::Command),
    /// AVI movies (Indeo 5 video, PCM sound).
    #[command(subcommand)]
    Avi(avi::Command),
    /// The BGI / Ethornell engine (大図書館の羊飼い): .arc packs.
    #[command(subcommand)]
    Bgi(bgi::Command),
    /// Ares' CatSystem2 engine (グリザイアの果実): .int packs, HG-3
    /// pictures, and the scripts and their text.
    #[command(subcommand)]
    Cs2(cs2::Command),
    /// FlyingShine's FS engine (CROSS†CHANNEL): .pd packs.
    #[command(subcommand)]
    Fs(flyingshine::Command),
    /// Favorite's FVP engine (星空のメモリア): .bin packs, NVSG pictures,
    /// the .hcb script and its text, and the font patch.
    #[command(subcommand)]
    Fvp(fvp::Command),
    /// The KiriKiri 2 engine (ノーブル☆ワークス): .xp3 packs, TLG pictures,
    /// layered sprites and PSB data.
    #[command(subcommand)]
    Krkr(krkr::Command),
    /// Overflow's first engine (Large PonPon): .DAT packs.
    #[command(subcommand)]
    Lpp(lpp::Command),
    /// Overflow's modular MainSystem engine (妹でいこう！, Summer Radish Vacation!!, マジカル★ユニティー, ＬＯＳＴ−Ｍ): .CMP packs.
    #[command(subcommand, alias = "ms")]
    Mainsystem(mainsystem::Command),
    /// MPEG-1 movies (program streams with MPEG-1 video and Layer II sound).
    #[command(subcommand)]
    Mpeg(mpeg::Command),
    /// GIGA's NeXAS engine (マジこい！): .pac packs.
    #[command(subcommand)]
    Nexas(nexas::Command),
    /// VisualArt's SiglusEngine (星織ユメミライ): pictures, sound, voices, movies,
    /// and the scenes in Scene.pck.
    #[command(subcommand)]
    Siglus(siglus::Command),
    /// TOPCAT's TCD3 engine (果てしなく青い、この空の下で…): .TCD packs.
    #[command(subcommand)]
    Tcd3(tcd3::Command),
    /// The Yeti/Regista engine (CROSS†CHANNEL -Final Complete-): CRIWARE
    /// .cpk packs and Yeti LZSS.
    #[command(subcommand)]
    Yeti(yeti::Command),
}

/// What other programs show as the commands write it.
pub mod views {
    pub use crate::bgi::loose_files as bgi_loose_files;
    pub use crate::fvp::hcb_listing;
    pub use crate::krkr::files::{Sprites as KrkrSprites, is_sprite_table, psb_to_json};
    pub use crate::mainsystem::profile_text;
    pub use crate::nexas::visual::Visuals as NexasVisuals;
    pub use crate::siglus::files::{compose as siglus_with_face, face_of as siglus_face_of};
    pub use crate::tcd3::listing as tcd3_listing;
    pub use crate::yeti::scripts as yeti_scripts;
}

/// The commands and their options, to check calls to [`run`].
pub fn command() -> clap::Command {
    Cli::command()
}

/// Runs a command. The first argument is the program, as in a command line.
pub fn run(args: impl IntoIterator<Item = OsString>) -> ExitCode {
    let cli = match Cli::try_parse_from(args) {
        Ok(cli) => cli,
        Err(e) => {
            let _ = e.print();
            return ExitCode::from(e.exit_code() as u8);
        }
    };
    let result = match cli.engine {
        Engine::Adv2(command) => adv2::run(command),
        Engine::Adv3(command) => adv3::run(command),
        Engine::Advhd(command) => advhd::run(command),
        Engine::Avi(command) => avi::run(command),
        Engine::Bgi(command) => bgi::run(command),
        Engine::Cs2(command) => cs2::run(command),
        Engine::Fs(command) => flyingshine::run(command),
        Engine::Fvp(command) => fvp::run(command),
        Engine::Krkr(command) => krkr::run(command),
        Engine::Lpp(command) => lpp::run(command),
        Engine::Mainsystem(command) => mainsystem::run(command),
        Engine::Mpeg(command) => mpeg::run(command),
        Engine::Nexas(command) => nexas::run(command),
        Engine::Siglus(command) => siglus::run(command),
        Engine::Tcd3(command) => tcd3::run(command),
        Engine::Yeti(command) => yeti::run(command),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}

/// Writes PO catalogs (skipping empty ones), refusing to overwrite
/// existing files unless `force`, and reports how many texts were written.
pub(crate) fn write_catalogs(
    output: &Path,
    catalogs: Vec<(PathBuf, vntools_po::Catalog)>,
    force: bool,
) -> Result<(), String> {
    let catalogs: Vec<_> = catalogs
        .into_iter()
        .filter(|(_, catalog)| !catalog.messages.is_empty())
        .collect();
    if !force {
        let existing: Vec<String> = catalogs
            .iter()
            .filter(|(file, _)| file.exists())
            .map(|(file, _)| file.display().to_string())
            .collect();
        if !existing.is_empty() {
            return Err(format!(
                "{} PO files already exist (first: {}); use --force to overwrite them",
                existing.len(),
                existing[0]
            ));
        }
    }
    fs::create_dir_all(output).map_err(|e| format!("{}: {e}", output.display()))?;
    let mut messages = 0;
    for (file, catalog) in &catalogs {
        fs::write(file, catalog.write()).map_err(|e| format!("{}: {e}", file.display()))?;
        messages += catalog.messages.len();
    }
    println!(
        "exported {messages} texts from {} scripts to {}",
        catalogs.len(),
        output.display()
    );
    Ok(())
}

/// Tells how a translation is: the problems found and, for each script, its
/// name with the texts translated and all of them.
pub(crate) fn report_check(
    scripts: &[(String, usize, usize)],
    issues: &[impl std::fmt::Display],
) -> Result<(), String> {
    progress::problems(issues);
    let started = scripts.iter().filter(|(_, translated, _)| *translated > 0);
    for (name, translated, total) in started.clone() {
        // A program that runs the command has them from `progress::script`.
        if !progress::is_on() {
            let percent = adv2::percent(*translated, *total);
            println!("{name:<20} {translated:>5} / {total:<5} {percent:>3}%");
        }
    }
    for (name, translated, total) in scripts {
        progress::script(name, *translated, *total);
    }
    let translated = scripts.iter().map(|(_, translated, _)| translated).sum();
    let total = scripts.iter().map(|(_, _, total)| total).sum();
    println!(
        "translated {translated} of {total} texts ({}%) in {} scripts",
        adv2::percent(translated, total),
        started.count()
    );
    if issues.is_empty() {
        Ok(())
    } else {
        Err(format!("{} problems found", issues.len()))
    }
}

/// Half the processor cores: leaves the rest of the machine free.
pub(crate) fn default_workers() -> usize {
    std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).max(1))
}

/// Writes a file through `<path>.tmp`, so an interrupted run never leaves
/// half a file under the real name.
pub(crate) fn write_atomic(path: &Path, data: &[u8]) -> Result<(), String> {
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".tmp");
    let temporary = PathBuf::from(temporary);
    let result = fs::write(&temporary, data)
        .and_then(|()| fs::rename(&temporary, path))
        .map_err(|e| format!("{}: {e}", path.display()));
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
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

/// Whether `output` would be written inside `folder` (both must exist, or
/// at least the output's parent).
pub(crate) fn is_inside(output: &Path, folder: &Path) -> bool {
    let parent = output.parent().map(|p| {
        if p.as_os_str().is_empty() {
            Path::new(".")
        } else {
            p
        }
    });
    match (
        folder.canonicalize(),
        parent.and_then(|p| p.canonicalize().ok()),
    ) {
        (Ok(folder), Some(parent)) => parent.starts_with(folder),
        _ => false,
    }
}

/// Refuses to write a pack inside the folder it is made from.
pub(crate) fn check_output(output: &Path, folder: &Path) -> Result<(), String> {
    if is_inside(output, folder) {
        return Err("the output pack cannot be inside the folder being packed".to_owned());
    }
    Ok(())
}

/// The files of a folder and its subfolders, by their path in it (with `/`).
pub(crate) fn files_in(folder: &Path) -> Result<Vec<(String, PathBuf)>, String> {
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
pub(crate) fn is_packable(name: &str) -> bool {
    !name.split('/').any(|part| part.starts_with('_')) && !name.ends_with(".tmp")
}

pub(crate) fn read_file(path: &Path) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
}

pub(crate) fn read_text(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

pub(crate) fn read_charmap(path: Option<&Path>) -> Result<Option<CharMap>, String> {
    path.map(|p| CharMap::parse(&read_text(p)?).map_err(|e| format!("{}: {e}", p.display())))
        .transpose()
}

/// The name of the text file of a pack's member, without folders.
pub(crate) fn text_file(name: &str, extension: &str) -> Result<String, String> {
    if safe_member_path(name).is_none() {
        return Err(format!("{name:?}: not a safe file name"));
    }
    Ok(format!("{}.{extension}", name.replace(['/', '\\'], "_")))
}

/// Encodes 8-bit grey (1 channel), RGB (3) or RGBA (4) pixels as a PNG at
/// zlib `level` (0-9).
pub(crate) fn encode_png(
    width: u32,
    height: u32,
    channels: usize,
    pixels: &[u8],
    level: u8,
) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(match channels {
        1 => png::ColorType::Grayscale,
        3 => png::ColorType::Rgb,
        _ => png::ColorType::Rgba,
    });
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_deflate_compression(png::DeflateCompression::Level(level));
    let mut writer = encoder.write_header().expect("in-memory PNG header");
    writer
        .write_image_data(pixels)
        .expect("pixels match the header");
    writer.finish().expect("in-memory PNG");
    out
}

/// A PNG as RGBA, 8 bits per channel, as Pillow's `convert('RGBA')` gives
/// it: grey spread to RGB, a missing alpha opaque, `tRNS` applied. Returns
/// the width, the height and the pixels.
pub(crate) fn decode_png_rgba(png: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(png));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let mut pixels = vec![0; reader.output_buffer_size().ok_or("PNG too large")?];
    let info = reader.next_frame(&mut pixels).map_err(|e| e.to_string())?;
    pixels.truncate(info.buffer_size());
    let channels = info.color_type.samples();
    let pixels = match channels {
        4 => pixels,
        _ => pixels
            .chunks_exact(channels)
            .flat_map(|p| match p {
                [g] => [*g, *g, *g, 255],
                [g, a] => [*g, *g, *g, *a],
                [r, g, b] => [*r, *g, *b, 255],
                _ => unreachable!("PNG samples are 1 to 4"),
            })
            .collect(),
    };
    Ok((info.width, info.height, pixels))
}

/// JSON with one-space indents, as Python's `json.dumps(indent=1)`.
pub(crate) fn to_json(value: &serde_json::Value) -> String {
    // serde_json indents by two spaces; strings never hold a raw line break,
    // so halving each line's leading spaces is exact.
    let pretty = serde_json::to_string_pretty(value).expect("JSON values always serialize");
    let lines: Vec<String> = pretty
        .lines()
        .map(|line| {
            let body = line.trim_start_matches(' ');
            let indent = (line.len() - body.len()) / 2;
            format!("{}{body}", " ".repeat(indent))
        })
        .collect();
    lines.join("\n")
}

/// Returns `name` if it is a plain file name that is safe to create inside
/// the output folder (no separators, no parent references, no drive).
pub(crate) fn safe_file_name(name: &str) -> Option<&str> {
    let bad = name.is_empty()
        || name == "."
        || name == ".."
        || name.contains(['/', '\\', ':', '\0'])
        || is_windows_device_name(name);
    (!bad).then_some(name)
}

/// Splits a member name with `/` folders (`ADDCHAR/ST_YHK2a.CHR`) into the
/// folders and the file name, if every part is a [`safe_file_name`].
pub(crate) fn safe_member_path(name: &str) -> Option<(Vec<&str>, &str)> {
    let mut parts = name.split('/').map(safe_file_name);
    let file = parts.next_back()??;
    let dirs = parts.collect::<Option<Vec<_>>>()?;
    Some((dirs, file))
}

/// `CON`, `NUL`, `COM1`… (with any extension) cannot be created on Windows.
fn is_windows_device_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::safe_file_name;

    #[test]
    fn rejects_path_traversal() {
        assert_eq!(safe_file_name("start.obj"), Some("start.obj"));
        assert_eq!(safe_file_name("console.obj"), Some("console.obj"));
        for bad in [
            "", ".", "..", "../x", "a/b", "a\\b", "C:x", "x\0", "NUL", "con.txt", "com1.obj",
        ] {
            assert_eq!(safe_file_name(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn member_paths_keep_safe_folders_only() {
        use super::safe_member_path;
        assert_eq!(safe_member_path("a.ogg"), Some((vec![], "a.ogg")));
        assert_eq!(
            safe_member_path("ADDCHAR/ST_YHK2a.CHR"),
            Some((vec!["ADDCHAR"], "ST_YHK2a.CHR"))
        );
        for bad in [
            "",
            "/a",
            "a/",
            "a//b",
            "../a",
            "a/../b",
            "a\\b",
            "C:/a",
            "NUL/a",
            "a/con.txt",
        ] {
            assert_eq!(safe_member_path(bad), None, "{bad:?}");
        }
    }
}
