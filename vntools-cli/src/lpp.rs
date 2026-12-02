//! Large PonPon (Overflow's first engine) commands: `vntools lpp ...`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use clap::Subcommand;
use overflow_lpp::graphic::{
    ALPF_SIZE, ICON_SIZE, SCREEN_HEIGHT, SCREEN_WIDTH, decode_char, decode_gray, decode_prgb_frame,
    decode_screen_char, decode_screen_rgb,
};
use overflow_lpp::{Canm, Entry, FrameTable, Image, P256, Pack, Script, Smfd, audio};

use crate::adv2::write_png;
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
