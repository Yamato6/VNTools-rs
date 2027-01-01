//! The packs of each engine.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use vntools_cli::views;

use super::sound::{Coded, Track};
use super::view::decode_picture;
use super::{Category, Engine, Frame, Member, Pack, View, extension, files_with, find_in};
use super::{loose, older};

pub const ALL: &[Engine] = &[
    Engine {
        name: "AdvHD",
        loose: loose::none,
        extension: "arc",
        open: |path| {
            let arc = willplus_advhd::arc::Arc::open(path).map_err(text)?;
            Ok(Box::new(Advhd(arc)))
        },
        find: |folder| files_with(folder, "arc"),
    },
    Engine {
        name: "BGI / Ethornell",
        loose: loose::bgi,
        extension: "arc",
        open: |path| {
            let arc = buriko_bgi::Arc::open(path).map_err(text)?;
            Ok(Box::new(Bgi(arc)))
        },
        find: |folder| files_with(folder, "arc"),
    },
    Engine {
        name: "CatSystem2",
        loose: loose::cs2,
        extension: "int",
        open: open_cs2,
        find: |folder| files_with(folder, "int"),
    },
    Engine {
        name: "FS",
        loose: loose::movies,
        extension: "pd",
        open: |path| {
            let pack = flyingshine_fs::pack::Pack::open(path).map_err(text)?;
            Ok(Box::new(Fs(pack)))
        },
        find: |folder| files_with(folder, "pd"),
    },
    Engine {
        name: "FVP",
        loose: loose::fvp,
        extension: "bin",
        open: |path| {
            let pack = favorite_fvp::pack::Pack::open(path).map_err(text)?;
            Ok(Box::new(Fvp(pack)))
        },
        find: |folder| files_with(folder, "bin"),
    },
    Engine {
        name: "KiriKiri 2",
        loose: loose::none,
        extension: "xp3",
        open: |path| {
            let pack = kirikiri::Xp3::open(path).map_err(text)?;
            Ok(Box::new(Krkr::new(pack)))
        },
        find: find_krkr,
    },
    Engine {
        name: "Large PonPon",
        loose: loose::none,
        extension: "dat",
        open: older::open_lpp,
        find: |folder| older::find(folder, "dat"),
    },
    Engine {
        name: "NeXAS",
        loose: loose::movies,
        extension: "pac",
        open: |path| {
            let pack = giga_nexas::pac::Pac::open(path).map_err(text)?;
            Ok(Box::new(Nexas {
                pack,
                path: path.to_owned(),
                visuals: None,
                faces: None,
            }))
        },
        find: |folder| files_with(folder, "pac"),
    },
    Engine {
        name: "Overflow MainSystem",
        loose: loose::movies,
        extension: "cmp",
        open: older::open_mainsystem,
        find: |folder| older::find(folder, "cmp"),
    },
    Engine {
        name: "OverflowADV2",
        loose: loose::adv2,
        extension: "dat",
        open: older::open_adv2,
        find: |folder| older::find(folder, "dat"),
    },
    Engine {
        name: "OverflowADV3",
        loose: loose::none,
        extension: "dat",
        open: older::open_adv3,
        find: |folder| older::find(folder, "dat"),
    },
    Engine {
        name: "SiglusEngine",
        loose: loose::none,
        extension: "pck",
        open: open_siglus,
        find: find_siglus,
    },
    Engine {
        name: "TOPCAT TCD3",
        loose: loose::tcd3,
        extension: "tcd",
        open: older::open_tcd3,
        find: |folder| files_with(folder, "tcd"),
    },
    Engine {
        name: "Yeti / Regista",
        loose: loose::yeti,
        extension: "cpk",
        open: |path| {
            let pack = criware::cpk::Cpk::open(path).map_err(text)?;
            Ok(Box::new(Yeti(pack)))
        },
        find: |folder| {
            let mut packs = files_with(folder, "cpk");
            if let Some(data) = find_in(folder, "data") {
                packs.extend(files_with(&data, "cpk"));
            }
            packs
        },
    },
];

pub type Reader = BufReader<File>;

/// Of all the sprites of a preview: the largest have 17 million each, and
/// some tables make 13.
const MAX_SPRITE_PIXELS: u64 = 1 << 26;

pub fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// A label for each frame of several, or none for a single one.
fn number(index: usize, count: usize) -> String {
    if count > 1 {
        format!("{index:03}")
    } else {
        String::new()
    }
}

