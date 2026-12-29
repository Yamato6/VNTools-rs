//! The game's passphrase, and the key it gives.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use encoding_rs::SHIFT_JIS;

use crate::cipher::Cipher;

/// The key of the passphrase when the program has no `KEY_CODE` resource.
const DEFAULT_CODE_KEY: &[u8] = b"windmill";

/// The game's key: a CRC-32 of the passphrase, high bit first, inverted at
/// each byte. `None` if Shift-JIS lacks one of its characters.
pub fn key_from_passphrase(passphrase: &str) -> Option<u32> {
    let (bytes, _, lossy) = SHIFT_JIS.encode(passphrase);
    (!lossy).then(|| {
        bytes.iter().fold(u32::MAX, |key, &byte| {
            let mut crc = key ^ u32::from(byte) << 24;
            for _ in 0..8 {
                crc = crc << 1 ^ if crc >> 31 == 1 { 0x04c1_1db7 } else { 0 };
            }
            !crc
        })
    })
}

/// A passphrase and the file it was found in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Passphrase {
    pub text: String,
    pub source: PathBuf,
}

/// Looks for the passphrase in a game folder: in its programs, by name, and
/// then in `config\startup.xml` or `startup.xml`.
pub fn find_passphrase(folder: &Path) -> io::Result<Option<Passphrase>> {
    let mut programs = Vec::new();
    for item in fs::read_dir(folder)? {
        let path = item?.path();
        let is_program = path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"));
        if is_program && path.is_file() {
            programs.push(path);
        }
    }
    programs.sort_by_cached_key(|path| path.to_string_lossy().to_lowercase());
    let settings = [
        folder.join("config").join("startup.xml"),
        folder.join("startup.xml"),
    ];
    let candidates = (programs.into_iter().map(|path| (path, true)))
        .chain(settings.into_iter().map(|path| (path, false)));
    for (source, is_program) in candidates {
        // One that cannot be read must not hide the others.
        let Ok(data) = fs::read(&source) else {
            continue;
        };
        let text = if is_program {
            passphrase_from_program(&data)
        } else {
            passphrase_from_startup(&data)
        };
        if let Some(text) = text {
            return Ok(Some(Passphrase { text, source }));
        }
    }
    Ok(None)
}

/// The passphrase in the resources of the game's program: `V_CODE2/DATA`,
/// encrypted with `KEY_CODE/KEY`.
pub fn passphrase_from_program(program: &[u8]) -> Option<String> {
    let mut code = resource(program, "V_CODE2", "DATA")?.to_vec();
    let key = match resource(program, "KEY_CODE", "KEY") {
        Some(key) if !key.is_empty() => key.iter().map(|b| b ^ 0xcd).collect(),
        _ => DEFAULT_CODE_KEY.to_vec(),
    };
    Cipher::new(&key)?.decipher(&mut code);
    let end = code.iter().position(|&b| b == 0).unwrap_or(code.len());
    let text = SHIFT_JIS.decode_without_bom_handling_and_without_replacement(&code[..end])?;
    (!text.is_empty()).then(|| text.into_owned())
}

/// The passphrase in the `<v_code>` element of `startup.xml`.
pub fn passphrase_from_startup(xml: &[u8]) -> Option<String> {
    let xml = String::from_utf8_lossy(xml);
    let (_, rest) = xml.split_once("<v_code>")?;
    let (text, _) = rest.split_once("</v_code>")?;
    let text = text.trim();
    (!text.is_empty() && !text.contains(char::is_whitespace) && !text.contains('<'))
        .then(|| text.to_owned())
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    let bytes = data.get(at..at.checked_add(2)?)?;
    Some(u16::from_le_bytes(bytes.try_into().ok()?))
}

fn u32_at(data: &[u8], at: usize) -> Option<usize> {
    let bytes = data.get(at..at.checked_add(4)?)?;
    usize::try_from(u32::from_le_bytes(bytes.try_into().ok()?)).ok()
}

/// Set in a resource directory when an offset leads to a name or to another
/// directory.
const HIGH_BIT: usize = 0x8000_0000;

/// A resource of a PE program whose type and name are both text, in its
/// first language.
fn resource<'a>(program: &'a [u8], kind: &str, name: &str) -> Option<&'a [u8]> {
    let pe = u32_at(program, 0x3c)?;
    if program.get(pe..pe.checked_add(4)?)? != b"PE\0\0" {
        return None;
    }
    let sections = usize::from(u16_at(program, pe + 6)?);
    let optional_size = usize::from(u16_at(program, pe + 20)?);
    let optional = pe + 24;
    let directories = match u16_at(program, optional)? {
        0x10b => optional + 96,
        _ => optional + 112,
    };
    let root = u32_at(program, directories + 2 * 8)?;
    if root == 0 {
        return None;
    }
    let file_offset = |address: usize| {
        (0..sections).find_map(|i| {
            let section = optional + optional_size + 40 * i;
            let start = u32_at(program, section + 12)?;
            let size = u32_at(program, section + 8)?.max(u32_at(program, section + 16)?);
            let inside = address.checked_sub(start).filter(|&n| n < size)?;
            u32_at(program, section + 20)?.checked_add(inside)
        })
    };
    let base = file_offset(root)?;
    let kinds = find_in_directory(program, base, 0, Some(kind))?;
    let names = find_in_directory(program, base, kinds & !HIGH_BIT, Some(name))?;
    let data = base.checked_add(find_in_directory(program, base, names & !HIGH_BIT, None)?)?;
    let start = file_offset(u32_at(program, data)?)?;
    let end = start.checked_add(u32_at(program, data.checked_add(4)?)?)?;
    program.get(start..end)
}

