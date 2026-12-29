//! `vntools cs2 extract | repack`: the members of the packs as files, and
//! back into a pack. The files and `_files.json` are the Python VNTools',
//! so either tool can repack the other's folder.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;

use ares_cs2::int::encode_name;
use ares_cs2::{Entry, Hg3, Hg3Error, IntWriter};
use clap::ValueEnum;
use serde_json::{Map, Value, json};

use super::{KeyOption, Pack, find_packs, open, open_with_key};
use crate::members::Members;
use crate::sha1::{Sha1, hex_digest};
use crate::{
    check_output, decode_png_rgba, default_workers, encode_png, files_in, finish_temporary,
    is_packable, progress, read_file, safe_member_path, to_json, write_atomic, write_temporary,
};

/// The files and the SHA-1 of every member extracted.
const FILES_FILE: &str = "_files.json";
const PNG_LEVEL: u8 = 6;
/// `_files.json` is saved after this many members, for `--resume`.
const SAVE_EVERY: usize = 1000;

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Category {
    /// hg3, anm, png, bmp, jpg
    Images,
    /// ogg, wav
    Audio,
    /// mpg, wmv, ogv, avi, mp4
    Video,
    /// cst, kcs, fes
    Scripts,
    /// anything else
    Data,
}

impl Category {
    fn of(extension: &str) -> Self {
        match extension {
            "hg3" | "anm" | "png" | "bmp" | "jpg" | "jpeg" => Self::Images,
            "ogg" | "wav" => Self::Audio,
            "wmv" | "mpg" | "mpeg" | "ogv" | "avi" | "mp4" => Self::Video,
            "cst" | "kcs" | "fes" => Self::Scripts,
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
    pub workers: Option<usize>,
}

impl ExtractOptions {
    fn wants(&self, category: Category) -> bool {
        self.only.is_empty() || self.only.contains(&category)
    }
}

/// Where a member was written, as `_files.json` keeps it.
#[derive(Debug, PartialEq, Eq)]
struct Record {
    /// Each file and its SHA-1: one, or one per frame of a picture.
    files: Vec<(String, String)>,
    /// The picture was converted to PNG.
    picture: bool,
}

/// By the name of the member, as in the pack.
type Records = BTreeMap<String, Record>;

fn read_records(folder: &Path) -> Result<Records, String> {
    let path = folder.join(FILES_FILE);
    let invalid = || format!("{}: not a list of extracted files", path.display());
    let text = String::from_utf8(read_file(&path)?).map_err(|_| invalid())?;
    let info: Value = serde_json::from_str(&text).map_err(|_| invalid())?;
    let texts = |value: &Value| -> Option<Vec<String>> {
        let list = value.as_array()?.iter();
        list.map(|v| v.as_str().map(str::to_owned)).collect()
    };
    let members = info["files"].as_object().ok_or_else(invalid)?;
    members
        .iter()
        .map(|(name, record)| {
            let files = texts(&record[0]).ok_or_else(invalid)?;
            let digests = texts(&record[1]).ok_or_else(invalid)?;
            let safe = files.iter().all(|f| safe_member_path(f).is_some());
            if files.is_empty() || files.len() != digests.len() || !safe {
                return Err(invalid());
            }
            let record = Record {
                files: files.into_iter().zip(digests).collect(),
                picture: record[2] == "hg3",
            };
            Ok((name.clone(), record))
        })
        .collect()
}

fn write_records(folder: &Path, pack: &Path, records: &Records) -> Result<(), String> {
    let members: Map<String, Value> = records
        .iter()
        .map(|(name, r)| {
            let (files, digests): (Vec<_>, Vec<_>) = r.files.iter().cloned().unzip();
            let conversion = r.picture.then_some("hg3");
            (name.clone(), json!([files, digests, conversion]))
        })
        .collect();
    let pack = pack.file_name().unwrap_or_default().to_string_lossy();
    let info = json!({ "int": pack, "files": members });
    write_atomic(&folder.join(FILES_FILE), to_json(&info).as_bytes())
}

/// `pack` takes files as they are, so converted pictures would go in as PNG
/// that the game does not look for.
pub fn refuse_converted(folder: &Path) -> Result<(), String> {
    if !folder.join(FILES_FILE).is_file() {
        return Ok(());
    }
    let records = read_records(folder)?;
    let mut pictures = records.values().filter(|r| r.picture);
    let found = pictures.find_map(|r| r.files.iter().find(|(f, _)| folder.join(f).is_file()));
    match found {
        Some((file, _)) => Err(format!(
            "{file} is a converted picture: use `repack`, or `extract --raw` before `pack`"
        )),
        None => Ok(()),
    }
}

#[derive(Default)]
struct Totals {
    files: usize,
    pictures: usize,
    skipped: usize,
    errors: usize,
}

pub fn extract(
    source: &Path,
    output: &Path,
    options: &ExtractOptions,
    key: &KeyOption,
) -> Result<(), String> {
    let mut totals = Totals::default();
    for path in find_packs(source)? {
        extract_pack(&path, output, options, key, &mut totals)?;
    }
    println!(
        "{} files ({} pictures as PNG), {} members already done, {} errors",
        totals.files, totals.pictures, totals.skipped, totals.errors
    );
    if totals.errors > 0 {
        return Err(format!("{} members failed", totals.errors));
    }
    Ok(())
}

fn extract_pack(
    path: &Path,
    output: &Path,
    options: &ExtractOptions,
    key: &KeyOption,
    totals: &mut Totals,
) -> Result<(), String> {
    let (pack, key) = open_with_key(path, key)?;
    let entries = pack.entries().to_vec();
    drop(pack);
    let folder = output.join(path.file_stem().unwrap_or_default());
    let merge = options.resume || !options.members.is_all() || !options.only.is_empty();
    let mut records = if merge && folder.join(FILES_FILE).exists() {
        read_records(&folder)?
    } else {
        Records::new()
    };
    let mut jobs: Vec<(&Entry, String)> = Vec::new();
    for entry in &entries {
        if !options.members.has(&entry.name) || !options.wants(Category::of(&entry.extension())) {
            continue;
        }
        let file = entry.name.replace('\\', "/");
        if safe_member_path(&file).is_none() {
            eprintln!("warning: skipped {file:?}: not a safe file name");
            continue;
        }
        let is_there = |r: &Record| r.files.iter().all(|(f, _)| folder.join(f).is_file());
        if options.resume && records.get(&entry.name).is_some_and(is_there) {
            totals.skipped += 1;
        } else {
            jobs.push((entry, file));
        }
    }
    if jobs.is_empty() {
        return Ok(());
    }
    fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;

    let names = Names::new(&entries);
    let workers = options.workers.unwrap_or_else(default_workers).max(1);
    let next = AtomicUsize::new(0);
    let (send, receive) = mpsc::channel();
    let (mut count, mut finished) = (0, 0);
    let collected = std::thread::scope(|scope| -> Result<(), String> {
        for _ in 0..workers.min(jobs.len()) {
            let send = send.clone();
            let (jobs, next, folder, names) = (&jobs, &next, &folder, &names);
            scope.spawn(move || {
                let mut pack = Pack::open(path, key).map_err(|e| e.to_string());
                while let Some((entry, file)) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let result = match &mut pack {
                        Ok(pack) => {
                            extract_member(pack, entry, file, folder, names, options.convert)
                        }
                        Err(e) => Err(e.clone()),
                    };
                    if send.send((entry, result)).is_err() {
                        break;
                    }
                }
            });
        }
        drop(send);
        for (entry, result) in receive {
            let name = &entry.name;
            match result {
                Ok((record, warning)) => {
                    if let Some(warning) = warning {
                        eprintln!("warning: {name}: {warning}; saved as it is");
                    }
                    count += 1;
                    totals.files += record.files.len();
                    if record.picture {
                        totals.pictures += record.files.len();
                    }
                    records.insert(name.clone(), record);
                }
                Err(e) => {
                    eprintln!("error: {name}: {e}");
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
    println!(
        "extracted {count} of {} members to {}",
        entries.len(),
        folder.display()
    );
    Ok(())
}

fn without_extension(file: &str) -> &str {
    file.rsplit_once('.').map_or(file, |(stem, _)| stem)
}

/// The names of the PNG of a picture, one per frame.
fn frame_names(stem: &str, count: usize) -> Vec<String> {
    if count == 1 {
        return vec![format!("{stem}.png")];
    }
    let digits = (count - 1).to_string().len().max(2);
    (0..count)
        .map(|i| format!("{stem}_{i:0digits$}.png"))
        .collect()
}

/// The files that the members of a pack may take, in lower case.
struct Names {
    members: HashSet<String>,
    /// `NAME.png` for every `NAME.hg3`.
    pictures: HashSet<String>,
}

impl Names {
    fn new(entries: &[Entry]) -> Self {
        let members: HashSet<String> = entries
            .iter()
            .map(|e| e.name.replace('\\', "/").to_lowercase())
            .collect();
        let pictures = members
            .iter()
            .filter_map(|name| Some(format!("{}.png", name.strip_suffix(".hg3")?)))
            .collect();
        Names { members, pictures }
    }

    /// Whether the PNG of a picture would take the place of another
    /// member's file.
    fn is_taken(&self, files: &[String]) -> bool {
        files.iter().any(|file| {
            let file = file.to_lowercase();
            self.members.contains(&file) || (files.len() > 1 && self.pictures.contains(&file))
        })
    }
}

/// Makes the folders in between and returns the path.
fn prepare(folder: &Path, file: &str) -> Result<PathBuf, String> {
    let target = folder.join(file);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    Ok(target)
}

/// Writes the member's files. Also returns why a picture was not converted.
fn extract_member(
    pack: &mut Pack,
    entry: &Entry,
    file: &str,
    folder: &Path,
    names: &Names,
    convert: bool,
) -> Result<(Record, Option<String>), String> {
    let mut warning = None;
    if convert && entry.extension() == "hg3" {
        let data = pack.read(entry).map_err(|e| e.to_string())?;
        match decode_picture(&data) {
            Ok(frames) => {
                let files = frame_names(without_extension(file), frames.len());
                if !names.is_taken(&files) {
                    return write_pictures(folder, files, &frames).map(|r| (r, None));
                }
                warning = Some("its PNG would replace another file".to_owned());
            }
            Err(e @ (Hg3Error::NotHg3 | Hg3Error::Unsupported(_))) => warning = Some(e.to_string()),
            Err(e) => return Err(e.to_string()),
        }
    }
    let target = prepare(folder, file)?;
    let mut sha1 = Sha1::new();
    let temporary = write_temporary(&target, |out| {
        let mut out = Hashing {
            out,
            sha1: &mut sha1,
        };
        pack.copy(entry, &mut out).map_err(|e| e.to_string())
    })?;
    finish_temporary(&temporary, &target)?;
    let record = Record {
        files: vec![(file.to_owned(), sha1.hex_digest())],
        picture: false,
    };
    Ok((record, warning))
}

/// Width, height and RGBA pixels of every frame.
fn decode_picture(data: &[u8]) -> Result<Vec<(u32, u32, Vec<u8>)>, Hg3Error> {
    Hg3::parse(data)?
        .frames
        .iter()
        .map(|frame| {
            let info = frame.info()?;
            Ok((info.width, info.height, frame.decode()?))
        })
        .collect()
}

fn write_pictures(
    folder: &Path,
    files: Vec<String>,
    frames: &[(u32, u32, Vec<u8>)],
) -> Result<Record, String> {
    let files = files
        .into_iter()
        .zip(frames)
        .map(|(file, (width, height, rgba))| {
            let png = encode_png(*width, *height, 4, rgba, PNG_LEVEL);
            write_atomic(&prepare(folder, &file)?, &png)?;
            Ok((file, hex_digest(&png)))
        })
        .collect::<Result<_, String>>()?;
    Ok(Record {
        files,
        picture: true,
    })
}

struct Hashing<'a, W> {
    out: W,
    sha1: &'a mut Sha1,
}

impl<W: Write> Write for Hashing<'_, W> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let n = self.out.write(data)?;
        self.sha1.update(&data[..n]);
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }
}

fn digest_file(path: &Path) -> Result<String, String> {
    let mut sha1 = Sha1::new();
    let mut hashing = Hashing {
        out: io::sink(),
        sha1: &mut sha1,
    };
    File::open(path)
        .and_then(|mut file| io::copy(&mut file, &mut hashing))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(sha1.hex_digest())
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
            "{FILES_FILE} not found in {}: extract the pack first with `vntools cs2 extract`",
            folder.display()
        )
    })
}

