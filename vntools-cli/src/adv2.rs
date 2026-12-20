//! OverflowADV2 (Pure Mail) commands: `vntools adv2 ...`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use clap::Subcommand;
use overflow_adv2::graphic::{self, Picture};
use overflow_adv2::pack::Layout;
use overflow_adv2::text::{self, Library, Translation};
use overflow_adv2::{Entry, Image, Pack, PixelFormat, Script, audio, lzfile, pmc, script};

use crate::{safe_file_name, wav};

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
        /// Convert images to PNG.
        #[arg(long)]
        png: bool,
        /// Convert audio (.adp4, .adps) to WAV, at the pack's build rate,
        /// and write MIDI music (.midd) as .mid.
        #[arg(long)]
        wav: bool,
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
        /// Name engine functions as build 201 (Pleasure Box) does, for loose
        /// .obj files; a pack's own build is detected.
        #[arg(long)]
        build_201: bool,
    },
    /// Export the scripts' text for translation, or check a translation.
    #[command(subcommand)]
    Text(TextCommand),
    /// Convert extracted files: images to PNG, audio to WAV, MIDI music
    /// (.midd) to .mid. `.LZ` files (the build 201 extras) are unpacked first.
    Convert {
        /// Image or audio files, as extracted from the packs, or `.LZ` files.
        #[arg(required = true)]
        files: Vec<PathBuf>,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
        /// Sample rate of the audio: 44100 for Pure Mail, 22050 for build
        /// 201 (Pleasure Box). The files do not store it.
        #[arg(long, default_value_t = audio::SAMPLE_RATE)]
        rate: u32,
    },
    /// Show the global save state of build 201 (Pleasure Box): the flags,
    /// read and switch records, and the script stamp in `SAVE\*99.SAV`.
    Save {
        /// The game's SAVE folder.
        folder: PathBuf,
        /// SCRIPT.DAT, to name the scripts of the records and check the
        /// stamp in SAVETM99.SAV.
        #[arg(short, long)]
        pack: Option<PathBuf>,
    },
    /// Unpack Pure Mail Checker characters (`OMAKE\pmc\*.pmc`, build 201
    /// extras): a folder per file with the picture as PNG, the voices as WAV
    /// and the lines in `lines.txt`.
    Pmc {
        /// `.pmc` files.
        #[arg(required = true)]
        files: Vec<PathBuf>,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
    },
}

#[derive(Subcommand)]
pub enum TextCommand {
    /// Write one PO file per script with the text shown to the player
    /// (dialogue, names, choices, chat, mail...), ready for translation.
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
        Command::Info { pack } => info(&pack),
        Command::List { pack, filter } => list(&pack, filter.as_deref()),
        Command::Extract {
            pack,
            output,
            filter,
            raw,
            png,
            wav,
        } => extract(&pack, &output, filter.as_deref(), raw, Targets { png, wav }),
        Command::Convert {
            files,
            output,
            rate,
        } => convert(&files, &output, rate),
        Command::Disasm {
            inputs,
            output,
            build_201,
        } => {
            let layout = if build_201 {
                Layout::Adv201
            } else {
                Layout::Adv2
            };
            disasm(&inputs, output.as_deref(), layout)
        }
        Command::Text(TextCommand::Export {
            pack,
            output,
            lang,
            force,
        }) => text_export(&pack, &output, &lang, force),
        Command::Text(TextCommand::Check { pack, translation }) => text_check(&pack, &translation),
        Command::Save { folder, pack } => save_info(&folder, pack.as_deref()),
        Command::Pmc { files, output } => pmc_unpack(&files, &output),
    }
}

pub(crate) fn open(path: &Path) -> Result<Pack<std::io::BufReader<fs::File>>, String> {
    Pack::open(path).map_err(|e| format!("{}: {e}", path.display()))
}

pub(crate) fn matches(entry: &Entry, filter: Option<&str>) -> bool {
    filter.is_none_or(|f| entry.name.to_lowercase().contains(&f.to_lowercase()))
}

