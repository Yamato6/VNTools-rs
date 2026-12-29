//! Checks against a real game install.
//!
//! Set `BGI_GAME_DIR` to the 大図書館の羊飼い folder, the one with `BGI.exe`.
//! Without it these tests are skipped, so CI never needs copyrighted data.
//! Run them in release.

use std::fs::File;
use std::io::{self, BufReader, Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use buriko_bgi::text::TextKind;
use buriko_bgi::{
    Arc, ArcWriter, Kind, NewMember, Picture, PictureInfo, Script, Version, dsc, sound, text,
    unpack, unpack_head,
};

fn game_dir() -> Option<PathBuf> {
    std::env::var_os("BGI_GAME_DIR").map(PathBuf::from)
}

/// A writer that checks every byte against a reader instead of storing it.
struct Compare<R: Read> {
    original: R,
    position: u64,
}

impl<R: Read> Write for Compare<R> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let mut expected = vec![0u8; data.len()];
        self.original.read_exact(&mut expected)?;
        if let Some(i) = expected.iter().zip(data).position(|(a, b)| a != b) {
            panic!("first difference at {:#x}", self.position + i as u64);
        }
        self.position += data.len() as u64;
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Writes the pack again: it must give its bytes.
fn check_pack(name: &str, members: usize) {
    let Some(dir) = game_dir() else { return };
    let path = dir.join(name);
    let mut pack = Arc::open(&path).unwrap();
    assert_eq!(pack.version(), Version::V1);
    let entries = pack.entries().to_vec();
    assert_eq!(entries.len(), members);
    let table: Vec<_> = entries.iter().map(NewMember::from).collect();
    let compare = Compare {
        original: BufReader::new(File::open(&path).unwrap()),
        position: 0,
    };
    let mut writer = ArcWriter::new(compare, Version::V1, &table).unwrap();
    for entry in &entries {
        writer.write(pack.stored(entry).unwrap()).unwrap();
    }
    let compare = writer.finish().unwrap();
    let len = std::fs::metadata(&path).unwrap().len();
    assert_eq!(compare.position, len, "shorter than the original");
}

/// One test per pack, so they run at the same time.
macro_rules! pack_tests {
    ($($name:ident: $members:literal;)*) => {
        $(#[test]
        fn $name() {
            check_pack(concat!(stringify!($name), ".arc"), $members);
        })*
    };
}

pack_tests! {
    data01000: 232;
    data02001: 926;
    data02002: 894;
    data02003: 728;
    data02004: 980;
    data02005: 677;
    data02006: 7;
    data02007: 430;
    data02008: 194;
    data02009: 294;
    data02010: 312;
    data02011: 77;
    data02012: 52;
    data02013: 35;
    data02074: 19;
    data02099: 2;
    data02101: 104;
    data02102: 121;
    data02103: 44;
    data02104: 129;
    data02105: 105;
    data02107: 17;
    data02108: 35;
    data02109: 22;
    data02110: 27;
    data02111: 3;
    data02400: 199;
    data02410: 8;
    data02500: 410;
    data02510: 10;
    data02800: 47;
    data02810: 180;
    data02820: 766;
    data02830: 635;
    data02840: 456;
    data02845: 5;
    data02850: 71;
    data02890: 26;
    data02900: 58;
    data03000: 568;
    data04001: 4959;
    data04002: 5333;
    data04003: 4618;
    data04004: 5723;
    data04005: 2690;
    data04007: 1754;
    data04008: 1132;
    data04009: 1041;
    data04010: 1107;
    data04011: 381;
    data04012: 388;
    data04013: 112;
    data04021: 159;
    data04051: 393;
    data05000: 90;
    data05010: 257;
    data10001: 17;
    data10002: 17;
    data10003: 17;
    data10004: 17;
    data10005: 17;
    sysgrp: 647;
    sysprg: 95;
    system: 28;
}

/// Unpacks every DSC member of a pack, and packs it again.
fn check_dsc(name: &str, members: usize) {
    let Some(dir) = game_dir() else { return };
    let path = dir.join(name);
    let entries = Arc::open(&path).unwrap().entries().to_vec();
    let next = AtomicUsize::new(0);
    let count = AtomicUsize::new(0);
    let before = AtomicUsize::new(0);
    let after = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                let mut pack = Arc::open(&path).unwrap();
                while let Some(entry) = entries.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let stored = pack.read_stored(entry).unwrap();
                    if !dsc::is_dsc(&stored) {
                        continue;
                    }
                    let data = unpack(&stored).unwrap();
                    let head = pack.read_head(entry, buriko_bgi::HEAD_SIZE).unwrap();
                    let head = unpack_head(&head, 32).unwrap();
                    assert!(
                        head.len() >= 32 && data.starts_with(&head),
                        "{}",
                        entry.name
                    );
                    assert_ne!(Kind::detect(&head), Kind::Other, "{}", entry.name);
                    let packed = dsc::pack(&data).unwrap();
                    assert!(unpack(&packed).unwrap() == data, "{}", entry.name);
                    count.fetch_add(1, Ordering::Relaxed);
                    before.fetch_add(stored.len(), Ordering::Relaxed);
                    after.fetch_add(packed.len(), Ordering::Relaxed);
                }
            });
        }
    });
    assert_eq!(count.into_inner(), members);
    let (before, after) = (before.into_inner(), after.into_inner());
    println!("{name}: {before} bytes in the game, {after} packed again");
    assert!(after <= before + before / 50, "{after} of {before}");
}

