//! Checks of the script layout against a real game install.
//!
//! Set `ADV3_GAME_DIR` to the folder that contains `PACK\`. Without it this
//! test is skipped, so CI never needs copyrighted data.

use std::path::PathBuf;

use overflow_adv3::Pack;
use overflow_adv3::script::Script;

#[test]
fn snow_radish_every_script_parses() {
    let Some(dir) = std::env::var_os("ADV3_GAME_DIR") else {
        eprintln!("ADV3_GAME_DIR not set, skipping");
        return;
    };
    let path = PathBuf::from(dir).join("PACK").join("SCRIPT.DAT");
    let mut pack = Pack::open(&path).unwrap();
    let entries = pack.entries().to_vec();
    assert_eq!(entries.len(), 33);

    let mut instructions = 0usize;
    let mut functions = 0usize;
    for entry in &entries {
        let data = pack.read(entry).unwrap();
        let script = Script::parse(&data).unwrap_or_else(|e| panic!("{}: {e}", entry.name));
        assert_eq!(script.version, 3, "{}: version", entry.name);
        instructions += script.instructions.len();
        functions += script.functions.len();
    }
    eprintln!("scripts 33, instructions {instructions}, functions {functions}");
    assert!(instructions > 0);
}

#[test]
fn snow_radish_main_script_matches_its_layout() {
    let Some(dir) = std::env::var_os("ADV3_GAME_DIR") else {
        return;
    };
    let path = PathBuf::from(dir).join("PACK").join("SCRIPT.DAT");
    let mut pack = Pack::open(&path).unwrap();
    let entry = pack.find("main.obj").unwrap().clone();
    let data = pack.read(&entry).unwrap();
    let script = Script::parse(&data).unwrap();
    // main.obj: table at 0x2b78, empty function table, 4978 instructions.
    assert_eq!(script.functions.len(), 0);
    assert_eq!(script.instructions.len(), (data.len() - 0x2b78 - 4 - 4) / 4);
    assert_eq!(script.instructions.len(), 4978);
}
