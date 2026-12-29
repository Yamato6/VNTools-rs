#![no_main]

use std::io::Cursor;

use buriko_bgi::{Arc, ArcWriter, Kind, NewMember, Version, unpack, unpack_head};
use libfuzzer_sys::fuzz_target;

/// Reads a pack whole, and writes it again if its names allow it.
fn check(data: &[u8]) {
    let Ok(mut pack) = Arc::new(Cursor::new(data)) else {
        return;
    };
    let entries = pack.entries().to_vec();
    let table: Vec<NewMember> = entries.iter().map(NewMember::from).collect();
    let mut writer = ArcWriter::new(Vec::new(), pack.version(), &table);
    let mut contents = Vec::new();
    for entry in &entries {
        // They are inside the pack, so they can be read.
        let stored = pack.read_stored(entry).unwrap();
        assert_eq!(stored.len(), entry.size as usize);
        if let Ok(head) = unpack_head(&stored, 32) {
            Kind::detect(&head);
        }
        let _ = unpack(&stored);
        if let Ok(writer) = &mut writer {
            writer.write(&stored[..]).unwrap();
        }
        contents.push(stored);
    }
    let Ok(writer) = writer else { return };
    let copy = writer.finish().unwrap();
    let mut copy = Arc::new(Cursor::new(copy)).unwrap();
    assert_eq!(copy.version(), pack.version());
    let copied = copy.entries().to_vec();
    assert_eq!(copied.len(), entries.len());
    for ((a, b), data) in entries.iter().zip(&copied).zip(contents) {
        assert_eq!(
            (&a.name_bytes, a.size, a.extra),
            (&b.name_bytes, b.size, b.extra)
        );
        assert_eq!(copy.read_stored(b).unwrap(), data);
    }
}

/// A pack with members made from the data, split at its NULs.
fn build(version: Version, data: &[u8]) -> Option<Vec<u8>> {
    let members: Vec<(&[u8], &[u8])> = data
        .split(|&b| b == 0)
        .map(|member| member.split_at(member.len().min(12)))
        .collect();
    let table: Vec<_> = members
        .iter()
        .map(|(name, contents)| NewMember {
            name_bytes: name.to_vec(),
            size: contents.len() as u32,
            extra: Default::default(),
        })
        .collect();
    let mut writer = ArcWriter::new(Vec::new(), version, &table).ok()?;
    for (_, contents) in &members {
        writer.write(*contents).unwrap();
    }
    Some(writer.finish().unwrap())
}

// A pack, or the members of one of either version.
fuzz_target!(|data: &[u8]| {
    let Some((&kind, data)) = data.split_first() else {
        return;
    };
    let version = match kind {
        0 => return check(data),
        1 => Version::V1,
        _ => Version::V2,
    };
    if let Some(pack) = build(version, data) {
        check(&pack);
    }
});