/// The member with this index, copied so that its pack can be read.
pub fn at<T: Clone>(entries: &[T], index: usize) -> Result<T, String> {
    entries
        .get(index)
        .cloned()
        .ok_or_else(|| "no such member".to_owned())
}

struct Advhd(willplus_advhd::arc::Arc<Reader>);

impl Advhd {
    /// The opacity of each frame of a picture, from the mask of its name.
    fn masks(&mut self, name: &str) -> Option<Vec<(u32, u32, Vec<u8>)>> {
        let mask = (self.0.entries().iter())
            .find(|e| e.name == name && e.ext.eq_ignore_ascii_case("msk"))?
            .clone();
        let wipf = willplus_advhd::wipf::Wipf::read(&self.0.read(&mask).ok()?).ok()?;
        let masks: Vec<_> = (wipf.frames.iter())
            .map(|frame| (frame.width, frame.height, frame.alpha()))
            .collect();
        // One that would hide the whole picture is not its opacity.
        let is_seen = masks.iter().any(|(_, _, a)| a.iter().any(|&a| a != 0));
        is_seen.then_some(masks)
    }
}

impl Pack for Advhd {
    fn members(&mut self) -> Result<Vec<Member>, String> {
        let members = self.0.entries().iter().map(|entry| Member {
            name: entry.file_name(),
            size: entry.size,
            category: match entry.ext.to_ascii_lowercase().as_str() {
                "wip" | "msk" | "mos" => Category::Picture,
                "wsc" => Category::Script,
                ext => Category::of_name(&format!(".{ext}")),
            },
        });
        Ok(members.collect())
    }

    fn read(&mut self, index: usize) -> Result<Vec<u8>, String> {
        let entry = at(self.0.entries(), index)?;
        self.0.read(&entry).map_err(text)
    }

    fn view(&mut self, index: usize, name: &str) -> Result<View, String> {
        use willplus_advhd::wipf::{Pixels, Wipf, is_wipf};
        let data = self.read(index)?;
        let entry = at(self.0.entries(), index)?;
        let kind = entry.ext.to_ascii_lowercase();
        if kind == "wsc" {
            let script = willplus_advhd::wsc::Script::from_encrypted(&data).map_err(text)?;
            return Ok(View::text(script.listing(|text| text)));
        }
        let mut frames = if is_wipf(&data) {
            let wipf = Wipf::read(&data).map_err(text)?;
            let count = wipf.frames.len();
            let frames = wipf.frames.iter().enumerate().map(|(i, frame)| {
                let (channels, pixels) = match frame.pixels() {
                    Pixels::Grey(pixels) => (1, pixels),
                    Pixels::Rgb(pixels) => (3, pixels),
                };
                let (width, height) = (frame.width, frame.height);
                Frame::new(number(i, count), width, height, channels, pixels)
            });
            frames.collect()
        } else if kind == "png" {
            vec![decode_picture(&data)?]
        } else {
            return View::of_file(name, data);
        };
        let mut notes = Vec::new();
        if matches!(kind.as_str(), "wip" | "png")
            && let Some(masks) = self.masks(&entry.name)
        {
            let fits = masks.len() == frames.len()
                && (masks.iter().zip(&frames)).all(|(m, f)| (m.0, m.1) == (f.width, f.height));
            if fits {
                for (frame, (_, _, alpha)) in frames.iter_mut().zip(&masks) {
                    frame.set_alpha(alpha);
                }
                notes.push(format!("with the opacity of {}.msk", entry.name));
            }
        }
        Ok(View {
            frames,
            notes,
            ..View::default()
        })
    }
}

pub fn bgi_category(kind: buriko_bgi::Kind) -> Category {
    use buriko_bgi::Kind;
    match kind {
        Kind::CompressedBg | Kind::Picture | Kind::Png | Kind::Bmp => Category::Picture,
        Kind::Sound | Kind::Ogg => Category::Sound,
        Kind::Mpeg | Kind::Mp4 | Kind::Animation => Category::Movie,
        Kind::Script => Category::Script,
        Kind::Program | Kind::OpenType | Kind::TrueType | Kind::Other => Category::Other,
    }
}

