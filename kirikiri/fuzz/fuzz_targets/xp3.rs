#![no_main]

use std::io::Cursor;

use kirikiri::xp3::MAGIC;
use kirikiri::{Kind, Xp3, Xp3Error, Xp3Writer};
use libfuzzer_sys::fuzz_target;

/// Reads a pack whole, and writes it again if its names allow it.
fn check(data: &[u8]) {
    let Ok(mut pack) = Xp3::new(Cursor::new(data)) else {
        return;
    };
    let entries = pack.entries().to_vec();
    let mut writer = Some(Xp3Writer::like(Cursor::new(Vec::new()), &mut pack).unwrap());
    let mut contents = Vec::new();
    for entry in &entries {
        let read = pack.read(entry).ok();
        if let Some(read) = &read {
            assert_eq!(read.len() as u64, entry.size);
            let head = pack.read_head(entry, Kind::HEAD_SIZE).unwrap();
            assert_eq!(head, read[..read.len().min(Kind::HEAD_SIZE)]);
            Kind::detect(&entry.name, &head);
        }
        contents.push(read);
        if let Some(open) = &mut writer {
            match open.copy(&mut pack, entry) {
                Ok(()) => {}
                Err(Xp3Error::BadName(_) | Xp3Error::RepeatedName(_)) => writer = None,
                // The segments are inside the pack.
                Err(e) => panic!("{e}"),
            }
        }
    }
    let Some(writer) = writer else { return };
    let copy = writer.finish().unwrap().into_inner();
    let mut copy = Xp3::new(Cursor::new(copy)).unwrap();
    let copied = copy.entries().to_vec();
    assert_eq!(copied.len(), entries.len());
    for ((a, b), read) in entries.iter().zip(&copied).zip(contents) {
        assert_eq!(
            (&a.name, a.flags, a.size, a.stored, a.adler),
            (&b.name, b.flags, b.size, b.stored, b.adler)
        );
        assert_eq!(copy.read(b).ok(), read);
    }
}

/// A pack with members made from the data, split at its NULs.
fn build(data: &[u8]) -> Option<Vec<u8>> {
    let mut writer = Xp3Writer::new(Cursor::new(Vec::new())).unwrap();
    for member in data.split(|&b| b == 0) {
        let (name, contents) = member.split_at(member.len().min(8));
        (writer.add(&String::from_utf8_lossy(name), 0, contents)).ok()?;
    }
    Some(writer.finish().unwrap().into_inner())
}

// A pack, an index that is not compressed, after some bytes for its members,
// or the members of a pack.
fuzz_target!(|data: &[u8]| {
    let Some((&kind, data)) = data.split_first() else {
        return;
    };
    match kind {
        0 => check(data),
        1 => {
            let Some((&size, rest)) = data.split_first() else {
                return;
            };
            let (members, index) = rest.split_at(rest.len().min(size.into()));
            let mut pack = MAGIC.to_vec();
            pack.extend((19 + members.len() as u64).to_le_bytes());
            pack.extend(members);
            pack.push(0);
            pack.extend((index.len() as u64).to_le_bytes());
            pack.extend(index);
            check(&pack);
        }
        _ => {
            if let Some(pack) = build(data) {
                check(&pack);
            }
        }
    }
});
