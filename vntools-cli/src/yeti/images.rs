//! `vntools yeti images | extract --png | bin-png | xtx | audio`: the XTX
//! textures of the `.cpk` packs as PNG, and the sound as HCA (and WAV).
//!
//! A member is a texture, a pak of textures (nested paks included) or
//! other data; PNG and leftover leaves are named after the member's ID and
//! the pak entries (`00012.png`, `00012_003.png`, `00012_003_001.bin`).
//! The files written and `_images.json` are the Python VNTools', so either
//! tool can repack the other's folder.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::Instant;

use criware::{Cpk, Entry};
use serde_json::Value;
use yeti_regista::xtx::{self, Rgba};
use yeti_regista::{is_xtx, leaves, lzss, pak, unpack_member};

use crate::sha1::hex_digest;
use crate::{default_workers, encode_png, write_atomic};

/// IDs finished by `images`, one per line, for `--resume`.
const PROGRESS_FILE: &str = "_progreso.txt";
/// Whether each member was LZSS and the SHA-1 of every PNG written, so
/// `images-pack` re-encodes only edited textures.
pub const IMAGES_FILE: &str = "_images.json";
/// Packs of HCA sound; the rest hold textures (`bgs.cpk` too).
const AUDIO_CPKS: [&str; 3] = ["bgm", "se", "vo"];
pub const DEFAULT_PNG_LEVEL: u8 = 1;

fn stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// `src` is a `.cpk` (taken as is) or the game's `data` folder: its packs
/// of textures or, with `audio`, of sound.
fn find_cpks(src: &Path, audio: bool) -> Result<Vec<PathBuf>, String> {
    if src.is_file() {
        return Ok(vec![src.to_owned()]);
    }
    let mut cpks = Vec::new();
    for item in fs::read_dir(src).map_err(|e| format!("{}: {e}", src.display()))? {
        let path = item.map_err(|e| format!("{}: {e}", src.display()))?.path();
        let is_cpk = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("cpk"));
        let is_audio = AUDIO_CPKS.contains(&stem(&path).to_lowercase().as_str());
        if is_cpk && is_audio == audio {
            cpks.push(path);
        }
    }
    cpks.sort();
    Ok(cpks)
}