/// Of a file without its compression.
pub fn bgi_view(name: &str, data: Vec<u8>) -> Result<View, String> {
    use buriko_bgi::{Kind, Picture, Script};
    match Kind::detect(data.get(..32).unwrap_or(&data)) {
        Kind::CompressedBg | Kind::Picture => {
            let p = Picture::decode(&data).map_err(text)?;
            let frame = Frame::new(String::new(), p.width, p.height, p.channels, p.pixels);
            Ok(View::pictures(vec![frame]))
        }
        Kind::Script => Ok(View::text(Script::parse(&data).map_err(text)?.listing())),
        Kind::Sound => {
            let ogg = buriko_bgi::sound::ogg(&data).map_err(text)?;
            View::sound(Coded::Vorbis, ogg.to_vec())
        }
        _ => View::of_file(name, data),
    }
}

struct Bgi(buriko_bgi::Arc<Reader>);

impl Pack for Bgi {
    fn members(&mut self) -> Result<Vec<Member>, String> {
        use buriko_bgi::Kind;
        let entries = self.0.entries().to_vec();
        let members = entries.into_iter().map(|entry| {
            let stored = self.0.read_head(&entry, buriko_bgi::HEAD_SIZE);
            let stored = stored.map_err(|e| format!("{}: {e}", entry.name))?;
            // A damaged member does not hide the others.
            let kind = buriko_bgi::unpack_head(&stored, 32)
                .map_or(Kind::Other, |head| Kind::detect(&head));
            Ok(Member {
                name: entry.name,
                size: entry.size.into(),
                category: bgi_category(kind),
            })
        });
        members.collect()
    }

    fn read(&mut self, index: usize) -> Result<Vec<u8>, String> {
        let entry = at(self.0.entries(), index)?;
        let stored = self.0.read_stored(&entry).map_err(text)?;
        Ok(buriko_bgi::unpack(&stored).map_err(text)?.into_owned())
    }

    fn view(&mut self, index: usize, name: &str) -> Result<View, String> {
        bgi_view(name, self.read(index)?)
    }
}

pub fn cs2_view(name: &str, data: Vec<u8>) -> Result<View, String> {
    match extension(name).as_str() {
        "hg3" => {
            let hg3 = ares_cs2::hg3::Hg3::parse(&data).map_err(text)?;
            let count = hg3.frames.len();
            let frames = hg3.frames.iter().enumerate().map(|(i, frame)| {
                let info = frame.info().map_err(text)?;
                let pixels = frame.decode().map_err(text)?;
                let label = number(i, count);
                Ok(Frame::new(label, info.width, info.height, 4, pixels))
            });
            Ok(View::pictures(frames.collect::<Result<_, String>>()?))
        }
        "cst" => {
            let script = ares_cs2::cst::Cst::parse(&data).map_err(text)?;
            Ok(View::text(script.listing()))
        }
        _ => View::of_file(name, data),
    }
}

struct Cs2(ares_cs2::int::Int<Reader>);

/// Looks for the passphrase beside the pack if it is encrypted.
fn open_cs2(path: &Path) -> Result<Box<dyn Pack>, String> {
    use ares_cs2::int::{Int, IntError};
    let pack = match Int::open(path, None) {
        Err(IntError::KeyRequired) => {
            let folder = path.parent().unwrap_or(Path::new("."));
            let found = ares_cs2::key::find_passphrase(folder).map_err(text)?;
            let found = found.ok_or("encrypted, and the game's program is not beside it")?;
            let key = ares_cs2::key::key_from_passphrase(&found.text);
            Int::open(path, key).map_err(text)?
        }
        other => other.map_err(text)?,
    };
    Ok(Box::new(Cs2(pack)))
}

impl Pack for Cs2 {
    fn members(&mut self) -> Result<Vec<Member>, String> {
        let members = self.0.entries().iter().map(|entry| Member {
            name: entry.name.clone(),
            size: entry.size.into(),
            category: match entry.extension().as_str() {
                "hg3" => Category::Picture,
                "cst" => Category::Script,
                _ => Category::of_name(&entry.name),
            },
        });
        Ok(members.collect())
    }

    fn read(&mut self, index: usize) -> Result<Vec<u8>, String> {
        let entry = at(self.0.entries(), index)?;
        self.0.read(&entry).map_err(text)
    }

    fn view(&mut self, index: usize, name: &str) -> Result<View, String> {
        cs2_view(name, self.read(index)?)
    }
}

struct Fs(flyingshine_fs::pack::Pack<Reader>);

impl Pack for Fs {
    fn members(&mut self) -> Result<Vec<Member>, String> {
        let members = self.0.entries().iter().map(|entry| Member {
            name: entry.name.clone(),
            size: entry.size,
            category: match extension(&entry.name).as_str() {
                "dsf" => Category::Script,
                _ => Category::of_name(&entry.name),
            },
        });
        Ok(members.collect())
    }

