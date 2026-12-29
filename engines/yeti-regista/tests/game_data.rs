//! Checks against a real game install.
//!
//! Set `YETI_GAME_DIR` to the CROSS†CHANNEL -Final Complete- folder, the one
//! with `cc.exe` and `data\`. Without it these tests are skipped, so CI never
//! needs copyrighted data. Run them in release: the packs hold 3.5 GB.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, BufReader, Read, Write};
use std::path::PathBuf;

use criware::Cpk;
use yeti_regista::script::{self, Script};
use yeti_regista::text::{self, Translation};
use yeti_regista::xtx::{self, Format, Header};
use yeti_regista::{is_xtx, leaves, lzss, pak, unpack_member};

fn data_file(name: &str) -> Option<PathBuf> {
    let dir = std::env::var_os("YETI_GAME_DIR")?;
    Some(PathBuf::from(dir).join("data").join(name))
}

/// `(pack, members, CRILAYLA members, Yeti LZSS members)` of the shipped install.
const PACKS: &[(&str, usize, usize, usize)] = &[
    ("bg.cpk", 3437, 3437, 0),
    ("bgs.cpk", 3437, 0, 0),
    ("sys.cpk", 12, 0, 11),
    ("bgm.cpk", 27, 0, 0),
    ("se.cpk", 241, 0, 0),
    ("vo.cpk", 15050, 0, 0),
];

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
fn unchanged_packs_rewrite_byte_for_byte() {
    for &(name, members, _, _) in PACKS {
        let Some(path) = data_file(name) else { return };
        let mut cpk = Cpk::open(&path).unwrap();
        assert_eq!(cpk.entries().len(), members, "{name}");
        assert_eq!(cpk.mode(), Some(0), "{name}");
        assert_eq!(cpk.align(), 2048, "{name}");
        let len = std::fs::metadata(&path).unwrap().len();
        let mut compare = Compare {
            original: BufReader::new(File::open(&path).unwrap()),
            position: 0,
        };
        cpk.write_itoc(&mut compare, &BTreeMap::new()).unwrap();
        assert_eq!(compare.position, len, "{name}: shorter than the original");
    }
}

#[test]
fn every_member_unpacks() {
    for &(name, _, crilayla, lzss_members) in PACKS {
        let Some(path) = data_file(name) else { return };
        let mut cpk = Cpk::open(&path).unwrap();
        let (mut compressed, mut lzss_count, mut textures) = (0, 0, 0);
        for entry in cpk.entries().to_vec() {
            let data = cpk.read(&entry).unwrap();
            assert_eq!(
                data.len() as u64,
                entry.extract_size,
                "{name} {}",
                entry.path
            );
            compressed += usize::from(entry.compressed());
            let (data, lzss) = unpack_member(data, entry.compressed());
            if lzss {
                lzss_count += 1;
                let packed = lzss::encode(&data).unwrap();
                assert_eq!(
                    lzss::decode(&packed).unwrap(),
                    data,
                    "{name} {}",
                    entry.path
                );
            }
            textures += usize::from(pak::is_pak(&data) || is_xtx(&data));
            if matches!(name, "bg.cpk" | "bgs.cpk" | "sys.cpk") {
                assert!(pak::is_pak(&data) || is_xtx(&data), "{name} {}", entry.path);
            } else {
                assert!(criware::is_hca(&data), "{name} {}", entry.path);
            }
        }
        assert_eq!((compressed, lzss_count), (crilayla, lzss_members), "{name}");
        println!("{name}: {textures} paks or textures");
    }
}

