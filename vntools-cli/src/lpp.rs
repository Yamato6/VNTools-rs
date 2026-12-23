//! Large PonPon (Overflow's first engine) commands: `vntools lpp ...`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use clap::Subcommand;
use overflow_lpp::graphic::{
    ALPF_SIZE, ICON_SIZE, SCREEN_HEIGHT, SCREEN_WIDTH, decode_char, decode_gray, decode_prgb_frame,
    decode_screen_char, decode_screen_rgb,
};
use overflow_lpp::refs::{self, PackKind};
use overflow_lpp::script::{Arg, Op, Value, command};
use overflow_lpp::text::{self, Speakers, Translation};
use overflow_lpp::{Canm, Entry, FrameTable, Image, P256, Pack, Script, Smfd, audio};

use crate::adv2::{percent, write_png};
use crate::mainsystem::ranges;
use crate::{safe_file_name, wav};

#[derive(Subcommand)]
pub enum Command {
    /// Show the index size and a per-extension summary of a pack.
    Info {
        /// Path to a .DAT pack.
        pack: PathBuf,
    },
    /// List the members of a pack.
    List {
        /// Path to a .DAT pack.
        pack: PathBuf,
        /// Only list members whose name contains this text (case-insensitive).
        #[arg(short, long)]
        filter: Option<String>,
    },
    /// Extract members of a pack into a folder, as stored (padded to
    /// 512-byte sectors), or converted.
    Extract {
        /// Path to a .DAT pack.
        pack: PathBuf,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
        /// Only extract members whose name contains this text (case-insensitive).
        #[arg(short, long)]
        filter: Option<String>,
        /// Convert instead of copying: images to PNG (one per frame),
        /// .ADP4 to WAV, .SMFD to a Standard MIDI File.
        #[arg(short, long)]
        convert: bool,
    },
    /// Disassemble compiled scripts (.OBJ files, or every script in
    /// SCRIPT.DAT).
    Disasm {
        /// .OBJ files, or a .DAT pack.
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// Write one <name>.txt per script into this folder instead of
        /// printing to the terminal.
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Count how the scripts use each command and argument value, and
    /// check the assets they name: missing members and never-used ones.
    Census {
        /// The game folder (the one that contains PACK\).
        game: PathBuf,
        /// How many distinct values to show per argument.
        #[arg(short, long, default_value_t = 12)]
        values: usize,
    },
    /// Export the scripts' text for translation, or check a translation.
    #[command(subcommand)]
    Text(TextCommand),
    /// Show a save slot (SAVEDATA\SAVEDATAnn.DAT): the script and pc it
    /// resumes at, the variables set, and whether its label in
    /// MAINSYS.INI (found two folders up) lets it load.
    Save {
        /// Path to a SAVEDATAnn.DAT file.
        file: PathBuf,
    },
}

#[derive(Subcommand)]
pub enum TextCommand {
    /// Write one PO file per script with the text shown to the player
    /// (dialogue, speaker names, choices), ready for translation.
    Export {
        /// Path to SCRIPT.DAT.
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
    /// unknown entries, malformed tags, lost name tags, and progress.
    Check {
        /// Path to SCRIPT.DAT.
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
        Command::Census { game, values } => census(&game, values),
        Command::Text(TextCommand::Export {
            pack,
            output,
            lang,
            force,
        }) => text_export(&pack, &output, &lang, force),
        Command::Text(TextCommand::Check { pack, translation }) => text_check(&pack, &translation),
        Command::Save { file } => save_info(&file),
    }
}

fn save_info(path: &Path) -> Result<(), String> {
    use overflow_lpp::ini::MainSys;
    use overflow_lpp::save::{
        AUTO_SLOT, CHAPTERS, GLOBAL_FLAGS, LABEL_BYTE, PLAYTHROUGHS, Save, Stamp,
    };

    let data = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let save = Save::parse(&data).map_err(|e| format!("{}: {e}", path.display()))?;
    if save.is_blank() {
        println!("blank slot (never written)");
    }
    match save.script() {
        Some(script) => println!("script {script}, resume at {:#x}", save.resume_pc()),
        None => println!("no script"),
    }
    let sum = save.sum();
    println!(
        "sum {sum} (header {}{}), check {}",
        save.stored_sum,
        if save.stored_sum == sum {
            ""
        } else {
            ", MISMATCH"
        },
        save.check()
    );
    let chapter = save.byte(LABEL_BYTE);
    println!(
        "playthroughs {}, b{LABEL_BYTE} {chapter} ({})",
        save.playthroughs(),
        CHAPTERS
            .get(usize::from(chapter))
            .unwrap_or(&"no chapter name")
    );

    // The label: SaveTimeNN in MAINSYS.INI, two folders up.
    let slot = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_ascii_uppercase())
        .and_then(|s| {
            s.strip_prefix("SAVEDATA")
                .and_then(|n| n.parse::<u8>().ok())
        });
    let ini = path
        .parent()
        .and_then(Path::parent)
        .map(|d| d.join("MAINSYS.INI"));
    match (slot, ini.filter(|p| p.is_file())) {
        (Some(slot), Some(ini)) => {
            let ini =
                MainSys::parse(&fs::read(&ini).map_err(|e| format!("{}: {e}", ini.display()))?);
            let label = if slot == AUTO_SLOT {
                Some(&ini.auto_save_time)
            } else {
                ini.saves.get(usize::from(slot)).map(|s| &s.time)
            };
            match label.filter(|l| !l.is_empty()) {
                Some(label) => {
                    let stamp = Stamp::parse(label);
                    let loads = save.matches(&stamp);
                    println!(
                        "label {label}: {}",
                        if loads {
                            "loads"
                        } else {
                            "does not match, the slot shows as empty"
                        }
                    );
                    // The automatic save is not listed in the dialog.
                    let names = ini.saves.get(usize::from(slot)).map(|s| &s.names);
                    if let (true, Some(names)) = (loads, names) {
                        if let Some(caption) = stamp.caption(&names[0], &names[1]) {
                            println!("dialog line: {caption}");
                        }
                    }
                }
                None => println!("no label in MAINSYS.INI, the slot shows as empty"),
            }
        }
        _ => println!("label not checked (MAINSYS.INI not found two folders up)"),
    }

