//! `vntools bgi extract | repack | pack`: the members of the packs as files,
//! and back into a pack. The files and `_files.json` are the Python
//! VNTools', so either tool can repack the other's folder.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;

use buriko_bgi::arc::encode_name;
use buriko_bgi::{
    Arc, ArcWriter, Entry, HEAD_SIZE, Kind, NewMember, Picture, PictureInfo, Version, dsc,
    is_packed, sound, unpack, unpack_head,
};
use serde_json::{Map, Value, json};

use super::{Pack, find_packs, open, path_name};
use crate::members;
use crate::sha1::hex_digest;
use crate::{
    check_output, decode_png_rgba, default_workers, encode_png, files_in, finish_temporary,
    is_packable, progress, read_file, safe_member_path, to_json, write_atomic, write_temporary,
};

/// The file and the SHA-1 of every member extracted.
const FILES_FILE: &str = "_files.json";
const LOOSE_FOLDER: &str = "loose_files";
const PNG_LEVEL: u8 = 6;
/// `_files.json` is saved after this many members, for `--resume`.
const SAVE_EVERY: usize = 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Conversion {
    /// A picture, to PNG.
    Picture,
    /// A `bw` sound, to its Ogg file.
    Sound,
}

impl Conversion {
    fn name(self) -> &'static str {
        match self {
            Conversion::Picture => "image",
            Conversion::Sound => "bw",
        }
    }

    /// How a file that was not extracted goes into a pack.
    fn of_file(file: &str) -> Option<Conversion> {
        let (_, extension) = file.rsplit_once('.')?;
        match extension.to_ascii_lowercase().as_str() {
            "png" => Some(Conversion::Picture),
            "ogg" => Some(Conversion::Sound),
            _ => None,
        }
    }
}

/// Where a member was written, as `_files.json` keeps it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Record {
    file: String,
    digest: String,
    conversion: Option<Conversion>,
    /// Bits per pixel of a picture, or 0.
    bits: u32,
    /// Whether the member has a DSC layer.
    dsc: bool,
}

/// By the name of the member, as in the pack.
type Records = BTreeMap<String, Record>;

fn read_records(folder: &Path) -> Result<Records, String> {
    let path = folder.join(FILES_FILE);
    let invalid = || format!("{}: not a list of extracted files", path.display());
    let text = String::from_utf8(read_file(&path)?).map_err(|_| invalid())?;
    let info: Value = serde_json::from_str(&text).map_err(|_| invalid())?;
    let record = |value: &Value| {
        let file = value[0].as_str().filter(|f| safe_member_path(f).is_some());
        let conversions = [Conversion::Picture, Conversion::Sound];
        Some(Record {
            file: file?.to_owned(),
            digest: value[1].as_str()?.to_owned(),
            conversion: match &value[2] {
                Value::Null => None,
                name => Some(conversions.into_iter().find(|c| *name == c.name())?),
            },
            bits: value[3].as_u64()?.try_into().ok()?,
            dsc: value[4].as_bool()?,
        })
    };
    let members = info["files"].as_object().ok_or_else(invalid)?;
    (members.iter())
        .map(|(name, value)| Some((name.clone(), record(value)?)))
        .collect::<Option<_>>()
        .ok_or_else(invalid)
}

/// Those of a folder that may not have them.
fn find_records(folder: &Path) -> Result<Records, String> {
    if folder.join(FILES_FILE).is_file() {
        read_records(folder)
    } else {
        Ok(Records::new())
    }
}

fn write_records(folder: &Path, pack: &str, records: &Records) -> Result<(), String> {
    let members: Map<String, Value> = (records.iter())
        .map(|(name, r)| {
            let conversion = r.conversion.map(Conversion::name);
            let value = json!([r.file, r.digest, conversion, r.bits, r.dsc]);
            (name.clone(), value)
        })
        .collect();
    let info = json!({ "arc": pack, "files": members });
    write_atomic(&folder.join(FILES_FILE), to_json(&info).as_bytes())
}

pub struct ExtractOptions {
    pub members: members::Members,
    pub resume: bool,
    /// Pictures to PNG, sounds to Ogg, and extensions.
    pub convert: bool,
    pub loose: bool,
    pub workers: Option<usize>,
}

#[derive(Default)]
struct Totals {
    files: usize,
    converted: usize,
    skipped: usize,
    errors: usize,
}

