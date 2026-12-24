//! Overflow MainSystem engine (妹でいこう！) commands: `vntools mainsystem ...`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use clap::Subcommand;
use overflow_mainsystem::graphic::{SeqOp, decode_alp, decode_texb, parse_anim};
use overflow_mainsystem::ini::{self, WorkFile};
use overflow_mainsystem::save::{Flags, History, HistoryKind, Save, SavedHistory};
use overflow_mainsystem::text::{self, Translation};
use overflow_mainsystem::xml_save::{
    GLOBAL_MARK, GlobalData, LOCAL_MARK, LocalData, Record as XmlRecord, Value as XmlValue,
    XmlSaveError,
};
use overflow_mainsystem::{Bgd, Cgd, Chr, Cmap, Entry, Image, Manp, Pack, Script, XmlScript};
use vntools_po::Catalog;

use crate::{safe_file_name, safe_member_path};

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
        /// .MANP's animation; other members are written unpacked. When
        /// members of one folder share a name but not the extension (as
        /// MODE/CG.CGD, CG.CMAP and CG.TEXB), their files keep it:
        /// CG.cgd.png, CG.cmap.png, CG.texb.png.
        #[arg(short, long)]
        convert: bool,
    },
    /// Disassemble scripts: compiled .scr (妹でいこう！) or XML .xml (Summer
    /// Radish Vacation!!) files, or every script in a SCRIPT.cmp. XML
    /// scripts are written as a readable listing, one statement per line.
    Disasm {
        /// .scr or .xml files, or a .CMP pack.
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
    /// Show SAVE\SYSTEM.BIN, a SAVE\SISGOnn.BIN game, a .BIT file of read
    /// messages, or a CURRENT.HIS / SISGOnn.HIS history (妹でいこう！), or
    /// SAVE\GLOBAL.DAT / SAVE\LOCALnnnn.DAT (Summer Radish Vacation!!)
    /// (read only).
    Save {
        /// Path to one of those files.
        file: PathBuf,
    },
    /// Show a Summer Radish Vacation!! profile (a UTF-16 .INI member,
    /// SAVE\SMRADISH.INI, or the wrapped ENGINE.INI) as the engine reads
    /// it: its sections and their keys.
    Ini {
        /// Path to the file.
        file: PathBuf,
    },
}

#[derive(Subcommand)]
pub enum TextCommand {
    /// Write one PO file per script with the text shown to the player
    /// (dialogue, speakers and choices), ready for translation. Reads the
    /// .scr or .xml scripts of the pack.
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
        Command::Save { file } => save_info(&file),
        Command::Ini { file } => ini_info(&file),
    }
}

/// Numbers as a short list (`1 2 5..9`).
pub(crate) fn ranges(numbers: &[u32]) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut i = 0;
    while i < numbers.len() {
        let mut j = i;
        while j + 1 < numbers.len() && numbers[j + 1] == numbers[j] + 1 {
            j += 1;
        }
        parts.push(if j > i {
            format!("{}..{}", numbers[i], numbers[j])
        } else {
            numbers[i].to_string()
        });
        i = j + 1;
    }
    if parts.is_empty() {
        "none".into()
    } else {
        parts.join(" ")
    }
}

fn print_flags(flags: &[u8]) {
    let f = Flags(flags);
    println!("system bits: {}", ranges(&f.systems_set()));
    println!("flags:       {}", ranges(&f.flags_set()));
    println!("pictures seen: {}", ranges(&f.pictures_seen()));
    println!("choices picked: {}", ranges(&f.choices_seen()));
}

fn ini_info(path: &Path) -> Result<(), String> {
    let data = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if WorkFile::is_work_file(&data) {
        let work = WorkFile::parse(&data).map_err(|e| format!("{}: {e}", path.display()))?;
        let how = if work.compressed {
            "compressed"
        } else {
            "stored"
        };
        println!(
            "# StackWorkFile1.0, {how}, {} bytes of text",
            work.data.len()
        );
    }
    let profile = ini::read_profile(&data).map_err(|e| format!("{}: {e}", path.display()))?;
    for section in profile.sections() {
        println!("[{}]", section.name);
        for (key, value) in &section.entries {
            println!("{key} = {value}");
        }
    }
    if profile.odd_lines() > 0 {
        println!(
            "# {} lines with no '=': the engine reads them into the next key",
            profile.odd_lines()
        );
    }
    Ok(())
}

fn xml_value(value: &XmlValue) -> String {
    match value {
        XmlValue::Int(n) => n.to_string(),
        XmlValue::Str(s) => format!("{s:?}"),
        XmlValue::Bool(b) => format!("BOOL {b}"),
        XmlValue::Float(bits) => format!("FLOAT {}", f32::from_bits(*bits)),
        XmlValue::Nil(0) => "NIL".to_string(),
        XmlValue::Nil(tag) => format!("NIL (tag {tag})"),
    }
}