#[test]
fn compressed_scripts() {
    check_dsc("data01000.arc", 232);
}

#[test]
fn compressed_pictures() {
    check_dsc("sysgrp.arc", 647);
}

#[test]
fn compressed_programs() {
    check_dsc("sysprg.arc", 95);
}

#[test]
fn compressed_system_files() {
    check_dsc("system.arc", 24);
}

/// Gives the unpacked members of a group of packs to `check`, which counts
/// those it looks at.
fn check_members(prefixes: &[&str], members: usize, check: impl Fn(&str, &[u8]) -> bool + Sync) {
    let Some(dir) = game_dir() else { return };
    let mut jobs = Vec::new();
    for item in std::fs::read_dir(dir).unwrap() {
        let path = item.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().to_lowercase();
        if name.ends_with(".arc") && prefixes.iter().any(|p| name.starts_with(p)) {
            let entries = Arc::open(&path).unwrap().entries().to_vec();
            jobs.extend(entries.into_iter().map(|entry| (path.clone(), entry)));
        }
    }
    let next = AtomicUsize::new(0);
    let count = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                let mut pack: Option<(&PathBuf, Arc<_>)> = None;
                while let Some((path, entry)) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if pack.as_ref().is_none_or(|(open, _)| *open != path) {
                        pack = Some((path, Arc::open(path).unwrap()));
                    }
                    let (_, pack) = pack.as_mut().unwrap();
                    let data = pack.read_stored(entry).unwrap();
                    if check(&entry.name, &unpack(&data).unwrap()) {
                        count.fetch_add(1, Ordering::Relaxed);
                    }
                }
            });
        }
    });
    assert_eq!(count.into_inner(), members);
}

#[test]
fn every_picture_decodes() {
    let prefixes = ["data02", "data1000", "sysgrp"];
    check_members(&prefixes, 9119 + 647, |name, data| {
        let kind = Kind::detect(&data[..32]);
        if !kind.is_picture() {
            return false;
        }
        let info = PictureInfo::read(data).unwrap();
        let picture = Picture::decode(data).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!((picture.width, picture.height), (info.width, info.height));
        // Those of 32 bits all have their alpha channel.
        assert_eq!(picture.channels as u32 * 8, info.bits, "{name}");
        if kind == Kind::Picture {
            assert!(picture.to_raw().unwrap() == data, "{name}");
        }
        true
    });
}

#[test]
fn every_sound_reads_back() {
    let prefixes = ["data03", "data04", "data05", "data1000", "system"];
    check_members(&prefixes, 30_747 + 23, |name, data| {
        if Kind::detect(&data[..32]) != Kind::Sound {
            return false;
        }
        let ogg = sound::ogg(data).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(sound::from_ogg(ogg, None).unwrap() == data, "{name}");
        true
    });
}

/// Every script reads to its end, its text can be written back, and a script
/// with other text reads again.
#[test]
fn every_script_reads_and_takes_a_translation() {
    let texts = AtomicUsize::new(0);
    let kinds = std::sync::Mutex::new(std::collections::HashMap::new());
    check_members(&["data01000"], 232, |name, data| {
        let script = Script::parse(data).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(script.as_bytes(), data);
        assert!(!script.functions().is_empty(), "{name}");
        let entries = text::entries(&script);
        texts.fetch_add(entries.len(), Ordering::Relaxed);
        let mut strings = std::collections::BTreeMap::new();
        for entry in &entries {
            let (bytes, _) = text::encode(&entry.text, None).unwrap();
            strings.extend(entry.numbers.iter().map(|&n| (n, bytes.clone())));
            *kinds.lock().unwrap().entry(entry.kind).or_insert(0) += entry.numbers.len();
        }
        assert_eq!(script.with_strings(&strings), script, "{name}");
        for bytes in strings.values_mut() {
            bytes.extend(b" (new)");
        }
        let new = script.with_strings(&strings);
        assert_eq!(Script::parse(new.as_bytes()).as_ref(), Ok(&new), "{name}");
        let found: usize = text::entries(&new).iter().map(|e| e.numbers.len()).sum();
        assert_eq!(found, strings.len(), "{name}");
        true
    });
    if game_dir().is_some() {
        let kinds = kinds.into_inner().unwrap();
        println!("{} texts, {kinds:?}", texts.into_inner());
        assert_eq!(kinds[&TextKind::Message], 69_121 + 27);
        assert_eq!(kinds[&TextKind::Choice], 125);
        assert_eq!(kinds.get(&TextKind::Other), None);
    }
}

/// The loose scripts of the English patch, where it is installed, were
/// written by another tool.
#[test]
fn loose_scripts_read() {
    let Some(dir) = game_dir() else { return };
    let mut read = 0;
    for item in std::fs::read_dir(dir).unwrap() {
        let path = item.unwrap().path();
        if path.extension().is_some() || !path.is_file() {
            continue;
        }
        let data = std::fs::read(&path).unwrap();
        let data = unpack(&data).unwrap();
        if data.len() < 32 || Kind::detect(&data[..32]) != Kind::Script {
            continue;
        }
        let name = path.display();
        let script = Script::parse(&data).unwrap_or_else(|e| panic!("{name}: {e}"));
        // Its first string is a text: a new one has to be readable too.
        let strings = (0..script.pushes().len()).map(|n| (n, b"new".to_vec()));
        let new = script.with_strings(&strings.collect());
        assert_eq!(Script::parse(new.as_bytes()).as_ref(), Ok(&new), "{name}");
        read += 1;
    }
    println!("{read} loose scripts");
}
