//! The text files of the Python VNTools, imported into PO catalogs.

use std::collections::BTreeMap;

/// Reads a text file of the Python VNTools (`ID|0xADDRESS|TEXT` per line,
/// the address of the string in the original script, `\n`, `\r` and `\\`
/// escaped). Blank lines and lines starting with `#` or `<` (comments and
/// `<part>` tags) are skipped. Returns the texts by address (a later line
/// wins) and warnings for lines that could not be read.
pub fn read_txt(text: &str) -> (BTreeMap<u32, String>, Vec<String>) {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut texts = BTreeMap::new();
    let mut warnings = Vec::new();
    for (n, line) in text.split('\n').enumerate() {
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() || line.starts_with('#') || line.trim_start().starts_with('<') {
            continue;
        }
        let mut parts = line.splitn(3, '|');
        let (Some(id), Some(addr), Some(body)) = (parts.next(), parts.next(), parts.next()) else {
            warnings.push(format!("line {}: not ID|ADDRESS|TEXT", n + 1));
            continue;
        };
        let addr = match addr.get(..2) {
            Some(p) if p.eq_ignore_ascii_case("0x") => u32::from_str_radix(&addr[2..], 16).ok(),
            _ => addr.parse().ok(),
        };
        let (Some(addr), Ok(_)) = (addr, id.parse::<i64>()) else {
            warnings.push(format!("line {}: bad ID or address", n + 1));
            continue;
        };
        texts.insert(addr, unescape(body));
    }
    (texts, warnings)
}

/// Undoes the Python VNTools' escapes: `\n`, `\r`, `\\`; any other
/// backslash is kept.
pub fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn python_text_files() {
        let (texts, warnings) = read_txt(
            "\u{feff}# Part: 1\n<part name=\"a\">\n0000|0x0000000A|Hi\\nthere\\\\ \\t\r\n0001|zz|x\nbad\n",
        );
        assert_eq!(texts.get(&10).map(String::as_str), Some("Hi\nthere\\ \\t"));
        assert_eq!(warnings.len(), 2);
    }
}
