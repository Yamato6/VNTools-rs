//! Checks of the graphic formats against a real game install.
//!
//! Set `ADV3_GAME_DIR` to the folder that contains `PACK\`. Without it these
//! tests are skipped, so CI never needs copyrighted data.

use std::path::PathBuf;

use overflow_adv2::Anim;
use overflow_adv3::Pack;
use overflow_adv3::graphic;

fn graphic_pack() -> Option<PathBuf> {
    let dir = std::env::var_os("ADV3_GAME_DIR")?;
    Some(PathBuf::from(dir).join("PACK").join("GRAPHIC.DAT"))
}

#[test]
fn snow_radish_every_event_picture_decodes() {
    let Some(path) = graphic_pack() else {
        eprintln!("ADV3_GAME_DIR not set, skipping");
        return;
    };
    let mut pack = Pack::open(&path).unwrap();
    let entries = pack.entries().to_vec();
    let mut count = 0usize;
    for entry in entries
        .iter()
        .filter(|e| e.name.to_ascii_lowercase().ends_with(".evd"))
    {
        let data = pack.read(entry).unwrap();
        let image = graphic::decode_evd(&data).unwrap_or_else(|e| panic!("{}: {e}", entry.name));
        assert_eq!((image.width, image.height), (800, 600), "{}", entry.name);
        count += 1;
    }
    assert_eq!(count, 135);
}

#[test]
fn snow_radish_every_img_decodes() {
    let Some(path) = graphic_pack() else {
        eprintln!("ADV3_GAME_DIR not set, skipping");
        return;
    };
    let mut pack = Pack::open(&path).unwrap();
    let entries = pack.entries().to_vec();
    let mut count = 0usize;
    for entry in entries
        .iter()
        .filter(|e| e.name.to_ascii_lowercase().ends_with(".img"))
    {
        let data = pack.read(entry).unwrap();
        graphic::decode_img(&data).unwrap_or_else(|e| panic!("{}: {e}", entry.name));
        count += 1;
    }
    assert_eq!(count, 46);
}

#[test]
fn snow_radish_every_anm_decodes_as_overlay_animation() {
    let Some(path) = graphic_pack() else {
        eprintln!("ADV3_GAME_DIR not set, skipping");
        return;
    };
    let mut pack = Pack::open(&path).unwrap();
    let entries = pack.entries().to_vec();
    let mut count = 0usize;
    for entry in entries
        .iter()
        .filter(|e| e.name.to_ascii_lowercase().ends_with(".anm"))
    {
        let data = pack.read(entry).unwrap();
        let anim = Anim::parse(&data).unwrap_or_else(|e| panic!("{}: {e}", entry.name));
        // Raw BGR frames only; `.char` frames are checked by the sprite test.
        for frame in anim
            .frames
            .iter()
            .filter(|f| matches!(f.encoding, overflow_adv2::anim::FrameEncoding::Bgr))
        {
            anim.decode_frame(&data, frame)
                .unwrap_or_else(|e| panic!("{}: {e}", entry.name));
        }
        count += 1;
    }
    assert_eq!(count, 184);
}

#[test]
fn snow_radish_every_sprite_decodes() {
    let Some(dir) = std::env::var_os("ADV3_GAME_DIR") else {
        eprintln!("ADV3_GAME_DIR not set, skipping");
        return;
    };
    let path = PathBuf::from(dir).join("PACK").join("GRAPHIC.DAT");
    let mut pack = Pack::open(&path).unwrap();
    let entries = pack.entries().to_vec();
    let mut sprites = 0usize;
    for entry in entries
        .iter()
        .filter(|e| e.name.to_ascii_lowercase().ends_with(".chd"))
    {
        let data = pack.read(entry).unwrap();
        graphic::decode_sprite(&data).unwrap_or_else(|e| panic!("{}: {e}", entry.name));
        sprites += 1;
    }
    for entry in entries
        .iter()
        .filter(|e| e.name.to_ascii_lowercase().ends_with(".anm"))
    {
        let data = pack.read(entry).unwrap();
        let anim = Anim::parse(&data).unwrap();
        for frame in &anim.frames {
            let bytes = &data[frame.offset..frame.offset + frame.size];
            match frame.encoding {
                overflow_adv2::anim::FrameEncoding::Char => {
                    graphic::decode_sprite(bytes).unwrap_or_else(|e| panic!("{}: {e}", entry.name));
                    sprites += 1;
                }
                overflow_adv2::anim::FrameEncoding::Bgr => {
                    anim.decode_frame(&data, frame)
                        .unwrap_or_else(|e| panic!("{}: {e}", entry.name));
                }
            }
        }
    }
    assert_eq!(sprites, 648);
}

