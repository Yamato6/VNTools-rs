//! Checks against a real game install.
//!
//! Set `CS2_GAME_DIR` to the グリザイアの果実 folder, the one with
//! `Grisaia.exe`. Without it these tests are skipped, so CI never needs
//! copyrighted data. Run them in release.

use std::fs::File;
use std::io::{self, BufReader, Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use ares_cs2::hg3::Streams;
use ares_cs2::text::{self, Issue, TextKind, Translation, entries};
use ares_cs2::{Cst, Hg3, Int, IntWriter, cst, find_passphrase, key, key_from_passphrase};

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

/// Decodes every frame of a pack's pictures and encodes it again: it must
/// give the same streams, and the parsed file the same bytes.
fn check_pictures(name: &str, pictures: usize, frames: usize) {
    let Some(dir) = game_dir() else { return };
    let path = dir.join(name);
    if name == "update90.int" && !path.is_file() {
        return; // from the English patch
    }
    let key = key_from_passphrase(PASSPHRASE);
    let mut entries = Int::open(&path, key).unwrap().entries().to_vec();
    entries.retain(|e| e.extension() == "hg3");
    assert_eq!(entries.len(), pictures);
    let (next, count) = (AtomicUsize::new(0), AtomicUsize::new(0));
    std::thread::scope(|scope| {
        for _ in 0..2 {
            scope.spawn(|| {
                let mut pack = Int::open(&path, key).unwrap();
                while let Some(entry) = entries.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let name = &entry.name;
                    let data = pack.read(entry).unwrap();
                    let picture = Hg3::parse(&data).unwrap_or_else(|e| panic!("{name}: {e}"));
                    assert!(picture.to_bytes() == data, "{name}");
                    for frame in &picture.frames {
                        let info = frame.info().unwrap();
                        let streams = frame.streams().unwrap_or_else(|e| panic!("{name}: {e}"));
                        let rgba = streams.decode(&info).unwrap();
                        let again = Streams::encode(&info, &rgba).unwrap();
                        assert!(again == streams, "{name}: other streams");
                    }
                    count.fetch_add(picture.frames.len(), Ordering::Relaxed);
                }
            });
        }
    });
    assert_eq!(count.into_inner(), frames);
}

macro_rules! picture_tests {
    ($($name:ident: $pack:literal, $pictures:literal, $frames:literal;)*) => {
        $(#[test]
        fn $name() {
            check_pictures($pack, $pictures, $frames);
        })*
    };
}

picture_tests! {
    pictures_00: "image00.int", 470, 934;
    pictures_01: "image01.int", 1052, 3051;
    pictures_02: "image02.int", 565, 2202;
    pictures_03: "image03.int", 8638, 9187;
    pictures_04: "image04.int", 21894, 21955;
    pictures_05: "image05.int", 18152, 18211;
    pictures_06: "image06.int", 16702, 16702;
    pictures_07: "image07.int", 10300, 10426;
    pictures_90: "update90.int", 216, 2474;
}

/// Reads every script and writes it again: it must give the same bytes
/// before zlib. `texts` counts messages, lines with a name, titles and
/// choices; `cut`, the titles and choices the game shows only a part of, as
/// they are and with an `x` before.
fn check_scripts(name: &str, texts: [usize; 4], cut: [usize; 2]) {
    let Some(dir) = game_dir() else { return };
    let path = dir.join(name);
    if name == "update90.int" && !path.is_file() {
        return; // from the English patch
    }
    let mut pack = Int::open(&path, key_from_passphrase(PASSPHRASE)).unwrap();
    let mut members = pack.entries().to_vec();
    members.retain(|e| e.extension() == "cst");
    assert_eq!(members.len(), 278);
    let mut found = [0; 4];
    let mut found_cut = [0; 2];
    for entry in &members {
        let name = &entry.name;
        let data = pack.read(entry).unwrap();
        let script = Cst::parse(&data).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(
            script.to_unpacked() == cst::unpack(&data).unwrap(),
            "{name}"
        );
        assert_eq!(Cst::parse(&script.to_bytes()).unwrap(), script, "{name}");

        for text in entries(&script) {
            assert!(!text.text.contains('\u{fffd}'), "{name}: {text:?}");
            let kind = match text.kind {
                TextKind::Message => 0,
                TextKind::Name => 1,
                TextKind::Title => 2,
                TextKind::Choice => 3,
            };
            found[kind] += text.lines.len();
            if kind >= 2 {
                // What is before the text is ASCII.
                let prefix = &script.lines[text.lines[0]].text[..text.prefix];
                let line = std::str::from_utf8(prefix).unwrap().to_owned() + &text.text;
                let index = if line.starts_with("scene ") { 1 } else { 2 };
                let shown = text::argument(&line, index).unwrap();
                let whole = shown == text.text || format!("(:{shown})") == text.text;
                found_cut[0] += usize::from(!whole);
            }
        }

        // Every text can be written: with an `x` before it.
        let mut catalog = text::export(name, &script, "", None);
        for message in &mut catalog.messages {
            message.string = format!("x{}", message.id);
        }
        let mut translation = Translation::default();
        assert_eq!(translation.add_catalog(name, &catalog), []);
        let applied = translation.apply(name, &script, None);
        for issue in &applied.issues {
            assert!(matches!(issue, Issue::Cut { .. }), "{name}: {issue}");
        }
        found_cut[1] += applied.issues.len();
        let back = entries(&applied.script);
        assert_eq!(back.len(), catalog.messages.len(), "{name}");
        for (text, message) in back.iter().zip(&catalog.messages) {
            assert_eq!(text.text, message.string, "{name}");
        }
    }
    assert_eq!(found, texts);
    assert_eq!(found_cut, cut);
}

#[test]
fn scripts_of_the_game() {
    check_scripts("scene.int", [65909, 40279, 321, 25], [2, 2]);
}

#[test]
fn scripts_of_the_patch() {
    check_scripts("update90.int", [66353, 40277, 148, 25], [0, 23]);
}
