//! The files that games have beside their packs: patches, movies, scripts
//! and extras.

use std::fs;
use std::path::{Path, PathBuf};

use vntools_cli::pictures::{Engine, Picture};
use vntools_cli::views;

use super::engines::text;
use super::older::frames;
use super::{Category, Frame, Member, Pack, View, extension, file_name, files_with, find_in};

/// Loose files have no name of their own; a file with several scripts does.
pub struct Found {
    pub name: Option<String>,
    pub path: PathBuf,
    pub pack: Result<Box<dyn Pack>, String>,
}

type Show = fn(&str, Vec<u8>) -> Result<View, String>;

struct File {
    name: String,
    path: PathBuf,
    category: Category,
    view: Show,
}

struct Folder(Vec<File>);

impl Pack for Folder {
    fn members(&mut self) -> Result<Vec<Member>, String> {
        let members = self.0.iter().map(|file| Member {
            name: file.name.clone(),
            size: fs::metadata(&file.path).map_or(0, |data| data.len()),
            category: file.category,
        });
        Ok(members.collect())
    }

    fn read(&mut self, index: usize) -> Result<Vec<u8>, String> {
        let file = self.0.get(index).ok_or("no such file")?;
        fs::read(&file.path).map_err(text)
    }

    fn view(&mut self, index: usize, name: &str) -> Result<View, String> {
        let data = self.read(index)?;
        (self.0[index].view)(name, data)
    }
}

fn folder(root: &Path, mut files: Vec<File>) -> Vec<Found> {
    if files.is_empty() {
        return Vec::new();
    }
    files.sort_by_cached_key(|file| file.name.to_lowercase());
    vec![Found {
        name: None,
        path: root.to_owned(),
        pack: Ok(Box::new(Folder(files))),
    }]
}

/// The files in `path` and its folders for which `kind` gives something, but
/// for the packs' and the saves'.
fn below(root: &Path, kind: impl Fn(&str) -> Option<(Category, Show)>) -> Vec<File> {
    let mut files = Vec::new();
    let mut pending = vec![(String::new(), root.to_owned(), 0)];
    while let Some((prefix, path, depth)) = pending.pop() {
        for item in fs::read_dir(path).into_iter().flatten().flatten() {
            let path = item.path();
            let own = file_name(&path);
            let name = format!("{prefix}{own}");
            // Without following links, which may go round.
            if item.file_type().is_ok_and(|kind| kind.is_dir()) {
                let is_other = ["pack", "save", "savedata"]
                    .iter()
                    .any(|other| own.eq_ignore_ascii_case(other));
                if depth < 4 && !is_other {
                    pending.push((name + "/", path, depth + 1));
                }
            } else if let Some((category, view)) = kind(&name) {
                files.push(File {
                    name,
                    path,
                    category,
                    view,
                });
            }
        }
    }
    files
}

/// The game's folder, when what was opened is the one with its packs.
fn above(path: &Path) -> &Path {
    match path.parent() {
        Some(parent) if file_name(path).eq_ignore_ascii_case("pack") => parent,
        _ => path,
    }
}

fn movie(name: &str) -> Option<(Category, Show)> {
    (Category::of_name(name) == Category::Movie).then_some((Category::Movie, View::of_file as Show))
}

pub fn none(_: &Path) -> Vec<Found> {
    Vec::new()
}

/// Of games with nothing more than movies.
pub fn movies(path: &Path) -> Vec<Found> {
    let root = above(path);
    folder(root, below(root, movie))
}

/// The extras of Pure Mail and Pleasure Box.
pub fn adv2(path: &Path) -> Vec<Found> {
    let root = above(path);
    let files = below(root, |name| match extension(name).as_str() {
        "lz" => Some((Category::Picture, lz as Show)),
        "pmc" => Some((Category::Picture, pmc as Show)),
        _ => match Category::of_name(name) {
            Category::Other => None,
            category => Some((category, View::of_file as Show)),
        },
    });
    folder(root, files)
}

