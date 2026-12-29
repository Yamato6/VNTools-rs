#![no_main]

use libfuzzer_sys::fuzz_target;
use visualarts_siglus::crypto::xor;
use visualarts_siglus::{Dbs, lz};

const PACKED_KEY: [u8; 4] = [0x2D, 0x62, 0xF4, 0x89];
const KEYS: [[u8; 4]; 2] = [[0x0E, 0xC7, 0x90, 0x71], [0x35, 0xF1, 0x9B, 0x49]];
const KEY_ORDER: &[u8; 80] =
    b"01100011000110001100111001110011000100001000010011011110111101111110011100111001";

fn check(file: &[u8]) {
    let Ok(table) = Dbs::parse(file) else { return };
    for (_, row) in &table.rows {
        assert_eq!(row.len(), table.columns.len());
    }
    assert!(table.to_csv().lines().count() > table.rows.len());
}

/// A file with this table, which is not packed or under any key.
fn build(encoding: u8, table: &[u8]) -> Vec<u8> {
    let mut table = table.to_vec();
    for (group, key) in table.chunks_mut(4).zip(KEY_ORDER.iter().cycle()) {
        xor(group, &KEYS[usize::from(key - b'0')]);
    }
    let mut block = lz::store(&table).unwrap();
    xor(&mut block, &PACKED_KEY);
    [&u32::from(encoding).to_le_bytes()[..], &block].concat()
}

// A file, or the encoding and the table to build one from.
fuzz_target!(|data: &[u8]| {
    match data.split_first() {
        Some((0, data)) => check(data),
        Some((&kind, data)) => check(&build(kind - 1, data)),
        None => {}
    }
});