/// Every texture of the texture packs decodes (the Python VNTools gives
/// the same pixels: checked with `vntools yeti images` on the whole game)
/// and encodes back to its own bytes; every pak rebuilds to its bytes.
#[test]
fn every_texture_decodes_and_encodes_back() {
    // (pack, textures, other leaves)
    let expected = [
        ("bg.cpk", 8860, 0),
        ("bgs.cpk", 3437, 0),
        ("sys.cpk", 529, 50),
    ];
    let mut formats = BTreeMap::new();
    for (name, textures, others) in expected {
        let Some(path) = data_file(name) else { return };
        let mut cpk = Cpk::open(&path).unwrap();
        let (mut found, mut rest, mut relaid) = (0, 0, 0);
        for entry in cpk.entries().to_vec() {
            let (data, _) = unpack_member(cpk.read(&entry).unwrap(), entry.compressed());
            let parts = leaves(&data, &entry.path).unwrap();
            if pak::is_pak(&data) {
                // Every leaf put back as it is: the paks are laid out as
                // `pak::build` lays them out.
                let same: BTreeMap<Vec<usize>, Vec<u8>> = parts
                    .iter()
                    .map(|(leaf, blob)| {
                        let path = leaf.split('_').skip(1).map(|n| n.parse().unwrap());
                        (path.collect(), blob.to_vec())
                    })
                    .collect();
                if pak::replace_leaves(&data, &same).unwrap() != data {
                    relaid += 1;
                }
            }
            for (leaf, blob) in parts {
                if !is_xtx(blob) {
                    rest += 1;
                    continue;
                }
                let header = Header::read(blob).unwrap();
                let picture = xtx::decode(blob).unwrap_or_else(|e| panic!("{name} {leaf}: {e}"));
                assert_eq!(
                    (picture.width, picture.height),
                    (header.width, header.height)
                );
                // An unchanged picture encodes to the same bytes.
                assert!(
                    xtx::encode(&picture, blob).unwrap() == blob,
                    "{name} {leaf}"
                );
                *formats.entry(format!("{:?}", header.format)).or_insert(0) += 1;
                found += 1;
            }
        }
        assert_eq!((found, rest), (textures, others), "{name}");
        assert_eq!(relaid, 0, "{name}: paks laid out otherwise");
    }
    let formats: Vec<_> = formats.iter().map(|(f, n)| (f.as_str(), *n)).collect();
    assert_eq!(
        formats,
        [("Argb4444", 1), ("Argb8888", 8420), ("Dxt5", 4405)]
    );
    let Some(path) = data_file("font48.xtx") else {
        return;
    };
    let font = std::fs::read(path).unwrap();
    assert_eq!(Header::read(&font).unwrap().format, Format::Argb4444);
    let picture = xtx::decode(&font).unwrap();
    assert!(xtx::encode(&picture, &font).unwrap() == font);
}

#[test]
fn scripts_decompress_and_round_trip() {
    let Some(path) = data_file("sn.bin") else {
        return;
    };
    let packed = std::fs::read(path).unwrap();
    let data = lzss::decode(&packed).unwrap();
    assert!(pak::is_pak(&data));
    assert_eq!(u32::from_le_bytes(data[..4].try_into().unwrap()) / 16, 353);
    let again = lzss::encode(&data).unwrap();
    assert_eq!(lzss::decode(&again).unwrap(), data);
}

/// Scripts whose header lists entry points into the code, with the
/// offsets of those words.
const HEADER_ENTRIES: &[(usize, &[usize])] = &[
    (0, &[28]),
    (78, &[4]),
    (149, &[4, 8]),
    (158, &[4]),
    (195, &[4]),
    (256, &[4, 8, 12]),
    (281, &[4]),
    (318, &[4]),
    (325, &[4, 8]),
    (342, &[4]),
    (344, &[4]),
    (345, &[4]),
];

fn sn_scripts() -> Option<Vec<u8>> {
    let path = data_file("sn.bin")?;
    Some(lzss::decode(&std::fs::read(path).unwrap()).unwrap())
}

fn parse_all(scripts: &[&[u8]]) -> Vec<Script> {
    let tails = script::trailers(scripts);
    let last = scripts.len() - 1;
    assert!(Script::parse(scripts[last], tails[last]).is_err());
    (0..last)
        .map(|i| Script::parse(scripts[i], tails[i]).unwrap())
        .collect()
}

#[test]
fn every_script_parses_and_rebuilds_unchanged() {
    let Some(data) = sn_scripts() else {
        return;
    };
    let scripts = script::read_sn(&data).unwrap();
    assert_eq!(scripts.len(), 353);
    assert!(script::build_sn(&scripts).unwrap() == data);
    let parsed = parse_all(&scripts);
    let mut texts = 0;
    let mut entries = Vec::new();
    for (i, s) in parsed.iter().enumerate() {
        assert_eq!(
            s.rebuild(&BTreeMap::new()).unwrap(),
            (scripts[i].to_vec(), 0)
        );
        let starts: Vec<usize> = s.instrs().iter().map(|ins| ins.addr).collect();
        for f in s.instrs().iter().flat_map(|ins| &ins.fields) {
            if f.value != 0 {
                assert!(starts.binary_search(&(f.value as usize)).is_ok(), "{i}");
            }
        }
        texts += s.texts().count();
        if !s.entries().is_empty() {
            entries.push((i, s.entries().to_vec()));
        }
    }
    assert_eq!(texts, 83317);
    let expected: Vec<(usize, Vec<usize>)> = HEADER_ENTRIES
        .iter()
        .map(|&(i, e)| (i, e.to_vec()))
        .collect();
    assert_eq!(entries, expected);
}

