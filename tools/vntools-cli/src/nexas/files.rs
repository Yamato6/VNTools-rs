//! `vntools nexas extract | repack`: the members of the packs as files, and
//! back into a pack. The files and `_files.json` are the Python VNTools',
//! so either tool can repack the other's folder.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;

use clap::ValueEnum;
use giga_nexas::dat::Table;
use giga_nexas::fil::Mask;
use giga_nexas::nmv::{JPEG_VERSION, Nmv};
use giga_nexas::pac::{encode_name, unique_paths};
use giga_nexas::spm::{Picture, Spm};
use giga_nexas::{Entry, Member, Pac, PacWriter};
use serde_json::{Map, Value, json};

use super::visual::Visuals;
use super::{check_output, files_in, find_packs, is_packable, member_count, open, read_file};
use crate::members::Members;
use crate::sha1::hex_digest;
use crate::{
    decode_png_rgba, default_workers, encode_png, finish_temporary, progress, safe_member_path,
    to_json, write_atomic, write_temporary,
};

/// The file and the SHA-1 of every member extracted.
const FILES_FILE: &str = "_files.json";
/// The event pictures that are a part of another, completed.
const COMPOSED: &str = "_composed";
/// What a converted mask is called: `<name>.fil.png`.
pub const MASK_SUFFIX: &str = ".fil.png";
const PNG_LEVEL: u8 = 6;
/// `_files.json` is saved after this many members, for `--resume`.
const SAVE_EVERY: usize = 1000;

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Category {
    /// png, bmp, jpg, fil, spm
    Images,
    /// ogg, wav
    Audio,
    /// nmv, and the movies of the game folder
    Video,
    /// bin
    Scripts,
    /// dat and anything else
    Data,
}

impl Category {
    fn of(extension: &str) -> Self {
        match extension {
            "png" | "bmp" | "jpg" | "jpeg" | "fil" | "spm" => Self::Images,
            "ogg" | "wav" => Self::Audio,
            "nmv" | "mpg" | "mpeg" => Self::Video,
            "bin" => Self::Scripts,
            _ => Self::Data,
        }
    }
}

pub struct ExtractOptions {
    pub members: Members,
    /// Empty for all.
    pub only: Vec<Category>,
    pub resume: bool,
    pub convert: bool,
    pub extras: bool,
    /// Sprites and parts of event pictures are also put together.
    pub composed: bool,
    pub workers: Option<usize>,
}

impl ExtractOptions {
    fn wants(&self, category: Category) -> bool {
        self.only.is_empty() || self.only.contains(&category)
    }
}

/// Where a member was written, as `_files.json` keeps it.
struct Record {
    file: String,
    sha1: String,
    /// The mask was converted to PNG.
    mask: bool,
}

type Records = BTreeMap<String, Record>;

/// The name of a member in `_files.json`: as in the pack, with its number
/// if it repeats one.
fn key_of(path: &str) -> String {
    path.replace('/', "\\")
}

fn read_records(folder: &Path) -> Result<Records, String> {
    let path = folder.join(FILES_FILE);
    let invalid = || format!("{}: not a list of extracted files", path.display());
    let text = String::from_utf8(read_file(&path)?).map_err(|_| invalid())?;
    let info: Value = serde_json::from_str(&text).map_err(|_| invalid())?;
    let files = info["files"].as_object().ok_or_else(invalid)?;
    files
        .iter()
        .map(|(key, record)| {
            let record = Record {
                file: record[0].as_str().ok_or_else(invalid)?.to_owned(),
                sha1: record[1].as_str().ok_or_else(invalid)?.to_owned(),
                mask: record[2] == "fil",
            };
            Ok((key.clone(), record))
        })
        .collect()
}

fn write_records(folder: &Path, pack: &Path, records: &Records) -> Result<(), String> {
    let files: Map<String, Value> = records
        .iter()
        .map(|(key, r)| {
            let conversion = r.mask.then_some("fil");
            (key.clone(), json!([r.file, r.sha1, conversion]))
        })
        .collect();
    let pack = pack.file_name().unwrap_or_default().to_string_lossy();
    let info = json!({ "pac": pack, "files": files });
    write_atomic(&folder.join(FILES_FILE), to_json(&info).as_bytes())
}

