//! Checks against a real game install.
//!
//! Set `FVP_GAME_DIR` to the 星空のメモリア HD folder (the one with
//! `HoshiMemo_HD.exe` and the `.bin` packs). Without it these tests are
//! skipped, so CI never needs copyrighted data.

use std::fs::File;
use std::io::{self, BufReader, Read, Write};
use std::path::PathBuf;

use favorite_fvp::pack::{ENTRY_SIZE, HEADER_SIZE};
use favorite_fvp::{Kind, NewMember, Pack, PackWriter};

fn game_file(name: &str) -> Option<PathBuf> {
    let dir = std::env::var_os("FVP_GAME_DIR")?;
    Some(PathBuf::from(dir).join(name))
}

/// `(pack, members, first member, kind of every member)` for the shipped
/// install.
const PACKS: &[(&str, usize, &str, Kind)] = &[
    ("bgm.bin", 47, "01", Kind::Ogg),
    ("bgm2.bin", 44, "02", Kind::Ogg),
    ("graph_bg.bin", 480, "BG001_000", Kind::Nvsg),
    ("graph_vis.bin", 326, "ASUHO_e01a", Kind::Nvsg),
    ("graph_vis1.bin", 332, "ASUHO_h01a", Kind::Nvsg),
    ("graph_vis2.bin", 80, "VIS_CUT_e01a", Kind::Nvsg),
    ("se.bin", 222, "001", Kind::Wav),
    ("se_env.bin", 64, "001", Kind::Wav),
    ("se_sys.bin", 13, "001", Kind::Wav),
    ("voice.bin", 28458, "0000010", Kind::Ogg),
    ("voice2.bin", 24, "0001000", Kind::Ogg),
    (
        "graph_bs/graph_bs.bin",
        608,
        "CHR_かーくん_基_乗り",
        Kind::Nvsg,
    ),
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
    for &(name, count, first, kind) in PACKS {
        let Some(path) = game_file(name) else { return };
        let mut pack = Pack::open(&path).unwrap();
        let entries = pack.entries().to_vec();
        assert_eq!(entries.len(), count, "{name}");
        assert_eq!(entries[0].name, first, "{name}");

        // The data tiles the file right after the names, in table order.
        let mut next = entries[0].offset;
        for entry in &entries {
            assert_eq!(entry.offset, next, "{name}: {}", entry.name);
            next += entry.size;
            let head = pack.read_prefix(entry, 4).unwrap();
            assert_eq!(Kind::detect(&head), Some(kind), "{name}: {}", entry.name);
        }
        assert_eq!(next, std::fs::metadata(&path).unwrap().len(), "{name}");

        let members: Vec<NewMember> = entries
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
        let mut writer = PackWriter::with_name_order(compare, members, &pack.name_order()).unwrap();
        for entry in &entries {
            writer.write_member(&pack.read(entry).unwrap()).unwrap();
        }
        let compare = writer.finish().unwrap();
        assert_eq!(compare.position, next, "{name}");
        assert!(entries[0].offset >= HEADER_SIZE + count as u64 * ENTRY_SIZE);
    }
}
