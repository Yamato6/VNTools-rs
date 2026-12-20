//! Checks against a Pleasure Box install (engine build 201).
//!
//! Set `PBOX_GAME_DIR` to the folder that contains `pack\`. Without it these
//! tests are skipped, so CI never needs copyrighted data.

use std::path::PathBuf;

use overflow_adv2::Pack;
use overflow_adv2::pack::Layout;

fn pack_path(name: &str) -> Option<PathBuf> {
    let dir = std::env::var_os("PBOX_GAME_DIR")?;
    Some(PathBuf::from(dir).join("pack").join(name))
}

/// Expected entry counts for Pleasure Box.
const PLEASURE_BOX: &[(&str, usize)] = &[
    ("script.dat", 81),
    ("sound.dat", 134),
    ("graphic.dat", 1604),
    ("voice.dat", 5926),
];

#[test]
fn pbox_packs_open_and_every_member_reads() {
    for &(name, count) in PLEASURE_BOX {
        let Some(path) = pack_path(name) else {
            eprintln!("PBOX_GAME_DIR not set, skipping {name}");
            return;
        };
        let mut pack = Pack::open(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(pack.layout(), Layout::Adv201, "{name}");
        assert_eq!(pack.trailer().unknown, None, "{name}");
        assert_eq!(pack.entries().len(), count, "{name} entry count");

        // Members are stored back to back from offset 0 up to the index.
        let entries = pack.entries().to_vec();
        let mut expected_offset = 0u64;
        for entry in &entries {
            assert_eq!(
                u64::from(entry.offset),
                expected_offset,
                "{name}: {}",
                entry.name
            );
            expected_offset += u64::from(entry.packed_size);
            // Header byte 3 bit 1 makes the engine read a big-endian size
            // prefix and look for a patch in `SUB.DAT`; no shipped member
            // uses it.
            assert_eq!(entry.header[3] & 2, 0, "{name}: {}", entry.name);

            let data = pack
                .read(entry)
                .unwrap_or_else(|e| panic!("{name}: {}: {e}", entry.name));
            assert_eq!(data.len(), entry.size as usize, "{name}: {}", entry.name);
        }
        assert_eq!(expected_offset, pack.data_end(), "{name}: data end");
    }
}

#[test]
fn pbox_every_graphic_decodes() {
    use overflow_adv2::graphic::{self, GraphicKind};

    let Some(path) = pack_path("graphic.dat") else {
        eprintln!("PBOX_GAME_DIR not set, skipping");
        return;
    };
    let mut pack = Pack::open(&path).unwrap();
    let entries = pack.entries().to_vec();
    let mut pictures = 0usize;
    let mut animations = 0usize;
    let mut patches = 0usize;
    let mut bitmaps = 0usize;
    for entry in &entries {
        assert!(graphic::is_graphic(&entry.name), "{}", entry.name);
        let data = pack.read(entry).unwrap();
        let decoded =
            graphic::decode(&entry.name, &data).unwrap_or_else(|e| panic!("{}: {e}", entry.name));
        assert!(!decoded.is_empty(), "{}", entry.name);
        match graphic::kind(&entry.name, data.len()).unwrap() {
            GraphicKind::Anim => animations += 1,
            GraphicKind::Sanm => {
                // Mini game patches stay on the 800x600 screen.
                let picture = &decoded[0];
                let (x, y) = picture.position.unwrap();
                assert!(x + picture.image.width <= 800, "{}", entry.name);
                assert!(y + picture.image.height <= 600, "{}", entry.name);
                patches += 1;
            }
            GraphicKind::Bmp => {
                assert_eq!(
                    (decoded[0].image.width, decoded[0].image.height),
                    (800, 600)
                );
                bitmaps += 1;
            }
            _ => {}
        }
        pictures += decoded.len();
    }
    assert_eq!((patches, bitmaps), (41, 1));
    // The 284 animations hold 1143 frames between them.
    assert_eq!(animations, 284);
    assert_eq!(pictures, 1604 - 284 + 1143);
}

/// The wallpapers in `OMAKE\bmp`: `.LZ` files holding 24-bit BMPs.
#[test]
fn pbox_omake_wallpapers_unpack() {
    use overflow_adv2::{graphic, lzfile};

    let Some(dir) = std::env::var_os("PBOX_GAME_DIR") else {
        eprintln!("PBOX_GAME_DIR not set, skipping");
        return;
    };
    let dir = PathBuf::from(dir).join("OMAKE").join("bmp");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lz")))
        .collect();
    files.sort();
    assert_eq!(files.len(), 33);
    for path in &files {
        let data = std::fs::read(path).unwrap();
        let (header, file) =
            lzfile::read(&data).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert!(header.is_compressed(), "{}", path.display());
        assert_eq!(header.flags, [0, 0, 1, 0], "{}", path.display());
        // The stored data runs to the end of the file.
        assert_eq!(
            lzfile::HEADER_SIZE + header.packed_size as usize,
            data.len(),
            "{}",
            path.display()
        );
        // `PB01_800.LZ` holds `PB01_800.BMP`.
        let stem = path.file_stem().unwrap().to_string_lossy();
        assert_eq!(header.name, format!("{stem}.BMP"), "{}", path.display());
        let image = graphic::decode(&header.name, &file).unwrap()[0]
            .image
            .clone();
        let size = (image.width, image.height);
        assert!(
            [(800, 600), (1024, 768), (1280, 960)].contains(&size),
            "{}: {size:?}",
            path.display()
        );
    }
}
