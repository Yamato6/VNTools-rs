//! Checks against a real game install.
//!
//! Set `ADVHD_GAME_DIR` to the CROSS†CHANNEL (WillPlus edition) folder, the
//! one with `CROSSCHANNEL.exe` and the `.arc` packs. Without it these tests
//! are skipped, so CI never needs copyrighted data.

use std::fs::File;
use std::io::{self, BufReader, Read, Write};
use std::path::PathBuf;

use willplus_advhd::arc::{ENTRY_SIZE, TYPE_SIZE, encode_name};
use willplus_advhd::{Arc, ArcWriter, NewMember};

fn game_file(name: &str) -> Option<PathBuf> {
    let dir = std::env::var_os("ADVHD_GAME_DIR")?;
    Some(PathBuf::from(dir).join(name))
}

/// `(pack, members per type)` for the shipped install.
const PACKS: &[(&str, &[(&str, usize)])] = &[
    ("Bgm.arc", &[("OGG", 26)]),
    (
        "Chip.arc",
        &[
            ("ANM", 9),
            ("MOS", 25),
            ("MSK", 134),
            ("PNG", 133),
            ("TBL", 9),
            ("TXT", 1),
            ("WIP", 44),
        ],
    ),
    ("Chip_B.arc", &[("MSK", 181), ("PNG", 181)]),
    ("Chip_E.arc", &[("MSK", 10), ("PNG", 10)]),
    ("Chip_I.arc", &[("MSK", 1), ("PNG", 1)]),
    ("Chip_S.arc", &[("MSK", 31), ("PNG", 31)]),
    ("Chip_T.arc", &[("MSK", 399), ("PNG", 399)]),
    ("Effect.arc", &[("MAT", 9), ("MSK", 1), ("WIP", 9)]),
    ("Rio.arc", &[("WSC", 324)]),
    ("Se.arc", &[("OGG", 120)]),
    ("Voice.arc", &[("OGG", 8704)]),
];

/// A writer that checks every byte against a reader instead of storing it.
struct Compare<R: Read> {
    original: R,
    position: u64,
}

impl<R: Read> Write for Compare<R> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let mut expected = vec![0u8; data.len()];
        self.original.read_exact(&mut expected)?;
        if let Some(i) = expected.iter().zip(data).position(|(a, b)| a != b) {
            panic!("first difference at {:#x}", self.position + i as u64);
        }
        self.position += data.len() as u64;
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn every_member_reads_and_every_pack_rebuilds_byte_for_byte() {
    for &(name, types) in PACKS {
        let Some(path) = game_file(name) else { return };
        let mut arc = Arc::open(&path).unwrap();
        let entries = arc.entries().to_vec();

        // Types in ASCII order with the expected counts.
        let mut counts: Vec<(&str, usize)> = Vec::new();
        for entry in &entries {
            match counts.last_mut() {
                Some((ext, n)) if *ext == entry.ext => *n += 1,
                _ => counts.push((&entry.ext, 1)),
            }
        }
        assert_eq!(counts, types, "{name}");

        // Names sorted by their Shift-JIS bytes within a type, data right
        // after the tables in table order, up to the end of the file.
        let tables = 4 + TYPE_SIZE * types.len() as u64 + ENTRY_SIZE * entries.len() as u64;
        let mut next = tables;
        for pair in entries.windows(2) {
            if pair[0].ext == pair[1].ext {
                let (a, b) = (&pair[0].name, &pair[1].name);
                assert!(
                    encode_name(a).unwrap() < encode_name(b).unwrap(),
                    "{name}: {a} {b}"
                );
            }
        }
        for entry in &entries {
            assert_eq!(entry.offset, next, "{name}: {}", entry.file_name());
            next += entry.size;
        }
        assert_eq!(next, std::fs::metadata(&path).unwrap().len(), "{name}");

        let members = entries
            .iter()
            .map(|e| NewMember {
                name: e.name.clone(),
                ext: e.ext.clone(),
                size: e.size,
            })
            .collect();
        let compare = Compare {
            original: BufReader::new(File::open(&path).unwrap()),
            position: 0,
        };
        let mut writer = ArcWriter::new(compare, members).unwrap();
        for entry in &entries {
            writer.write_member(&arc.read(entry).unwrap()).unwrap();
        }
        let compare = writer.finish().unwrap();
        assert_eq!(compare.position, next, "{name}");
    }
}

#[test]
fn every_wipf_picture_decodes_and_encodes_back() {
    use std::collections::BTreeMap;
    use willplus_advhd::Wipf;

    let mut census: BTreeMap<(String, u16), (usize, usize)> = BTreeMap::new();
    let (mut original, mut ours) = (0, 0);
    for &(name, _) in PACKS {
        let Some(path) = game_file(name) else { return };
        let mut arc = Arc::open(&path).unwrap();
        for entry in arc.entries().to_vec() {
            if !matches!(entry.ext.as_str(), "WIP" | "MSK" | "MOS") {
                continue;
            }
            let data = arc.read(&entry).unwrap();
            let picture = Wipf::read(&data).unwrap_or_else(|e| panic!("{name}: {e}"));
            let count = census.entry((entry.ext.clone(), picture.bpp)).or_default();
            count.0 += 1;
            count.1 += picture.frames.len();
            for frame in &picture.frames {
                assert_eq!(frame.unknown, 0);
                assert_eq!(frame.palette.is_some(), picture.bpp == 8);
            }
            let bytes = picture.write().unwrap();
            assert_eq!(
                Wipf::read(&bytes).unwrap(),
                picture,
                "{}",
                entry.file_name()
            );
            original += data.len();
            ours += bytes.len();
        }
    }
    let census: Vec<_> = census.into_iter().collect();
    assert_eq!(
        census,
        [
            (("MOS".to_owned(), 8), (25, 25)),
            (("MSK".to_owned(), 8), (757, 1046)),
            (("WIP".to_owned(), 24), (53, 741)),
        ],
        "sizes: original {original}, re-encoded {ours}"
    );
}

