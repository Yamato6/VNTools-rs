//! `vntools siglus extract | pack`: the game's loose files as pictures, sound
//! and movies that any program opens, and the edited ones back. The files and
//! `_files.json` are the Python VNTools', so either tool can pack the other's
//! folder.

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;

use serde_json::{Map, Value, json};
use visualarts_siglus::{Dbs, G00, Key, Kind, Picture, g00, gameexe, nwa, omv, ovk};

use super::{FOLDERS, find, open};
use crate::members::Members;
use crate::sha1::{Sha1, hex_digest};
use crate::{
    decode_png_rgba, default_workers, encode_png, files_in, progress, read_file, safe_member_path,
    to_json, wav, write_atomic,
};

const FILES_FILE: &str = "_files.json";
const COMPOSED: &str = "_composed";
const CONFIG: &str = "Gameexe.dat";
const CONFIG_TEXT: &str = "Gameexe.txt";
const BOM: &str = "\u{feff}";
const PNG_LEVEL: u8 = 6;
/// `_files.json` is saved after this many files, for `--resume`.
const SAVE_EVERY: usize = 500;

pub struct ExtractOptions {
    pub members: Members,
    pub resume: bool,
    /// Also save the pictures without a face complete.
    pub compose: bool,
    pub workers: Option<usize>,
}

/// The resources of the game, by their path in it with `/`.
pub fn game_files(game: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let mut files = Vec::new();
    if let Some(path) = find(game, CONFIG)? {
        files.push((CONFIG.to_owned(), path));
    }
    for folder in FOLDERS {
        if let Some(path) = find(game, folder)?.filter(|path| path.is_dir()) {
            let inside = files_in(&path)?.into_iter();
            files.extend(inside.map(|(name, path)| (format!("{folder}/{name}"), path)));
        }
    }
    Ok(files)
}

/// How a file of the game was written, as `_files.json` keeps it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Record {
    /// `g00`, `nwa`, `ovk`, `omv`, `dbs` or `gameexe`, if it was converted.
    conversion: Option<String>,
    /// Each file and its SHA-1; movies have none.
    files: Vec<(String, Option<String>)>,
    /// The regions that the files of a picture are, if each has its own.
    regions: Option<Vec<usize>>,
    /// The picture completed with a face.
    composed: Option<String>,
}

/// By the path of the file in the game.
type Records = BTreeMap<String, Record>;

fn read_records(folder: &Path) -> Result<Records, String> {
    let path = folder.join(FILES_FILE);
    let invalid = || format!("{}: not a list of extracted files", path.display());
    let info: Value = serde_json::from_slice(&read_file(&path)?).map_err(|_| invalid())?;
    let safe = |value: &Value| {
        let name = value
            .as_str()
            .filter(|name| safe_member_path(name).is_some());
        name.map(str::to_owned).ok_or_else(invalid)
    };
    let files = info["files"].as_object().ok_or_else(invalid)?;
    (files.iter())
        .map(|(name, record)| {
            let files = record["out"].as_array().ok_or_else(invalid)?;
            let regions = record.get("regions").map(|regions| {
                let regions = regions.as_array().ok_or_else(invalid)?.iter();
                regions
                    .map(|r| r.as_u64().map(|r| r as usize).ok_or_else(invalid))
                    .collect::<Result<Vec<_>, _>>()
            });
            let record = Record {
                conversion: record["conv"].as_str().map(str::to_owned),
                files: (files.iter())
                    .map(|file| Ok((safe(&file[0])?, file[1].as_str().map(str::to_owned))))
                    .collect::<Result<_, String>>()?,
                regions: regions.transpose()?,
                composed: record.get("composed").map(safe).transpose()?,
            };
            if record.files.is_empty() && record.conversion.as_deref() != Some("ovk") {
                return Err(invalid());
            }
            if (record.regions.as_ref()).is_some_and(|r| r.len() != record.files.len()) {
                return Err(invalid());
            }
            Ok((safe(&json!(name))?, record))
        })
        .collect()
}

fn write_records(folder: &Path, game: &Path, records: &Records) -> Result<(), String> {
    let files: Map<String, Value> = (records.iter())
        .map(|(name, record)| {
            let mut value = json!({ "conv": record.conversion, "out": record.files });
            if let Some(regions) = &record.regions {
                value["regions"] = json!(regions);
            }
            if let Some(composed) = &record.composed {
                value["composed"] = json!(composed);
            }
            (name.clone(), value)
        })
        .collect();
    let info = json!({ "game": game.to_string_lossy(), "files": files });
    write_atomic(&folder.join(FILES_FILE), to_json(&info).as_bytes())
}