/// The 20-byte sprite header of an `.anm` `.char` frame is `(x, y, width,
/// height)` with respect to its track rectangle: `x` and `width` always lie
/// inside the track horizontally, and `y` inside the track vertically. Whether
/// `y` is the top or the bottom edge is still open (some sprites extend below
/// the track). Sequence-layout files have no tracks and are counted apart.
#[test]
fn snow_radish_anm_sprite_header_sits_in_track() {
    let Some(dir) = std::env::var_os("ADV3_GAME_DIR") else {
        return;
    };
    let path = PathBuf::from(dir).join("PACK").join("GRAPHIC.DAT");
    let mut pack = Pack::open(&path).unwrap();
    let entries = pack.entries().to_vec();
    let word = |d: &[u8], at: usize| u32::from_le_bytes(d[at..at + 4].try_into().unwrap());
    let (mut checked, mut mismatched, mut sequences) = (0usize, 0usize, 0usize);
    for entry in entries
        .iter()
        .filter(|e| e.name.to_ascii_lowercase().ends_with(".anm"))
    {
        let data = pack.read(entry).unwrap();
        let anim = Anim::parse(&data).unwrap();
        if anim.tracks.is_empty() {
            sequences += 1;
            continue;
        }
        for frame in &anim.frames {
            if !matches!(frame.encoding, overflow_adv2::anim::FrameEncoding::Char) {
                continue;
            }
            let rect = anim.tracks[frame.track].rect;
            let h = &data[frame.offset..frame.offset + frame.size];
            let (x, y, w) = (word(h, 4), word(h, 8), word(h, 12));
            checked += 1;
            let inside_x = x >= rect.x && x + w <= rect.x + rect.width;
            let inside_y = y >= rect.y && y < rect.y + rect.height;
            if !(inside_x && inside_y) {
                mismatched += 1;
                if mismatched <= 5 {
                    eprintln!(
                        "{} slot {}: header {:?} track {rect:?}",
                        entry.name,
                        frame.slot,
                        (x, y, w, word(h, 16))
                    );
                }
            }
        }
    }
    eprintln!("char frames {checked}, outside track {mismatched}, sequence files {sequences}");
    assert_eq!(mismatched, 0);
}

/// Diagnostic: where the visible pixels of an `.anm` sprite lie, compared
/// with its header `(x, y, w, h)`, read top-down and bottom-up.
#[test]
fn snow_radish_anm_sprite_pixels_match_header() {
    let Some(dir) = std::env::var_os("ADV3_GAME_DIR") else {
        return;
    };
    let path = PathBuf::from(dir).join("PACK").join("GRAPHIC.DAT");
    let mut pack = Pack::open(&path).unwrap();
    let entries = pack.entries().to_vec();
    let word = |d: &[u8], at: usize| u32::from_le_bytes(d[at..at + 4].try_into().unwrap());
    let (mut checked, mut top_ok, mut bottom_ok, mut empty) = (0usize, 0usize, 0usize, 0usize);
    let mut shown = 0;
    for entry in entries
        .iter()
        .filter(|e| e.name.to_ascii_lowercase().ends_with(".anm"))
    {
        let data = pack.read(entry).unwrap();
        let anim = Anim::parse(&data).unwrap();
        for frame in &anim.frames {
            if !matches!(frame.encoding, overflow_adv2::anim::FrameEncoding::Char) {
                continue;
            }
            let h = &data[frame.offset..frame.offset + frame.size];
            let (x, y, w, ht) = (word(h, 4), word(h, 8), word(h, 12), word(h, 16));
            let img = graphic::decode_sprite(h).unwrap();
            let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0u32, 0u32);
            for row in 0..img.height {
                for col in 0..img.width {
                    let at = (row * img.width + col) as usize * 4 + 3;
                    if img.pixels[at] > 0 {
                        x0 = x0.min(col);
                        x1 = x1.max(col);
                        y0 = y0.min(row);
                        y1 = y1.max(row);
                    }
                }
            }
            checked += 1;
            if x0 > x1 {
                empty += 1;
                continue;
            }
            let fits = |top: u32, bottom: u32| {
                let (t, b) = (i64::from(top), i64::from(bottom));
                x0 >= x && x1 < x + w && t >= i64::from(y) + 1 - i64::from(ht) && b <= i64::from(y)
            };
            if fits(y0, y1) {
                top_ok += 1;
            }
            let (b0, b1) = (img.height - 1 - y1, img.height - 1 - y0);
            if fits(b0, b1) {
                bottom_ok += 1;
            }
            if shown < 3 && !fits(y0, y1) {
                shown += 1;
                eprintln!(
                    "{} slot {}: header {:?} pixels x {x0}..{x1} y {y0}..{y1}",
                    entry.name,
                    frame.slot,
                    (x, y, w, ht)
                );
            }
        }
    }
    eprintln!(
        "sprites {checked}, empty {empty}, inside header top-down {top_ok}, bottom-up {bottom_ok}"
    );
}

