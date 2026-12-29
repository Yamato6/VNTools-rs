//! `vntools krkr extract | patch`: the members of the packs as files, and the
//! edited ones as a patch pack. The files and `_files.json` are the Python
//! VNTools', so either tool can pack the other's folder.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;

use kirikiri::sprite::{
    LayerTable, SpriteInfo, Variant, compose, info_name, layer_name, smallest_tables, table_name,
};
use kirikiri::tlg::{self, TlgInfo};
use kirikiri::{Entry, Kind, Picture, Psb};
use serde_json::{Map, Value, json};

use super::{Contents, Pack, find_packs, open, path_name, print_notice, write_pack};
use crate::members::Members;
use crate::sha1::hex_digest;
use crate::{
    check_output, decode_png_rgba, default_workers, encode_png, files_in, is_packable, progress,
    read_file, safe_member_path, to_json, write_atomic,
};

/// The file and the SHA-1 of every member extracted.
const FILES_FILE: &str = "_files.json";
const COMPOSED: &str = "_composed";
const PNG_LEVEL: u8 = 6;
/// `_files.json` is saved after this many members, for `--resume`.
const SAVE_EVERY: usize = 1000;

pub struct ExtractOptions {
    pub members: Members,
    pub resume: bool,
    /// Pictures to PNG and PSB data to JSON.
    pub convert: bool,
    /// Compose the layered sprites.
    pub compose: bool,
    pub workers: Option<usize>,
}

/// Where a member was written, as `_files.json` keeps it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Record {
    file: String,
    sha1: String,
    /// The bits per pixel of a picture converted to PNG.
    picture: Option<u64>,
}

/// By the name of the member, as in the pack.
type Records = BTreeMap<String, Record>;

fn read_records(folder: &Path) -> Result<Records, String> {
    let path = folder.join(FILES_FILE);
    let invalid = || format!("{}: not a list of extracted files", path.display());
    let text = String::from_utf8(read_file(&path)?).map_err(|_| invalid())?;
    let info: Value = serde_json::from_str(&text).map_err(|_| invalid())?;
    let members = info["files"].as_object().ok_or_else(invalid)?;
    (members.iter())
        .map(|(name, record)| {
            let text = |i: usize| record[i].as_str().map(str::to_owned).ok_or_else(invalid);
            let record = Record {
                file: text(0)?,
                sha1: text(1)?,
                picture: (record[2] == "image").then(|| record[3].as_u64().unwrap_or(0)),
            };
            if safe_member_path(&record.file).is_none() {
                return Err(invalid());
            }
            Ok((name.clone(), record))
        })
        .collect()
}

fn write_records(folder: &Path, pack: &Path, records: &Records) -> Result<(), String> {
    let members: Map<String, Value> = (records.iter())
        .map(|(name, r)| {
            let conversion = r.picture.map(|_| "image");
            let bits = r.picture.unwrap_or(0);
            (name.clone(), json!([r.file, r.sha1, conversion, bits]))
        })
        .collect();
    let pack = pack.file_name().unwrap_or_default().to_string_lossy();
    let info = json!({ "xp3": pack, "files": members });
    write_atomic(&folder.join(FILES_FILE), to_json(&info).as_bytes())
}

/// The files of a folder that `extract` made besides the members, which `pack`
/// leaves out. Converted pictures are an error: they would go in as PNG files
/// that the game does not look for.
pub fn made_by_extract(folder: &Path) -> Result<HashSet<String>, String> {
    if !folder.join(FILES_FILE).is_file() {
        return Ok(HashSet::new());
    }
    let records = read_records(folder)?;
    let is_there = |r: &&Record| r.picture.is_some() && folder.join(&r.file).is_file();
    if let Some(record) = records.values().find(is_there) {
        return Err(format!(
            "{} is a converted picture: use `patch`, or `extract --raw` before `pack`",
            record.file
        ));
    }
    let members: HashSet<&String> = records.values().map(|r| &r.file).collect();
    Ok((records.values())
        .map(|r| json_name(&r.file))
        .filter(|name| !members.contains(name))
        .collect())
}

fn json_name(file: &str) -> String {
    format!("{file}.json")
}

pub fn psb_to_json(data: &[u8]) -> Result<String, String> {
    let psb = Psb::new(data).map_err(|e| e.to_string())?;
    Ok(psb.root().map_err(|e| e.to_string())?.to_json())
}