#[test]
fn every_script_parses_and_rebuilds_byte_for_byte() {
    use std::collections::{BTreeMap, HashSet};
    use willplus_advhd::wsc::{self, Script};

    let Some(path) = game_file("Rio.arc") else {
        return;
    };
    let mut arc = Arc::open(&path).unwrap();
    let entries = arc.entries().to_vec();
    let (mut scripts, mut instrs, mut texts, mut relocated) = (0, 0, 0, 0);
    for entry in entries.iter().filter(|e| e.ext == "WSC") {
        let raw = arc.read(entry).unwrap();
        let script = Script::from_encrypted(&raw).unwrap_or_else(|e| panic!("{}: {e}", entry.name));
        scripts += 1;
        instrs += script.instrs().len();

        // Unchanged: the same bytes, encrypted back to the member.
        let (same, moved) = script.rebuild(&BTreeMap::new()).unwrap();
        assert_eq!(moved, 0, "{}", entry.name);
        assert_eq!(wsc::encrypt(&same), raw, "{}", entry.name);

        // Every text one byte longer: still parses, the same instructions
        // and texts, and every jump lands where its instruction went.
        let grown: BTreeMap<usize, Vec<u8>> = script
            .texts()
            .map(|f| {
                let mut bytes = script.bytes(f).to_vec();
                bytes.push(b'+');
                (f.pos, bytes)
            })
            .collect();
        texts += grown.len();
        let (out, moved) = script.rebuild(&grown).unwrap();
        relocated += moved;
        let again = Script::parse(out).unwrap_or_else(|e| panic!("{}: {e}", entry.name));
        assert_eq!(
            again.instrs().len(),
            script.instrs().len(),
            "{}",
            entry.name
        );
        let starts: HashSet<u64> = again.instrs().iter().map(|i| i.addr as u64).collect();
        for (old, new) in script.instrs().iter().zip(again.instrs()) {
            assert_eq!(old.op, new.op, "{}", entry.name);
            for (f, g) in old.fields.iter().zip(&new.fields) {
                assert_eq!(f.kind, g.kind);
                if f.kind.is_text() {
                    assert_eq!([script.bytes(f), b"+"].concat(), again.bytes(g));
                } else if f.kind.is_address() {
                    let target = new.target(g);
                    assert!(
                        starts.contains(&target) || target == again.data().len() as u64,
                        "{}: jump at {:#x} to {target:#x}",
                        entry.name,
                        new.addr
                    );
                } else if !f.kind.is_string() {
                    assert_eq!(f.value, g.value);
                }
            }
        }
        assert_eq!(again.tail(), script.tail());
    }
    println!("{scripts} scripts, {instrs} instructions, {texts} texts, {relocated} relocated");
    assert_eq!(scripts, 324);
}

#[test]
fn every_text_exports_and_applies() {
    use willplus_advhd::Script;
    use willplus_advhd::text::{self, CharMap, Translation};

    let Some(path) = game_file("Rio.arc") else {
        return;
    };
    let mut arc = Arc::open(&path).unwrap();
    let entries = arc.entries().to_vec();
    let map = CharMap::parse("á=ｱ\né=ｲ\n").unwrap();
    let (mut texts, mut relocated) = (0, 0);
    for entry in entries.iter().filter(|e| e.ext == "WSC") {
        let name = entry.file_name();
        let script = Script::from_encrypted(&arc.read(entry).unwrap()).unwrap();
        let originals: Vec<String> = text::entries(&script).into_iter().map(|e| e.text).collect();

        // Nothing translated: the script is unchanged.
        let mut catalog = text::export(&name, &script, "es", Some(&map));
        let mut empty = Translation::new();
        assert!(empty.add_catalog("x.po", &catalog).is_empty());
        let applied = empty.apply(&name, &script, Some(&map), false).unwrap();
        assert_eq!(applied.data, script.data(), "{name}");
        texts += catalog.messages.len();

        // Every text translated, with mapped characters: the script reads
        // back with the new texts, and exports them back through the map.
        for m in &mut catalog.messages {
            m.string = format!("{}é", m.id);
        }
        let mut t = Translation::new();
        assert!(t.add_catalog("x.po", &catalog).is_empty());
        let applied = t.apply(&name, &script, Some(&map), false).unwrap();
        assert!(applied.issues.is_empty(), "{name}: {:?}", applied.issues);
        assert_eq!(applied.progress.translated, originals.len());
        relocated += applied.relocated;
        let out = Script::parse(applied.data).unwrap();
        let new: Vec<String> = text::entries(&out).into_iter().map(|e| e.text).collect();
        let expected: Vec<String> = originals.iter().map(|o| format!("{o}ｲ")).collect();
        assert_eq!(new, expected, "{name}");
        let again = text::export(&name, &out, "es", Some(&map));
        for (a, m) in again.messages.iter().zip(&catalog.messages) {
            assert_eq!(a.id, m.string);
        }

        // Fixed mode: the same size, every text cut by its last character.
        let applied = t.apply(&name, &script, Some(&map), true).unwrap();
        assert_eq!(applied.data.len(), script.data().len(), "{name}");
        assert_eq!(applied.relocated, 0);
        assert_eq!(applied.progress.cut, originals.len());
    }
    assert_eq!(texts, 63_227);
    assert_eq!(relocated, 80);
}
