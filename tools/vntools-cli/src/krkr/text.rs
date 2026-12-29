//! The text of the scene databases: `text`.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use kirikiri::patch::patch_number;
use kirikiri::text::{
    self, Applied, DATA_DB, Databases, GameText, PATCH_DB, SCENE_DB, Translation,
};

use super::{Contents, TextOutput, TextSource, load_order, open, path_name, write_pack};
use crate::adv2::percent;
use crate::{progress, read_text, text_file, write_catalogs};

/// The script with the characters.
const ENVINIT: &str = "envinit.tjs";

/// A file and the pack it comes from.
type Found = (PathBuf, Vec<u8>);

/// What the text needs of a game: each file from the last pack that has it.
struct Source {
    databases: Databases,
    /// The packs the databases come from.
    packs: Vec<PathBuf>,
    /// The pack with the patch database, if there is one.
    patch: Option<PathBuf>,
    /// Decoded.
    envinit: Option<String>,
}

/// The file name of a path, in lower case.
fn file_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().to_lowercase()
}

fn is_same_file(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

/// Reads the game, without the databases of the packs that `is_left_out`
/// picks.
fn read_source(source: &Path, is_left_out: impl Fn(&Path) -> bool) -> Result<Source, String> {
    let (packs, _) = load_order(source)?;
    let mut found: HashMap<String, Found> = HashMap::new();
    for path in packs {
        let mut pack = open(&path)?;
        let left_out = is_left_out(&path);
        for entry in pack.entries().to_vec() {
            // The game finds files by their name alone.
            let name = file_name(Path::new(&path_name(&entry)));
            let is_database = [SCENE_DB, DATA_DB, PATCH_DB].contains(&name.as_str());
            if is_database && !left_out || name == ENVINIT {
                let data = (pack.read(&entry))
                    .map_err(|e| format!("{}: {}: {e}", path.display(), entry.name))?;
                found.insert(name, (path.clone(), data));
            }
        }
    }
    let envinit = found.remove(ENVINIT).map(|(_, data)| {
        let (text, ..) = encoding_rs::SHIFT_JIS.decode(&data);
        text.into_owned()
    });
    let (Some(scene), Some(data)) = (found.get(SCENE_DB), found.get(DATA_DB)) else {
        return Err(format!(
            "{}: no {SCENE_DB} and {DATA_DB} in the packs: the game does not keep its text in \
             scene databases",
            source.display()
        ));
    };
    let patch = found.get(PATCH_DB);
    let databases = Databases::parse(&scene.1, &data.1, patch.map(|(_, data)| data.as_slice()))
        .map_err(|e| e.to_string())?;
    Ok(Source {
        databases,
        packs: [Some(scene), Some(data), patch]
            .into_iter()
            .flatten()
            .map(|(pack, _)| pack.clone())
            .collect(),
        patch: patch.map(|(pack, _)| pack.clone()),
        envinit,
    })
}

/// Whether `--without` names the pack.
fn is_without(source: &TextSource, pack: &Path) -> bool {
    let name = file_name(pack);
    source.without.iter().any(|n| n.to_lowercase() == name)
}

fn check_without(source: &TextSource) -> Result<(), String> {
    if source.without.is_empty() {
        return Ok(());
    }
    let (packs, ignored) = load_order(&source.source)?;
    for name in &source.without {
        let mut packs = packs.iter().chain(&ignored);
        if !packs.any(|pack| file_name(pack) == name.to_lowercase()) {
            return Err(format!("--without {name}: the game has no such pack"));
        }
    }
    Ok(())
}

/// The texts of the Python tool's files in a folder, and how many files.
fn read_txt_folder(folder: &Path) -> Result<(BTreeMap<text::Key, String>, usize), String> {
    let error = |e: std::io::Error| format!("{}: {e}", folder.display());
    let mut paths = Vec::new();
    for item in fs::read_dir(folder).map_err(error)? {
        let path = item.map_err(error)?.path();
        if path.is_file() && file_name(&path).ends_with(".txt") {
            paths.push(path);
        }
    }
    paths.sort();
    if paths.is_empty() {
        return Err(format!("{}: no text files", folder.display()));
    }
    let mut texts = BTreeMap::new();
    for path in &paths {
        let (read, warnings) = text::read_txt(&read_text(path)?);
        for warning in warnings {
            eprintln!("warning: {}: {warning}", path.display());
        }
        texts.extend(read);
    }
    Ok((texts, paths.len()))
}

/// One PO file per script with text, and `_names.po`. With `txt`, a folder
/// of the Python tool's text files, those are filled in as translations.
pub fn export(source: &TextSource, txt: Option<&Path>, output: &TextOutput) -> Result<(), String> {
    check_without(source)?;
    let game = read_source(&source.source, |pack| is_without(source, pack))?;
    let error = |e: text::TextError| e.to_string();
    let texts = GameText::new(&game.databases).map_err(error)?;
    let original = match &game.patch {
        _ if !output.reference => None,
        None => {
            eprintln!("warning: no pack has {PATCH_DB}: there is no reference");
            None
        }
        Some(patch) => {
            let leave_out = |pack: &Path| pack == patch || is_without(source, pack);
            let original = read_source(&source.source, leave_out)?;
            println!("reference: the text without {}", patch.display());
            Some(GameText::new(&original.databases).map_err(error)?)
        }
    };
    let reference = (original.as_ref()).map_or_else(HashMap::new, GameText::by_key);
    let mut imported = txt.map(read_txt_folder).transpose()?;
    let lines = imported.as_ref().map_or(0, |(texts, _)| texts.len());

    let mut catalogs = Vec::new();
    let mut translated = 0;
    for script in &texts.scripts {
        let mut catalog = text::export(script, &output.lang, &reference);
        if let Some((texts, _)) = &mut imported {
            for warning in text::fill_from_txt(&mut catalog, script, texts) {
                eprintln!("warning: {warning}");
            }
            let messages = catalog.messages.iter();
            translated += messages.filter(|m| m.is_translated()).count();
        }
        let file = output.output.join(text_file(&script.name, "po")?);
        catalogs.push((file, catalog));
    }
    for key in imported.iter().flat_map(|(texts, _)| texts.keys()) {
        eprintln!("warning: {key}: not a text of the game");
    }
    write_catalogs(&output.output, catalogs, output.force)?;
    if let Some((_, files)) = imported {
        println!(
            "{files} text files, {lines} lines read, {translated} texts differ from the game and \
             were imported"
        );
    }
    Ok(())
}

/// Applies the translation in `dir`, after reporting its problems and
/// progress; and how many problems.
fn translate(game: &Source, dir: &Path) -> Result<(Applied, usize), String> {
    let (translation, mut issues) =
        Translation::load_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let applied = translation
        .apply(&game.databases, game.envinit.as_deref())
        .map_err(|e| e.to_string())?;
    issues.extend(applied.issues.iter().cloned());
    progress::problems(&issues);
    let progress = applied.progress;
    progress::script(SCENE_DB, progress.translated, progress.total);
    println!(
        "translated {} of {} texts ({}%), {} differ from the game",
        progress.translated,
        progress.total,
        percent(progress.translated, progress.total),
        progress.changed
    );
    Ok((applied, issues.len()))
}

pub fn check(source: &TextSource, dir: &Path) -> Result<(), String> {
    check_without(source)?;
    let game = read_source(&source.source, |pack| is_without(source, pack))?;
    match translate(&game, dir)?.1 {
        0 => Ok(()),
        issues => Err(format!("{issues} problems found")),
    }
}

/// Writes the databases with the translation into a patch pack. The ones the
/// patch had are not read, as they may be an earlier version of these.
pub fn apply(source: &TextSource, dir: &Path, output: &Path) -> Result<(), String> {
    check_without(source)?;
    let (packs, _) = load_order(&source.source)?;
    let is_patch = patch_number(&file_name(output)).is_some();
    if !is_patch && packs.iter().any(|pack| is_same_file(pack, output)) {
        return Err(format!(
            "{}: it is one of the game's own packs, not a patch",
            output.display()
        ));
    }
    let game = read_source(&source.source, |pack| {
        is_without(source, pack) || is_same_file(pack, output)
    })?;
    let number = |path: &Path| patch_number(&file_name(path));
    let written = number(output);
    if written.is_none() {
        super::warn_patch_name(output);
    }
    let over = |pack: &&PathBuf| written.is_some() && number(pack) >= written;
    if let Some(pack) = game.packs.iter().find(over) {
        eprintln!(
            "warning: the game loads {} over {}: its text will be shown",
            pack.display(),
            output.display()
        );
    }
    let (applied, issues) = translate(&game, dir)?;
    if issues > 0 {
        println!("{issues} problems (see above)");
    }
    if applied.progress.changed == 0 {
        println!("no text changed: nothing was written");
        return Ok(());
    }
    let mut files = Vec::new();
    for (name, database) in [(SCENE_DB, &applied.scene), (PATCH_DB, &applied.patch)] {
        let data = database.to_bytes().map_err(|e| format!("{name}: {e}"))?;
        files.push((name.to_owned(), Contents::Data(data)));
    }
    let original = output.exists().then(|| open(output)).transpose()?;
    write_pack(original, files, true, output)
}

#[cfg(test)]
mod tests {
    use kirikiri::Database;
    use kirikiri::sqlite::Value;

    use super::*;

    fn text(text: &str) -> Value {
        Value::Text(text.to_owned())
    }

    /// `scene.sdb` and `scenedata.sdb` with one line.
    fn databases(line: &str) -> [Vec<u8>; 2] {
        let mut scene = Database::new(&[
            ("name", "CREATE TABLE name (id INTEGER PRIMARY KEY, name)"),
            (
                "storage",
                "CREATE TABLE storage (id INTEGER PRIMARY KEY, name)",
            ),
            (
                "scene",
                "CREATE TABLE scene (id INTEGER PRIMARY KEY, storage, title)",
            ),
        ])
        .unwrap();
        let mut add = |table: &str, values| scene.table_mut(table).unwrap().push(values);
        add("name", vec![Value::Null, text("匠")]);
        add("storage", vec![Value::Null, text("a.ks")]);
        add("scene", vec![Value::Null, Value::Integer(1), Value::Null]);
        let mut data = Database::new(&[
            (
                "text",
                "CREATE TABLE text (scene, idx, name, disp, text, voice)",
            ),
            ("next", "CREATE TABLE next (scene, idx, text)"),
        ])
        .unwrap();
        let [scene_id, index, name] = [1, 0, 1].map(Value::Integer);
        let row = vec![scene_id, index, name, Value::Null, text(line), Value::Null];
        data.table_mut("text").unwrap().push(row);
        [scene.to_bytes().unwrap(), data.to_bytes().unwrap()]
    }

    fn write(path: &Path, files: Vec<(&str, Vec<u8>)>) {
        let files = (files.into_iter())
            .map(|(name, data)| (name.to_owned(), Contents::Data(data)))
            .collect();
        write_pack(None, files, false, path).unwrap();
    }

    fn shown(source: &Path) -> String {
        let game = read_source(source, |_| false).unwrap();
        let texts = GameText::new(&game.databases).unwrap();
        texts.scripts[1].entries[0].text.clone()
    }

    #[test]
    fn a_translation_goes_into_a_patch() {
        let folder = std::env::temp_dir().join(format!("vntools-krkr-text-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let [game, txt, po] = ["game", "txt", "po"].map(|name| folder.join(name));
        fs::create_dir_all(&game).unwrap();
        fs::create_dir_all(&txt).unwrap();
        let [scene, data] = databases("一");
        write(
            &game.join("data.xp3"),
            vec![("db/scene.sdb", scene), ("db/scenedata.sdb", data)],
        );
        fs::write(txt.join("a.txt"), "# a.ks\nT1.0|uno\nT5.0|?\n").unwrap();

        let source = |without: &[&str]| TextSource {
            source: game.clone(),
            without: without.iter().map(|&name| name.to_owned()).collect(),
        };
        let output = TextOutput {
            output: po.clone(),
            lang: "es".to_owned(),
            reference: true,
            force: false,
        };
        export(&source(&[]), Some(&txt), &output).unwrap();
        assert!(
            fs::read_to_string(po.join("a.po"))
                .unwrap()
                .contains("\"uno\"")
        );
        assert!(po.join("_names.po").is_file());
        assert!(export(&source(&[]), None, &output).is_err());
        check(&source(&[]), &po).unwrap();

        // Over a patch with other files, and then over its own text.
        let patch = game.join("patch.xp3");
        write(&patch, vec![("mine.txt", b"kept".to_vec())]);
        for _ in 0..2 {
            apply(&source(&[]), &po, &patch).unwrap();
            assert_eq!(shown(&game), "uno");
            assert_eq!(open(&patch).unwrap().entries().len(), 3);
        }
        assert!(check(&source(&[]), &po).is_err(), "it reads the patch");
        check(&source(&["PATCH.xp3"]), &po).unwrap();
        assert!(check(&source(&["patch9.xp3"]), &po).is_err());
        assert!(apply(&source(&[]), &po, &game.join("data.xp3")).is_err());
        fs::remove_dir_all(&folder).unwrap();
    }
}
