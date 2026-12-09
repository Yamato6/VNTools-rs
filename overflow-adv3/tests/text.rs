//! The text of the shipped scripts, found by following the code.
//!
//! Set `ADV3_GAME_DIR` to the folder that contains `PACK\`. Without it these
//! tests are skipped.

use std::path::PathBuf;

use overflow_adv3::Pack;
use overflow_adv3::script::Script;
use overflow_adv3::text::{Role, analyze};

fn open_scripts() -> Option<Pack<std::io::BufReader<std::fs::File>>> {
    let dir = std::env::var_os("ADV3_GAME_DIR")?;
    Some(Pack::open(PathBuf::from(dir).join("PACK").join("SCRIPT.DAT")).unwrap())
}

/// Every script's texts, as `(member name, script)`.
fn every_script(pack: &mut Pack<std::io::BufReader<std::fs::File>>) -> Vec<(String, Script)> {
    let entries = pack.entries().to_vec();
    entries
        .iter()
        .map(|entry| {
            let data = pack.read(entry).unwrap();
            let script = Script::parse(&data).unwrap();
            (entry.name.clone(), script)
        })
        .collect()
}

/// `main.obj` offers the first choices: `はい` (yes), `いいえ` (no), and the
/// prologue and day-one menu entries.
#[test]
fn snow_radish_main_menu_choices_are_found() {
    let Some(mut pack) = open_scripts() else {
        eprintln!("ADV3_GAME_DIR not set, skipping");
        return;
    };
    let entry = pack.find("main.obj").unwrap().clone();
    let script = Script::parse(&pack.read(&entry).unwrap()).unwrap();
    let found = analyze(&script);
    let choices: Vec<String> = found
        .iter()
        .filter(|e| e.roles == [Role::Choice])
        .filter_map(|e| script.text(e.index))
        .collect();
    assert_eq!(choices[..2], ["はい", "いいえ"]);
    assert_eq!(choices.len(), 5);
}

/// The first message of `srv1p.obj` is `はぁーあ`, said by 【神楽】.
#[test]
fn snow_radish_dialogue_carries_its_speaker() {
    let Some(mut pack) = open_scripts() else {
        return;
    };
    let entry = pack.find("srv1p.obj").unwrap().clone();
    let script = Script::parse(&pack.read(&entry).unwrap()).unwrap();
    let found = analyze(&script);
    let first = found
        .iter()
        .find(|e| e.roles.contains(&Role::Dialogue))
        .expect("dialogue");
    assert_eq!(script.text(first.index).as_deref(), Some("はぁーあ"));
    let speaker = first.speaker.and_then(|n| script.text(n));
    assert_eq!(speaker.as_deref(), Some("【神楽】"));
}

/// Across the 33 scripts, every entry has text, the entries are in order of
/// first use, and each one is a dialogue, a choice or a speaker name.
#[test]
fn snow_radish_text_entries_are_well_formed() {
    let Some(mut pack) = open_scripts() else {
        return;
    };
    let mut dialogue = 0usize;
    let mut total = 0usize;
    for (name, script) in every_script(&mut pack) {
        let found = analyze(&script);
        for pair in found.windows(2) {
            assert!(pair[0].first_use <= pair[1].first_use, "{name}: order");
        }
        for entry in &found {
            let text = script
                .text(entry.index)
                .unwrap_or_else(|| panic!("{name}: no text {}", entry.index));
            assert!(!text.is_empty(), "{name}:{}", entry.index);
            assert!(!entry.roles.is_empty(), "{name}:{}", entry.index);
            if entry.roles.contains(&Role::Dialogue) {
                dialogue += 1;
            }
        }
        total += found.len();
    }
    eprintln!("texts {total}, dialogue lines {dialogue}");
    assert!(dialogue > 6000);
}