fn open(path: &Path) -> Result<Cpk<BufReader<File>>, String> {
    Cpk::open(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn rgba_png(picture: &Rgba, level: u8) -> Vec<u8> {
    encode_png(picture.width, picture.height, 4, &picture.pixels, level)
}

/// A member's bytes as the game uses them, and whether they were LZSS.
fn read_member(cpk: &mut Cpk<BufReader<File>>, entry: &Entry) -> Result<(Vec<u8>, bool), String> {
    let stored = cpk.read(entry).map_err(|e| e.to_string())?;
    Ok(unpack_member(stored, entry.compressed()))
}

/// `extract --png`: like `extract`, but members holding textures are
/// written as their leaves, the textures as PNG. Returns the files written.
pub fn extract_member_png(
    data: &[u8],
    id: u64,
    folder: &Path,
    level: u8,
) -> Result<Option<usize>, String> {
    let parts = leaves(data, &format!("{id:05}")).map_err(|e| e.to_string())?;
    if !parts.iter().any(|(_, blob)| is_xtx(blob)) {
        return Ok(None);
    }
    for (name, blob) in &parts {
        if is_xtx(blob) {
            let picture = xtx::decode(blob).map_err(|e| format!("{name}: {e}"))?;
            write_atomic(
                &folder.join(format!("{name}.png")),
                &rgba_png(&picture, level),
            )?;
        } else {
            write_atomic(&folder.join(format!("{name}.bin")), blob)?;
        }
    }
    Ok(Some(parts.len()))
}

/// Options of `images`.
pub struct ImagesOptions {
    pub resume: bool,
    pub workers: Option<usize>,
    pub png_level: u8,
    pub ids: Option<BTreeSet<u64>>,
}

/// One member's line of `_images.json`.
struct Record {
    lzss: bool,
    /// PNG written → SHA-1 (`None`: it was there already, `--resume`).
    files: Vec<(String, Option<String>)>,
}

/// What one member gave.
#[derive(Default)]
struct EntryResult {
    images: usize,
    others: usize,
    errors: Vec<String>,
    record: Option<Record>,
    /// False when the member could not be read at all.
    done: bool,
}

/// Converts one member: textures to PNG, other leaves to `.bin`.
fn process_entry(
    cpk: &mut Cpk<BufReader<File>>,
    entry: &Entry,
    id: u64,
    out: &Path,
    skip_existing: bool,
    level: u8,
) -> EntryResult {
    let mut result = EntryResult::default();
    let folder = stem(out);
    let read = read_member(cpk, entry).and_then(|(data, lzss)| {
        let parts = leaves(&data, &format!("{id:05}")).map_err(|e| e.to_string())?;
        let mut files = Vec::new();
        for (name, blob) in parts {
            if is_xtx(blob) {
                let file = format!("{name}.png");
                let dest = out.join(&file);
                if skip_existing && dest.exists() {
                    files.push((file, None));
                } else {
                    let picture = match xtx::decode(blob) {
                        Ok(picture) => picture,
                        Err(e) => {
                            result.errors.push(format!("{folder}/{name}: {e}"));
                            continue;
                        }
                    };
                    let png = rgba_png(&picture, level);
                    write_atomic(&dest, &png)?;
                    files.push((file, Some(hex_digest(&png))));
                }
                result.images += 1;
            } else {
                write_atomic(&out.join(format!("{name}.bin")), blob)?;
                result.others += 1;
            }
        }
        Ok((lzss, files))
    });
    match read {
        Ok((lzss, files)) => {
            if !files.is_empty() {
                result.record = Some(Record { lzss, files });
            }
            result.done = true;
        }
        Err(e) => result.errors.push(format!("{folder}/{id:05}: {e}")),
    }
    result
}

fn read_images_info(folder: &Path) -> BTreeMap<String, Record> {
    let Some(Value::Object(map)) = fs::read_to_string(folder.join(IMAGES_FILE))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
    else {
        return BTreeMap::new();
    };
    map.into_iter()
        .filter_map(|(id, record)| {
            let lzss = record.get("lzss")?.as_bool().unwrap_or(false);
            let files = record
                .get("files")?
                .as_object()?
                .iter()
                .map(|(f, sha)| (f.clone(), sha.as_str().map(str::to_owned)))
                .collect();
            Some((id, Record { lzss, files }))
        })
        .collect()
}

/// `_images.json` as Python's `json.dumps(indent=1)` writes it: IDs
/// sorted as text, `lzss` before `files`, files in the order written.
fn images_info_json(info: &BTreeMap<String, Record>) -> String {
    let quote = |s: &str| Value::from(s).to_string();
    if info.is_empty() {
        return "{}".into();
    }
    let records: Vec<String> = info
        .iter()
        .map(|(id, record)| {
            let files: Vec<String> = record
                .files
                .iter()
                .map(|(f, sha)| {
                    let sha = sha.as_deref().map_or("null".into(), quote);
                    format!("   {}: {sha}", quote(f))
                })
                .collect();
            format!(
                " {}: {{\n  \"lzss\": {},\n  \"files\": {{\n{}\n  }}\n }}",
                quote(id),
                record.lzss,
                files.join(",\n")
            )
        })
        .collect();
    format!("{{\n{}\n}}", records.join(",\n"))
}

/// One pack being extracted.
struct Target {
    path: PathBuf,
    out: PathBuf,
}

struct Job {
    target: usize,
    entry: Entry,
    id: u64,
}

/// `vntools yeti images`.
pub fn images(src: &Path, out_root: &Path, options: &ImagesOptions) -> Result<(), String> {
    let start = Instant::now();
    let workers = options.workers.unwrap_or_else(default_workers).max(1);
    let ids = options.ids.as_ref();
    // A run on some IDs adds to an earlier extraction, as `--resume` does.
    let merge = options.resume || ids.is_some();
    let mut targets = Vec::new();
    let mut infos = Vec::new();
    let mut jobs = Vec::new();
    let mut skipped = 0;
    for path in find_cpks(src, false)? {
        let out = out_root.join(stem(&path));
        fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
        let progress = out.join(PROGRESS_FILE);
        let done: HashSet<u64> = if options.resume && ids.is_none() {
            fs::read_to_string(&progress)
                .map(|t| {
                    t.split_whitespace()
                        .filter_map(|w| w.parse().ok())
                        .collect()
                })
                .unwrap_or_default()
        } else {
            HashSet::new()
        };
        if !merge {
            fs::write(&progress, "").map_err(|e| format!("{}: {e}", progress.display()))?;
        }
        infos.push(if merge {
            read_images_info(&out)
        } else {
            BTreeMap::new()
        });
        for entry in open(&path)?.entries() {
            let Some(id) = entry.id else { continue };
            if ids.is_some_and(|ids| !ids.contains(&id)) {
                continue;
            }
            if done.contains(&id) {
                skipped += 1;
            } else {
                jobs.push(Job {
                    target: targets.len(),
                    entry: entry.clone(),
                    id,
                });
            }
        }
        targets.push(Target { path, out });
    }

    let (mut images, mut others, mut errors) = (0, 0, Vec::new());
    let next = AtomicUsize::new(0);
    let (send, receive) = mpsc::channel();
    let collected = std::thread::scope(|scope| -> Result<(), String> {
        for _ in 0..workers.min(jobs.len()) {
            let send = send.clone();
            let (jobs, targets, next) = (&jobs, &targets, &next);
            scope.spawn(move || {
                let mut packs: HashMap<usize, Cpk<BufReader<File>>> = HashMap::new();
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(job) = jobs.get(i) else { break };
                    let target = &targets[job.target];
                    let cpk = match packs.entry(job.target) {
                        std::collections::hash_map::Entry::Occupied(cpk) => Ok(cpk.into_mut()),
                        std::collections::hash_map::Entry::Vacant(slot) => {
                            open(&target.path).map(|cpk| slot.insert(cpk))
                        }
                    };
                    let result = match cpk {
                        Ok(cpk) => process_entry(
                            cpk,
                            &job.entry,
                            job.id,
                            &target.out,
                            options.resume,
                            options.png_level,
                        ),
                        Err(e) => EntryResult {
                            errors: vec![e],
                            ..EntryResult::default()
                        },
                    };
                    if send.send((i, result)).is_err() {
                        break;
                    }
                }
            });
        }
        drop(send);
        let mut progress: HashMap<usize, File> = HashMap::new();
        let mut finished = 0;
        for (i, result) in receive {
            let job = &jobs[i];
            images += result.images;
            others += result.others;
            errors.extend(result.errors);
            if let Some(mut record) = result.record {
                // PNG already there keep the SHA-1 of the earlier run.
                let key = job.id.to_string();
                if let Some(old) = infos[job.target].get(&key) {
                    for (file, sha) in &mut record.files {
                        if sha.is_none() {
                            *sha = old
                                .files
                                .iter()
                                .find(|(f, _)| f == file)
                                .and_then(|(_, s)| s.clone());
                        }
                    }
                }
                infos[job.target].insert(key, record);
            }
            if result.done {
                let file = match progress.entry(job.target) {
                    std::collections::hash_map::Entry::Occupied(file) => file.into_mut(),
                    std::collections::hash_map::Entry::Vacant(slot) => {
                        let path = targets[job.target].out.join(PROGRESS_FILE);
                        slot.insert(
                            OpenOptions::new()
                                .append(true)
                                .create(true)
                                .open(&path)
                                .map_err(|e| format!("{}: {e}", path.display()))?,
                        )
                    }
                };
                writeln!(file, "{}", job.id).map_err(|e| e.to_string())?;
            }
            finished += 1;
            if finished % 100 == 0 || finished == jobs.len() {
                eprint!("\r {finished}/{} members", jobs.len());
            }
        }
        if !jobs.is_empty() {
            eprintln!();
        }
        Ok(())
    });
    // Also after an error: what was extracted can be repacked.
    for (target, info) in targets.iter().zip(&infos) {
        write_atomic(
            &target.out.join(IMAGES_FILE),
            images_info_json(info).as_bytes(),
        )?;
    }
    collected?;
    for error in &errors {
        println!(" ! {error}");
    }
    print!(
        "done in {} s: {images} images, {others} other files, {} errors",
        start.elapsed().as_secs(),
        errors.len()
    );
    if skipped > 0 {
        print!(" ({skipped} already done)");
    }
    println!();
    if errors.is_empty() {
        Ok(())
    } else {
        Err(format!("{} textures or members failed", errors.len()))
    }
}

/// `vntools yeti bin-png`: the textures of `<id>.bin` files written by
/// `extract` (a texture, a pak, either one LZSS) as PNG named as `images`
/// names them.
pub fn bin_png(src: &Path, out: &Path, level: u8) -> Result<(), String> {
    let files = if src.is_file() {
        vec![src.to_owned()]
    } else {
        let mut files = Vec::new();
        for item in fs::read_dir(src).map_err(|e| format!("{}: {e}", src.display()))? {
            let path = item.map_err(|e| format!("{}: {e}", src.display()))?.path();
            if path.is_file()
                && path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("bin"))
            {
                files.push(path);
            }
        }
        files.sort();
        files
    };
    fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let (mut images, mut without, mut errors) = (0, 0, Vec::new());
    for path in &files {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let result = (|| {
            let mut data = fs::read(path).map_err(|e| e.to_string())?;
            if !(is_xtx(&data) || pak::is_pak(&data)) && data.len() >= 5 {
                // Perhaps it was saved with Yeti's LZSS.
                if let Ok(unpacked) = lzss::decode(&data) {
                    if is_xtx(&unpacked) || pak::is_pak(&unpacked) {
                        data = unpacked;
                    }
                }
            }
            let name = stem(path);
            let parts = if pak::is_pak(&data) && !is_xtx(&data) {
                pak::walk(&data, &format!("{name}_")).map_err(|e| e.to_string())?
            } else {
                vec![(name, &data[..])]
            };
            let mut found = 0;
            for (name, blob) in parts {
                if is_xtx(blob) {
                    let picture = xtx::decode(blob).map_err(|e| e.to_string())?;
                    write_atomic(&out.join(format!("{name}.png")), &rgba_png(&picture, level))?;
                    found += 1;
                }
            }
            Ok::<_, String>(found)
        })();
        match result {
            Ok(0) => without += 1,
            Ok(found) => images += found,
            Err(e) => errors.push(format!("{name}: {e}")),
        }
    }
    for error in &errors {
        println!(" ! {error}");
    }
    println!(
        "{images} images from {} .bin files in {} ({without} without textures, {} errors)",
        files.len() - errors.len(),
        out.display(),
        errors.len()
    );
    if errors.is_empty() {
        Ok(())
    } else {
        Err(format!("{} files failed", errors.len()))
    }
}