#[derive(Default)]
struct Totals {
    files: usize,
    converted: usize,
    composed: usize,
    skipped: usize,
    errors: usize,
}

pub fn extract(source: &Path, output: &Path, options: &ExtractOptions) -> Result<(), String> {
    let mut totals = Totals::default();
    let mut has_notice = false;
    for path in find_packs(source)? {
        has_notice |= extract_pack(&path, output, options, &mut totals)?;
    }
    println!(
        "{} files ({} converted), {} composed sprites, {} already done, {} errors",
        totals.files, totals.converted, totals.composed, totals.skipped, totals.errors
    );
    if has_notice {
        print_notice();
    }
    match totals.errors {
        0 => Ok(()),
        n => Err(format!("{n} members or packs failed")),
    }
}

enum Job<'a> {
    Member {
        entry: &'a Entry,
        file: String,
    },
    /// The name of a table of layers.
    Sprite(&'a str),
}

impl Job<'_> {
    fn name(&self) -> &str {
        match self {
            Job::Member { entry, .. } => &entry.name,
            Job::Sprite(table) => table,
        }
    }
}

enum Done {
    Member {
        record: Record,
        /// Whether something was converted.
        converted: bool,
        warning: Option<String>,
    },
    Sprite {
        written: usize,
        skipped: usize,
    },
}

/// What the workers share.
struct Context<'a> {
    folder: &'a Path,
    options: &'a ExtractOptions,
    entries: &'a [Entry],
    /// The files of the members, in lower case.
    files: HashSet<String>,
}

