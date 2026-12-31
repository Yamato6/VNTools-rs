//! The packs of Overflow's engines and TOPCAT's, whose members are told by
//! their extension.

use std::fmt::Display;
use std::path::{Path, PathBuf};

use overflow_adv2::pack::Layout;
use vntools_cli::pictures::{Engine, Picture};
use vntools_cli::views;

use super::engines::{at, text};
use super::sound::Coded;
use super::{Category, Frame, Member, Pack, View, extension, files_with, find_in};

type Read = Box<dyn FnMut(usize) -> Result<Vec<u8>, String> + Send>;
type Listing = Box<dyn Fn(usize, &[u8]) -> Result<String, String> + Send>;

struct Older {
    engine: Engine,
    /// Of its sounds without a header.
    rate: u32,
    members: Vec<(String, u64)>,
    read: Read,
    /// Of a script.
    listing: Listing,
}

/// `rate` is that of its sounds, and `name` gives the name and the size of an
/// entry.
fn older<E: Clone + Send + 'static, F: Display>(
    (engine, rate): (Engine, u32),
    entries: Vec<E>,
    name: impl Fn(&E) -> (String, u64),
    mut read: impl FnMut(&E) -> Result<Vec<u8>, F> + Send + 'static,
    listing: impl Fn(usize, &[u8]) -> Result<String, String> + Send + 'static,
) -> Box<dyn Pack> {
    Box::new(Older {
        engine,
        rate,
        members: entries.iter().map(name).collect(),
        read: Box::new(move |index| read(&at(&entries, index)?).map_err(text)),
        listing: Box::new(listing),
    })
}

/// Pictures as the commands of `vntools` decode them.
pub fn frames(pictures: Vec<Picture>) -> Vec<Frame> {
    let frames = pictures
        .into_iter()
        .map(|p| Frame::new(p.label, p.width, p.height, p.channels, p.pixels));
    frames.collect()
}

impl Pack for Older {
    fn members(&mut self) -> Result<Vec<Member>, String> {
        let members = self.members.iter().map(|(name, size)| Member {
            name: name.clone(),
            size: *size,
            category: if self.engine.is_picture(name) {
                Category::Picture
            } else {
                match extension(name).as_str() {
                    "obj" | "scr" | "tct" | "xml" => Category::Script,
                    "adp4" | "adps" | "p16s" | "midd" | "smfd" => Category::Sound,
                    _ => Category::of_name(name),
                }
            },
        });
        Ok(members.collect())
    }

    fn read(&mut self, index: usize) -> Result<Vec<u8>, String> {
        (self.read)(index)
    }

    fn view(&mut self, index: usize, name: &str) -> Result<View, String> {
        let data = self.read(index)?;
        if self.engine.is_picture(name) {
            let pictures = self.engine.decode(name, &data)?;
            return Ok(View::pictures(frames(pictures)));
        }
        match extension(name).as_str() {
            "obj" | "scr" | "tct" | "xml" => Ok(View::text((self.listing)(index, &data)?)),
            // UTF-16 without a mark that says so.
            "ini" if self.engine == Engine::MainSystem => {
                Ok(View::text(views::profile_text(&data)?))
            }
            "adp4" => View::sound(Coded::Adp4(self.rate), data),
            "adps" => View::sound(Coded::Adps(self.rate), data),
            "midd" | "smfd" => Ok(View::note("MIDI music, which is not played here")),
            "p16s" => Ok(View::note("a format of sound that is not known")),
            _ => View::of_file(name, data),
        }
    }
}

/// The packs of a folder, or of the one called `PACK` inside.
pub fn find(folder: &Path, extension: &str) -> Vec<(String, PathBuf)> {
    let mut packs = files_with(folder, extension);
    if let Some(inside) = find_in(folder, "pack") {
        packs.extend(files_with(&inside, extension));
    }
    packs
}

type AdvPack = overflow_adv2::Pack<super::engines::Reader>;

/// Whether a pack is of OverflowADV3, which uses the container of ADV2. None
/// if its files are the same in both, as the voices are.
fn is_adv3(pack: &mut AdvPack) -> Option<bool> {
    if pack.layout() == Layout::Adv201 {
        return Some(false);
    }
    let found = pack.entries().iter().find_map(|entry| {
        let is_adv3 = match extension(&entry.name).as_str() {
            "evd" | "chd" | "anm" | "snw" => Some(true),
            "crgb" | "char" | "anim" | "sanm" | "cgg" | "p16s" => Some(false),
            "obj" => None,
            _ => return None,
        };
        Some((entry.clone(), is_adv3))
    });
    let (entry, is_adv3) = found?;
    is_adv3.or_else(|| {
        let data = pack.read(&entry).ok()?;
        Some(overflow_adv3::script::Script::parse(&data).is_ok())
    })
}