/// What was written for a member.
struct Extracted {
    record: Record,
    extras: usize,
    /// Sprite patterns left out, as their pictures are not in the pack.
    unshown: usize,
    warnings: Vec<String>,
}

#[derive(Default)]
struct Totals {
    files: usize,
    converted: usize,
    extras: usize,
    skipped: usize,
    errors: usize,
    unshown: usize,
}

pub fn extract(source: &Path, output: &Path, options: &ExtractOptions) -> Result<(), String> {
    let mut totals = Totals::default();
    for path in find_packs(source)? {
        extract_pack(&path, output, options, &mut totals)?;
    }
    if source.is_dir() && options.members.is_all() && options.wants(Category::Video) {
        copy_movies(source, output, options.resume, &mut totals)?;
    }
    println!(
        "{} files ({} converted), {} extra files, {} already done, {} errors",
        totals.files, totals.converted, totals.extras, totals.skipped, totals.errors
    );
    if totals.unshown > 0 {
        // Faces that the pack does not hold: the game never shows them.
        println!(
            "{} sprite patterns not put together: their pictures are not in the pack",
            totals.unshown
        );
    }
    if totals.errors > 0 {
        return Err(format!("{} members failed", totals.errors));
    }
    Ok(())
}

fn extract_pack(
    path: &Path,
    output: &Path,
    options: &ExtractOptions,
    totals: &mut Totals,
) -> Result<(), String> {
    let entries = open(path)?.entries().to_vec();
    let folder = output.join(path.file_stem().unwrap_or_default());
    let merge = options.resume || !options.members.is_all();
    let mut records = if merge && folder.join(FILES_FILE).exists() {
        read_records(&folder)?
    } else {
        Records::new()
    };
    let mut jobs: Vec<(&Entry, String)> = Vec::new();
    for (entry, file) in entries.iter().zip(unique_paths(&entries)) {
        if !options.members.has(&entry.name) || !options.wants(Category::of(&entry.extension())) {
            continue;
        }
        if safe_member_path(&file).is_none() {
            eprintln!("warning: skipped {file:?}: not a safe file name");
            continue;
        }
        let done = options.resume
            && records
                .get(&key_of(&file))
                .is_some_and(|r| folder.join(&r.file).is_file());
        if done {
            totals.skipped += 1;
        } else {
            jobs.push((entry, file));
        }
    }
    if jobs.is_empty() {
        return Ok(());
    }
    fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let has_pictures =
        (jobs.iter()).any(|(entry, _)| matches!(entry.extension().as_str(), "bmp" | "png"));
    let visuals = if options.extras && options.composed && has_pictures {
        Visuals::beside(path).unwrap_or_else(|e| {
            eprintln!("warning: the parts of pictures are not completed: {e}");
            None
        })
    } else {
        None
    };
    let visuals = visuals.as_ref().map(|visuals| (visuals, path));

    // Where a name repeats, sprites use the first member, as on disk.
    let mut by_name: HashMap<String, &Entry> = HashMap::new();
    for entry in &entries {
        by_name.entry(entry.name.to_lowercase()).or_insert(entry);
    }
    let workers = options.workers.unwrap_or_else(default_workers).max(1);
    let next = AtomicUsize::new(0);
    let (send, receive) = mpsc::channel();
    let (mut count, mut finished) = (0, 0);
    let collected = std::thread::scope(|scope| -> Result<(), String> {
        for _ in 0..workers.min(jobs.len()) {
            let send = send.clone();
            let (jobs, next, folder, by_name) = (&jobs, &next, &folder, &by_name);
            scope.spawn(move || {
                let mut pac = open(path);
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some((entry, file)) = jobs.get(i) else {
                        break;
                    };
                    let result = match &mut pac {
                        Ok(pac) => {
                            let mut read = |e: &Entry| pac.read(e).map_err(|e| e.to_string());
                            let member = (*entry, file.as_str());
                            extract_member(&mut read, member, folder, by_name, visuals, options)
                        }
                        Err(e) => Err(e.clone()),
                    };
                    if send.send((i, result)).is_err() {
                        break;
                    }
                }
            });
        }
        drop(send);
        for (i, result) in receive {
            let file = &jobs[i].1;
            match result {
                Ok(done) => {
                    for warning in done.warnings {
                        eprintln!("warning: {file}: {warning}");
                    }
                    count += 1;
                    totals.converted += usize::from(done.record.mask);
                    totals.extras += done.extras;
                    totals.unshown += done.unshown;
                    records.insert(key_of(file), done.record);
                }
                Err(e) => {
                    eprintln!("error: {file}: {e}");
                    totals.errors += 1;
                }
            }
            finished += 1;
            progress::report(finished, jobs.len());
            if finished % SAVE_EVERY == 0 {
                write_records(&folder, path, &records)?;
            }
        }
        Ok(())
    });
    collected?;
    write_records(&folder, path, &records)?;
    totals.files += count;
    println!(
        "extracted {count} of {} members to {}",
        entries.len(),
        folder.display()
    );
    Ok(())
}

