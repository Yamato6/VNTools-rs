//! Checks against a real game install.
//!
//! Set `ADV3_GAME_DIR` to the folder that contains `PACK\` (the Snow Radish
//! Vacation install). Without it these tests are skipped, so CI never needs
//! copyrighted data.

use std::collections::BTreeMap;
use std::path::PathBuf;

use overflow_adv3::Pack;

fn pack_path(name: &str) -> Option<PathBuf> {
    let dir = std::env::var_os("ADV3_GAME_DIR")?;
    Some(PathBuf::from(dir).join("PACK").join(name))
}

/// Expected member counts per extension for the Snow Radish Vacation install
/// (`OF_ADV3.EXE`, data files from 2001).
const SNOW_RADISH: &[(&str, &[(&str, usize)])] = &[
    ("SCRIPT.DAT", &[("obj", 33)]),
    (
        "GRAPHIC.DAT",
        &[
            ("alpa", 1),
            ("alpf", 52),
            ("anm", 184),
            ("chd", 248),
            ("evd", 135),
            ("img", 46),
            ("snw", 3),
        ],
    ),
    ("SOUND.DAT", &[("adps", 123)]),
    ("VOICE.DAT", &[("adp4", 4428)]),
];

#[test]
fn snow_radish_packs_open_and_every_member_reads() {
    for &(name, expected) in SNOW_RADISH {
        let Some(path) = pack_path(name) else {
            eprintln!("ADV3_GAME_DIR not set, skipping {name}");
            return;
        };
        let mut pack = Pack::open(&path).unwrap_or_else(|e| panic!("{name}: {e}"));

        let mut census = BTreeMap::new();
        for entry in pack.entries() {
            // Names are stored in mixed case (`ANM` and `anm` both occur).
            let ext = entry.name.rsplit_once('.').map_or("", |(_, e)| e);
            *census.entry(ext.to_ascii_lowercase()).or_insert(0usize) += 1;
        }
        let expected: BTreeMap<_, _> = expected.iter().map(|&(e, n)| (e.to_owned(), n)).collect();
        assert_eq!(census, expected, "{name} census");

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
        }
        assert_eq!(expected_offset, pack.data_end(), "{name}: data end");

        // Every member decodes to the size its index entry promises.
        for entry in &entries {
            let data = pack
                .read(entry)
                .unwrap_or_else(|e| panic!("{name}: {}: {e}", entry.name));
            assert_eq!(data.len(), entry.size as usize, "{name}: {}", entry.name);
        }
    }
}