    fn read(&mut self, index: usize) -> Result<Vec<u8>, String> {
        let entry = at(self.0.entries(), index)?;
        self.0.read(&entry).map_err(text)
    }
}

struct Fvp(favorite_fvp::pack::Pack<Reader>);

impl Pack for Fvp {
    fn members(&mut self) -> Result<Vec<Member>, String> {
        use favorite_fvp::pack::Kind;
        let entries = self.0.entries().to_vec();
        let members = entries.into_iter().map(|entry| {
            let head = self.0.read_prefix(&entry, 4).map_err(text)?;
            Ok(Member {
                name: entry.name,
                size: entry.size,
                category: match Kind::detect(&head) {
                    Some(Kind::Nvsg | Kind::Png | Kind::Jpeg) => Category::Picture,
                    Some(Kind::Ogg | Kind::Wav) => Category::Sound,
                    None => Category::Other,
                },
            })
        });
        members.collect()
    }

    fn read(&mut self, index: usize) -> Result<Vec<u8>, String> {
        let entry = at(self.0.entries(), index)?;
        self.0.read(&entry).map_err(text)
    }

    fn view(&mut self, index: usize, name: &str) -> Result<View, String> {
        use favorite_fvp::nvsg;
        let data = self.read(index)?;
        if !nvsg::is_nvsg(&data) {
            return View::of_file(name, data);
        }
        let (picture, damage) = nvsg::decode_lenient(&data).map_err(text)?;
        let header = &picture.header;
        let (width, height) = (u32::from(header.width), u32::from(header.height));
        let channels = header.format.channels();
        let count = header.frames() as usize;
        let size = width as usize * height as usize * channels;
        if size == 0 {
            return Err("an empty picture".to_owned());
        }
        let pixels = picture.to_png_pixels();
        let frames = pixels.chunks_exact(size).enumerate().map(|(i, pixels)| {
            Frame::new(number(i, count), width, height, channels, pixels.to_vec())
        });
        Ok(View {
            frames: frames.collect(),
            notes: damage.iter().map(ToString::to_string).collect(),
            ..View::default()
        })
    }
}

struct Krkr {
    pack: kirikiri::Xp3<Reader>,
    /// Without the authors' notice.
    entries: Vec<kirikiri::Entry>,
    /// Which of them are tables of layers, shown as the sprites they make.
    sprites: Vec<bool>,
}

impl Krkr {
    fn new(pack: kirikiri::Xp3<Reader>) -> Self {
        let entries = pack.entries().iter().filter(|e| !e.is_notice());
        let entries = entries.cloned().collect();
        Krkr {
            pack,
            entries,
            sprites: Vec::new(),
        }
    }

    /// Every dress of a table of layers with the first face.
    fn sprite(&mut self, name: &str) -> Result<View, String> {
        let Krkr { pack, entries, .. } = self;
        let mut read = |name: &str| {
            let entry = entries.iter().find(|entry| entry.name == name);
            entry
                .map(|entry| pack.read(entry).map_err(|e| format!("{name}: {e}")))
                .transpose()
        };
        let mut sprites = views::KrkrSprites::read(name, &mut read)?;
        let variants = std::mem::take(&mut sprites.variants);
        let (mut frames, mut notes) = (Vec::new(), Vec::new());
        let mut left = MAX_SPRITE_PIXELS;
        for variant in &variants {
            let p = sprites.draw(variant, &mut read)?;
            let size = u64::from(p.width) * u64::from(p.height);
            frames.push(Frame::new(
                variant.name.clone(),
                p.width,
                p.height,
                4,
                p.pixels,
            ));
            left = left.saturating_sub(size);
            if left < size && frames.len() < variants.len() {
                notes.push(format!(
                    "only {} of {} sprites are shown, as they are large",
                    frames.len(),
                    variants.len()
                ));
                break;
            }
        }
        Ok(View {
            frames,
            notes,
            ..View::default()
        })
    }
}

/// The packs in the order the game loads them, and then the patches that it
/// does not.
fn find_krkr(folder: &Path) -> Vec<(String, PathBuf)> {
    let found: HashMap<String, PathBuf> = files_with(folder, "xp3").into_iter().collect();
    let order = kirikiri::patch::LoadOrder::new(found.keys());
    let names = [order.base, order.patches, order.ignored].concat();
    (names.into_iter())
        .filter_map(|name| Some((name.clone(), found.get(&name)?.clone())))
        .collect()
}

