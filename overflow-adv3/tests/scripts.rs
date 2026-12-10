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

/// Every instruction of every script decodes to an operation and an operand
/// the engine knows, every `sys` id has a name, and every jump and `usr`
/// call lands on something that exists.
#[test]
fn snow_radish_instructions_decode_to_known_operations() {
    use std::collections::{BTreeMap, BTreeSet};

    use overflow_adv3::script::{Opcode, Operand, sys_name};

    let Some(dir) = std::env::var_os("ADV3_GAME_DIR") else {
        return;
    };
    let path = PathBuf::from(dir).join("PACK").join("SCRIPT.DAT");
    let mut pack = Pack::open(&path).unwrap();
    let entries = pack.entries().to_vec();

    let mut scripts = Vec::new();
    for entry in &entries {
        let data = pack.read(entry).unwrap();
        scripts.push((entry.name.clone(), Script::parse(&data).unwrap()));
    }

    let exported: BTreeSet<u8> = scripts
        .iter()
        .flat_map(|(_, s)| s.functions.iter().map(|f| f.number))
        .collect();
    let mut opcodes: BTreeMap<u8, usize> = BTreeMap::new();
    let mut modes: BTreeMap<u8, usize> = BTreeMap::new();
    let mut sys_ids: BTreeMap<u8, usize> = BTreeMap::new();
    let mut unknown_sys = BTreeSet::new();
    let mut bad = Vec::new();
    for (name, script) in &scripts {
        let code = script.decoded();
        for (pc, ins) in code.iter().enumerate() {
            *opcodes.entry(ins.opcode).or_default() += 1;
            *modes.entry(ins.mode).or_default() += 1;
            if ins.op().is_none() {
                bad.push(format!("{name}:{pc} opcode {:02x}", ins.opcode));
                continue;
            }
            match ins.operand() {
                Operand::Unknown { mode, value } => {
                    bad.push(format!("{name}:{pc} operand {mode:02x} {value:04x}"));
                }
                Operand::Pair(id, _) if ins.op() == Some(Opcode::Sys) => {
                    *sys_ids.entry(id).or_default() += 1;
                    if sys_name(id).is_none() {
                        unknown_sys.insert(id);
                    }
                }
                Operand::High(n) if ins.op() == Some(Opcode::Usr) && !exported.contains(&n) => {
                    bad.push(format!("{name}:{pc} usr {n} not exported"));
                }
                Operand::String(n) | Operand::Expression(n)
                    if usize::from(n) >= script.strings.len() =>
                {
                    bad.push(format!("{name}:{pc} string {n} past the table"));
                }
                _ => {}
            }
            // One past the last instruction is the trailer, read as halt.
            if let Some(target) = ins.jump_target(pc).filter(|&t| t > code.len()) {
                bad.push(format!("{name}:{pc} jump to {target} past the code"));
            }
        }
    }
    eprintln!("opcodes {opcodes:02x?}");
    eprintln!("modes {modes:02x?}");
    eprintln!("sys ids used {sys_ids:02x?}");
    assert!(
        unknown_sys.is_empty(),
        "sys ids without a name: {unknown_sys:02x?}"
    );
    assert!(
        bad.is_empty(),
        "{} problems: {:?}",
        bad.len(),
        &bad[..bad.len().min(20)]
    );
}

/// Each function's entry is the instruction after its `begin` marker, and
/// the code ends with the trailer, which reads as `halt`.
#[test]
fn snow_radish_function_entries_follow_begin_and_trailer_halts() {
    use overflow_adv3::script::Opcode;

    let Some(dir) = std::env::var_os("ADV3_GAME_DIR") else {
        return;
    };
    let path = PathBuf::from(dir).join("PACK").join("SCRIPT.DAT");
    let mut pack = Pack::open(&path).unwrap();
    let entries = pack.entries().to_vec();
    let mut total = 0usize;
    for entry in &entries {
        let data = pack.read(entry).unwrap();
        let script = Script::parse(&data).unwrap();
        let code = script.decoded();
        for f in &script.functions {
            total += 1;
            let at = usize::from(f.entry);
            assert!(at > 0, "{}: entry at 0 has no begin marker", entry.name);
            assert_eq!(
                code[at - 1].op(),
                Some(Opcode::Begin),
                "{}: entry {at} is not after a begin",
                entry.name
            );
            assert!(
                usize::from(f.end) <= code.len(),
                "{}: end past the code",
                entry.name
            );
        }
        // The trailer is the u32 after the code: id, then version. Its top
        // byte is the version's high byte, 0, so the engine reads halt.
        let tail = data.len() - 2;
        assert_eq!(data[tail + 1], 0, "{}: trailer top byte", entry.name);
    }
    eprintln!("functions {total}");
    assert!(total > 0);
}

/// The string table lives in the script itself: `main.obj` has 519 entries
/// from offset 6, and the first two are "はい" and "1".
#[test]
fn snow_radish_string_table_is_read_from_the_script() {
    let Some(dir) = std::env::var_os("ADV3_GAME_DIR") else {
        return;
    };
    let path = PathBuf::from(dir).join("PACK").join("SCRIPT.DAT");
    let mut pack = Pack::open(&path).unwrap();
    let entry = pack.find("main.obj").unwrap().clone();
    let data = pack.read(&entry).unwrap();
    let script = Script::parse(&data).unwrap();
    assert_eq!(script.strings.len(), 519);
    assert_eq!(script.text(0).as_deref(), Some("はい"));
    assert_eq!(script.string(1), Some(&b"1"[..]));
    assert_eq!(script.string(519), None);
}

