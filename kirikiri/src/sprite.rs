//! KAGEX's layered sprites: a table of layers per pose and size
//! (`NAME_1.txt`), a picture per layer (`NAME_1_123.tlg`) and, per pose, the
//! layers of every dress and face (`NAME_info.txt`).

use std::collections::HashMap;

use encoding_rs::{SHIFT_JIS, UTF_8};
use thiserror::Error;

use crate::Picture;

const NORMAL: i32 = 13;
const MULTIPLY: i32 = 16;
/// Far more than any sprite of a game.
const MAX_PIXELS: u64 = 1 << 26;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum SpriteError {
    #[error("a sprite of {0}x{1} pixels is not supported")]
    BadSize(i64, i64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layer {
    pub name: String,
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    /// 13 is normal and 16 multiplies; others are drawn as normal.
    pub blend: i32,
    pub opacity: i32,
    pub is_visible: bool,
    pub id: i32,
}

/// The table of layers of a pose in one size.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LayerTable {
    pub width: i64,
    pub height: i64,
    /// From the top one to the bottom one, as in the file.
    pub layers: Vec<Layer>,
}

/// UTF-16 with its mark, UTF-8 or else Shift-JIS.
fn decode_text(data: &[u8]) -> String {
    // A UTF-16 mark is found by any decoder.
    let (text, _, has_errors) = UTF_8.decode(data);
    if !has_errors || data.starts_with(b"\xFF\xFE") || data.starts_with(b"\xFE\xFF") {
        text.into_owned()
    } else {
        SHIFT_JIS.decode(data).0.into_owned()
    }
}

impl LayerTable {
    /// Rows that are not layers are left out.
    pub fn parse(file: &[u8]) -> Self {
        let mut table = LayerTable::default();
        for line in decode_text(file).lines() {
            let fields: Vec<&str> = line.split('\t').map(str::trim).collect();
            if fields[0].starts_with('#') {
                continue;
            }
            // The row of the canvas only has its size.
            if let ["", _, _, _, width, height, ..] = fields[..] {
                if let (Ok(width), Ok(height)) = (width.parse::<u32>(), height.parse::<u32>()) {
                    (table.width, table.height) = (width.into(), height.into());
                    continue;
                }
            }
            table.layers.extend(parse_layer(line, &fields));
        }
        if table.width == 0 {
            let most = |end: fn(&Layer) -> i64| table.layers.iter().map(end).max().unwrap_or(1);
            let width = most(|l| i64::from(l.left) + i64::from(l.width));
            let height = most(|l| i64::from(l.top) + i64::from(l.height));
            (table.width, table.height) = (width, height);
        }
        table
    }
}

fn parse_layer(line: &str, fields: &[&str]) -> Option<Layer> {
    let [
        _,
        _,
        left,
        top,
        width,
        height,
        blend,
        opacity,
        visible,
        id,
        ..,
    ] = *fields
    else {
        return None;
    };
    let number = |text: &str| text.parse().ok();
    let or = |text: &str, default| {
        if text.is_empty() {
            Some(default)
        } else {
            number(text)
        }
    };
    Some(Layer {
        // Names keep their spaces.
        name: line.split('\t').nth(1)?.to_owned(),
        left: number(left)?,
        top: number(top)?,
        width: number(width)?,
        height: number(height)?,
        blend: or(blend, NORMAL)?,
        opacity: or(opacity, 255)?,
        is_visible: visible == "1",
        id: number(id)?,
    })
}

/// A set of layers with its name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Variant {
    /// `DRESS diff N face N`.
    pub name: String,
    pub layers: Vec<String>,
}

/// The dresses and faces of a pose, in the file's order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SpriteInfo {
    pub dresses: Vec<Variant>,
    pub faces: Vec<Variant>,
}

fn add_layer(variants: &mut Vec<Variant>, name: String, layer: &str) {
    let variant = match variants.iter_mut().position(|v| v.name == name) {
        Some(i) => &mut variants[i],
        None => {
            variants.push(Variant {
                name,
                layers: Vec::new(),
            });
            variants.last_mut().expect("just added")
        }
    };
    variant.layers.push(layer.to_owned());
}

