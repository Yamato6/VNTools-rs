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

    /// The part, of the member `name`, drawn on its base. `None` if it is no
    /// part.
    pub fn compose(&self, name: &str, part: &Picture) -> Option<Result<Picture, String>> {
        let partial = self.partial(name)?;
        Some(
            self.base(partial)
                .map(|base| visual::compose(&base, part, partial)),
        )
    }

    fn base(&self, partial: &Partial) -> Result<Picture, String> {
        let base = &partial.base;
        let data = self.read(base)?.ok_or(format!("{base} is in no pack"))?;
        visual::decode_bmp(&data).map_err(|e| format!("{base}: {e}"))
    }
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
    let packs = LOAD_ORDER.iter().filter_map(|name| {
        let path = by_name.get(&format!("{name}.pac").to_lowercase())?;
        path.is_file().then(|| path.clone())
    });
    Ok(packs.collect())
}

fn file_name(name: &str) -> &str {
    name.rsplit(['/', '\\']).next().unwrap_or(name)
}