/// The function table entries of the 33 scripts, checked against the layout
/// in `FORMATS.md`: `entry - 1` is a `begin` marker, `end - 1` is an `end`
/// marker, the global function numbers are unique, and the function table
/// starts at the next multiple of four after the last string.
#[test]
fn snow_radish_function_entries_are_bracketed_by_markers() {
    let Some(dir) = std::env::var_os("ADV3_GAME_DIR") else {
        return;
    };
    let path = PathBuf::from(dir).join("PACK").join("SCRIPT.DAT");
    let mut pack = Pack::open(&path).unwrap();
    let entries = pack.entries().to_vec();

    let mut numbers = std::collections::BTreeSet::new();
    let mut functions = 0usize;
    for entry in &entries {
        let data = pack.read(entry).unwrap();
        let script = Script::parse(&data).unwrap_or_else(|e| panic!("{}: {e}", entry.name));

        // The string count at offset 4 gives the records, and the strings
        // follow them without gaps. The table starts at the next multiple of four.
        let count = u16::from_le_bytes([data[4], data[5]]) as usize;
        let table = u32::from_le_bytes([data[0], data[1], data[2], data[3]]) as usize;
        assert_eq!(script.strings.len(), count, "{}: string count", entry.name);
        let strings_end = (0..count)
            .map(|i| {
                let at = 6 + 6 * i;
                let off = u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]);
                let len = u16::from_le_bytes([data[at + 4], data[at + 5]]) as u32;
                (off + len) as usize
            })
            .max()
            .unwrap_or(6 + 6 * count);
        assert_eq!(
            table,
            (strings_end + 3) & !3,
            "{}: table offset",
            entry.name
        );

        for f in &script.functions {
            functions += 1;
            assert!(
                numbers.insert(f.number),
                "{}: function {} repeated",
                entry.name,
                f.number
            );
            let entry_op = script.instructions[f.entry as usize - 1] >> 24;
            let end_op = script.instructions[f.end as usize - 1] >> 24;
            assert_eq!(
                entry_op, 0x07,
                "{}: function {} entry",
                entry.name, f.number
            );
            assert_eq!(end_op, 0x08, "{}: function {} end", entry.name, f.number);
        }
    }
    assert_eq!(functions, 39);
}

/// `params` in a function entry is the number of arguments: every `usr`
/// call in the 33 scripts is preceded by exactly that many `push`
/// instructions, counted back over the loads that build the arguments.
#[test]
fn snow_radish_usr_pushes_match_function_params() {
    let Some(dir) = std::env::var_os("ADV3_GAME_DIR") else {
        return;
    };
    let path = PathBuf::from(dir).join("PACK").join("SCRIPT.DAT");
    let mut pack = Pack::open(&path).unwrap();
    let entries = pack.entries().to_vec();

    let mut params = std::collections::HashMap::new();
    let mut scripts = Vec::new();
    for entry in &entries {
        let data = pack.read(entry).unwrap();
        let script = Script::parse(&data).unwrap();
        for f in &script.functions {
            params.insert(f.number, f.params);
        }
        scripts.push(script);
    }

    let mut calls = 0usize;
    for script in &scripts {
        let words = &script.instructions;
        for (i, &w) in words.iter().enumerate() {
            if w >> 24 != 0x06 {
                continue;
            }
            // `usr` takes the function number from the high byte of the operand.
            let number = ((w & 0xffff) >> 8) as u8;
            let mut pushes = 0i16;
            let mut j = i;
            while j > 0 {
                j -= 1;
                match words[j] >> 24 {
                    0x20 => pushes += 1,
                    0x10 | 0x11 | 0x09 | 0x0a => {}
                    _ => break,
                }
            }
            let expected = *params
                .get(&number)
                .unwrap_or_else(|| panic!("usr {number}: no function"));
            assert_eq!(pushes, expected, "usr {number} at {i} of {}", script.id);
            calls += 1;
        }
    }
    assert_eq!(calls, 3780);
}

/// The flag slots the 33 scripts touch (`FORMATS.md`, "Who uses which slot"):
/// written by `load`/`store` operands of class 5, and read by `$N` operands
/// inside expression strings (`N` is the decimal operand, class 5 = 20480+slot).
#[test]
fn snow_radish_flag_slots_used_by_scripts() {
    let Some(dir) = std::env::var_os("ADV3_GAME_DIR") else {
        return;
    };
    let path = PathBuf::from(dir).join("PACK").join("SCRIPT.DAT");
    let mut pack = Pack::open(&path).unwrap();
    let entries = pack.entries().to_vec();

    let mut stored = std::collections::BTreeSet::new();
    let mut in_expressions = std::collections::BTreeSet::new();
    for entry in &entries {
        let data = pack.read(entry).unwrap();
        let script = Script::parse(&data).unwrap();
        for &w in &script.instructions {
            let (op, mode, value) = (w >> 24, (w >> 16) & 0xff, w & 0xffff);
            if op == 0x10 && mode == 0x20 && value >> 12 == 5 {
                stored.insert(value & 0xfff);
            }
        }
        for i in 0..script.strings.len() as u16 {
            let text = script.text(i).unwrap_or_default();
            for token in text.split_whitespace() {
                if let Some(n) = token.strip_prefix('$').and_then(|t| t.parse::<u32>().ok()) {
                    if (20480..24576).contains(&n) {
                        in_expressions.insert(n - 20480);
                    }
                }
            }
        }
    }
    assert_eq!(
        stored.into_iter().collect::<Vec<_>>(),
        vec![203, 209, 210, 211]
    );
    assert_eq!(
        in_expressions.into_iter().collect::<Vec<_>>(),
        vec![2, 7, 33, 42, 44, 45, 47, 48, 209, 210, 211]
    );
}
