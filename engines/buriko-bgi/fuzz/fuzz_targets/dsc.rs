#![no_main]

use buriko_bgi::dsc::{self, pack};
use buriko_bgi::{HEAD_SIZE, bse, unpack, unpack_head};
use libfuzzer_sys::fuzz_target;

/// Header and code table.
const TABLE_END: usize = 0x20 + 512;

fn check(stored: &[u8]) {
    let whole = unpack(stored);
    for wanted in [0, 1, 32, usize::MAX] {
        let head = unpack_head(stored, wanted);
        let Ok(whole) = &whole else { continue };
        let head = head.unwrap();
        assert!(whole.starts_with(&head));
        assert!(head.len() >= wanted.min(whole.len()));
    }
    // From the start of the stored bytes, as listings read it.
    let start = &stored[..stored.len().min(HEAD_SIZE)];
    if let (Ok(head), Ok(whole)) = (unpack_head(start, 32), &whole) {
        if dsc::is_dsc(stored) {
            assert!(whole.starts_with(&head));
        }
    }
}

// Stored bytes, data to pack, or tokens under a valid code table, which a
// fuzzer hardly finds.
fuzz_target!(|data: &[u8]| {
    let Some((&kind, data)) = data.split_first() else {
        return;
    };
    match kind {
        0 => check(data),
        1 => {
            let packed = pack(data).unwrap();
            assert_eq!(dsc::unpack(&packed).unwrap(), data);
            check(&packed);
        }
        2 => {
            // The first bytes tell the sizes; then the data that makes the
            // table, and the tokens.
            let Some((&[size_low, size_high, count, split], rest)) = data.split_first_chunk()
            else {
                return;
            };
            let (sample, tokens) = rest.split_at(rest.len().min(split.into()));
            let mut packed = pack(sample).unwrap();
            packed.truncate(TABLE_END);
            packed[0x14..0x18].copy_from_slice(&[size_low, size_high, 0, 0]);
            packed[0x18..0x1C].copy_from_slice(&u32::from(count).to_le_bytes());
            packed.extend_from_slice(tokens);
            if let Ok(out) = dsc::unpack(&packed) {
                assert_eq!(
                    out.len(),
                    usize::from(size_low) | usize::from(size_high) << 8
                );
                assert_eq!(dsc::unpack(&pack(&out).unwrap()).unwrap(), out);
            }
            check(&packed);
        }
        _ => {
            let mut hidden = b"BSE 1.0\0\0\x01\0\0".to_vec();
            hidden[8] = kind & 1;
            hidden.extend_from_slice(data);
            if let Some(out) = bse::decrypt(&hidden) {
                assert_eq!(out.len(), hidden.len() - 16);
                assert_eq!(out[0x40..], hidden[0x50..]);
            }
            check(&hidden);
        }
    }
});