impl Pack for Krkr {
    fn members(&mut self) -> Result<Vec<Member>, String> {
        use kirikiri::Kind;
        let mut members = Vec::with_capacity(self.entries.len());
        let names: HashSet<&str> = self.entries.iter().map(|e| &e.name[..]).collect();
        self.sprites = (self.entries.iter())
            .map(|e| views::is_sprite_table(&e.name, &names))
            .collect();
        for (entry, &is_sprite) in self.entries.iter().zip(&self.sprites) {
            // Reading a little of every voice takes seconds, so names that
            // tell what they are save it.
            let known = if is_sprite {
                Category::Picture
            } else {
                Category::of_name(&entry.name)
            };
            if known != Category::Other {
                members.push(Member {
                    name: entry.name.clone(),
                    size: entry.size,
                    category: known,
                });
                continue;
            }
            let head = self.pack.read_head(entry, Kind::HEAD_SIZE);
            let kind = head.map_or(Kind::Other, |head| Kind::detect(&entry.name, &head));
            members.push(Member {
                name: entry.name.clone(),
                size: entry.size,
                category: match kind {
                    Kind::Tlg | Kind::Png | Kind::Jpeg | Kind::Bmp => Category::Picture,
                    Kind::Ogg | Kind::Wave => Category::Sound,
                    Kind::Movie => Category::Movie,
                    Kind::Text => Category::Script,
                    Kind::Psb | Kind::Database | Kind::Font | Kind::Loop | Kind::Other => {
                        Category::Other
                    }
                },
            });
        }
        Ok(members)
    }

    fn read(&mut self, index: usize) -> Result<Vec<u8>, String> {
        let entry = at(&self.entries, index)?;
        self.pack.read(&entry).map_err(text)
    }

    fn view(&mut self, index: usize, name: &str) -> Result<View, String> {
        use kirikiri::Kind;
        if self.sprites.get(index) == Some(&true) {
            return self.sprite(name);
        }
        let data = self.read(index)?;
        match Kind::detect(name, &data) {
            Kind::Tlg => {
                let p = kirikiri::tlg::decode(&data).map_err(text)?;
                let frame = Frame::new(String::new(), p.width, p.height, p.channels, p.pixels);
                Ok(View::pictures(vec![frame]))
            }
            Kind::Psb => Ok(View::text(views::psb_to_json(&data)?)),
            _ => View::of_file(name, data),
        }
    }
}

struct Nexas {
    pack: giga_nexas::pac::Pac<Reader>,
    path: PathBuf,
    /// The packs beside this one and `Visual.dat`, once a picture is seen.
    visuals: Option<Result<Option<views::NexasVisuals>, String>>,
    /// The pictures that a sprite draws over another (the faces), by their
    /// name in lower case: the sprite's member and the first such pattern.
    /// Made once a picture is seen.
    faces: Option<HashMap<String, (usize, usize)>>,
}

impl Nexas {
    /// A picture, and before it, if it is a part of another, both together
    /// as the game shows them.
    fn picture(&mut self, name: &str, data: Vec<u8>) -> Result<View, String> {
        if let Some(&(sprite, pattern)) = self.faces().get(&name.to_lowercase()) {
            return self.face(&data, sprite, pattern);
        }
        let visuals = (self.visuals).get_or_insert_with(|| views::NexasVisuals::beside(&self.path));
        let visuals = match visuals {
            Ok(Some(visuals)) if visuals.partial(name).is_some() => visuals,
            _ => return View::of_file(name, data),
        };
        let mut view = View::pictures(vec![decode_picture(&data)?]);
        match visuals.compose(&self.path, name, &data) {
            Some(Ok(whole)) => {
                let base = visuals.partial(name).map(|p| p.base.as_str()).unwrap_or("");
                let label = format!("+ {base}");
                let frame = Frame::new(label, whole.width, whole.height, 4, whole.pixels);
                view.frames.insert(0, frame);
            }
            Some(Err(e)) => view.notes.push(format!("not drawn on its picture: {e}")),
            None => {}
        }
        Ok(view)
    }

