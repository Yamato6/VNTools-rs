#![no_main]

use std::collections::BTreeMap;

use libfuzzer_sys::fuzz_target;
use yeti_regista::{is_xtx, leaves, pak, xtx};

/// The pak at a path of entry indices; the path comes from a walk.
fn pak_at<'a>(mut data: &'a [u8], path: &[usize]) -> &'a [u8] {
    for &i in path {
        data = pak::entries(data)[i];
    }
    data
}

fuzz_target!(|data: &[u8]| {
    let _ = xtx::decode(data);
    let Ok(parts) = leaves(data, "00000") else {
        return;
    };
    let mut same = BTreeMap::new();
    for (name, blob) in &parts {
        let path: Vec<usize> = name.split('_').skip(1).map(|n| n.parse().unwrap()).collect();
        same.insert(path, blob.to_vec());
        if !is_xtx(blob) {
            continue;
        }
        let Ok(mut picture) = xtx::decode(blob) else {
            continue;
        };
        let size = picture.width as usize * picture.height as usize * 4;
        assert_eq!(picture.pixels.len(), size);
        // An edited picture encodes in the texture's format and size.
        picture.pixels[0] ^= 0x5a;
        let encoded = xtx::encode(&picture, blob).unwrap();
        assert_eq!(encoded.len(), blob.len());
        assert_eq!(encoded[..xtx::HEADER], blob[..xtx::HEADER]);
        xtx::decode(&encoded).unwrap();
    }
    if !pak::is_pak(data) || same.is_empty() {
        return;
    }
    let rebuilt = pak::replace_leaves(data, &same).unwrap();
    // Putting every leaf back gives a pak with the same leaves, unless a
    // pak on the way starts with an empty entry: rebuilt, that entry is
    // all zeros, so the table no longer gives its own size (none in the
    // game, and the Python VNTools lays paks out the same way).
    let empty_first = same.keys().any(|path| {
        (0..path.len()).any(|depth| pak::entries(pak_at(data, &path[..depth]))[0].is_empty())
    });
    if !empty_first {
        assert_eq!(leaves(&rebuilt, "00000").unwrap(), parts);
    }
});
