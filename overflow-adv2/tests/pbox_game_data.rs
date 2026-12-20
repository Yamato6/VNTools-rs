//! Checks against a Pleasure Box install (engine build 201).
//!
//! Set `PBOX_GAME_DIR` to the folder that contains `pack\`. Without it these
//! tests are skipped, so CI never needs copyrighted data.

use std::path::PathBuf;

use overflow_adv2::Pack;
use overflow_adv2::pack::Layout;

fn pack_path(name: &str) -> Option<PathBuf> {
    let dir = std::env::var_os("PBOX_GAME_DIR")?;
    Some(PathBuf::from(dir).join("pack").join(name))
}

/// Expected entry counts for Pleasure Box.
const PLEASURE_BOX: &[(&str, usize)] = &[
    ("script.dat", 81),
    ("sound.dat", 134),
    ("graphic.dat", 1604),
    ("voice.dat", 5926),
];

#[test]
fn pbox_packs_open_and_every_member_reads() {
    for &(name, count) in PLEASURE_BOX {
        let Some(path) = pack_path(name) else {
            eprintln!("PBOX_GAME_DIR not set, skipping {name}");
            return;
        };
        let mut pack = Pack::open(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(pack.layout(), Layout::Adv201, "{name}");
        assert_eq!(pack.trailer().unknown, None, "{name}");
        assert_eq!(pack.entries().len(), count, "{name} entry count");

        // Members are stored back to back from offset 0 up to the index.
        let entries = pack.entries().to_vec();
        let mut expected_offset = 0u64;
        for entry in &entries {
            assert_eq!(
                u64::from(entry.offset),
                expected_offset,
                "{name}: {}",
                entry.name
            );
            expected_offset += u64::from(entry.packed_size);
            // Header byte 3 bit 1 makes the engine read a big-endian size
            // prefix and look for a patch in `SUB.DAT`; no shipped member
            // uses it.
            assert_eq!(entry.header[3] & 2, 0, "{name}: {}", entry.name);

            let data = pack
                .read(entry)
                .unwrap_or_else(|e| panic!("{name}: {}: {e}", entry.name));
            assert_eq!(data.len(), entry.size as usize, "{name}: {}", entry.name);
        }
        assert_eq!(expected_offset, pack.data_end(), "{name}: data end");
    }
}
