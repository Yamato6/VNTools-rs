//! Audio in `SOUND.DAT`: `.ADP4` voices and sound effects, `.SMFD` music.
//!
//! `.ADP4` is the same bitstream as in OverflowADV2: `MAIN.EXE` `0x417ce0`
//! decodes it with tables at `0x422080` (deltas) and `0x423680` (next state)
//! that are byte-identical to `PMAIL.EXE` `0x44cff8` / `0x44e5f8`, the same
//! run flags, 1-or-2-byte lengths (`0x417cb0`), XOR key and `-32767` clamp.
//! The decoder is therefore reused from `overflow-adv2`. The difference is
//! playback: `waveOut` is opened as **22 050 Hz, 16-bit mono** (`0x418130`),
//! not 44 100 Hz.

pub use overflow_adv2::audio::{AudioError, decode_adp4};

/// Playback rate of `.ADP4` sounds.
pub const SAMPLE_RATE: u32 = 22_050;
