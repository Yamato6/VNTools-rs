#![no_main]

use std::collections::HashMap;

use kirikiri::Picture;
use kirikiri::sprite::{
    LayerTable, SpriteInfo, compose, info_name, layer_name, smallest_tables, table_name,
};
use libfuzzer_sys::fuzz_target;

/// Larger canvases only cost time.
const MAX_PIXELS: i64 = 1 << 16;

// The table of layers and the dresses and faces, split by a NUL.
fuzz_target!(|data: &[u8]| {
    let split = data.iter().position(|b| *b == 0).unwrap_or(data.len());
    let (layers, info) = data.split_at(split);
    let table = LayerTable::parse(layers);
    let info = SpriteInfo::parse(info.get(1..).unwrap_or_default());

    let mut names = Vec::new();
    for layer in &table.layers {
        let name = layer_name(&layer.name, layer);
        if let Some((pose, _)) = table_name(&layer.name) {
            info_name(pose);
        }
        names.push(name);
    }
    let names = names.iter().chain(table.layers.iter().map(|l| &l.name));
    let names: Vec<&str> = names.map(String::as_str).collect();
    let tables = names.iter().filter(|name| table_name(name).is_some());
    assert_eq!(smallest_tables(names.iter().copied()).is_empty(), {
        tables.count() == 0
    });

    if table.width.saturating_mul(table.height) > MAX_PIXELS {
        return;
    }
    // Small pictures with every kind of alpha.
    let pictures: HashMap<i32, Picture> = (table.layers.iter())
        .map(|layer| {
            let [a, b, ..] = layer.id.to_le_bytes();
            let (width, height) = (1 + u32::from(a % 8), 1 + u32::from(b % 8));
            let channels = 3 + usize::from(a >> 7);
            let count = (width * height) as usize * channels;
            let pixels = (0..count).map(|i| (i * 37) as u8 ^ b).collect();
            let picture = Picture {
                width,
                height,
                channels,
                pixels,
            };
            (layer.id, picture)
        })
        .collect();
    for variant in info.variants(true).iter().take(8) {
        if let Ok(sprite) = compose(&table, &variant.layers, &pictures) {
            assert_eq!(
                (i64::from(sprite.width), i64::from(sprite.height)),
                (table.width, table.height)
            );
            let pixels = sprite.width as usize * sprite.height as usize;
            assert_eq!(sprite.pixels.len(), pixels * 4);
        }
    }
});
