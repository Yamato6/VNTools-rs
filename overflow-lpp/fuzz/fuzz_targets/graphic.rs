#![no_main]
use libfuzzer_sys::fuzz_target;
use overflow_lpp::graphic::{
    self, ALPF_SIZE, Canm, FrameTable, ICON_SIZE, P256, SCREEN_HEIGHT, SCREEN_WIDTH,
};

// The first byte picks the format, the rest is the file, decoded the way
// `GRAPHIC.DAT` members are.
fuzz_target!(|data: &[u8]| {
    let Some((&pick, body)) = data.split_first() else {
        return;
    };
    match pick % 8 {
        // .CRGB, .BGD
        0 => {
            let _ = graphic::decode_screen_rgb(body);
        }
        // .CHAR
        1 => {
            let _ = graphic::decode_screen_char(body);
        }
        // .PCHR: full-screen .CHAR frames
        2 => {
            if let Ok(table) = FrameTable::parse(body) {
                for frame in table.frames.iter().take(4) {
                    let _ = graphic::decode_screen_char(frame);
                }
            }
        }
        // .ICON: 32 x 32 .CHAR frames
        3 => {
            if let Ok(table) = FrameTable::parse(body) {
                for frame in table.frames.iter().take(16) {
                    let _ = graphic::decode_char(frame, ICON_SIZE.0, ICON_SIZE.1);
                }
            }
        }
        // .PRGB
        4 => {
            if let Ok(table) = FrameTable::parse(body) {
                for frame in table.frames.iter().take(16) {
                    let _ = graphic::decode_prgb_frame(frame);
                }
            }
        }
        // .P256
        5 => {
            for record in P256::parse(body).records.iter().take(4) {
                let _ = P256::decode(record, false);
                let _ = P256::decode(record, true);
            }
        }
        // .CANM
        6 => {
            if let Ok(canm) = Canm::parse(body) {
                for track in &canm.tracks {
                    for frame in 0..usize::from(track.frame_count).min(4) {
                        let _ = Canm::decode_frame(body, track, frame);
                    }
                }
            }
        }
        // .ALPF, .ALPM
        _ => {
            let _ = graphic::decode_gray(body, ALPF_SIZE.0, ALPF_SIZE.1);
            let _ = graphic::decode_gray(body, SCREEN_WIDTH, SCREEN_HEIGHT);
        }
    }
});
