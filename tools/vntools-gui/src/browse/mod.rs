//! The games as the window shows them: packs, their members, and a view of
//! each member. One module per family of engines implements [`Pack`].

mod engines;
mod loose;
mod older;
mod sound;
mod view;

use std::fs;
use std::path::{Path, PathBuf};

#[cfg(test)]
pub use sound::{Coded, tests::wav as wav_file};
pub use sound::{Head, Track};
pub use view::{Frame, View};

/// Larger members are not read for a preview.
const MAX_VIEW_SIZE: u64 = 256 << 20;

/// What a member is, for the filters of the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Category {
    Picture,
    Sound,
    Movie,
    Script,
    Other,
}

impl Category {
    pub const ALL: [Category; 5] = [
        Category::Picture,
        Category::Sound,
        Category::Movie,
        Category::Script,
        Category::Other,
    ];

    /// From the extension of a name, for the formats that several engines
    /// use as they are.
    fn of_name(name: &str) -> Category {
        match extension(name).as_str() {
            "png" | "bmp" | "jpg" | "jpeg" => Category::Picture,
            "ogg" | "wav" | "mp3" | "hca" => Category::Sound,
            "mpg" | "mpeg" | "wmv" | "avi" | "mp4" | "vob" => Category::Movie,
            _ => Category::Other,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub name: String,
    pub size: u64,
    pub category: Category,
}

/// An open pack, or a folder of loose files that the engine reads.
pub trait Pack: Send {
    fn members(&mut self) -> Result<Vec<Member>, String>;

    /// A member as the pack holds it, without compression or encryption.
    fn read(&mut self, index: usize) -> Result<Vec<u8>, String>;

    /// `name` is the member's.
    fn view(&mut self, index: usize, name: &str) -> Result<View, String> {
        View::of_file(name, self.read(index)?)
    }
}

type Open = fn(&Path) -> Result<Box<dyn Pack>, String>;

struct Engine {
    name: &'static str,
    /// Of its packs, in lower case.
    extension: &'static str,
    open: Open,
    /// The packs of a game folder and how they are called.
    find: fn(&Path) -> Vec<(String, PathBuf)>,
    /// What the game has beside its packs.
    loose: fn(&Path) -> Vec<loose::Found>,
}

pub struct OpenPack {
    pub name: String,
    pub path: PathBuf,
    pub members: Vec<Member>,
    /// Not a pack: files of the game folder, which the tasks do not take.
    pub is_loose: bool,
    reader: Box<dyn Pack>,
}

pub struct Game {
    pub engine: &'static str,
    pub packs: Vec<OpenPack>,
    /// Packs that could not be read, and why.
    pub warnings: Vec<String>,
}

/// The names of the engines that can be opened.
pub fn engine_names() -> impl Iterator<Item = &'static str> {
    engines::ALL.iter().map(|engine| engine.name)
}

impl Game {
    /// Opens a game folder or one pack. The engine is the one that can read
    /// the most packs, since several share an extension.
    pub fn open(path: &Path) -> Result<Game, String> {
        let is_file = path.is_file();
        if !is_file {
            // Tells a folder that is not there from one without games.
            fs::read_dir(path).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        let mut best: Option<Game> = None;
        let mut failure = None;
        for engine in engines::ALL {
            let found = if !is_file {
                (engine.find)(path)
            } else if extension(&path.to_string_lossy()) == engine.extension {
                vec![(file_name(path), path.to_owned())]
            } else {
                continue;
            };
            let mut game = Game {
                engine: engine.name,
                packs: Vec::new(),
                warnings: Vec::new(),
            };
            for (name, path) in found {
                let opened = (engine.open)(&path).and_then(|mut reader| {
                    let members = reader.members()?;
                    Ok((reader, members))
                });
                match opened {
                    Ok((reader, members)) => game.packs.push(OpenPack {
                        name,
                        path,
                        members,
                        is_loose: false,
                        reader,
                    }),
                    Err(e) => game.warnings.push(format!("{name}: {e}")),
                }
            }
            if game.packs.is_empty() {
                failure = failure.or(game.warnings.into_iter().next());
            } else if (best.as_ref()).is_none_or(|best| best.packs.len() < game.packs.len()) {
                best = Some(game);
            }
        }
        let mut game = best.ok_or_else(|| match failure {
            Some(failure) => failure,
            None => format!("{}: no packs of a known engine", path.display()),
        })?;
        if !is_file {
            game.add_loose(path);
        }
        Ok(game)
    }

    /// What the game has beside its packs, after them. The files without a
    /// pack have no name, for the window to give them one.
    fn add_loose(&mut self, path: &Path) {
        let engine = engines::ALL.iter().find(|e| e.name == self.engine);
        for found in engine.into_iter().flat_map(|e| (e.loose)(path)) {
            let name = found.name.unwrap_or_default();
            let opened = found.pack.and_then(|mut reader| {
                let members = reader.members()?;
                Ok((reader, members))
            });
            match opened {
                Ok((reader, members)) => self.packs.push(OpenPack {
                    name,
                    path: found.path,
                    members,
                    is_loose: true,
                    reader,
                }),
                Err(e) => self.warnings.push(format!("{name}: {e}")),
            }
        }
    }

    pub fn view(&mut self, pack: usize, member: usize) -> Result<View, String> {
        let pack = self.packs.get_mut(pack).ok_or("no such pack")?;
        let found = pack.members.get(member).ok_or("no such member")?;
        if found.category == Category::Movie {
            // Only its size is told, without reading it.
            return Ok(View::default());
        }
        if found.size > MAX_VIEW_SIZE {
            return Err("too large for a preview".to_owned());
        }
        pack.reader.view(member, &found.name)
    }
}

fn file_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

/// The extension of a name, in lower case.
fn extension(name: &str) -> String {
    let file = name.rsplit(['/', '\\']).next().unwrap_or(name);
    file.rsplit_once('.')
        .map_or_else(String::new, |(_, e)| e.to_lowercase())
}

/// The files of `folder` with an extension, by name.
fn files_with(folder: &Path, wanted: &str) -> Vec<(String, PathBuf)> {
    let Ok(read) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut files: Vec<_> = read
        .filter_map(|item| Some(item.ok()?.path()))
        .filter(|path| path.is_file())
        .map(|path| (file_name(&path), path))
        .filter(|(name, _)| extension(name) == wanted)
        .collect();
    files.sort_by_cached_key(|(name, _)| name.to_lowercase());
    files
}

/// What `folder` has under a name, in any case.
fn find_in(folder: &Path, name: &str) -> Option<PathBuf> {
    let items = fs::read_dir(folder).ok()?;
    items
        .filter_map(|item| Some(item.ok()?.path()))
        .find(|path| file_name(path).eq_ignore_ascii_case(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extensions_come_from_the_file() {
        assert_eq!(extension("a.b/C.PNG"), "png");
        assert_eq!(extension("a.b/C"), "");
        assert_eq!(extension("a.b\\C"), "");
    }

    #[test]
    fn folders_without_games_are_told() {
        let folder = std::env::temp_dir().join(format!("vntools-gui-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let empty = Game::open(&folder).err().unwrap();
        // Not a pack, in spite of its name.
        fs::write(folder.join("a.pac"), b"nothing").unwrap();
        let broken = Game::open(&folder).err().unwrap();
        fs::remove_dir_all(&folder).unwrap();
        assert!(empty.contains("no packs"), "{empty}");
        assert!(broken.starts_with("a.pac: "), "{broken}");
        assert!(Game::open(&folder).is_err());
    }

    /// Opens a game and views some members of every category of each pack.
    /// Skipped without the variable of the game's folder.
    fn walk(variable: &str, engine: &str) {
        let Some(folder) = std::env::var_os(variable) else {
            return;
        };
        let mut game = Game::open(Path::new(&folder)).unwrap();
        assert_eq!(game.engine, engine);
        for pack in &game.packs {
            println!("{:?}: {} files", pack.name, pack.members.len());
            // A pack alone is of the same engine.
            if !pack.is_loose && pack.path.is_file() {
                assert_eq!(Game::open(&pack.path).unwrap().engine, engine);
            }
        }
        assert!(game.warnings.is_empty(), "{:?}", game.warnings);
        let (mut pictures, mut texts, mut failures) = (0, 0, Vec::new());
        for pack in 0..game.packs.len() {
            for category in Category::ALL {
                let members = &game.packs[pack].members;
                let wanted: Vec<usize> = (0..members.len())
                    .filter(|&i| members[i].category == category)
                    .collect();
                // Spread over the pack.
                for &member in wanted.iter().step_by((wanted.len() / 4).max(1)) {
                    let name = game.packs[pack].members[member].name.clone();
                    match game.view(pack, member) {
                        Ok(view) => {
                            for frame in &view.frames {
                                let size = frame.width as usize * frame.height as usize * 4;
                                assert_eq!(frame.rgba.len(), size, "{name}");
                            }
                            pictures += usize::from(!view.frames.is_empty());
                            texts += usize::from(view.text.is_some());
                        }
                        Err(e) => failures.push(format!("{name}: {e}")),
                    }
                }
            }
        }
        println!("{engine}: {pictures} pictures, {texts} texts, failures: {failures:#?}");
        assert!(pictures > 0 || engine.starts_with("FS"));
        assert!(texts > 0);
        assert!(failures.is_empty());
    }

    /// The members of a game that `wanted` takes, each with its view. None
    /// without the variable of the game's folder.
    fn views_of(variable: &str, wanted: impl Fn(&Member) -> bool) -> Option<Vec<(String, View)>> {
        let folder = std::env::var_os(variable)?;
        let mut game = Game::open(Path::new(&folder)).unwrap();
        let mut found = Vec::new();
        for (i, pack) in game.packs.iter().enumerate() {
            let members = pack.members.iter().enumerate();
            found.extend((members.filter(|(_, m)| wanted(m))).map(|(j, m)| (i, j, m.name.clone())));
        }
        let views = found.into_iter().map(|(pack, member, name)| {
            let view = game.view(pack, member);
            let view = view.unwrap_or_else(|e| panic!("{name}: {e}"));
            (name, view)
        });
        Some(views.collect())
    }

    #[test]
    fn layers_krkr_sprites() {
        // The tables of the smallest size, and the largest of a character.
        let is_table = |m: &Member| {
            let is_wanted = m.name.ends_with("_1.txt") || m.name.ends_with("静流a_9.txt");
            m.category == Category::Picture && is_wanted
        };
        let Some(views) = views_of("KRKR_GAME_DIR", is_table) else {
            return;
        };
        let mut sprites = 0;
        for (name, view) in &views {
            let is_large = name.ends_with("_9.txt");
            assert_eq!(view.notes.len(), usize::from(is_large), "{name}");
            assert!(!view.frames.is_empty(), "{name}");
            let is_drawn = |f: &Frame| f.rgba.iter().any(|&v| v != 0);
            assert!(view.frames.iter().all(is_drawn), "{name}");
            sprites += if is_large { 0 } else { view.frames.len() };
        }
        // As many as `vntools krkr extract` composes.
        assert_eq!(sprites, 142);
    }

    #[test]
    fn layers_krkr_data() {
        let is_data = |m: &Member| extension(&m.name) == "psb";
        let Some(views) = views_of("KRKR_GAME_DIR", is_data) else {
            return;
        };
        assert!(!views.is_empty());
        for (name, view) in views {
            assert!(view.text.unwrap().starts_with('{'), "{name}");
        }
    }

    #[test]
    fn layers_siglus_faces() {
        let is_base = |m: &Member| {
            let name = m.name.to_lowercase();
            let is_sprite = name.starts_with("bs_") && name.ends_with("_04b.g00");
            // The faces of these are in a file of another size.
            let is_moved = name == "bu_rk30_01b.g00" || name.ends_with("_sr20_50b.g00");
            is_sprite || is_moved || name.starts_with("cg_mr11_base")
        };
        let Some(views) = views_of("SIGLUS_GAME_DIR", is_base) else {
            return;
        };
        assert!(!views.is_empty());
        for (name, view) in views {
            assert!(view.notes.is_empty(), "{name}: {:?}", view.notes);
            assert!(view.frames[0].label.starts_with('+'), "{name}");
            assert_ne!(view.frames[0].rgba, view.frames[1].rgba, "{name}");
        }
    }

    #[test]
    fn parts_of_nexas_pictures_come_on_their_base() {
        // A part, its base, and one whose base the English patch replaces.
        let names = ["HG040140.bmp", "HG040121.bmp", "HG010601.bmp"];
        let is_wanted = |m: &Member| names.contains(&m.name.as_str());
        let Some(views) = views_of("NEXAS_GAME_DIR", is_wanted) else {
            return;
        };
        // Update4 has HG040140 and HG010601 too.
        assert_eq!(views.len(), 5);
        for (name, view) in views {
            assert!(view.notes.is_empty(), "{name}: {:?}", view.notes);
            if name == "HG040121.bmp" {
                assert_eq!(view.frames.len(), 1);
                continue;
            }
            assert_eq!(view.frames.len(), 2, "{name}");
            let (whole, part) = (&view.frames[0], &view.frames[1]);
            assert!(whole.label.starts_with("+ HG0"), "{name}");
            assert_eq!((whole.width, whole.height), (800, 600), "{name}");
            assert!(part.width < 800 && part.label.is_empty(), "{name}");
        }
    }

    #[test]
    fn faces_of_nexas_sprites_come_on_their_body() {
        let (body, face) = ("S01_MOMO_0_00A_00_00_N.png", "S01_MOMO_0_00A_00_01_N.png");
        let is_wanted = |m: &Member| m.name == body || m.name == face;
        let Some(views) = views_of("NEXAS_GAME_DIR", is_wanted) else {
            return;
        };
        assert_eq!(views.len(), 2);
        for (name, view) in views {
            assert!(view.notes.is_empty(), "{name}: {:?}", view.notes);
            if name == body {
                assert_eq!(view.frames.len(), 1);
                continue;
            }
            assert_eq!(view.frames.len(), 2);
            let (whole, alone) = (&view.frames[0], &view.frames[1]);
            assert_eq!(whole.label, format!("+ {body}"));
            assert!(whole.width > alone.width && whole.height > alone.height);
        }
    }

    /// Decodes some sounds of every pack: each has to have as many samples as
    /// it says. Skipped without the variable of the game's folder.
    fn listen(variable: &str) {
        let Some(folder) = std::env::var_os(variable) else {
            return;
        };
        let mut game = Game::open(Path::new(&folder)).unwrap();
        let (mut decoded, mut heard, mut failures) = (0, 0, Vec::new());
        for pack in 0..game.packs.len() {
            let members = &game.packs[pack].members;
            let sounds = (0..members.len()).filter(|&i| members[i].category == Category::Sound);
            let sounds: Vec<usize> = sounds.collect();
            for &member in sounds.iter().step_by((sounds.len() / 8).max(1)) {
                let name = game.packs[pack].members[member].name.clone();
                let view = game.view(pack, member).unwrap();
                if view.tracks.is_empty() {
                    // Only MIDI music has nothing to play.
                    assert!(view.notes[0].starts_with("MIDI"), "{name}: {view:?}");
                }
                for track in view.tracks.iter().take(4) {
                    let (mut count, mut is_heard) = (0, false);
                    let result = track.decode(&mut |samples| {
                        count += samples.len();
                        is_heard |= samples.iter().any(|&v| v != 0);
                        true
                    });
                    let frames = count / usize::from(track.head.channels);
                    let is_whole = track.head.frames == 0 || track.head.frames == frames;
                    if result.is_err() || !is_whole {
                        failures.push(format!("{name}: {track:?} {frames} {result:?}"));
                    }
                    decoded += 1;
                    // Some are silence.
                    heard += usize::from(is_heard);
                }
            }
        }
        println!("{variable}: {heard} of {decoded} are heard, failures: {failures:#?}");
        assert!(heard * 2 > decoded && failures.is_empty());
    }

    macro_rules! listens {
        ($($name:ident $variable:literal;)*) => {
            $(#[test]
            fn $name() {
                listen($variable);
            })*
        };
    }

    listens! {
        sound_advhd "ADVHD_GAME_DIR";
        sound_bgi "BGI_GAME_DIR";
        sound_cs2 "CS2_GAME_DIR";
        sound_fs "FS_GAME_DIR";
        sound_fvp "FVP_GAME_DIR";
        sound_krkr "KRKR_GAME_DIR";
        sound_nexas "NEXAS_GAME_DIR";
        sound_siglus "SIGLUS_GAME_DIR";
        sound_yeti "YETI_GAME_DIR";
        sound_adv2 "ADV2_GAME_DIR";
        sound_adv3 "ADV3_GAME_DIR";
        sound_lpp "LPP_GAME_DIR";
        sound_mainsystem "MAINSYSTEM_GAME_DIR";
        sound_pbox "PBOX_GAME_DIR";
        sound_summer_radish "SUMMER_RADISH_GAME_DIR";
        sound_tcd3 "TCD3_GAME_DIR";
    }

    macro_rules! walks {
        ($($name:ident $variable:literal $engine:literal;)*) => {
            $(#[test]
            fn $name() {
                walk($variable, $engine);
            })*
        };
    }

    walks! {
        game_advhd "ADVHD_GAME_DIR" "AdvHD";
        game_bgi "BGI_GAME_DIR" "BGI / Ethornell";
        game_cs2 "CS2_GAME_DIR" "CatSystem2";
        game_fs "FS_GAME_DIR" "FS";
        game_fvp "FVP_GAME_DIR" "FVP";
        game_krkr "KRKR_GAME_DIR" "KiriKiri 2";
        game_nexas "NEXAS_GAME_DIR" "NeXAS";
        game_siglus "SIGLUS_GAME_DIR" "SiglusEngine";
        game_yeti "YETI_GAME_DIR" "Yeti / Regista";
        game_adv2 "ADV2_GAME_DIR" "OverflowADV2";
        game_adv3 "ADV3_GAME_DIR" "OverflowADV3";
        game_lpp "LPP_GAME_DIR" "Large PonPon";
        game_mainsystem "MAINSYSTEM_GAME_DIR" "Overflow MainSystem";
        game_pbox "PBOX_GAME_DIR" "OverflowADV2";
        game_summer_radish "SUMMER_RADISH_GAME_DIR" "Overflow MainSystem";
        game_tcd3 "TCD3_GAME_DIR" "TOPCAT TCD3";
    }
}