/// Opens a pack if it is of this engine. One that does not tell is taken for
/// what the others in its folder are, or for ADV2's.
fn open_adv(path: &Path, wants_adv3: bool) -> Result<AdvPack, String> {
    let mut pack = AdvPack::open(path).map_err(text)?;
    let found = is_adv3(&mut pack).or_else(|| {
        let beside = files_with(path.parent()?, "dat");
        beside
            .iter()
            .find_map(|(_, path)| is_adv3(&mut AdvPack::open(path).ok()?))
    });
    if found.unwrap_or(false) == wants_adv3 {
        Ok(pack)
    } else {
        Err("a pack of another engine".to_owned())
    }
}

pub fn open_adv2(path: &Path) -> Result<Box<dyn Pack>, String> {
    let mut pack = open_adv(path, false)?;
    let layout = pack.layout();
    Ok(older(
        (Engine::Adv2, layout.sample_rate()),
        pack.entries().to_vec(),
        |entry| (entry.name.clone(), entry.size.into()),
        move |entry| pack.read(entry),
        move |_, data| {
            let script = overflow_adv2::Script::parse(data).map_err(text)?;
            Ok(overflow_adv2::script::disassemble_in(&script, layout))
        },
    ))
}

pub fn open_adv3(path: &Path) -> Result<Box<dyn Pack>, String> {
    let mut pack = open_adv(path, true)?;
    Ok(older(
        (Engine::Adv3, overflow_adv3::SAMPLE_RATE),
        pack.entries().to_vec(),
        |entry| (entry.name.clone(), entry.size.into()),
        move |entry| pack.read(entry),
        |_, data| {
            let script = overflow_adv3::script::Script::parse(data).map_err(text)?;
            Ok(overflow_adv3::script::disassemble(&script))
        },
    ))
}

pub fn open_lpp(path: &Path) -> Result<Box<dyn Pack>, String> {
    let mut pack = overflow_lpp::Pack::open(path).map_err(text)?;
    Ok(older(
        (Engine::Lpp, overflow_lpp::audio::SAMPLE_RATE),
        pack.entries().to_vec(),
        |entry| (entry.name.clone(), entry.size),
        move |entry| pack.read(entry),
        |_, data| {
            let script = overflow_lpp::Script::parse(data).map_err(text)?;
            Ok(script.to_string())
        },
    ))
}

pub fn open_mainsystem(path: &Path) -> Result<Box<dyn Pack>, String> {
    let mut pack = overflow_mainsystem::Pack::open(path).map_err(text)?;
    // Later copies of a name (in a patch pack) show under their version.
    let names = overflow_mainsystem::pack::file_names(pack.entries());
    let entries: Vec<_> = (pack.entries().iter().zip(names))
        .map(|(entry, name)| overflow_mainsystem::Entry {
            name,
            ..entry.clone()
        })
        .collect();
    let is_xml = (entries.iter()).any(|entry| extension(&entry.name) == "xml");
    Ok(older(
        (Engine::MainSystem, 0),
        entries,
        |entry| (entry.name.clone(), entry.size),
        move |entry| pack.read(entry),
        move |_, data| {
            if is_xml {
                let script = overflow_mainsystem::XmlScript::parse(data).map_err(text)?;
                return Ok(script.listing());
            }
            let script = overflow_mainsystem::Script::parse(data).map_err(text)?;
            Ok(script.disassemble())
        },
    ))
}

pub fn open_tcd3(path: &Path) -> Result<Box<dyn Pack>, String> {
    use topcat_tcd3::{Script, tct};
    let mut pack = topcat_tcd3::Pack::open(path).map_err(text)?;
    let parse = |data: &[u8]| -> Result<Script, String> {
        Script::parse(&tct::unpack(data).map_err(text)?).map_err(text)
    };
    let entries = pack.entries().to_vec();
    // The other scripts use the variables that this one names.
    let init = entries.iter().find(|entry| entry.stem == "INIT");
    let init = init.and_then(|entry| parse(&pack.read(entry).ok()?).ok());
    let variables = init.map_or_else(Vec::new, |script| script.variable_names());
    let labels = pack.labels().cloned().unwrap_or_default();
    let listed = entries.clone();
    Ok(older(
        (Engine::Tcd3, 0),
        entries,
        |entry| (entry.name.clone(), entry.size),
        move |entry| pack.read(entry),
        move |index, data| {
            let entry = at(&listed, index)?;
            Ok(views::tcd3_listing(
                &entry,
                &parse(data)?,
                &variables,
                &labels,
            ))
        },
    ))
}
