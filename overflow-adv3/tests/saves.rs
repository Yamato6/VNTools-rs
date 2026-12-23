//! Checks of the save files of a real install.
//!
//! Set `ADV3_GAME_DIR` to the folder that contains `SAVE\`. Without it this
//! test is skipped.

use std::path::PathBuf;

use overflow_adv3::save::{self, FLAG_BLOCK, READ_RECORD, ReadRecord, SWITCH_RECORD, SwitchRecord};

#[test]
fn snow_radish_save_files_have_engine_sizes() {
    let Some(dir) = std::env::var_os("ADV3_GAME_DIR") else {
        eprintln!("ADV3_GAME_DIR not set, skipping");
        return;
    };
    let save_dir = PathBuf::from(dir).join("SAVE");

    let flags = std::fs::read(save_dir.join("SAVEFL.SAV")).unwrap();
    save::check_flag_block(&flags).unwrap();
    assert_eq!(flags.len(), FLAG_BLOCK);

    let read = std::fs::read(save_dir.join("SAVERD.SAV")).unwrap();
    assert_eq!(
        save::record_count(&read, READ_RECORD).unwrap(),
        read.len() / READ_RECORD
    );

    let switches = std::fs::read(save_dir.join("SAVESW.SAV")).unwrap();
    assert_eq!(
        save::record_count(&switches, SWITCH_RECORD).unwrap(),
        switches.len() / SWITCH_RECORD
    );
    // The folder may be empty (as installed) or hold a played save set.
    // `saverd_append` never writes the same choice twice.
    let read = save::read_all(&read, READ_RECORD, ReadRecord::from_bytes).unwrap();
    let mut seen = std::collections::HashSet::new();
    for r in &read {
        assert!(seen.insert((r.script, r.string)), "duplicate {r:?}");
    }
    save::read_all(&switches, SWITCH_RECORD, SwitchRecord::from_bytes).unwrap();
}

#[test]
fn record_counts_reject_partial_records() {
    assert_eq!(save::record_count(&[0; 10], READ_RECORD), Ok(2));
    assert!(save::record_count(&[0; 9], READ_RECORD).is_err());
    assert!(save::check_flag_block(&[0; FLAG_BLOCK + 1]).is_err());
}