#[test]
fn every_text_can_grow() {
    let Some(data) = sn_scripts() else {
        return;
    };
    let scripts = script::read_sn(&data).unwrap();
    for (i, s) in parse_all(&scripts).iter().enumerate() {
        let (out, _) = s.rebuild(&grown(s)).unwrap();
        let again = Script::parse(&out, Some(s.tail())).unwrap();
        assert_eq!(again.texts().count(), s.texts().count(), "{i}");
        assert_eq!(again.instrs().len(), s.instrs().len(), "{i}");
        assert!(
            again
                .texts()
                .zip(s.texts())
                .all(|(a, b)| again.bytes(a).len() == b.size)
        );
        for &q in s.entries() {
            let old = u32::from_le_bytes(s.data()[q..q + 4].try_into().unwrap()) as usize;
            let new = u32::from_le_bytes(out[q..q + 4].try_into().unwrap()) as usize;
            let k = s.instrs().iter().position(|ins| ins.addr == old).unwrap();
            assert_eq!(again.instrs()[k].addr, new, "{i}");
        }
    }
}

#[test]
fn every_text_exports_and_applies_unchanged() {
    let Some(data) = sn_scripts() else {
        return;
    };
    let scripts = script::read_sn(&data).unwrap();
    let mut translation = Translation::new();
    let parsed = parse_all(&scripts);
    let mut texts = 0;
    for (i, s) in parsed.iter().enumerate() {
        let mut catalog = text::export(i, s, "ja", None);
        texts += catalog.messages.len();
        for m in &mut catalog.messages {
            m.string.clone_from(&m.id);
        }
        let catalog = vntools_po::Catalog::parse(&catalog.write()).unwrap();
        assert!(translation.add_catalog("x.po", &catalog).is_empty());
    }
    assert_eq!(texts, 83317);
    for (i, s) in parsed.iter().enumerate() {
        let applied = translation.apply(i, s, None, false).unwrap();
        assert!(applied.issues.is_empty(), "{i}: {:?}", applied.issues);
        assert_eq!(applied.progress.translated, applied.progress.total);
        assert!(applied.data == s.data(), "{i}");
    }
}

/// Every text of a script one byte longer (`x` appended).
fn grown(s: &Script) -> BTreeMap<usize, Vec<u8>> {
    s.texts()
        .map(|f| (f.pos, [s.bytes(f), b"x"].concat()))
        .collect()
}

/// Same scripts as the Python VNTools' `script-rebuild` (reloc) when every
/// text grows by one byte, except the header entry points, which it leaves
/// behind. Set `YETI_RELOC_REF` to its output, decompressed; script 000,
/// always rebuilt with its size by it, is compared unchanged.
#[test]
#[ignore = "needs a reference file made with the Python VNTools"]
fn reloc_matches_the_reference() {
    let (Some(data), Some(reference)) = (sn_scripts(), std::env::var_os("YETI_RELOC_REF")) else {
        return;
    };
    let reference = std::fs::read(reference).unwrap();
    let expected = script::read_sn(&reference).unwrap();
    let scripts = script::read_sn(&data).unwrap();
    let mut rebuilt: Vec<Vec<u8>> = parse_all(&scripts)
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let mut out = if i == 0 {
                s.data().to_vec()
            } else {
                s.rebuild(&grown(s)).unwrap().0
            };
            for &q in s.entries() {
                out[q..q + 4].copy_from_slice(&s.data()[q..q + 4]);
            }
            out
        })
        .collect();
    rebuilt.push(scripts[scripts.len() - 1].to_vec());
    for (i, (a, b)) in rebuilt.iter().zip(&expected).enumerate() {
        assert!(a.as_slice() == *b, "script {i}");
    }
    let rebuilt: Vec<&[u8]> = rebuilt.iter().map(Vec::as_slice).collect();
    assert!(script::build_sn(&rebuilt).unwrap() == reference);
}

/// Same LZSS bytes as the Python VNTools' encoder. Set `YETI_LZSS_REF` to
/// `sn.bin` decompressed and compressed again by it
/// (`compress_yeti_lzss(decompress_yeti_lzss(sn.bin))`).
#[test]
#[ignore = "needs a reference file made with the Python VNTools"]
fn lzss_encoder_matches_the_reference() {
    let (Some(path), Some(reference)) = (data_file("sn.bin"), std::env::var_os("YETI_LZSS_REF"))
    else {
        return;
    };
    let data = lzss::decode(&std::fs::read(path).unwrap()).unwrap();
    let expected = std::fs::read(reference).unwrap();
    assert!(lzss::encode(&data).unwrap() == expected);
}
