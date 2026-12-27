//! `vntools advhd images | images-pack | audio`: pictures of the `.arc`
//! packs as PNG (masks as transparency) and back, and the sound.
//!
//! One picture can be several members with the same name: a `PNG` (RGB)
//! or a `WIP` (24-bit WIPF, one or more frames), its `MSK` mask (8-bit
//! WIPF, the opacity), and next to some event pictures a `MOS` (mosaic
//! area). The files written and `_images.json` are the Python VNTools',
//! so either tool can repack the other's folder.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::Instant;

use serde_json::{Map, Value, json};
use willplus_advhd::wipf::{self, Pixels, indices_from_grey, planes_from_rgb};
use willplus_advhd::{Arc, Entry, Frame, Wipf};

use crate::sha1::hex_digest;
use crate::{safe_file_name, to_json};

/// Names finished by `images`, one per line, for `--resume`.
const PROGRESS_FILE: &str = "_progreso.txt";
/// How each picture was extracted (mask applied or not, and the SHA-1 of
/// every PNG written), so `images-pack` re-encodes only edited pictures.
const IMAGES_FILE: &str = "_images.json";
const AUDIO_ARCS: [&str; 3] = ["bgm", "se", "voice"];
/// Packs with no pictures (scripts only).
const SKIP_ARCS: [&str; 1] = ["rio"];
const IMAGE_TYPES: [&str; 4] = ["PNG", "WIP", "MSK", "MOS"];

/// Options of `images`.
pub struct ImagesOptions {
    pub resume: bool,
    pub audio: bool,
    pub compose: bool,
    pub workers: Option<usize>,
    pub png_level: u8,
}

/// Half the processor cores: leaves the rest of the machine free.
pub fn default_workers() -> usize {
    std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).max(1))
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn is_arc(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("arc"))
}

/// `src` is an `.arc` (taken as is) or the game folder (its packs but the
/// scripts and, without `audio`, the sound).
fn find_arcs(src: &Path, audio: bool) -> Result<Vec<PathBuf>, String> {
    if src.is_file() {
        return Ok(vec![src.to_owned()]);
    }
    let mut arcs = Vec::new();
    for item in fs::read_dir(src).map_err(|e| format!("{}: {e}", src.display()))? {
        let path = item.map_err(|e| format!("{}: {e}", src.display()))?.path();
        let name = stem(&path).to_lowercase();
        if is_arc(&path)
            && !SKIP_ARCS.contains(&name.as_str())
            && (audio || !AUDIO_ARCS.contains(&name.as_str()))
        {
            arcs.push(path);
        }
    }
    arcs.sort();
    Ok(arcs)
}

/// Writes a file through `<path>.tmp`, so an interrupted run never leaves
/// half a file under the real name.
fn write_atomic(path: &Path, data: &[u8]) -> Result<(), String> {
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".tmp");
    let temporary = PathBuf::from(temporary);
    let result = fs::write(&temporary, data)
        .and_then(|()| fs::rename(&temporary, path))
        .map_err(|e| format!("{}: {e}", path.display()));
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

/// `NAME<suffix>.png`, or `NAME<suffix>_000.png`… for several frames.
fn frame_names(name: &str, count: usize, suffix: &str) -> Vec<String> {
    if count == 1 {
        return vec![format!("{name}{suffix}.png")];
    }
    (0..count)
        .map(|i| format!("{name}{suffix}_{i:03}.png"))
        .collect()
}

/// A picture in memory: 1 (grey), 2 (grey + alpha), 3 (RGB) or 4 (RGBA)
/// bytes per pixel.
struct Image {
    width: u32,
    height: u32,
    channels: usize,
    pixels: Vec<u8>,
}

impl Image {
    fn size(&self) -> String {
        format!("({}, {})", self.width, self.height)
    }

    /// RGB, dropping any alpha.
    fn rgb(&self) -> Vec<u8> {
        let c = self.channels;
        self.pixels
            .chunks_exact(c)
            .flat_map(|p| if c < 3 { [p[0]; 3] } else { [p[0], p[1], p[2]] })
            .collect()
    }

