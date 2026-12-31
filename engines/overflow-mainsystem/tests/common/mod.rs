//! Picture checks shared by the game data tests.

pub mod scripts;

use std::collections::{BTreeMap, BTreeSet};

use overflow_mainsystem::Image;
use overflow_mainsystem::graphic::{
    Bgd, Cgd, Chr, Manp, SeqOp, decode_alp, decode_texb, parse_anim,
};

/// What the checked pictures held.
#[derive(Default)]
pub struct Pictures {
    /// Members by upper-case extension.
    pub counts: BTreeMap<String, usize>,
    /// `.CGD` files without an animation block.
    pub cgd_without_block: usize,
    /// Parts of `.CGD` pictures, whose frame 0 is the picture under it.
    pub cgd_parts: usize,
    /// Parts of sprites, whose place is clear in the sprite.
    pub chr_parts: usize,
    /// Sprite parts that reach outside the sprite.
    pub chr_outside: usize,
    /// Parts by (frame count, variant, reserved).
    pub shapes: BTreeMap<(u16, i16, u16), usize>,
    /// The characters the parts belong to.
    pub characters: BTreeSet<i16>,
    /// MANP instructions by kind.
    pub ops: BTreeMap<String, usize>,
    /// Decoded pictures by (width, height), for the sizes a game uses.
    pub sizes: BTreeMap<(String, u32, u32), usize>,
}

impl Pictures {
    /// Checks a picture member; returns `false` if `ext` is not a picture.
    /// `.CMAP` only parses here: each game checks its own maps.
    pub fn check(&mut self, ext: &str, data: &[u8], what: &str) -> bool {
        let image = match ext {
            "BGD" => {
                let h = Bgd::parse(data).unwrap();
                assert_eq!(h.data_size, h.width * h.height * 3 / 2, "{what}");
                assert_eq!(data.len(), 16 + h.data_size as usize, "{what}");
                assert_eq!(h.reserved, 0, "{what}");
                Bgd::decode(data).unwrap_or_else(|err| panic!("{what}: {err}"))
            }
            "CGD" => {
                let h = Cgd::parse(data).unwrap();
                let (base, end) = Cgd::decode(data).unwrap_or_else(|err| panic!("{what}: {err}"));
                if h.anim_offset == 0 {
                    // Pictures without a block count the size without the
                    // header and pad the stream to 4 bytes.
                    assert_eq!(h.file_size as usize + 16, data.len(), "{what}");
                    assert_eq!(end.next_multiple_of(4), data.len(), "{what}");
                    self.cgd_without_block += 1;
                } else {
                    // The block starts at the next 4-byte boundary.
                    assert_eq!(h.file_size as usize, data.len(), "{what}");
                    assert_eq!(end.next_multiple_of(4), h.anim_offset as usize, "{what}");
                    let block = h.anim_block(data).unwrap().unwrap();
                    self.parts(&base, block, (0, 0), false, what);
                }
                base
            }
            "CHR" => self.chr(data, what),
            "MANP" => {
                let m = Manp::parse(data).unwrap_or_else(|err| panic!("{what}: {err}"));
                let ids: Vec<i32> = m.frames.iter().map(|(id, _)| *id).collect();
                for (id, frame) in &m.frames {
                    self.chr(frame, &format!("{what}#{id}"));
                }
                assert!(!m.seqs.sequences.is_empty(), "{what}");
                for &(seq, _) in &m.seqs.sequences {
                    let mut depth = 0i32;
                    for op in m.seqs.sequence(seq).unwrap() {
                        match op {
                            SeqOp::Frame(n) => assert!(ids.contains(&(n as i32)), "{what}"),
                            SeqOp::Loop(_) | SeqOp::TimedLoop(_) => depth += 1,
                            SeqOp::LoopEnd | SeqOp::TimedLoopEnd => depth -= 1,
                            SeqOp::Unknown(w) => panic!("{what}: op {w:#x}"),
                            _ => {}
                        }
                        *self
                            .ops
                            .entry(format!("{op:?}").split('(').next().unwrap().to_owned())
                            .or_default() += 1;
                    }
                    assert_eq!(depth, 0, "{what}: unbalanced loops");
                }
                self.count(ext);
                return true;
            }
            "CMAP" => {
                let map = overflow_mainsystem::Cmap::parse(data).unwrap();
                assert_eq!(data.len(), 8 + map.ids.len(), "{what}");
                map.to_image()
            }
            "TEXB" => {
                let img = decode_texb(data).unwrap_or_else(|err| panic!("{what}: {err}"));
                assert_eq!(data.len(), 8 + img.rgba.len(), "{what}");
                img
            }
            "ALP" => {
                let img = decode_alp(data).unwrap_or_else(|err| panic!("{what}: {err}"));
                assert_eq!(data.len(), 8 + img.rgba.len() / 4, "{what}");
                img
            }
            _ => return false,
        };
        *self
            .sizes
            .entry((ext.to_owned(), image.width, image.height))
            .or_default() += 1;
        self.count(ext);
        true
    }

    fn count(&mut self, ext: &str) {
        *self.counts.entry(ext.to_owned()).or_default() += 1;
    }