/// Where the entry called `name` leads, or the first one without a name to
/// look for. `base` is the start of the resources, `directory` counts from
/// it.
fn find_in_directory(
    program: &[u8],
    base: usize,
    directory: usize,
    name: Option<&str>,
) -> Option<usize> {
    let start = base.checked_add(directory)?.checked_add(16)?;
    let count = usize::from(u16_at(program, start - 4)?) + usize::from(u16_at(program, start - 2)?);
    (0..count).find_map(|i| {
        let entry = start.checked_add(8 * i)?;
        let id = u32_at(program, entry)?;
        let target = u32_at(program, entry + 4)?;
        let Some(name) = name else {
            return Some(target);
        };
        if id & HIGH_BIT == 0 {
            return None;
        }
        let text = base.checked_add(id & !HIGH_BIT)?;
        let len = usize::from(u16_at(program, text)?);
        let same = len == name.encode_utf16().count()
            && (name.encode_utf16().enumerate())
                .all(|(i, unit)| u16_at(program, text + 2 + 2 * i) == Some(unit));
        same.then_some(target)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_is_the_games() {
        assert_eq!(key_from_passphrase("FW-XGHSGKCJ"), Some(0xffe6_95d1));
        assert_eq!(key_from_passphrase("ñ"), None);
    }

    #[test]
    fn startup_xml_gives_the_passphrase() {
        let read = |xml: &str| passphrase_from_startup(xml.as_bytes());
        assert_eq!(
            read("<a>\n<v_code> AB-1 </v_code></a>").as_deref(),
            Some("AB-1")
        );
        for bad in ["", "<v_code>", "<v_code></v_code>", "<v_code>a b</v_code>"] {
            assert_eq!(read(bad), None, "{bad}");
        }
    }

    /// A program with one section, at address 0x1000, of resources.
    fn program(code_key: Option<&[u8]>, code: &[u8]) -> Vec<u8> {
        let mut resources: Vec<(&str, &str, &[u8])> = vec![("V_CODE2", "DATA", code)];
        if let Some(key) = code_key {
            resources.push(("KEY_CODE", "KEY", key));
        }
        // Root, then for each resource 0x100 bytes: two directories, the
        // data entry, the two names and the data.
        let mut section = vec![0u8; 0x100];
        section[12..14].copy_from_slice(&(resources.len() as u16).to_le_bytes());
        for (i, (kind, name, data)) in resources.iter().enumerate() {
            let at = section.len();
            section.resize(at + 0x100, 0);
            let mut put = |at: usize, value: usize| {
                section[at..at + 4].copy_from_slice(&(value as u32).to_le_bytes());
            };
            put(16 + 8 * i, HIGH_BIT | (at + 0x50));
            put(16 + 8 * i + 4, HIGH_BIT | at);
            put(at + 12, 1);
            put(at + 16, HIGH_BIT | (at + 0x70));
            put(at + 20, HIGH_BIT | (at + 0x20));
            put(at + 0x20 + 12, 1 << 16);
            put(at + 0x20 + 16, 1041);
            put(at + 0x20 + 20, at + 0x40);
            put(at + 0x40, 0x1000 + at + 0x90);
            put(at + 0x44, data.len());
            for (at, text) in [(at + 0x50, kind), (at + 0x70, name)] {
                section[at] = text.len() as u8;
                for (i, byte) in text.bytes().enumerate() {
                    section[at + 2 + 2 * i] = byte;
                }
            }
            section[at + 0x90..at + 0x90 + data.len()].copy_from_slice(data);
        }
        let mut file = vec![0u8; 0x200];
        file[0x3c] = 0x40;
        file[0x40..0x44].copy_from_slice(b"PE\0\0");
        file[0x46] = 1;
        file[0x54] = 0xe0;
        file[0x58..0x5a].copy_from_slice(&0x10bu16.to_le_bytes());
        file[0x58 + 96 + 16..][..4].copy_from_slice(&0x1000u32.to_le_bytes());
        let header = 0x58 + 0xe0;
        for (at, value) in [
            (8, section.len()),
            (12, 0x1000),
            (16, section.len()),
            (20, 0x200),
        ] {
            file[header + at..][..4].copy_from_slice(&(value as u32).to_le_bytes());
        }
        file.extend(section);
        file
    }

    #[test]
    fn the_program_gives_the_passphrase() {
        let encrypt = |key: &[u8]| {
            let mut code = *b"AB-1\0\0\0\0";
            Cipher::new(key).unwrap().encipher(&mut code);
            code
        };
        let hidden: Vec<u8> = b"secret".iter().map(|b| b ^ 0xcd).collect();
        let with_key = program(Some(&hidden), &encrypt(b"secret"));
        assert_eq!(passphrase_from_program(&with_key).as_deref(), Some("AB-1"));
        let without = program(None, &encrypt(DEFAULT_CODE_KEY));
        assert_eq!(passphrase_from_program(&without).as_deref(), Some("AB-1"));
        for len in 0..with_key.len() {
            passphrase_from_program(&with_key[..len]); // must not panic
        }
    }
}