/// `vntools yeti xtx`: one loose texture (`font48.xtx`) as PNG; `split`
/// writes each channel as a grey picture `<name>_a/_r/_g/_b.png`, since
/// `font48.xtx` keeps a different glyph sheet in each.
pub fn xtx_to_png(path: &Path, output: &Path, split: bool) -> Result<(), String> {
    const LEVEL: u8 = 6;
    let data = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let picture = xtx::decode(&data).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut outputs = Vec::new();
    if split {
        let stem = stem(output);
        for (suffix, channel) in [("a", 3), ("r", 0), ("g", 1), ("b", 2)] {
            let grey: Vec<u8> = picture.pixels.chunks_exact(4).map(|p| p[channel]).collect();
            let target = output.with_file_name(format!("{stem}_{suffix}.png"));
            outputs.push((
                target,
                encode_png(picture.width, picture.height, 1, &grey, LEVEL),
            ));
        }
    } else {
        outputs.push((output.to_owned(), rgba_png(&picture, LEVEL)));
    }
    if let Some(folder) = output.parent().filter(|f| !f.as_os_str().is_empty()) {
        fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    }
    for (target, png) in outputs {
        write_atomic(&target, &png)?;
        println!("{} -> {}", path.display(), target.display());
    }
    Ok(())
}

