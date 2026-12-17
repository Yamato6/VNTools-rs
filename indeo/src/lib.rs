//! Video for the old games: an AVI (RIFF) reader, an Intel Indeo Video 5
//! (`IV50`) decoder and a Microsoft ADPCM sound decoder.
//!
//! ```no_run
//! use indeo::{Avi, Decoder};
//!
//! let mut avi = Avi::open("MOVIE/PM01S_I5.AVI")?;
//! let mut decoder = Decoder::new();
//! for i in 0..avi.video().unwrap().frame_count() {
//!     let packet = avi.read_video(i)?;
//!     let frame = decoder.decode(&packet)?;
//!     let rgba = frame.to_rgba();
//!     # let _ = rgba;
//! }
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! Format notes live in `FORMATS.md` next to this crate.

pub mod adpcm;
pub mod avi;
mod bits;
pub mod indeo5;
mod motion;
mod tables;
mod transform;

pub use adpcm::{AdpcmError, MsAdpcm};
pub use avi::{AudioStream, Avi, AviError, SoundError, VideoStream};
pub use indeo5::{DecodeError, Decoder, Frame};