/// The track rectangle of each `.anm` (words 19–24) has `w` and `h` equal to
/// its far corner minus the near one, plus one. The two cursor animations
/// have no track (all zero).
#[test]
fn snow_radish_anm_track_size_matches_its_corners() {
    let Some(path) = graphic_pack() else {
        return;
    };
    let mut pack = Pack::open(&path).unwrap();
    let entries = pack.entries().to_vec();
    let (mut sized, mut empty) = (0usize, Vec::new());
    for entry in entries
        .iter()
        .filter(|e| e.name.to_ascii_lowercase().ends_with(".anm"))
    {
        let data = pack.read(entry).unwrap();
        let track = graphic::anm_track(&data).expect("track");
        if track
            == (graphic::Track {
                x: 0,
                y: 0,
                x1: 0,
                y1: 0,
                w: 0,
                h: 0,
            })
        {
            empty.push(entry.name.clone());
            continue;
        }
        assert_eq!(track.w, track.x1 - track.x + 1, "{}: width", entry.name);
        assert_eq!(track.h, track.y1 - track.y + 1, "{}: height", entry.name);
        sized += 1;
    }
    assert_eq!(sized, 182);
    empty.sort();
    assert_eq!(
        empty,
        vec!["cursor01.anm".to_string(), "cursor02.anm".to_string()]
    );
}

/// The `.chd` header is the bounding box of the sprite's visible pixels:
/// `x` is the left edge and `w`, `h` the size. `y` is the top edge in 125
/// files and the bottom edge in 102 (no rule found; the engine never reads it).
/// 14 full-screen overlays (`cgmL`, `cgmR`) have the header `(0, 0, 800, 600)`,
/// which is the whole screen, not a box. Seven more (six `STHTK`, one `map_h01`)
/// are the box with one edge a pixel larger or smaller.
#[test]
fn snow_radish_chd_header_is_the_visible_box() {
    let Some(path) = graphic_pack() else {
        return;
    };
    let mut pack = Pack::open(&path).unwrap();
    let entries = pack.entries().to_vec();
    let word = |d: &[u8], at: usize| u32::from_le_bytes(d[at..at + 4].try_into().unwrap());
    let (mut top, mut bottom, mut full, mut other, mut total) = (0, 0, 0, 0, 0);
    for entry in entries
        .iter()
        .filter(|e| e.name.to_ascii_lowercase().ends_with(".chd"))
    {
        let data = pack.read(entry).unwrap();
        let img = graphic::decode_sprite(&data).unwrap();
        let (x, y, w, h) = (
            i64::from(word(&data, 4)),
            i64::from(word(&data, 8)),
            i64::from(word(&data, 12)),
            i64::from(word(&data, 16)),
        );
        total += 1;
        if (x, y, w, h) == (0, 0, 800, 600) {
            full += 1;
            continue;
        }
        let (mut x0, mut y0, mut x1, mut y1) = (i64::MAX, i64::MAX, -1i64, -1i64);
        for row in 0..img.height {
            for col in 0..img.width {
                let at = (row * img.width + col) as usize * 4 + 3;
                if img.pixels[at] > 0 {
                    x0 = x0.min(i64::from(col));
                    x1 = x1.max(i64::from(col));
                    y0 = y0.min(i64::from(row));
                    y1 = y1.max(i64::from(row));
                }
            }
        }
        let exact_x = x0 == x && x1 == x + w - 1;
        if exact_x && y0 == y && y1 == y + h - 1 {
            top += 1;
        } else if exact_x && y0 == y - h + 1 && y1 == y {
            bottom += 1;
        } else {
            // Within one pixel of a box on every edge (the box is one pixel
            // bigger or smaller on some side).
            let near = |a: i64, b: i64| (a - b).abs() <= 1;
            let left = near(x0, x);
            let right = near(x1, x + w - 1);
            let top_ok = near(y0, y) && near(y1, y + h - 1);
            let bottom_ok = near(y0, y - h + 1) && near(y1, y);
            if left && right && (top_ok || bottom_ok) {
                other += 1;
            } else {
                panic!(
                    "{}: header ({x},{y},{w},{h}) does not match pixels ({x0},{y0})-({x1},{y1})",
                    entry.name
                );
            }
        }
    }
    assert_eq!(total, 248);
    assert_eq!(full, 14);
    assert_eq!(top, 125);
    assert_eq!(bottom, 102);
    assert_eq!(other, 7);
}