/// vgmstream-cli (HCA to WAV), on the PATH or next to this tool.
fn find_vgmstream() -> Option<PathBuf> {
    let exe = if cfg!(windows) {
        "vgmstream-cli.exe"
    } else {
        "vgmstream-cli"
    };
    let beside = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join(exe)));
    std::env::var_os("PATH")
        .map(|paths| {
            std::env::split_paths(&paths)
                .map(|d| d.join(exe))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default()
        .into_iter()
        .chain(beside)
        .find(|p| p.is_file())
}

/// `vntools yeti audio`: the HCA sound of `bgm`, `se` and `vo.cpk` as
/// `<output>/<pack>/<id>.hca` and, with vgmstream-cli at hand, `.wav`.
pub fn audio(src: &Path, out_root: &Path, wav: bool, workers: Option<usize>) -> Result<(), String> {
    let cpks = find_cpks(src, true)?;
    if cpks.is_empty() {
        return Err("there are no sound packs (bgm.cpk, se.cpk, vo.cpk)".into());
    }
    let mut written = Vec::new();
    for path in &cpks {
        let out = out_root.join(stem(path));
        fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
        let mut cpk = open(path)?;
        for entry in cpk.entries().to_vec() {
            let Some(id) = entry.id else { continue };
            let data = cpk
                .read(&entry)
                .map_err(|e| format!("{}: {}: {e}", path.display(), entry.path))?;
            let target = out.join(format!("{id:05}.hca"));
            write_atomic(&target, &data)?;
            written.push(target);
        }
    }
    print!(
        "audio extracted: {} .hca files in {}",
        written.len(),
        out_root.display()
    );
    let vgmstream = if wav { find_vgmstream() } else { None };
    if wav && vgmstream.is_none() {
        println!();
        println!("vgmstream-cli not found: the sound is saved as .hca only. To convert it to");
        println!("WAV, put vgmstream-cli (https://vgmstream.org) on the PATH or next to vntools.");
        return Ok(());
    }
    let Some(vgmstream) = vgmstream else {
        println!();
        return Ok(());
    };
    let workers = workers.unwrap_or_else(default_workers).max(1);
    let next = AtomicUsize::new(0);
    let failures: Vec<String> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers.min(written.len()))
            .map(|_| {
                let (written, next, vgmstream) = (&written, &next, &vgmstream);
                scope.spawn(move || {
                    let mut failures = Vec::new();
                    while let Some(hca) = written.get(next.fetch_add(1, Ordering::Relaxed)) {
                        let wav = hca.with_extension("wav");
                        let status = Command::new(vgmstream)
                            .arg("-o")
                            .arg(&wav)
                            .arg(hca)
                            .output();
                        if !status.is_ok_and(|s| s.status.success()) || !wav.exists() {
                            failures.push(format!("{}: vgmstream-cli failed", hca.display()));
                        }
                    }
                    failures
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap_or_default())
            .collect()
    });
    println!(", {} .wav", written.len() - failures.len());
    for failure in &failures {
        println!(" ! {failure}");
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(format!("{} conversions failed", failures.len()))
    }
}

/// The folder of `_images.json`: `folder` itself or, for the folder of a
/// whole extraction, its `<pack>` subfolder.
fn find_images_folder(folder: &Path, pack: &Path) -> Result<PathBuf, String> {
    if folder.join(IMAGES_FILE).exists() {
        return Ok(folder.to_owned());
    }
    let sub = folder.join(stem(pack));
    if sub.join(IMAGES_FILE).exists() {
        return Ok(sub);
    }
    Err(format!(
        "{IMAGES_FILE} not found in {}: extract the images first with `vntools yeti images`",
        folder.display()
    ))
}

/// A PNG as RGBA, 8 bits per channel, as Pillow's `convert('RGBA')` gives
/// it: grey spread to RGB, a missing alpha opaque, `tRNS` applied.
fn read_png_rgba(path: &Path) -> Result<Rgba, String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let mut decoder = png::Decoder::new(BufReader::new(file));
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
    Ok(Rgba {
        width: info.width,
        height: info.height,
        pixels,
    })
}