/// What to extract: a member of a pack or a loose file.
enum Item {
    Member(Entry),
    Loose(PathBuf),
}

struct Job {
    name: String,
    /// The name as a path, before adding an extension.
    file: String,
    item: Item,
}

pub fn extract(source: &Path, output: &Path, options: &ExtractOptions) -> Result<(), String> {
    let mut totals = Totals::default();
    for path in find_packs(source)? {
        let items: Vec<_> = (open(&path)?.entries().iter())
            .map(|entry| (entry.name.clone(), Item::Member(entry.clone())))
            .collect();
        let folder = output.join(path.file_stem().unwrap_or_default());
        extract_group(Some(&path), items, &folder, options, &mut totals)?;
    }
    if options.loose && source.is_dir() {
        let items = loose_files(source)?;
        let items = items.into_iter();
        let items: Vec<_> = items
            .map(|(name, path, _)| (name, Item::Loose(path)))
            .collect();
        let folder = output.join(LOOSE_FOLDER);
        extract_group(None, items, &folder, options, &mut totals)?;
    }
    println!(
        "{} files ({} converted), {} already done, {} errors",
        totals.files, totals.converted, totals.skipped, totals.errors
    );
    match totals.errors {
        0 => Ok(()),
        n => Err(format!("{n} members could not be extracted")),
    }
}

/// The files beside the packs that the engine reads: scripts, pictures,
/// sounds, programs and fonts.
pub fn loose_files(folder: &Path) -> Result<Vec<(String, PathBuf, Kind)>, String> {
    const OTHERS: [&str; 7] = ["arc", "exe", "dll", "ico", "hvl", "txt", "ini"];
    let error = |e: std::io::Error| format!("{}: {e}", folder.display());
    let mut loose = Vec::new();
    for item in fs::read_dir(folder).map_err(error)? {
        let path = item.map_err(error)?.path();
        let extension = path.extension().unwrap_or_default().to_string_lossy();
        if OTHERS.contains(&extension.to_lowercase().as_str()) || !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let mut head = Vec::new();
        let read = File::open(&path).and_then(|file| {
            use std::io::Read;
            file.take(HEAD_SIZE as u64).read_to_end(&mut head)
        });
        // The saves may be open in the game.
        if read.is_err() {
            continue;
        }
        let is_used = |kind| {
            matches!(
                kind,
                Kind::CompressedBg
                    | Kind::Picture
                    | Kind::Script
                    | Kind::Sound
                    | Kind::Program
                    | Kind::OpenType
                    | Kind::TrueType
            )
        };
        let kind = unpack_head(&head, 32).map_or(Kind::Other, |h| Kind::detect(&h));
        if dsc::is_dsc(&head) || is_used(kind) {
            loose.push((name.to_owned(), path, kind));
        }
    }
    loose.sort_by(|(a, ..), (b, ..)| a.cmp(b));
    Ok(loose)
}

