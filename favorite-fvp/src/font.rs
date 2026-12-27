//! A TrueType or OpenType font patched for a character map
//! ([`crate::text::CharMap`]): each replacement character is drawn with the
//! glyph of its original, so `ｱ` written for `á` shows `á`, in the font's
//! own style and width.
//!
//! Only the Unicode `cmap` subtables of format 4 and 12 change (the others,
//! such as the format 14 variation sequences and the Macintosh table, are
//! kept as they are), and the `name` table when the family is renamed.
//! Every other table is copied byte for byte; the table checksums and the
//! `head` checksum adjustment are recomputed.

use std::collections::BTreeMap;

use thiserror::Error;

use crate::text::CharMap;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum FontError {
    #[error("not a TrueType or OpenType font: {0}")]
    Malformed(&'static str),
    #[error("font collections (.ttc) are not supported")]
    Collection,
    #[error("the font has no Unicode cmap subtable of format 4 or 12")]
    NoUnicodeCmap,
    #[error("the character map is empty")]
    EmptyMap,
    #[error("for the font, each pair must be one character each: {0:?}={1:?}")]
    NotOneCharacter(String, String),
    #[error("the font does not have {0:?} (U+{code:04X})", code = *.0 as u32)]
    MissingCharacter(char),
    #[error("the family name must be plain ASCII")]
    FamilyNotAscii,
    #[error("the {0} table would be too large")]
    TooLarge(&'static str),
}

/// One replacement made: `replacement` now shows the glyph of `original`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub original: char,
    pub replacement: char,
    pub glyph: u32,
}

fn u16_at(d: &[u8], at: usize) -> Result<u16, FontError> {
    d.get(at..at + 2)
        .map(|b| u16::from_be_bytes([b[0], b[1]]))
        .ok_or(FontError::Malformed("a table ends early"))
}

fn u32_at(d: &[u8], at: usize) -> Result<u32, FontError> {
    d.get(at..at + 4)
        .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
        .ok_or(FontError::Malformed("a table ends early"))
}

/// The tables of an sfnt, by tag (the order of the rebuilt directory).
struct Sfnt {
    version: u32,
    tables: BTreeMap<[u8; 4], Vec<u8>>,
}

impl Sfnt {
    fn parse(data: &[u8]) -> Result<Sfnt, FontError> {
        let version = u32_at(data, 0)?;
        if &version.to_be_bytes() == b"ttcf" {
            return Err(FontError::Collection);
        }
        if version != 0x0001_0000
            && &version.to_be_bytes() != b"OTTO"
            && &version.to_be_bytes() != b"true"
        {
            return Err(FontError::Malformed("unknown sfnt version"));
        }
        let count = u16_at(data, 4)? as usize;
        let mut tables = BTreeMap::new();
        for i in 0..count {
            let at = 12 + 16 * i;
            let tag: [u8; 4] = data
                .get(at..at + 4)
                .ok_or(FontError::Malformed("table directory ends early"))?
                .try_into()
                .unwrap();
            let offset = u32_at(data, at + 8)? as usize;
            let length = u32_at(data, at + 12)? as usize;
            let body = offset
                .checked_add(length)
                .and_then(|end| data.get(offset..end))
                .ok_or(FontError::Malformed("a table lies outside the file"))?;
            tables.insert(tag, body.to_vec());
        }
        Ok(Sfnt { version, tables })
    }

    fn to_bytes(&self) -> Vec<u8> {
        let count = self.tables.len();
        let mut pow = 1usize;
        let mut selector = 0u16;
        while pow * 2 <= count {
            pow *= 2;
            selector += 1;
        }
        let search_range = (pow * 16) as u16;
        let mut out = Vec::new();
        out.extend_from_slice(&self.version.to_be_bytes());
        out.extend_from_slice(&(count as u16).to_be_bytes());
        out.extend_from_slice(&search_range.to_be_bytes());
        out.extend_from_slice(&selector.to_be_bytes());
        out.extend_from_slice(&((count * 16) as u16 - search_range).to_be_bytes());
        let mut offset = 12 + 16 * count;
        let mut head_at = None;
        let mut bodies = Vec::new();
        for (tag, body) in &self.tables {
            let mut body = body.clone();
            if tag == b"head" && body.len() >= 12 {
                body[8..12].fill(0);
                head_at = Some(offset + 8);
            }
            out.extend_from_slice(tag);
            out.extend_from_slice(&checksum(&body).to_be_bytes());
            out.extend_from_slice(&(offset as u32).to_be_bytes());
            out.extend_from_slice(&(body.len() as u32).to_be_bytes());
            offset += body.len().next_multiple_of(4);
            bodies.push(body);
        }
        for mut body in bodies {
            body.resize(body.len().next_multiple_of(4), 0);
            out.extend_from_slice(&body);
        }
        if let Some(at) = head_at {
            let adjustment = 0xB1B0_AFBAu32.wrapping_sub(checksum(&out));
            out[at..at + 4].copy_from_slice(&adjustment.to_be_bytes());
        }
        out
    }
}

/// The sum of a table's big-endian u32s, zero-padded.
fn checksum(data: &[u8]) -> u32 {
    data.chunks(4).fold(0u32, |sum, c| {
        let mut word = [0u8; 4];
        word[..c.len()].copy_from_slice(c);
        sum.wrapping_add(u32::from_be_bytes(word))
    })
}

/// Whether an encoding record maps Unicode (as fontTools reads it).
fn is_unicode(platform: u16, encoding: u16) -> bool {
    platform == 0 || (platform == 3 && matches!(encoding, 0 | 1 | 10))
}

/// A format 4 or 12 subtable as a map, with its language field.
fn decode_subtable(d: &[u8]) -> Result<(BTreeMap<u32, u32>, u32), FontError> {
    let mut map = BTreeMap::new();
    match u16_at(d, 0)? {
        4 => {
            let language = u16_at(d, 4)? as u32;
            let segments = u16_at(d, 6)? as usize / 2;
            let ends = 14;
            let starts = ends + 2 * segments + 2;
            let deltas = starts + 2 * segments;
            let ranges = deltas + 2 * segments;
            for s in 0..segments {
                let end = u16_at(d, ends + 2 * s)? as u32;
                let start = u16_at(d, starts + 2 * s)? as u32;
                let delta = u16_at(d, deltas + 2 * s)?;
                let range_at = ranges + 2 * s;
                let range = u16_at(d, range_at)? as usize;
                if start > end {
                    return Err(FontError::Malformed("cmap segment ends before it starts"));
                }
                for code in start..=end.min(0xFFFE) {
                    let glyph = if range == 0 {
                        (code as u16).wrapping_add(delta)
                    } else {
                        let at = range_at + range + 2 * (code - start) as usize;
                        match u16_at(d, at)? {
                            0 => 0,
                            g => g.wrapping_add(delta),
                        }
                    };
                    if glyph != 0 {
                        map.insert(code, glyph as u32);
                    }
                }
            }
            Ok((map, language))
        }
        12 => {
            let language = u32_at(d, 8)?;
            let groups = u32_at(d, 12)? as usize;
            for g in 0..groups {
                let at = 16 + 12 * g;
                let (start, end, glyph) = (u32_at(d, at)?, u32_at(d, at + 4)?, u32_at(d, at + 8)?);
                if start > end || end > 0x10FFFF {
                    return Err(FontError::Malformed("bad cmap group"));
                }
                for code in start..=end {
                    map.insert(code, glyph + (code - start));
                }
            }
            Ok((map, language))
        }
        _ => unreachable!("only formats 4 and 12 are decoded"),
    }
}

/// A format 4 subtable: one segment per run of consecutive codes, with
/// `idDelta` when the glyphs follow the codes, else split into such runs or
/// given a glyph array, whichever is smaller.
fn encode_format4(map: &BTreeMap<u32, u32>, language: u32) -> Result<Vec<u8>, FontError> {
    // (start, end, delta or glyph list)
    enum Seg {
        Delta(u16, u16, u16),
        Array(u16, u16, Vec<u16>),
    }
    let codes: Vec<(u16, u16)> = map
        .iter()
        .filter(|&(&c, &g)| c < 0xFFFF && g <= 0xFFFF)
        .map(|(&c, &g)| (c as u16, g as u16))
        .collect();
    let mut segs = Vec::new();
    let mut i = 0;
    while i < codes.len() {
        let mut j = i + 1;
        while j < codes.len() && codes[j].0 == codes[j - 1].0 + 1 {
            j += 1;
        }
        let run = &codes[i..j];
        // Pieces where glyph - code is constant.
        let mut pieces = Vec::new();
        let mut k = 0;
        while k < run.len() {
            let delta = run[k].1.wrapping_sub(run[k].0);
            let mut m = k + 1;
            while m < run.len() && run[m].1.wrapping_sub(run[m].0) == delta {
                m += 1;
            }
            pieces.push(Seg::Delta(run[k].0, run[m - 1].0, delta));
            k = m;
        }
        if pieces.len() * 8 <= 8 + 2 * run.len() {
            segs.extend(pieces);
        } else {
            segs.push(Seg::Array(
                run[0].0,
                run[run.len() - 1].0,
                run.iter().map(|p| p.1).collect(),
            ));
        }
        i = j;
    }
    segs.push(Seg::Delta(0xFFFF, 0xFFFF, 1));

    let n = segs.len();
    let mut pow = 1usize;
    let mut selector = 0u16;
    while pow * 2 <= n {
        pow *= 2;
        selector += 1;
    }
    let mut ends = Vec::new();
    let mut starts = Vec::new();
    let mut deltas = Vec::new();
    let mut ranges = Vec::new();
    let mut glyphs: Vec<u16> = Vec::new();
    for (s, seg) in segs.iter().enumerate() {
        match seg {
            Seg::Delta(a, b, d) => {
                starts.push(*a);
                ends.push(*b);
                deltas.push(*d);
                ranges.push(0u16);
            }
            Seg::Array(a, b, list) => {
                starts.push(*a);
                ends.push(*b);
                deltas.push(0);
                // From this idRangeOffset word to its glyphs.
                let offset = 2 * (n - s) + 2 * glyphs.len();
                ranges.push(u16::try_from(offset).map_err(|_| FontError::TooLarge("cmap"))?);
                glyphs.extend(list);
            }
        }
    }
    let length = 16 + 8 * n + 2 * glyphs.len();
    let length = u16::try_from(length).map_err(|_| FontError::TooLarge("cmap format 4"))?;
    let mut out = Vec::with_capacity(length as usize);
    for v in [
        4,
        length,
        language as u16,
        (2 * n) as u16,
        (2 * pow) as u16,
        selector,
        (2 * n - 2 * pow) as u16,
    ] {
        out.extend_from_slice(&v.to_be_bytes());
    }
    let put = |list: &[u16], out: &mut Vec<u8>| {
        for v in list {
            out.extend_from_slice(&v.to_be_bytes());
        }
    };
    put(&ends, &mut out);
    out.extend_from_slice(&[0, 0]);
    put(&starts, &mut out);
    put(&deltas, &mut out);
    put(&ranges, &mut out);
    put(&glyphs, &mut out);
    Ok(out)
}

/// A format 12 subtable: one group per run of consecutive codes and glyphs.
fn encode_format12(map: &BTreeMap<u32, u32>, language: u32) -> Vec<u8> {
    // (first code, last code, glyph of the first code)
    let mut groups: Vec<(u32, u32, u32)> = Vec::new();
    for (&c, &g) in map {
        match groups.last_mut() {
            Some((start, end, first)) if *end + 1 == c && *first + (c - *start) == g => *end = c,
            _ => groups.push((c, c, g)),
        }
    }
    let mut out = Vec::with_capacity(16 + 12 * groups.len());
    out.extend_from_slice(&12u16.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&((16 + 12 * groups.len()) as u32).to_be_bytes());
    out.extend_from_slice(&language.to_be_bytes());
    out.extend_from_slice(&(groups.len() as u32).to_be_bytes());
    for (start, end, glyph) in groups {
        for v in [start, end, glyph] {
            out.extend_from_slice(&v.to_be_bytes());
        }
    }
    out
}

/// The cmap with `changes` (replacement code → glyph) in every Unicode
/// subtable of format 4 or 12; the glyph of each original, looked up in
/// the font, is returned with the changes.
fn patch_cmap(cmap: &[u8], pairs: &[(char, char)]) -> Result<(Vec<u8>, Vec<Change>), FontError> {
    let count = u16_at(cmap, 2)? as usize;
    let mut records = Vec::new();
    for i in 0..count {
        let at = 4 + 8 * i;
        records.push((
            u16_at(cmap, at)?,
            u16_at(cmap, at + 2)?,
            u32_at(cmap, at + 4)? as usize,
        ));
    }
    // Subtables by offset (records may share one), patched or kept.
    let mut subtables: BTreeMap<usize, (bool, Vec<u8>)> = BTreeMap::new();
    for &(platform, encoding, offset) in &records {
        let format = u16_at(cmap, offset)?;
        let len = match format {
            0 | 2 | 4 | 6 => u16_at(cmap, offset + 2)? as usize,
            8 | 10 | 12 | 13 => u32_at(cmap, offset + 4)? as usize,
            14 => u32_at(cmap, offset + 2)? as usize,
            _ => return Err(FontError::Malformed("unknown cmap subtable format")),
        };
        let body = offset
            .checked_add(len)
            .and_then(|end| cmap.get(offset..end))
            .ok_or(FontError::Malformed(
                "a cmap subtable lies outside the table",
            ))?;
        let unicode = is_unicode(platform, encoding) && matches!(format, 4 | 12);
        let entry = subtables.entry(offset).or_insert((false, body.to_vec()));
        entry.0 |= unicode;
    }
    let decoded: BTreeMap<usize, (BTreeMap<u32, u32>, u32)> = subtables
        .iter()
        .filter(|(_, (unicode, _))| *unicode)
        .map(|(&offset, (_, body))| Ok((offset, decode_subtable(body)?)))
        .collect::<Result<_, FontError>>()?;
    if decoded.is_empty() {
        return Err(FontError::NoUnicodeCmap);
    }
    // The fullest map (format 12 when there is one) to look glyphs up.
    let best = decoded
        .values()
        .max_by_key(|(map, _)| map.len())
        .map(|(map, _)| map)
        .unwrap();
    let mut changes = Vec::new();
    for &(original, replacement) in pairs {
        let glyph = *best
            .get(&(original as u32))
            .ok_or(FontError::MissingCharacter(original))?;
        changes.push(Change {
            original,
            replacement,
            glyph,
        });
    }
    for (offset, (mut map, language)) in decoded {
        for c in &changes {
            map.insert(c.replacement as u32, c.glyph);
        }
        let body = if u16_at(&subtables[&offset].1, 0)? == 4 {
            encode_format4(&map, language)?
        } else {
            encode_format12(&map, language)
        };
        subtables.get_mut(&offset).unwrap().1 = body;
    }
    // Header, records, then the subtables in their old order.
    let mut out = Vec::new();
    out.extend_from_slice(&cmap[..4]);
    let mut at = 4 + 8 * count;
    let mut new_offset = BTreeMap::new();
    for (&offset, (_, body)) in &subtables {
        new_offset.insert(offset, at);
        at += body.len();
    }
    for &(platform, encoding, offset) in &records {
        out.extend_from_slice(&platform.to_be_bytes());
        out.extend_from_slice(&encoding.to_be_bytes());
        let o = u32::try_from(new_offset[&offset]).map_err(|_| FontError::TooLarge("cmap"))?;
        out.extend_from_slice(&o.to_be_bytes());
    }
    for (_, body) in subtables.values() {
        out.extend_from_slice(body);
    }
    Ok((out, changes))
}

/// A name record and its decoded string.
struct NameRecord {
    ids: [u16; 4],
    text: Option<String>,
    raw: Vec<u8>,
}

fn decode_name(platform: u16, raw: &[u8]) -> Option<String> {
    match platform {
        0 | 3 => {
            let units: Vec<u16> = raw
                .chunks_exact(2)
                .map(|c| u16::from_be_bytes([c[0], c[1]]))
                .collect();
            String::from_utf16(&units).ok()
        }
        1 if raw.is_ascii() => Some(String::from_utf8(raw.to_vec()).unwrap()),
        _ => None,
    }
}

fn encode_name(platform: u16, text: &str) -> Vec<u8> {
    match platform {
        1 => text.as_bytes().to_vec(),
        _ => text.encode_utf16().flat_map(u16::to_be_bytes).collect(),
    }
}

/// The name table with the family renamed as the Python tool does: in the
/// family, unique id, full name, typographic family and compatible full
/// names (ids 1, 3, 4, 16, 18) the old family becomes the new one (or the
/// whole name does, when it does not hold it), and the PostScript name
/// (id 6) becomes the family without spaces, `+` as `Plus`, `-Regular`.
fn rename(name: &[u8], family: &str) -> Result<Vec<u8>, FontError> {
    if !family.is_ascii() {
        return Err(FontError::FamilyNotAscii);
    }
    let format = u16_at(name, 0)?;
    let count = u16_at(name, 2)? as usize;
    let storage = u16_at(name, 4)? as usize;
    let string = |at: usize| -> Result<Vec<u8>, FontError> {
        let len = u16_at(name, at)? as usize;
        let off = storage + u16_at(name, at + 2)? as usize;
        name.get(off..off + len)
            .map(<[u8]>::to_vec)
            .ok_or(FontError::Malformed("a name lies outside the table"))
    };
    let mut records = Vec::with_capacity(count);
    for i in 0..count {
        let at = 6 + 12 * i;
        let ids = [
            u16_at(name, at)?,
            u16_at(name, at + 2)?,
            u16_at(name, at + 4)?,
            u16_at(name, at + 6)?,
        ];
        let raw = string(at + 8)?;
        records.push(NameRecord {
            text: decode_name(ids[0], &raw),
            ids,
            raw,
        });
    }
    let mut lang_tags = Vec::new();
    if format == 1 {
        let tags = u16_at(name, 6 + 12 * count)? as usize;
        for i in 0..tags {
            lang_tags.push(string(6 + 12 * count + 2 + 4 * i)?);
        }
    }
    // fontTools' debug name: the first English one, else the last readable.
    let mut family_records = records.iter().filter(|r| r.ids[3] == 1 && r.text.is_some());
    let old = family_records
        .clone()
        .find(|r| matches!((r.ids[0], r.ids[2]), (1, 0) | (3, 0x409)))
        .or_else(|| family_records.next_back())
        .and_then(|r| r.text.clone());
    let ps_name = format!("{}-Regular", family.replace(' ', "").replace('+', "Plus"));
    for r in &mut records {
        let text = match r.ids[3] {
            1 | 3 | 4 | 16 | 18 => match (&old, &r.text) {
                (Some(old), Some(t)) if !old.is_empty() && t.contains(old.as_str()) => {
                    t.replace(old.as_str(), family)
                }
                _ => family.to_string(),
            },
            6 => ps_name.clone(),
            _ => continue,
        };
        r.raw = encode_name(r.ids[0], &text);
    }
    let header = 6
        + 12 * count
        + if format == 1 {
            2 + 4 * lang_tags.len()
        } else {
            0
        };
    let mut out = Vec::new();
    let mut store = Vec::new();
    let mut push = |raw: &[u8], out: &mut Vec<u8>| -> Result<(), FontError> {
        let len = u16::try_from(raw.len()).map_err(|_| FontError::TooLarge("name"))?;
        let off = u16::try_from(store.len()).map_err(|_| FontError::TooLarge("name"))?;
        out.extend_from_slice(&len.to_be_bytes());
        out.extend_from_slice(&off.to_be_bytes());
        store.extend_from_slice(raw);
        Ok(())
    };
    out.extend_from_slice(&format.to_be_bytes());
    out.extend_from_slice(&(count as u16).to_be_bytes());
    out.extend_from_slice(
        &u16::try_from(header)
            .map_err(|_| FontError::TooLarge("name"))?
            .to_be_bytes(),
    );
    for r in &records {
        for v in r.ids {
            out.extend_from_slice(&v.to_be_bytes());
        }
        push(&r.raw, &mut out)?;
    }
    if format == 1 {
        out.extend_from_slice(&(lang_tags.len() as u16).to_be_bytes());
        for tag in &lang_tags {
            push(tag, &mut out)?;
        }
    }
    out.extend_from_slice(&store);
    Ok(out)
}

/// The pairs of a map as single characters, in file order.
fn single_pairs(charmap: &CharMap) -> Result<Vec<(char, char)>, FontError> {
    if charmap.is_empty() {
        return Err(FontError::EmptyMap);
    }
    charmap
        .pairs_in_order()
        .iter()
        .map(|(src, dst)| {
            let mut s = src.chars();
            let mut d = dst.chars();
            match (s.next(), s.next(), d.next(), d.next()) {
                (Some(a), None, Some(b), None) => Ok((a, b)),
                _ => Err(FontError::NotOneCharacter(src.clone(), dst.clone())),
            }
        })
        .collect()
}

/// Patches a font for a character map, renaming its family if `family`
/// is given. Returns the font and the changes made.
pub fn patch(
    font: &[u8],
    charmap: &CharMap,
    family: Option<&str>,
) -> Result<(Vec<u8>, Vec<Change>), FontError> {
    let pairs = single_pairs(charmap)?;
    let mut sfnt = Sfnt::parse(font)?;
    let cmap = sfnt.tables.get(b"cmap").ok_or(FontError::NoUnicodeCmap)?;
    let (cmap, changes) = patch_cmap(cmap, &pairs)?;
    sfnt.tables.insert(*b"cmap", cmap);
    if let Some(family) = family {
        let name = sfnt
            .tables
            .get(b"name")
            .ok_or(FontError::Malformed("no name table"))?;
        let name = rename(name, family)?;
        sfnt.tables.insert(*b"name", name);
    }
    Ok((sfnt.to_bytes(), changes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(pairs: &[(u32, u32)]) -> BTreeMap<u32, u32> {
        pairs.iter().copied().collect()
    }

    #[test]
    fn format4_round_trips_deltas_and_arrays() {
        // A run with glyphs in order (delta), a run in no order (array),
        // and codes apart.
        let m = map(&[
            (0x41, 10),
            (0x42, 11),
            (0x43, 12),
            (0x61, 50),
            (0x62, 7),
            (0x63, 90),
            (0x64, 3),
            (0x3042, 200),
            (0xFF71, 5),
            (0x1F600, 9), // not in the BMP: format 12 only
        ]);
        let bytes = encode_format4(&m, 0).unwrap();
        let (back, language) = decode_subtable(&bytes).unwrap();
        let mut bmp = m.clone();
        bmp.remove(&0x1F600);
        assert_eq!((back, language), (bmp, 0));
        let bytes = encode_format12(&m, 0);
        assert_eq!(decode_subtable(&bytes).unwrap().0, m);
        // Groups: 41-43, 61, 62, 63, 64, 3042, FF71, 1F600.
        assert_eq!(u32_at(&bytes, 12).unwrap(), 8);
    }

    /// A font with a `head`, a cmap (format 4 shared by two records, format
    /// 12, a Macintosh format 0 kept as is) and a name table.
    fn font() -> Vec<u8> {
        let m = map(&[(0x61, 1), (0xE1, 2), (0xF1, 3), (0xFF71, 4)]);
        let f4 = encode_format4(&m, 0).unwrap();
        let f12 = encode_format12(&m, 0);
        let mut mac = vec![0u8; 6];
        mac[2..4].copy_from_slice(&(6u16 + 256).to_be_bytes());
        mac.extend(std::iter::repeat_n(0, 256));
        let records = [(0u16, 3u16, 0usize), (3, 1, 0), (3, 10, 1), (1, 0, 2)];
        let bodies = [&f4, &f12, &mac];
        let mut cmap = vec![0, 0, 0, records.len() as u8];
        let mut offsets = vec![4 + 8 * records.len()];
        for b in &bodies {
            offsets.push(offsets.last().unwrap() + b.len());
        }
        for (p, e, b) in records {
            cmap.extend_from_slice(&p.to_be_bytes());
            cmap.extend_from_slice(&e.to_be_bytes());
            cmap.extend_from_slice(&(offsets[b] as u32).to_be_bytes());
        }
        for b in bodies {
            cmap.extend_from_slice(b);
        }

        let names: [(u16, u16, u16, u16, &str); 4] = [
            (1, 0, 0, 1, "Base"),
            (3, 1, 0x409, 1, "Base"),
            (3, 1, 0x409, 4, "Base Regular"),
            (3, 1, 0x409, 6, "Base-Regular"),
        ];
        let mut name = vec![0, 0, 0, names.len() as u8];
        name.extend_from_slice(&(6 + 12 * names.len() as u16).to_be_bytes());
        let mut store = Vec::new();
        for (p, e, l, id, text) in names {
            let raw = encode_name(p, text);
            for v in [p, e, l, id, raw.len() as u16, store.len() as u16] {
                name.extend_from_slice(&v.to_be_bytes());
            }
            store.extend(raw);
        }
        name.extend(store);

        let mut head = vec![0u8; 54];
        head[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
        Sfnt {
            version: 0x0001_0000,
            tables: BTreeMap::from([(*b"cmap", cmap), (*b"head", head), (*b"name", name)]),
        }
        .to_bytes()
    }

    fn cmaps(font: &[u8]) -> Vec<(u16, u16, Vec<u8>)> {
        let sfnt = Sfnt::parse(font).unwrap();
        let cmap = &sfnt.tables[b"cmap"];
        (0..u16_at(cmap, 2).unwrap() as usize)
            .map(|i| {
                let at = 4 + 8 * i;
                let off = u32_at(cmap, at + 4).unwrap() as usize;
                (
                    u16_at(cmap, at).unwrap(),
                    u16_at(cmap, at + 2).unwrap(),
                    cmap[off..].to_vec(),
                )
            })
            .collect()
    }

    #[test]
    fn patch_maps_replacements_to_the_originals() {
        let base = font();
        assert_eq!(checksum(&base), 0xB1B0_AFBA);
        let charmap = CharMap::parse("á=ｱ\nñ=ｲ\n").unwrap();
        let (out, changes) = patch(&base, &charmap, None).unwrap();
        assert_eq!(checksum(&out), 0xB1B0_AFBA);
        assert_eq!(
            changes,
            [
                Change {
                    original: 'á',
                    replacement: 'ｱ',
                    glyph: 2
                },
                Change {
                    original: 'ñ',
                    replacement: 'ｲ',
                    glyph: 3
                },
            ]
        );
        let tables = cmaps(&out);
        for (platform, _, body) in &tables[..3] {
            let (m, _) = decode_subtable(body).unwrap();
            assert_eq!(
                (m[&0xFF71], m[&0xFF72], m[&0x61]),
                (2, 3, 1),
                "platform {platform}"
            );
        }
        // Shared subtables stay shared; the Macintosh one is untouched.
        let sfnt = Sfnt::parse(&out).unwrap();
        let cmap = &sfnt.tables[b"cmap"];
        assert_eq!(u32_at(cmap, 8).unwrap(), u32_at(cmap, 16).unwrap());
        assert_eq!(tables[3].2[..6], [0, 0, 1, 6, 0, 0]);
        assert_eq!(
            Sfnt::parse(&out).unwrap().tables[b"name"],
            Sfnt::parse(&base).unwrap().tables[b"name"]
        );
    }

    #[test]
    fn rename_follows_the_python_tool() {
        let charmap = CharMap::parse("á=ｱ\n").unwrap();
        let (out, _) = patch(&font(), &charmap, Some("Base ES+")).unwrap();
        let name = &Sfnt::parse(&out).unwrap().tables[b"name"];
        let texts: Vec<String> = (0..4)
            .map(|i| {
                let at = 6 + 12 * i;
                let len = u16_at(name, at + 8).unwrap() as usize;
                let off =
                    u16_at(name, 4).unwrap() as usize + u16_at(name, at + 10).unwrap() as usize;
                decode_name(u16_at(name, at).unwrap(), &name[off..off + len]).unwrap()
            })
            .collect();
        assert_eq!(
            texts,
            [
                "Base ES+",
                "Base ES+",
                "Base ES+ Regular",
                "BaseESPlus-Regular"
            ]
        );
        assert_eq!(
            patch(&font(), &charmap, Some("Báse")).unwrap_err(),
            FontError::FamilyNotAscii
        );
    }

    #[test]
    fn errors() {
        let base = font();
        let missing = CharMap::parse("é=ｱ\n").unwrap();
        assert_eq!(
            patch(&base, &missing, None).unwrap_err(),
            FontError::MissingCharacter('é')
        );
        let long = CharMap::parse("ll=ｱ\n").unwrap();
        assert!(matches!(
            patch(&base, &long, None),
            Err(FontError::NotOneCharacter(..))
        ));
        assert_eq!(
            patch(&base, &CharMap::default(), None).unwrap_err(),
            FontError::EmptyMap
        );
        assert_eq!(
            patch(b"ttcf\0\0\0\0", &missing, None).unwrap_err(),
            FontError::Collection
        );
        assert!(patch(&base[..40], &missing, None).is_err());
    }
}
