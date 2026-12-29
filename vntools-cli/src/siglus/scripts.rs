//! The scenes: `disasm` and `text`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io::Read;
use std::path::Path;

use visualarts_siglus::text::{self, Game, Progress, TextEntry, Translation};
use visualarts_siglus::{Scene, ScenePck, ovk};

use super::{TextOutput, TextSource, find, open};
use crate::adv2::percent;
use crate::{files_in, progress, read_charmap, read_text, text_file, write_atomic};

struct Item {
    /// Place in the pack.
    place: usize,
    name: String,
    scene: Scene,
}

/// The scenes of a pack. Those that cannot be read are reported.
fn read_scenes(pack: &ScenePck, filter: Option<&str>) -> Result<Vec<Item>, String> {
    let filter = filter.map(str::to_lowercase);
    let mut items = Vec::new();
    for (place, name) in pack.names().iter().enumerate() {
        if (filter.as_ref()).is_some_and(|f| !name.to_lowercase().contains(f)) {
            continue;
        }
        let data = pack.scene(place).map_err(|e| e.to_string());
        match data.and_then(|data| Scene::parse(&data).map_err(|e| e.to_string())) {
            Ok(scene) => items.push(Item {
                place,
                name: name.clone(),
                scene,
            }),
            Err(e) => eprintln!("warning: skipped {name}: {e}"),
        }
    }
    if items.is_empty() {
        return Err("no scenes to read".to_owned());
    }
    Ok(items)
}

/// The numbers of the voices in `koe/z*.ovk`, next to the pack. Archives that
/// cannot be read are left out.
fn read_voices(folder: &Path) -> HashMap<i32, HashSet<i32>> {
    let Ok(Some(koe)) = find(folder, "koe") else {
        return HashMap::new();
    };
    let head = |path: &Path| {
        let mut file = File::open(path).ok()?;
        let mut head = vec![0; 4];
        file.read_exact(&mut head).ok()?;
        let count = u32::from_le_bytes([head[0], head[1], head[2], head[3]]);
        file.take(u64::from(count) * 16)
            .read_to_end(&mut head)
            .ok()?;
        ovk::read(&head).ok()
    };
    let archives = files_in(&koe).unwrap_or_default().into_iter();
    archives
        .filter_map(|(name, path)| {
            let name = name.to_lowercase();
            let number = name.strip_prefix('z')?.strip_suffix(".ovk")?.parse().ok()?;
            let voices = head(&path)?.into_iter();
            let numbers = voices.filter_map(|voice| i32::try_from(voice.id).ok());
            Some((number, numbers.collect()))
        })
        .collect()
}

/// A listing of every scene, `<output>/<name>.txt`.
pub fn disasm(source: &Path, output: &Path, filter: Option<&str>) -> Result<(), String> {
    let (path, pack) = open(source)?;
    let items = read_scenes(&pack, filter).map_err(|e| format!("{}: {e}", path.display()))?;
    std::fs::create_dir_all(output).map_err(|e| format!("{}: {e}", output.display()))?;
    for item in &items {
        let file = output.join(text_file(&item.name, "txt")?);
        write_atomic(&file, item.scene.listing().as_bytes())?;
    }
    println!("listed {} scenes in {}", items.len(), output.display());
    Ok(())
}

/// The pack, its scenes and their texts.
struct Texts {
    pack: ScenePck,
    items: Vec<(Item, Vec<TextEntry>)>,
}

fn read_texts(source: &Path) -> Result<Texts, String> {
    let (path, pack) = open(source)?;
    let items = read_scenes(&pack, None).map_err(|e| format!("{}: {e}", path.display()))?;
    let game = Game {
        scenes: pack.names().iter().cloned().collect(),
        voices: read_voices(path.parent().unwrap_or(Path::new("."))),
    };
    let items = items.into_iter();
    let items = items.map(|item| {
        let entries = text::entries(&item.scene, &game);
        (item, entries)
    });
    Ok(Texts {
        items: items.collect(),
        pack,
    })
}