/// Makes the folders in between and returns the path.
fn target(folder: &Path, file: &str) -> Result<PathBuf, String> {
    let target = folder.join(file);
    let parent = target.parent().unwrap_or(folder);
    fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    Ok(target)
}

/// The path without its extension.
fn stem(name: &str) -> &str {
    let file = name.rfind('/').map_or(0, |at| at + 1);
    (name[file..].rfind('.')).map_or(name, |dot| &name[..file + dot])
}

/// What a worker makes of a file of the game.
struct Converter<'a> {
    folder: &'a Path,
    key: Option<&'a Key>,
    record: Record,
    warnings: Vec<String>,
}

impl Converter<'_> {
    fn put(&mut self, file: String, data: &[u8]) -> Result<(), String> {
        write_atomic(&target(self.folder, &file)?, data)?;
        self.record.files.push((file, Some(hex_digest(data))));
        Ok(())
    }

    fn convert(&mut self, name: &str, path: &Path, face: Option<&Path>) -> Result<(), String> {
        let extension = name.rsplit_once('.').map_or("", |(_, e)| e);
        let extension = extension.to_ascii_lowercase();
        self.record.conversion = Some(extension.clone());
        match (&extension[..], Kind::of(name)) {
            (_, Kind::Picture) => {
                self.record.conversion = Some("g00".to_owned());
                self.picture(name, &read_file(path)?, face)
            }
            ("nwa", _) => {
                let sound = nwa::decode(&read_file(path)?).map_err(|e| e.to_string())?;
                let mut data = Vec::new();
                wav::write_bytes(
                    &mut data,
                    &sound.samples,
                    sound.channels,
                    sound.bits,
                    sound.rate,
                    None,
                )
                .map_err(|e| e.to_string())?;
                self.put(format!("{}.wav", stem(name)), &data)
            }
            ("ovk", _) => {
                let data = read_file(path)?;
                let archive = stem(name).rsplit('/').next().unwrap_or(name);
                for voice in ovk::read(&data).map_err(|e| e.to_string())? {
                    let file = format!("{}/{}", stem(name), voice.file_name(archive));
                    if self.record.files.iter().any(|(other, _)| *other == file) {
                        return Err(format!("two voices have the number {}", voice.id));
                    }
                    self.put(file, voice.data(&data).map_err(|e| e.to_string())?)?;
                }
                Ok(())
            }
            ("omv", _) => {
                let file = File::open(path).map_err(|e| e.to_string())?;
                let start = omv::ogg_start(file).map_err(|e| e.to_string())?;
                let start = start.ok_or("the movie has no Ogg stream")?;
                let file = format!("{}.ogv", stem(name));
                self.copy(path, start, &file)?;
                // Movies are not packed again.
                self.record.files.push((file, None));
                Ok(())
            }
            ("dbs", _) => {
                let data = read_file(path)?;
                self.put(name.to_owned(), &data)?;
                match Dbs::parse(&data) {
                    Ok(table) => {
                        let csv = BOM.to_owned() + &table.to_csv();
                        self.put(format!("{}.csv", stem(name)), csv.as_bytes())
                    }
                    Err(e) => {
                        self.record.conversion = None;
                        self.warnings.push(format!("{name}: no .csv: {e}"));
                        Ok(())
                    }
                }
            }
            _ if name == CONFIG => {
                self.record.conversion = Some("gameexe".to_owned());
                let text = gameexe::read(&read_file(path)?, self.key).map_err(|e| e.to_string())?;
                self.put(CONFIG_TEXT.to_owned(), (BOM.to_owned() + &text).as_bytes())
            }
            _ => {
                self.record.conversion = None;
                let digest = self.copy(path, 0, name)?;
                self.record.files.push((name.to_owned(), Some(digest)));
                Ok(())
            }
        }
    }

    /// Copies a file, which can be very large, from a place to its end.
    /// Returns its SHA-1.
    fn copy(&self, from: &Path, start: u64, file: &str) -> Result<String, String> {
        let target = target(self.folder, file)?;
        let mut digest = Sha1::new();
        let temporary = crate::write_temporary(&target, |out: &mut BufWriter<File>| {
            let mut copy = || -> std::io::Result<()> {
                let mut from = File::open(from)?;
                from.seek(SeekFrom::Start(start))?;
                let mut buffer = vec![0; 1 << 20];
                loop {
                    let count = from.read(&mut buffer)?;
                    if count == 0 {
                        return Ok(());
                    }
                    digest.update(&buffer[..count]);
                    out.write_all(&buffer[..count])?;
                }
            };
            copy().map_err(|e| e.to_string())
        })?;
        crate::finish_temporary(&temporary, &target)?;
        Ok(digest.hex_digest())
    }

    fn picture(&mut self, name: &str, data: &[u8], face: Option<&Path>) -> Result<(), String> {
        let error = |e: g00::G00Error| e.to_string();
        let g00 = G00::parse(data).map_err(error)?;
        let base = stem(name);
        if let Some(jpeg) = g00.jpeg() {
            return self.put(format!("{base}.jpg"), jpeg);
        }
        if g00.is_whole() {
            let picture = g00.whole().map_err(error)?;
            self.put(format!("{base}.png"), &encode(&picture, g00.has_alpha()))?;
        } else {
            let mut indexes = Vec::new();
            for (i, region) in g00.regions().iter().enumerate() {
                if !region.is_empty() {
                    let picture = g00.region(i).map_err(error)?;
                    self.put(format!("{base}_{i:02}.png"), &encode(&picture, true))?;
                    indexes.push(i);
                }
            }
            self.record.regions = Some(indexes);
        }
        if let Some(face) = face {
            match compose(&g00, face) {
                Ok(Some(picture)) => {
                    let (folder, name) = base.rsplit_once('/').unwrap_or(("", base));
                    let file = format!("{folder}/{COMPOSED}/{name}.png");
                    write_atomic(&target(self.folder, &file)?, &encode(&picture, true))?;
                    self.record.composed = Some(file);
                }
                Ok(None) => {}
                Err(e) => {
                    let face = face.file_name().unwrap_or_default().to_string_lossy();
                    self.warnings
                        .push(format!("{name}: no face from {face}: {e}"));
                }
            }
        }
        Ok(())
    }
}

