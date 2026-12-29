//! The scripts: `disasm` and `text`.

use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use buriko_bgi::text::{self, Progress, Translation};
use buriko_bgi::{HEAD_SIZE, Kind, Script, dsc, is_packed, unpack, unpack_head};

use super::files::{Member, Source, write_pack};
use super::{Pack, TextOutput, TextSource, matches, open};
use crate::adv2::percent;
use crate::{progress, read_charmap, read_file, read_text, text_file, write_atomic};

struct Item {
    /// Place in the pack.
    place: usize,
    name: String,
    /// Whether it is stored compressed.
    packed: bool,
    script: Script,
}

/// The scripts of a pack, or a single one taken out of it.
struct Scripts {
    pack: Option<Pack>,
    items: Vec<Item>,
}

fn parse(data: &[u8]) -> Result<Script, String> {
    let data = unpack(data).map_err(|e| e.to_string())?;
    Script::parse(&data).map_err(|e| e.to_string())
}

/// `filter` only applies to packs.
fn read_scripts(path: &Path, filter: Option<&str>) -> Result<Scripts, String> {
    let mut head = Vec::new();
    File::open(path)
        .and_then(|file| file.take(HEAD_SIZE as u64).read_to_end(&mut head))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let is_script = |stored: &[u8]| {
        unpack_head(stored, 32).is_ok_and(|head| Kind::detect(&head) == Kind::Script)
    };
    if is_script(&head) {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let script = parse(&read_file(path)?).map_err(|e| format!("{}: {e}", path.display()))?;
        return Ok(Scripts {
            pack: None,
            items: vec![Item {
                place: 0,
                name: name.into_owned(),
                packed: is_packed(&head),
                script,
            }],
        });
    }
    let mut pack = open(path)?;
    let mut items = Vec::new();
    for (place, entry) in pack.entries().to_vec().iter().enumerate() {
        if !matches(&entry.name, filter) {
            continue;
        }
        let error = |e: &dyn std::fmt::Display| format!("{}: {e}", entry.name);
        let head = pack.read_head(entry, HEAD_SIZE).map_err(|e| error(&e))?;
        if !is_script(&head) {
            continue;
        }
        let stored = pack.read_stored(entry).map_err(|e| error(&e))?;
        match parse(&stored) {
            Ok(script) => items.push(Item {
                place,
                name: entry.name.clone(),
                packed: is_packed(&stored),
                script,
            }),
            Err(e) => eprintln!("warning: skipped {}: {e}", entry.name),
        }
    }
    if items.is_empty() {
        return Err(format!("{}: no scripts to read", path.display()));
    }
    Ok(Scripts {
        pack: Some(pack),
        items,
    })
}

/// A listing of every script, `<output>/<name>.txt`.
pub fn disasm(source: &Path, output: &Path, filter: Option<&str>) -> Result<(), String> {
    let scripts = read_scripts(source, filter)?.items;
    std::fs::create_dir_all(output).map_err(|e| format!("{}: {e}", output.display()))?;
    for item in &scripts {
        let file = output.join(text_file(&item.name, "txt")?);
        write_atomic(&file, item.script.listing().as_bytes())?;
    }
    println!("listed {} scripts in {}", scripts.len(), output.display());
    Ok(())
}

/// The scripts of another version, by name in lower case: those of a pack,
/// a single one, or the loose files of a folder with the names of `items`.
fn read_reference(path: &Path, items: &[Item]) -> Result<HashMap<String, Script>, String> {
    if !path.is_dir() {
        let scripts = read_scripts(path, None)?.items.into_iter();
        return Ok(scripts
            .map(|item| (item.name.to_lowercase(), item.script))
            .collect());
    }
    let mut scripts = HashMap::new();
    for item in items {
        // Only the names that are safe as files.
        let Some((folders, name)) = crate::safe_member_path(&item.name) else {
            continue;
        };
        let file = path.join(folders.join("/")).join(name);
        if !file.is_file() {
            continue;
        }
        match parse(&read_file(&file)?) {
            Ok(script) => {
                scripts.insert(item.name.to_lowercase(), script);
            }
            Err(e) => eprintln!("warning: {}: {e}; not used", file.display()),
        }
    }
    if scripts.is_empty() {
        return Err(format!("{}: none of these scripts", path.display()));
    }
    Ok(scripts)
}

