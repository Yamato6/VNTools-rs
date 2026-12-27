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