fn encode(picture: &Picture, has_alpha: bool) -> Vec<u8> {
    let (width, height) = (picture.width, picture.height);
    if has_alpha {
        return encode_png(width, height, 4, &picture.pixels, PNG_LEVEL);
    }
    let colours: Vec<u8> = (picture.pixels.chunks_exact(4))
        .flat_map(|p| [p[0], p[1], p[2]])
        .collect();
    encode_png(width, height, 3, &colours, PNG_LEVEL)
}

/// The file with the faces of a picture that comes without one. `find` looks a
/// file up by its name in lower case, with the folders of `name`.
pub fn face_of<T>(name: &str, find: impl Fn(&str) -> Option<T>) -> Option<T> {
    if Kind::of(name) != Kind::Picture {
        return None;
    }
    let (folder, file) = stem(name).split_at(name.rfind('/').map_or(0, |at| at + 1));
    g00::face_name(file, |face| {
        find(&format!("{folder}{face}.g00").to_lowercase())
    })
}

/// The picture with the first face of another, if they have the same size.
pub fn compose(base: &G00, face: &Path) -> Result<Option<Picture>, String> {
    let data = read_file(face)?;
    let error = |e: g00::G00Error| e.to_string();
    if g00::size(&data).map_err(error)? != (base.width, base.height) {
        return Ok(None);
    }
    let face = G00::parse(&data).map_err(error)?;
    let layer = match face.regions().iter().position(|r| !r.is_empty()) {
        Some(first) => face.layer(first),
        None => face.whole(),
    };
    let mut picture = base.whole().map_err(error)?;
    picture.draw(&layer.map_err(error)?).map_err(error)?;
    Ok(Some(picture))
}

struct Job<'a> {
    name: &'a str,
    path: &'a Path,
    face: Option<&'a Path>,
}

/// The game's key, if `Gameexe.dat` needs it.
fn config_key(game: &Path, config: &[u8]) -> Result<Option<Key>, String> {
    if gameexe::needs_key(config).map_err(|e| e.to_string())? {
        Ok(open(game)?.1.key().copied())
    } else {
        Ok(None)
    }
}