/// The leaf at a path of pak entry indices (`[3, 1]` for `00012_003_001`).
fn leaf_at<'a>(mut data: &'a [u8], path: &[usize]) -> Result<&'a [u8], String> {
    for &i in path {
        data = pak::is_pak(data)
            .then(|| pak::entries(data).get(i).copied())
            .flatten()
            .filter(|sub| !sub.is_empty())
            .ok_or_else(|| format!("no pak entry {i}"))?;
    }
    Ok(data)
}

/// The textures of one member re-encoded from the PNG `changed`: `(file,
/// new texture)` for each PNG whose pixels differ, keyed by leaf path.
fn changed_leaves(
    data: &[u8],
    folder: &Path,
    changed: &[&str],
    replaced: &mut Vec<String>,
    errors: &mut Vec<String>,
) -> BTreeMap<Vec<usize>, Vec<u8>> {
    let mut leaves = BTreeMap::new();
    for &file in changed {
        let result = (|| {
            let stem = file.strip_suffix(".png").unwrap_or(file);
            let path = stem
                .split('_')
                .skip(1)
                .map(|n| {
                    n.parse::<usize>()
                        .map_err(|_| "not a texture name".to_owned())
                })
                .collect::<Result<Vec<_>, _>>()?;
            let leaf = leaf_at(data, &path)?;
            let picture = read_png_rgba(&folder.join(file))?;
            let old = xtx::decode(leaf).map_err(|e| e.to_string())?;
            if picture == old {
                return Ok(None); // saved again without changes
            }
            let new = xtx::encode(&picture, leaf).map_err(|e| e.to_string())?;
            Ok::<_, String>(Some((path, new)))
        })();
        match result {
            Ok(Some((path, new))) => {
                leaves.insert(path, new);
                replaced.push(file.to_owned());
            }
            Ok(None) => {}
            Err(e) => errors.push(format!("{file}: {e}")),
        }
    }
    leaves
}