/// Extracts the members of a pack, or the loose files, to a folder.
fn extract_group(
    pack: Option<&Path>,
    items: Vec<(String, Item)>,
    folder: &Path,
    options: &ExtractOptions,
    totals: &mut Totals,
) -> Result<(), String> {
    let pack_name = pack.and_then(Path::file_name).unwrap_or_default();
    let pack_name = pack_name.to_string_lossy();
    let mut records = if options.resume || !options.members.is_all() {
        find_records(folder)?
    } else {
        Records::new()
    };
    let count = items.len();
    let mut names = HashSet::new();
    let mut jobs = Vec::new();
    for (name, item) in items {
        let file = name.replace('\\', "/");
        let is_new = names.insert(file.to_lowercase());
        if !options.members.has(&name) {
            continue;
        }
        if safe_member_path(&file).is_none() || !is_new {
            let reason = if is_new {
                "not a safe file name"
            } else {
                "repeated name"
            };
            eprintln!("error: {name:?}: {reason}");
            totals.errors += 1;
            continue;
        }
        let is_there = |r: &Record| folder.join(&r.file).is_file();
        if options.resume && records.get(&name).is_some_and(is_there) {
            totals.skipped += 1;
        } else {
            jobs.push(Job { name, file, item });
        }
    }
    if jobs.is_empty() {
        return Ok(());
    }
    fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;

    let workers = options.workers.unwrap_or_else(default_workers).max(1);
    let next = AtomicUsize::new(0);
    let (send, receive) = mpsc::channel();
    let (mut written, mut finished) = (0, 0);
    std::thread::scope(|scope| -> Result<(), String> {
        for _ in 0..workers.min(jobs.len()) {
            let send = send.clone();
            let (jobs, next, names) = (&jobs, &next, &names);
            scope.spawn(move || {
                let mut pack = pack.map(open);
                while let Some(job) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let stored = match (&job.item, &mut pack) {
                        (Item::Loose(path), _) => read_file(path),
                        (Item::Member(entry), Some(Ok(pack))) => {
                            pack.read_stored(entry).map_err(|e| e.to_string())
                        }
                        (Item::Member(_), Some(Err(e))) => Err(e.clone()),
                        (Item::Member(_), None) => unreachable!("members come from a pack"),
                    };
                    let result = stored.and_then(|stored| {
                        write_member(&stored, &job.file, folder, names, options.convert)
                    });
                    if send.send((job, result)).is_err() {
                        break;
                    }
                }
            });
        }
        drop(send);
        for (job, result) in receive {
            let name = &job.name;
            match result {
                Ok((record, warning)) => {
                    if let Some(warning) = warning {
                        eprintln!("warning: {name}: {warning}; saved as it is");
                    }
                    written += 1;
                    totals.converted += usize::from(record.conversion.is_some());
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
                write_records(folder, &pack_name, &records)?;
            }
        }
        Ok(())
    })?;
    write_records(folder, &pack_name, &records)?;
    totals.files += written;
    println!("extracted {written} of {count} to {}", folder.display());
    Ok(())
}

/// Writes a member's file. Also returns why it was not converted.
fn write_member(
    stored: &[u8],
    file: &str,
    folder: &Path,
    names: &HashSet<String>,
    convert: bool,
) -> Result<(Record, Option<String>), String> {
    let data = unpack(stored).map_err(|e| e.to_string())?;
    let kind = Kind::detect(data.get(..32).unwrap_or(&data));
    let mut record = Record {
        file: file.to_owned(),
        digest: String::new(),
        conversion: None,
        bits: 0,
        dsc: dsc::is_dsc(stored),
    };
    let mut converted = None;
    let mut warning = None;
    // The name with an extension, unless another member has it.
    let with = |extension: &str| {
        let file = format!("{file}.{extension}");
        (!names.contains(&file.to_lowercase())).then_some(file)
    };
    if !convert {
        // As it is.
    } else if kind.is_picture() || kind == Kind::Sound {
        let result = if kind == Kind::Sound {
            (sound::ogg(&data).map(<[u8]>::to_vec)).map_err(|e| e.to_string())
        } else {
            match Picture::decode(&data) {
                Ok(p) => Ok(encode_png(
                    p.width, p.height, p.channels, &p.pixels, PNG_LEVEL,
                )),
                Err(e @ buriko_bgi::PictureError::Scrambled) => Err(e.to_string()),
                Err(e) => return Err(e.to_string()),
            }
        };
        let extension = if kind == Kind::Sound { "ogg" } else { "png" };
        match (result, with(extension)) {
            (Ok(result), Some(file)) => {
                record.file = file;
                record.conversion = Conversion::of_file(&record.file);
                if kind.is_picture() {
                    record.bits = PictureInfo::read(&data).map_or(0, |info| info.bits);
                }
                converted = Some(result);
            }
            (Ok(_), None) => {
                warning = Some(format!("another member has the name of its .{extension}"));
            }
            (Err(e), _) => warning = Some(e),
        }
    } else if let Some(extension) = kind.extension() {
        if !file.to_lowercase().ends_with(&format!(".{extension}")) {
            record.file = with(extension).unwrap_or(record.file);
        }
    }
    let data = converted.as_deref().unwrap_or(&data);
    let target = folder.join(&record.file);
    let parent = target.parent().unwrap_or(folder);
    fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    write_atomic(&target, data)?;
    record.digest = hex_digest(data);
    Ok((record, warning))
}

/// Where a new pack takes a member's bytes from.
pub(super) enum Source {
    File(PathBuf),
    /// The pack to follow.
    Original(Entry),
    Data(Vec<u8>),
}

pub(super) struct Member {
    /// The member it replaces.
    pub entry: Option<Entry>,
    /// Of a new one.
    pub name: String,
    pub source: Source,
}

