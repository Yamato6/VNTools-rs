//! The event pictures that are only a part of another, completed as the game
//! shows them: `Visual.dat` and the members of the packs in the game's order.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use giga_nexas::Entry;
use giga_nexas::dat::Table;
use giga_nexas::pac::LOAD_ORDER;
use giga_nexas::spm::Picture;
use giga_nexas::visual::{self, Partial};

use super::open;
use crate::decode_png_rgba;

const TABLE: &str = "Visual.dat";

/// The packs of a game folder and the parts that `Visual.dat` names.
pub struct Visuals {
    /// By the name of the part, in lower case.
    partials: HashMap<String, Partial>,
    /// Where the game finds each member, by its name in lower case.
    members: HashMap<String, (PathBuf, Entry)>,
}

impl Visuals {
    /// From the packs in the folder of `pack`. `None` if none has the table.
    pub fn beside(pack: &Path) -> Result<Option<Self>, String> {
        let folder = pack.parent().unwrap_or(Path::new("."));
        let mut members: HashMap<String, (PathBuf, Entry)> = HashMap::new();
        for path in packs_in_order(folder)? {
            for entry in open(&path)?.entries() {
                (members.entry(entry.name.to_lowercase()))
                    .or_insert_with(|| (path.clone(), entry.clone()));
            }
        }
        let mut visuals = Visuals {
            partials: HashMap::new(),
            members,
        };
        let Some(data) = visuals.read(TABLE)? else {
            return Ok(None);
        };
        let table = Table::parse(&data).map_err(|e| format!("{TABLE}: {e}"))?;
        let partials = visual::partials(&table).map_err(|e| e.to_string())?;
        visuals.partials = (partials.into_iter())
            .map(|p| (p.name.to_lowercase(), p))
            .collect();
        Ok(Some(visuals))
    }

    /// What `name` goes over, if it is a part of a picture.
    pub fn partial(&self, name: &str) -> Option<&Partial> {
        self.partials.get(&file_name(name).to_lowercase())
    }

    /// The member as the game loads it.
    fn read(&self, name: &str) -> Result<Option<Vec<u8>>, String> {
        let Some((path, entry)) = self.members.get(&name.to_lowercase()) else {
            return Ok(None);
        };
        let data = open(path)?
            .read(entry)
            .map_err(|e| format!("{name}: {e}"))?;
        Ok(Some(data))
    }

    /// The part, the member `name` of `pack` with its bytes `data`, drawn on
    /// its base as the game shows it. A part that a later pack replaces is no
    /// longer shown: it goes on the base of its own pack if it has one, as
    /// the game did before that pack. `None` if it is no part.
    pub fn compose(&self, pack: &Path, name: &str, data: &[u8]) -> Option<Result<Picture, String>> {
        let partial = self.partial(name)?;
        let compose = || {
            let mut part = decode(name, data)?;
            if !is_png(name) {
                visual::clear_black(&mut part);
            }
            let base = if self.is_loaded_from(pack, name) {
                let data = self.read(&partial.base)?;
                let data = data.ok_or(format!("{} is in no pack", partial.base))?;
                decode(&partial.base, &data)?
            } else {
                self.base(pack, &partial.base)?
            };
            Ok(visual::compose(&base, &part, partial))
        };
        Some(compose())
    }

    /// Whether the game takes `name` from `pack`.
    fn is_loaded_from(&self, pack: &Path, name: &str) -> bool {
        let pack_name = |path: &Path| path.file_name().map(|n| n.to_string_lossy().to_lowercase());
        let loaded = self.members.get(&file_name(name).to_lowercase());
        loaded.is_some_and(|(path, _)| pack_name(path) == pack_name(pack))
    }

    /// The base in `pack`, or as the game loads it if the pack has none.
    fn base(&self, pack: &Path, base: &str) -> Result<Picture, String> {
        let mut pac = open(pack)?;
        let beside = (pac.entries().iter())
            .find(|e| file_name(&e.name).eq_ignore_ascii_case(base))
            .cloned();
        let data = match beside {
            Some(entry) => Some(pac.read(&entry).map_err(|e| format!("{base}: {e}"))?),
            None => self.read(base)?,
        };
        let data = data.ok_or(format!("{base} is in no pack"))?;
        decode(base, &data)
    }
}

fn is_png(name: &str) -> bool {
    name.to_lowercase().ends_with(".png")
}