/// What a member is replaced with.
pub enum New {
    Data(Vec<u8>),
    File(PathBuf),
}

impl New {
    fn size(&self) -> Result<u32, String> {
        let (size, name) = match self {
            New::Data(data) => (data.len() as u64, "its new contents".to_owned()),
            New::File(path) => {
                let name = path.display().to_string();
                let data = fs::metadata(path).map_err(|e| format!("{name}: {e}"))?;
                (data.len(), name)
            }
        };
        u32::try_from(size).map_err(|_| format!("{name}: too large for a pack"))
    }

    fn open(&self) -> Result<Box<dyn Read + '_>, String> {
        Ok(match self {
            New::Data(data) => Box::new(&data[..]),
            New::File(path) => {
                Box::new(File::open(path).map_err(|e| format!("{}: {e}", path.display()))?)
            }
        })
    }
}

/// The picture with its edited frames, or `None` if no pixel changed.
fn encode_picture(
    original: &[u8],
    folder: &Path,
    record: &Record,
    edited: &[usize],
) -> Result<Option<Vec<u8>>, String> {
    let mut picture = Hg3::parse(original).map_err(|e| e.to_string())?;
    if picture.frames.len() != record.files.len() {
        return Err("the number of frames is not that of the extraction".to_owned());
    }
    let mut changed = false;
    for &i in edited {
        let file = &record.files[i].0;
        let error = |e: &dyn std::fmt::Display| format!("{file}: {e}");
        let (width, height, rgba) =
            decode_png_rgba(&read_file(&folder.join(file))?).map_err(|e| error(&e))?;
        let frame = &mut picture.frames[i];
        let info = frame.info().map_err(|e| error(&e))?;
        let same_size = (width, height) == (info.width, info.height);
        if same_size && frame.decode().is_ok_and(|old| old == rgba) {
            continue; // saved again without changes
        }
        frame
            .set_pixels(width, height, &rgba)
            .map_err(|e| error(&e))?;
        changed = true;
    }
    Ok(changed.then(|| picture.to_bytes()))
}