    let flags: Vec<u32> = save.flags_set().into_iter().map(|n| n as u32).collect();
    let global = (GLOBAL_FLAGS.start * 8) as u32;
    let (globals, locals): (Vec<u32>, Vec<u32>) = flags.iter().partition(|&&n| n >= global);
    println!("f set:        {}", ranges(&locals));
    println!("global f set: {}", ranges(&globals));
    // b0-b19 hold the script name and pc, shown above.
    let bytes: Vec<String> = (20..512)
        .filter(|&n| save.byte(n) != 0 && n != PLAYTHROUGHS && n != LABEL_BYTE)
        .map(|n| format!("b{n}={}", save.byte(n)))
        .collect();
    println!(
        "b: {}",
        if bytes.is_empty() {
            "none".into()
        } else {
            bytes.join(" ")
        }
    );
    let words: Vec<String> = (0..256)
        .filter(|&n| save.word(n) != 0)
        .map(|n| format!("w{n}={}", save.word(n)))
        .collect();
    println!(
        "w: {}",
        if words.is_empty() {
            "none".into()
        } else {
            words.join(" ")
        }
    );
    Ok(())
}

/// Every script of a pack, as `(member name, script)`.
fn read_scripts(path: &Path) -> Result<Vec<(String, Script)>, String> {
    let mut pack = open(path)?;
    let mut scripts = Vec::new();
    for entry in pack.entries().to_vec() {
        if extension(&entry.name) != "obj" {
            continue;
        }
        let data = pack
            .read(&entry)
            .map_err(|e| format!("{}: {e}", entry.name))?;
        let script = Script::parse(&data).map_err(|e| format!("{}: {e}", entry.name))?;
        scripts.push((entry.name, script));
    }
    if scripts.is_empty() {
        return Err(format!(
            "{}: no scripts (.OBJ) in this pack",
            path.display()
        ));
    }
    Ok(scripts)
}

fn text_export(pack: &Path, output: &Path, lang: &str, force: bool) -> Result<(), String> {
    let scripts = read_scripts(pack)?;
    let speakers = Speakers::from_scripts(scripts.iter().map(|(_, s)| s));
    let catalogs = scripts
        .iter()
        .map(|(name, script)| {
            let file = output.join(format!("{}.po", text::script_key(name)));
            (file, text::export(name, script, &speakers, lang))
        })
        .collect();
    crate::write_catalogs(output, catalogs, force)
}

fn text_check(pack: &Path, dir: &Path) -> Result<(), String> {
    let mut scripts = read_scripts(pack)?;
    let (translation, mut issues) =
        Translation::load_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    issues.extend(translation.unknown_scripts(scripts.iter().map(|(n, _)| n.as_str())));

    let (mut total, mut translated) = (0, 0);
    let mut rows = Vec::new();
    for (name, script) in &mut scripts {
        let (progress, found) = translation.apply(name, script);
        total += progress.total;
        translated += progress.translated;
        if progress.translated > 0 {
            rows.push((text::script_key(name), progress));
        }
        issues.extend(found);
    }
    for issue in &issues {
        eprintln!("{issue}");
    }
    for (key, p) in &rows {
        println!(
            "{key:<12} {:>5} / {:<5} {:>3}%",
            p.translated,
            p.total,
            percent(p.translated, p.total)
        );
    }
    println!(
        "translated {translated} of {total} texts ({}%) in {} scripts",
        percent(translated, total),
        rows.len()
    );
    if issues.is_empty() {
        Ok(())
    } else {
        Err(format!("{} problems found", issues.len()))
    }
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
    println!("pack:          {}", path.display());
    println!("entries:       {}", pack.entries().len());
    println!("index sectors: {}", pack.index_sectors());

    let mut by_ext: BTreeMap<String, (usize, u64)> = BTreeMap::new();
    for entry in pack.entries() {
        let slot = by_ext.entry(extension(&entry.name)).or_default();
        slot.0 += 1;
        slot.1 += entry.size;
    }
    println!("by extension:");
    for (ext, (count, bytes)) in by_ext {
        println!("  .{ext:<6} {count:>6} members {bytes:>12} bytes");
    }
    Ok(())
}

fn list(path: &Path, filter: Option<&str>) -> Result<(), String> {
    let pack = open(path)?;
    println!("{:<20} {:>12} {:>10}", "name", "offset", "size");
    for entry in pack.entries().iter().filter(|e| matches(e, filter)) {
        println!(
            "{:<20} {:>#12x} {:>10}",
            entry.name, entry.offset, entry.size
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
        if convert {
            convert_one(output, name, &data).map_err(|e| format!("{name}: {e}"))?;
        } else {
            let target = output.join(name);
            fs::write(&target, data).map_err(|e| format!("{}: {e}", target.display()))?;
        }
    }
    println!(
        "extracted {} members to {}",
        entries.len(),
        output.display()
    );
    Ok(())
}

/// A decoded picture and the suffix that tells it apart from its siblings.
struct Picture {
    label: String,
    image: Image,
    position: Option<(u32, u32)>,
}

fn single(image: Image) -> Vec<Picture> {
    vec![Picture {
        label: String::new(),
        image,
        position: None,
    }]
}

fn numbered(images: Vec<Image>) -> Vec<Picture> {
    images
        .into_iter()
        .enumerate()
        .map(|(i, image)| Picture {
            label: format!("{i:03}"),
            image,
            position: None,
        })
        .collect()
}

/// Converts one member into PNG, WAV or MID files in `output`.
fn convert_one(output: &Path, name: &str, data: &[u8]) -> Result<(), String> {
    let err = |e: overflow_lpp::ImageError| e.to_string();
    let pictures = match extension(name).as_str() {
        "crgb" | "bgd" => single(decode_screen_rgb(data).map_err(err)?),
        "char" => single(decode_screen_char(data).map_err(err)?),
        "pchr" | "icon" => {
            let table = FrameTable::parse(data).map_err(err)?;
            let icon = extension(name) == "icon";
            let images = table
                .frames
                .iter()
                .map(|frame| {
                    if icon {
                        decode_char(frame, ICON_SIZE.0, ICON_SIZE.1)
                    } else {
                        decode_screen_char(frame)
                    }
                })
                .collect::<Result<Vec<_>, _>>()
                .map_err(err)?;
            numbered(images)
        }
        "prgb" => {
            let table = FrameTable::parse(data).map_err(err)?;
            let images = table
                .frames
                .iter()
                .map(|frame| decode_prgb_frame(frame))
                .collect::<Result<Vec<_>, _>>()
                .map_err(err)?;
            numbered(images)
        }
        "p256" => {
            let mut pictures = Vec::new();
            for (i, record) in P256::parse(data).records.iter().enumerate() {
                for (grey, suffix) in [(false, ""), (true, "_grey")] {
                    pictures.push(Picture {
                        label: format!("{i:03}{suffix}"),
                        image: P256::decode(record, grey).map_err(err)?,
                        position: None,
                    });
                }
            }
            pictures
        }
        "canm" => {
            let canm = Canm::parse(data).map_err(err)?;
            let mut pictures = Vec::new();
            for (t, track) in canm.tracks.iter().enumerate().filter(|(_, t)| t.kind != 0) {
                for frame in 0..usize::from(track.frame_count) {
                    pictures.push(Picture {
                        label: format!("t{t}_{frame:02}"),
                        image: Canm::decode_frame(data, track, frame).map_err(err)?,
                        position: Some((u32::from(track.x), u32::from(track.y))),
                    });
                }
            }
            pictures
        }
        "alpf" => {
            let (w, h) = ALPF_SIZE;
            let raw = data.get(..(w * h) as usize).ok_or("mask too short")?;
            single(decode_gray(raw, w, h).map_err(err)?)
        }
        "alpm" => {
            let (w, h) = (SCREEN_WIDTH, SCREEN_HEIGHT);
            let raw = data.get(..(w * h) as usize).ok_or("mask too short")?;
            single(decode_gray(raw, w, h).map_err(err)?)
        }
        "adp4" => {
            let samples = audio::decode_adp4(data).map_err(|e| e.to_string())?;
            let target = output.join(format!("{name}.wav"));
            let file = fs::File::create(&target).map_err(|e| e.to_string())?;
            let mut out = std::io::BufWriter::new(file);
            return wav::write(&mut out, &samples, 1, audio::SAMPLE_RATE, None)
                .and_then(|()| std::io::Write::flush(&mut out))
                .map_err(|e| e.to_string());
        }
        "smfd" => {
            let smfd = Smfd::parse(data).map_err(|e| e.to_string())?;
            let target = output.join(format!("{name}.mid"));
            return fs::write(&target, smfd.to_smf()).map_err(|e| e.to_string());
        }
        _ => {
            // Scripts and anything unknown are copied as stored.
            let target = output.join(name);
            return fs::write(&target, data).map_err(|e| e.to_string());
        }
    };
    for picture in &pictures {
        let file = if picture.label.is_empty() {
            format!("{name}.png")
        } else {
            format!("{name}.{}.png", picture.label)
        };
        write_png(&output.join(file), &picture.image, picture.position)?;
    }
    Ok(())
}

fn disasm(inputs: &[PathBuf], output: Option<&Path>) -> Result<(), String> {
    let mut scripts: Vec<(String, Vec<u8>)> = Vec::new();
    for input in inputs {
        if extension(&input.to_string_lossy()) == "dat" {
            let mut pack = open(input)?;
            for entry in pack.entries().to_vec() {
                let data = pack
                    .read(&entry)
                    .map_err(|e| format!("{}: {e}", entry.name))?;
                scripts.push((entry.name.clone(), data));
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
        let text = script.to_string();
        match output {
            Some(dir) => {
                let safe = safe_file_name(name).ok_or_else(|| format!("unsafe name {name:?}"))?;
                let target = dir.join(format!("{safe}.txt"));
                fs::write(&target, text).map_err(|e| format!("{}: {e}", target.display()))?;
            }
            None => print!(
                "; {name}
{text}
"
            ),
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

/// The name an instruction is counted under.
fn op_name(op: &Op) -> String {
    match op {
        Op::End => "end".into(),
        Op::Jump { .. } => "jmp".into(),
        Op::JumpIf { when: true, .. } => "jt".into(),
        Op::JumpIf { when: false, .. } => "jf".into(),
        Op::Eval(_) => "eval".into(),
        Op::Return => "ret".into(),
        Op::Store(_) => "store".into(),
        Op::Sub { .. } => "sub".into(),
        Op::Gosub(_) => "gosub".into(),
        Op::Clear { .. } => "clear".into(),
        Op::Set { .. } => "set".into(),
        Op::Command { code, .. } => {
            command(*code).map_or_else(|| format!("cmd_{code:02x}"), |c| c.name.to_string())
        }
        Op::Nop(b) => format!("nop_{b:02x}"),
        Op::Invalid(b) => format!("invalid_{b:02x}"),
    }
}

fn census(game: &Path, max_values: usize) -> Result<(), String> {
    let pack_path = |kind: PackKind| game.join("PACK").join(kind.file_name());
    let scripts = read_scripts(&pack_path(PackKind::Script))?;

    // Instruction counts, and the values each command argument takes.
    let mut ops: BTreeMap<String, usize> = BTreeMap::new();
    let mut values: BTreeMap<(String, usize), BTreeMap<String, usize>> = BTreeMap::new();
    for (_, script) in &scripts {
        for instruction in &script.instructions {
            let name = op_name(&instruction.op);
            *ops.entry(name.clone()).or_default() += 1;
            if let Op::Command { args, .. } = &instruction.op {
                for (i, arg) in args.iter().enumerate() {
                    let shown = match arg {
                        Arg::Value(Value::Imm(n)) => n.to_string(),
                        Arg::Value(v) => format!("{v}"),
                        Arg::Name(_) => "<name>".into(),
                        Arg::Text(_) => "<text>".into(),
                    };
                    *values
                        .entry((name.clone(), i))
                        .or_default()
                        .entry(shown)
                        .or_default() += 1;
                }
            }
        }
    }
    let mut by_count: Vec<_> = ops.into_iter().collect();
    by_count.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    println!("instructions ({} scripts):", scripts.len());
    for (name, count) in &by_count {
        println!("  {count:>7} {name}");
    }
    for info in overflow_lpp::script::COMMANDS {
        if !by_count.iter().any(|(n, _)| n == info.name) {
            println!("  {:>7} {} (never used)", 0, info.name);
        }
    }

    println!("argument values:");
    for ((name, i), seen) in &values {
        if seen.len() == 1 && seen.contains_key("<text>") {
            continue;
        }
        let mut seen: Vec<_> = seen.iter().collect();
        seen.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
        let shown: Vec<String> = seen
            .iter()
            .take(max_values)
            .map(|(v, n)| format!("{v} x{n}"))
            .collect();
        let more = seen.len().saturating_sub(max_values);
        let more = if more > 0 {
            format!(", +{more} more")
        } else {
            String::new()
        };
        println!("  {name} #{i}: {}{more}", shown.join(", "));
    }

    // Assets: what scripts name against what the packs hold.
    let mut packs = BTreeMap::new();
    for kind in [PackKind::Script, PackKind::Graphic, PackKind::Sound] {
        packs.insert(kind, open(&pack_path(kind))?);
    }
    let mut used: BTreeMap<PackKind, std::collections::BTreeSet<String>> = BTreeMap::new();
    let mut missing: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut total = 0;
    for (script_name, script) in &scripts {
        for r in refs::asset_refs(script) {
            total += 1;
            match packs[&r.pack].find(&r.member) {
                Some(entry) => {
                    used.entry(r.pack).or_default().insert(entry.name.clone());
                }
                None => missing
                    .entry(format!("{} {}", r.pack.file_name(), r.member))
                    .or_default()
                    .push(format!("{script_name}:{:#x}", r.offset)),
            }
        }
    }
    // Scripts the engine opens by itself (FORMATS.md, start-up).
    for name in ["DEFINE.OBJ", "TITLE.OBJ", "START.OBJ"] {
        used.entry(PackKind::Script)
            .or_default()
            .insert(name.into());
    }
    println!(
        "asset references: {total}, missing members: {}",
        missing.len()
    );
    for (member, sites) in &missing {
        let more = sites.len().saturating_sub(3);
        let more = if more > 0 {
            format!(" +{more}")
        } else {
            String::new()
        };
        println!(
            "  missing {member} ({}{more})",
            sites[..sites.len().min(3)].join(", ")
        );
    }
    println!("members never named by a script (the engine may still open them):");
    for (kind, pack) in &packs {
        let unused: Vec<&str> = pack
            .entries()
            .iter()
            .map(|e| e.name.as_str())
            .filter(|n| !used.get(kind).is_some_and(|u| u.contains(*n)))
            .collect();
        let mut by_ext: BTreeMap<String, Vec<&str>> = BTreeMap::new();
        for name in unused {
            by_ext.entry(extension(name)).or_default().push(name);
        }
        for (ext, names) in by_ext {
            let shown = names
                .iter()
                .take(max_values)
                .copied()
                .collect::<Vec<_>>()
                .join(" ");
            let more = names.len().saturating_sub(max_values);
            let more = if more > 0 {
                format!(" +{more} more")
            } else {
                String::new()
            };
            println!(
                "  {} .{ext} {}: {shown}{more}",
                kind.file_name(),
                names.len()
            );
        }
    }
    Ok(())
}