/// One PO file per scene with text. With `txt`, a folder of the Python
/// tool's text files, those are filled in as translations.
pub fn text_export(
    source: &TextSource,
    txt: Option<&Path>,
    output: &TextOutput,
) -> Result<(), String> {
    let charmap = read_charmap(source.charmap.as_deref())?;
    let texts = read_texts(&source.source)?;
    let reference: HashMap<String, Scene> = match &output.reference {
        Some(path) => {
            let (path, pack) = open(path)?;
            let items = read_scenes(&pack, None).map_err(|e| format!("{}: {e}", path.display()))?;
            (items.into_iter())
                .map(|item| (item.name, item.scene))
                .collect()
        }
        None => HashMap::new(),
    };
    let (mut files, mut lines, mut imported) = (0, 0, 0);
    let mut catalogs = Vec::new();
    for (Item { name, scene, .. }, entries) in &texts.items {
        let mut catalog = text::export(name, entries, &output.lang, charmap.as_ref());
        if let Some(reference) = reference.get(name) {
            if let Err(e) = text::add_reference(&mut catalog, scene, reference) {
                eprintln!("warning: {name}: {e}");
            }
        }
        if let Some(txt) = txt {
            let path = txt.join(text_file(name, "txt")?);
            if path.is_file() {
                let (read, mut warnings) = text::read_txt(&read_text(&path)?);
                files += 1;
                lines += read.len();
                let charmap = charmap.as_ref();
                warnings.extend(text::fill_from_txt(
                    &mut catalog,
                    scene,
                    entries,
                    read,
                    charmap,
                ));
                for warning in warnings {
                    eprintln!("warning: {}: {warning}", path.display());
                }
                let translated = catalog.messages.iter().filter(|m| m.is_translated());
                imported += translated.count();
            }
        }
        catalogs.push((output.output.join(text_file(name, "po")?), catalog));
    }
    if let Some(txt) = txt.filter(|_| files == 0) {
        return Err(format!("{}: no text files of these scenes", txt.display()));
    }
    crate::write_catalogs(&output.output, catalogs, output.force)?;
    if txt.is_some() {
        println!(
            "{files} text files, {lines} lines read, {imported} texts differ from the game and were imported"
        );
    }
    Ok(())
}

/// The scenes that the translation in `dir` changes, by their place in the
/// pack, after reporting its problems and progress; and how many problems.
fn translate(
    texts: &Texts,
    source: &TextSource,
    dir: &Path,
) -> Result<(BTreeMap<usize, Vec<u8>>, usize), String> {
    let charmap = read_charmap(source.charmap.as_deref())?;
    let (translation, mut issues) =
        Translation::load_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let names = texts.items.iter().map(|(item, _)| item.name.as_str());
    issues.extend(translation.unknown_members(names));
    let mut total = Progress::default();
    let mut changed = BTreeMap::new();
    for (item, entries) in &texts.items {
        let applied = translation.apply(&item.name, &item.scene, entries, charmap.as_ref());
        let progress = &applied.progress;
        progress::script(&item.name, progress.translated, progress.total);
        total += applied.progress;
        issues.extend(applied.issues);
        if applied.scene != item.scene {
            changed.insert(item.place, applied.scene.as_bytes().to_vec());
        }
    }
    progress::problems(&issues);
    println!(
        "translated {} of {} texts ({}%) in {} scenes, {} with mapped characters",
        total.translated,
        total.total,
        percent(total.translated, total.total),
        changed.len(),
        total.replaced
    );
    Ok((changed, issues.len()))
}

pub fn text_check(source: &TextSource, dir: &Path) -> Result<(), String> {
    match translate(&read_texts(&source.source)?, source, dir)?.1 {
        0 => Ok(()),
        issues => Err(format!("{issues} problems found")),
    }
}