/// The new contents of a member, if its files were edited. A deleted file
/// leaves the original.
fn edited_member(
    pack: &mut Pack,
    entry: &Entry,
    folder: &Path,
    record: &Record,
) -> Result<Option<New>, String> {
    let mut edited = Vec::new();
    for (i, (file, digest)) in record.files.iter().enumerate() {
        let path = folder.join(file);
        if path.is_file() && digest_file(&path)? != *digest {
            edited.push(i);
        }
    }
    if edited.is_empty() {
        return Ok(None);
    }
    if !record.picture {
        return Ok(Some(New::File(folder.join(&record.files[0].0))));
    }
    let original = pack.read(entry).map_err(|e| e.to_string())?;
    Ok(encode_picture(&original, folder, record, &edited)?.map(New::Data))
}

pub fn repack(
    original: &Path,
    folder: &Path,
    output: &Path,
    patch: bool,
    add_new: bool,
    key: &KeyOption,
) -> Result<(), String> {
    let folder = find_files_folder(folder, original)?;
    check_output(output, &folder)?;
    if patch {
        check_patch(original, output)?;
    }
    let records = read_records(&folder)?;
    let mut pack = open(original, key)?;
    let entries = pack.entries().to_vec();

    let mut replaced: HashMap<usize, New> = HashMap::new();
    let mut claimed: HashSet<String> = entries
        .iter()
        .map(|e| e.name.replace('\\', "/").to_lowercase())
        .collect();
    let mut failed = 0;
    for (i, entry) in entries.iter().enumerate() {
        let Some(record) = records.get(&entry.name) else {
            continue;
        };
        claimed.extend(record.files.iter().map(|(file, _)| file.to_lowercase()));
        match edited_member(&mut pack, entry, &folder, record) {
            Ok(Some(new)) => {
                replaced.insert(i, new);
            }
            Ok(None) => {}
            Err(e) => {
                eprintln!("error: {}: {e}", entry.name);
                failed += 1;
            }
        }
    }
    if failed > 0 {
        return Err(format!(
            "{failed} members cannot be packed; the pack was not written"
        ));
    }
    let mut added = Vec::new();
    if add_new {
        let mut files = files_in(&folder)?;
        files.retain(|(name, _)| is_packable(name) && !claimed.contains(&name.to_lowercase()));
        added.extend(
            files
                .into_iter()
                .map(|(name, path)| (name, New::File(path))),
        );
    }
    if replaced.is_empty() && added.is_empty() {
        println!("no file was edited since the extraction: nothing was written");
        return Ok(());
    }

    write_edited(pack, &replaced, &added, patch, output)
}