fn xml_save_info(data: &[u8], path: &Path) -> Result<(), String> {
    let fail = |e: XmlSaveError| format!("{}: {e}", path.display());
    if data.ends_with(GLOBAL_MARK) {
        let global = GlobalData::parse(data).map_err(fail)?;
        println!("{} global variables", global.globals.len());
        for (name, value) in &global.globals {
            println!("  {name} = {}", xml_value(value));
        }
        println!("{} script files with flags", global.tables.len());
        for table in &global.tables {
            let set: Vec<u32> = table
                .flags
                .iter()
                .filter(|(n, _)| table.is_set(*n))
                .map(|(n, _)| u32::from(*n))
                .collect();
            println!("  {}: {} set: {}", table.key, set.len(), ranges(&set));
        }
        return Ok(());
    }
    let local = LocalData::parse(data).map_err(fail)?;
    println!("{} records", local.records.len());
    let mut resources: Vec<u32> = Vec::new();
    let flush = |resources: &mut Vec<u32>| {
        if !resources.is_empty() {
            println!("  resources {}", ranges(resources));
            resources.clear();
        }
    };
    for record in &local.records {
        if let XmlRecord::Resource(n) = record {
            resources.push(u32::from(*n));
            continue;
        }
        flush(&mut resources);
        let place = |p: &overflow_mainsystem::xml_save::Place| {
            let label = if p.label.is_empty() {
                String::new()
            } else {
                format!(" [{}]", p.label)
            };
            format!("{}{label} v{:08X}", p.file, p.version)
        };
        match record {
            XmlRecord::Checkpoint { place: p, locals } => {
                println!("  checkpoint {}, {} locals", place(p), locals.len());
                for (name, value) in locals {
                    println!("    {name} = {}", xml_value(value));
                }
            }
            XmlRecord::Call(p) => println!("  call {}", place(p)),
            XmlRecord::Return(p) => println!("  return {}", place(p)),
            XmlRecord::Choice { enabled, choice } => {
                println!("  choice {choice} (enabled mask {enabled:#x})");
            }
            XmlRecord::Restart => println!("  script run by the host"),
            XmlRecord::Other(kind) => println!("  kind {kind:#06x}"),
            XmlRecord::Resource(_) => {}
        }
    }
    flush(&mut resources);
    Ok(())
}

fn save_info(path: &Path) -> Result<(), String> {
    use overflow_mainsystem::save::{SYSTEM_SIZE, ansi_field, message_read};
    let data = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if data.ends_with(GLOBAL_MARK) || data.ends_with(LOCAL_MARK) {
        return xml_save_info(&data, path);
    }
    let fail = |e: overflow_mainsystem::SaveError| format!("{}: {e}", path.display());
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_uppercase())
        .unwrap_or_default();
    if name.ends_with(".BIT") {
        let read: Vec<u32> = (0..data.len() as u32 * 8)
            .filter(|&n| message_read(&data, n))
            .collect();
        println!("{} messages read: {}", read.len(), ranges(&read));
    } else if name.ends_with(".HIS") {
        let history = if name == "CURRENT.HIS" {
            History::parse(&data).map_err(fail)?
        } else {
            let h = SavedHistory::parse(&data).map_err(fail)?;
            println!(
                "saved history, last record {} ({} bytes)",
                h.last, h.last_size
            );
            h.history
        };
        println!("{} records", history.records.len());
        for r in &history.records {
            match &r.kind {
                HistoryKind::Message {
                    character,
                    voices,
                    speaker,
                    text,
                } => {
                    let voice = voices
                        .iter()
                        .filter(|v| !v.is_empty())
                        .map(String::as_str)
                        .collect::<Vec<_>>()
                        .join("+");
                    let voice = if voice.is_empty() {
                        String::new()
                    } else {
                        format!(" [{voice}]")
                    };
                    println!("{:5} c{character:<2}{voice} {speaker}{text}", r.sequence);
                }
                HistoryKind::Choice { option, text } => {
                    println!("{:5} choice {option}: {text}", r.sequence)
                }
            }
        }
    } else if data.len() == SYSTEM_SIZE {
        print_flags(&data);
    } else {
        let save = Save::parse(&data).map_err(fail)?;
        println!("saved {}", save.timestamp());
        println!(
            "script {} (read bits in {})",
            save.script(),
            save.bit_file()
        );
        let names: Vec<String> = save
            .names
            .iter()
            .map(|n| encoding_rs::SHIFT_JIS.decode(ansi_field(n)).0.into_owned())
            .collect();
        println!("names {}", names.join(" "));
        for (what, layer) in [("background", &save.backgrounds), ("event", &save.events)] {
            for (i, p) in layer.pictures.iter().enumerate() {
                let mark = if i as u32 == layer.current { "*" } else { " " };
                println!("{what} {mark}{i} {} at ({}, {})", p.name(), p.x, p.y);
            }
        }
        for s in &save.sprites {
            println!(
                "sprite {} at ({}, {}), character {}",
                s.placed.name(),
                s.placed.x,
                s.placed.y,
                s.character
            );
        }
        for (i, m) in save
            .manpu
            .iter()
            .enumerate()
            .filter(|(_, m)| m.running != 0)
        {
            println!(
                "manpu {i}: {} sequence {} at ({}, {})",
                overflow_mainsystem::save::utf16_field(&m.file),
                m.sequence,
                m.x,
                m.y
            );
        }
        println!("{} machine values", save.values.len());
        for (n, v) in &save.named {
            println!("named {} = {v}", encoding_rs::SHIFT_JIS.decode(n).0);
        }
        print_flags(&save.flags);
    }
    Ok(())
}