fn lz(_: &str, data: Vec<u8>) -> Result<View, String> {
    let (header, data) = overflow_adv2::lzfile::read(&data).map_err(text)?;
    let mut view = if Engine::Adv2.is_picture(&header.name) {
        View::pictures(frames(Engine::Adv2.decode(&header.name, &data)?))
    } else {
        View::of_file(&header.name, data)?
    };
    view.notes.push(header.name);
    Ok(view)
}

fn pmc(_: &str, data: Vec<u8>) -> Result<View, String> {
    let character = overflow_adv2::pmc::Character::read(&data).map_err(text)?;
    let mut view = View::pictures(frames(vec![Picture::from(character.picture)]));
    view.notes.push(character.name);
    Ok(view)
}

/// The files of a patch, which the game takes before the packs.
pub fn bgi(path: &Path) -> Vec<Found> {
    use buriko_bgi::Kind;
    let Ok(found) = views::bgi_loose_files(path) else {
        return Vec::new();
    };
    let files = found.into_iter().map(|(name, path, kind)| File {
        name,
        path,
        category: super::engines::bgi_category(kind),
        view: |name, data| {
            let data = buriko_bgi::unpack(&data).map_err(text)?.into_owned();
            match Kind::detect(data.get(..32).unwrap_or(&data)) {
                Kind::OpenType | Kind::TrueType => Ok(View::default()),
                _ => super::engines::bgi_view(name, data),
            }
        },
    });
    folder(path, files.collect())
}

pub fn cs2(path: &Path) -> Vec<Found> {
    let files = files_with(path, "hg3").into_iter();
    let files = files.map(|(name, path)| File {
        name,
        path,
        category: Category::Picture,
        view: super::engines::cs2_view,
    });
    folder(path, files.collect())
}

/// The script, and the movies.
pub fn fvp(path: &Path) -> Vec<Found> {
    let mut files: Vec<File> = (files_with(path, "hcb").into_iter())
        .map(|(name, path)| File {
            name,
            path,
            category: Category::Script,
            view: |_, data| Ok(View::text(views::hcb_listing(&data)?)),
        })
        .collect();
    files.extend(below(path, movie));
    folder(path, files)
}

/// `TITLE.DAT` is a movie.
pub fn tcd3(path: &Path) -> Vec<Found> {
    let title = find_in(path, "TITLE.DAT").map(|path| File {
        name: file_name(&path),
        path,
        category: Category::Movie,
        view: View::of_file,
    });
    folder(path, title.into_iter().collect())
}

struct Scripts(Vec<(String, yeti_regista::script::Script)>);

impl Pack for Scripts {
    fn members(&mut self) -> Result<Vec<Member>, String> {
        let members = self.0.iter().map(|(name, script)| Member {
            name: name.clone(),
            size: script.data().len() as u64,
            category: Category::Script,
        });
        Ok(members.collect())
    }

    fn read(&mut self, index: usize) -> Result<Vec<u8>, String> {
        let (_, script) = self.0.get(index).ok_or("no such script")?;
        Ok(script.data().to_vec())
    }

    fn view(&mut self, index: usize, _name: &str) -> Result<View, String> {
        let (_, script) = self.0.get(index).ok_or("no such script")?;
        Ok(View::text(script.listing()))
    }
}

/// The scripts of `sn.bin`, the font and the movies.
pub fn yeti(path: &Path) -> Vec<Found> {
    let data = find_in(path, "data").filter(|data| data.is_dir());
    let root = data.as_deref().unwrap_or(path);
    let mut found = Vec::new();
    if let Some(path) = find_in(root, "sn.bin") {
        found.push(Found {
            name: Some(file_name(&path)),
            pack: views::yeti_scripts(&path).map(|all| Box::new(Scripts(all)) as Box<dyn Pack>),
            path,
        });
    }
    let files = below(root, |name| match extension(name).as_str() {
        "xtx" => Some((Category::Picture, xtx as Show)),
        _ => movie(name),
    });
    found.extend(folder(root, files));
    found
}

fn xtx(_: &str, data: Vec<u8>) -> Result<View, String> {
    let p = yeti_regista::xtx::decode(&data).map_err(text)?;
    let frame = Frame::new(String::new(), p.width, p.height, 4, p.pixels);
    Ok(View::pictures(vec![frame]))
}