    /// Grey levels, with the luma weights Pillow's `convert('L')` uses.
    fn grey(&self) -> Vec<u8> {
        let c = self.channels;
        self.pixels
            .chunks_exact(c)
            .map(|p| {
                if c < 3 {
                    p[0]
                } else {
                    let (r, g, b) = (u32::from(p[0]), u32::from(p[1]), u32::from(p[2]));
                    ((r * 19595 + g * 38470 + b * 7471 + 0x8000) >> 16) as u8
                }
            })
            .collect()
    }

    /// The alpha channel, or fully opaque.
    fn alpha(&self) -> Vec<u8> {
        let c = self.channels;
        if c == 2 || c == 4 {
            self.pixels.chunks_exact(c).map(|p| p[c - 1]).collect()
        } else {
            vec![255; self.width as usize * self.height as usize]
        }
    }
}

/// Decodes a PNG at 8 bits per channel. A `tRNS` colour key is dropped, as
/// Pillow keeps such pictures without an alpha channel.
fn decode_png(data: &[u8]) -> Result<Image, String> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(data));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let has_alpha = matches!(
        reader.info().color_type,
        png::ColorType::Rgba | png::ColorType::GrayscaleAlpha
    );
    let mut pixels = vec![0; reader.output_buffer_size().ok_or("PNG too large")?];
    let info = reader.next_frame(&mut pixels).map_err(|e| e.to_string())?;
    pixels.truncate(info.buffer_size());
    let channels = info.color_type.samples();
    let mut image = Image {
        width: info.width,
        height: info.height,
        channels,
        pixels,
    };
    if !has_alpha && (channels == 2 || channels == 4) {
        image.pixels = if channels == 2 {
            image.grey()
        } else {
            image.rgb()
        };
        image.channels = channels - 1;
    }
    Ok(image)
}

fn read_png(path: &Path) -> Result<Image, String> {
    let data = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    decode_png(&data).map_err(|e| format!("{}: {e}", path.display()))
}

fn encode_png(width: u32, height: u32, channels: usize, pixels: &[u8], level: u8) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(match channels {
        1 => png::ColorType::Grayscale,
        3 => png::ColorType::Rgb,
        _ => png::ColorType::Rgba,
    });
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_deflate_compression(png::DeflateCompression::Level(level));
    let mut writer = encoder.write_header().expect("in-memory PNG header");
    writer
        .write_image_data(pixels)
        .expect("pixels match the header");
    writer.finish().expect("in-memory PNG");
    out
}

/// RGB plus an alpha channel.
fn with_alpha(rgb: &[u8], alpha: &[u8]) -> Vec<u8> {
    rgb.chunks_exact(3)
        .zip(alpha)
        .flat_map(|(p, &a)| [p[0], p[1], p[2], a])
        .collect()
}

/// The outputs of one picture, and what was written.
struct Writer<'a> {
    out: &'a Path,
    level: u8,
    images: usize,
    others: usize,
    warnings: Vec<String>,
    /// PNG written → SHA-1, to tell later whether it was edited.
    files: BTreeMap<String, String>,
}

impl Writer<'_> {
    fn png(
        &mut self,
        name: &str,
        width: u32,
        height: u32,
        channels: usize,
        pixels: &[u8],
    ) -> Result<(), String> {
        let data = encode_png(width, height, channels, pixels, self.level);
        self.png_bytes(name, &data)
    }

    fn png_bytes(&mut self, name: &str, data: &[u8]) -> Result<(), String> {
        write_atomic(&self.out.join(name), data)?;
        self.images += 1;
        self.files.insert(name.to_owned(), hex_digest(data));
        Ok(())
    }

    fn frame(&mut self, name: &str, frame: &Frame) -> Result<(), String> {
        match frame.pixels() {
            Pixels::Grey(p) => self.png(name, frame.width, frame.height, 1, &p),
            Pixels::Rgb(p) => self.png(name, frame.width, frame.height, 3, &p),
        }
    }

    fn raw(&mut self, name: &str, data: &[u8]) -> Result<(), String> {
        let name = safe_file_name(name).ok_or(format!("{name:?} is not a safe file name"))?;
        write_atomic(&self.out.join(name), data)?;
        self.others += 1;
        Ok(())
    }
}