/// A script of either build: compiled `.scr` or XML `.xml`.
enum AnyScript {
    Scr(Script),
    Xml(XmlScript),
}

/// Every script of a pack, parsed by extension (`.scr` or `.xml`).
fn read_scripts(path: &Path) -> Result<Vec<(String, AnyScript)>, String> {
    let mut pack = open(path)?;
    let mut scripts = Vec::new();
    for entry in pack.entries().to_vec() {
        let xml = match extension(&entry.name).as_str() {
            "scr" => false,
            "xml" => true,
            _ => continue,
        };
        let data = pack
            .read(&entry)
            .map_err(|e| format!("{}: {e}", entry.name))?;
        let parsed = if xml {
            XmlScript::parse(&data)
                .map(AnyScript::Xml)
                .map_err(|e| e.to_string())
        } else {
            Script::parse(&data)
                .map(AnyScript::Scr)
                .map_err(|e| e.to_string())
        }
        .map_err(|e| format!("{}: {e}", entry.name))?;
        scripts.push((entry.name, parsed));
    }
    if scripts.is_empty() {
        return Err(format!(
            "{}: no scripts (.scr or .xml) in this pack",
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
            let catalog = match script {
                AnyScript::Scr(s) => text::export(name, s, lang),
                AnyScript::Xml(s) => text::export_xml(name, s, lang),
            };
            (file, catalog)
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
        let (progress, found) = match script {
            AnyScript::Scr(s) => translation.check(name, s),
            AnyScript::Xml(s) => translation.check_xml(name, s),
        };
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
                if matches!(extension(&entry.name).as_str(), "scr" | "xml") {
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
        let text = if extension(name) == "xml" {
            XmlScript::parse(data)
                .map_err(|e| format!("{name}: {e}"))?
                .listing()
        } else {
            Script::parse(data)
                .map_err(|e| format!("{name}: {e}"))?
                .disassemble()
        };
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

/// A member's folder and name without the extension, in lower case: the
/// files converted from it are named after this, and Windows folders do not
/// tell case apart.
fn stem_key(name: &str) -> String {
    name.rsplit_once('.')
        .map_or(name, |(s, _)| s)
        .to_lowercase()
}

/// The stem keys that more than one member has.
fn shared_stems<'a>(names: impl IntoIterator<Item = &'a str>) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    names
        .into_iter()
        .map(stem_key)
        .filter(|key| !seen.insert(key.clone()))
        .collect()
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
    let shared = shared_stems(pack.entries().iter().map(|e| e.name.as_str()));
    let entries: Vec<Entry> = pack
        .entries()
        .iter()
        .filter(|e| matches(e, filter))
        .cloned()
        .collect();
    for entry in &entries {
        let (dirs, name) = safe_member_path(&entry.name)
            .ok_or_else(|| format!("refusing unsafe member name {:?}", entry.name))?;
        let dir = dirs.iter().fold(output.to_path_buf(), |dir, d| dir.join(d));
        fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let data = pack
            .read(entry)
            .map_err(|e| format!("{}: {e}", entry.name))?;
        let pictures = if convert {
            pictures(name, &data).map_err(|e| format!("{}: {e}", entry.name))?
        } else {
            None
        };
        match pictures {
            Some(pictures) => {
                let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
                let stem = if shared.contains(&stem_key(&entry.name)) {
                    format!("{stem}.{}", extension(name))
                } else {
                    stem.to_owned()
                };
                if extension(name) == "manp" {
                    let manp = Manp::parse(&data).map_err(|e| format!("{}: {e}", entry.name))?;
                    let target = dir.join(format!("{stem}.txt"));
                    fs::write(&target, manp_listing(&manp))
                        .map_err(|e| format!("{}: {e}", target.display()))?;
                }
                for (suffix, image, position) in pictures {
                    let target = dir.join(format!("{stem}{suffix}.png"));
                    write_png(&target, &image, position)
                        .map_err(|e| format!("{}: {e}", target.display()))?;
                }
            }
            None => {
                let target = dir.join(name);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_stems_ignore_case_and_keep_folders_apart() {
        let shared = shared_stems([
            "MODE/CG.CGD",
            "MODE/CG.CMAP",
            "MAP/TENNAI.TEXB",
            "MAP/tennai.CGD",
            "MAP/tennai_map.CMAP",
            "CG.CGD",
            "OTHER/CG.TEXB",
        ]);
        let expected: BTreeSet<String> = ["map/tennai", "mode/cg"].map(String::from).into();
        assert_eq!(shared, expected);
    }
}