    /// The pictures that the sprites of this pack draw over another.
    fn faces(&mut self) -> &HashMap<String, (usize, usize)> {
        let pack = &mut self.pack;
        self.faces.get_or_insert_with(|| {
            let mut faces = HashMap::new();
            let sprites = (pack.entries().iter().enumerate())
                .filter(|(_, e)| e.extension() == "spm")
                .map(|(i, e)| (i, e.clone()))
                .collect::<Vec<_>>();
            for (index, entry) in sprites {
                let Ok(spm) = pack.read(&entry).map(|d| giga_nexas::spm::Spm::parse(&d)) else {
                    continue;
                };
                let Ok(spm) = spm else { continue };
                for (i, pattern) in spm.patterns.iter().enumerate() {
                    for part in pattern.parts.iter().skip(1) {
                        if let Some(name) = spm.images.get(part.image) {
                            faces.entry(name.to_lowercase()).or_insert((index, i));
                        }
                    }
                }
            }
            faces
        })
    }

    /// A picture that a sprite draws over another: the pattern it is in,
    /// then the picture alone.
    fn face(&mut self, data: &[u8], sprite: usize, i: usize) -> Result<View, String> {
        let mut view = View::pictures(vec![decode_picture(data)?]);
        let entry = at(self.pack.entries(), sprite)?;
        let spm =
            giga_nexas::spm::Spm::parse(&self.pack.read(&entry).map_err(text)?).map_err(text)?;
        let pattern = &spm.patterns[i];
        let used: Vec<usize> = pattern.parts.iter().map(|p| p.image).collect();
        let (pictures, notes) = self.sprite_pictures(&spm, &used)?;
        if !notes.is_empty() {
            view.notes.extend(notes);
            return Ok(view);
        }
        match spm.compose(pattern, |i| pictures.get(&i)) {
            Ok(p) => {
                let label = format!(
                    "+ {}",
                    pattern.parts.first().map_or("", |p| &spm.images[p.image])
                );
                view.frames
                    .insert(0, Frame::new(label, p.width, p.height, 4, p.pixels));
            }
            Err(e) => view
                .notes
                .push(format!("not drawn on its sprite {}: {e}", entry.name)),
        }
        Ok(view)
    }

    /// The pictures of a sprite that are in this pack, of those asked for.
    fn sprite_pictures(
        &mut self,
        spm: &giga_nexas::spm::Spm,
        wanted: &[usize],
    ) -> Result<(HashMap<usize, giga_nexas::spm::Picture>, Vec<String>), String> {
        let mut pictures = HashMap::new();
        let mut notes = Vec::new();
        for (i, name) in spm.images.iter().enumerate() {
            if !wanted.contains(&i) {
                continue;
            }
            let entry = (self.pack.entries().iter()).find(|e| e.name.eq_ignore_ascii_case(name));
            let Some(entry) = entry.cloned() else {
                notes.push(format!("{name} is not in this pack"));
                continue;
            };
            let frame = decode_picture(&self.pack.read(&entry).map_err(text)?)?;
            let picture = giga_nexas::spm::Picture {
                width: frame.width,
                height: frame.height,
                pixels: frame.rgba,
            };
            pictures.insert(i, picture);
        }
        Ok((pictures, notes))
    }

    /// A sprite's patterns, drawn with the pictures of its pack.
    fn sprite(&mut self, data: &[u8]) -> Result<View, String> {
        let spm = giga_nexas::spm::Spm::parse(data).map_err(text)?;
        let all: Vec<usize> = (0..spm.images.len()).collect();
        let (pictures, mut notes) = self.sprite_pictures(&spm, &all)?;
        let mut frames = Vec::new();
        for (i, pattern) in spm.patterns.iter().enumerate() {
            let is_used = !pattern.parts.is_empty() && pattern.size.iter().all(|&n| n > 0);
            let is_whole = (pattern.parts.iter()).all(|part| pictures.contains_key(&part.image));
            if is_used && is_whole {
                match spm.compose(pattern, |i| pictures.get(&i)) {
                    Ok(p) => {
                        frames.push(Frame::new(
                            format!("{i:02}"),
                            p.width,
                            p.height,
                            4,
                            p.pixels,
                        ));
                    }
                    Err(e) => notes.push(format!("pattern {i}: {e}")),
                }
            }
        }
        Ok(View {
            frames,
            notes,
            ..View::default()
        })
    }
}

impl Pack for Nexas {
    fn members(&mut self) -> Result<Vec<Member>, String> {
        let members = self.pack.entries().iter().map(|entry| Member {
            name: entry.name.clone(),
            size: entry.size.into(),
            category: match entry.extension().as_str() {
                "fil" | "spm" => Category::Picture,
                "bin" => Category::Script,
                _ => Category::of_name(&entry.name),
            },
        });
        Ok(members.collect())
    }

