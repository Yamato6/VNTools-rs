#![no_main]

use std::io::Cursor;

use ares_cs2::{Encryption, Int, IntWriter};
use libfuzzer_sys::fuzz_target;

const KEY: u32 = 0xffe6_95d1;

/// Reads a pack whole, and writes it again if its names allow it.
fn check(data: &[u8]) {
    let Ok(mut pack) = Int::new(Cursor::new(data), Some(KEY)) else {
        return;
    };
    let entries = pack.entries().to_vec();
    let encryption = pack.encryption().cloned();
    let table: Vec<_> = entries
        .iter()
        .map(|e| (e.name_bytes.clone(), e.size))
        .collect();
    let mut writer = IntWriter::new(Vec::new(), &table, encryption.as_ref());
    let mut contents = Vec::new();
    for (i, entry) in entries.iter().enumerate() {
        entry.extension();
        // They are inside the pack, so they can be read.
        let data = pack.read(entry).unwrap();
        if let Ok(writer) = &mut writer {
            if i % 2 == 0 {
                writer.write(&data[..]).unwrap();
            } else {
                writer.write_stored(pack.stored(entry).unwrap()).unwrap();
            }
        }
        contents.push(data);
    }
    let Ok(writer) = writer else { return };
    let copy = writer.finish().unwrap();
    let mut copy = Int::new(Cursor::new(copy), Some(KEY)).unwrap();
    let copied = copy.entries().to_vec();
    assert_eq!(copied.len(), entries.len());
    for ((a, b), data) in entries.iter().zip(&copied).zip(contents) {
        assert_eq!((&a.name_bytes, a.size), (&b.name_bytes, b.size));
        assert_eq!(copy.read(b).unwrap(), data);
    }
}

/// An encrypted pack with members made from the data. Random bytes hardly
/// ever decipher to offsets inside the pack, so [`check`] alone would not get
/// past the table.
fn encrypted(data: &[u8]) -> Option<Vec<u8>> {
    let (seed, data) = data.split_first_chunk()?;
    let members: Vec<(Vec<u8>, &[u8])> = data
        .split(|&b| b == 0)
        .map(|member| {
            let (name, contents) = member.split_at(member.len().min(12));
            (name.to_vec(), contents)
        })
        .collect();
    let table: Vec<_> = members
        .iter()
        .map(|(name, contents)| (name.clone(), contents.len() as u32))
        .collect();
    let encryption = Encryption::new(KEY, u32::from_le_bytes(*seed));
    let mut writer = IntWriter::new(Vec::new(), &table, Some(&encryption)).ok()?;
    for (_, contents) in &members {
        writer.write(*contents).unwrap();
    }
    let pack = writer.finish().unwrap();
    let mut read = Int::new(Cursor::new(&pack[..]), Some(KEY)).unwrap();
    let entries = read.entries().to_vec();
    assert_eq!(entries.len(), members.len());
    for (entry, (name, contents)) in entries.iter().zip(&members) {
        assert_eq!(&entry.name_bytes, name);
        assert_eq!(read.read(entry).unwrap(), *contents);
    }
    Some(pack)
}

fuzz_target!(|data: &[u8]| {
    match data.split_first() {
        Some((0, data)) => {
            if let Some(pack) = encrypted(data) {
                check(&pack);
            }
        }
        Some((_, data)) => check(data),
        None => {}
    }
});
