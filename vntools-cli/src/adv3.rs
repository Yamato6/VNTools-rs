//! OverflowADV3 (Snow Radish Vacation) commands: `vntools adv3 ...`.
//!
//! The `.DAT` packs share their container with OverflowADV2, so `info` and
//! `list` are the ADV2 ones. Pictures and scripts use the ADV3 readers, and
//! pictures ADV3 does not know yet (`.anm`, `.snw`) are extracted as they are.

use std::fs;
use std::path::{Path, PathBuf};

use clap::Subcommand;
use overflow_adv2::graphic::{self as adv2_graphic, Picture};
use overflow_adv2::text::script_key;
use overflow_adv3::graphic as adv3_graphic;
use overflow_adv3::script::{self, Script};
use overflow_adv3::text::{self, Role, Translation};
use vntools_po::{Catalog, Message};

use crate::adv2::{self, extension, is_audio, matches, open};
use crate::safe_file_name;

#[derive(Subcommand)]
pub enum Command {
    /// Show the trailer and a summary of a pack.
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
    /// Extract members of a pack into a folder.
    Extract {
        /// Path to a .DAT pack.
        pack: PathBuf,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
        /// Only extract members whose name contains this text (case-insensitive).
        #[arg(short, long)]
        filter: Option<String>,
        /// Write members as stored, without LZSS decompression.
        #[arg(long, conflicts_with_all = ["png", "wav"])]
        raw: bool,
        /// Convert pictures to PNG (`.evd`, `.img`, `.chd` and the ADV2 formats).
        #[arg(long)]
        png: bool,
        /// Convert audio (.adp4, .adps) to WAV.
        #[arg(long)]
        wav: bool,
    },
    /// Convert extracted files: pictures to PNG, audio to WAV.
    Convert {
        /// Picture or audio files, as extracted from the packs.
        #[arg(required = true)]
        files: Vec<PathBuf>,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Disassemble compiled scripts (.obj), or every script in a pack.
    Disasm {
        /// .obj files, or a .DAT pack (SCRIPT.DAT).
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
    /// unknown entries, lost placeholders, and progress.
    Check {
        /// Path to SCRIPT.DAT.
        pack: PathBuf,
        /// Folder with the translated PO files.
        translation: PathBuf,
    },
}

pub fn run(command: Command) -> Result<(), String> {
    match command {
        Command::Info { pack } => adv2::info(&pack),
        Command::List { pack, filter } => adv2::list(&pack, filter.as_deref()),
        Command::Extract {
            pack,
            output,
            filter,
            raw,
            png,
            wav,
        } => extract(&pack, &output, filter.as_deref(), raw, Targets { png, wav }),
        Command::Convert { files, output } => convert(&files, &output),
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

/// Which conversions `extract` applies.
#[derive(Clone, Copy)]
struct Targets {
    png: bool,
    wav: bool,
}

impl Targets {
    fn wants(self, name: &str) -> bool {
        (self.png && is_picture(name)) || (self.wav && is_audio(name))
    }
}

/// Whether `name` is a picture this crate decodes: the ADV3 formats, then
/// the ADV2 ones (the packs mix both).
fn is_picture(name: &str) -> bool {
    matches!(extension(name).as_str(), "evd" | "img" | "chd") || adv2_graphic::is_graphic(name)
}

/// Decodes a picture: ADV3 formats first, then ADV2's.
fn decode_picture(name: &str, data: &[u8]) -> Result<Vec<Picture>, String> {
    let image = match extension(name).as_str() {
        "evd" => adv3_graphic::decode_evd(data),
        "img" => adv3_graphic::decode_img(data),
        "chd" => adv3_graphic::decode_sprite(data),
        _ => return adv2_graphic::decode(name, data).map_err(|e| e.to_string()),
    }
    .map_err(|e| e.to_string())?;
    Ok(vec![Picture {
        label: String::new(),
        position: None,
        image,
    }])
}

/// Converts one picture or audio file into `output`.
fn convert_one(output: &Path, name: &str, data: &[u8]) -> Result<(), String> {
    if is_audio(name) {
        adv2::write_audio(output, name, data)
    } else {
        let pictures = decode_picture(name, data)?;
        adv2::write_pictures(output, name, &pictures)
    }
}

fn extract(
    path: &Path,
    output: &Path,
    filter: Option<&str>,
    raw: bool,
    targets: Targets,
) -> Result<(), String> {
    let mut pack = open(path)?;
    fs::create_dir_all(output).map_err(|e| format!("{}: {e}", output.display()))?;

    let selected: Vec<_> = pack
        .entries()
        .iter()
        .filter(|e| matches(e, filter))
        .cloned()
        .collect();
    let (mut written, mut skipped, mut converted, mut failed) = (0usize, 0usize, 0usize, 0usize);
    for entry in &selected {
        let Some(name) = safe_file_name(&entry.name) else {
            eprintln!("skipping unsafe member name {:?}", entry.name);
            skipped += 1;
            continue;
        };
        let data = if raw {
            pack.read_raw(entry)
        } else {
            pack.read(entry)
        }
        .map_err(|e| e.to_string())?;
        written += 1;
        if targets.wants(name) {
            match convert_one(output, name, &data) {
                Ok(()) => {
                    converted += 1;
                    continue;
                }
                Err(e) => {
                    eprintln!("{name}: {e}; writing it unconverted");
                    failed += 1;
                }
            }
        }
        let target = output.join(name);
        fs::write(&target, data).map_err(|e| format!("{}: {e}", target.display()))?;
    }
    println!(
        "extracted {written} of {} members to {}",
        selected.len(),
        output.display()
    );
    if targets.png || targets.wav {
        println!("converted {converted} members");
    }
    if failed > 0 {
        println!("{failed} members could not be converted");
    }
    if skipped > 0 {
        println!("skipped {skipped} members with unsafe names");
    }
    Ok(())
}

fn convert(files: &[PathBuf], output: &Path) -> Result<(), String> {
    fs::create_dir_all(output).map_err(|e| format!("{}: {e}", output.display()))?;
    let mut failed = 0usize;
    for path in files {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let data = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let all = Targets {
            png: true,
            wav: true,
        };
        let result = if all.wants(&name) {
            convert_one(output, &name, &data)
        } else {
            Err("not a picture or audio format this tool converts".to_owned())
        };
        if let Err(e) = result {
            eprintln!("{}: {e}", path.display());
            failed += 1;
        }
    }
    println!(
        "converted {} of {} files to {}",
        files.len() - failed,
        files.len(),
        output.display()
    );
    if failed > 0 {
        return Err(format!("{failed} files could not be converted"));
    }
    Ok(())
}

fn disasm(inputs: &[PathBuf], output: Option<&Path>) -> Result<(), String> {
    if let Some(dir) = output {
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let mut count = 0usize;
    let mut emit = |name: &str, data: &[u8]| -> Result<(), String> {
        let parsed = Script::parse(data).map_err(|e| format!("{name}: {e}"))?;
        let listing = script::disassemble(&parsed);
        match output {
            Some(dir) => {
                let target = dir.join(format!("{name}.txt"));
                fs::write(&target, listing).map_err(|e| format!("{}: {e}", target.display()))?;
            }
            None => println!("; {name}\n{listing}"),
        }
        count += 1;
        Ok(())
    };
    for input in inputs {
        if extension(&input.to_string_lossy()) == "dat" {
            let mut pack = open(input)?;
            let entries = pack.entries().to_vec();
            for entry in entries.iter().filter(|e| extension(&e.name) == "obj") {
                let Some(name) = safe_file_name(&entry.name) else {
                    eprintln!("skipping unsafe member name {:?}", entry.name);
                    continue;
                };
                let data = pack.read(entry).map_err(|e| e.to_string())?;
                emit(name, &data)?;
            }
        } else {
            let data = fs::read(input).map_err(|e| format!("{}: {e}", input.display()))?;
            let name = input
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            emit(&name, &data)?;
        }
    }
    if let Some(dir) = output {
        println!("disassembled {count} scripts to {}", dir.display());
    }
    Ok(())
}

/// Every script of a pack, as `(member name, script)`.
fn read_scripts(path: &Path) -> Result<Vec<(String, Script)>, String> {
    let mut pack = open(path)?;
    let entries = pack.entries().to_vec();
    let mut scripts = Vec::new();
    for entry in entries.iter().filter(|e| extension(&e.name) == "obj") {
        let data = pack
            .read(entry)
            .map_err(|e| format!("{}: {e}", entry.name))?;
        let parsed = Script::parse(&data).map_err(|e| format!("{}: {e}", entry.name))?;
        scripts.push((entry.name.clone(), parsed));
    }
    if scripts.is_empty() {
        return Err(format!(
            "{}: no scripts (.obj) in this pack",
            path.display()
        ));
    }
    Ok(scripts)
}

/// The PO catalog of one script, with empty translations.
fn catalog(name: &str, key: &str, script: &Script, language: &str) -> Catalog {
    let mut catalog = Catalog {
        header_comments: vec![format!("Text of {name}, extracted by vntools.")],
        ..Catalog::default()
    };
    for (field, value) in [
        ("Project-Id-Version", key),
        ("MIME-Version", "1.0"),
        ("Content-Type", "text/plain; charset=UTF-8"),
        ("Content-Transfer-Encoding", "8bit"),
        ("Language", language),
        ("X-Generator", "vntools"),
    ] {
        catalog.set_header_field(field, value);
    }
    for entry in text::analyze(script) {
        let Some(original) = script.text(entry.index) else {
            continue;
        };
        let roles: Vec<&str> = entry.roles.iter().map(|r| Role::name(*r)).collect();
        let mut comments = vec![roles.join(", ")];
        if let Some(speaker) = entry.speaker.and_then(|n| script.text(n)) {
            comments.push(format!("speaker: {speaker}"));
        }
        catalog.messages.push(Message {
            context: Some(format!("{key}:{}", entry.index)),
            id: original,
            extracted_comments: comments,
            references: vec![format!("{name}:{}", entry.first_use)],
            ..Message::default()
        });
    }
    catalog
}

fn text_export(pack: &Path, output: &Path, lang: &str, force: bool) -> Result<(), String> {
    let scripts = read_scripts(pack)?;
    let catalogs: Vec<(PathBuf, Catalog)> = scripts
        .iter()
        .map(|(name, script)| {
            let key = script_key(name);
            let file = output.join(format!("{key}.po"));
            let catalog = catalog(name, &key, script, lang);
            (file, catalog)
        })
        .collect();
    crate::write_catalogs(output, catalogs, force)
}

/// Loads every `.po` file of a folder (not its subfolders), in name order.
/// Problems with the files are returned as text.
fn load_translations(dir: &Path) -> Result<(Translation, Vec<String>), String> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("po")))
        .collect();
    files.sort();

    let mut translation = Translation::new();
    let mut issues = Vec::new();
    for file in files {
        let shown = file.display().to_string();
        let parsed = fs::read_to_string(&file)
            .map_err(|e| e.to_string())
            .and_then(|text| Catalog::parse(&text).map_err(|e| e.to_string()));
        let catalog = match parsed {
            Ok(catalog) => catalog,
            Err(error) => {
                issues.push(format!("{shown}: {error}"));
                continue;
            }
        };
        for m in &catalog.messages {
            let context = m.context.as_deref().unwrap_or("");
            let parsed = context
                .rsplit_once(':')
                .and_then(|(s, i)| Some((s, i.parse::<u16>().ok()?)))
                .filter(|(s, _)| !s.is_empty());
            let Some((script, index)) = parsed else {
                issues.push(format!(
                    "{shown}: context {context:?} is not <script>:<index>"
                ));
                continue;
            };
            if !m.is_translated() {
                continue;
            }
            // A line break typed in a PO editor is the engine's `\n` marker.
            let text = m.string.replace("\r\n", "\n").replace('\n', "\\n");
            translation.insert(script, index, m.id.clone(), text);
        }
    }
    Ok((translation, issues))
}

fn text_check(pack: &Path, dir: &Path) -> Result<(), String> {
    let scripts = read_scripts(pack)?;
    let (translation, mut issues) = load_translations(dir)?;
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
            rows.push((script_key(name), progress));
        }
        issues.extend(found.iter().map(ToString::to_string));
    }
    for issue in &issues {
        eprintln!("{issue}");
    }
    for (key, p) in &rows {
        println!(
            "{key:<12} {:>5} / {:<5} {:>3}%",
            p.translated,
            p.total,
            adv2::percent(p.translated, p.total)
        );
    }
    println!(
        "translated {translated} of {total} texts ({}%) in {} scripts",
        adv2::percent(translated, total),
        rows.len()
    );
    if issues.is_empty() {
        Ok(())
    } else {
        Err(format!("{} problems found", issues.len()))
    }
}