/// The pixels of an RGBA picture with this depth: grey as Pillow's
/// `convert('L')`, RGB without the alpha channel, or RGBA.
fn with_depth(rgba: Vec<u8>, bits: u32) -> Vec<u8> {
    let pixels = rgba.chunks_exact(4);
    match bits {
        8 => pixels
            .map(|p| {
                let [r, g, b] = [p[0], p[1], p[2]].map(u32::from);
                ((r * 19595 + g * 38470 + b * 7471 + 0x8000) >> 16) as u8
            })
            .collect(),
        24 => pixels.flat_map(|p| [p[0], p[1], p[2]]).collect(),
        _ => rgba,
    }
}

/// The pixels of a picture of the game, with 8, 24 or 32 bits each.
fn pixels_of(picture: Picture, bits: u32) -> Vec<u8> {
    if picture.channels == bits as usize / 8 {
        return picture.pixels;
    }
    // One of 32 bits without its alpha channel.
    let rgba = (picture.pixels.chunks_exact(picture.channels))
        .flat_map(|p| match p {
            [r, g, b] => [*r, *g, *b, 255],
            _ => [p[0], p[0], p[0], 255],
        })
        .collect();
    with_depth(rgba, bits)
}

fn has_alpha(png: &[u8]) -> bool {
    let reader = png::Decoder::new(std::io::Cursor::new(png)).read_info();
    reader.is_ok_and(|reader| {
        let info = reader.info();
        info.trns.is_some()
            || matches!(
                info.color_type,
                png::ColorType::Rgba | png::ColorType::GrayscaleAlpha
            )
    })
}

/// A PNG as a raw picture, or `None` if its pixels are the original's. An
/// edited picture must keep the size of `original` if `same_size`. A new one
/// has `bits` per pixel, or those that the PNG asks for.
fn encode_picture(
    png: &[u8],
    original: Option<&[u8]>,
    bits: u32,
    same_size: bool,
) -> Result<Option<Vec<u8>>, String> {
    let (width, height, rgba) = decode_png_rgba(png)?;
    let info = original.and_then(PictureInfo::read);
    let bits = match info.map_or(bits, |info| info.bits) {
        bits @ (8 | 24 | 32) => bits,
        _ if has_alpha(png) => 32,
        _ => 24,
    };
    let pixels = with_depth(rgba, bits);
    if let (Some(info), Some(original)) = (info, original) {
        if (width, height) != (info.width, info.height) {
            if same_size {
                return Err(format!(
                    "it is {width}x{height} and the original is {}x{}: pictures must keep \
                     their size",
                    info.width, info.height
                ));
            }
        } else if Picture::decode(original).is_ok_and(|p| pixels_of(p, bits) == pixels) {
            return Ok(None);
        }
    }
    let picture = Picture {
        width,
        height,
        channels: bits as usize / 8,
        pixels,
    };
    picture.to_raw().map(Some).map_err(|e| e.to_string())
}

/// How a file goes into a pack.
struct Encoding<'a> {
    conversion: Option<Conversion>,
    /// Of a new picture, or 0.
    bits: u32,
    same_size: bool,
    /// The member it replaces.
    original: Option<(&'a mut Pack, &'a Entry)>,
}

