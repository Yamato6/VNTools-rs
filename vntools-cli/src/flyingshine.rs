//! FlyingShine's FS engine (CROSS†CHANNEL): `vntools fs ...`.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};

use clap::Subcommand;
use flyingshine_fs::text::{self, Translation};
use flyingshine_fs::{Arg, Entry, Mode, NewMember, Pack, PackWriter, Script, Statement};
use serde_json::{Value, json};

use crate::adv2::percent;
use crate::{safe_file_name, safe_member_path};

/// Written next to extracted members: the pack's mode and member order,
/// read back by `pack`. Same file and layout as the Python VNTools, so
/// folders extracted by either tool repack with the other.
const INFO_FILE: &str = "_pdinfo.json";

#[derive(Subcommand)]
pub enum Command {
    /// List the members of a .pd pack.
    List {
        /// Path to a .pd pack.
        pack: PathBuf,
        /// Only list members whose name contains this text (case-insensitive).
        #[arg(short, long)]
        filter: Option<String>,
    },
    /// Extract members into a folder, with _pdinfo.json (mode and order)
    /// for `pack`.
    Extract {
        /// Path to a .pd pack.
        pack: PathBuf,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
        /// Only extract members whose name contains this text (case-insensitive).
        #[arg(short, long)]
        filter: Option<String>,
    },
    /// Pack a folder (subfolders included) into a .pd pack. Members listed
    /// in _pdinfo.json keep their order; new files follow, sorted by name.
    Pack {
        /// Folder to pack.
        folder: PathBuf,
        /// The .pd pack to write (replaced only once it is complete).
        #[arg(short, long)]
        output: PathBuf,
        /// PackOnly or PackPlus; by default the mode in _pdinfo.json, or PackPlus.
        #[arg(short, long, value_parser = parse_mode)]
        mode: Option<Mode>,
    },
    /// List every script of script.pd (one <name>.txt per .dsf), line by
    /// line, as the engine classifies it: text, command and arguments,
    /// label, comment.
    Disasm {
        /// Path to script.pd.
        pack: PathBuf,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Export the scripts' text for translation, or check a translation.
    #[command(subcommand)]
    Text(TextCommand),
}

#[derive(Subcommand)]
pub enum TextCommand {
    /// Write one PO file per script with its text lines and > lines, ready
    /// for translation.
    Export {
        /// Path to script.pd.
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
    /// unknown entries, text Shift-JIS cannot hold, lines and scripts too
    /// long for the engine, and progress.
    Check {
        /// Path to script.pd.
        pack: PathBuf,
        /// Folder with the translated PO files.
        translation: PathBuf,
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
        Command::Pack {
            folder,
            output,
            mode,
        } => pack(&folder, &output, mode),
        Command::Disasm { pack, output } => disasm(&pack, &output),
        Command::Text(TextCommand::Export {
            pack,
            output,
            lang,
            force,
        }) => text_export(&pack, &output, &lang, force),
        Command::Text(TextCommand::Check { pack, translation }) => text_check(&pack, &translation),
    }
}

fn parse_mode(text: &str) -> Result<Mode, String> {
    Mode::from_name(text).ok_or_else(|| format!("{text:?} is not PackOnly or PackPlus"))
}

fn open(path: &Path) -> Result<Pack<std::io::BufReader<File>>, String> {
    let pack = Pack::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !pack.padding_is_zero() {
        eprintln!("warning: {}: header padding is not zero", path.display());
    }
    Ok(pack)
}

fn matches(entry: &Entry, filter: Option<&str>) -> bool {
    filter.is_none_or(|f| entry.name.to_lowercase().contains(&f.to_lowercase()))
}

fn list(path: &Path, filter: Option<&str>) -> Result<(), String> {
    let pack = open(path)?;
    println!(
        "{}: {} members ({})",
        path.display(),
        pack.entries().len(),
        pack.mode()
    );
    let mut total = 0;
    for entry in pack.entries().iter().filter(|e| matches(e, filter)) {
        println!("{:>12}  {}", entry.size, entry.name);
        total += entry.size;
    }
    println!("total: {total} bytes");
    Ok(())
}

fn extract(path: &Path, output: &Path, filter: Option<&str>) -> Result<(), String> {
    let mut pack = open(path)?;
    let entries: Vec<Entry> = pack
        .entries()
        .iter()
        .filter(|e| matches(e, filter))
        .cloned()
        .collect();
    fs::create_dir_all(output).map_err(|e| format!("{}: {e}", output.display()))?;
    for entry in &entries {
        let name = entry.name.replace('\\', "/");
        let (dirs, file) = safe_member_path(&name)
            .ok_or_else(|| format!("unsafe member name {:?}", entry.name))?;
        let folder: PathBuf = dirs.iter().fold(output.to_path_buf(), |p, d| p.join(d));
        fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        let data = pack.read(entry).map_err(|e| e.to_string())?;
        let target = folder.join(file);
        fs::write(&target, data).map_err(|e| format!("{}: {e}", target.display()))?;
    }

    // A full extraction records the order; a partial one keeps the order of
    // an earlier full extraction into the same folder.
    let order = if filter.is_none() {
        Some(pack.entries().iter().map(|e| e.name.clone()).collect())
    } else {
        read_info(output).and_then(|(_, order)| order)
    };
    let mut info = json!({ "mode": pack.mode().name() });
    if let Some(order) = order {
        info["order"] = json!(order);
    }
    let info_path = output.join(INFO_FILE);
    fs::write(&info_path, to_json(&info)).map_err(|e| format!("{}: {e}", info_path.display()))?;
    println!(
        "extracted {} of {} members ({}) to {}",
        entries.len(),
        pack.entries().len(),
        pack.mode(),
        output.display()
    );
    Ok(())
}

/// JSON with one-space indents, as Python's `json.dumps(indent=1)`.
fn to_json(value: &Value) -> String {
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

/// The mode and order of `_pdinfo.json`, if the file is there and valid.
fn read_info(folder: &Path) -> Option<(Mode, Option<Vec<String>>)> {
    let text = fs::read_to_string(folder.join(INFO_FILE)).ok()?;
    let value: Value = serde_json::from_str(&text).ok()?;
    let mode = Mode::from_name(value.get("mode")?.as_str()?)?;
    let order = value.get("order").and_then(|order| {
        order
            .as_array()?
            .iter()
            .map(|name| name.as_str().map(str::to_owned))
            .collect()
    });
    Some((mode, order))
}

/// Every file under `folder` by its `/`-separated relative name.
fn collect(
    folder: &Path,
    prefix: &str,
    files: &mut BTreeMap<String, PathBuf>,
) -> Result<(), String> {
    let read = fs::read_dir(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    for item in read {
        let item = item.map_err(|e| format!("{}: {e}", folder.display()))?;
        let path = item.path();
        let name = item
            .file_name()
            .into_string()
            .map_err(|_| format!("{}: name is not Unicode", path.display()))?;
        let name = format!("{prefix}{name}");
        let kind = item
            .file_type()
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if kind.is_dir() {
            collect(&path, &format!("{name}/"), files)?;
        } else if name != INFO_FILE {
            files.insert(name, path);
        }
    }
    Ok(())
}

fn pack(folder: &Path, output: &Path, mode: Option<Mode>) -> Result<(), String> {
    let info = read_info(folder);
    let (mode, source) = match (mode, &info) {
        (Some(mode), _) => (mode, "given"),
        (None, Some((mode, _))) => (*mode, INFO_FILE),
        (None, None) => (Mode::PackPlus, "default"),
    };

    let mut on_disk = BTreeMap::new();
    collect(folder, "", &mut on_disk)?;
    let mut files = Vec::new();
    if let Some((_, Some(order))) = &info {
        for name in order {
            if let Some(path) = on_disk.remove(&name.replace('\\', "/")) {
                files.push((name.clone(), path));
            }
        }
    }
    files.extend(on_disk);
    if files.is_empty() {
        return Err(format!("{}: no files to pack", folder.display()));
    }

    let members = files
        .iter()
        .map(|(name, path)| {
            let size = fs::metadata(path)
                .map_err(|e| format!("{}: {e}", path.display()))?
                .len();
            Ok(NewMember {
                name: name.clone(),
                size,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;

    // Write next to the target and rename at the end, so a failure never
    // leaves a half-written pack in place of a good one.
    let mut temporary = output.as_os_str().to_owned();
    temporary.push(".tmp");
    let temporary = PathBuf::from(temporary);
    let result = (|| {
        let out = File::create(&temporary).map_err(|e| format!("{}: {e}", temporary.display()))?;
        let mut writer =
            PackWriter::new(BufWriter::new(out), mode, members).map_err(|e| e.to_string())?;
        for (name, path) in &files {
            let data = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
            writer
                .write_member(&data)
                .map_err(|e| format!("{name}: {e}"))?;
        }
        writer.finish().map_err(|e| e.to_string())?;
        fs::rename(&temporary, output).map_err(|e| format!("{}: {e}", output.display()))
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result?;
    println!(
        "packed {} members ({mode}, from {source}) into {}",
        files.len(),
        output.display()
    );
    Ok(())
}

fn sjis(bytes: &[u8]) -> std::borrow::Cow<'_, str> {
    encoding_rs::SHIFT_JIS.decode_without_bom_handling(bytes).0
}

/// One statement as a listing line (without the line number).
fn describe(statement: &Statement, line: &[u8]) -> String {
    match statement {
        Statement::Blank => String::new(),
        Statement::Comment(text) => format!("{:8}{}", "comment", sjis(text)),
        Statement::Label(name) => format!("{:8}{}", "label", sjis(name)),
        Statement::Text(text) => format!("{:8}{}", "text", sjis(text)),
        Statement::TextGt(text) => format!("{:8}{}", "text>", sjis(text)),
        Statement::Command(c) => {
            let mut out = format!("{:8}", c.op.keyword());
            let shown = if c.then.is_some() && c.op.keyword() == "IF" {
                &c.args[..3]
            } else {
                &c.args[..]
            };
            let mut args: Vec<String> = shown
                .iter()
                .map(|arg| match arg {
                    Arg::Int(n) => n.to_string(),
                    Arg::Str(s) => sjis(s).into_owned(),
                })
                .collect();
            if c.op.keyword() == "$" {
                // Written as in the script: `$A = 1`, `$A = $B`.
                out.clear();
                for (i, arg) in args.iter_mut().enumerate() {
                    if i == 0 || (i == 2 && c.format == 1) {
                        arg.insert(0, '$');
                    }
                }
            }
            out.push_str(&args.join(" "));
            if let Some(then) = c.then {
                // The tail is always shorter than the line, so this ends.
                let tail = &line[then..];
                let then = describe(&Statement::parse(tail), tail);
                let (keyword, rest) = then.split_once(' ').unwrap_or((&then, ""));
                out.push_str(&format!("  then: {keyword} {}", rest.trim_start()));
                return out.trim_end().to_owned();
            }
            if !c.rest.iter().all(u8::is_ascii_whitespace) {
                out.push_str(&format!("  ignored: {:?}", sjis(c.rest).trim()));
            }
            out.trim_end().to_owned()
        }
    }
}

fn disasm(path: &Path, output: &Path) -> Result<(), String> {
    let scripts = read_scripts(path)?;
    fs::create_dir_all(output).map_err(|e| format!("{}: {e}", output.display()))?;
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for (entry, script) in &scripts {
        let stem = entry.name.rsplit_once('.').map_or(&*entry.name, |(s, _)| s);
        let stem = safe_file_name(stem)
            .ok_or_else(|| format!("refusing unsafe member name {:?}", entry.name))?;
        let mut text = String::new();
        for (number, line) in script.lines.iter().enumerate() {
            let statement = line.statement();
            let kind = match &statement {
                Statement::Command(c) => c.op.keyword(),
                Statement::Text(_) => "text",
                Statement::TextGt(_) => "text>",
                _ => "",
            };
            if !kind.is_empty() {
                *counts.entry(kind.to_owned()).or_default() += 1;
            }
            let listing = describe(&statement, &line.body);
            text.push_str(format!("{:>5}  {listing}", number + 1).trim_end());
            text.push('\n');
        }
        let target = output.join(format!("{stem}.txt"));
        fs::write(&target, text).map_err(|e| format!("{}: {e}", target.display()))?;
    }
    println!(
        "disassembled {} scripts to {}",
        scripts.len(),
        output.display()
    );
    let mut counts: Vec<_> = counts.into_iter().collect();
    counts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    for (kind, count) in counts {
        println!("{count:>8}  {kind}");
    }
    Ok(())
}

/// The `.dsf` scripts of script.pd, parsed, in pack order.
fn read_scripts(path: &Path) -> Result<Vec<(Entry, Script)>, String> {
    let mut pack = open(path)?;
    let entries: Vec<Entry> = pack
        .entries()
        .iter()
        .filter(|e| e.name.to_lowercase().ends_with(".dsf"))
        .cloned()
        .collect();
    if entries.is_empty() {
        return Err(format!("{}: no .dsf scripts", path.display()));
    }
    entries
        .into_iter()
        .map(|entry| {
            let data = pack.read(&entry).map_err(|e| e.to_string())?;
            Ok((entry, Script::parse(&data)))
        })
        .collect()
}

fn text_export(pack: &Path, output: &Path, lang: &str, force: bool) -> Result<(), String> {
    let scripts = read_scripts(pack)?;
    let catalogs = scripts
        .iter()
        .map(|(entry, script)| {
            let file = output.join(format!("{}.po", text::script_key(&entry.name)));
            (file, text::export(&entry.name, script, lang))
        })
        .collect();
    crate::write_catalogs(output, catalogs, force)
}

fn text_check(pack: &Path, dir: &Path) -> Result<(), String> {
    let scripts = read_scripts(pack)?;
    let (translation, mut issues) =
        Translation::load_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    issues.extend(translation.unknown_scripts(scripts.iter().map(|(e, _)| e.name.as_str())));

    let (mut total, mut translated) = (0, 0);
    let mut rows = Vec::new();
    for (entry, script) in &scripts {
        let (_, progress, found) = translation.apply(&entry.name, script);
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