/// Writes a file under `folder`, making the folders in between.
fn write_in(folder: &Path, file: &str, data: &[u8]) -> Result<(), String> {
    let target = folder.join(file);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    write_atomic(&target, data)
}

fn without_extension(file: &str) -> &str {
    file.rsplit_once('.').map_or(file, |(stem, _)| stem)
}

type ReadMember<'a> = dyn FnMut(&Entry) -> Result<Vec<u8>, String> + 'a;

fn extract_member(
    read: &mut ReadMember,
    (entry, file): (&Entry, &str),
    folder: &Path,
    by_name: &HashMap<String, &Entry>,
    visuals: Option<(&Visuals, &Path)>,
    options: &ExtractOptions,
) -> Result<Extracted, String> {
    let data = read(entry)?;
    let extension = entry.extension();
    if extension == "fil" && options.convert {
        let mask = Mask::parse(&data).map_err(|e| e.to_string())?;
        if mask.pixels.is_empty() {
            return Err("the mask is empty".to_owned());
        }
        let png = encode_png(mask.width, mask.height, 1, &mask.pixels, PNG_LEVEL);
        let file = format!("{}{MASK_SUFFIX}", without_extension(file));
        write_in(folder, &file, &png)?;
        return Ok(Extracted {
            record: Record {
                file,
                sha1: hex_digest(&png),
                mask: true,
            },
            extras: 0,
            unshown: 0,
            warnings: Vec::new(),
        });
    }
    write_in(folder, file, &data)?;
    let mut done = Extracted {
        record: Record {
            file: file.to_owned(),
            sha1: hex_digest(&data),
            mask: false,
        },
        extras: 0,
        unshown: 0,
        warnings: Vec::new(),
    };
    if options.extras {
        // The member itself is safe on disk, so these only warn.
        let result = match extension.as_str() {
            "spm" => sprite_extras(read, &data, file, folder, by_name, options, &mut done),
            "dat" => table_extras(&data, file, folder, &mut done),
            "nmv" => animation_extras(&data, file, folder, &mut done),
            "bmp" | "png" => match visuals {
                Some((visuals, pack)) => {
                    composed_extra((visuals, pack), &data, file, folder, &mut done)
                }
                None => Ok(()),
            },
            _ => Ok(()),
        };
        if let Err(e) = result {
            done.warnings.push(e);
        }
    }
    Ok(done)
}

/// A part of an event picture, drawn on its base as the game shows it, in
/// `_composed`.
fn composed_extra(
    (visuals, pack): (&Visuals, &Path),
    data: &[u8],
    file: &str,
    folder: &Path,
    done: &mut Extracted,
) -> Result<(), String> {
    if visuals.partial(file).is_none() {
        return Ok(());
    }
    let Some(picture) = visuals.compose(pack, file, data) else {
        return Ok(());
    };
    let picture = picture?;
    let rgb: Vec<u8> = (picture.pixels.chunks_exact(4))
        .flat_map(|p| [p[0], p[1], p[2]])
        .collect();
    let png = encode_png(picture.width, picture.height, 3, &rgb, PNG_LEVEL);
    let (parent, name) = file.rsplit_once('/').map_or(("", file), |(p, n)| (p, n));
    let target = format!("{parent}/{COMPOSED}/{}.png", without_extension(name));
    write_in(folder, target.trim_start_matches('/'), &png)?;
    done.extras += 1;
    Ok(())
}

fn table_extras(
    data: &[u8],
    file: &str,
    folder: &Path,
    done: &mut Extracted,
) -> Result<(), String> {
    let table = Table::parse(data).map_err(|e| e.to_string())?;
    // The byte order mark tells spreadsheets that it is UTF-8.
    let csv = format!("\u{feff}{}", table.to_csv());
    write_in(folder, &format!("_csv/{file}.csv"), csv.as_bytes())?;
    done.extras += 1;
    Ok(())
}

