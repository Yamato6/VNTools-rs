//! Checks against a real game install.
//!
//! Set `FS_GAME_DIR` to the CROSS†CHANNEL folder (the one with `cc.exe` and
//! the `.pd` packs). Without it these tests are skipped, so CI never needs
//! copyrighted data.

use std::fs::File;
use std::io::{self, BufReader, Read, Write};
use std::path::PathBuf;

use flyingshine_fs::pack::{HEADER_SIZE, TABLE_CAPACITY};
use flyingshine_fs::{Mode, NewMember, Pack, PackWriter};

fn game_file(name: &str) -> Option<PathBuf> {
    let dir = std::env::var_os("FS_GAME_DIR")?;
    Some(PathBuf::from(dir).join(name))
}

/// `(pack, mode, members, first member)` for the shipped install.
const PACKS: &[(&str, Mode, usize, &str)] = &[
    ("bgm.pd", Mode::PackOnly, 26, "bgm024.ogg"),
    ("cg.pd", Mode::PackOnly, 1125, "evcc0001.png"),
    ("script.pd", Mode::PackPlus, 315, "CCD0022a.dsf"),
    ("se.pd", Mode::PackOnly, 121, "se001.ogg"),
    ("voice.pd", Mode::PackOnly, 8999, "vfccb0005msa000.ogg"),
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
    for &(name, mode, count, first) in PACKS {
        let Some(path) = game_file(name) else { return };
        let mut pack = Pack::open(&path).unwrap();
        assert_eq!(pack.mode(), mode, "{name}");
        assert!(pack.padding_is_zero(), "{name}");
        let entries = pack.entries().to_vec();
        assert_eq!(entries.len(), count, "{name}");
        assert_eq!(entries[0].name, first, "{name}");

        // The data tiles the file after the reserved directory.
        let mut next = HEADER_SIZE + TABLE_CAPACITY * 144;
        for entry in &entries {
            assert_eq!(entry.offset, next, "{name}: {}", entry.name);
            next += entry.size;
        }
        assert_eq!(next, std::fs::metadata(&path).unwrap().len(), "{name}");

        let members = entries
            .iter()
            .map(|e| NewMember {
                name: e.name.clone(),
                size: e.size,
            })
            .collect();
        let compare = Compare {
            original: BufReader::new(File::open(&path).unwrap()),
            position: 0,
        };
        let mut writer = PackWriter::new(compare, mode, members).unwrap();
        for entry in &entries {
            let data = pack.read(entry).unwrap();
            let magic: &[u8] = match entry.name.rsplit('.').next().unwrap() {
                "ogg" => b"OggS",
                "png" => b"\x89PNG",
                _ => b"",
            };
            assert!(data.starts_with(magic), "{name}: {}", entry.name);
            writer.write_member(&data).unwrap();
        }
        let compare = writer.finish().unwrap();
        assert_eq!(compare.position, next, "{name}");
    }
}

#[test]
fn every_script_round_trips_and_every_command_parses() {
    use flyingshine_fs::script::{MAX_LINE, MAX_SCRIPT};
    use flyingshine_fs::{Script, Statement};
    use std::collections::BTreeMap;

    let Some(path) = game_file("script.pd") else {
        return;
    };
    let mut pack = Pack::open(&path).unwrap();
    let entries = pack.entries().to_vec();
    // op name -> (lines, lines with every argument, lines with a non-blank rest)
    let mut census: BTreeMap<&str, (usize, usize, usize)> = BTreeMap::new();
    let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
    for entry in &entries {
        let data = pack.read(entry).unwrap();
        assert!(data.len() <= MAX_SCRIPT, "{}", entry.name);
        let script = Script::parse(&data);
        assert_eq!(script.to_bytes(), data, "{}", entry.name);
        if !entry.name.ends_with(".dsf") {
            continue;
        }
        for line in &script.lines {
            assert!(line.body.len() <= MAX_LINE, "{}", entry.name);
            let kind = match line.statement() {
                Statement::Blank => "blank",
                Statement::Comment(_) => "comment",
                Statement::Label(_) => "label",
                Statement::Text(_) => "text",
                Statement::TextGt(_) => "text >",
                Statement::Command(c) => {
                    if let Some(then) = c.then {
                        // Every IF runs a JMP or an assignment.
                        let Statement::Command(t) = Statement::parse(&line.body[then..]) else {
                            panic!("{}: {:?}", entry.name, line.body);
                        };
                        assert!(["JMP", "$"].contains(&t.op.keyword()), "{}", entry.name);
                    }
                    let row = census.entry(c.op.keyword()).or_default();
                    row.0 += 1;
                    row.1 += usize::from(c.args.len() == c.expected_args());
                    row.2 += usize::from(!c.rest.iter().all(u8::is_ascii_whitespace));
                    "command"
                }
            };
            *kinds.entry(kind).or_default() += 1;
        }
    }
    let kinds: Vec<_> = kinds.into_iter().collect();
    assert_eq!(
        kinds,
        [
            ("blank", 73780),
            ("command", 73846),
            ("comment", 7),
            ("label", 284),
            ("text", 41948),
            ("text >", 136),
        ]
    );
    assert_eq!(census.len(), 27);
    assert_eq!(census["TP"], (41606, 41606, 0));
    assert_eq!(census["IF"], (235, 235, 235));
    // Leftover words the handlers never read: `GL 0 bgcc0007 1 0`,
    // `WVS 2 se105 1 0`.
    assert_eq!(census["GL"].2, 4);
    assert_eq!(census["WVS"].2, 4);
    let other_rests: usize = census
        .iter()
        .filter(|(name, _)| !["GL", "WVS", "IF"].contains(name))
        .map(|(_, row)| row.2)
        .sum();
    assert_eq!(other_rests, 0);
}

#[test]
fn identity_translation_rebuilds_every_script() {
    use flyingshine_fs::Script;
    use flyingshine_fs::text::{Translation, entries, export};

    let Some(path) = game_file("script.pd") else {
        return;
    };
    let mut pack = Pack::open(&path).unwrap();
    let members = pack.entries().to_vec();
    let (mut total, mut notes, mut spoken) = (0, 0, 0);
    for member in members.iter().filter(|m| m.name.ends_with(".dsf")) {
        let data = pack.read(member).unwrap();
        let script = Script::parse(&data);
        let found = entries(&script);
        total += found.len();
        notes += found.iter().filter(|e| !e.note.is_empty()).count();
        spoken += found.iter().filter(|e| e.speaker.is_some()).count();

        // Translating every text into itself writes the script back
        // unchanged: decoding and encoding (padding included) are exact
        // on the shipped text, and notes are kept.
        let mut catalog = export(&member.name, &script, "ja");
        assert_eq!(catalog.messages.len(), found.len());
        for m in &mut catalog.messages {
            m.string = m.id.clone();
        }
        let mut translation = Translation::new();
        assert!(translation.add_catalog("t.po", &catalog).is_empty());
        let (out, progress, issues) = translation.apply(&member.name, &script, false);
        assert!(issues.is_empty(), "{}: {issues:?}", member.name);
        assert_eq!(progress.translated, found.len());
        assert!(out.to_bytes() == data, "{}", member.name);
    }
    assert_eq!((total, notes, spoken), (42084, 726, 21164));
}