/// The bytes of a file for a pack. New pictures are raw ones with DSC, like
/// those of `sysgrp.arc`; anything else is compressed if the member it
/// replaces is. A file that was not edited gives the original's bytes.
fn encode(path: &Path, encoding: Encoding) -> Result<Source, String> {
    let error = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    let conversion = encoding.conversion;
    let mut original = None;
    if let Some((pack, entry)) = encoding.original {
        let head = pack.read_head(entry, HEAD_SIZE).map_err(|e| error(&e))?;
        if conversion.is_none() && !is_packed(&head) {
            return Ok(Source::File(path.to_owned()));
        }
        let stored = pack.read_stored(entry).map_err(|e| error(&e))?;
        // One that cannot be read is replaced all the same.
        let data = unpack(&stored).map_or(Vec::new(), |data| data.into_owned());
        original = Some((entry, data, is_packed(&stored)));
    }
    let old = original.as_ref().map(|(_, data, _)| &data[..]);
    let packed = original.as_ref().is_some_and(|(_, _, packed)| *packed);
    let file = || read_file(path);
    let (new, compress) = match conversion {
        Some(Conversion::Picture) => (
            encode_picture(&file()?, old, encoding.bits, encoding.same_size)
                .map_err(|e| error(&e))?,
            true,
        ),
        Some(Conversion::Sound) => {
            let ogg = file()?;
            if old.is_some_and(|old| sound::ogg(old).is_ok_and(|old| old == ogg)) {
                (None, packed)
            } else {
                let new = sound::from_ogg(&ogg, old).map_err(|e| error(&e))?;
                (Some(new), packed)
            }
        }
        None if packed => {
            let data = file()?;
            if is_packed(&data) {
                return Ok(Source::Data(data));
            }
            (Some(data).filter(|data| old != Some(data)), true)
        }
        None => return Ok(Source::File(path.to_owned())),
    };
    Ok(match (new, original) {
        (None, Some((entry, ..))) => Source::Original(entry.clone()),
        (None, None) => unreachable!("only the same as an original"),
        (Some(new), _) if compress => Source::Data(dsc::pack(&new).map_err(|e| error(&e))?),
        (Some(new), _) => Source::Data(new),
    })
}

/// Writes a pack. The output may be the original.
pub(super) fn write_pack(
    mut original: Option<Pack>,
    members: &[Member],
    output: &Path,
) -> Result<(), String> {
    let version = original.as_ref().map_or(Version::V1, Arc::version);
    let mut table = Vec::with_capacity(members.len());
    for Member {
        entry,
        name,
        source,
    } in members
    {
        let name = entry.as_ref().map_or(name, |entry| &entry.name);
        let size = match source {
            Source::File(path) => fs::metadata(path)
                .map_err(|e| format!("{}: {e}", path.display()))?
                .len(),
            Source::Original(entry) => entry.size.into(),
            Source::Data(data) => data.len() as u64,
        };
        let size = u32::try_from(size).map_err(|_| format!("{name}: too large for a pack"))?;
        table.push(match entry {
            Some(entry) => NewMember {
                size,
                ..NewMember::from(entry)
            },
            None => NewMember {
                name_bytes: encode_name(name, version).map_err(|e| format!("{name}: {e}"))?,
                size,
                extra: Default::default(),
            },
        });
    }
    let temporary = write_temporary(output, |out| {
        let mut writer = ArcWriter::new(out, version, &table).map_err(|e| e.to_string())?;
        for member in members {
            match (&member.source, &mut original) {
                (Source::File(path), _) => {
                    let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
                    writer.write(file)
                }
                (Source::Data(data), _) => writer.write(&data[..]),
                (Source::Original(entry), Some(original)) => {
                    original.stored(entry).and_then(|data| writer.write(data))
                }
                (Source::Original(_), None) => unreachable!("only with a pack to follow"),
            }
            .map_err(|e| e.to_string())?;
        }
        writer.finish().map(drop).map_err(|e| e.to_string())
    })?;
    drop(original);
    finish_temporary(&temporary, output)
}

/// The members of a pack by their path, in lower case.
struct Members {
    entries: Vec<Entry>,
    places: HashMap<String, usize>,
}

impl Members {
    fn new(entries: &[Entry]) -> Self {
        let places = (entries.iter().enumerate())
            .map(|(i, entry)| (path_name(entry).to_lowercase(), i))
            .collect();
        Members {
            entries: entries.to_vec(),
            places,
        }
    }

    fn place(&self, name: &str) -> Option<usize> {
        self.places.get(&name.to_lowercase()).copied()
    }

    /// The member of a file that is not in `_files.json`, and how the file
    /// goes into it.
    fn of_file(&self, file: &str) -> (String, Option<Conversion>) {
        const ADDED: [&str; 7] = ["otf", "ttf", "png", "bmp", "bmv", "mpg", "mp4"];
        if self.place(file).is_some() {
            return (file.to_owned(), None);
        }
        let Some((stem, extension)) = file.rsplit_once('.') else {
            return (file.to_owned(), None);
        };
        let conversion = Conversion::of_file(file);
        let was_added = ADDED.contains(&extension.to_ascii_lowercase().as_str());
        if conversion.is_some() || (was_added && self.place(stem).is_some()) {
            (stem.to_owned(), conversion)
        } else {
            (file.to_owned(), None)
        }
    }
}