pub(crate) fn extension(name: &str) -> String {
    Path::new(name)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

pub(crate) fn info(path: &Path) -> Result<(), String> {
    let pack = open(path)?;
    let trailer = pack.trailer();
    println!("pack:          {}", path.display());
    println!("entries:       {}", pack.entries().len());
    println!("data end:      {:#x}", pack.data_end());
    println!(
        "index:         {} bytes packed, {} unpacked",
        trailer.index_packed_size, trailer.index_size
    );
    println!("layout:        {:?}", pack.layout());
    if let Some(word) = trailer.unknown {
        println!("trailer word3: {word:#010x} (unknown)");
    }

    let mut by_ext: BTreeMap<String, (usize, u64)> = BTreeMap::new();
    for entry in pack.entries() {
        let slot = by_ext.entry(extension(&entry.name)).or_default();
        slot.0 += 1;
        slot.1 += u64::from(entry.size);
    }
    println!("by extension:");
    for (ext, (count, bytes)) in by_ext {
        println!("  .{ext:<6} {count:>6} files {bytes:>12} bytes");
    }
    Ok(())
}

pub(crate) fn list(path: &Path, filter: Option<&str>) -> Result<(), String> {
    let pack = open(path)?;
    println!(
        "{:<40} {:>8} {:>10} {:>10} {:>10}",
        "name", "header", "offset", "packed", "size"
    );
    for entry in pack.entries().iter().filter(|e| matches(e, filter)) {
        let header: String = entry.header.iter().map(|b| format!("{b:02x}")).collect();
        println!(
            "{:<40} {header:>8} {:>10x} {:>10} {:>10}",
            entry.name, entry.offset, entry.packed_size, entry.size
        );
    }
    Ok(())
}

/// Which conversions `extract` applies.
#[derive(Clone, Copy)]
struct Targets {
    png: bool,
    wav: bool,
}

impl Targets {
    const ALL: Self = Self {
        png: true,
        wav: true,
    };

    fn wants(self, name: &str) -> bool {
        (self.png && graphic::is_graphic(name)) || (self.wav && (is_audio(name) || is_midi(name)))
    }
}

pub(crate) fn is_audio(name: &str) -> bool {
    matches!(extension(name).as_str(), "adp4" | "adps")
}

/// Build 201 MIDI music, written out as `.mid`.
fn is_midi(name: &str) -> bool {
    extension(name) == "midd"
}

fn extract(
    path: &Path,
    output: &Path,
    filter: Option<&str>,
    raw: bool,
    targets: Targets,
) -> Result<(), String> {
    let mut pack = open(path)?;
    let rate = pack.layout().sample_rate();
    fs::create_dir_all(output).map_err(|e| format!("{}: {e}", output.display()))?;

    let selected: Vec<Entry> = pack
        .entries()
        .iter()
        .filter(|e| matches(e, filter))
        .cloned()
        .collect();
    let mut written = 0usize;
    let mut skipped = 0usize;
    let mut converted = 0usize;
    let mut failed = 0usize;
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
            match convert_one(output, name, &data, rate) {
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

fn convert(files: &[PathBuf], output: &Path, rate: u32) -> Result<(), String> {
    fs::create_dir_all(output).map_err(|e| format!("{}: {e}", output.display()))?;
    let mut failed = 0usize;
    for path in files {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let data = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let result = if extension(&name) == "lz" {
            convert_lz(output, &data, rate)
        } else if Targets::ALL.wants(&name) {
            convert_one(output, &name, &data, rate)
        } else {
            Err("not an image or audio format this tool converts".to_owned())
        };
        match result {
            Ok(()) => {}
            Err(e) => {
                eprintln!("{}: {e}", path.display());
                failed += 1;
            }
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

fn disasm(inputs: &[PathBuf], output: Option<&Path>, loose: Layout) -> Result<(), String> {
    if let Some(dir) = output {
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let mut count = 0usize;
    let mut emit = |name: &str, data: &[u8], layout: Layout| -> Result<(), String> {
        let parsed = Script::parse(data).map_err(|e| format!("{name}: {e}"))?;
        let listing = script::disassemble_in(&parsed, layout);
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
            let layout = pack.layout();
            let entries = pack.entries().to_vec();
            for entry in entries.iter().filter(|e| extension(&e.name) == "obj") {
                let Some(name) = safe_file_name(&entry.name) else {
                    eprintln!("skipping unsafe member name {:?}", entry.name);
                    continue;
                };
                let data = pack.read(entry).map_err(|e| e.to_string())?;
                emit(name, &data, layout)?;
            }
        } else {
            let data = fs::read(input).map_err(|e| format!("{}: {e}", input.display()))?;
            let name = input
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            emit(&name, &data, loose)?;
        }
    }
    if let Some(dir) = output {
        println!("disassembled {count} scripts to {}", dir.display());
    }
    Ok(())
}

/// Every script of a pack, as `(member name, script)`.
/// The scripts of a pack, with the pack's layout (it decides the engine
/// functions' text roles).
fn read_scripts(path: &Path) -> Result<(Vec<(String, Script)>, Layout), String> {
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
    Ok((scripts, pack.layout()))
}

fn text_export(pack: &Path, output: &Path, lang: &str, force: bool) -> Result<(), String> {
    let (scripts, layout) = read_scripts(pack)?;
    let library = Library::from_scripts_in(scripts.iter().map(|(_, s)| s), layout);
    let catalogs: Vec<(PathBuf, _)> = scripts
        .iter()
        .map(|(name, script)| {
            let file = output.join(format!("{}.po", text::script_key(name)));
            (file, text::export(name, script, &library, lang))
        })
        .collect();
    crate::write_catalogs(output, catalogs, force)
}

fn text_check(pack: &Path, dir: &Path) -> Result<(), String> {
    let (mut scripts, layout) = read_scripts(pack)?;
    let library = Library::from_scripts_in(scripts.iter().map(|(_, s)| s), layout);
    let (translation, mut issues) =
        Translation::load_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    issues.extend(translation.unknown_scripts(scripts.iter().map(|(n, _)| n.as_str())));

    let (mut total, mut translated) = (0, 0);
    let mut rows = Vec::new();
    for (name, script) in &mut scripts {
        let (progress, found) = translation.apply(name, script, &library);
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

pub(crate) fn percent(part: usize, whole: usize) -> usize {
    (part * 100).checked_div(whole).unwrap_or(0)
}

/// Unpacks each `.pmc` file into `output/<file stem>/`.
fn pmc_unpack(files: &[PathBuf], output: &Path) -> Result<(), String> {
    for path in files {
        let data = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let character =
            pmc::Character::read(&data).map_err(|e| format!("{}: {e}", path.display()))?;
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let dir = output.join(&stem);
        fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        write_png(&dir.join("picture.png"), &character.picture, None)
            .map_err(|e| format!("{}: {e}", dir.display()))?;
        let mut listing = format!("name\t{}\n", character.name);
        let mut voices = 0usize;
        for line in &character.lines {
            let label = format!("{:02}_{}", line.index, line.event().label());
            if let Some(voice) = &line.voice {
                let target = dir.join(format!("{label}.wav"));
                fs::write(&target, voice).map_err(|e| format!("{}: {e}", target.display()))?;
                voices += 1;
            }
            listing.push_str(&format!("{label}\t{}\n", line.text.replace('\n', "\\n")));
        }
        let target = dir.join("lines.txt");
        fs::write(&target, listing).map_err(|e| format!("{}: {e}", target.display()))?;
        println!(
            "{stem}: {} ({} lines, {voices} voices)",
            character.name,
            character.lines.len()
        );
    }
    Ok(())
}

/// Unpacks an `.LZ` file into `output`: converted when it holds an image or
/// audio file, written as is otherwise.
fn convert_lz(output: &Path, data: &[u8], rate: u32) -> Result<(), String> {
    let (header, file) = lzfile::read(data).map_err(|e| e.to_string())?;
    let name = safe_file_name(&header.name)
        .ok_or_else(|| format!("unsafe file name {:?}", header.name))?;
    if Targets::ALL.wants(name) {
        convert_one(output, name, &file, rate)
    } else {
        let target = output.join(name);
        fs::write(&target, file).map_err(|e| format!("{}: {e}", target.display()))
    }
}

/// Converts one image or audio file into `output`; audio plays at `rate` Hz.
fn convert_one(output: &Path, name: &str, data: &[u8], rate: u32) -> Result<(), String> {
    if is_midi(name) {
        audio::check_midd(data).map_err(|e| e.to_string())?;
        let target = output.join(format!("{name}.mid"));
        fs::write(&target, data).map_err(|e| format!("{}: {e}", target.display()))
    } else if is_audio(name) {
        write_audio(output, name, data, rate)
    } else {
        let pictures = graphic::decode(name, data).map_err(|e| e.to_string())?;
        write_pictures(output, name, &pictures)
    }
}

/// Writes `<name>.wav` at `rate` Hz. Music (`.adps`) becomes intro + loop
/// in one file, with the loop marked in a `smpl` chunk.
pub(crate) fn write_audio(output: &Path, name: &str, data: &[u8], rate: u32) -> Result<(), String> {
    let (samples, channels, sample_loop) = if extension(name) == "adps" {
        let music = audio::decode_adps(data).map_err(|e| e.to_string())?;
        let start = (music.intro.len() / 2) as u32;
        let frames = ((music.intro.len() + music.looped.len()) / 2) as u32;
        let mut samples = music.intro;
        samples.extend_from_slice(&music.looped);
        let sample_loop = (frames > start).then(|| wav::Loop {
            start,
            end: frames - 1,
        });
        (samples, 2, sample_loop)
    } else {
        let samples = audio::decode_adp4(data).map_err(|e| e.to_string())?;
        (samples, 1, None)
    };
    let target = output.join(format!("{name}.wav"));
    let file = fs::File::create(&target).map_err(|e| format!("{}: {e}", target.display()))?;
    let mut out = std::io::BufWriter::new(file);
    wav::write(&mut out, &samples, channels, rate, sample_loop)
        .and_then(|()| std::io::Write::flush(&mut out))
        .map_err(|e| format!("{}: {e}", target.display()))
}

/// Writes `<name>.png`, or `<name>.<label>.png` for each animation frame.
/// The original extension stays in the name because several formats share
/// a stem (`HIRO03_1.cgg`, `HIRO03_1.cgm`, `HIRO03_1.CRGB`, ...).
pub(crate) fn write_pictures(
    output: &Path,
    name: &str,
    pictures: &[Picture],
) -> Result<(), String> {
    for picture in pictures {
        let file = if picture.label.is_empty() {
            format!("{name}.png")
        } else {
            format!("{name}.{}.png", picture.label)
        };
        let target = output.join(file);
        write_png(&target, &picture.image, picture.position)
            .map_err(|e| format!("{}: {e}", target.display()))?;
    }
    Ok(())
}

/// Encodes `image` as an 8-bit PNG. A screen position, when known, is
/// stored in a `vntools:position` text chunk as `x,y`.
pub(crate) fn write_png(
    path: &Path,
    image: &Image,
    position: Option<(u32, u32)>,
) -> Result<(), String> {
    let file = fs::File::create(path).map_err(|e| e.to_string())?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), image.width, image.height);
    encoder.set_color(match image.format {
        PixelFormat::Rgb8 => png::ColorType::Rgb,
        PixelFormat::Rgba8 => png::ColorType::Rgba,
        PixelFormat::Gray8 => png::ColorType::Grayscale,
    });
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    if let Some((x, y)) = position {
        encoder
            .add_text_chunk("vntools:position".into(), format!("{x},{y}"))
            .map_err(|e| e.to_string())?;
    }
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer
        .write_image_data(&image.pixels)
        .map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())
}

/// Reads a file of the SAVE folder; `None` if it is not there.
fn read_save_file(folder: &Path, name: &str) -> Result<Option<Vec<u8>>, String> {
    let path = folder.join(name);
    if !path.exists() {
        return Ok(None);
    }
    fs::read(&path)
        .map(Some)
        .map_err(|e| format!("{}: {e}", path.display()))
}

fn save_info(folder: &Path, pack: Option<&Path>) -> Result<(), String> {
    use overflow_adv2::save::{self, Flags};
    fn fail(name: &'static str) -> impl Fn(save::SaveError) -> String {
        move |e| format!("{name}: {e}")
    }
    let scripts: BTreeMap<u16, (String, Script)> = match pack {
        Some(p) => read_scripts(p)?
            .0
            .into_iter()
            .map(|(name, s)| (s.id, (name, s)))
            .collect(),
        None => BTreeMap::new(),
    };
    let script_name = |id: u16| {
        scripts.get(&id).map_or_else(
            || format!("script {id:04x}"),
            |(n, _)| format!("{n} ({id:04x})"),
        )
    };

    if let Some(stamp) = read_save_file(folder, "SAVETM99.SAV")? {
        let hex: String = stamp.iter().map(|b| format!("{b:02x}")).collect();
        print!("SAVETM99.SAV: stamp {hex}");
        if let Some(level) = save::patch_level(&stamp) {
            print!(", patch [{level}]");
        }
        if let Some(p) = pack {
            // The engine takes the stamp from SUB.DAT when it is installed.
            let sub = p.with_file_name("SUB.DAT");
            let head_of = if sub.exists() { sub } else { p.to_path_buf() };
            let head = fs::read(&head_of).map_err(|e| format!("{}: {e}", head_of.display()))?;
            let head = &head[..head.len().min(save::STAMP_LEN)];
            if save::stamp_matches(&stamp, head) {
                print!(", matches {}", head_of.display());
            } else {
                print!(
                    ", does not match {} (the game resets the read state)",
                    head_of.display()
                );
            }
        }
        println!();
    }

    if let Some(data) = read_save_file(folder, "SAVEFL99.SAV")? {
        let flags = Flags::parse(&data).map_err(fail("SAVEFL99.SAV"))?;
        let set: Vec<_> = flags.nonzero().collect();
        println!("SAVEFL99.SAV: {} slots set", set.len());
        for (slot, value) in set {
            let note = if save::engine_slot(slot) {
                " (engine value, not read from the file)"
            } else if slot == save::SCENE_BASE {
                " (set at every startup)"
            } else {
                ""
            };
            println!("  {slot:#05x} = {value}{note}");
        }
    }

    if let Some(data) = read_save_file(folder, "SAVERD99.SAV")? {
        let records = save::parse_read(&data).map_err(fail("SAVERD99.SAV"))?;
        println!("SAVERD99.SAV: {} read records", records.len());
        let mut by_script: BTreeMap<u16, Vec<u16>> = BTreeMap::new();
        for r in &records {
            by_script.entry(r.script).or_default().push(r.string);
        }
        for (id, mut strings) in by_script {
            strings.sort_unstable();
            println!("  {}: {} strings", script_name(id), strings.len());
        }
    }

    if let Some(data) = read_save_file(folder, "SAVESW99.SAV")? {
        let records = save::parse_switch(&data).map_err(fail("SAVESW99.SAV"))?;
        println!("SAVESW99.SAV: {} choices picked", records.len());
        for r in &records {
            let text = scripts
                .get(&r.script)
                .and_then(|(_, s)| s.text(r.string))
                .unwrap_or_default();
            println!(
                "  #{:<5} {} string {}: {text}",
                r.stamp,
                script_name(r.script),
                r.string
            );
        }
    }
    Ok(())
}