pub fn extract(game: &Path, output: &Path, options: &ExtractOptions) -> Result<(), String> {
    let files = game_files(game)?;
    if files.is_empty() {
        return Err(format!(
            "{}: there are no files of the SiglusEngine",
            game.display()
        ));
    }
    if is_same_folder(output, game) {
        return Err("the output folder must not be the game's".to_owned());
    }
    fs::create_dir_all(output).map_err(|e| format!("{}: {e}", output.display()))?;
    let merge = options.resume || !options.members.is_all();
    let mut records = if merge && output.join(FILES_FILE).exists() {
        read_records(output)?
    } else {
        Records::new()
    };

    let by_name: HashMap<String, &Path> = (files.iter())
        .map(|(name, path)| (name.to_lowercase(), path.as_path()))
        .collect();
    let face = |name: &str| face_of(name, |face| by_name.get(face).copied());
    let is_done = |record: &Record| {
        let made = record.files.iter().map(|(file, _)| file);
        made.chain(&record.composed)
            .all(|file| output.join(file).is_file())
    };
    let (mut jobs, mut skipped, mut errors) = (Vec::new(), 0, 0);
    for (name, path) in &files {
        if !options.members.has(name) {
            continue;
        }
        if options.resume && records.get(name).is_some_and(is_done) {
            skipped += 1;
            continue;
        }
        jobs.push(Job {
            name,
            path,
            face: options.compose.then(|| face(name)).flatten(),
        });
    }
    // The large ones first, to not wait for one of them at the end.
    jobs.sort_by_cached_key(|job| {
        std::cmp::Reverse(fs::metadata(job.path).map_or(0, |data| data.len()))
    });
    let key = match jobs.iter().find(|job| job.name == CONFIG) {
        Some(job) => config_key(game, &read_file(job.path)?).unwrap_or_else(|e| {
            eprintln!("warning: {CONFIG}: {e}");
            None
        }),
        None => None,
    };

    // Two files of the game must not write the same one.
    let mut owners: HashMap<String, String> = HashMap::new();
    for (name, record) in &records {
        for (file, _) in &record.files {
            owners.insert(file.to_lowercase(), name.clone());
        }
    }
    let workers = options.workers.unwrap_or_else(default_workers).max(1);
    let next = AtomicUsize::new(0);
    let (send, receive) = mpsc::channel();
    let (mut done, mut written, mut converted) = (0, 0, 0);
    std::thread::scope(|scope| -> Result<(), String> {
        for _ in 0..workers.min(jobs.len()) {
            let send = send.clone();
            let (jobs, next, key) = (&jobs, &next, key.as_ref());
            scope.spawn(move || {
                while let Some(job) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let mut converter = Converter {
                        folder: output,
                        key,
                        record: Record::default(),
                        warnings: Vec::new(),
                    };
                    let result = converter.convert(job.name, job.path, job.face);
                    let made = (converter.record, converter.warnings);
                    if send.send((job.name, result.map(|()| made))).is_err() {
                        break;
                    }
                }
            });
        }
        drop(send);
        for (name, result) in receive {
            match result {
                Ok((record, warnings)) => {
                    for warning in warnings {
                        eprintln!("warning: {warning}");
                    }
                    for (file, _) in &record.files {
                        let owner = owners.insert(file.to_lowercase(), name.to_owned());
                        if let Some(owner) = owner.filter(|owner| owner != name) {
                            eprintln!("error: {name} and {owner} both write {file}");
                            errors += 1;
                        }
                    }
                    written += record.files.len() + usize::from(record.composed.is_some());
                    converted += usize::from(record.conversion.is_some());
                    records.insert(name.to_owned(), record);
                }
                Err(e) => {
                    eprintln!("error: {name}: {e}");
                    errors += 1;
                }
            }
            done += 1;
            progress::report(done, jobs.len());
            if done % SAVE_EVERY == 0 {
                write_records(output, game, &records)?;
                println!("{done} of {} files", jobs.len());
            }
        }
        Ok(())
    })?;
    write_records(output, game, &records)?;
    println!(
        "{done} files ({converted} converted, {written} written), {skipped} already done, {errors} errors"
    );
    match errors {
        0 => Ok(()),
        n => Err(format!("{n} files failed")),
    }
}