/// The frames as the two JPEG they are made of: colour and transparency.
fn animation_extras(
    data: &[u8],
    file: &str,
    folder: &Path,
    done: &mut Extracted,
) -> Result<(), String> {
    let nmv = Nmv::parse(data).map_err(|e| e.to_string())?;
    if nmv.version != JPEG_VERSION {
        return Err(format!("version {} frames are not known", nmv.version));
    }
    let frames = format!("_frames/{}", without_extension(file));
    for (i, frame) in nmv.frames.iter().enumerate() {
        let (color, alpha) = frame.jpegs().map_err(|e| e.to_string())?;
        write_in(folder, &format!("{frames}/{i:03}.jpg"), color)?;
        write_in(folder, &format!("{frames}/{i:03}_alpha.jpg"), alpha)?;
        done.extras += 2;
    }
    let times: Vec<u32> = nmv.frames.iter().map(|f| f.time).collect();
    let timing = json!({ "width": nmv.width, "height": nmv.height, "ms": times });
    let timing = timing.to_string();
    write_in(folder, &format!("{frames}/_timing.json"), timing.as_bytes())
}

fn sprite_json(spm: &Spm) -> Value {
    let patterns: Vec<Value> = spm
        .patterns
        .iter()
        .map(|p| {
            let parts: Vec<Value> = p
                .parts
                .iter()
                .map(|q| {
                    json!({
                        "image": q.image, "dest": q.dest, "size": q.size,
                        "src": q.src, "flags": q.flags,
                    })
                })
                .collect();
            let [a, b, c] = p.unknown;
            json!({
                "size": p.size, "box": p.bounds, "extra": [a, b, c], "area_slots": p.area_slots,
                "areas": p.areas, "parts": parts,
            })
        })
        .collect();
    let groups: Vec<Value> = spm
        .groups
        .iter()
        .map(|group| {
            let animations: Vec<Value> = group
                .animations
                .iter()
                .map(|a| {
                    let frames: Vec<Value> = a
                        .frames
                        .iter()
                        .map(|f| json!([f.duration, f.patterns]))
                        .collect();
                    json!({ "name": a.name, "extra": a.unknown, "frames": frames })
                })
                .collect();
            json!({ "patterns_per_frame": group.patterns_per_frame, "animations": animations })
        })
        .collect();
    json!({ "images": spm.images, "patterns": patterns, "groups": groups })
}

fn sprite_extras(
    read: &mut ReadMember,
    data: &[u8],
    file: &str,
    folder: &Path,
    by_name: &HashMap<String, &Entry>,
    options: &ExtractOptions,
    done: &mut Extracted,
) -> Result<(), String> {
    let spm = Spm::parse(data).map_err(|e| e.to_string())?;
    let info = to_json(&sprite_json(&spm));
    write_in(folder, &format!("_spm/{file}.json"), info.as_bytes())?;
    done.extras += 1;
    if !options.composed {
        return Ok(());
    }
    let used: HashSet<usize> = spm
        .patterns
        .iter()
        .flat_map(|p| &p.parts)
        .map(|part| part.image)
        .collect();
    let mut pictures: HashMap<usize, Picture> = HashMap::new();
    for i in used {
        let name = &spm.images[i];
        if let Some(entry) = by_name.get(&name.to_lowercase()) {
            let (width, height, pixels) =
                decode_png_rgba(&read(entry)?).map_err(|e| format!("{name}: {e}"))?;
            pictures.insert(
                i,
                Picture {
                    width,
                    height,
                    pixels,
                },
            );
        }
    }
    for (i, pattern) in spm.patterns.iter().enumerate() {
        if pattern.parts.is_empty() || pattern.size.iter().any(|&n| n <= 0) {
            continue; // not used
        }
        if pattern
            .parts
            .iter()
            .any(|p| !pictures.contains_key(&p.image))
        {
            done.unshown += 1;
            continue;
        }
        match spm.compose(pattern, |i| pictures.get(&i)) {
            Ok(p) => {
                let png = encode_png(p.width, p.height, 4, &p.pixels, PNG_LEVEL);
                let file = format!("_sprites/{}_{i:02}.png", without_extension(file));
                write_in(folder, &file, &png)?;
                done.extras += 1;
            }
            Err(e) => done.warnings.push(format!("pattern {i}: {e}")),
        }
    }
    Ok(())
}