    fn chr(&mut self, data: &[u8], what: &str) -> Image {
        let h = Chr::parse(data).unwrap();
        assert_eq!(h.size as usize, data.len(), "{what}");
        assert_eq!(h.reserved, [0, 0], "{what}");
        let (base, end) = Chr::decode(data).unwrap_or_else(|err| panic!("{what}: {err}"));
        assert_eq!(end.next_multiple_of(4), h.rows_end as usize, "{what}");
        self.parts(&base, h.anim_block(data).unwrap(), (h.x, h.y), true, what);
        base
    }

    /// Checks the parts of `block` drawn over `base`, whose top left is at
    /// `origin` in the parts' coordinates.
    fn parts(&mut self, base: &Image, block: &[u8], origin: (i32, i32), sprite: bool, what: &str) {
        let (parts, end) = parse_anim(block).unwrap_or_else(|err| panic!("{what}: {err}"));
        assert_eq!(end, block.len(), "{what}");
        for part in &parts {
            *self
                .shapes
                .entry((part.frame_count, part.variant, part.reserved))
                .or_default() += 1;
            self.characters.insert(part.character);
            for f in 0..usize::from(part.frame_count) {
                assert!(part.frame(f).is_some(), "{what}: frame {f}");
            }
            let (x, y) = (i32::from(part.x) - origin.0, i32::from(part.y) - origin.1);
            let (w, h) = (i32::from(part.width), i32::from(part.height));
            if x < 0 || y < 0 || x + w > base.width as i32 || y + h > base.height as i32 {
                assert!(sprite, "{what}: part outside the picture");
                self.chr_outside += 1;
                self.chr_parts += 1;
                continue;
            }
            let frame = part.frame(0).unwrap();
            let mut same = 0;
            let mut clear = 0;
            for j in 0..h {
                for i in 0..w {
                    let b = (((y + j) * base.width as i32 + x + i) * 4) as usize;
                    let f = ((j * w + i) * 4) as usize;
                    same += usize::from(base.rgba[b..b + 4] == frame.rgba[f..f + 4]);
                    clear += usize::from(base.rgba[b + 3] == 0);
                }
            }
            if sprite {
                assert_eq!(
                    clear,
                    (w * h) as usize,
                    "{what}: sprite not clear under its part"
                );
                self.chr_parts += 1;
            } else {
                assert_eq!(
                    same,
                    (w * h) as usize,
                    "{what}: frame 0 differs from the picture"
                );
                self.cgd_parts += 1;
            }
        }
    }
}

/// The upper-case extension of a member name.
pub fn extension(name: &str) -> String {
    name.rsplit_once('.')
        .map_or("", |(_, x)| x)
        .to_ascii_uppercase()
}

/// The Ogg CRC: polynomial 0x04C11DB7, no reflection, starting at 0.
#[allow(dead_code)] // 妹でいこう！ has no Ogg
fn ogg_crc(data: &[u8]) -> u32 {
    data.iter().fold(0u32, |mut crc, &b| {
        crc ^= u32::from(b) << 24;
        for _ in 0..8 {
            crc = if crc & 0x8000_0000 != 0 {
                (crc << 1) ^ 0x04C1_1DB7
            } else {
                crc << 1
            };
        }
        crc
    })
}

/// Walks the Ogg pages of a whole file: one logical stream, pages in order
/// with good checksums up to the last byte, beginning and end flagged, and a
/// Vorbis identification header first. Returns (channels, sample rate).
#[allow(dead_code)]
pub fn check_ogg(data: &[u8], what: &str) -> (u8, u32) {
    let mut at = 0;
    let mut sequence = 0;
    let mut serial = None;
    let mut last_flags = 0;
    let mut first_page = Vec::new();
    while at < data.len() {
        let page = &data[at..];
        assert!(
            page.len() >= 27 && &page[..4] == b"OggS",
            "{what}: page at {at:#x}"
        );
        assert_eq!(page[4], 0, "{what}: version");
        let flags = page[5];
        assert_eq!(flags & 2 != 0, at == 0, "{what}: beginning flag at {at:#x}");
        let page_serial = u32::from_le_bytes(page[14..18].try_into().unwrap());
        assert_eq!(*serial.get_or_insert(page_serial), page_serial, "{what}");
        let page_sequence = u32::from_le_bytes(page[18..22].try_into().unwrap());
        assert_eq!(page_sequence, sequence, "{what}: page at {at:#x}");
        let segments = usize::from(page[26]);
        let body: usize = page[27..27 + segments]
            .iter()
            .map(|&n| usize::from(n))
            .sum();
        let size = 27 + segments + body;
        let mut copy = page[..size].to_vec();
        copy[22..26].fill(0);
        let crc = u32::from_le_bytes(page[22..26].try_into().unwrap());
        assert_eq!(ogg_crc(&copy), crc, "{what}: checksum of page at {at:#x}");
        if at == 0 {
            first_page = page[27 + segments..size].to_vec();
        }
        last_flags = flags;
        sequence += 1;
        at += size;
    }
    assert_eq!(at, data.len(), "{what}");
    assert!(last_flags & 4 != 0, "{what}: no end flag");
    assert_eq!(&first_page[..7], b"\x01vorbis", "{what}");
    let channels = first_page[11];
    let rate = u32::from_le_bytes(first_page[12..16].try_into().unwrap());
    (channels, rate)
}
