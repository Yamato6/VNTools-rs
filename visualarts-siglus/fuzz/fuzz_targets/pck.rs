#![no_main]

use std::collections::BTreeMap;

use libfuzzer_sys::fuzz_target;
use visualarts_siglus::crypto::{CONFIG_TABLE, Key, SCENE_TABLE, xor};
use visualarts_siglus::{ScenePck, gameexe, lz};

fn written(pack: &ScenePck, changed: &BTreeMap<usize, Vec<u8>>) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    pack.write(&mut out, changed).ok()?;
    Some(out)
}

fn check(file: &[u8]) {
    let Ok(pack) = ScenePck::parse(file.to_vec()) else {
        return;
    };
    for i in 0..pack.names().len() {
        pack.raw(i).unwrap();
        let _ = pack.scene(i);
    }
    assert!(pack.scene(pack.names().len()).is_err());
    // The tables of a damaged pack may be over one another.
    let _ = written(&pack, &BTreeMap::new());
    let _ = written(&pack, &BTreeMap::from([(0, b"new".to_vec())]));
}

/// A pack of the scenes split by `|`, each named as it starts.
fn build(key: Option<&Key>, scenes: &[Vec<u8>]) -> Vec<u8> {
    let (mut index, mut names, mut info, mut data) = (vec![], vec![], vec![], vec![]);
    let pair = |table: &mut Vec<u8>, a: usize, b: usize| {
        table.extend((a as u32).to_le_bytes());
        table.extend((b as u32).to_le_bytes());
    };
    for scene in scenes {
        let name: Vec<u16> = scene.iter().skip(4).take(5).map(|&b| b.into()).collect();
        pair(&mut index, names.len() / 2, name.len());
        names.extend(name.iter().flat_map(|unit| unit.to_le_bytes()));
        let mut scene = lz::store(scene).unwrap();
        xor(&mut scene, &SCENE_TABLE);
        if let Some(key) = key {
            xor(&mut scene, key);
        }
        pair(&mut info, data.len(), scene.len());
        data.extend(scene);
    }
    let mut file = 92u32.to_le_bytes().to_vec();
    for _ in 0..6 {
        pair(&mut file, 92, 0);
    }
    let mut start = 92;
    for table in [&index, &names, &info, &data] {
        pair(&mut file, start, scenes.len());
        start += table.len();
    }
    pair(&mut file, usize::from(key.is_some()), 0);
    [file, index, names, info, data].concat()
}

fn check_built(has_key: bool, data: &[u8]) {
    let Some((key, data)) = data.split_first_chunk::<16>() else {
        return;
    };
    let scenes: Vec<Vec<u8>> = (data.split(|&b| b == b'|'))
        .map(|scene| [&0x84u32.to_le_bytes()[..], scene].concat())
        .collect();
    let file = build(has_key.then_some(key), &scenes);
    // The key of little text is not always found, and may not be this one.
    let Ok(pack) = ScenePck::parse(file.clone()) else {
        assert!(has_key);
        return;
    };
    assert_eq!(written(&pack, &BTreeMap::new()).unwrap(), file);
    if has_key {
        return;
    }
    let last = scenes.len() - 1;
    let changed = BTreeMap::from([(last / 2, scenes[last].repeat(2))]);
    let edited = ScenePck::parse(written(&pack, &changed).unwrap()).unwrap();
    assert_eq!(edited.names(), pack.names());
    for (i, scene) in scenes.iter().enumerate() {
        assert_eq!(&pack.scene(i).unwrap(), scene);
        assert_eq!(&edited.scene(i).unwrap(), changed.get(&i).unwrap_or(scene));
    }
}

/// A Gameexe.dat with these bytes as its LZ block.
fn check_config(has_key: bool, block: &[u8]) {
    let key = has_key.then_some(&[0x5A; 16]);
    let mut block = block.to_vec();
    xor(&mut block, &CONFIG_TABLE);
    if let Some(key) = key {
        xor(&mut block, key);
    }
    let header = [0, 0, 0, 0, u8::from(has_key), 0, 0, 0];
    let file = [&header[..], &block].concat();
    if let Ok(text) = gameexe::read(&file, key) {
        let edited = gameexe::write(&text, &file, key).unwrap();
        assert_eq!(gameexe::read(&edited, key).unwrap(), text);
    }
}

// A Scene.pck, the scenes to build one from, or a configuration.
fuzz_target!(|data: &[u8]| {
    match data.split_first() {
        Some((0, data)) => check(data),
        Some((&kind @ 1..=2, data)) => check_built(kind == 2, data),
        Some((&kind, data)) => check_config(kind % 2 == 0, data),
        None => {}
    }
});