/// What one picture gave.
struct NameResult {
    images: usize,
    others: usize,
    error: Option<String>,
    warnings: Vec<String>,
    /// For `_images.json`: `{"composed": …, "files": {png: sha1}}`.
    record: Option<Value>,
}

fn wipf_of(data: &[u8], ext: &str) -> Result<Wipf, String> {
    Wipf::read(data).map_err(|e| format!("{ext}: {e}"))
}

/// Mask frames as opacity, with their sizes.
struct Mask {
    width: u32,
    height: u32,
    alpha: Vec<u8>,
}

/// Converts every member named `name` (one picture).
fn process_name(
    arc: &mut Arc<BufReader<File>>,
    label: &str,
    name: &str,
    entries: &[Entry],
    out: &Path,
    compose: bool,
    level: u8,
) -> NameResult {
    let mut w = Writer {
        out,
        level,
        images: 0,
        others: 0,
        warnings: Vec::new(),
        files: BTreeMap::new(),
    };
    let mut composed = false;
    let result = (|| -> Result<(), String> {
        if safe_file_name(&format!("{name}.png")).is_none() {
            return Err("not a safe file name".to_owned());
        }
        let parts: HashMap<String, &Entry> = entries
            .iter()
            .map(|e| (e.ext.to_ascii_uppercase(), e))
            .collect();
        let mut read = |ext: &str| arc.read(parts[ext]).map_err(|e| e.to_string());
        let mut compose = compose;

        let masks: Option<Vec<Mask>> = if parts.contains_key("MSK") {
            let masks: Vec<Mask> = wipf_of(&read("MSK")?, "MSK")?
                .frames
                .iter()
                .map(|f| Mask {
                    width: f.width,
                    height: f.height,
                    alpha: f.alpha(),
                })
                .collect();
            if compose
                && (parts.contains_key("PNG") || parts.contains_key("WIP"))
                && masks.iter().all(|m| m.alpha.iter().all(|&a| a == 0))
            {
                // Applying it would erase the whole picture (CHATWND).
                w.warnings.push(format!(
                    "{label}: the mask is fully transparent; the image is saved opaque and the mask separately"
                ));
                compose = false;
            }
            Some(masks).filter(|m| !m.is_empty())
        } else {
            None
        };
        let save_masks = |w: &mut Writer, masks: &[Mask]| -> Result<(), String> {
            for (file, m) in frame_names(name, masks.len(), "_msk").iter().zip(masks) {
                w.png(file, m.width, m.height, 1, &m.alpha)?;
            }
            Ok(())
        };

        if parts.contains_key("PNG") {
            let data = read("PNG")?;
            match &masks {
                Some(masks) if compose => {
                    let image = decode_png(&data)?;
                    let first = &masks[0];
                    if (image.width, image.height) == (first.width, first.height) {
                        let rgba = with_alpha(&image.rgb(), &first.alpha);
                        w.png(&format!("{name}.png"), image.width, image.height, 4, &rgba)?;
                        composed = true;
                    } else {
                        w.warnings.push(format!(
                            "{label}: the mask is ({}, {}) and the image {}; they are saved separately",
                            first.width,
                            first.height,
                            image.size()
                        ));
                        w.png_bytes(&format!("{name}.png"), &data)?;
                        save_masks(&mut w, masks)?;
                    }
                }
                _ => {
                    w.png_bytes(&format!("{name}.png"), &data)?;
                    if let Some(masks) = &masks {
                        save_masks(&mut w, masks)?;
                    }
                }
            }
        } else if parts.contains_key("WIP") {
            let frames = wipf_of(&read("WIP")?, "WIP")?.frames;
            let names = frame_names(name, frames.len(), "");
            let sizes_match = masks.as_ref().is_some_and(|m| {
                m.len() == frames.len()
                    && m.iter()
                        .zip(&frames)
                        .all(|(m, f)| (m.width, m.height) == (f.width, f.height))
            });
            match &masks {
                Some(masks) if compose && sizes_match => {
                    for ((file, frame), mask) in names.iter().zip(&frames).zip(masks) {
                        let rgb = match frame.pixels() {
                            Pixels::Rgb(p) => p,
                            Pixels::Grey(p) => p.iter().flat_map(|&v| [v; 3]).collect(),
                        };
                        let rgba = with_alpha(&rgb, &mask.alpha);
                        w.png(file, frame.width, frame.height, 4, &rgba)?;
                    }
                    composed = true;
                }
                _ => {
                    if masks.is_some() && compose {
                        w.warnings.push(format!(
                            "{label}: the mask frames do not match the image frames; they are saved separately"
                        ));
                    }
                    for (file, frame) in names.iter().zip(&frames) {
                        w.frame(file, frame)?;
                    }
                    if let Some(masks) = &masks {
                        save_masks(&mut w, masks)?;
                    }
                }
            }
        } else if let Some(masks) = &masks {
            // A mask with no picture (transitions, button areas).
            save_masks(&mut w, masks)?;
        }

        if parts.contains_key("MOS") {
            let frames = wipf_of(&read("MOS")?, "MOS")?.frames;
            for (file, frame) in frame_names(name, frames.len(), "_mos").iter().zip(&frames) {
                w.frame(file, frame)?;
            }
        }

        // ANM, TBL, TXT, MAT, OGG… unchanged.
        for entry in entries {
            if !IMAGE_TYPES.contains(&entry.ext.to_ascii_uppercase().as_str()) {
                let data = arc.read(entry).map_err(|e| e.to_string())?;
                w.raw(&entry.file_name(), &data)?;
            }
        }
        Ok(())
    })();
    let record = (result.is_ok() && !w.files.is_empty()).then(|| {
        let files: Map<String, Value> =
            w.files.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
        json!({ "composed": composed, "files": files })
    });
    NameResult {
        images: w.images,
        others: w.others,
        error: result.err().map(|e| format!("{label}: {e}")),
        warnings: w.warnings,
        record,
    }
}