/// `vntools yeti images-pack`: a copy of a `.cpk` pack with the textures
/// whose PNG changed since `images` wrote them (by the SHA-1 kept in
/// `_images.json`). Each texture keeps its format and size; members
/// touched are stored without CRILAYLA, and LZSS again if they had it.
/// Nothing is written if any PNG fails.
pub fn images_pack(original: &Path, folder: &Path, output: &Path) -> Result<(), String> {
    let folder = find_images_folder(folder, original)?;
    let info = read_images_info(&folder);
    let mut cpk = open(original)?;
    let entries = cpk.entries().to_vec();
    let by_id: HashMap<u64, &Entry> = entries.iter().filter_map(|e| Some((e.id?, e))).collect();
    let (mut replace, mut replaced, mut errors) = (BTreeMap::new(), Vec::new(), Vec::new());
    for (key, record) in &info {
        let Some(&entry) = key.parse::<u64>().ok().and_then(|id| by_id.get(&id)) else {
            continue;
        };
        let changed: Vec<&str> = record
            .files
            .iter()
            .filter(|(file, sha)| {
                sha.as_ref().is_some_and(|sha| {
                    fs::read(folder.join(file)).is_ok_and(|png| hex_digest(&png) != *sha)
                })
            })
            .map(|(file, _)| file.as_str())
            .collect();
        if changed.is_empty() {
            continue;
        }
        let (data, _) = match read_member(&mut cpk, entry) {
            Ok(read) => read,
            Err(e) => {
                errors.push(format!("{}: {e}", entry.path));
                continue;
            }
        };
        let leaves = changed_leaves(&data, &folder, &changed, &mut replaced, &mut errors);
        if leaves.is_empty() {
            continue;
        }
        let new = pak::replace_leaves(&data, &leaves)
            .map_err(|e| e.to_string())
            .and_then(|new| {
                if record.lzss {
                    lzss::encode(&new).map_err(|e| e.to_string())
                } else {
                    Ok(new)
                }
            });
        match new {
            Ok(new) => {
                replace.insert(entry.id.unwrap_or_default(), new);
            }
            Err(e) => errors.push(format!("{}: {e}", entry.path)),
        }
    }
    if !errors.is_empty() {
        for error in &errors {
            println!(" ! {error}");
        }
        return Err("the pack was not written: fix the errors and try again".into());
    }
    let temporary = super::write_temporary(output, |out| {
        cpk.write_itoc(out, &replace)
            .map_err(|e| format!("{}: {e}", original.display()))
    })?;
    // The original is closed first, so it may be the output.
    drop(cpk);
    super::finish_temporary(&temporary, output)?;
    for file in &replaced {
        println!("  replaced: {file}");
    }
    println!(
        "pack written: {} ({} replaced, {} members in total)",
        output.display(),
        replaced.len(),
        entries.len()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn images_json_is_written_as_python_writes_it() {
        let mut info = BTreeMap::new();
        info.insert(
            "10".to_owned(),
            Record {
                lzss: true,
                files: vec![
                    ("00010_001.png".into(), Some("ab".into())),
                    ("00010_000.png".into(), None),
                ],
            },
        );
        info.insert(
            "9".to_owned(),
            Record {
                lzss: false,
                files: vec![("00009.png".into(), Some("cd".into()))],
            },
        );
        assert_eq!(
            images_info_json(&info),
            "{\n \"10\": {\n  \"lzss\": true,\n  \"files\": {\n   \"00010_001.png\": \"ab\",\n   \
             \"00010_000.png\": null\n  }\n },\n \"9\": {\n  \"lzss\": false,\n  \"files\": {\n   \
             \"00009.png\": \"cd\"\n  }\n }\n}"
        );
        assert_eq!(images_info_json(&BTreeMap::new()), "{}");
    }
}
