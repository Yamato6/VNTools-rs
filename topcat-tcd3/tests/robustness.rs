//! Damaged input must give an error, never a panic.
//!
//! A small mutation fuzzer that runs on stable Rust: each reader is fed
//! random bytes and mutated copies of seeds (bit flips, overwritten bytes
//! and words, cuts). The seeds are built here; with `TCD3_GAME_DIR` set,
//! real files from the game are added. The `fuzz/` crate has the same
//! targets for `cargo fuzz`.

use std::io::Cursor;
use std::panic::{self, AssertUnwindSafe};
use std::path::PathBuf;

use topcat_tcd3::{Pack, Script, lz, movie, save, spd, tct, text};

/// xorshift64*, so every run tries the same inputs.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

fn mutate(rng: &mut Rng, seed: &[u8], focus: usize) -> Vec<u8> {
    let mut data = seed.to_vec();
    if data.is_empty() {
        return (0..rng.below(64)).map(|_| rng.next() as u8).collect();
    }
    // Most damage goes to the first `focus` bytes, where headers live.
    let span = |rng: &mut Rng, len: usize| {
        if rng.below(4) == 0 {
            rng.below(len)
        } else {
            rng.below(len.min(focus))
        }
    };
    for _ in 0..1 + rng.below(8) {
        if data.is_empty() {
            data.push(rng.next() as u8);
        }
        let len = data.len();
        match rng.below(6) {
            0 => {
                let at = span(rng, len);
                data[at] ^= 1 << rng.below(8);
            }
            1 => {
                let at = span(rng, len);
                data[at] = rng.next() as u8;
            }
            2 if len >= 4 => {
                let at = span(rng, len - 3);
                let v: u32 = match rng.below(4) {
                    0 => 0,
                    1 => u32::MAX,
                    2 => 1 << rng.below(32),
                    _ => rng.next() as u32,
                };
                data[at..at + 4].copy_from_slice(&v.to_le_bytes());
            }
            3 => data.truncate(rng.below(len)),
            4 => {
                let at = span(rng, len);
                data[at] = [0, 0xFF, 0x7F, 0x80][rng.below(4)];
            }
            _ => {
                let extra = rng.below(32);
                data.extend((0..extra).map(|_| rng.next() as u8));
            }
        }
    }
    data
}

/// Runs `reader` on `iterations` inputs from each seed and on random
/// bytes; panics listing the inputs that made it panic.
fn hammer(name: &str, seeds: &[Vec<u8>], focus: usize, iterations: usize, reader: impl Fn(&[u8])) {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15 ^ name.len() as u64);
    let hook = panic::take_hook();
    panic::set_hook(Box::new(|_| {}));
    let mut failures = Vec::new();
    let mut inputs: Vec<Vec<u8>> = seeds.to_vec();
    inputs.push(Vec::new());
    for seed in &inputs {
        for _ in 0..iterations {
            let data = mutate(&mut rng, seed, focus);
            if panic::catch_unwind(AssertUnwindSafe(|| reader(&data))).is_err() {
                failures.push(data);
            }
        }
    }
    panic::set_hook(hook);
    if let Some(first) = failures.first() {
        let head: Vec<String> = first.iter().take(48).map(|b| format!("{b:02x}")).collect();
        panic!(
            "{name}: {} of {} inputs panicked; first ({} bytes) starts {}",
            failures.len(),
            inputs.len() * iterations,
            first.len(),
            head.join(" ")
        );
    }
}

fn game_file(name: &str) -> Option<Vec<u8>> {
    let dir = std::env::var_os("TCD3_GAME_DIR")?;
    std::fs::read(PathBuf::from(dir).join(name)).ok()
}

fn lz_pack_literals(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for chunk in data.chunks(8) {
        out.push(0xFF);
        out.extend_from_slice(chunk);
    }
    out
}

#[test]
fn lz_never_panics() {
    let seed = lz_pack_literals(b"a few literal bytes, then more of them");
    hammer("lz", &[seed], 64, 4000, |d| {
        let size = d.first().map_or(0, |&b| b as usize * 37);
        let _ = lz::unpack(d, size);
        let _ = lz::unpack(d, usize::MAX >> 1);
    });
}

fn game_members(pack: &str, take: usize) -> Vec<Vec<u8>> {
    let Some(dir) = std::env::var_os("TCD3_GAME_DIR") else {
        return Vec::new();
    };
    let mut pack = Pack::open(PathBuf::from(dir).join(pack)).unwrap();
    let entries = pack.entries().to_vec();
    let step = (entries.len() / take).max(1);
    entries
        .iter()
        .step_by(step)
        .take(take)
        .map(|e| pack.read(e).unwrap())
        .collect()
}

#[test]
fn spd_never_panics() {
    // A header for an 8×2 image, plain BGR (method 0x180001), key 0x30.
    let key = 0x30u32;
    let fields = [
        u32::from_le_bytes(*b"SPDC").wrapping_add(0x30_30_30_30),
        0x18_0001 + ((key & 0xFFF) << 4),
        8 + ((key & 0x4DF) << 2),
        2 + ((key >> 2) & 0xF731),
        key,
    ];
    let mut seed: Vec<u8> = fields.iter().flat_map(|f| f.to_le_bytes()).collect();
    seed.extend(lz_pack_literals(&[0x40; 48]));
    let mut seeds = vec![seed];
    seeds.extend(game_members("DATA.TCD", 12));
    hammer("spd", &seeds, 64, 500, |d| {
        let _ = spd::decode(d);
    });
}