/// A patch pack only holds what changed, so it must not be the original; and
/// the game only looks for `update??.int`.
pub fn check_patch(original: &Path, output: &Path) -> Result<(), String> {
    let same_file = matches!(
        (original.canonicalize(), output.canonicalize()),
        (Ok(a), Ok(b)) if a == b
    );
    if same_file {
        return Err("a patch pack cannot replace the original".to_owned());
    }
    if !is_patch_name(output) {
        eprintln!(
            "warning: {}: the game only loads patch packs named update00.int to update99.int",
            output.display()
        );
    }
    Ok(())
}

fn is_patch_name(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let name = name.to_lowercase();
    name.strip_prefix("update")
        .and_then(|rest| rest.strip_suffix(".int"))
        .is_some_and(|n| n.len() == 2 && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Writes a copy of the pack with some members replaced, by their place, and
/// new ones at the end; or, as a `patch`, only those, not encrypted. The
/// output of a copy may be the original.
pub fn write_edited(
    mut pack: Pack,
    replaced: &HashMap<usize, New>,
    added: &[(String, New)],
    patch: bool,
    output: &Path,
) -> Result<(), String> {
    let entries: Vec<(usize, Entry)> = (pack.entries().iter().cloned().enumerate())
        .filter(|(i, _)| !patch || replaced.contains_key(i))
        .collect();
    let mut members = Vec::with_capacity(entries.len() + added.len());
    for (i, entry) in &entries {
        let size = match replaced.get(i) {
            Some(new) => new.size()?,
            None => entry.size,
        };
        members.push((entry.name_bytes.clone(), size));
    }
    for (name, new) in added {
        members.push((encode_name(name).map_err(|e| e.to_string())?, new.size()?));
    }
    let encryption = pack.encryption().filter(|_| !patch).cloned();
    let temporary = write_temporary(output, |out| {
        let mut writer =
            IntWriter::new(out, &members, encryption.as_ref()).map_err(|e| e.to_string())?;
        for (i, entry) in &entries {
            let written = if let Some(new) = replaced.get(i) {
                println!("  replaced: {}", entry.name);
                writer.write(new.open()?)
            } else {
                let stored = pack.stored(entry).map_err(|e| e.to_string())?;
                writer.write_stored(stored)
            };
            written.map_err(|e| format!("{}: {e}", entry.name))?;
        }
        for (name, new) in added {
            println!("  added: {name}");
            writer
                .write(new.open()?)
                .map_err(|e| format!("{name}: {e}"))?;
        }
        writer.finish().map(drop).map_err(|e| e.to_string())
    })?;
    // The original is closed first, so it may be the output.
    drop(pack);
    finish_temporary(&temporary, output)?;
    println!(
        "packed {} members into {} ({} replaced, {} added)",
        members.len(),
        output.display(),
        replaced.len(),
        added.len()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const NO_KEY: KeyOption = KeyOption { passphrase: None };

    /// A picture with frames of 2x1 pixels, all of one colour each.
    fn picture(colours: &[[u8; 4]]) -> Vec<u8> {
        let mut file = b"HG-3\x0c\0\0\0\0\x03\0\0".to_vec();
        for i in 0..colours.len() {
            let mut frame = (i as u32).to_le_bytes().to_vec();
            frame.extend_from_slice(b"stdinfo\0");
            for n in [44, 28, 2, 1, 32, 0, 0, 2, 1u32] {
                frame.extend_from_slice(&n.to_le_bytes());
            }
            frame.extend_from_slice(b"img0000\0\0\0\0\0\0\0\0\0");
            let last = i + 1 == colours.len();
            let size = if last { 0 } else { frame.len() as u32 + 4 };
            file.extend_from_slice(&size.to_le_bytes());
            file.extend_from_slice(&frame);
        }
        let mut picture = Hg3::parse(&file).unwrap();
        for (frame, colour) in picture.frames.iter_mut().zip(colours) {
            frame.set_pixels(2, 1, &colour.repeat(2)).unwrap();
        }
        picture.to_bytes()
    }

    fn write_pack(path: &Path, members: &[(&str, &[u8])]) {
        let table: Vec<_> = members
            .iter()
            .map(|(name, data)| (encode_name(name).unwrap(), data.len() as u32))
            .collect();
        let mut writer = IntWriter::new(File::create(path).unwrap(), &table, None).unwrap();
        for (_, data) in members {
            writer.write(*data).unwrap();
        }
        writer.finish().unwrap();
    }

    fn read_pack(path: &Path) -> Vec<(String, Vec<u8>)> {
        let mut pack = open(path, &NO_KEY).unwrap();
        let entries = pack.entries().to_vec();
        entries
            .iter()
            .map(|e| (e.name.clone(), pack.read(e).unwrap()))
            .collect()
    }

    #[test]
    fn edited_files_go_back_into_the_pack() {
        let folder = std::env::temp_dir().join(format!("vntools-cs2-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let (original, output) = (folder.join("image.int"), folder.join("new.int"));
        let one = picture(&[[1, 2, 3, 4]]);
        let two = picture(&[[5, 6, 7, 0], [8, 9, 10, 255]]);
        let members: [(&str, &[u8]); 6] = [
            ("one.hg3", &one),
            ("dir\\two.hg3", &two),
            ("taken.hg3", &one),
            ("taken.png", b"another picture"),
            ("odd.hg3", b"not a picture"),
            ("a.txt", b"text"),
        ];
        write_pack(&original, &members);
        let options = |resume, convert| ExtractOptions {
            members: Members::ALL,
            only: Vec::new(),
            resume,
            convert,
            workers: Some(2),
        };
        extract(&original, &folder, &options(false, true), &NO_KEY).unwrap();

        let files = folder.join("image");
        let names: Vec<String> = (files_in(&files).unwrap().into_iter())
            .map(|(name, _)| name)
            .collect();
        assert_eq!(
            names,
            [
                "_files.json",
                "a.txt",
                "dir/two_00.png",
                "dir/two_01.png",
                "odd.hg3",
                "one.png",
                "taken.hg3",
                "taken.png"
            ]
        );
        assert!(refuse_converted(&files).is_err());

        let run = |add_new| repack(&original, &folder, &output, false, add_new, &NO_KEY);
        run(false).unwrap();
        assert!(!output.exists(), "nothing was edited");

        // Saved again with other settings, the pixels are the same.
        let same = encode_png(2, 1, 4, &[1, 2, 3, 4, 1, 2, 3, 4], 0);
        fs::write(files.join("one.png"), same).unwrap();
        run(false).unwrap();
        assert!(!output.exists(), "no pixel changed");

        let new = encode_png(2, 1, 4, &[9; 8], 6);
        fs::write(files.join("dir/two_01.png"), new).unwrap();
        fs::write(files.join("a.txt"), "longer text").unwrap();
        fs::write(files.join("b.txt"), "new").unwrap();
        run(true).unwrap();
        let edited = picture(&[[5, 6, 7, 0], [9; 4]]);
        let mut expected: Vec<(String, Vec<u8>)> = members
            .iter()
            .map(|(name, data)| ((*name).to_owned(), data.to_vec()))
            .collect();
        expected[1].1 = edited;
        expected[5].1 = b"longer text".to_vec();
        expected.push(("b.txt".to_owned(), b"new".to_vec()));
        assert_eq!(read_pack(&output), expected);

        // A patch pack has only the two edited members and the new one.
        let update = folder.join("update10.int");
        repack(&original, &folder, &update, true, true, &NO_KEY).unwrap();
        let changed = [1, 5, 6].map(|i| expected[i].clone());
        assert_eq!(read_pack(&update), changed);
        assert!(repack(&original, &folder, &original, true, true, &NO_KEY).is_err());

        fs::remove_file(&output).unwrap();
        let wide = encode_png(3, 1, 4, &[9; 12], 6);
        fs::write(files.join("one.png"), wide).unwrap();
        assert!(run(false).is_err());
        assert!(!output.exists());

        // Only the missing file is written again.
        fs::remove_file(files.join("one.png")).unwrap();
        extract(&original, &folder, &options(true, true), &NO_KEY).unwrap();
        assert!(files.join("one.png").is_file());
        assert_eq!(fs::read(files.join("a.txt")).unwrap(), b"longer text");

        extract(
            &original,
            &folder.join("raw"),
            &options(false, false),
            &NO_KEY,
        )
        .unwrap();
        let raw = folder.join("raw/image");
        assert_eq!(fs::read(raw.join("dir/two.hg3")).unwrap(), two);
        refuse_converted(&raw).unwrap();
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn patch_packs_have_two_digits() {
        let is_patch = |name| is_patch_name(Path::new(name));
        assert!(is_patch("game/update90.int") && is_patch("UPDATE05.INT"));
        for name in ["update5.int", "updateab.int", "update100.int", "scene.int"] {
            assert!(!is_patch(name), "{name}");
        }
    }

    #[test]
    fn frames_are_numbered() {
        assert_eq!(frame_names("a", 1), ["a.png"]);
        assert_eq!(frame_names("a", 2), ["a_00.png", "a_01.png"]);
        assert_eq!(frame_names("a", 101)[7], "a_007.png");
    }
}
