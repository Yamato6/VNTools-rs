//! Checks of the `.snw` sway tables against a real game install.
//!
//! Set `ADV3_GAME_DIR` to the folder that contains `PACK\`. Without it these
//! tests are skipped, so CI never needs copyrighted data.

use std::path::PathBuf;

use overflow_adv3::Pack;
use overflow_adv3::snw::Snw;

fn graphic_pack() -> Option<PathBuf> {
    let dir = std::env::var_os("ADV3_GAME_DIR")?;
    Some(PathBuf::from(dir).join("PACK").join("GRAPHIC.DAT"))
}

#[test]
fn snow_radish_sline_tables_have_620_rows_near_400() {
    let Some(path) = graphic_pack() else {
        eprintln!("ADV3_GAME_DIR not set, skipping");
        return;
    };
    let mut pack = Pack::open(&path).unwrap();
    let entries = pack.entries().to_vec();
    let mut count = 0usize;
    for entry in entries
        .iter()
        .filter(|e| e.name.to_ascii_lowercase().ends_with(".snw"))
    {
        let data = pack.read(entry).unwrap();
        let snw = Snw::parse(&data).unwrap_or_else(|e| panic!("{}: {e}", entry.name));
        assert_eq!(snw.tag, 6, "{}", entry.name);
        assert_eq!(snw.rows, 620, "{}", entry.name);
        assert_eq!(snw.columns.len(), 620, "{}", entry.name);
        // A sway of about five pixels either side of the centre.
        assert!(
            snw.columns.iter().all(|&c| (395..=405).contains(&c)),
            "{}",
            entry.name
        );
        count += 1;
    }
    assert_eq!(count, 3);
}

#[test]
fn snow_radish_sline_positions_follow_the_engine_rule() {
    let Some(path) = graphic_pack() else {
        eprintln!("ADV3_GAME_DIR not set, skipping");
        return;
    };
    let mut pack = Pack::open(&path).unwrap();
    let entry = pack
        .entries()
        .iter()
        .find(|e| e.name.eq_ignore_ascii_case("SLINE01.SNW"))
        .cloned()
        .expect("SLINE01.SNW");
    let snw = Snw::parse(&pack.read(&entry).unwrap()).unwrap();
    // Row 0, kind 0, offset 0: x = 405 - 4, y = 0 - 14, which the engine
    // still draws (the rule does not check for negative y).
    assert_eq!(snw.position(0, 0, 0), Some((401, -14)));
    // Row 20, kind 1: x = column(20) - 5, y = 20 - 15.
    assert_eq!(
        snw.position(1, 0, 20),
        Some((snw.columns[20] as i32 - 5, 5))
    );
    // Far right of the screen is skipped.
    assert_eq!(snw.position(0, 500, 0), None);
}