/// Copies the loose MPEG movies of the game to `<output>/Movie`.
fn copy_movies(
    game: &Path,
    output: &Path,
    resume: bool,
    totals: &mut Totals,
) -> Result<(), String> {
    let source = game.join("Movie");
    if !source.is_dir() {
        return Ok(());
    }
    let folder = output.join("Movie");
    for (name, path) in files_in(&source)? {
        let lower = name.to_lowercase();
        if name.contains('/') || !(lower.ends_with(".mpg") || lower.ends_with(".mpeg")) {
            continue;
        }
        let target = folder.join(&name);
        let len = |p: &Path| fs::metadata(p).map(|m| m.len()).ok();
        if resume && len(&target).is_some() && len(&target) == len(&path) {
            totals.skipped += 1;
            continue;
        }
        fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        let temporary = folder.join(format!("{name}.tmp"));
        fs::copy(&path, &temporary).map_err(|e| format!("{}: {e}", path.display()))?;
        finish_temporary(&temporary, &target)?;
        totals.files += 1;
    }
    Ok(())
}

pub struct RepackOptions {
    pub patch: bool,
    pub add_new: bool,
    pub allow_resize: bool,
}

/// The folder of `_files.json`: `folder` itself or, for the folder of a
/// whole extraction, its `<pack>` subfolder.
fn find_files_folder(folder: &Path, pack: &Path) -> Result<PathBuf, String> {
    [
        folder.to_owned(),
        folder.join(pack.file_stem().unwrap_or_default()),
    ]
    .into_iter()
    .find(|f| f.join(FILES_FILE).is_file())
    .ok_or_else(|| {
        format!(
            "{FILES_FILE} not found in {}: extract the pack first with `vntools nexas extract`",
            folder.display()
        )
    })
}

/// Width and height of a PNG or BMP picture, from its header.
fn picture_size(data: &[u8]) -> Option<(u32, u32)> {
    let four = |at: usize| -> Option<[u8; 4]> { data.get(at..at + 4)?.try_into().ok() };
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some((u32::from_be_bytes(four(16)?), u32::from_be_bytes(four(20)?)))
    } else if data.starts_with(b"BM") {
        // A negative height only says that rows go from the top.
        let height = i32::from_le_bytes(four(22)?).unsigned_abs();
        Some((u32::from_le_bytes(four(18)?), height))
    } else {
        None
    }
}

fn check_size(
    new: Option<(u32, u32)>,
    old: Option<(u32, u32)>,
    allow_resize: bool,
) -> Result<(), String> {
    let Some((old_w, old_h)) = old.filter(|_| !allow_resize) else {
        return Ok(());
    };
    match new {
        Some((w, h)) if (w, h) == (old_w, old_h) => Ok(()),
        Some((w, h)) => Err(format!(
            "it is {w}x{h} and the original is {old_w}x{old_h} \
             (use --allow-resize if this is intended)"
        )),
        None => Err("it is no longer a PNG or BMP picture".to_owned()),
    }
}

/// The new contents of a member, from its edited file.
fn encode_member(
    file: Vec<u8>,
    original: &[u8],
    mask: bool,
    allow_resize: bool,
) -> Result<Vec<u8>, String> {
    if !mask {
        check_size(picture_size(&file), picture_size(original), allow_resize)?;
        return Ok(file);
    }
    let old = Mask::parse(original).map_err(|e| e.to_string())?;
    let (width, height, rgba) = decode_png_rgba(&file)?;
    check_size(
        Some((width, height)),
        Some((old.width, old.height)),
        allow_resize,
    )?;
    // Pillow's grey (ITU-R 601): grey pixels stay as they are.
    let pixels = rgba
        .chunks_exact(4)
        .map(|p| {
            let [r, g, b] = [p[0], p[1], p[2]].map(u32::from);
            ((r * 19595 + g * 38470 + b * 7471 + 0x8000) >> 16) as u8
        })
        .collect();
    Ok(Mask {
        width,
        height,
        pixels,
    }
    .to_bytes())
}