impl SpriteInfo {
    pub fn parse(file: &[u8]) -> Self {
        let mut info = SpriteInfo::default();
        for line in decode_text(file).lines() {
            match line.split('\t').collect::<Vec<_>>()[..] {
                ["dress", dress, "diff", number, layer, ..] => {
                    add_layer(&mut info.dresses, format!("{dress} diff {number}"), layer);
                }
                ["face", face, _, layer, ..] => {
                    add_layer(&mut info.faces, format!("face {face}"), layer);
                }
                _ => {}
            }
        }
        info
    }

    /// Every dress with every face, or only with the first one.
    pub fn variants(&self, all_faces: bool) -> Vec<Variant> {
        let nothing = [Variant::default()];
        let or_nothing = |variants| -> &[Variant] {
            if <[Variant]>::is_empty(variants) {
                &nothing
            } else {
                variants
            }
        };
        let faces = or_nothing(&self.faces);
        let faces = if all_faces { faces } else { &faces[..1] };
        (or_nothing(&self.dresses).iter())
            .flat_map(|dress| faces.iter().map(move |face| (dress, face)))
            .map(|(dress, face)| Variant {
                name: format!("{} {}", dress.name, face.name).trim().to_owned(),
                layers: [&dress.layers[..], &face.layers[..]].concat(),
            })
            .collect()
    }
}

/// The pose and the size of a table of layers, from its name:
/// `dir/NAME_1.txt` gives `dir/NAME` and 1.
pub fn table_name(name: &str) -> Option<(&str, u32)> {
    let (stem, extension) = name.rsplit_once('.')?;
    let (pose, size) = stem.rsplit_once('_')?;
    let is_table =
        extension.eq_ignore_ascii_case("txt") && size.bytes().all(|b| b.is_ascii_digit());
    Some((pose, size.parse().ok().filter(|_| is_table)?))
}

/// The name of the dresses and faces of a pose.
pub fn info_name(pose: &str) -> String {
    format!("{pose}_info.txt")
}

/// The name of the picture of a layer.
pub fn layer_name(table: &str, layer: &Layer) -> String {
    let stem = table.rsplit_once('.').map_or(table, |(stem, _)| stem);
    format!("{stem}_{}.tlg", layer.id)
}

/// Of each pose, the table of the smallest size (the lowest number).
pub fn smallest_tables<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<&'a str> {
    let mut smallest: HashMap<&str, (u32, &str)> = HashMap::new();
    for name in names {
        if let Some((pose, size)) = table_name(name) {
            let best = smallest.entry(pose).or_insert((size, name));
            if size < best.0 {
                *best = (size, name);
            }
        }
    }
    let mut tables: Vec<&str> = smallest.into_values().map(|(_, name)| name).collect();
    tables.sort_unstable();
    tables
}

/// Draws the layers with these names on a transparent canvas, from the
/// bottom one. `pictures` has them by [`Layer::id`]; those that are not there
/// are left out, as some layers have no picture.
pub fn compose(
    table: &LayerTable,
    layers: &[String],
    pictures: &HashMap<i32, Picture>,
) -> Result<Picture, SpriteError> {
    let bad_size = SpriteError::BadSize(table.width, table.height);
    let (Ok(width), Ok(height)) = (u32::try_from(table.width), u32::try_from(table.height)) else {
        return Err(bad_size);
    };
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err(bad_size);
    }
    let mut canvas = vec![[0f32; 4]; width as usize * height as usize];
    for layer in table.layers.iter().rev() {
        if !layers.contains(&layer.name) {
            continue;
        }
        if let Some(picture) = pictures.get(&layer.id) {
            draw(&mut canvas, width, height, layer, picture);
        }
    }
    let pixels = canvas.into_iter().flatten();
    Ok(Picture {
        width,
        height,
        channels: 4,
        pixels: pixels
            .map(|value| (value.clamp(0.0, 1.0) * 255.0 + 0.5) as u8)
            .collect(),
    })
}