fn read_images_info(folder: &Path) -> Map<String, Value> {
    fs::read_to_string(folder.join(IMAGES_FILE))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|value| value.as_object().cloned())
        .unwrap_or_default()
}

fn write_images_info(folder: &Path, info: &Map<String, Value>) -> Result<(), String> {
    let sorted: BTreeMap<&String, &Value> = info.iter().collect();
    let value = serde_json::to_value(sorted).expect("JSON values serialize");
    write_atomic(&folder.join(IMAGES_FILE), to_json(&value).as_bytes())
}

/// One pack being extracted.
struct Target {
    path: PathBuf,
    out: PathBuf,
}

struct Job {
    target: usize,
    name: String,
    entries: Vec<Entry>,
}

/// Opens a pack once per worker.
fn open_cached<'a>(
    open: &'a mut HashMap<usize, Arc<BufReader<File>>>,
    index: usize,
    path: &Path,
) -> Result<&'a mut Arc<BufReader<File>>, String> {
    Ok(match open.entry(index) {
        std::collections::hash_map::Entry::Occupied(arc) => arc.into_mut(),
        std::collections::hash_map::Entry::Vacant(slot) => {
            slot.insert(Arc::open(path).map_err(|e| e.to_string())?)
        }
    })
}

/// `vntools advhd images`.
pub fn images(src: &Path, out_root: &Path, options: &ImagesOptions) -> Result<(), String> {
    let start = Instant::now();
    let workers = options.workers.unwrap_or_else(default_workers).max(1);
    let mut targets = Vec::new();
    let mut infos: Vec<Map<String, Value>> = Vec::new();
    let mut jobs = Vec::new();
    let mut skipped = 0;
    for path in find_arcs(src, options.audio)? {
        let arc = Arc::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        // Members grouped by name, in order of first appearance.
        let mut groups: Vec<(String, Vec<Entry>)> = Vec::new();
        let mut index: HashMap<String, usize> = HashMap::new();
        for entry in arc.entries() {
            let ext = entry.ext.to_ascii_uppercase();
            if ext == "WSC" || (ext == "OGG" && !options.audio) {
                continue;
            }
            let slot = *index.entry(entry.name.clone()).or_insert_with(|| {
                groups.push((entry.name.clone(), Vec::new()));
                groups.len() - 1
            });
            groups[slot].1.push(entry.clone());
        }
        if groups.is_empty() {
            continue;
        }
        let out = out_root.join(stem(&path));
        fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
        let progress = out.join(PROGRESS_FILE);
        let done: HashSet<String> = if options.resume {
            fs::read_to_string(&progress)
                .map(|t| t.lines().map(str::to_owned).collect())
                .unwrap_or_default()
        } else {
            fs::write(&progress, "").map_err(|e| format!("{}: {e}", progress.display()))?;
            HashSet::new()
        };
        infos.push(if options.resume {
            read_images_info(&out)
        } else {
            Map::new()
        });
        for (name, entries) in groups {
            if done.contains(&name) {
                skipped += 1;
            } else {
                jobs.push(Job {
                    target: targets.len(),
                    name,
                    entries,
                });
            }
        }
        targets.push(Target { path, out });
    }

    let (mut images, mut others) = (0, 0);
    let (mut errors, mut warnings) = (Vec::new(), Vec::new());
    let next = AtomicUsize::new(0);
    let (send, receive) = mpsc::channel();
    let collected = std::thread::scope(|scope| -> Result<(), String> {
        for _ in 0..workers.min(jobs.len()) {
            let send = send.clone();
            let (jobs, targets, next) = (&jobs, &targets, &next);
            scope.spawn(move || {
                let mut open = HashMap::new();
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(job) = jobs.get(i) else { break };
                    let target = &targets[job.target];
                    let label = format!("{}/{}", stem(&target.path), job.name);
                    let result = match open_cached(&mut open, job.target, &target.path) {
                        Ok(arc) => process_name(
                            arc,
                            &label,
                            &job.name,
                            &job.entries,
                            &target.out,
                            options.compose,
                            options.png_level,
                        ),
                        Err(e) => NameResult {
                            images: 0,
                            others: 0,
                            error: Some(format!("{label}: {e}")),
                            warnings: Vec::new(),
                            record: None,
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
            warnings.extend(result.warnings);
            if let Some(record) = result.record {
                infos[job.target].insert(job.name.clone(), record);
            }
            match result.error {
                Some(error) => errors.push(error),
                None => {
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
                    writeln!(file, "{}", job.name).map_err(|e| e.to_string())?;
                }
            }
            finished += 1;
            if finished % 100 == 0 || finished == jobs.len() {
                eprint!("\r {finished}/{} pictures", jobs.len());
            }
        }
        if !jobs.is_empty() {
            eprintln!();
        }
        Ok(())
    });
    // Also after an error: what was extracted can be repacked.
    for (target, info) in targets.iter().zip(&infos) {
        write_images_info(&target.out, info)?;
    }
    collected?;
    for warning in &warnings {
        println!(" warning: {warning}");
    }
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
        Err(format!("{} pictures failed", errors.len()))
    }
}

/// The folder of one pack's pictures: the one given, or `<given>/<pack>`.
fn find_images_folder(folder: &Path, arc_path: &Path) -> Result<PathBuf, String> {
    let nested = folder.join(stem(arc_path));
    let folder = if !folder.join(IMAGES_FILE).exists() && nested.join(IMAGES_FILE).exists() {
        nested
    } else {
        folder.to_owned()
    };
    if !folder.join(IMAGES_FILE).exists() {
        return Err(format!(
            "{IMAGES_FILE} not found in {}: extract the pictures first with `images`",
            folder.display()
        ));
    }
    Ok(folder)
}

fn sha1_file(path: &Path) -> Option<String> {
    fs::read(path).ok().map(|data| hex_digest(&data))
}

/// Encodes a WIPF picture again with new frames (one picture each),
/// keeping depth, palettes, positions and the unknown word. Unchanged
/// pixels give the original bytes back.
fn rebuild_wipf(original: &[u8], images: &[Image], allow_resize: bool) -> Result<Vec<u8>, String> {
    let picture = Wipf::read(original).map_err(|e| e.to_string())?;
    if images.len() != picture.frames.len() {
        return Err(format!(
            "expected {} frames, found {}",
            picture.frames.len(),
            images.len()
        ));
    }
    let mut frames = Vec::new();
    for (k, (frame, image)) in picture.frames.iter().zip(images).enumerate() {
        if (image.width, image.height) != (frame.width, frame.height) && !allow_resize {
            return Err(format!(
                "frame {k} is {} and the original is ({}, {}) (use --allow-resize if this is intended)",
                image.size(),
                frame.width,
                frame.height
            ));
        }
        let data = match &frame.palette {
            None => planes_from_rgb(&image.rgb()),
            Some(palette) => indices_from_grey(&image.grey(), palette),
        };
        frames.push(Frame {
            width: image.width,
            height: image.height,
            data,
            ..frame.clone()
        });
    }
    if frames == picture.frames {
        return Ok(original.to_vec());
    }
    Wipf {
        bpp: picture.bpp,
        frames,
    }
    .write()
    .map_err(|e| e.to_string())
}

/// A `PNG` member again: RGB at the best compression, or the original
/// bytes if the colours did not change.
fn rebuild_png(original: &[u8], image: &Image, allow_resize: bool) -> Result<Vec<u8>, String> {
    let old = decode_png(original)?;
    if (image.width, image.height) != (old.width, old.height) && !allow_resize {
        return Err(format!(
            "it is {} and the original is {} (use --allow-resize if this is intended)",
            image.size(),
            old.size()
        ));
    }
    let rgb = image.rgb();
    if (image.width, image.height) == (old.width, old.height) && rgb == old.rgb() {
        return Ok(original.to_vec());
    }
    Ok(encode_png(image.width, image.height, 3, &rgb, 9))
}

/// New members (type → data) of one picture whose PNG files changed.
fn rebuild_name(
    name: &str,
    parts: &HashMap<String, Vec<u8>>,
    record: &Value,
    folder: &Path,
    allow_resize: bool,
) -> Result<Vec<(String, Vec<u8>)>, String> {
    let files = record
        .get("files")
        .and_then(Value::as_object)
        .ok_or("no file list in the record")?;
    let changed: HashSet<&str> = files
        .iter()
        .filter(|(file, sha)| {
            sha1_file(&folder.join(file)).is_some_and(|now| Some(now.as_str()) != sha.as_str())
        })
        .map(|(file, _)| file.as_str())
        .collect();
    if changed.is_empty() {
        return Ok(Vec::new());
    }
    let composed = record
        .get("composed")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let count = |ext: &str| {
        parts
            .get(ext)
            .and_then(|d| wipf::frame_count(d))
            .unwrap_or(0) as usize
    };
    let load = |names: &[String]| -> Result<Vec<Image>, String> {
        names.iter().map(|n| read_png(&folder.join(n))).collect()
    };
    let any_changed = |names: &[String]| names.iter().any(|n| changed.contains(n.as_str()));

    let mut out = Vec::new();
    let main = if parts.contains_key("PNG") {
        vec![format!("{name}.png")]
    } else if parts.contains_key("WIP") {
        frame_names(name, count("WIP"), "")
    } else {
        Vec::new()
    };
    if any_changed(&main) {
        let images = load(&main)?;
        if let Some(original) = parts.get("PNG") {
            out.push(("PNG", rebuild_png(original, &images[0], allow_resize)?));
        } else {
            out.push(("WIP", rebuild_wipf(&parts["WIP"], &images, allow_resize)?));
        }
        if composed && let Some(original) = parts.get("MSK") {
            let alphas: Vec<Image> = images
                .iter()
                .map(|im| Image {
                    width: im.width,
                    height: im.height,
                    channels: 1,
                    pixels: im.alpha(),
                })
                .collect();
            out.push(("MSK", rebuild_wipf(original, &alphas, allow_resize)?));
        }
    }
    if !composed && let Some(original) = parts.get("MSK") {
        let names = frame_names(name, count("MSK"), "_msk");
        if any_changed(&names) {
            out.push(("MSK", rebuild_wipf(original, &load(&names)?, allow_resize)?));
        }
    }
    if let Some(original) = parts.get("MOS") {
        let names = frame_names(name, count("MOS"), "_mos");
        if any_changed(&names) {
            out.push(("MOS", rebuild_wipf(original, &load(&names)?, allow_resize)?));
        }
    }
    Ok(out
        .into_iter()
        .filter(|(ext, data)| parts.get(*ext) != Some(data))
        .map(|(ext, data)| (ext.to_owned(), data))
        .collect())
}

/// `vntools advhd images-pack`.
pub fn images_pack(
    original: &Path,
    folder: &Path,
    output: &Path,
    allow_resize: bool,
) -> Result<(), String> {
    let folder = find_images_folder(folder, original)?;
    let info = read_images_info(&folder);
    let mut arc = Arc::open(original).map_err(|e| format!("{}: {e}", original.display()))?;
    let entries = arc.entries().to_vec();
    let mut groups: HashMap<&str, HashMap<String, &Entry>> = HashMap::new();
    for entry in &entries {
        groups
            .entry(&entry.name)
            .or_default()
            .insert(entry.ext.to_ascii_uppercase(), entry);
    }
    let mut replaced: HashMap<(String, String), Vec<u8>> = HashMap::new();
    let (mut changed, mut errors) = (Vec::new(), Vec::new());
    for (name, record) in &info {
        let Some(group) = groups.get(name.as_str()) else {
            continue;
        };
        let mut parts = HashMap::new();
        for (ext, entry) in group {
            if IMAGE_TYPES.contains(&ext.as_str()) {
                parts.insert(ext.clone(), arc.read(entry).map_err(|e| e.to_string())?);
            }
        }
        match rebuild_name(name, &parts, record, &folder, allow_resize) {
            Ok(new) => {
                for (ext, data) in new {
                    changed.push(group[&ext].file_name());
                    replaced.insert((name.clone(), ext), data);
                }
            }
            Err(e) => errors.push(format!("{name}: {e}")),
        }
    }
    for error in &errors {
        println!(" ! {error}");
    }
    if !errors.is_empty() {
        return Err("the pack was not written: fix the errors and try again".to_owned());
    }

    let mut members = Vec::new();
    for entry in &entries {
        let key = (entry.name.clone(), entry.ext.to_ascii_uppercase());
        let data = match replaced.remove(&key) {
            Some(data) => data,
            None => arc.read(entry).map_err(|e| e.to_string())?,
        };
        members.push((entry.name.clone(), entry.ext.clone(), data));
    }
    let mut temporary = output.as_os_str().to_owned();
    temporary.push(".tmp");
    let temporary = PathBuf::from(temporary);
    let result = File::create(&temporary)
        .map_err(|e| format!("{}: {e}", temporary.display()))
        .and_then(|file| {
            willplus_advhd::arc::write_arc(BufWriter::new(file), &members)
                .map_err(|e| e.to_string())?
                .flush()
                .map_err(|e| e.to_string())
        })
        .and_then(|()| {
            fs::rename(&temporary, output).map_err(|e| format!("{}: {e}", output.display()))
        });
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result?;
    for file in &changed {
        println!("  replaced: {file}");
    }
    println!(
        "pack written: {} ({} of {} members replaced)",
        output.display(),
        changed.len(),
        entries.len()
    );
    Ok(())
}

/// `vntools advhd audio`: the Ogg files of `Bgm.arc`, `Se.arc` and
/// `Voice.arc` (or of one given pack) to `<output>/<pack>/`.
pub fn audio(src: &Path, out_root: &Path) -> Result<(), String> {
    let arcs: Vec<PathBuf> = if src.is_file() {
        vec![src.to_owned()]
    } else {
        let mut arcs: Vec<PathBuf> = fs::read_dir(src)
            .map_err(|e| format!("{}: {e}", src.display()))?
            .filter_map(|item| item.ok().map(|i| i.path()))
            .filter(|p| is_arc(p) && AUDIO_ARCS.contains(&stem(p).to_lowercase().as_str()))
            .collect();
        arcs.sort();
        arcs
    };
    if arcs.is_empty() {
        return Err("there are no audio packs (Bgm.arc, Se.arc, Voice.arc)".to_owned());
    }
    let mut total = 0;
    for path in arcs {
        let mut arc = Arc::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let out = out_root.join(stem(&path));
        fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
        for entry in arc.entries().to_vec() {
            let file = entry.file_name();
            let Some(file) = safe_file_name(&file) else {
                eprintln!("warning: skipped {file:?}: not a safe file name");
                continue;
            };
            let data = arc.read(&entry).map_err(|e| e.to_string())?;
            write_atomic(&out.join(file), &data)?;
            total += 1;
        }
    }
    println!("audio extracted: {total} files in {}", out_root.display());
    Ok(())
}