fn is_same_folder(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// The contents of a file made by `extract`, if it was edited. A deleted file
/// is as one that was not.
fn edited(
    folder: &Path,
    (file, sha1): &(String, Option<String>),
) -> Result<Option<Vec<u8>>, String> {
    let path = folder.join(file);
    let Some(sha1) = sha1.as_ref().filter(|_| path.is_file()) else {
        return Ok(None);
    };
    let data = read_file(&path)?;
    Ok((hex_digest(&data) != *sha1).then_some(data))
}

/// A file of the game with what was edited, and a warning.
type Repacked = (Vec<u8>, Option<String>);

/// Builds a file of the game again, if anything of it was edited.
fn repack(
    folder: &Path,
    game: &Path,
    name: &str,
    record: &Record,
) -> Result<Option<Repacked>, String> {
    let is_config = match record.conversion.as_deref() {
        Some("gameexe") => true,
        Some("g00") => false,
        _ => return Ok(None),
    };
    let mut changes = Vec::new();
    for (i, file) in record.files.iter().enumerate() {
        if let Some(data) = edited(folder, file)? {
            changes.push((i, data));
        }
    }
    if changes.is_empty() {
        return Ok(None);
    }
    let original = read_file(&game.join(name))?;
    if is_config {
        let text = String::from_utf8(changes.swap_remove(0).1);
        let text = text.map_err(|_| format!("{CONFIG_TEXT} is not UTF-8"))?;
        let text = text.strip_prefix(BOM).unwrap_or(&text);
        let key = config_key(game, &original)?;
        let error = |e: gameexe::GameexeError| e.to_string();
        // Editors may change the line breaks; the original's are kept.
        let mut text = text.replace("\r\n", "\n");
        let before = gameexe::read(&original, key.as_ref()).map_err(error)?;
        if before.contains("\r\n") {
            text = text.replace('\n', "\r\n");
        }
        let data = gameexe::write(&text, &original, key.as_ref()).map_err(error)?;
        return Ok(Some((data, None)));
    }

    let error = |e: g00::G00Error| e.to_string();
    let mut g00 = G00::parse(&original).map_err(error)?;
    let mut lost = 0;
    for (i, data) in changes {
        let file = &record.files[i].0;
        let error = |e: String| format!("{file}: {e}");
        if g00.jpeg().is_some() {
            g00.replace_jpeg(data).map_err(|e| error(e.to_string()))?;
            continue;
        }
        let (width, height, pixels) = decode_png_rgba(&data).map_err(error)?;
        let picture = Picture {
            width,
            height,
            pixels,
        };
        let result = match &record.regions {
            Some(regions) => g00.replace_region(regions[i], &picture),
            None => g00.replace_whole(&picture),
        };
        lost += result.map_err(|e| error(e.to_string()))?;
    }
    let warning = (lost > 0)
        .then(|| format!("{lost} pixels are outside the parts of the original and were not saved"));
    Ok(Some((g00.to_bytes().map_err(error)?, warning)))
}

pub fn pack(folder: &Path, game: &Path, output: &Path) -> Result<(), String> {
    if is_same_folder(output, game) {
        return Err("the output folder must not be the game's".to_owned());
    }
    let records = read_records(folder)?;
    let (mut written, mut errors) = (0, 0);
    for (name, record) in &records {
        let result = repack(folder, game, name, record).and_then(|made| {
            if let Some((data, warning)) = made {
                write_atomic(&target(output, name)?, &data)?;
                if let Some(warning) = warning {
                    eprintln!("warning: {name}: {warning}");
                }
                println!("written: {name}");
                written += 1;
            }
            Ok(())
        });
        if let Err(e) = result {
            eprintln!("error: {name}: {e}");
            errors += 1;
        }
    }
    match written {
        0 => println!("no picture or {CONFIG_TEXT} was edited since the extraction"),
        n => println!(
            "{n} files in {}: copy them over the game's",
            output.display()
        ),
    }
    match errors {
        0 => Ok(()),
        n => Err(format!("{n} files failed")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use visualarts_siglus::lz;

    /// A kind 0 picture of one colour, BGR.
    fn picture(width: u16, height: u16, colour: [u8; 3]) -> Vec<u8> {
        let mut out = vec![0];
        out.extend(width.to_le_bytes());
        out.extend(height.to_le_bytes());
        let pixels = colour.repeat(usize::from(width * height));
        out.extend(lz::pack(&pixels, lz::Variant::PIXELS).unwrap());
        out
    }

    fn u32s(values: &[u32]) -> Vec<u8> {
        values.iter().flat_map(|v| v.to_le_bytes()).collect()
    }

    fn names(folder: &Path) -> Vec<String> {
        let files = files_in(folder).unwrap().into_iter();
        files.map(|(name, _)| name).collect()
    }

    #[test]
    fn edited_files_go_back() {
        let folder =
            std::env::temp_dir().join(format!("vntools-siglus-files-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let game = folder.join("game");
        for name in ["g00", "koe", "mov", "bgm", "save"] {
            fs::create_dir_all(game.join(name)).unwrap();
        }
        let write = |name: &str, data: &[u8]| fs::write(game.join(name), data).unwrap();
        let config = gameexe::write("#A = 1\r\n", &[0; 8], None).unwrap();
        write("Gameexe.dat", &config);
        write("g00/BG.g00", &picture(2, 2, [255, 0, 0]));
        write("g00/BS_01B.g00", &picture(1, 1, [255, 0, 0]));
        write("g00/bs_FACE.g00", &picture(1, 1, [0, 255, 0]));
        let voices = [&u32s(&[1, 4, 20, 7, 1])[..], b"OggS"].concat();
        write("koe/z0001.ovk", &voices);
        write("mov/op.omv", b"header OggS movie");
        write("bgm/a.ogg", b"OggS sound");
        write("save/mine.sav", b"not of the game");

        let out = folder.join("out");
        let options = |filter: Option<&str>, resume| ExtractOptions {
            members: Members::containing(filter),
            resume,
            compose: true,
            workers: Some(2),
        };
        extract(&game, &out, &options(Some("BG."), false)).unwrap();
        assert_eq!(names(&out), ["_files.json", "g00/BG.png"]);
        extract(&game, &out, &options(None, true)).unwrap();
        assert_eq!(
            names(&out),
            [
                "_files.json",
                "bgm/a.ogg",
                "g00/_composed/BS_01B.png",
                "g00/BG.png",
                "g00/BS_01B.png",
                "g00/bs_FACE.png",
                "Gameexe.txt",
                "koe/z0001/z0001_00007.ogg",
                "mov/op.ogv"
            ]
        );
        assert_eq!(read_file(&out.join("mov/op.ogv")).unwrap(), b"OggS movie");
        let composed = read_file(&out.join("g00/_composed/BS_01B.png")).unwrap();
        assert_eq!(
            decode_png_rgba(&composed).unwrap(),
            (1, 1, vec![0, 255, 0, 255])
        );
        let records = read_records(&out).unwrap();
        assert_eq!(records.len(), 7);
        assert_eq!(
            records["mov/op.omv"].files,
            [("mov/op.ogv".to_owned(), None)]
        );

        let new = folder.join("new");
        pack(&out, &game, &new).unwrap();
        assert!(!new.exists(), "nothing was edited");
        assert!(pack(&out, &game, &game).is_err());

        let red = [255, 0, 0, 255].repeat(4);
        fs::write(out.join("g00/BG.png"), encode_png(2, 2, 4, &red, 1)).unwrap();
        // One of another size does not stop the others.
        fs::write(out.join("g00/BS_01B.png"), encode_png(2, 2, 4, &red, 1)).unwrap();
        fs::write(out.join("Gameexe.txt"), "\u{feff}#A = 2\n").unwrap();
        assert!(pack(&out, &game, &new).is_err());
        assert_eq!(names(&new), ["g00/BG.g00", "Gameexe.dat"]);
        let edited = G00::parse(&read_file(&new.join("g00/BG.g00")).unwrap()).unwrap();
        assert_eq!(edited.whole().unwrap().pixels, red);
        let edited = read_file(&new.join("Gameexe.dat")).unwrap();
        assert_eq!(gameexe::read(&edited, None).unwrap(), "#A = 2\r\n");
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn faces_are_in_the_folder_of_the_picture() {
        let find = |name: &str| name.ends_with("bs_face.g00").then(|| name.to_owned());
        let face = |name| face_of(name, find);
        assert_eq!(face("g00/BS_01B.g00").as_deref(), Some("g00/bs_face.g00"));
        assert_eq!(face("BS_01B.g00").as_deref(), Some("bs_face.g00"));
        assert_eq!(face("BG_01.g00"), None);
        assert_eq!(face("BS_01B.nwa"), None);
    }

    #[test]
    fn records_cannot_leave_the_folder() {
        let folder =
            std::env::temp_dir().join(format!("vntools-siglus-records-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        for (name, file) in [
            ("../a.g00", "a.png"),
            ("a.g00", "../a.png"),
            ("a.g00", "C:/a"),
        ] {
            let info = json!({ "files": { name: { "conv": "g00", "out": [[file, "0"]] } } });
            fs::write(folder.join(FILES_FILE), info.to_string()).unwrap();
            assert!(read_records(&folder).is_err(), "{name} {file}");
        }
        fs::remove_dir_all(&folder).unwrap();
    }
}