fn draw(canvas: &mut [[f32; 4]], width: u32, height: u32, layer: &Layer, picture: &Picture) {
    let opacity = (f64::from(layer.opacity) / 255.0) as f32;
    let place = |start: i32, at: usize, end: u32| {
        let at = i64::from(start) + at as i64;
        (0..i64::from(end)).contains(&at).then_some(at as usize)
    };
    let row = picture.width as usize * picture.channels;
    for (y, pixels) in picture.pixels.chunks_exact(row).enumerate() {
        let Some(y) = place(layer.top, y, height) else {
            continue;
        };
        for (x, pixel) in pixels.chunks_exact(picture.channels).enumerate() {
            let Some(x) = place(layer.left, x, width) else {
                continue;
            };
            let below = &mut canvas[y * width as usize + x];
            let source = |i: usize| f32::from(pixel.get(i).copied().unwrap_or(255)) / 255.0;
            let alpha = source(3) * opacity;
            if layer.blend == MULTIPLY {
                for (i, below) in below.iter_mut().take(3).enumerate() {
                    let colour = *below * source(i);
                    *below = *below * (1.0 - alpha) + colour * alpha;
                }
            } else {
                let sum = alpha + below[3] * (1.0 - alpha);
                let divisor = if sum > 0.0 { sum } else { 1.0 };
                for i in 0..3 {
                    let kept = below[i] * below[3] * (1.0 - alpha);
                    below[i] = (source(i) * alpha + kept) / divisor;
                }
                below[3] = sum;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "#layer_type\tname\tleft\ttop\twidth\theight\ttype\topacity\tvisible\tlayer_id\r\n\
        \t\t\t\t2\t1\t\t\t\t\r\n\
        0\tshade\t1\t0\t1\t1\t16\t255\t1\t7\r\n\
        0\tbody\t0\t0\t2\t1\t13\t\t1\t8\r\n\
        2\tgroup\t\t\t\t\t\t\t1\t9\r\n";
    const INFO: &str = "dress\tA\tdiff\t1\tbody\ndress\tA\tdiff\t1\tshade\ndress\tB\tdiff\t1\tbody\n\
        face\t1\tbase\tsmile\nface\t2\tbase\tsad\nother\n";

    #[test]
    fn tables_and_their_names() {
        let table = LayerTable::parse(TABLE.as_bytes());
        assert_eq!((table.width, table.height, table.layers.len()), (2, 1, 2));
        assert_eq!(table.layers[1].opacity, 255);
        assert_eq!(layer_name("a/b_1.txt", &table.layers[0]), "a/b_1_7.tlg");
        assert_eq!(table_name("a/b_c_12.TXT"), Some(("a/b_c", 12)));
        for name in ["b_info.txt", "b_1.tlg", "b_.txt", "b_+1.txt", "b.txt"] {
            assert_eq!(table_name(name), None, "{name}");
        }
        let names = ["b_3.txt", "b_1.txt", "a_2.txt", "b_info.txt", "b_1_7.tlg"];
        assert_eq!(smallest_tables(names), ["a_2.txt", "b_1.txt"]);

        // Without the row of the canvas, it takes all the layers.
        let table = LayerTable::parse(b"0\tx\t5\t6\t10\t20\t13\t255\t1\t1");
        assert_eq!((table.width, table.height), (15, 26));
    }

    #[test]
    fn dresses_with_faces() {
        let info = SpriteInfo::parse(INFO.as_bytes());
        let first = info.variants(false);
        assert_eq!(first.len(), 2);
        assert_eq!(first[0].name, "A diff 1 face 1");
        assert_eq!(first[0].layers, ["body", "shade", "smile"]);
        assert_eq!(info.variants(true).len(), 4);
        assert_eq!(SpriteInfo::default().variants(false), [Variant::default()]);
    }

    #[test]
    fn layers_are_drawn_from_the_bottom() {
        let table = LayerTable::parse(TABLE.as_bytes());
        let picture = |width, channels, pixels: &[u8]| Picture {
            width,
            height: 1,
            channels,
            pixels: pixels.to_vec(),
        };
        let pictures = HashMap::from([
            (7, picture(1, 4, &[128, 128, 128, 255])),
            (8, picture(2, 3, &[200, 100, 0, 200, 100, 0])),
        ]);
        let all = ["body".to_owned(), "shade".to_owned()];
        let sprite = compose(&table, &all, &pictures).unwrap();
        assert_eq!(sprite.pixels, [200, 100, 0, 255, 100, 50, 0, 255]);
        let sprite = compose(&table, &all[1..], &pictures).unwrap();
        assert_eq!(sprite.pixels, [0; 8]);
    }
}