pub fn pack(folder: &Path, output: &Path, like: Option<&Path>) -> Result<(), String> {
    check_output(output, folder)?;
    let mut files = files_in(folder)?;
    files.retain(|(name, _)| is_packable(name));
    if files.is_empty() {
        return Err(format!("{}: no files to pack", folder.display()));
    }
    let mut original = like.map(open).transpose()?;
    let old = Members::new(original.as_ref().map_or(&[], |pack| pack.entries()));
    let records: HashMap<String, (String, Record)> = (find_records(folder)?.into_iter())
        .map(|(name, record)| (record.file.to_lowercase(), (name, record)))
        .collect();

    let mut members = Vec::with_capacity(files.len());
    let mut taken = HashMap::new();
    for (file, path) in files {
        let (name, conversion, bits) = match records.get(&file.to_lowercase()) {
            Some((name, r)) => (name.replace('\\', "/"), r.conversion, r.bits),
            None => {
                let (name, conversion) = old.of_file(&file);
                (name, conversion, 0)
            }
        };
        if let Some(other) = taken.insert(name.to_lowercase(), file.clone()) {
            return Err(format!("{other} and {file} are both the member {name}"));
        }
        let place = old.place(&name);
        let entry = place.map(|i| old.entries[i].clone());
        let encoding = Encoding {
            conversion,
            bits,
            same_size: false,
            original: original.as_mut().zip(entry.as_ref()),
        };
        let source = encode(&path, encoding)?;
        if like.is_some() && entry.is_none() {
            println!("  added: {name}");
        }
        let member = Member {
            entry,
            name,
            source,
        };
        // New files go last, by name.
        members.push((place.unwrap_or(usize::MAX), member));
    }
    members.sort_by_cached_key(|(place, member)| (*place, member.name.to_lowercase()));
    let members: Vec<Member> = members.into_iter().map(|(_, member)| member).collect();
    write_pack(original, &members, output)?;

    let added = members.iter().filter(|m| m.entry.is_none()).count();
    let followed = match like {
        Some(_) => format!(", {added} added"),
        None => String::new(),
    };
    println!(
        "packed {} members into {}{followed}",
        members.len(),
        output.display()
    );
    let missing = old.entries.len() - (members.len() - added);
    if missing > 0 {
        println!("{missing} members of the original have no file and were left out");
    }
    Ok(())
}

/// The folder of `_files.json`: `folder` itself or, for the folder of a
/// whole extraction, its `<pack>` subfolder.
fn find_files_folder(folder: &Path, pack: &Path) -> Result<PathBuf, String> {
    let inside = folder.join(pack.file_stem().unwrap_or_default());
    [folder.to_owned(), inside]
        .into_iter()
        .find(|f| f.join(FILES_FILE).is_file())
        .ok_or_else(|| {
            format!(
                "{FILES_FILE} not found in {}: extract the pack first with `vntools bgi extract`",
                folder.display()
            )
        })
}

pub fn repack(original: &Path, folder: &Path, output: &Path, add_new: bool) -> Result<(), String> {
    let folder = find_files_folder(folder, original)?;
    check_output(output, &folder)?;
    let records = read_records(&folder)?;
    let mut pack = open(original)?;
    let old = Members::new(pack.entries());

    let mut members = Vec::with_capacity(old.entries.len());
    let mut claimed = HashSet::new();
    let (mut replaced, mut added, mut failed) = (0, 0, 0);
    for entry in &old.entries {
        let mut source = Source::Original(entry.clone());
        if let Some(record) = records.get(&entry.name) {
            claimed.insert(record.file.to_lowercase());
            match edited_member(&mut pack, entry, &folder, record) {
                Ok(new) => source = new,
                Err(e) => {
                    eprintln!("error: {e}");
                    failed += 1;
                }
            }
        }
        if !matches!(source, Source::Original(_)) {
            println!("  replaced: {}", entry.name);
            replaced += 1;
        }
        members.push(Member {
            entry: Some(entry.clone()),
            name: entry.name.clone(),
            source,
        });
    }
    if add_new {
        for (file, path) in files_in(&folder)? {
            if !is_packable(&file) || claimed.contains(&file.to_lowercase()) {
                continue;
            }
            let (name, conversion) = old.of_file(&file);
            if old.place(&name).is_some() {
                eprintln!("warning: {file}: not added, as {name} is in the pack");
                continue;
            }
            let encoding = Encoding {
                conversion,
                bits: 0,
                same_size: false,
                original: None,
            };
            match encode(&path, encoding) {
                Ok(source) => {
                    println!("  added: {name}");
                    added += 1;
                    members.push(Member {
                        entry: None,
                        name,
                        source,
                    });
                }
                Err(e) => {
                    eprintln!("error: {e}");
                    failed += 1;
                }
            }
        }
    }
    if failed > 0 {
        return Err(format!(
            "{failed} files cannot be packed; the pack was not written"
        ));
    }
    if replaced + added == 0 {
        println!("no file was edited since the extraction: nothing was written");
        return Ok(());
    }
    write_pack(Some(pack), &members, output)?;
    println!(
        "packed {} members into {} ({replaced} replaced, {added} added)",
        members.len(),
        output.display()
    );
    Ok(())
}