/// One PO file per script with text. With `txt`, a folder of the Python
/// tool's text files, those are filled in as translations.
pub fn text_export(
    source: &TextSource,
    txt: Option<&Path>,
    output: &TextOutput,
) -> Result<(), String> {
    let charmap = read_charmap(source.charmap.as_deref())?;
    let scripts = read_scripts(&source.source, None)?.items;
    let reference = match &output.reference {
        Some(path) => read_reference(path, &scripts)?,
        None => HashMap::new(),
    };
    let (mut files, mut lines, mut imported) = (0, 0, 0);
    let mut catalogs = Vec::new();
    for Item { name, script, .. } in &scripts {
        let mut catalog = text::export(name, script, &output.lang, charmap.as_ref());
        if let Some(reference) = reference.get(&name.to_lowercase()) {
            if let Err(e) = text::add_reference(&mut catalog, script, reference) {
                eprintln!("warning: {name}: {e}");
            }
        }
        if let Some(txt) = txt {
            let path = txt.join(text_file(name, "txt")?);
            if path.is_file() {
                let (read, mut warnings) = text::read_txt(&read_text(&path)?);
                files += 1;
                lines += read.len();
                let filled = text::fill_from_txt(&mut catalog, script, read, charmap.as_ref());
                warnings.extend(filled);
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
        return Err(format!("{}: no text files of these scripts", txt.display()));
    }
    crate::write_catalogs(&output.output, catalogs, output.force)?;
    if txt.is_some() {
        println!(
            "{files} text files, {lines} lines read, {imported} texts differ from the game and were imported"
        );
    }
    Ok(())
}

/// The scripts that the translation in `dir` changes, by their place in the
/// pack, after reporting its problems and progress; and how many problems.
/// Those stored compressed are compressed again if `pack` is set.
fn translate(
    scripts: &[Item],
    source: &TextSource,
    dir: &Path,
    pack: bool,
) -> Result<(HashMap<usize, Vec<u8>>, usize), String> {
    let charmap = read_charmap(source.charmap.as_deref())?;
    let (translation, mut issues) =
        Translation::load_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    issues.extend(translation.unknown_members(scripts.iter().map(|item| item.name.as_str())));
    let mut total = Progress::default();
    let mut changed = HashMap::new();
    for item in scripts {
        let applied = translation.apply(&item.name, &item.script, charmap.as_ref());
        let progress = &applied.progress;
        progress::script(&item.name, progress.translated, progress.total);
        total += applied.progress;
        issues.extend(applied.issues);
        if applied.script != item.script {
            let data = applied.script.as_bytes();
            let data = if pack && item.packed {
                dsc::pack(data).map_err(|e| format!("{}: {e}", item.name))?
            } else {
                data.to_vec()
            };
            changed.insert(item.place, data);
        }
    }
    progress::problems(&issues);
    println!(
        "translated {} of {} texts ({}%) in {} scripts, {} with mapped characters",
        total.translated,
        total.total,
        percent(total.translated, total.total),
        changed.len(),
        total.replaced
    );
    Ok((changed, issues.len()))
}

pub fn text_check(source: &TextSource, dir: &Path) -> Result<(), String> {
    let scripts = read_scripts(&source.source, None)?.items;
    match translate(&scripts, source, dir, false)?.1 {
        0 => Ok(()),
        issues => Err(format!("{issues} problems found")),
    }
}

pub fn text_apply(source: &TextSource, dir: &Path, output: &Path) -> Result<(), String> {
    let Scripts { pack, items } = read_scripts(&source.source, None)?;
    let (mut changed, issues) = translate(&items, source, dir, true)?;
    if issues > 0 {
        println!("{issues} problems (see above)");
    }
    if changed.is_empty() {
        println!("no text changed: nothing was written");
        return Ok(());
    }
    match pack {
        Some(pack) => {
            let entries = pack.entries().to_vec().into_iter().enumerate();
            let members: Vec<Member> = entries
                .map(|(place, entry)| Member {
                    name: entry.name.clone(),
                    source: match changed.remove(&place) {
                        Some(data) => Source::Data(data),
                        None => Source::Original(entry.clone()),
                    },
                    entry: Some(entry),
                })
                .collect();
            write_pack(Some(pack), &members, output)?;
        }
        None => {
            for data in changed.values() {
                write_atomic(output, data)?;
            }
        }
    }
    println!("wrote {}", output.display());
    Ok(())
}

/// Writes the scripts that change as loose files, not compressed, as the
/// patches made for the game have them. Without `force`, nothing is written
/// if one of them exists.
pub fn text_apply_loose(
    source: &TextSource,
    dir: &Path,
    output: &Path,
    force: bool,
) -> Result<(), String> {
    let items = read_scripts(&source.source, None)?.items;
    let (changed, issues) = translate(&items, source, dir, false)?;
    if issues > 0 {
        println!("{issues} problems (see above)");
    }
    if changed.is_empty() {
        println!("no text changed: nothing was written");
        return Ok(());
    }
    let mut files = Vec::new();
    for item in &items {
        let Some(data) = changed.get(&item.place) else {
            continue;
        };
        let (folders, name) = crate::safe_member_path(&item.name)
            .ok_or_else(|| format!("{}: not a safe file name", item.name))?;
        let folder = output.join(folders.join("/"));
        files.push((folder.join(name), folder, data));
    }
    let mut existing = files.iter().filter(|(file, ..)| file.exists());
    if let Some((file, ..)) = existing.next().filter(|_| !force) {
        return Err(format!(
            "{} and {} more already exist (--force to overwrite them)",
            file.display(),
            existing.count()
        ));
    }
    for (file, folder, data) in &files {
        std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        write_atomic(file, data)?;
    }
    println!("wrote {} scripts in {}", files.len(), output.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use buriko_bgi::{ArcWriter, NewMember, Version};

    use super::*;

    /// A script that shows `texts`.
    fn script(texts: &[&str]) -> Vec<u8> {
        let mut data = b"BurikoCompiledScriptVer1.00\0\x04\0\0\0".to_vec();
        let mut strings = Vec::new();
        for text in texts {
            let offset = (texts.len() * 12 + strings.len()) as u32;
            for word in [3, offset, 0x140] {
                data.extend(word.to_le_bytes());
            }
            strings.extend(text.bytes().chain([0]));
        }
        data.extend(strings);
        data
    }

    fn shown(script: &Script) -> Vec<String> {
        let entries = text::entries(script).into_iter();
        entries.map(|entry| entry.text).collect()
    }

    #[test]
    fn a_translation_goes_into_the_pack_and_a_single_script() {
        let folder = std::env::temp_dir().join(format!("vntools-bgi-text-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(folder.join("txt")).unwrap();
        fs::create_dir_all(folder.join("other")).unwrap();
        let file = |name: &str| folder.join(name);
        let members = [
            ("a", dsc::pack(&script(&["one", "two"])).unwrap()),
            ("b", script(&["three"])),
            ("c", b"no script".to_vec()),
        ];
        let table = members.each_ref().map(|(name, data)| NewMember {
            name_bytes: name.as_bytes().to_vec(),
            size: data.len() as u32,
            extra: Default::default(),
        });
        let pack = File::create(file("s.arc")).unwrap();
        let mut writer = ArcWriter::new(pack, Version::V1, &table).unwrap();
        for (_, data) in &members {
            writer.write(&data[..]).unwrap();
        }
        writer.finish().unwrap();
        fs::write(file("a"), &members[0].1).unwrap();
        fs::write(file("other/a"), script(&["uno", "two!"])).unwrap();
        fs::write(file("txt/a.txt"), "0000|one\n0001|dos\n").unwrap();

        let source = |name: &str| TextSource {
            source: file(name),
            charmap: None,
        };
        let po = file("po");
        let output = TextOutput {
            output: po.clone(),
            lang: "es".to_owned(),
            reference: Some(file("other")),
            force: false,
        };
        text_export(&source("s.arc"), Some(&file("txt")), &output).unwrap();
        let written = fs::read_to_string(po.join("a.po")).unwrap();
        assert!(written.contains("reference: two!") && written.contains("\"dos\""));
        assert!(po.join("b.po").is_file());
        assert!(text_export(&source("s.arc"), None, &output).is_err());
        text_check(&source("s.arc"), &po).unwrap();

        let loose = file("loose");
        text_apply_loose(&source("s.arc"), &po, &loose, false).unwrap();
        let written = fs::read(loose.join("a")).unwrap();
        assert!(!is_packed(&written));
        assert_eq!(shown(&parse(&written).unwrap()), ["one", "dos"]);
        assert_eq!(fs::read_dir(&loose).unwrap().count(), 1);
        fs::write(loose.join("a"), b"a patch").unwrap();
        assert!(text_apply_loose(&source("s.arc"), &po, &loose, false).is_err());
        assert_eq!(fs::read(loose.join("a")).unwrap(), b"a patch");
        text_apply_loose(&source("s.arc"), &po, &loose, true).unwrap();
        assert_eq!(fs::read(loose.join("a")).unwrap(), written);

        // Over the original.
        text_apply(&source("s.arc"), &po, &file("s.arc")).unwrap();
        let mut pack = open(&file("s.arc")).unwrap();
        let entries = pack.entries().to_vec();
        let stored = pack.read_stored(&entries[0]).unwrap();
        assert!(dsc::is_dsc(&stored));
        assert_eq!(shown(&parse(&stored).unwrap()), ["one", "dos"]);
        for i in [1, 2] {
            assert_eq!(pack.read_stored(&entries[i]).unwrap(), members[i].1);
        }

        fs::remove_file(po.join("b.po")).unwrap();
        text_apply(&source("a"), &po, &file("new")).unwrap();
        assert_eq!(fs::read(file("new")).unwrap(), stored);

        disasm(&file("s.arc"), &file("list"), Some("A")).unwrap();
        assert!(file("list/a.txt").is_file() && !file("list/b.txt").exists());
        drop(pack);
        fs::remove_dir_all(&folder).unwrap();
    }
}