pub fn repack(
    original: &Path,
    folder: &Path,
    output: &Path,
    options: &RepackOptions,
) -> Result<(), String> {
    let folder = find_files_folder(folder, original)?;
    check_output(output, &folder)?;
    let records = read_records(&folder)?;
    let mut pac = open(original)?;
    if options.patch {
        refuse_replacing(original, output)?;
    }
    let entries = pac.entries().to_vec();
    let paths = unique_paths(&entries);

    let mut replaced: HashMap<usize, Vec<u8>> = HashMap::new();
    let mut claimed: HashSet<String> = paths.iter().map(|p| p.to_lowercase()).collect();
    let mut failed = 0;
    for (i, (entry, path)) in entries.iter().zip(&paths).enumerate() {
        let Some(record) = records.get(&key_of(path)) else {
            continue;
        };
        claimed.insert(record.file.to_lowercase());
        let file = folder.join(&record.file);
        if !file.is_file() {
            continue; // deleted: the original stays
        }
        let data = read_file(&file)?;
        if hex_digest(&data) == record.sha1 {
            continue;
        }
        let old = pac.read(entry).map_err(|e| e.to_string())?;
        match encode_member(data, &old, record.mask, options.allow_resize) {
            Ok(new) if new == old => {} // saved again without changes
            Ok(new) => {
                replaced.insert(i, new);
            }
            Err(e) => {
                eprintln!("error: {}: {e}", record.file);
                failed += 1;
            }
        }
    }
    if failed > 0 {
        return Err(format!(
            "{failed} files cannot be packed; the pack was not written"
        ));
    }
    let mut added = Vec::new();
    if options.add_new {
        added = files_in(&folder)?;
        added.retain(|(name, _)| is_packable(name) && !claimed.contains(&name.to_lowercase()));
        super::refuse_converted(added.iter().map(|(name, _)| name))?;
    }
    if replaced.is_empty() && added.is_empty() {
        println!("no file was edited since the extraction: nothing was written");
        return Ok(());
    }

    write_edited(pac, &paths, &replaced, &added, options.patch, output)
}

/// Whether a member was numbered by `unique_paths`, as its name was taken.
fn is_repeat(entry: &Entry, path: &str) -> bool {
    entry.name.replace('\\', "/") != path
}

/// A patch pack only holds what changed, so it must not be the original.
pub fn refuse_replacing(original: &Path, output: &Path) -> Result<(), String> {
    let same_file = matches!(
        (original.canonicalize(), output.canonicalize()),
        (Ok(a), Ok(b)) if a == b
    );
    if same_file {
        return Err("a patch pack cannot replace the original".to_owned());
    }
    Ok(())
}