/// The new contents of a member, or the original if its file was not edited
/// or was deleted.
fn edited_member(
    pack: &mut Pack,
    entry: &Entry,
    folder: &Path,
    record: &Record,
) -> Result<Source, String> {
    let path = folder.join(&record.file);
    if !path.is_file() || hex_digest(&read_file(&path)?) == record.digest {
        return Ok(Source::Original(entry.clone()));
    }
    let encoding = Encoding {
        conversion: record.conversion,
        bits: record.bits,
        same_size: true,
        original: Some((pack, entry)),
    };
    encode(&path, encoding)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(channels: usize, value: u8) -> Vec<u8> {
        let picture = Picture {
            width: 2,
            height: 1,
            channels,
            pixels: vec![value; 2 * channels],
        };
        picture.to_raw().unwrap()
    }

    /// An Ogg file with as little of Vorbis as the header of a sound needs.
    fn ogg(end: u8) -> Vec<u8> {
        let mut ogg = b"OggS\0\0\x05\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x01\x11".to_vec();
        ogg.extend(b"\x01vorbis\0\0\0\0\x02\x44\xac\0\0");
        ogg.push(end);
        ogg
    }

    fn write(path: &Path, members: &[(&str, Vec<u8>)]) {
        let table: Vec<_> = (members.iter())
            .map(|(name, data)| NewMember {
                name_bytes: encode_name(name, Version::V1).unwrap(),
                size: data.len() as u32,
                extra: Default::default(),
            })
            .collect();
        let file = File::create(path).unwrap();
        let mut writer = ArcWriter::new(file, Version::V1, &table).unwrap();
        for (_, data) in members {
            writer.write(&data[..]).unwrap();
        }
        writer.finish().unwrap();
    }

    fn read(path: &Path) -> Vec<(String, Vec<u8>)> {
        let mut pack = open(path).unwrap();
        let entries = pack.entries().to_vec();
        (entries.iter())
            .map(|e| (e.name.clone(), pack.read_stored(e).unwrap()))
            .collect()
    }

    fn names(folder: &Path) -> Vec<String> {
        let files = files_in(folder).unwrap();
        files.into_iter().map(|(name, _)| name).collect()
    }

    const OPTIONS: ExtractOptions = ExtractOptions {
        members: members::Members::ALL,
        resume: false,
        convert: true,
        loose: true,
        workers: Some(2),
    };

    #[test]
    fn files_go_back_into_the_pack() {
        let folder = std::env::temp_dir().join(format!("vntools-bgi-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let game = folder.join("game");
        fs::create_dir_all(&game).unwrap();
        let (original, output) = (game.join("a.arc"), folder.join("new.arc"));
        let sound = sound::from_ogg(&ogg(1), None).unwrap();
        let mut scrambled = picture(3, 9);
        scrambled[6] = 1;
        let mut members = vec![
            ("rgba", dsc::pack(&picture(4, 9)).unwrap()),
            ("grey", picture(1, 9)),
            ("taken", picture(3, 9)),
            ("taken.png", b"\x89PNG\r\n\x1a\n".to_vec()),
            ("odd", scrambled),
            ("voice", sound.clone()),
            ("se", dsc::pack(&sound).unwrap()),
            ("font", b"OTTO0000".to_vec()),
            ("text", b"some text".to_vec()),
        ];
        write(&original, &members);
        fs::write(game.join("loose"), picture(3, 1)).unwrap();
        fs::write(game.join("save.dat"), "not of the engine").unwrap();
        extract(&game, &folder, &OPTIONS).unwrap();
        assert_eq!(
            names(&folder.join("loose_files")),
            ["_files.json", "loose.png"]
        );
        let files = folder.join("a");
        assert_eq!(
            names(&files),
            [
                "_files.json",
                "font.otf",
                "grey.png",
                "odd",
                "rgba.png",
                "se.ogg",
                "taken",
                "taken.png",
                "text",
                "voice.ogg"
            ]
        );
        assert_eq!(fs::read(files.join("se.ogg")).unwrap(), ogg(1));

        // Nothing was edited.
        repack(&original, &folder, &output, true).unwrap();
        assert!(!output.exists());
        pack(&files, &output, Some(&original)).unwrap();
        assert!(fs::read(&output).unwrap() == fs::read(&original).unwrap());

        // The same pixels in another PNG.
        let png = |value, level| encode_png(2, 1, 4, &[value; 8], level);
        fs::write(files.join("rgba.png"), png(9, 0)).unwrap();
        fs::remove_file(&output).unwrap();
        repack(&original, &files, &output, false).unwrap();
        assert!(!output.exists());

        fs::write(files.join("rgba.png"), png(7, 6)).unwrap();
        fs::write(files.join("grey.png"), png(7, 6)).unwrap();
        fs::write(files.join("voice.ogg"), ogg(2)).unwrap();
        fs::write(files.join("se.ogg"), ogg(2)).unwrap();
        fs::write(files.join("text"), "edited").unwrap();
        fs::write(files.join("extra.png"), png(3, 6)).unwrap();
        fs::write(files.join("plain.png"), encode_png(2, 1, 1, &[3; 2], 6)).unwrap();
        repack(&original, &files, &output, true).unwrap();
        let new_sound = sound::from_ogg(&ogg(2), None).unwrap();
        members[0].1 = dsc::pack(&picture(4, 7)).unwrap();
        members[1].1 = dsc::pack(&picture(1, 7)).unwrap();
        members[5].1 = new_sound.clone();
        members[6].1 = dsc::pack(&new_sound).unwrap();
        members[8].1 = b"edited".to_vec();
        members.push(("extra", dsc::pack(&picture(4, 3)).unwrap()));
        members.push(("plain", dsc::pack(&picture(3, 3)).unwrap()));
        let expected: Vec<(String, Vec<u8>)> = (members.iter())
            .map(|(name, data)| ((*name).to_owned(), data.clone()))
            .collect();
        assert_eq!(read(&output), expected);

        // `pack` gives the same, and may replace the pack it follows.
        let copy = folder.join("copy.arc");
        fs::copy(&original, &copy).unwrap();
        pack(&files, &copy, Some(&copy)).unwrap();
        assert_eq!(read(&copy), expected);

        // Pictures keep their size.
        fs::write(files.join("rgba.png"), encode_png(1, 1, 4, &[7; 4], 6)).unwrap();
        assert!(repack(&original, &files, &output, false).is_err());
        assert_eq!(read(&output), expected);

        // Two files for one member.
        fs::write(files.join("extra.ogg"), ogg(1)).unwrap();
        assert!(pack(&files, &output, None).is_err());

        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn extractions_go_on_and_add_up() {
        let folder = std::env::temp_dir().join(format!("vntools-bgi-r-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let original = folder.join("a.arc");
        let members = ["one", "two"].map(|name| (name, picture(3, 1)));
        write(&original, &members);
        let run = |filter: Option<&str>, resume, convert| {
            let options = ExtractOptions {
                members: members::Members::containing(filter),
                resume,
                convert,
                ..OPTIONS
            };
            extract(&original, &folder, &options).unwrap();
        };
        let files = folder.join("a");
        run(Some("ONE"), false, true);
        assert_eq!(names(&files), ["_files.json", "one.png"]);
        fs::write(files.join("one.png"), "edited").unwrap();
        run(None, true, true);
        assert_eq!(names(&files), ["_files.json", "one.png", "two.png"]);
        assert_eq!(fs::read(files.join("one.png")).unwrap(), b"edited");
        assert_eq!(read_records(&files).unwrap().len(), 2);
        run(None, false, false);
        assert_eq!(fs::read(files.join("one")).unwrap(), members[0].1);
        fs::remove_dir_all(&folder).unwrap();
    }
}