#[test]
fn scripts_never_panic() {
    let mut seeds = game_members("DATA2.TCD", 8);
    if seeds.is_empty() {
        let mut member = 6u32.to_le_bytes().to_vec();
        member.extend(lz_pack_literals(&[0x02, 0, 0, 0, 0, 0]));
        seeds.push(member);
    }
    hammer("tct", &seeds, 256, 600, |d| {
        let _ = tct::unpack(d);
    });
    let codes: Vec<Vec<u8>> = seeds.iter().filter_map(|m| tct::unpack(m).ok()).collect();
    hammer("script", &codes, 512, 600, |d| {
        if let Ok(script) = Script::parse(d) {
            let speakers = text::speaker_names([&script]);
            let _ = text::analyze(&script, &speakers);
            let _ = text::messages(&script, &speakers);
        }
    });
}

#[test]
fn markup_never_panics() {
    let seed = "[よ,夜]の@LF[空]\\[x\\] @FS(3)@CR".as_bytes().to_vec();
    hammer("markup", &[seed], 64, 4000, |d| {
        let s = String::from_utf8_lossy(d);
        if let Ok(lines) = text::parse_markup(&s) {
            let _ = text::lines_to_markup(&lines);
        }
    });
}

#[test]
fn packs_never_panic() {
    // DATA2.TCD is small (2 MB); damage its header and index.
    let Some(data) = game_file("DATA2.TCD") else {
        hammer("pack", &[b"TCD3".to_vec()], 0xA8, 2000, |d| {
            let _ = Pack::from_reader(Cursor::new(d));
        });
        return;
    };
    let pack = Pack::from_reader(Cursor::new(&data)).unwrap();
    let index = pack.sections()[0].index_offset as usize;
    // Move the index next to the header so the damage hits both.
    let mut seed = data[..0xA8].to_vec();
    seed.extend_from_slice(&data[index..]);
    let mut header = seed[..0xA8].to_vec();
    let shift = (index - 0xA8) as u32;
    let field = 8 + 4; // first section record, index offset
    let moved = u32::from_le_bytes(header[field..field + 4].try_into().unwrap()) - shift;
    header[field..field + 4].copy_from_slice(&moved.to_le_bytes());
    seed[..0xA8].copy_from_slice(&header);
    hammer("pack", &[seed, data[..0xA8].to_vec()], 0x4000, 200, |d| {
        if let Ok(mut pack) = Pack::from_reader(Cursor::new(d)) {
            let entries = pack.entries().to_vec();
            for e in entries.iter().take(4) {
                let _ = pack.read(e);
            }
        }
    });
}

#[test]
fn save_files_never_panic() {
    let startup = save::Startup {
        records: vec![(1, "TXT".into()), (save::STARTUP_PACK, "DATA".into())],
    };
    let mut seeds = vec![startup.to_bytes()];
    seeds.extend(game_file("AO_VO.TSD"));
    hammer("startup", &seeds, 64, 3000, |d| {
        let _ = save::Startup::parse(d);
    });

    let mut system = b"TSD\0".to_vec();
    system.extend_from_slice(&100u32.to_le_bytes());
    system.resize(save::HEADER_SIZE + save::SYSTEM_DATA_SIZE, 0);
    let mut seeds = vec![system];
    seeds.extend(game_file("SAVE/SYSTEM.DAT"));
    hammer("system", &seeds, 64, 300, |d| {
        if let Ok(s) = save::SystemData::parse(d) {
            let _ = s.to_bytes();
        }
    });

    let mut slot = 100u32.to_le_bytes().to_vec();
    slot.resize(save::SLOT_HEADER_SIZE + save::STATE_SIZE, 0);
    slot.extend_from_slice(b"TCTH");
    slot.extend_from_slice(&9u32.to_le_bytes());
    slot.extend_from_slice(&8u32.to_le_bytes());
    slot.extend(lz_pack_literals(&[7; 8]));
    let focus = slot.len();
    hammer("slot", &[slot], focus, 1500, |d| {
        if let Ok(s) = save::SaveSlot::parse(d) {
            let _ = s.to_bytes();
            if let Some(t) = &s.thumbnail {
                let _ = t.bgr();
            }
        }
    });
}

#[test]
fn movie_never_panics() {
    let mut seed = vec![0, 0, 1, 0xBA, 0x21, 0, 1, 0, 1, 0x80, 0x28, 0x69];
    let es = [
        0, 0, 1, 0xB3, 0x14, 0x00, 0xF0, 0x15, 0xFF, 0xFF, 0xE0, 0x00, 0, 0, 1, 0,
    ];
    let mut body = vec![0x21, 0, 1, 0, 1];
    body.extend_from_slice(&es);
    seed.extend_from_slice(&[0, 0, 1, 0xE0, 0, body.len() as u8]);
    seed.extend_from_slice(&body);
    seed.extend_from_slice(&[0, 0, 1, 0xC0, 0, 9, 0x0F, 0xFF, 0xFD, 0xA4, 0, 0, 0, 0, 0]);
    seed.extend_from_slice(&[0, 0, 1, 0xB9]);
    let mut seeds = vec![seed];
    if let Some(m) = game_file("TITLE.DAT") {
        seeds.push(m[..0x10000].to_vec());
    }
    hammer("movie", &seeds, 0x10000, 1500, |d| {
        if let Ok(info) = movie::scan(d) {
            let _ = info.duration();
        }
    });
}

#[test]
#[should_panic(expected = "inputs panicked")]
fn the_harness_reports_panics() {
    hammer("self-check", &[vec![0; 16]], 16, 200, |d| {
        assert!(!d.contains(&0xFF));
    });
}