/// Returns whether the pack has the authors' notice.
fn extract_pack(
    path: &Path,
    output: &Path,
    options: &ExtractOptions,
    totals: &mut Totals,
) -> Result<bool, String> {
    let mut entries = match open(path) {
        Ok(pack) => pack.entries().to_vec(),
        // A damaged pack does not stop the others.
        Err(e) => {
            eprintln!("error: {e}");
            totals.errors += 1;
            return Ok(false);
        }
    };
    let all = entries.len();
    entries.retain(|entry| !entry.is_notice());
    let has_notice = entries.len() < all;

    let folder = output.join(path.file_stem().unwrap_or_default());
    let merge = options.resume || !options.members.is_all();
    let mut records = if merge && folder.join(FILES_FILE).exists() {
        read_records(&folder)?
    } else {
        Records::new()
    };
    let mut jobs = Vec::new();
    let mut names = HashSet::new();
    for entry in &entries {
        let file = path_name(entry);
        if !options.members.has(&entry.name) {
            continue;
        }
        let problem = if safe_member_path(&file).is_none() {
            Some("not a safe file name")
        } else if !names.insert(file.to_lowercase()) {
            Some("repeated name")
        } else {
            None
        };
        if let Some(problem) = problem {
            eprintln!("error: {:?}: {problem}", entry.name);
            totals.errors += 1;
            continue;
        }
        let is_there = |r: &Record| folder.join(&r.file).is_file();
        if options.resume && records.get(&entry.name).is_some_and(is_there) {
            totals.skipped += 1;
        } else {
            jobs.push(Job::Member { entry, file });
        }
    }
    if options.compose {
        let members: HashSet<&str> = entries.iter().map(|e| &e.name[..]).collect();
        // Of some members, only the tables given by their whole names.
        let is_wanted = |name: &&str| options.members.is_all() || options.members.lists(name);
        let tables = smallest_tables(members.iter().copied().filter(is_wanted));
        let has_info = |table: &&str| is_sprite_table(table, &members);
        jobs.extend(tables.into_iter().filter(has_info).map(Job::Sprite));
    }
    if jobs.is_empty() {
        return Ok(has_notice);
    }
    fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;

    let context = Context {
        folder: &folder,
        options,
        entries: &entries,
        files: entries
            .iter()
            .map(|e| path_name(e).to_lowercase())
            .collect(),
    };
    let workers = options.workers.unwrap_or_else(default_workers).max(1);
    let next = AtomicUsize::new(0);
    let (send, receive) = mpsc::channel();
    let (mut count, mut finished) = (0, 0);
    let collected = std::thread::scope(|scope| -> Result<(), String> {
        for _ in 0..workers.min(jobs.len()) {
            let send = send.clone();
            let (jobs, next, context) = (&jobs, &next, &context);
            scope.spawn(move || {
                let mut pack = open(path);
                while let Some(job) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let result = match (&mut pack, job) {
                        (Ok(pack), Job::Member { entry, file }) => {
                            extract_member(pack, entry, file, context)
                        }
                        (Ok(pack), Job::Sprite(table)) => compose_sprites(pack, table, context),
                        (Err(e), _) => Err(e.clone()),
                    };
                    if send.send((job, result)).is_err() {
                        break;
                    }
                }
            });
        }
        drop(send);
        for (job, result) in receive {
            let name = job.name();
            match result {
                Ok(Done::Member {
                    record,
                    converted,
                    warning,
                }) => {
                    if let Some(warning) = warning {
                        eprintln!("warning: {name}: {warning}");
                    }
                    count += 1;
                    totals.files += 1;
                    totals.converted += usize::from(converted);
                    records.insert(name.to_owned(), record);
                }
                Ok(Done::Sprite { written, skipped }) => {
                    totals.composed += written;
                    totals.skipped += skipped;
                }
                Err(e) => {
                    let what = match job {
                        Job::Member { .. } => "",
                        Job::Sprite(_) => " (composed)",
                    };
                    eprintln!("error: {name}{what}: {e}");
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
    Ok(has_notice)
}

/// Writes a file, making the folders in between.
fn write_file(folder: &Path, file: &str, data: &[u8]) -> Result<(), String> {
    let target = folder.join(file);
    let parent = target.parent().unwrap_or(folder);
    fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    write_atomic(&target, data)
}

fn png_name(file: &str) -> String {
    match file.rsplit_once('.') {
        Some((stem, extension)) if extension.eq_ignore_ascii_case("tlg") => format!("{stem}.png"),
        _ => format!("{file}.png"),
    }
}

fn encode_picture(picture: &Picture) -> Vec<u8> {
    encode_png(
        picture.width,
        picture.height,
        picture.channels,
        &picture.pixels,
        PNG_LEVEL,
    )
}

fn extract_member(
    pack: &mut Pack,
    entry: &Entry,
    file: &str,
    context: &Context,
) -> Result<Done, String> {
    let data = pack.read(entry).map_err(|e| e.to_string())?;
    let kind = Kind::detect(&entry.name, &data);
    let mut warning = None;
    if context.options.convert && kind == Kind::Tlg {
        let png = png_name(file);
        if context.files.contains(&png.to_lowercase()) {
            warning = Some("saved as it is: its PNG would replace another file".to_owned());
        } else {
            let error = |e: tlg::TlgError| e.to_string();
            let info = TlgInfo::parse(&data).map_err(error)?;
            if info.is_wrapped {
                warning = Some("the tags of this TLG0 are lost if it is edited".to_owned());
            }
            let contents = encode_picture(&tlg::decode(&data).map_err(error)?);
            write_file(context.folder, &png, &contents)?;
            return Ok(Done::Member {
                record: Record {
                    file: png,
                    sha1: hex_digest(&contents),
                    picture: Some(u64::from(info.colours) * 8),
                },
                converted: true,
                warning,
            });
        }
    }
    write_file(context.folder, file, &data)?;
    let mut converted = false;
    if context.options.convert && kind == Kind::Psb {
        let json = json_name(file);
        if context.files.contains(&json.to_lowercase()) {
            warning = Some("no .json: it would replace another file".to_owned());
        } else {
            match psb_to_json(&data) {
                Ok(text) => {
                    write_file(context.folder, &json, text.as_bytes())?;
                    converted = true;
                }
                Err(e) => warning = Some(format!("no .json: {e}")),
            }
        }
    }
    Ok(Done::Member {
        record: Record {
            file: file.to_owned(),
            sha1: hex_digest(&data),
            picture: None,
        },
        converted,
        warning,
    })
}

/// Whether a member is a table of layers of a pose with dresses and faces.
pub fn is_sprite_table(name: &str, members: &HashSet<&str>) -> bool {
    table_name(name).is_some_and(|(pose, _)| members.contains(&info_name(pose)[..]))
}

/// The contents of the member with a name, if there is one.
type ReadMember<'a> = dyn FnMut(&str) -> Result<Option<Vec<u8>>, String> + 'a;

/// The sprites of a table of layers: every dress with the first face.
pub struct Sprites {
    /// The table's.
    name: String,
    table: LayerTable,
    pub variants: Vec<Variant>,
    /// The pictures of the layers looked for so far.
    pictures: HashMap<i32, Picture>,
    known: HashSet<i32>,
}

impl Sprites {
    pub fn read(name: &str, read: &mut ReadMember) -> Result<Self, String> {
        let (pose, _) = table_name(name).ok_or("not a table of layers")?;
        let table = LayerTable::parse(&read(name)?.unwrap_or_default());
        let info = SpriteInfo::parse(&read(&info_name(pose))?.unwrap_or_default());
        Ok(Sprites {
            name: name.to_owned(),
            table,
            variants: info.variants(false),
            pictures: HashMap::new(),
            known: HashSet::new(),
        })
    }

    pub fn draw(&mut self, variant: &Variant, read: &mut ReadMember) -> Result<Picture, String> {
        for layer in &self.table.layers {
            if variant.layers.contains(&layer.name) && self.known.insert(layer.id) {
                let picture = layer_name(&self.name, layer);
                if let Some(data) = read(&picture)? {
                    let decoded = tlg::decode(&data).map_err(|e| format!("{picture}: {e}"))?;
                    self.pictures.insert(layer.id, decoded);
                }
            }
        }
        compose(&self.table, &variant.layers, &self.pictures).map_err(|e| e.to_string())
    }
}

/// Draws the sprites of a table of layers.
fn compose_sprites(pack: &mut Pack, name: &str, context: &Context) -> Result<Done, String> {
    let mut read = |name: &str| -> Result<Option<Vec<u8>>, String> {
        let entry = context.entries.iter().find(|entry| entry.name == name);
        entry
            .map(|entry| pack.read(entry).map_err(|e| format!("{name}: {e}")))
            .transpose()
    };
    let mut sprites = Sprites::read(name, &mut read)?;
    let folder = name.replace('\\', "/");
    let folder = folder
        .rsplit_once('.')
        .map_or(&folder[..], |(stem, _)| stem);

    let (mut written, mut skipped) = (0, 0);
    for variant in std::mem::take(&mut sprites.variants) {
        let label = match &variant.name[..] {
            "" => "sprite",
            name => name,
        };
        let file = format!("{COMPOSED}/{folder}/{}.png", label.replace(' ', "_"));
        if safe_member_path(&file).is_none() {
            return Err(format!("{file:?}: not a safe file name"));
        }
        if context.options.resume && context.folder.join(&file).is_file() {
            skipped += 1;
            continue;
        }
        let sprite = sprites.draw(&variant, &mut read)?;
        write_file(context.folder, &file, &encode_picture(&sprite))?;
        written += 1;
    }
    Ok(Done::Sprite { written, skipped })
}

/// The folders with `_files.json`: this one, or those in it.
fn extracted_folders(folder: &Path) -> Result<Vec<PathBuf>, String> {
    let is_extracted = |folder: &Path| folder.join(FILES_FILE).is_file();
    if is_extracted(folder) {
        return Ok(vec![folder.to_owned()]);
    }
    let error = |e: std::io::Error| format!("{}: {e}", folder.display());
    let mut folders = Vec::new();
    for item in fs::read_dir(folder).map_err(error)? {
        let path = item.map_err(error)?.path();
        if is_extracted(&path) {
            folders.push(path);
        }
    }
    folders.sort();
    Ok(folders)
}

/// The new contents of a member, if its file was edited. A deleted file is as
/// one that was not.
fn edited_member(folder: &Path, record: &Record) -> Result<Option<Vec<u8>>, String> {
    let path = folder.join(&record.file);
    if !path.is_file() {
        return Ok(None);
    }
    let data = read_file(&path)?;
    if hex_digest(&data) == record.sha1 {
        return Ok(None);
    }
    let Some(bits) = record.picture else {
        return Ok(Some(data));
    };
    let (width, height, mut pixels) = decode_png_rgba(&data)?;
    let is_opaque = pixels.iter().skip(3).step_by(4).all(|alpha| *alpha == 255);
    let channels = if bits == 32 || !is_opaque { 4 } else { 3 };
    if channels == 3 {
        pixels = (pixels.chunks_exact(4))
            .flat_map(|pixel| [pixel[0], pixel[1], pixel[2]])
            .collect();
    }
    let picture = Picture {
        width,
        height,
        channels,
        pixels,
    };
    tlg::encode(&picture).map(Some).map_err(|e| e.to_string())
}

pub fn patch(folder: &Path, output: &Path) -> Result<(), String> {
    check_output(output, folder)?;
    super::warn_patch_name(output);

    // Patches have no folders: the game looks for the name alone.
    let mut files: BTreeMap<String, (String, Contents)> = BTreeMap::new();
    let mut origins: HashMap<String, String> = HashMap::new();
    let mut errors = 0;
    let mut add = |name: &str, origin: String, contents: Result<Contents, String>| {
        let flat = name.rsplit(['/', '\\']).next().unwrap_or(name).to_owned();
        let key = flat.to_lowercase();
        let problem = match (origins.get(&key), contents) {
            (Some(other), _) => format!("{other} has the same name, and patches have no folders"),
            (None, Err(e)) => e,
            (None, Ok(contents)) => {
                origins.insert(key.clone(), origin);
                files.insert(key, (flat, contents));
                return;
            }
        };
        eprintln!("error: {origin}: {problem}");
        errors += 1;
    };
    let folders = extracted_folders(folder)?;
    for folder in &folders {
        let pack = folder.file_name().unwrap_or_default().to_string_lossy();
        for (name, record) in &read_records(folder)? {
            let origin = format!("{pack}/{}", record.file);
            match edited_member(folder, record) {
                Ok(Some(data)) => add(name, origin, Ok(Contents::Data(data))),
                Ok(None) => {}
                Err(e) => add(name, origin, Err(e)),
            }
        }
    }
    if folders.is_empty() {
        for (name, path) in files_in(folder)? {
            if is_packable(&name) {
                add(&name, name.clone(), Ok(Contents::File(path)));
            }
        }
    }
    if errors > 0 {
        return Err(format!(
            "{errors} files cannot be packed; the patch was not written"
        ));
    }
    if files.is_empty() {
        println!("no file was edited since the extraction: nothing was written");
        return Ok(());
    }
    let original = if output.exists() {
        Some(open(output)?)
    } else {
        None
    };
    write_pack(original, files.into_values().collect(), true, output)
}

#[cfg(test)]
mod tests {
    use std::fs::File;

    use kirikiri::Xp3Writer;

    use super::*;

    fn picture(width: u32, height: u32, colour: &[u8]) -> Picture {
        Picture {
            width,
            height,
            channels: colour.len(),
            pixels: colour.repeat((width * height) as usize),
        }
    }

    fn tlg(width: u32, height: u32, colour: &[u8]) -> Vec<u8> {
        tlg::encode(&picture(width, height, colour)).unwrap()
    }

    fn write(path: &Path, members: &[(&str, &[u8])]) {
        let mut writer = Xp3Writer::new(File::create(path).unwrap()).unwrap();
        for (name, data) in members {
            writer.add(name, 0, data).unwrap();
        }
        writer.finish().unwrap();
    }

    fn read(path: &Path) -> Vec<(String, Vec<u8>)> {
        let mut pack = open(path).unwrap();
        let entries = pack.entries().to_vec();
        (entries.iter())
            .map(|e| (e.name.clone(), pack.read(e).unwrap()))
            .collect()
    }

    fn names(folder: &Path) -> Vec<String> {
        let files = files_in(folder).unwrap().into_iter();
        files.map(|(name, _)| name).collect()
    }

    #[test]
    fn edited_files_go_into_a_patch() {
        let folder =
            std::env::temp_dir().join(format!("vntools-krkr-patch-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let game = folder.join("game");
        fs::create_dir_all(&game).unwrap();
        let red = tlg(2, 1, &[255, 0, 0, 255]);
        let blue = tlg(1, 1, &[0, 0, 255]);
        write(
            &game.join("data.xp3"),
            &[
                ("A.tlg", &red),
                ("dir/b.tlg", &blue),
                ("taken.tlg", &blue),
                ("taken.png", b"\x89PNG"),
                ("odd.psb", b"PSB\0"),
                ("c.txt", b"text"),
                ("s_2.txt", b"larger"),
                (
                    "s_1.txt",
                    b"\t\t\t\t3\t1\n0\tbody\t1\t0\t2\t1\t13\t255\t1\t5",
                ),
                ("s_1_5.tlg", &red),
                (
                    "s_info.txt",
                    b"dress\tA\tdiff\t1\tbody\nface\t1\tbase\tnone",
                ),
            ],
        );
        write(&game.join("patch.xp3"), &[("c.txt", b"patched")]);

        let files = folder.join("out");
        let options = |filter: Option<&str>, resume| ExtractOptions {
            compose: true,
            members: Members::containing(filter),
            resume,
            convert: true,
            workers: Some(2),
        };
        extract(&game, &files, &options(Some("a.TLG"), false)).unwrap();
        assert_eq!(names(&files), ["data/_files.json", "data/A.png"]);
        extract(&game, &files, &options(None, true)).unwrap();
        let data = files.join("data");
        assert_eq!(
            names(&data),
            [
                "_composed/s_1/A_diff_1_face_1.png",
                "_files.json",
                "A.png",
                "c.txt",
                "dir/b.png",
                "odd.psb",
                "s_1.txt",
                "s_1_5.png",
                "s_2.txt",
                "s_info.txt",
                "taken.png",
                "taken.tlg"
            ]
        );
        let sprite = read_file(&data.join("_composed/s_1/A_diff_1_face_1.png")).unwrap();
        let pixels = [0, 0, 0, 0, 255, 0, 0, 255, 255, 0, 0, 255];
        assert_eq!(decode_png_rgba(&sprite).unwrap(), (3, 1, pixels.to_vec()));
        assert_eq!(read_records(&data).unwrap()["dir/b.tlg"].picture, Some(24));
        assert!(made_by_extract(&data).is_err());

        // A table given by its name brings its sprites, but not one that a
        // text finds.
        let chosen = folder.join("chosen");
        extract(&game, &chosen, &options(Some("s_1.txt"), false)).unwrap();
        assert_eq!(names(&chosen), ["data/_files.json", "data/s_1.txt"]);
        let listed = |compose| ExtractOptions {
            compose,
            members: Members::listing(&["s_1.txt", "c.txt"]),
            ..options(None, false)
        };
        extract(&game.join("data.xp3"), &chosen, &listed(false)).unwrap();
        let expected = ["data/_files.json", "data/c.txt", "data/s_1.txt"];
        assert_eq!(names(&chosen), expected);
        extract(&game.join("data.xp3"), &chosen, &listed(true)).unwrap();
        assert_eq!(names(&chosen)[0], "data/_composed/s_1/A_diff_1_face_1.png");
        assert_eq!(names(&chosen)[1..], expected);

        let output = folder.join("patch2.xp3");
        patch(&files, &output).unwrap();
        assert!(!output.exists(), "nothing was edited");

        let green = encode_picture(&picture(1, 2, &[0, 255, 0, 255]));
        fs::write(data.join("A.png"), &green).unwrap();
        fs::write(data.join("dir/b.png"), &green).unwrap();
        write(&output, &[("mine.txt", b"kept"), ("a.tlg", b"old")]);
        patch(&files, &output).unwrap();
        let expected = [
            ("mine.txt".to_owned(), b"kept".to_vec()),
            ("a.tlg".to_owned(), tlg(1, 2, &[0, 255, 0, 255])),
            ("b.tlg".to_owned(), tlg(1, 2, &[0, 255, 0])),
        ];
        assert_eq!(read(&output), expected);

        // Two files with one name, and nothing is written.
        fs::write(data.join("c.txt"), "one").unwrap();
        fs::write(files.join("patch/c.txt"), "two").unwrap();
        assert!(patch(&files, &output).is_err());
        assert_eq!(read(&output), expected);

        // A damaged pack does not stop the others.
        fs::write(game.join("bgm.xp3"), "XP3").unwrap();
        let rest = folder.join("rest");
        assert!(extract(&game, &rest, &options(None, false)).is_err());
        assert!(rest.join("data/c.txt").is_file() && rest.join("patch/c.txt").is_file());

        // A folder that was not extracted.
        let loose = folder.join("loose");
        fs::create_dir_all(loose.join("dir")).unwrap();
        fs::write(loose.join("dir/new.txt"), "new").unwrap();
        fs::write(loose.join("_left.txt"), "out").unwrap();
        patch(&loose, &output).unwrap();
        assert_eq!(read(&output)[..3], expected);
        assert_eq!(read(&output)[3], ("new.txt".to_owned(), b"new".to_vec()));
        fs::remove_dir_all(&folder).unwrap();
    }
}