    fn read(&mut self, index: usize) -> Result<Vec<u8>, String> {
        let entry = at(self.pack.entries(), index)?;
        self.pack.read(&entry).map_err(text)
    }

    fn view(&mut self, index: usize, name: &str) -> Result<View, String> {
        let data = self.read(index)?;
        match extension(name).as_str() {
            "fil" => {
                let m = giga_nexas::fil::Mask::parse(&data).map_err(text)?;
                let frame = Frame::new(String::new(), m.width, m.height, 1, m.pixels);
                Ok(View::pictures(vec![frame]))
            }
            "spm" => self.sprite(&data),
            "bin" => match giga_nexas::script::Script::parse(&data) {
                Ok(script) => Ok(View::text(script.listing())),
                Err(_) => View::of_file(name, data),
            },
            "dat" => match giga_nexas::dat::Table::parse(&data) {
                Ok(table) => Ok(View::text(table.to_csv())),
                Err(_) => View::of_file(name, data),
            },
            "bmp" | "png" => self.picture(name, data),
            _ => View::of_file(name, data),
        }
    }
}

/// A folder of the game's loose files.
struct SiglusFolder {
    files: Vec<(String, PathBuf)>,
}

struct SiglusScenes(visualarts_siglus::ScenePck);

/// `Scene.pck` and the folders of files that `vntools siglus` extracts.
fn find_siglus(folder: &Path) -> Vec<(String, PathBuf)> {
    let Some(scenes) = find_in(folder, "Scene.pck") else {
        return Vec::new();
    };
    let folders = ["g00", "bgm", "wav", "koe", "mov", "dat", "gan"];
    let folders = folders.iter().filter_map(|name| {
        let path = find_in(folder, name).filter(|path| path.is_dir())?;
        Some(((*name).to_owned(), path))
    });
    let scenes = ("Scene.pck".to_owned(), scenes);
    std::iter::once(scenes).chain(folders).collect()
}

fn open_siglus(path: &Path) -> Result<Box<dyn Pack>, String> {
    if path.is_dir() {
        let mut files = Vec::new();
        let mut pending = vec![(String::new(), path.to_owned())];
        while let Some((prefix, folder)) = pending.pop() {
            for item in fs::read_dir(&folder).map_err(text)? {
                let path = item.map_err(text)?.path();
                let name = format!("{prefix}{}", super::file_name(&path));
                if path.is_dir() {
                    pending.push((name + "/", path));
                } else {
                    files.push((name, path));
                }
            }
        }
        files.sort_by_cached_key(|(name, _)| name.to_lowercase());
        return Ok(Box::new(SiglusFolder { files }));
    }
    let data = fs::read(path).map_err(text)?;
    let pack = visualarts_siglus::ScenePck::parse(data).map_err(text)?;
    Ok(Box::new(SiglusScenes(pack)))
}

impl SiglusFolder {
    /// The file with the faces of a picture that comes without one.
    fn face_of(&self, name: &str) -> Option<(String, PathBuf)> {
        views::siglus_face_of(name, |wanted| {
            let mut files = self.files.iter();
            files
                .find(|(name, _)| name.to_lowercase() == wanted)
                .cloned()
        })
    }
}

impl Pack for SiglusFolder {
    fn members(&mut self) -> Result<Vec<Member>, String> {
        use visualarts_siglus::Kind;
        let members = self.files.iter().map(|(name, path)| {
            Ok(Member {
                name: name.clone(),
                size: fs::metadata(path).map_err(text)?.len(),
                category: match Kind::of(name) {
                    Kind::Picture => Category::Picture,
                    Kind::Sound | Kind::Voices => Category::Sound,
                    Kind::Movie => Category::Movie,
                    _ => Category::Other,
                },
            })
        });
        members.collect()
    }

    fn read(&mut self, index: usize) -> Result<Vec<u8>, String> {
        let (_, path) = at(&self.files, index)?;
        fs::read(path).map_err(text)
    }

