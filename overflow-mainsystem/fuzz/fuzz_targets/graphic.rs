#![no_main]
use libfuzzer_sys::fuzz_target;
use overflow_mainsystem::graphic::{self, Bgd, Cgd, Chr, Cmap, Manp, Seqs};

/// Decodes every frame of an animation block.
fn anim(block: &[u8]) {
    if let Ok((parts, _)) = graphic::parse_anim(block) {
        for part in &parts {
            for i in 0..4 {
                let _ = part.frame(i);
            }
        }
    }
}

// The first byte picks the format; the rest is the file.
fuzz_target!(|data: &[u8]| {
    let Some((&kind, body)) = data.split_first() else {
        return;
    };
    match kind % 8 {
        0 => {
            let _ = Bgd::decode(body);
        }
        1 => {
            if let Ok(cgd) = Cgd::parse(body) {
                if let Ok(Some(block)) = cgd.anim_block(body) {
                    anim(block);
                }
            }
            let _ = Cgd::decode(body);
        }
        2 => {
            if let Ok(chr) = Chr::parse(body) {
                if let Ok(block) = chr.anim_block(body) {
                    anim(block);
                }
            }
            let _ = Chr::decode(body);
        }
        3 => {
            let _ = graphic::decode_texb(body);
        }
        4 => {
            let _ = graphic::decode_alp(body);
        }
        5 => {
            if let Ok(map) = Cmap::parse(body) {
                let _ = map.region_at(-1, 3);
                let _ = map.region_at(10_000, 10_000);
                let _ = map.to_image();
            }
        }
        6 => {
            if let Ok(manp) = Manp::parse(body) {
                for &(id, _) in &manp.seqs.sequences {
                    let _ = manp.seqs.sequence(id);
                }
            }
        }
        _ => {
            if let Ok(seqs) = Seqs::parse(body) {
                for &(id, _) in &seqs.sequences {
                    let _ = seqs.sequence(id);
                }
            }
            anim(body);
        }
    }
});
