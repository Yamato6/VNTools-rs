//! Checks against a real game install.
//!
//! Set `CS2_GAME_DIR` to the グリザイアの果実 folder, the one with
//! `Grisaia.exe`. Without it these tests are skipped, so CI never needs
//! copyrighted data. Run them in release.

use std::fs::File;
use std::io::{self, BufReader, Read, Write};
use std::path::PathBuf;

use ares_cs2::{Int, IntWriter, find_passphrase, key, key_from_passphrase};

const PASSPHRASE: &str = "FW-XGHSGKCJ";

fn game_dir() -> Option<PathBuf> {
    std::env::var_os("CS2_GAME_DIR").map(PathBuf::from)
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

#[test]
fn the_passphrase_is_in_the_program_and_the_settings() {
    let Some(dir) = game_dir() else { return };
    let found = find_passphrase(&dir).unwrap().unwrap();
    assert_eq!(found.text, PASSPHRASE);
    let read = |name: &str| std::fs::read(dir.join(name)).ok();
    for name in ["Grisaia.exe", "Grisaia.exe.orig"] {
        if let Some(program) = read(name) {
            let text = key::passphrase_from_program(&program);
            assert_eq!(text.as_deref(), Some(PASSPHRASE), "{name}");
        }
    }
    let settings = read("config/startup.xml").unwrap();
    let text = key::passphrase_from_startup(&settings);
    assert_eq!(text.as_deref(), Some(PASSPHRASE));
}

/// Deciphers every member and writes the pack again from the contents: it
/// must give its bytes.
fn check_pack(name: &str, members: usize) {
    let Some(dir) = game_dir() else { return };
    let path = dir.join(name);
    if name == "update90.int" && !path.is_file() {
        return; // from the English patch
    }
    let mut pack = Int::open(&path, key_from_passphrase(PASSPHRASE)).unwrap();
    let entries = pack.entries().to_vec();
    assert_eq!(entries.len(), members);
    assert_eq!(pack.encryption().is_some(), name != "update90.int");

    let compare = Compare {
        original: BufReader::new(File::open(&path).unwrap()),
        position: 0,
    };
    let table: Vec<_> = entries
        .iter()
        .map(|e| (e.name_bytes.clone(), e.size))
        .collect();
    let encryption = pack.encryption().cloned();
    let mut writer = IntWriter::new(compare, &table, encryption.as_ref()).unwrap();
    for entry in &entries {
        let data = pack.read(entry).unwrap();
        writer.write(&data[..]).unwrap();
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
            check_pack(concat!(stringify!($name), ".int"), $members);
        })*
    };
}

pack_tests! {
    bgm: 41;
    config: 8;
    export: 81;
    fes: 40;
    image00: 675;
    image01: 1052;
    image02: 565;
    image03: 8638;
    image04: 21894;
    image05: 18152;
    image06: 16702;
    image07: 10300;
    kcs: 18;
    kx2: 3;
    mot: 55;
    movie: 13;
    pcm_a: 3543;
    pcm_b: 5700;
    pcm_c: 5058;
    pcm_d: 3792;
    pcm_e: 5350;
    pcm_f: 760;
    pcm_g: 1004;
    pcm_h: 831;
    pcm_i: 3279;
    ptcl: 13;
    scene: 278;
    se: 1172;
    update90: 501;
}
