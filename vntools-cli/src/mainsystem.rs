//! Overflow MainSystem engine (妹でいこう！) commands: `vntools mainsystem ...`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use clap::Subcommand;
use overflow_mainsystem::graphic::{SeqOp, decode_alp, decode_texb, parse_anim};
use overflow_mainsystem::text::{self, Translation};
use overflow_mainsystem::{Bgd, Cgd, Chr, Cmap, Entry, Image, Manp, Pack, Script};
use vntools_po::Catalog;

use crate::safe_file_name;

#[derive(Subcommand)]
pub enum Command {
    /// Show the index offset and a per-extension summary of a pack.
    Info {
        /// Path to a .CMP pack.
        pack: PathBuf,
    },
    /// List the members of a pack.
    List {
        /// Path to a .CMP pack.
        pack: PathBuf,
        /// Only list members whose name contains this text (case-insensitive).
        #[arg(short, long)]
        filter: Option<String>,
    },
    /// Extract members of a pack into a folder, unpacked, or converted.
    Extract {
        /// Path to a .CMP pack.
        pack: PathBuf,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
        /// Only extract members whose name contains this text (case-insensitive).
        #[arg(short, long)]
        filter: Option<String>,
        /// Convert pictures (.BGD, .CGD, .CHR, .TEXB, .ALP, .MANP, .CMAP) to
        /// PNG, with the mouth frames of .CGD/.CHR and a text listing of each
        /// .MANP's animation; other members are written unpacked.
        #[arg(short, long)]
        convert: bool,
    },
    /// Disassemble compiled scripts (.scr files, or every script in
    /// SCRIPT.cmp).
    Disasm {
        /// .scr files, or a .CMP pack.
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// Write one <name>.txt per script into this folder instead of
        /// printing to the terminal.
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Export the scripts' text for translation, or check a translation.
    #[command(subcommand)]
    Text(TextCommand),
}

#[derive(Subcommand)]
pub enum TextCommand {
    /// Write one PO file per script with the text shown to the player
    /// (dialogue, speakers and choices), ready for translation.
    Export {
        /// Path to SCRIPT.cmp.
        pack: PathBuf,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
        /// Language code for the PO headers (e.g. es, en, pt_BR).
        #[arg(short, long, default_value = "")]
        lang: String,
        /// Overwrite PO files that already exist.
        #[arg(long)]
        force: bool,
    },
    /// Check a folder of translated PO files against the game: stale or
    /// unknown entries, lost placeholders, and progress.
    Check {
        /// Path to SCRIPT.cmp.
        pack: PathBuf,
        /// Folder with the translated PO files.
        translation: PathBuf,
    },
}

pub fn run(command: Command) -> Result<(), String> {
    match command {
        Command::Info { pack } => info(&pack),
        Command::List { pack, filter } => list(&pack, filter.as_deref()),
        Command::Extract {
            pack,
            output,
            filter,
            convert,
        } => extract(&pack, &output, filter.as_deref(), convert),
        Command::Disasm { inputs, output } => disasm(&inputs, output.as_deref()),
        Command::Text(TextCommand::Export {
            pack,
            output,
            lang,
            force,
        }) => text_export(&pack, &output, &lang, force),
        Command::Text(TextCommand::Check { pack, translation }) => text_check(&pack, &translation),
    }
}

/// Every script of a pack, parsed.
fn read_scripts(path: &Path) -> Result<Vec<(String, Script)>, String> {
    let mut pack = open(path)?;
    let mut scripts = Vec::new();
    for entry in pack.entries().to_vec() {
        if extension(&entry.name) != "scr" {
            continue;
        }
        let data = pack
            .read(&entry)
            .map_err(|e| format!("{}: {e}", entry.name))?;
        let parsed = Script::parse(&data).map_err(|e| format!("{}: {e}", entry.name))?;
        scripts.push((entry.name, parsed));
    }
    if scripts.is_empty() {
        return Err(format!(
            "{}: no scripts (.scr) in this pack",
            path.display()
        ));
    }
    Ok(scripts)
}

fn text_export(pack: &Path, output: &Path, lang: &str, force: bool) -> Result<(), String> {
    let catalogs: Vec<(PathBuf, Catalog)> = read_scripts(pack)?
        .iter()
        .map(|(name, script)| {
            let file = output.join(format!("{}.po", text::script_key(name)));
            (file, text::export(name, script, lang))
        })
        .collect();
    crate::write_catalogs(output, catalogs, force)
}

fn text_check(pack: &Path, dir: &Path) -> Result<(), String> {
    let scripts = read_scripts(pack)?;
    let (translation, found) =
        Translation::load_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut issues: Vec<String> = found.iter().map(ToString::to_string).collect();
    issues.extend(
        translation
            .unknown_scripts(scripts.iter().map(|(n, _)| n.as_str()))
            .iter()
            .map(ToString::to_string),
    );

    let (mut total, mut translated) = (0, 0);
    let mut rows = Vec::new();
    for (name, script) in &scripts {
        let (progress, found) = translation.check(name, script);
        total += progress.total;
        translated += progress.translated;
        if progress.translated > 0 {
            rows.push((text::script_key(name), progress));
        }
        issues.extend(found.iter().map(ToString::to_string));
    }
    for issue in &issues {
        eprintln!("{issue}");
    }
    for (key, p) in &rows {
        println!(
            "{key:<20} {:>5} / {:<5} {:>3}%",
            p.translated,
            p.total,
            crate::adv2::percent(p.translated, p.total)
        );
    }
    println!(
        "translated {translated} of {total} texts ({}%) in {} scripts",
        crate::adv2::percent(translated, total),
        rows.len()
    );
    if issues.is_empty() {
        Ok(())
    } else {
        Err(format!("{} problems found", issues.len()))
    }
}

fn disasm(inputs: &[PathBuf], output: Option<&Path>) -> Result<(), String> {
    let mut scripts = Vec::new();
    for input in inputs {
        if extension(&input.to_string_lossy()) == "cmp" {
            let mut pack = open(input)?;
            for entry in pack.entries().to_vec() {
                if extension(&entry.name) == "scr" {
                    let data = pack
                        .read(&entry)
                        .map_err(|e| format!("{}: {e}", entry.name))?;
                    scripts.push((entry.name, data));
                }
            }
        } else {
            let data = fs::read(input).map_err(|e| format!("{}: {e}", input.display()))?;
            let name = input
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            scripts.push((name, data));
        }
    }
    if let Some(dir) = output {
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    for (name, data) in &scripts {
        let script = Script::parse(data).map_err(|e| format!("{name}: {e}"))?;
        let text = script.disassemble();
        match output {
            Some(dir) => {
                let name = safe_file_name(name)
                    .ok_or_else(|| format!("refusing unsafe script name {name:?}"))?;
                let target = dir.join(format!("{name}.txt"));
                fs::write(&target, text).map_err(|e| format!("{}: {e}", target.display()))?;
            }
            None => println!("== {name}\n{text}"),
        }
    }
    if let Some(dir) = output {
        println!(
            "disassembled {} scripts to {}",
            scripts.len(),
            dir.display()
        );
    }
    Ok(())
}

fn open(path: &Path) -> Result<Pack<std::io::BufReader<fs::File>>, String> {
    Pack::open(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn matches(entry: &Entry, filter: Option<&str>) -> bool {
    filter.is_none_or(|f| entry.name.to_lowercase().contains(&f.to_lowercase()))
}

fn extension(name: &str) -> String {
    name.rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default()
}

fn info(path: &Path) -> Result<(), String> {
    let pack = open(path)?;
    println!("pack:         {}", path.display());
    println!("entries:      {}", pack.entries().len());
    println!("index offset: {:#x}", pack.index_offset());
    let mut by_ext: BTreeMap<String, (usize, usize, u64)> = BTreeMap::new();
    for entry in pack.entries() {
        let slot = by_ext.entry(extension(&entry.name)).or_default();
        slot.0 += 1;
        slot.1 += usize::from(entry.is_compressed());
        slot.2 += entry.size;
    }
    println!("by extension:");
    for (ext, (count, packed, bytes)) in by_ext {
        println!("  .{ext:<6} {count:>6} members ({packed:>6} compressed) {bytes:>12} bytes");
    }
    Ok(())
}

fn list(path: &Path, filter: Option<&str>) -> Result<(), String> {
    let pack = open(path)?;
    println!("{:<24} {:>12} {:>10} {:>5}", "name", "offset", "size", "lz");
    for entry in pack.entries().iter().filter(|e| matches(e, filter)) {
        println!(
            "{:<24} {:>#12x} {:>10} {:>5}",
            entry.name,
            entry.offset,
            entry.size,
            if entry.is_compressed() { "yes" } else { "" }
        );
    }
    Ok(())
}

fn extract(path: &Path, output: &Path, filter: Option<&str>, convert: bool) -> Result<(), String> {
    let mut pack = open(path)?;
    fs::create_dir_all(output).map_err(|e| format!("{}: {e}", output.display()))?;
    let entries: Vec<Entry> = pack
        .entries()
        .iter()
        .filter(|e| matches(e, filter))
        .cloned()
        .collect();
    for entry in &entries {
        let name = safe_file_name(&entry.name)
            .ok_or_else(|| format!("refusing unsafe member name {:?}", entry.name))?;
        let data = pack
            .read(entry)
            .map_err(|e| format!("{}: {e}", entry.name))?;
        let pictures = if convert {
            pictures(name, &data).map_err(|e| format!("{name}: {e}"))?
        } else {
            None
        };
        match pictures {
            Some(pictures) => {
                let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
                if extension(name) == "manp" {
                    let manp = Manp::parse(&data).map_err(|e| format!("{name}: {e}"))?;
                    let target = output.join(format!("{stem}.txt"));
                    fs::write(&target, manp_listing(&manp))
                        .map_err(|e| format!("{}: {e}", target.display()))?;
                }
                for (suffix, image, position) in pictures {
                    let target = output.join(format!("{stem}{suffix}.png"));
                    write_png(&target, &image, position)
                        .map_err(|e| format!("{}: {e}", target.display()))?;
                }
            }
            None => {
                let target = output.join(name);
                fs::write(&target, data).map_err(|e| format!("{}: {e}", target.display()))?;
            }
        }
    }
    println!(
        "extracted {} members to {}",
        entries.len(),
        output.display()
    );
    Ok(())
}

/// A decoded picture, the suffix that tells it apart from its siblings and
/// its screen position, if it has one.
type Picture = (String, Image, Option<(i32, i32)>);

/// Decodes a member to pictures, or `None` if it is not a picture.
fn pictures(name: &str, data: &[u8]) -> Result<Option<Vec<Picture>>, String> {
    let one = |image| Ok(Some(vec![(String::new(), image, None)]));
    let sprite = |data: &[u8]| -> Result<(Image, Option<(i32, i32)>), String> {
        let header = Chr::parse(data).map_err(|e| e.to_string())?;
        let (image, _) = Chr::decode(data).map_err(|e| e.to_string())?;
        Ok((image, Some((header.x, header.y))))
    };
    match extension(name).as_str() {
        "bgd" => one(Bgd::decode(data).map_err(|e| e.to_string())?),
        "cgd" => {
            let header = Cgd::parse(data).map_err(|e| e.to_string())?;
            let (image, _) = Cgd::decode(data).map_err(|e| e.to_string())?;
            let mut pictures = vec![(String::new(), image, None)];
            if let Some(block) = header.anim_block(data).map_err(|e| e.to_string())? {
                pictures.extend(part_frames(block)?);
            }
            Ok(Some(pictures))
        }
        "texb" => one(decode_texb(data).map_err(|e| e.to_string())?),
        "alp" => one(decode_alp(data).map_err(|e| e.to_string())?),
        "cmap" => one(Cmap::parse(data).map_err(|e| e.to_string())?.to_image()),
        "chr" => {
            let (image, position) = sprite(data)?;
            let header = Chr::parse(data).map_err(|e| e.to_string())?;
            let mut pictures = vec![(String::new(), image, position)];
            pictures.extend(part_frames(
                header.anim_block(data).map_err(|e| e.to_string())?,
            )?);
            Ok(Some(pictures))
        }
        "manp" => {
            let manp = Manp::parse(data).map_err(|e| e.to_string())?;
            manp.frames
                .iter()
                .map(|&(id, frame)| {
                    let (image, position) = sprite(frame)?;
                    Ok((format!("_{id:02}"), image, position))
                })
                .collect::<Result<Vec<_>, String>>()
                .map(Some)
        }
        _ => Ok(None),
    }
}

/// The frames of the animated parts (mouths) of a `.CGD` or `.CHR`, as
/// `_mouth<part>_<frame>` pictures placed where the engine draws them (the
/// same coordinates as a sprite's position).
fn part_frames(block: &[u8]) -> Result<Vec<Picture>, String> {
    let (parts, _) = parse_anim(block).map_err(|e| e.to_string())?;
    let mut pictures = Vec::new();
    for (k, part) in parts.iter().enumerate() {
        for f in 0..usize::from(part.frame_count) {
            if let Some(image) = part.frame(f) {
                let position = (i32::from(part.x), i32::from(part.y));
                pictures.push((format!("_mouth{k}_{f}"), image, Some(position)));
            }
        }
    }
    Ok(pictures)
}

/// A text listing of a `.MANP`'s animation sequences.
fn manp_listing(manp: &Manp) -> String {
    let mut out = String::new();
    for &(id, _) in &manp.seqs.sequences {
        out.push_str(&format!("sequence {id}\n"));
        for op in manp.seqs.sequence(id).unwrap_or_default() {
            let line = match op {
                SeqOp::End => "end".to_owned(),
                SeqOp::Frame(n) => format!("frame {n}"),
                SeqOp::Hide => "hide".to_owned(),
                SeqOp::Wait(ms) => format!("wait {ms} ms"),
                SeqOp::Rest(ms) => format!("rest {ms} ms"),
                SeqOp::Loop(0) => "loop forever".to_owned(),
                SeqOp::Loop(n) => format!("loop {n} times"),
                SeqOp::LoopEnd => "loop end".to_owned(),
                SeqOp::TimedLoop(ms) => format!("loop for {ms} ms"),
                SeqOp::TimedLoopEnd => "timed loop end".to_owned(),
                SeqOp::Random(n) => format!("random of the next {n} sequences"),
                SeqOp::Unknown(w) => format!("unknown {w:#010x}"),
            };
            out.push_str(&format!("    {line}\n"));
        }
    }
    out
}

/// Writes an RGBA picture; a screen position goes in a `vntools:position`
/// text chunk, as for the other engines.
fn write_png(path: &Path, image: &Image, position: Option<(i32, i32)>) -> Result<(), String> {
    let file = fs::File::create(path).map_err(|e| e.to_string())?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), image.width, image.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    if let Some((x, y)) = position {
        encoder
            .add_text_chunk("vntools:position".into(), format!("{x},{y}"))
            .map_err(|e| e.to_string())?;
    }
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer
        .write_image_data(&image.rgba)
        .map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())
}
