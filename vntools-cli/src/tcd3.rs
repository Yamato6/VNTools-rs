//! TOPCAT's TCD3 engine (果てしなく青い、この空の下で…。): `vntools tcd3 ...`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use clap::Subcommand;
use topcat_tcd3::script::{self, Body, Chunk, Folder, Names};
use topcat_tcd3::text::{self, Translation};
use topcat_tcd3::{Entry, Kind, Pack, Script, save, spd, tct};

use crate::adv2::{percent, write_png};
use crate::safe_file_name;

#[derive(Subcommand)]
pub enum Command {
    /// Show the sections of a .TCD pack and a per-directory summary.
    Info {
        /// Path to a .TCD pack.
        pack: PathBuf,
    },
    /// List the members of a pack.
    List {
        /// Path to a .TCD pack.
        pack: PathBuf,
        /// Only list members whose name contains this text (case-insensitive).
        #[arg(short, long)]
        filter: Option<String>,
    },
    /// Extract members into a folder (one subfolder per pack directory),
    /// as stored or converted.
    Extract {
        /// Path to a .TCD pack.
        pack: PathBuf,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
        /// Only extract members whose name contains this text (case-insensitive).
        #[arg(short, long)]
        filter: Option<String>,
        /// Convert instead of copying: .SPD images to PNG, .TCT scripts
        /// to their unpacked bytecode (.bin).
        #[arg(short, long)]
        convert: bool,
    },
    /// Disassemble every script of DATA2.TCD (one <name>.txt per script),
    /// naming variables from INIT's FW_INIT and labels from the pack.
    Disasm {
        /// Path to DATA2.TCD.
        pack: PathBuf,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Export the scripts' text for translation, or check a translation.
    #[command(subcommand)]
    Text(TextCommand),
    /// Show AO_VO.TSD, SAVE\SYSTEM.DAT or a SAVE\SAVEnnn.DAT slot
    /// (read only).
    Save {
        /// Path to one of those files.
        file: PathBuf,
        /// For a slot: write its thumbnail to this PNG.
        #[arg(short, long)]
        thumbnail: Option<PathBuf>,
    },
    /// Describe TITLE.DAT, the opening movie (an MPEG-1 program stream).
    Movie {
        /// Path to TITLE.DAT.
        file: PathBuf,
    },
    /// Count how the scripts use each command, inline command and
    /// argument value, and check the files they name: missing members and
    /// never-used ones.
    Census {
        /// The game folder (the one that contains AO_VO.TSD and the packs).
        game: PathBuf,
        /// How many distinct values to show per argument.
        #[arg(short, long, default_value_t = 12)]
        values: usize,
    },
}

#[derive(Subcommand)]
pub enum TextCommand {
    /// Write one PO file per script with the text shown to the player
    /// (messages, speaker names, choices), ready for translation.
    Export {
        /// Path to DATA2.TCD.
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
    /// unknown entries, malformed markup, and progress.
    Check {
        /// Path to DATA2.TCD.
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
        Command::Disasm { pack, output } => disasm(&pack, &output),
        Command::Text(TextCommand::Export {
            pack,
            output,
            lang,
            force,
        }) => text_export(&pack, &output, &lang, force),
        Command::Text(TextCommand::Check { pack, translation }) => text_check(&pack, &translation),
        Command::Save { file, thumbnail } => save_info(&file, thumbnail.as_deref()),
        Command::Movie { file } => movie_info(&file),
        Command::Census { game, values } => census(&game, values),
    }
}

fn open(path: &Path) -> Result<Pack<std::io::BufReader<fs::File>>, String> {
    Pack::open(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn matches(entry: &Entry, filter: Option<&str>) -> bool {
    filter.is_none_or(|f| entry.name.to_lowercase().contains(&f.to_lowercase()))
}

fn info(path: &Path) -> Result<(), String> {
    let pack = open(path)?;
    println!("pack:    {}", path.display());
    println!("members: {}", pack.count());
    for s in pack.sections() {
        println!(
            ".{} section: {} files in {} directories, index at {:#x}, names {}/{} bytes",
            s.kind.extension(),
            s.file_count,
            s.dir_count,
            s.index_offset,
            s.dir_name_len,
            s.file_name_len,
        );
        if s.kind == Kind::Tct {
            println!("  labels: {} of {} bytes", s.label_count, s.label_len);
        }
    }
    let mut by_dir: BTreeMap<&str, (usize, u64)> = BTreeMap::new();
    for entry in pack.entries() {
        let slot = by_dir.entry(entry.dir.as_str()).or_default();
        slot.0 += 1;
        slot.1 += entry.size;
    }
    println!("by directory:");
    for (dir, (count, bytes)) in by_dir {
        println!("  {dir:<10} {count:>6} members {bytes:>12} bytes");
    }
    Ok(())
}

fn list(path: &Path, filter: Option<&str>) -> Result<(), String> {
    let pack = open(path)?;
    println!("{:<36} {:>12} {:>10}", "name", "offset", "size");
    for entry in pack.entries().iter().filter(|e| matches(e, filter)) {
        println!(
            "{:<36} {:>#12x} {:>10}",
            entry.name, entry.offset, entry.size
        );
    }
    Ok(())
}

/// `output\DIR\SUBDIR`, refusing names that could escape `output`.
fn member_dir(output: &Path, entry: &Entry) -> Result<PathBuf, String> {
    let mut dir = output.to_path_buf();
    for part in entry.dir.split('\\') {
        let part = safe_file_name(part)
            .ok_or_else(|| format!("refusing unsafe directory {:?}", entry.dir))?;
        dir.push(part);
    }
    Ok(dir)
}

fn extract(path: &Path, output: &Path, filter: Option<&str>, convert: bool) -> Result<(), String> {
    let mut pack = open(path)?;
    let entries: Vec<Entry> = pack
        .entries()
        .iter()
        .filter(|e| matches(e, filter))
        .cloned()
        .collect();
    for entry in &entries {
        let dir = member_dir(output, entry)?;
        fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let stem = safe_file_name(&entry.stem)
            .ok_or_else(|| format!("refusing unsafe member name {:?}", entry.name))?;
        let data = pack
            .read(entry)
            .map_err(|e| format!("{}: {e}", entry.name))?;
        if convert && entry.kind == Kind::Spd {
            let image = spd::decode(&data).map_err(|e| format!("{}: {e}", entry.name))?;
            write_png(&dir.join(format!("{stem}.png")), &image, None)
                .map_err(|e| format!("{}: {e}", entry.name))?;
        } else if convert && entry.kind == Kind::Tct {
            let code = tct::unpack(&data).map_err(|e| format!("{}: {e}", entry.name))?;
            let target = dir.join(format!("{stem}.bin"));
            fs::write(&target, code).map_err(|e| format!("{}: {e}", target.display()))?;
        } else {
            let target = dir.join(format!("{stem}.{}", entry.kind.extension()));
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

/// The open pack and every script in it, parsed.
type Scripts = (Pack<std::io::BufReader<fs::File>>, Vec<(Entry, Script)>);

/// Every script of a pack, parsed, as `(entry, script)`.
fn read_scripts(path: &Path) -> Result<Scripts, String> {
    let mut pack = open(path)?;
    let entries: Vec<Entry> = pack
        .entries()
        .iter()
        .filter(|e| e.kind == Kind::Tct)
        .cloned()
        .collect();
    let mut scripts = Vec::new();
    for entry in entries {
        let data = pack
            .read(&entry)
            .map_err(|e| format!("{}: {e}", entry.name))?;
        let code = tct::unpack(&data).map_err(|e| format!("{}: {e}", entry.name))?;
        let script = Script::parse(&code).map_err(|e| format!("{}: {e}", entry.name))?;
        scripts.push((entry, script));
    }
    Ok((pack, scripts))
}

fn disasm(path: &Path, output: &Path) -> Result<(), String> {
    let (pack, scripts) = read_scripts(path)?;
    let variables = scripts
        .iter()
        .find(|(e, _)| e.stem == "INIT")
        .map(|(_, s)| s.variable_names())
        .unwrap_or_default();
    let labels = pack.labels().cloned().unwrap_or_default();
    let names = Names {
        variables: &variables,
        labels: &labels.names,
    };
    fs::create_dir_all(output).map_err(|e| format!("{}: {e}", output.display()))?;
    for (entry, script) in &scripts {
        let stem = safe_file_name(&entry.stem)
            .ok_or_else(|| format!("refusing unsafe member name {:?}", entry.name))?;
        let mut text = String::new();
        for record in &script.records {
            for (label, offset) in labels.of_script(entry.index as usize) {
                if offset as usize == record.offset {
                    text.push_str(&format!("*{label}\n"));
                }
            }
            text.push_str(&record.disassemble(&names));
            text.push('\n');
        }
        let target = output.join(format!("{stem}.txt"));
        fs::write(&target, text).map_err(|e| format!("{}: {e}", target.display()))?;
    }
    let unused = scripts
        .iter()
        .flat_map(|(_, s)| &s.records)
        .filter(|r| matches!(r.body, Body::Args(_)) && r.keyword() == "?")
        .count();
    println!(
        "disassembled {} scripts to {} ({unused} records with unknown opcodes)",
        scripts.len(),
        output.display()
    );
    Ok(())
}

fn text_export(pack: &Path, output: &Path, lang: &str, force: bool) -> Result<(), String> {
    let (_, scripts) = read_scripts(pack)?;
    let speakers = text::speaker_names(scripts.iter().map(|(_, s)| s));
    let catalogs = scripts
        .iter()
        .map(|(entry, script)| {
            let file = output.join(format!("{}.po", text::script_key(&entry.name)));
            (file, text::export(&entry.name, script, &speakers, lang))
        })
        .collect();
    crate::write_catalogs(output, catalogs, force)
}

fn text_check(pack: &Path, dir: &Path) -> Result<(), String> {
    let (_, scripts) = read_scripts(pack)?;
    let speakers = text::speaker_names(scripts.iter().map(|(_, s)| s));
    let (translation, mut issues) =
        Translation::load_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    issues.extend(translation.unknown_scripts(scripts.iter().map(|(e, _)| e.name.as_str())));

    let (mut total, mut translated) = (0, 0);
    let mut rows = Vec::new();
    for (entry, script) in &scripts {
        let (_, progress, found) = translation.apply(&entry.name, script, &speakers);
        total += progress.total;
        translated += progress.translated;
        if progress.translated > 0 {
            rows.push((text::script_key(&entry.name), progress));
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

fn save_info(path: &Path, thumbnail: Option<&Path>) -> Result<(), String> {
    use topcat_tcd3::save::{self, SaveSlot, Startup, SystemData, c_str, info, setting};
    let data = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let fail = |e: save::SaveError| format!("{}: {e}", path.display());
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_uppercase())
        .unwrap_or_default();
    if name.ends_with(".TSD") {
        let startup = Startup::parse(&data).map_err(fail)?;
        for (key, value) in &startup.records {
            println!("{key:>3}  {value}");
        }
        return Ok(());
    }
    if data.starts_with(b"TSD\0") {
        let sys = SystemData::parse(&data).map_err(fail)?;
        let h = &sys.header;
        println!(
            "version {}, build {}, state {:#x} bytes",
            h.version, h.build, h.state_size
        );
        let s = &sys.settings;
        println!(
            "volume: music {} voice {} effects {} (muted {} {} {})",
            s[setting::BGM_VOLUME],
            s[setting::VOICE_VOLUME],
            s[setting::SE_VOLUME],
            s[setting::BGM_MUTE],
            s[setting::VOICE_MUTE],
            s[setting::SE_MUTE]
        );
        println!(
            "text delay {}, auto wait {}, window opacity {}%, vertical text {}, movie seen {}",
            s[setting::TEXT_DELAY],
            s[setting::AUTO_WAIT],
            s[setting::WINDOW_OPACITY],
            s[setting::VERTICAL_TEXT],
            s[setting::MOVIE_SEEN]
        );
        let other: Vec<String> = s
            .iter()
            .enumerate()
            .filter(|&(_, v)| *v != 0)
            .map(|(i, v)| format!("{i}={v}"))
            .collect();
        println!("non-zero settings: {}", other.join(" "));
        println!(
            "lines read: {}, CGs seen: {}",
            sys.lines_read(),
            sys.cg_seen.iter().map(|w| w.count_ones()).sum::<u32>()
        );
        let sys_set: Vec<String> = sys
            .sys_vars
            .iter()
            .enumerate()
            .filter(|&(_, v)| *v != 0)
            .map(|(i, v)| format!("{i}={}", *v as i32))
            .collect();
        println!("SYS variables set: {}", sys_set.join(" "));
        let last: Vec<String> = sys
            .last_slots
            .iter()
            .map(|&v| {
                if v == u32::MAX {
                    "-".into()
                } else {
                    format!("{}", v >> 16)
                }
            })
            .collect();
        println!("last slot saved per book: {}", last.join(", "));
        let scenes: Vec<String> = sys.scenes_visited().iter().map(u32::to_string).collect();
        println!("scenes visited: {}", scenes.join(" "));
        return Ok(());
    }
    let slot = SaveSlot::parse(&data).map_err(fail)?;
    let h = &slot.header;
    println!(
        "saved {}-{:02}-{:02} {:02}:{:02}:{:02}, progress {}",
        h.year, h.month, h.day, h.hour, h.minute, h.second, h.progress
    );
    let st = &slot.state;
    let i = |k: usize| st.info[k] as i32;
    println!(
        "script {} line {} (page from line {}, offset {}), scene {}",
        c_str(&st.script),
        i(info::LINE),
        i(info::PAGE_LINE),
        i(info::PC),
        st.locals[0] as i32
    );
    println!(
        "layers in use {}, call depth {}, if depth {}, window {}, input lock {}",
        i(info::LAYERS),
        i(info::CALL_DEPTH),
        i(info::IF_DEPTH),
        i(info::WINDOW),
        i(info::INPUT_LOCK)
    );
    for (i, call) in slot.state.calls.iter().enumerate() {
        let name = c_str(&call.name);
        if !name.is_empty() {
            println!("call {i}: {name} {:?}", call.values);
        }
    }
    for (i, layer) in slot.state.layers.iter().enumerate() {
        let name = c_str(&layer.name);
        if !name.is_empty() {
            println!("layer {i}: {name}");
        }
    }
    for (i, sound) in slot.state.sounds.iter().enumerate() {
        let name = c_str(&sound.name);
        if !name.is_empty() {
            println!("sound {i}: {name}");
        }
    }
    if let (Some(out), Some(thumb)) = (thumbnail, &slot.thumbnail) {
        let mut pixels = thumb.bgr().map_err(fail)?;
        if pixels.len() != save::THUMB_WIDTH * save::THUMB_HEIGHT * 3 {
            return Err(format!(
                "thumbnail is {} bytes, not 160x120 BGR",
                pixels.len()
            ));
        }
        for px in pixels.chunks_exact_mut(3) {
            px.swap(0, 2);
        }
        let image = overflow_adv2::Image {
            width: save::THUMB_WIDTH as u32,
            height: save::THUMB_HEIGHT as u32,
            format: overflow_adv2::PixelFormat::Rgb8,
            pixels,
        };
        write_png(out, &image, None)?;
        println!("thumbnail written to {}", out.display());
    }
    Ok(())
}

fn movie_info(path: &Path) -> Result<(), String> {
    use topcat_tcd3::movie;
    let data = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let info = movie::scan(&data).map_err(|e| format!("{}: {e}", path.display()))?;
    println!(
        "MPEG-1 program stream: {} packs, mux rate {} bytes/s, end code {}",
        info.packs, info.mux_rate, info.end_code
    );
    for (id, s) in &info.streams {
        println!(
            "stream {id:#04x}: {} packets, {} bytes, PTS {:?}..{:?}",
            s.packets, s.bytes, s.first_pts, s.last_pts
        );
    }
    if let Some(v) = info.video {
        println!(
            "video: {}x{}, aspect code {}, {:.3} fps, {} pictures",
            v.width,
            v.height,
            v.aspect_code,
            v.frame_rate().unwrap_or(0.0),
            info.pictures
        );
    }
    if let Some(a) = info.audio {
        println!(
            "audio: MPEG-1 layer {}, {} Hz, {} kbit/s, mode {}",
            a.layer,
            a.sample_rate,
            a.bit_rate / 1000,
            a.mode
        );
    }
    if let Some(d) = info.duration() {
        println!("duration: {d:.3} s");
    }
    Ok(())
}

/// `values` most common first, at most `max` of them, as `v xN, …`.
fn top(values: &BTreeMap<String, usize>, max: usize) -> String {
    let mut seen: Vec<_> = values.iter().collect();
    seen.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
    let mut shown: Vec<String> = seen
        .iter()
        .take(max)
        .map(|(v, n)| format!("{v} x{n}"))
        .collect();
    if seen.len() > max {
        shown.push(format!("+{} more", seen.len() - max));
    }
    shown.join(", ")
}

/// Upper-case ASCII strings of the game's executable (named like its
/// start-up list), or nothing if it is not there.
fn engine_names(game: &Path) -> std::collections::BTreeSet<String> {
    let Ok(exe) = fs::read(game.join("AO_VO.exe")) else {
        return Default::default();
    };
    exe.split(|&b| !(0x20..0x7F).contains(&b))
        .filter(|s| s.len() >= 4)
        .map(|s| String::from_utf8_lossy(s).to_uppercase())
        .collect()
}

fn census(game: &Path, max_values: usize) -> Result<(), String> {
    // The start-up list names the packs and folders; fall back to the
    // shipped ones without it.
    let startup = fs::read(game.join("AO_VO.TSD"))
        .ok()
        .and_then(|d| save::Startup::parse(&d).ok());
    let pack_names: Vec<String> = match &startup {
        Some(s) => s.packs().map(String::from).collect(),
        None => ["DATA2", "DATA", "DATA3", "DATA4"]
            .map(String::from)
            .to_vec(),
    };
    let folder = |f: Folder| {
        startup
            .as_ref()
            .and_then(|s| s.folder(f.key()))
            .unwrap_or(f.default_name())
            .to_string()
    };

    let mut members: BTreeMap<String, (String, Entry)> = BTreeMap::new();
    let mut script_pack = None;
    for name in &pack_names {
        let path = game.join(format!("{name}.TCD"));
        let pack = open(&path)?;
        for entry in pack.entries() {
            if entry.kind == Kind::Tct && script_pack.is_none() {
                script_pack = Some(path.clone());
            }
            // The first pack that holds a name wins, as in the engine.
            members
                .entry(entry.path().to_uppercase())
                .or_insert_with(|| (name.clone(), entry.clone()));
        }
    }
    let script_pack = script_pack.ok_or("no pack holds scripts")?;
    let (pack, scripts) = read_scripts(&script_pack)?;
    let variables = scripts
        .iter()
        .find(|(e, _)| e.stem == "INIT")
        .map(|(_, s)| s.variable_names())
        .unwrap_or_default();
    let labels = pack.labels().cloned().unwrap_or_default();
    let names = Names {
        variables: &variables,
        labels: &labels.names,
    };

    // Commands, inline commands, and the values each argument takes.
    let mut commands: BTreeMap<String, usize> = BTreeMap::new();
    let mut inline: BTreeMap<String, usize> = BTreeMap::new();
    let mut values: BTreeMap<(String, usize), BTreeMap<String, usize>> = BTreeMap::new();
    for (_, script) in &scripts {
        for record in &script.records {
            let keyword = match record.keyword() {
                "?" => format!("?{}.{}", record.opcode, record.sub),
                k => k.to_string(),
            };
            *commands.entry(keyword.clone()).or_default() += 1;
            match &record.body {
                Body::Args(args) => {
                    for (i, arg) in args.iter().enumerate() {
                        *values
                            .entry((keyword.clone(), i))
                            .or_default()
                            .entry(script::arg_to_string(arg, &names))
                            .or_default() += 1;
                    }
                }
                Body::Text(chunks) => {
                    for chunk in chunks {
                        if let Chunk::Inline { code, .. } = chunk {
                            let name = match script::inline_name(*code) {
                                Some(n) => format!("@{n}"),
                                None => format!("@?{code:#x}"),
                            };
                            *inline.entry(name).or_default() += 1;
                        }
                    }
                }
                Body::End => {}
            }
        }
    }
    let mut by_count: Vec<_> = commands.iter().chain(&inline).collect();
    by_count.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
    let unknown = by_count.iter().filter(|(k, _)| k.contains('?')).count();
    println!(
        "records ({} scripts, {unknown} unknown commands):",
        scripts.len()
    );
    for (name, count) in &by_count {
        println!("  {count:>7} {name}");
    }
    println!("argument values:");
    for ((name, i), seen) in &values {
        println!("  {name} #{i}: {}", top(seen, max_values));
    }

    // Files the scripts name, against the packs.
    let mut used: std::collections::BTreeSet<String> = Default::default();
    let mut missing: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut total = 0;
    for (entry, script) in &scripts {
        for r in script.asset_refs() {
            total += 1;
            let path = script::resolve_path(&folder(r.folder), &r.name).to_uppercase();
            if members.contains_key(&path) {
                used.insert(path);
            } else {
                missing
                    .entry(format!("{} {path}", r.command))
                    .or_default()
                    .push(format!("{}:{:#x}", entry.stem, r.offset));
            }
        }
    }
    // Scripts are reached by label, so they all count as used.
    for (path, (_, entry)) in &members {
        if entry.kind == Kind::Tct {
            used.insert(path.clone());
        }
    }
    // The CG gallery shows TH_<name> for each SET_GM image
    // (Gallery_ShowPage, 0x4058c0).
    for (_, script) in &scripts {
        for r in script.asset_refs() {
            if r.command == "SET_GM" || r.command == "SET_GMD" {
                let path = script::resolve_path(&folder(r.folder), &r.name).to_uppercase();
                let (dir, stem) = path.rsplit_once('\\').unwrap_or(("", &path));
                used.insert(format!("{dir}\\TH_{stem}"));
            }
        }
    }
    // Files the executable opens itself: paths written in it, their `_R`
    // variants (SaveLoad_Screen, 0x40a5e0) and, for a path ending in two
    // digits, the other numbers (the digits are rewritten at run time).
    let exe_names = engine_names(game);
    let mut by_engine = 0;
    for path in members.keys() {
        if used.contains(path) {
            continue;
        }
        let base = path.strip_suffix("_R").unwrap_or(path);
        let numbered = base.len() > 2
            && base.is_char_boundary(base.len() - 2)
            && base[base.len() - 2..].bytes().all(|b| b.is_ascii_digit())
            && exe_names.iter().any(|n| {
                n.len() == base.len()
                    && n.starts_with(&base[..base.len() - 2])
                    && n[n.len() - 2..].bytes().all(|b| b.is_ascii_digit())
            });
        let stem = base.rsplit('\\').next().unwrap_or(base);
        if exe_names.contains(base) || exe_names.contains(stem) || numbered {
            by_engine += 1;
            used.insert(path.clone());
        }
    }
    if !exe_names.is_empty() {
        println!("members the executable names: {by_engine}");
    }
    println!("file references: {total}, missing: {} names", missing.len());
    for (name, sites) in &missing {
        let more = match sites.len() {
            n if n > 3 => format!(" +{}", n - 3),
            _ => String::new(),
        };
        println!(
            "  missing {name} ({}{more})",
            sites[..sites.len().min(3)].join(", ")
        );
    }
    println!("members never named by a script (the engine may still open them):");
    let mut unused: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
    for (path, (pack, entry)) in &members {
        if !used.contains(path) {
            unused
                .entry((pack.clone(), entry.dir.clone()))
                .or_default()
                .push(entry.stem.clone());
        }
    }
    for ((pack, dir), stems) in &unused {
        let shown = stems[..stems.len().min(max_values)].join(" ");
        let more = match stems.len() {
            n if n > max_values => format!(" +{} more", n - max_values),
            _ => String::new(),
        };
        println!("  {pack} {dir} {}: {shown}{more}", stems.len());
    }
    Ok(())
}