pub fn text_apply(source: &TextSource, dir: &Path, output: &Path) -> Result<(), String> {
    let texts = read_texts(&source.source)?;
    let (changed, issues) = translate(&texts, source, dir)?;
    if issues > 0 {
        println!("{issues} problems (see above)");
    }
    if changed.is_empty() {
        println!("no text changed: nothing was written");
        return Ok(());
    }
    let mut pack = Vec::new();
    (texts.pack.write(&mut pack, &changed)).map_err(|e| format!("{}: {e}", output.display()))?;
    write_atomic(output, &pack)?;
    println!("wrote {}", output.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use visualarts_siglus::crypto::{SCENE_TABLE, xor};
    use visualarts_siglus::lz;

    use super::*;

    fn pair(out: &mut Vec<u8>, a: usize, b: usize) {
        out.extend((a as u32).to_le_bytes());
        out.extend((b as u32).to_le_bytes());
    }

    /// A scene that shows `texts`, the first with a voice.
    fn scene(texts: &[&str]) -> Vec<u8> {
        let mut code = vec![2];
        pair(&mut code, 10, 100_007);
        let (mut index, mut pool) = (Vec::new(), Vec::new());
        for (n, text) in texts.iter().enumerate() {
            code.push(2);
            pair(&mut code, 20, n);
            code.push(0x31);
            code.extend((n as u32).to_le_bytes());
            pair(&mut index, pool.len() / 2, text.encode_utf16().count());
            let key = (28807 * n) as u16;
            pool.extend(text.encode_utf16().flat_map(|u| (u ^ key).to_le_bytes()));
        }
        let mut out = 0x84u32.to_le_bytes().to_vec();
        pair(&mut out, 0x84, code.len());
        pair(&mut out, 0x84 + code.len(), texts.len());
        pair(&mut out, 0x84 + code.len() + index.len(), texts.len());
        out.resize(0x84, 0);
        [out, code, index, pool].concat()
    }

    fn pack(scenes: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let (mut index, mut names, mut info, mut data) = (vec![], vec![], vec![], vec![]);
        for (name, scene) in scenes {
            pair(&mut index, names.len() / 2, name.encode_utf16().count());
            names.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
            let mut scene = lz::store(scene).unwrap();
            xor(&mut scene, &SCENE_TABLE);
            pair(&mut info, data.len(), scene.len());
            data.extend(scene);
        }
        let mut out = 92u32.to_le_bytes().to_vec();
        for _ in 0..6 {
            pair(&mut out, 92, 0);
        }
        let mut start = 92;
        for table in [&index, &names, &info, &data] {
            pair(&mut out, start, scenes.len());
            start += table.len();
        }
        pair(&mut out, 0, 0);
        [out, index, names, info, data].concat()
    }

    fn strings(path: &Path, place: usize) -> Vec<String> {
        let (_, pack) = open(path).unwrap();
        let scene = Scene::parse(&pack.scene(place).unwrap()).unwrap();
        (0..scene.string_count())
            .filter_map(|n| scene.string(n))
            .collect()
    }

    #[test]
    fn a_translation_goes_into_the_pack() {
        let folder =
            std::env::temp_dir().join(format!("vntools-siglus-text-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(folder.join("koe")).unwrap();
        fs::create_dir_all(folder.join("txt")).unwrap();
        let file = |name: &str| folder.join(name);
        let scenes = [("a", scene(&["one", "two"])), ("共通", scene(&["three"]))];
        fs::write(file("Scene.pck"), pack(&scenes)).unwrap();
        let other = pack(&[("a", scene(&["uno", "two"])), ("共通", scene(&[]))]);
        fs::write(file("other.pck"), other).unwrap();
        let mut voices = 1u32.to_le_bytes().to_vec();
        pair(&mut voices, 0, 20);
        pair(&mut voices, 7, 0);
        fs::write(file("koe/z0001.ovk"), voices).unwrap();
        fs::write(file("txt/a.txt"), "00000|one\n00001|dos\n").unwrap();

        let source = |path: PathBuf| TextSource {
            source: path,
            charmap: None,
        };
        let po = file("po");
        let output = TextOutput {
            output: po.clone(),
            lang: "es".to_owned(),
            reference: Some(file("other.pck")),
            force: false,
        };
        text_export(&source(folder.clone()), Some(&file("txt")), &output).unwrap();
        let written = fs::read_to_string(po.join("a.po")).unwrap();
        assert!(written.contains("reference: uno") && !written.contains("reference: two"));
        assert!(written.contains("voice: z0001_00007") && written.contains("\"dos\""));
        assert!(po.join("共通.po").is_file());
        assert!(text_export(&source(folder.clone()), None, &output).is_err());
        text_check(&source(folder.clone()), &po).unwrap();

        text_apply(&source(folder.clone()), &po, &file("new.pck")).unwrap();
        assert_eq!(strings(&file("new.pck"), 0), ["one", "dos"]);
        assert_eq!(strings(&file("new.pck"), 1), ["three"]);
        // Translated already: the original is not what it was.
        assert!(text_check(&source(file("new.pck")), &po).is_err());

        disasm(&folder, &file("list"), Some("A")).unwrap();
        assert!(file("list/a.txt").is_file() && !file("list/共通.txt").exists());
        fs::remove_dir_all(&folder).unwrap();
    }
}
