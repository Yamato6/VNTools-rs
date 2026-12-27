//! Character maps for a patched font.
//!
//! Shift-JIS has no accented Latin letters. A character map (the format of
//! the Python VNTools: `á=ｱ` per line) writes them as characters it has,
//! which a patched font draws as the accented letter. Text exported with a
//! map shows the accented letters again.

/// A character map: each original (one or more characters) is written as
/// its replacement, which a patched font draws as the original. Longer
/// originals are tried first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CharMap {
    /// Longest original first; equal lengths in file order.
    pairs: Vec<(String, String)>,
    /// The same pairs the other way round, for exported text.
    reverse: Vec<(String, String)>,
    /// The pairs in file order (a repeated original keeps its first place
    /// and its last replacement).
    in_order: Vec<(String, String)>,
}

impl CharMap {
    /// Reads a map in the Python VNTools' format: `original=replacement`
    /// per line, the first `=` after the first character splitting them
    /// (so `==X` maps `=`); blank lines and lines starting with `#` are
    /// skipped. A replacement must exist in Shift-JIS.
    pub fn parse(text: &str) -> Result<CharMap, String> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let mut pairs: Vec<(String, String)> = Vec::new();
        for (n, line) in text.lines().enumerate() {
            let n = n + 1;
            if line.trim().is_empty() || line.trim_start().starts_with('#') {
                continue;
            }
            let first = line.chars().next().map_or(0, char::len_utf8);
            let Some(at) = line[first..].find('=').map(|i| i + first) else {
                return Err(format!(
                    "character map, line {n}: expected 'original=replacement'"
                ));
            };
            let (src, dst) = (&line[..at], &line[at + 1..]);
            if dst.is_empty() {
                return Err(format!("character map, line {n}: empty pair"));
            }
            if encode_sjis(dst).is_none() {
                return Err(format!(
                    "character map, line {n}: {dst:?} does not exist in Shift-JIS"
                ));
            }
            match pairs.iter_mut().find(|(s, _)| s == src) {
                Some(pair) => pair.1 = dst.to_string(),
                None => pairs.push((src.to_string(), dst.to_string())),
            }
        }
        let mut reverse: Vec<(String, String)> = Vec::new();
        for (src, dst) in &pairs {
            match reverse.iter_mut().find(|(d, _)| d == dst) {
                Some(pair) => pair.1.clone_from(src),
                None => reverse.push((dst.clone(), src.clone())),
            }
        }
        let by_length = |p: &Vec<(String, String)>| {
            let mut p = p.clone();
            p.sort_by_key(|(k, _)| std::cmp::Reverse(k.chars().count()));
            p
        };
        Ok(CharMap {
            pairs: by_length(&pairs),
            reverse: by_length(&reverse),
            in_order: pairs,
        })
    }

    pub fn is_empty(&self) -> bool {
        self.pairs.is_empty()
    }

    /// `(original, replacement)` pairs in file order.
    pub fn pairs_in_order(&self) -> &[(String, String)] {
        &self.in_order
    }

    fn replace(pairs: &[(String, String)], text: &str, used: &mut Vec<String>) -> String {
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        'outer: while let Some(c) = rest.chars().next() {
            for (from, to) in pairs {
                if let Some(after) = rest.strip_prefix(from.as_str()) {
                    out.push_str(to);
                    if !used.contains(from) {
                        used.push(from.clone());
                    }
                    rest = after;
                    continue 'outer;
                }
            }
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
        out
    }

    /// A translation as written into the script, and the originals that
    /// were replaced.
    pub fn apply(&self, text: &str) -> (String, Vec<String>) {
        let mut used = Vec::new();
        let out = Self::replace(&self.pairs, text, &mut used);
        used.sort();
        (out, used)
    }

    /// A script's text as the translator writes it (replacements turned
    /// back into their originals).
    pub fn reverse(&self, text: &str) -> String {
        Self::replace(&self.reverse, text, &mut Vec::new())
    }
}

/// Shift-JIS bytes of a text, if it has them all.
pub fn encode_sjis(text: &str) -> Option<Vec<u8>> {
    let (bytes, _, errors) = encoding_rs::SHIFT_JIS.encode(text);
    (!errors).then(|| bytes.into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn charmaps() {
        let map = CharMap::parse("\u{feff}# accents\ná=ｱ\n\né=ｲ\n==＝\nll=ｳ\nl=ｴ\n").unwrap();
        assert_eq!(map.apply("Él está allí, =").0, "Éｴ estｱ aｳí, ＝");
        let (text, used) = map.apply("allá");
        assert_eq!(
            (text.as_str(), used),
            ("aｳｱ", vec!["ll".into(), "á".into()])
        );
        assert_eq!(map.reverse("aｳｱ"), "allá");
        assert!(CharMap::parse("x\n").unwrap_err().contains("line 1"));
        assert!(CharMap::parse("a=\n").unwrap_err().contains("empty"));
        assert!(CharMap::parse("a=ñ\n").unwrap_err().contains("Shift-JIS"));
    }
}