/// Writes a copy of `pac` with the members `replaced`, by index, and the
/// files `added`; or, as a `patch`, only those. `paths` names the members.
/// The output may be the original.
///
/// The game only loads the first member of each name. Edited repeats are
/// left out of a patch, where they would take the place of that first one.
pub fn write_edited(
    mut pac: Pac<BufReader<File>>,
    paths: &[String],
    replaced: &HashMap<usize, Vec<u8>>,
    added: &[(String, PathBuf)],
    patch: bool,
    output: &Path,
) -> Result<(), String> {
    let entries = pac.entries().to_vec();
    let mut repeats: Vec<usize> = replaced.keys().copied().collect();
    repeats.retain(|&i| is_repeat(&entries[i], &paths[i]));
    repeats.sort_unstable();
    for &i in &repeats {
        eprintln!(
            "warning: {}: the game only loads the first member of this name{}",
            paths[i],
            if patch { "; left out of the patch" } else { "" }
        );
    }
    let kept: Vec<usize> = (0..entries.len())
        .filter(|i| !patch || (replaced.contains_key(i) && !repeats.contains(i)))
        .collect();
    let count = kept.len() + added.len();
    if count == 0 {
        return Err("nothing is left to write".to_owned());
    }
    let replaced_count = kept.iter().filter(|i| replaced.contains_key(i)).count();
    let temporary = write_temporary(output, |out| {
        let mut writer = PacWriter::new(out, member_count(count)?, pac.compression())
            .map_err(|e| e.to_string())?;
        for &i in &kept {
            let entry = &entries[i];
            let stored;
            let member = if let Some(new) = replaced.get(&i) {
                println!("  replaced: {}", paths[i]);
                Member::Data(new)
            } else {
                stored = pac.read_stored(entry).map_err(|e| e.to_string())?;
                Member::Stored {
                    bytes: &stored,
                    size: entry.size,
                }
            };
            writer
                .write_member(&entry.name_bytes, member)
                .map_err(|e| format!("{}: {e}", entry.name))?;
        }
        for (name, path) in added {
            println!("  added: {name}");
            let name = encode_name(&key_of(name)).map_err(|e| e.to_string())?;
            writer
                .write_member(&name, Member::Data(&read_file(path)?))
                .map_err(|e| format!("{}: {e}", path.display()))?;
        }
        writer.finish().map(drop).map_err(|e| e.to_string())
    })?;
    // The original is closed first, so it may be the output.
    drop(pac);
    finish_temporary(&temporary, output)?;
    println!(
        "packed {count} members into {} ({} replaced, {} added)",
        output.display(),
        replaced_count,
        added.len()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_come_from_the_header() {
        let png = encode_png(3, 2, 1, &[0; 6], 1);
        assert_eq!(picture_size(&png), Some((3, 2)));
        let mut bmp = b"BM".to_vec();
        bmp.resize(26, 0);
        bmp[18] = 5;
        bmp[22..26].copy_from_slice(&(-4i32).to_le_bytes());
        assert_eq!(picture_size(&bmp), Some((5, 4)));
        assert_eq!(picture_size(&bmp[..20]), None);
        assert_eq!(picture_size(b"OggS"), None);
    }

    #[test]
    fn masks_come_back_from_grey_or_colour() {
        let old = Mask {
            width: 2,
            height: 1,
            pixels: vec![0, 200],
        }
        .to_bytes();
        let grey = encode_png(2, 1, 1, &[0, 200], 1);
        assert_eq!(encode_member(grey, &old, true, false).unwrap(), old);
        let colour = encode_png(2, 1, 3, &[255, 0, 0, 200, 200, 200], 1);
        let new = encode_member(colour, &old, true, false).unwrap();
        assert_eq!(new[8..], [76, 200]);
        let large = encode_png(1, 1, 1, &[0], 1);
        assert!(encode_member(large.clone(), &old, true, false).is_err());
        assert_eq!(encode_member(large, &old, true, true).unwrap().len(), 9);
    }

    #[test]
    fn a_patch_leaves_out_the_repeats_the_game_never_loads() {
        let folder = std::env::temp_dir().join(format!("vntools-nexas-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let (original, output) = (folder.join("a.pac"), folder.join("b.pac"));
        let file = File::create(&original).unwrap();
        let mut writer = PacWriter::new(file, 3, giga_nexas::Compression::None).unwrap();
        for (name, data) in [("day.png", "1"), ("Day.png", "2"), ("x.png", "3")] {
            writer
                .write_member(name.as_bytes(), Member::Data(data.as_bytes()))
                .unwrap();
        }
        writer.finish().unwrap();

        let edit = |indexes: &[usize], patch| {
            let pac = open(&original).unwrap();
            let paths = unique_paths(pac.entries());
            let replaced = indexes.iter().map(|&i| (i, b"new".to_vec())).collect();
            write_edited(pac, &paths, &replaced, &[], patch, &output)?;
            let mut pac = open(&output).unwrap();
            let entries = pac.entries().to_vec();
            Ok::<_, String>(
                entries
                    .iter()
                    .map(|e| (e.name.clone(), pac.read(e).unwrap()))
                    .collect::<Vec<_>>(),
            )
        };
        let new = |name: &str| (name.to_owned(), b"new".to_vec());
        assert_eq!(edit(&[1, 2], true).unwrap(), [new("x.png")]);
        assert_eq!(
            edit(&[0, 1], true).unwrap(),
            [new("day.png")],
            "the first member of the name is kept"
        );
        assert!(edit(&[1], true).is_err());
        assert_eq!(edit(&[1], false).unwrap()[1], new("Day.png"));
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_picture_must_keep_its_size() {
        let old = encode_png(2, 1, 1, &[0; 2], 1);
        let new = encode_png(1, 2, 1, &[0; 2], 1);
        assert!(encode_member(new.clone(), &old, false, false).is_err());
        assert!(encode_member(b"text".to_vec(), &old, false, false).is_err());
        assert_eq!(encode_member(new.clone(), &old, false, true).unwrap(), new);
        let sound = b"OggS".to_vec();
        assert_eq!(
            encode_member(sound.clone(), b"", false, false).unwrap(),
            sound
        );
    }
}
