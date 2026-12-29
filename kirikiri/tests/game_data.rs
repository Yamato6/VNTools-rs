//! Checks against a real game install.
//!
//! Set `KRKR_GAME_DIR` to the ノーブル☆ワークス folder, the one with
//! `nobleworks.exe`. Without it these tests are skipped, so CI never needs
//! copyrighted data. Run them in release.

use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::path::PathBuf;

use kirikiri::{Kind, LoadOrder, Psb, Xp3, Xp3Writer, tlg};

fn game_dir() -> Option<PathBuf> {
    std::env::var_os("KRKR_GAME_DIR").map(PathBuf::from)
}

/// A writer that checks every byte against a reader instead of storing it.
struct Compare<R> {
    original: R,
    position: u64,
    end: u64,
}

impl<R: Read> Write for Compare<R> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let mut expected = vec![0; data.len()];
        self.original.read_exact(&mut expected)?;
        if let Some(i) = expected.iter().zip(data).position(|(a, b)| a != b) {
            panic!("first difference at {:#x}", self.position + i as u64);
        }
        self.position += data.len() as u64;
        self.end = self.end.max(self.position);
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<R: Seek> Seek for Compare<R> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.position = self.original.seek(to)?;
        Ok(self.position)
    }
}

/// Reads every member, which checks sizes and checksums, and writes the pack
/// again: it must give its bytes.
fn check_pack(name: &str, members: usize) {
    let Some(dir) = game_dir() else { return };
    let path = dir.join(name);
    let mut pack = Xp3::open(&path).unwrap();
    let entries = pack.entries().to_vec();
    assert_eq!(entries.len(), members);
    let compare = Compare {
        original: BufReader::new(File::open(&path).unwrap()),
        position: 0,
        end: 0,
    };
    let mut writer = Xp3Writer::like(compare, &mut pack).unwrap();
    for entry in &entries {
        pack.read(entry)
            .unwrap_or_else(|e| panic!("{}: {e}", entry.name));
        writer.copy(&mut pack, entry).unwrap();
    }
    let compare = writer.finish().unwrap();
    let len = std::fs::metadata(&path).unwrap().len();
    assert_eq!(compare.end, len, "shorter than the original");
}

/// One test per pack, so they run at the same time.
macro_rules! pack_tests {
    ($($name:ident: $members:literal;)*) => {
        $(#[test]
        fn $name() {
            check_pack(concat!(stringify!($name), ".xp3"), $members);
        })*
    };
}

pack_tests! {
    bgimage: 91;
    bgm: 65;
    data: 622;
    evimage: 1797;
    fgimage: 1999;
    main: 50;
    patch: 98;
    patch2: 8;
    patch3: 82;
    scenario: 33;
    sound: 393;
    video: 35;
    voice: 39933;
}

#[test]
fn the_patches_load_in_order() {
    let Some(dir) = game_dir() else { return };
    let names = (std::fs::read_dir(dir).unwrap())
        .map(|item| item.unwrap().file_name().into_string().unwrap());
    let order = LoadOrder::new(names);
    assert_eq!(order.base.len(), 10);
    assert_eq!(order.patches, ["patch.xp3", "patch2.xp3", "patch3.xp3"]);
    assert_eq!(order.next_patch, "patch4.xp3");
}

/// Decodes every picture of the layered sprites, and writes it again: it must
/// give the same pixels.
fn check_pictures(part: usize) {
    let Some(dir) = game_dir() else { return };
    let mut pack = Xp3::open(dir.join("fgimage.xp3")).unwrap();
    let entries = pack.entries().to_vec();
    for entry in entries.iter().skip(part).step_by(PARTS) {
        let data = pack.read(entry).unwrap();
        if Kind::detect(&entry.name, &data) != Kind::Tlg {
            continue;
        }
        let picture = tlg::decode(&data).unwrap_or_else(|e| panic!("{}: {e}", entry.name));
        let written = tlg::encode(&picture).unwrap();
        assert!(tlg::decode(&written).unwrap() == picture, "{}", entry.name);
    }
}

const PARTS: usize = 8;

macro_rules! picture_tests {
    ($($name:ident: $part:literal;)*) => {
        $(#[test]
        fn $name() {
            check_pictures($part);
        })*
    };
}

picture_tests! {
    pictures_0: 0;
    pictures_1: 1;
    pictures_2: 2;
    pictures_3: 3;
    pictures_4: 4;
    pictures_5: 5;
    pictures_6: 6;
    pictures_7: 7;
}

#[test]
fn psb_data() {
    let Some(dir) = game_dir() else { return };
    let mut count = 0;
    for name in std::fs::read_dir(dir).unwrap() {
        let path = name.unwrap().path();
        if path.extension().is_none_or(|e| e != "xp3") {
            continue;
        }
        let mut pack = Xp3::open(path).unwrap();
        for entry in pack.entries().to_vec() {
            let head = pack.read_head(&entry, Kind::HEAD_SIZE).unwrap();
            if Kind::detect(&entry.name, &head) == Kind::Psb {
                let psb = Psb::new(&pack.read(&entry).unwrap()).unwrap();
                psb.root().unwrap_or_else(|e| panic!("{}: {e}", entry.name));
                count += 1;
            }
        }
    }
    assert_eq!(count, 21);
}