    fn view(&mut self, index: usize, name: &str) -> Result<View, String> {
        use visualarts_siglus::{Dbs, G00, Kind, ovk};
        let data = self.read(index)?;
        match Kind::of(name) {
            Kind::Picture => {
                let g00 = G00::parse(&data).map_err(text)?;
                if let Some(jpeg) = g00.jpeg() {
                    return Ok(View::pictures(vec![decode_picture(jpeg)?]));
                }
                let frame = |label, p: visualarts_siglus::Picture| {
                    Frame::new(label, p.width, p.height, 4, p.pixels)
                };
                let mut frames = Vec::new();
                let mut notes = Vec::new();
                if let Some((face, path)) = self.face_of(name) {
                    // As it is extracted, before the picture without a face.
                    match views::siglus_with_face(&g00, &path) {
                        Ok(picture) => {
                            let label = super::file_name(Path::new(&face));
                            frames.push(frame(format!("+ {label}"), picture));
                        }
                        Err(e) => notes.push(format!("no face from {face}: {e}")),
                    }
                }
                if g00.is_whole() {
                    frames.push(frame(String::new(), g00.whole().map_err(text)?));
                    return Ok(View {
                        frames,
                        notes,
                        ..View::default()
                    });
                }
                for (i, region) in g00.regions().iter().enumerate() {
                    if !region.is_empty() {
                        frames.push(frame(format!("{i:02}"), g00.region(i).map_err(text)?));
                    }
                }
                Ok(View {
                    frames,
                    notes,
                    ..View::default()
                })
            }
            Kind::Voices => {
                let voices = ovk::read(&data).map_err(text)?;
                let mut view = View::default();
                let data = Arc::new(data);
                for voice in voices {
                    let label = format!("{:05}", voice.id);
                    match Track::part_of(label, Coded::Vorbis, data.clone(), voice.place()) {
                        Ok(track) => view.tracks.push(track),
                        Err(e) => view.notes.push(format!("voice {}: {e}", voice.id)),
                    }
                }
                Ok(view)
            }
            Kind::Sound if extension(name) == "nwa" => View::sound(Coded::Nwa, data),
            Kind::Table => Ok(View::text(Dbs::parse(&data).map_err(text)?.to_csv())),
            _ => View::of_file(name, data),
        }
    }
}

impl Pack for SiglusScenes {
    fn members(&mut self) -> Result<Vec<Member>, String> {
        let names = self.0.names().iter().enumerate();
        let members = names.map(|(i, name)| {
            Ok(Member {
                name: name.clone(),
                size: self.0.raw(i).map_err(text)?.len() as u64,
                category: Category::Script,
            })
        });
        members.collect()
    }

    fn read(&mut self, index: usize) -> Result<Vec<u8>, String> {
        self.0.scene(index).map_err(text)
    }

    fn view(&mut self, index: usize, _name: &str) -> Result<View, String> {
        let scene = visualarts_siglus::Scene::parse(&self.read(index)?).map_err(text)?;
        Ok(View::text(scene.listing()))
    }
}

struct Yeti(criware::cpk::Cpk<Reader>);

impl Pack for Yeti {
    fn members(&mut self) -> Result<Vec<Member>, String> {
        // Members have numbers, not names, and each pack holds sound or
        // pictures only: the first member tells which.
        let entries = self.0.entries().to_vec();
        let category = match entries.first() {
            Some(first) if criware::is_hca(&self.0.read_stored(first).map_err(text)?) => {
                Category::Sound
            }
            _ => Category::Picture,
        };
        let members = entries.into_iter().map(|entry| Member {
            name: entry.path,
            size: entry.size,
            category,
        });
        Ok(members.collect())
    }

    fn read(&mut self, index: usize) -> Result<Vec<u8>, String> {
        let entry = at(self.0.entries(), index)?;
        let data = self.0.read(&entry).map_err(text)?;
        Ok(yeti_regista::unpack_member(data, entry.compressed()).0)
    }

    fn view(&mut self, index: usize, name: &str) -> Result<View, String> {
        let data = self.read(index)?;
        let mut frames = Vec::new();
        let leaves = yeti_regista::leaves(&data, "").map_err(text)?;
        let count = leaves.len();
        for (leaf, blob) in leaves {
            if yeti_regista::is_xtx(blob) {
                let p = yeti_regista::xtx::decode(blob).map_err(text)?;
                let label = leaf.trim_start_matches('_').to_owned();
                frames.push(Frame::new(label, p.width, p.height, 4, p.pixels));
            }
        }
        if frames.is_empty() {
            return View::of_file(name, data);
        }
        let mut notes = Vec::new();
        if frames.len() < count {
            notes.push(format!("{} parts are not pictures", count - frames.len()));
        }
        Ok(View {
            frames,
            notes,
            ..View::default()
        })
    }
}