/// A picture of `Visual.pac`: BMP in マジこい！, PNG in later games.
fn decode(name: &str, data: &[u8]) -> Result<Picture, String> {
    let picture = if is_png(name) {
        decode_png_rgba(data).map(|(width, height, pixels)| Picture {
            width,
            height,
            pixels,
        })
    } else {
        visual::decode_bmp(data).map_err(|e| e.to_string())
    };
    picture.map_err(|e| format!("{name}: {e}"))
}

/// The packs of the folder that the game opens, first to last.
fn packs_in_order(folder: &Path) -> Result<Vec<PathBuf>, String> {
    let mut by_name = HashMap::new();
    for item in fs::read_dir(folder).map_err(|e| format!("{}: {e}", folder.display()))? {
        let path = item
            .map_err(|e| format!("{}: {e}", folder.display()))?
            .path();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        by_name.insert(name.to_lowercase(), path);
    }
    let mut packs: Vec<PathBuf> = (LOAD_ORDER.iter())
        .filter_map(|name| by_name.remove(&format!("{name}.pac").to_lowercase()))
        .filter(|path| path.is_file())
        .collect();
    // The other packs, by name: the game's other order (Majikoi A lists it
    // in `packlist.dat`, one per episode, with `Visual.dat` in the pack of
    // each episode) is not followed, as only event pictures are looked up.
    let mut rest: Vec<(String, PathBuf)> = (by_name.into_iter())
        .filter(|(name, path)| name.ends_with(".pac") && path.is_file())
        .collect();
    rest.sort();
    packs.extend(rest.into_iter().map(|(_, path)| path));
    Ok(packs)
}

fn file_name(name: &str) -> &str {
    name.rsplit(['/', '\\']).next().unwrap_or(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Set `NEXAS_GAME_DIR` to the マジこい！ folder, with the English patch.
    fn game_pack(name: &str) -> Option<PathBuf> {
        let path = PathBuf::from(std::env::var_os("NEXAS_GAME_DIR")?).join(name);
        path.is_file().then_some(path)
    }

    fn member(pack: &Path, name: &str) -> Vec<u8> {
        let mut pac = open(pack).unwrap();
        let entry = (pac.entries().iter()).find(|e| e.name == name).cloned();
        pac.read(&entry.unwrap()).unwrap()
    }

    fn picture(pack: &Path, name: &str) -> Picture {
        visual::decode_bmp(&member(pack, name)).unwrap()
    }

    /// A part as the game draws it: black is what it leaves as it was.
    fn part(pack: &Path, name: &str) -> Picture {
        let mut part = picture(pack, name);
        visual::clear_black(&mut part);
        part
    }

    /// The patch replaces HG010606 and its base HG010600, without the mosaic:
    /// the part of each pack goes on the base of its own pack.
    #[test]
    fn parts_go_on_the_base_the_game_shows_them_on() {
        let (Some(visual), Some(patch)) = (game_pack("Visual.pac"), game_pack("Update4.pac"))
        else {
            return;
        };
        let visuals = Visuals::beside(&visual).unwrap().unwrap();
        let partial = visuals.partial("HG010606.bmp").unwrap().clone();
        assert_eq!(
            (partial.base.as_str(), partial.x, partial.y),
            ("HG010600.bmp", 106, 143)
        );
        let mut wholes = Vec::new();
        for pack in [&visual, &patch] {
            let data = member(pack, "HG010606.bmp");
            let whole = visuals
                .compose(pack, "HG010606.bmp", &data)
                .unwrap()
                .unwrap();
            let base = picture(pack, "HG010600.bmp");
            let part = part(pack, "HG010606.bmp");
            assert_eq!(whole, visual::compose(&base, &part, &partial));
            wholes.push(whole);
        }
        assert_ne!(wholes[0], wholes[1]);
        // A part the patch keeps goes on the patch's base, as in the game.
        let data = member(&visual, "HG011114.bmp");
        let partial = visuals.partial("HG011114.bmp").unwrap().clone();
        let whole = visuals
            .compose(&visual, "HG011114.bmp", &data)
            .unwrap()
            .unwrap();
        let base = picture(&patch, &partial.base);
        let part = part(&visual, "HG011114.bmp");
        assert_eq!(whole, visual::compose(&base, &part, &partial));
    }
}
