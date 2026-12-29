//! Favorite's FVP engine (星空のメモリア): `vntools fvp ...`.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};

use clap::Subcommand;
use favorite_fvp::hcb::{self, Hcb, Operand, Sysdesc};
use favorite_fvp::nvsg::{self, Format, Header, Picture};
use favorite_fvp::text::{self, CharMap, Translation};
use favorite_fvp::{Entry, Kind, NewMember, Pack, PackWriter};
use serde_json::{Map, Value, json};

use crate::adv2::percent;
use crate::members::{MemberOptions, Members};
use crate::{progress, read_charmap, read_text, to_json};

/// Written next to extracted members: each file's member name, read back by
/// `pack`. Same file and layout as the Python VNTools, so folders extracted
/// by either tool repack with the other.
const INFO_FILE: &str = "_bininfo.json";

/// Written next to decoded pictures: each PNG's NVSG header, read back by
/// `encode`. Same file and layout as the Python VNTools.
const LOG_FILE: &str = "decode_log.txt";

/// Where `extract --png` writes the pictures; `pack` does not look in it.
const PNG_FOLDER: &str = "_png";

#[derive(Subcommand)]
pub enum Command {
    /// List the members of a .bin pack with what they hold.
    List {
        /// Path to a .bin pack.
        pack: PathBuf,
        /// Only list members whose name contains this text (case-insensitive).
        #[arg(short, long)]
        filter: Option<String>,
    },
    /// Extract members as NNNN_<name> (plus .ogg, .wav… when recognised),
    /// with _bininfo.json (the member names) for `pack`.
    Extract {
        /// Path to a .bin pack.
        pack: PathBuf,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
        #[command(flatten)]
        members: MemberOptions,
        /// Do not add extensions to recognised members.
        #[arg(long)]
        no_ext: bool,
        /// Also write the NVSG pictures as PNG, in <output>/_png, with
        /// decode_log.txt (their headers) for `encode`.
        #[arg(long)]
        png: bool,
    },
    /// Pack the files of a folder into a .bin pack, in the order of their
    /// NNNN_ prefix. Names come from _bininfo.json, or are the file names
    /// without the prefix.
    Pack {
        /// Folder to pack.
        folder: PathBuf,
        /// The .bin pack to write (replaced only once it is complete).
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Decode an NVSG picture to PNG, or every NVSG picture of a folder
    /// (writing decode_log.txt with their headers for `encode`).
    Decode {
        /// An NVSG picture, or a folder of them.
        input: PathBuf,
        /// The PNG to write, or the output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Encode a PNG as an NVSG picture, or every PNG of a folder with the
    /// headers in decode_log.txt.
    Encode {
        /// A PNG, or a folder of them.
        input: PathBuf,
        /// The picture to write, or the output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
        /// For a folder: the log with the headers (default: decode_log.txt
        /// in the input folder).
        #[arg(long)]
        log: Option<PathBuf>,
        /// For one PNG: where the picture is drawn.
        #[arg(long, default_value_t = 0)]
        x: u16,
        #[arg(long, default_value_t = 0)]
        y: u16,
        /// For one PNG: frames, one below the other (format 2).
        #[arg(long, default_value_t = 0)]
        count: u32,
        /// For one PNG: 0 BGR, 1 BGRA, 2 frames, 3 grey, 4 mask; by default
        /// from the PNG and --count.
        #[arg(long)]
        format: Option<u16>,
    },
    /// Write the instructions of an .hcb script as text, with its sysdesc.
    Disasm {
        /// Path to the .hcb script.
        script: PathBuf,
        /// The listing to write.
        #[arg(short, long)]
        output: PathBuf,
        /// Character map of a patched font (`á=ｱ` per line): strings show
        /// the originals of its replacements.
        #[arg(long)]
        charmap: Option<PathBuf>,
    },
    /// Write a copy of a TrueType or OpenType font that draws each
    /// replacement of a character map with its original's glyph (for the
    /// text written with `text apply --charmap`).
    FontPatch {
        /// The font to start from (the game's is M+ 1c,
        /// `fontfix/mplus-1c-regular.ttf`).
        font: PathBuf,
        /// Character map (`á=ｱ` per line, one character each side).
        #[arg(long)]
        charmap: PathBuf,
        /// The font to write.
        #[arg(short, long)]
        output: PathBuf,
        /// New family name, so the font does not clash with the installed
        /// one (the script names its font in a string, which then needs the
        /// same translation).
        #[arg(long)]
        name: Option<String>,
    },
    /// Export an .hcb script's text for translation, check or apply a
    /// translation, or import the text files of the Python VNTools.
    #[command(subcommand)]
    Text(TextCommand),
}

#[derive(Subcommand)]
pub enum TextCommand {
    /// Write a PO file with every non-empty string of the script, ready
    /// for translation.
    Export {
        /// Path to the .hcb script.
        script: PathBuf,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
        /// Language code for the PO header (e.g. es, en, pt_BR).
        #[arg(short, long, default_value = "")]
        lang: String,
        /// Character map of a patched font (`á=ｱ` per line): the script's
        /// replacements are exported as their originals.
        #[arg(long)]
        charmap: Option<PathBuf>,
        /// Overwrite a PO file that already exists.
        #[arg(long)]
        force: bool,
    },
    /// Turn the text files of the Python VNTools (ID|0xADDRESS|TEXT) into a
    /// PO file, keyed by the addresses of the original script.
    ImportTxt {
        /// Path to the original .hcb script the text files were made from.
        script: PathBuf,
        /// One or more text files, or folders with them (several: their lines
        /// in order, a later line for the same address winning).
        #[arg(required = true)]
        txt: Vec<PathBuf>,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
        /// Language code for the PO header (e.g. es, en, pt_BR).
        #[arg(short, long, default_value = "")]
        lang: String,
        /// Character map of a patched font, as for `export`.
        #[arg(long)]
        charmap: Option<PathBuf>,
        /// Overwrite a PO file that already exists.
        #[arg(long)]
        force: bool,
    },
    /// Check a folder of translated PO files against the script: stale or
    /// unknown entries, text Shift-JIS cannot hold, texts cut to fit, and
    /// progress.
    Check {
        /// Path to the .hcb script.
        script: PathBuf,
        /// Folder with the translated PO files.
        translation: PathBuf,
        /// Character map of a patched font (`á=ｱ` per line).
        #[arg(long)]
        charmap: Option<PathBuf>,
        /// Keep every string at its original size (padded with spaces or
        /// cut), so no code moves.
        #[arg(long)]
        fixed: bool,
    },
    /// Write a copy of the script with the translations applied, moving
    /// jumps and calls after strings that changed size. Strings whose
    /// translation has a problem keep the original (see `check`).
    Apply {
        /// Path to the .hcb script.
        script: PathBuf,
        /// Folder with the translated PO files.
        translation: PathBuf,
        /// The .hcb to write (may be the input; replaced only once it is
        /// complete).
        #[arg(short, long)]
        output: PathBuf,
        /// Character map of a patched font (`á=ｱ` per line).
        #[arg(long)]
        charmap: Option<PathBuf>,
        /// Keep every string at its original size (padded with spaces or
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
            members,
            no_ext,
            png,
        } => extract(&pack, &output, &members.read()?, !no_ext, png),
        Command::Pack { folder, output } => pack(&folder, &output),
        Command::Decode { input, output } => {
            if input.is_dir() {
                decode_folder(&input, &output)
            } else {
                let header = decode_file(&input, &output)?;
                println!(
                    "{} -> {}: {}",
                    input.display(),
                    output.display(),
                    describe(&header)
                );
                Ok(())
            }
        }
        Command::Encode {
            input,
            output,
            log,
            x,
            y,
            count,
            format,
        } => {
            if input.is_dir() {
                let log = log.unwrap_or_else(|| input.join(LOG_FILE));
                encode_folder(&input, &output, &log)
            } else {
                let format = format
                    .map(|code| Format::from_code(code).ok_or(format!("unknown format {code}")))
                    .transpose()?;
                let values = LogValues {
                    x,
                    y,
                    image_count: count,
                    format,
                    unknown: [0; 4],
                };
                let header = encode_file(&input, &output, &values)?;
                println!(
                    "{} -> {}: {}",
                    input.display(),
                    output.display(),
                    describe(&header)
                );
                Ok(())
            }
        }
        Command::Disasm {
            script,
            output,
            charmap,
        } => disasm(&script, &output, charmap.as_deref()),
        Command::FontPatch {
            font,
            charmap,
            output,
            name,
        } => font_patch(&font, &charmap, &output, name.as_deref()),
        Command::Text(TextCommand::Export {
            script,
            output,
            lang,
            charmap,
            force,
        }) => text_export(&script, &output, &lang, charmap.as_deref(), force),
        Command::Text(TextCommand::ImportTxt {
            script,
            txt,
            output,
            lang,
            charmap,
            force,
        }) => text_import_txt(&script, &txt, &output, &lang, charmap.as_deref(), force),
        Command::Text(TextCommand::Check {
            script,
            translation,
            charmap,
            fixed,
        }) => text_check(&script, &translation, charmap.as_deref(), fixed),
        Command::Text(TextCommand::Apply {
            script,
            translation,
            output,
            charmap,
            fixed,
        }) => text_apply(&script, &translation, &output, charmap.as_deref(), fixed),
    }
}

fn open(path: &Path) -> Result<Pack<std::io::BufReader<File>>, String> {
    Pack::open(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn matches(entry: &Entry, filter: Option<&str>) -> bool {
    filter.is_none_or(|f| entry.name.to_lowercase().contains(&f.to_lowercase()))
}

fn list(path: &Path, filter: Option<&str>) -> Result<(), String> {
    let mut pack = open(path)?;
    let entries = pack.entries().to_vec();
    println!("{}: {} members", path.display(), entries.len());
    let mut total = 0;
    for (index, entry) in entries.iter().enumerate() {
        if !matches(entry, filter) {
            continue;
        }
        let head = pack.read_prefix(entry, 4).map_err(|e| e.to_string())?;
        let kind = Kind::detect(&head).map_or("", Kind::name);
        println!("{index:04} {:>10}  {kind:<5} {}", entry.size, entry.name);
        total += entry.size;
    }
    println!("total: {total} bytes");
    Ok(())
}

/// The file name a member is extracted to: its table index, its name with
/// the characters Windows forbids replaced, and an extension if asked.
fn output_name(index: usize, entry: &Entry, data: &[u8], extension: bool) -> String {
    let name: String = entry
        .name
        .chars()
        .map(|c| {
            if matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c < ' ' {
                '_'
            } else {
                c
            }
        })
        .collect();
    let ext = match Kind::detect(data) {
        Some(kind) if extension => kind.extension(),
        _ => "",
    };
    format!("{index:04}_{name}{ext}")
}

/// The `names` map of `_bininfo.json` (file name → member name), if any.
fn read_names(folder: &Path) -> Map<String, Value> {
    fs::read_to_string(folder.join(INFO_FILE))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|value| value.get("names")?.as_object().cloned())
        .unwrap_or_default()
}

fn extract(
    path: &Path,
    output: &Path,
    members: &Members,
    extension: bool,
    png: bool,
) -> Result<(), String> {
    let mut pack = open(path)?;
    let entries = pack.entries().to_vec();
    fs::create_dir_all(output).map_err(|e| format!("{}: {e}", output.display()))?;
    // Members extracted before into the same folder keep their names.
    let mut names = read_names(output);
    let png_folder = output.join(PNG_FOLDER);
    // As the names, the headers of the pictures of before are kept.
    let log_path = png_folder.join(LOG_FILE);
    let mut log = BTreeMap::new();
    if png {
        fs::create_dir_all(&png_folder).map_err(|e| format!("{}: {e}", png_folder.display()))?;
        for line in fs::read_to_string(&log_path).unwrap_or_default().lines() {
            if let Some((name, _)) = parse_log_line(line) {
                log.insert(name, line.to_owned());
            }
        }
    }
    let (mut count, mut errors) = (0, 0);
    for (index, entry) in entries.iter().enumerate() {
        progress::report(index, entries.len());
        if !members.has(&entry.name) {
            continue;
        }
        let data = pack.read(entry).map_err(|e| e.to_string())?;
        let file = output_name(index, entry, &data, extension);
        let target = output.join(&file);
        fs::write(&target, &data).map_err(|e| format!("{}: {e}", target.display()))?;
        if png && nvsg::is_nvsg(&data) {
            let png_name = format!("{file}.png");
            match decode_data(&data, &target, &png_folder.join(&png_name)) {
                Ok(header) => {
                    log.insert(png_name.clone(), log_line(&png_name, &header));
                }
                Err(e) => {
                    eprintln!("error: {e}");
                    errors += 1;
                }
            }
        }
        names.insert(file, json!(entry.name));
        count += 1;
    }
    let info_path = output.join(INFO_FILE);
    fs::write(&info_path, to_json(&json!({ "names": names })))
        .map_err(|e| format!("{}: {e}", info_path.display()))?;
    if png {
        let lines: Vec<String> = log.into_values().collect();
        fs::write(&log_path, lines.join("\n"))
            .map_err(|e| format!("{}: {e}", log_path.display()))?;
    }
    println!(
        "extracted {count} of {} members to {}",
        entries.len(),
        output.display()
    );
    match errors {
        0 => Ok(()),
        n => Err(format!("{n} pictures could not be decoded")),
    }
}

/// Splits `NNNN_rest` (four or more digits) into the number and the rest.
fn split_prefix(file: &str) -> Option<(u64, &str)> {
    let (digits, rest) = file.split_once('_')?;
    if digits.len() < 4 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((digits.parse().ok()?, rest))
}

fn pack(folder: &Path, output: &Path) -> Result<(), String> {
    let names = read_names(folder);
    let mut files = Vec::new();
    let read = fs::read_dir(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    for item in read {
        let item = item.map_err(|e| format!("{}: {e}", folder.display()))?;
        let path = item.path();
        if !item.file_type().map_err(|e| e.to_string())?.is_file() {
            continue;
        }
        let file = item
            .file_name()
            .into_string()
            .map_err(|_| format!("{}: name is not Unicode", path.display()))?;
        if file != INFO_FILE {
            files.push((file, path));
        }
    }
    if files.is_empty() {
        return Err(format!("{}: no files to pack", folder.display()));
    }
    // Prefixed files first, by number, then the others by name.
    files.sort_by(|(a, _), (b, _)| {
        let key = |f: &str| match split_prefix(f) {
            Some((n, _)) => (0, n),
            None => (1, 0),
        };
        key(a).cmp(&key(b)).then_with(|| a.cmp(b))
    });

    let mut members = Vec::new();
    for (file, path) in &files {
        let name = match names.get(file).and_then(Value::as_str) {
            Some(name) => name.to_owned(),
            None => split_prefix(file)
                .map_or(file.as_str(), |(_, rest)| rest)
                .to_owned(),
        };
        let size = fs::metadata(path)
            .map_err(|e| format!("{}: {e}", path.display()))?
            .len();
        members.push(NewMember { name, size });
    }

    let mut temporary = output.as_os_str().to_owned();
    temporary.push(".tmp");
    let temporary = PathBuf::from(temporary);
    let result = (|| {
        let out = File::create(&temporary).map_err(|e| format!("{}: {e}", temporary.display()))?;
        let mut writer =
            PackWriter::new(BufWriter::new(out), members).map_err(|e| e.to_string())?;
        for (file, path) in &files {
            let data = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
            writer
                .write_member(&data)
                .map_err(|e| format!("{file}: {e}"))?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_files_come_from_folders_too() {
        let folder = std::env::temp_dir().join(format!("vntools-fvp-txt-{}", std::process::id()));
        fs::create_dir_all(folder.join("empty")).unwrap();
        for name in ["b.txt", "a.TXT", "c.po"] {
            fs::write(folder.join(name), "").unwrap();
        }
        let one = folder.join("c.po");
        let files = txt_files(&[one.clone(), folder.clone()]);
        let none = txt_files(&[folder.join("empty")]);
        fs::remove_dir_all(&folder).unwrap();
        let all = [one, folder.join("a.TXT"), folder.join("b.txt")];
        assert_eq!(files.unwrap(), all);
        assert!(none.is_err());
    }

    #[test]
    fn prefixes() {
        assert_eq!(split_prefix("0012_BG001_000"), Some((12, "BG001_000")));
        assert_eq!(split_prefix("12345_a.ogg"), Some((12345, "a.ogg")));
        assert_eq!(split_prefix("012_a"), None);
        assert_eq!(split_prefix("BG001_000"), None);
        let entry = Entry {
            name: "a/b:c".to_owned(),
            name_offset: 0,
            offset: 0,
            size: 0,
        };
        assert_eq!(output_name(3, &entry, b"OggS", true), "0003_a_b_c.ogg");
        assert_eq!(output_name(3, &entry, b"OggS", false), "0003_a_b_c");
        assert_eq!(output_name(3, &entry, b"hzc1", true), "0003_a_b_c");
    }
}

fn describe(h: &Header) -> String {
    format!(
        "{}x{} format {} at ({}, {}), image_count {}",
        h.width,
        h.height,
        h.format.code(),
        h.x,
        h.y,
        h.image_count
    )
}

/// Decodes one picture to a PNG, warning about damaged data.
fn decode_file(input: &Path, output: &Path) -> Result<Header, String> {
    let data = fs::read(input).map_err(|e| format!("{}: {e}", input.display()))?;
    decode_data(&data, input, output)
}

/// Decodes the picture that `input` has.
fn decode_data(data: &[u8], input: &Path, output: &Path) -> Result<Header, String> {
    let (picture, damage) =
        nvsg::decode_lenient(data).map_err(|e| format!("{}: {e}", input.display()))?;
    if let Some(damage) = damage {
        eprintln!("warning: {}: {damage}", input.display());
    }
    write_png(output, &picture)?;
    Ok(picture.header)
}

fn write_png(path: &Path, picture: &Picture) -> Result<(), String> {
    let h = &picture.header;
    let file = File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let height = u32::try_from(h.total_height()).map_err(|_| "picture too tall".to_owned())?;
    let mut encoder = png::Encoder::new(BufWriter::new(file), u32::from(h.width), height);
    encoder.set_color(match h.format.channels() {
        1 => png::ColorType::Grayscale,
        3 => png::ColorType::Rgb,
        _ => png::ColorType::Rgba,
    });
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer
        .write_image_data(&picture.to_png_pixels())
        .map_err(|e| format!("{}: {e}", path.display()))?;
    writer.finish().map_err(|e| e.to_string())
}

/// A line of decode_log.txt, as the Python tool writes it.
fn log_line(png_name: &str, h: &Header) -> String {
    format!(
        "{png_name} x={} y={} image_count={} width={} height={} format={} unk1={} unk2={} unk3={} unk4={}",
        h.x,
        h.y,
        h.image_count,
        h.width,
        h.height,
        h.format.code(),
        h.unknown1,
        h.unknown2,
        h.unknown3,
        h.unknown4
    )
}

/// The header values `encode` takes from a log line or the options.
#[derive(Clone, Debug, PartialEq, Eq)]
struct LogValues {
    x: u16,
    y: u16,
    image_count: u32,
    format: Option<Format>,
    unknown: [u32; 4],
}

/// Splits a log line into the PNG name and its values. The name ends at
/// the first ` x=<number>`, so names may hold spaces.
fn parse_log_line(line: &str) -> Option<(String, LogValues)> {
    let line = line.trim_end();
    let mut start = None;
    for (i, _) in line.match_indices("x=") {
        let before = line[..i].chars().next_back();
        let after = line[i + 2..].trim_start_matches('-');
        if before.is_some_and(char::is_whitespace)
            && after.starts_with(|c: char| c.is_ascii_digit())
        {
            start = Some(i);
            break;
        }
    }
    let start = start?;
    let name = line[..start].trim_end();
    let mut fields = std::collections::HashMap::new();
    for pair in line[start..].split_whitespace() {
        let (key, value) = pair.split_once('=')?;
        fields.insert(key, value.parse::<i64>().ok()?);
    }
    let get = |key: &str| fields.get(key).copied();
    let format = match get("format") {
        Some(code) => Some(Format::from_code(u16::try_from(code).ok()?)?),
        None => None,
    };
    let unknown = ["unk1", "unk2", "unk3", "unk4"].map(|k| get(k).unwrap_or(0) as u32);
    if name.is_empty() {
        return None;
    }
    Some((
        name.to_owned(),
        LogValues {
            x: u16::try_from(get("x")?).ok()?,
            y: u16::try_from(get("y")?).ok()?,
            image_count: u32::try_from(get("image_count").unwrap_or(1)).ok()?,
            format,
            unknown,
        },
    ))
}

fn decode_folder(input: &Path, output: &Path) -> Result<(), String> {
    fs::create_dir_all(output).map_err(|e| format!("{}: {e}", output.display()))?;
    let mut files = Vec::new();
    for item in fs::read_dir(input).map_err(|e| format!("{}: {e}", input.display()))? {
        let item = item.map_err(|e| e.to_string())?;
        let name = item.file_name().to_string_lossy().into_owned();
        let skip = name == LOG_FILE || (name.starts_with('_') && name.ends_with(".json"));
        if item.file_type().map_err(|e| e.to_string())?.is_file() && !skip {
            files.push((name, item.path()));
        }
    }
    files.sort();
    let mut log = Vec::new();
    let mut errors = 0;
    for (i, (name, path)) in files.iter().enumerate() {
        progress::report(i, files.len());
        // The whole name: the Python tool drops what follows the last dot,
        // which turns graph\x1.0 … x1.8 into a single x1.png.
        let png_name = format!("{name}.png");
        match decode_file(path, &output.join(&png_name)) {
            Ok(header) => log.push(log_line(&png_name, &header)),
            Err(e) => {
                eprintln!("error: {e}");
                errors += 1;
            }
        }
    }
    let log_path = output.join(LOG_FILE);
    fs::write(&log_path, log.join("\n")).map_err(|e| format!("{}: {e}", log_path.display()))?;
    println!(
        "decoded {} pictures to {} ({errors} not pictures or unreadable); headers in {LOG_FILE}",
        log.len(),
        output.display()
    );
    Ok(())
}

/// Reads a PNG as 8-bit pixels: `(width, height, channels, pixels)`.
fn read_png(path: &Path) -> Result<(u32, u32, usize, Vec<u8>), String> {
    let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder
        .read_info()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let size = reader
        .output_buffer_size()
        .ok_or_else(|| format!("{}: picture too large", path.display()))?;
    let mut pixels = vec![0; size];
    let info = reader
        .next_frame(&mut pixels)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    pixels.truncate(info.buffer_size());
    let channels = info.color_type.samples();
    Ok((info.width, info.height, channels, pixels))
}

/// Converts 8-bit pixels between grey, grey with alpha, RGB and RGBA, as
/// Pillow's `convert` does (grey from colour by ITU-R 601-2 luma).
fn convert_channels(pixels: &[u8], from: usize, to: usize) -> Vec<u8> {
    if from == to {
        return pixels.to_vec();
    }
    let count = pixels.len() / from;
    let mut out = Vec::with_capacity(count * to);
    for px in pixels.chunks_exact(from) {
        let (rgb, alpha) = match from {
            1 => ([px[0]; 3], 255),
            2 => ([px[0]; 3], px[1]),
            3 => ([px[0], px[1], px[2]], 255),
            _ => ([px[0], px[1], px[2]], px[3]),
        };
        match to {
            1 => {
                let [r, g, b] = rgb.map(u32::from);
                out.push(((r * 19595 + g * 38470 + b * 7471 + 0x8000) >> 16) as u8);
            }
            3 => out.extend_from_slice(&rgb),
            _ => {
                out.extend_from_slice(&rgb);
                out.push(alpha);
            }
        }
    }
    out
}

/// Encodes one PNG with the given header values; the size comes from the
/// PNG (divided by the frames for format 2).
fn encode_file(input: &Path, output: &Path, values: &LogValues) -> Result<Header, String> {
    let (width, height, channels, pixels) = read_png(input)?;
    let frames = values.image_count.max(1);
    let format = values.format.unwrap_or(if frames > 1 {
        Format::Frames
    } else {
        match channels {
            1 | 2 => Format::Gray,
            4 => Format::Bgra,
            _ => Format::Bgr,
        }
    });
    if height % frames != 0 {
        return Err(format!(
            "{}: the height ({height}) is not a multiple of the frame count ({frames})",
            input.display()
        ));
    }
    let too_large = || format!("{}: picture larger than 65535 pixels", input.display());
    let mut header = Header::new(
        format,
        u16::try_from(width).map_err(|_| too_large())?,
        u16::try_from(height / frames).map_err(|_| too_large())?,
        values.x,
        values.y,
        values.image_count,
    );
    [header.unknown1, header.unknown2] = [values.unknown[0] as u16, values.unknown[1] as u16];
    [header.unknown3, header.unknown4] = [values.unknown[2], values.unknown[3]];
    let pixels = convert_channels(&pixels, channels, format.channels());
    let picture = Picture::from_png_pixels(header, pixels)
        .map_err(|e| format!("{}: {e}", input.display()))?;
    let data = nvsg::encode(&picture).map_err(|e| format!("{}: {e}", input.display()))?;
    fs::write(output, data).map_err(|e| format!("{}: {e}", output.display()))?;
    Ok(header)
}

fn encode_folder(input: &Path, output: &Path, log: &Path) -> Result<(), String> {
    let text = fs::read_to_string(log).map_err(|e| format!("{}: {e}", log.display()))?;
    let entries: std::collections::HashMap<String, LogValues> =
        text.lines().filter_map(parse_log_line).collect();
    if entries.is_empty() {
        return Err(format!("{}: the log is empty or invalid", log.display()));
    }
    fs::create_dir_all(output).map_err(|e| format!("{}: {e}", output.display()))?;
    let mut files = Vec::new();
    for item in fs::read_dir(input).map_err(|e| format!("{}: {e}", input.display()))? {
        let item = item.map_err(|e| e.to_string())?;
        let name = item.file_name().to_string_lossy().into_owned();
        if name.ends_with(".png") && item.file_type().map_err(|e| e.to_string())?.is_file() {
            files.push((name, item.path()));
        }
    }
    files.sort();
    let mut done = 0;
    for (name, path) in &files {
        let Some(values) = entries.get(name) else {
            eprintln!("warning: no log entry for {name}");
            continue;
        };
        let stem = &name[..name.len() - 4];
        encode_file(path, &output.join(stem), values)?;
        done += 1;
    }
    println!(
        "encoded {done} of {} PNG files to {}",
        files.len(),
        output.display()
    );
    Ok(())
}

#[cfg(test)]
mod picture_tests {
    use super::*;

    #[test]
    fn log_lines_round_trip() {
        let mut h = Header::new(Format::Frames, 640, 480, 12, 34, 6);
        h.unknown3 = 9;
        let line = log_line("0003_my pic.png", &h);
        assert_eq!(
            line,
            "0003_my pic.png x=12 y=34 image_count=6 width=640 height=480 format=2 unk1=0 unk2=0 unk3=9 unk4=0"
        );
        let (name, values) = parse_log_line(&line).unwrap();
        assert_eq!(name, "0003_my pic.png");
        assert_eq!(
            values,
            LogValues {
                x: 12,
                y: 34,
                image_count: 6,
                format: Some(Format::Frames),
                unknown: [0, 0, 9, 0],
            }
        );
        // Older logs without format or unknowns.
        let (_, values) = parse_log_line("a.png x=1 y=2").unwrap();
        assert_eq!((values.image_count, values.format), (1, None));
        assert!(parse_log_line("a.png").is_none());
        assert!(parse_log_line(" x=1 y=2").is_none());
    }

    #[test]
    fn channel_conversion() {
        assert_eq!(convert_channels(&[10, 20], 2, 4), [10, 10, 10, 20]);
        assert_eq!(convert_channels(&[1, 2, 3, 4], 4, 3), [1, 2, 3]);
        assert_eq!(convert_channels(&[255, 255, 255], 3, 1), [255]);
        assert_eq!(convert_channels(&[255, 0, 0], 3, 1), [76]);
        assert_eq!(convert_channels(&[7], 1, 3), [7, 7, 7]);
    }
}

fn read_script(path: &Path) -> Result<Hcb, String> {
    let data = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Hcb::parse(&data).map_err(|e| format!("{}: {e}", path.display()))
}

/// A string operand as the Python VNTools lists it: the whole payload
/// without its final NULs, `\\`, `"`, `\n` and `\r` escaped.
fn quoted(payload: &[u8], charmap: Option<&CharMap>) -> String {
    let end = payload.iter().rposition(|&b| b != 0).map_or(0, |i| i + 1);
    let text = encoding_rs::SHIFT_JIS
        .decode_without_bom_handling(&payload[..end])
        .0;
    let text = match charmap {
        Some(map) => map.reverse(&text),
        None => text.into_owned(),
    };
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The listing of a `.hcb` script.
pub fn hcb_listing(data: &[u8]) -> Result<String, String> {
    Ok(listing(&Hcb::parse(data).map_err(|e| e.to_string())?, None))
}

/// The listing of the Python VNTools' `hcb-decode` (functions numbered in
/// order, `label_xxxxxxxx` for other jump targets, `[STR_nnnn]` after each
/// string), with syscall names and the sysdesc at the top.
fn listing(hcb: &Hcb, charmap: Option<&CharMap>) -> String {
    use std::collections::{BTreeSet, HashMap};
    use std::fmt::Write as _;

    let sysdesc = Sysdesc::parse(&hcb.sysdesc).ok();
    let functions: HashMap<u32, usize> = hcb
        .instrs
        .iter()
        .filter(|i| i.opcode == hcb::OP_INITSTACK)
        .enumerate()
        .map(|(n, i)| (i.addr, n))
        .collect();
    let labels: BTreeSet<u32> = hcb
        .instrs
        .iter()
        .filter_map(|i| i.jump_target())
        .filter(|t| !functions.contains_key(t) && hcb.index_at(*t).is_some())
        .collect();
    let target = |t: u32| match functions.get(&t) {
        Some(n) => format!("FUNCTION_{n}"),
        None if labels.contains(&t) => format!("label_{t:08x}"),
        None => format!("0x{t:08X}"),
    };

    let mut out = String::new();
    match &sysdesc {
        Some(s) => {
            let _ = writeln!(out, "# TITLE: {}", s.title);
            let _ = writeln!(
                out,
                "# ENTRY_POINT: {} (0x{:08X})",
                target(s.entry_point),
                s.entry_point
            );
            let _ = writeln!(
                out,
                "# GLOBALS: {} + {}, GAME_MODE: {}",
                s.non_volatile_globals, s.volatile_globals, s.game_mode
            );
            for (n, call) in s.syscalls.iter().enumerate() {
                let _ = writeln!(out, "# SYSCALL {n}: {} ({} args)", call.name, call.args);
            }
            for (n, call) in s.custom_syscalls.iter().enumerate() {
                let _ = writeln!(
                    out,
                    "# CUSTOM SYSCALL {n}: {} ({} args)",
                    call.name, call.args
                );
            }
        }
        None => out.push_str("# sysdesc not readable\n"),
    }
    out.push('\n');

    let mut strings = 0usize;
    for instr in &hcb.instrs {
        if let Some(n) = functions.get(&instr.addr) {
            if *n > 0 {
                out.push('\n');
            }
            let _ = writeln!(out, "# ===== FUNCTION {n} =====");
        }
        if labels.contains(&instr.addr) {
            let _ = writeln!(out, "label_{:08x}:", instr.addr);
        }
        let Some(name) = instr.name() else {
            let _ = writeln!(out, "  ; raw byte 0x{:02X}", instr.opcode);
            continue;
        };
        let _ = match &instr.operand {
            Operand::None | Operand::Raw => writeln!(out, "  {name}"),
            Operand::X32(v) if instr.opcode == hcb::OP_PUSHFLOAT => {
                writeln!(out, "  {name} {:?}", f32::from_bits(*v) as f64)
            }
            Operand::X32(v) => writeln!(out, "  {name} {}", target(*v)),
            Operand::I16(v) if instr.opcode == hcb::OP_SYSCALL => {
                let call = sysdesc
                    .as_ref()
                    .and_then(|s| s.syscalls.get(*v as u16 as usize));
                match call {
                    Some(c) => writeln!(out, "  {name} {}", c.name),
                    None => writeln!(out, "  {name} {v}"),
                }
            }
            Operand::I32(v) => writeln!(out, "  {name} {v}"),
            Operand::I16(v) => writeln!(out, "  {name} {v}"),
            Operand::I8(v) => writeln!(out, "  {name} {v}"),
            Operand::I8I8(a, b) => writeln!(out, "  {name} {a}, {b}"),
            Operand::String(s) => {
                strings += 1;
                writeln!(
                    out,
                    "  {name} {}  ; [STR_{:04}]",
                    quoted(s, charmap),
                    strings - 1
                )
            }
        };
    }
    out
}

fn disasm(path: &Path, output: &Path, charmap: Option<&Path>) -> Result<(), String> {
    let hcb = read_script(path)?;
    let charmap = read_charmap(charmap)?;
    let text = listing(&hcb, charmap.as_ref());
    fs::write(output, text).map_err(|e| format!("{}: {e}", output.display()))?;
    let count = |op: u8| hcb.instrs.iter().filter(|i| i.opcode == op).count();
    println!(
        "{} -> {}: {} instructions, {} functions, {} strings, {} raw bytes",
        path.display(),
        output.display(),
        hcb.instrs.len(),
        count(hcb::OP_INITSTACK),
        count(hcb::OP_PUSHSTRING),
        hcb.instrs.iter().filter(|i| i.name().is_none()).count()
    );
    Ok(())
}

/// The file name the script is keyed by.
fn script_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

fn text_export(
    path: &Path,
    output: &Path,
    lang: &str,
    charmap: Option<&Path>,
    force: bool,
) -> Result<(), String> {
    let hcb = read_script(path)?;
    let charmap = read_charmap(charmap)?;
    let name = script_name(path);
    let file = output.join(format!("{}.po", text::script_key(&name)));
    let catalog = text::export(&name, &hcb, lang, charmap.as_ref());
    crate::write_catalogs(output, vec![(file, catalog)], force)
}

/// The text files of `paths`, with those of the folders by name.
fn txt_files(paths: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    for path in paths {
        if !path.is_dir() {
            files.push(path.clone());
            continue;
        }
        let error = |e: std::io::Error| format!("{}: {e}", path.display());
        let items = fs::read_dir(path).map_err(error)?;
        let items = items.map(|item| Ok(item.map_err(error)?.path()));
        let mut found = items.collect::<Result<Vec<PathBuf>, String>>()?;
        found.retain(|file| {
            file.is_file()
                && file
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("txt"))
        });
        if found.is_empty() {
            return Err(format!("{}: no text files", path.display()));
        }
        found.sort();
        files.extend(found);
    }
    Ok(files)
}

fn text_import_txt(
    path: &Path,
    txt: &[PathBuf],
    output: &Path,
    lang: &str,
    charmap: Option<&Path>,
    force: bool,
) -> Result<(), String> {
    let hcb = read_script(path)?;
    let charmap = read_charmap(charmap)?;
    let mut texts = std::collections::BTreeMap::new();
    for file in &txt_files(txt)? {
        let (found, warnings) = text::read_txt(&read_text(file)?);
        for w in warnings {
            eprintln!("{}: {w}", file.display());
        }
        texts.extend(found);
    }
    let name = script_name(path);
    let mut catalog = text::export(&name, &hcb, lang, charmap.as_ref());
    for w in text::fill_from_txt(&mut catalog, &hcb, &texts) {
        eprintln!("warning: {w}");
    }
    let translated = catalog
        .messages
        .iter()
        .filter(|m| m.is_translated())
        .count();
    let file = output.join(format!("{}.po", text::script_key(&name)));
    crate::write_catalogs(output, vec![(file, catalog)], force)?;
    println!(
        "{} lines read, {translated} differ from the script and were imported",
        texts.len()
    );
    Ok(())
}

/// Loads the translation and applies it to the script, reporting issues
/// and progress. Returns the translated script and the number of issues.
fn translate(
    path: &Path,
    hcb: &Hcb,
    dir: &Path,
    charmap: Option<&Path>,
    fixed: bool,
) -> Result<(Hcb, usize), String> {
    let charmap = read_charmap(charmap)?;
    let (translation, mut issues) =
        Translation::load_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let name = script_name(path);
    issues.extend(translation.unknown_scripts([name.as_str()]));
    let (out, p, found) = translation.apply(&name, hcb, charmap.as_ref(), fixed);
    issues.extend(found);
    progress::problems(&issues);
    progress::script(&name, p.translated, p.total);
    println!(
        "translated {} of {} texts ({}%): {} grew, {} shrank, {} cut, {} padded, {} with mapped characters",
        p.translated,
        p.total,
        percent(p.translated, p.total),
        p.grew,
        p.shrank,
        p.cut,
        p.padded,
        p.replaced
    );
    Ok((out, issues.len()))
}

fn text_check(path: &Path, dir: &Path, charmap: Option<&Path>, fixed: bool) -> Result<(), String> {
    let hcb = read_script(path)?;
    let (out, issues) = translate(path, &hcb, dir, charmap, fixed)?;
    out.to_bytes().map_err(|e| e.to_string())?;
    if issues == 0 {
        Ok(())
    } else {
        Err(format!("{issues} problems found"))
    }
}

fn text_apply(
    path: &Path,
    dir: &Path,
    output: &Path,
    charmap: Option<&Path>,
    fixed: bool,
) -> Result<(), String> {
    let hcb = read_script(path)?;
    let (out, issues) = translate(path, &hcb, dir, charmap, fixed)?;
    let (data, relocation) = out.to_bytes().map_err(|e| e.to_string())?;
    // Written next to the output, then renamed: the output may be the input.
    let tmp = output.with_extension("hcb.tmp");
    fs::write(&tmp, &data).map_err(|e| format!("{}: {e}", tmp.display()))?;
    fs::rename(&tmp, output).map_err(|e| format!("{}: {e}", output.display()))?;
    println!(
        "wrote {} ({} bytes, was {}); relocated {} jumps, {} function pointers{}{}",
        output.display(),
        data.len(),
        hcb.code_end() as usize + hcb.sysdesc.len(),
        relocation.jumps,
        relocation.function_pointers,
        if relocation.entry_point {
            ", the entry point"
        } else {
            ""
        },
        if issues > 0 {
            format!("; {issues} problems (see above)")
        } else {
            String::new()
        }
    );
    Ok(())
}

fn font_patch(
    font: &Path,
    charmap: &Path,
    output: &Path,
    name: Option<&str>,
) -> Result<(), String> {
    let data = fs::read(font).map_err(|e| format!("{}: {e}", font.display()))?;
    let map = read_charmap(Some(charmap))?.unwrap_or_default();
    let (patched, changes) = favorite_fvp::font::patch(&data, &map, name)
        .map_err(|e| format!("{}: {e}", font.display()))?;
    fs::write(output, patched).map_err(|e| format!("{}: {e}", output.display()))?;
    for c in &changes {
        println!(
            "  {} (U+{:04X}) -> {} [glyph {}]",
            c.replacement, c.replacement as u32, c.original, c.glyph
        );
    }
    println!("wrote {} ({} characters)", output.display(), changes.len());
    if let Some(name) = name {
        println!("  family: {name}");
    }
    Ok(())
}
