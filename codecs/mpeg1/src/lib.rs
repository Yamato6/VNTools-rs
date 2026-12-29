//! MPEG-1 movies of old games: a program stream demuxer and decoders for
//! MPEG-1 video (I, P and B pictures) and MPEG-1 Layer II audio, in safe
//! Rust with no codec or system libraries.
//!
//! ```no_run
//! let data = std::fs::read("TITLE.DAT")?;
//! for frame in mpeg1::video_frames(&data) {
//!     let frame = frame?;
//!     let rgba = frame.to_rgba();
//!     # let _ = rgba;
//! }
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! Format notes live in `FORMATS.md` next to this crate.

pub mod audio;
mod bits;
pub mod ps;
pub mod video;

use std::collections::VecDeque;

use thiserror::Error;

pub use audio::{AudioDecoder, AudioError, AudioHeader};
pub use ps::{DemuxError, Packet, Unit};
pub use video::{Frame, PictureType, SequenceHeader, VideoDecoder, VideoError, VideoSummary};

/// Any error of this crate.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum Error {
    #[error(transparent)]
    Demux(#[from] DemuxError),
    #[error(transparent)]
    Video(#[from] VideoError),
    #[error(transparent)]
    Audio(#[from] AudioError),
}

/// The decoded sound of the first audio stream (`0xC0`) of a program
/// stream: its first frame header and the samples, interleaved, in
/// -1.0..1.0. `None` if there is no audio stream.
pub fn audio_samples(data: &[u8]) -> Result<Option<(AudioHeader, Vec<f32>)>, Error> {
    let mut decoder = AudioDecoder::new();
    let mut first = None;
    let mut samples = Vec::new();
    for unit in ps::units(data) {
        if let Unit::Packet(p) = unit? {
            if p.stream == 0xC0 {
                samples.extend(decoder.push(p.payload)?);
                first = first.or(decoder.header().copied());
            }
        }
    }
    Ok(first.map(|h| (h, samples)))
}

/// The frames of the first video stream (`0xE0`) of a program stream, in
/// display order.
pub fn video_frames(data: &[u8]) -> Frames<'_> {
    Frames {
        units: Box::new(ps::units(data)),
        decoder: VideoDecoder::new(),
        ready: VecDeque::new(),
        finished: false,
    }
}

/// Iterator returned by [`video_frames`].
pub struct Frames<'a> {
    units: Box<dyn Iterator<Item = Result<Unit<'a>, DemuxError>> + 'a>,
    decoder: VideoDecoder,
    ready: VecDeque<Frame>,
    finished: bool,
}

impl Frames<'_> {
    /// The sequence header, once the stream has given it.
    pub fn sequence(&self) -> Option<&SequenceHeader> {
        self.decoder.sequence()
    }
}

impl Iterator for Frames<'_> {
    type Item = Result<Frame, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let Some(frame) = self.ready.pop_front() {
                return Some(Ok(frame));
            }
            if self.finished {
                return None;
            }
            let step = match self.units.next() {
                Some(Ok(Unit::Packet(p))) if p.stream == 0xE0 => self.decoder.push(p.payload),
                Some(Ok(_)) => continue,
                Some(Err(e)) => {
                    self.finished = true;
                    return Some(Err(e.into()));
                }
                None => {
                    self.finished = true;
                    self.decoder.finish()
                }
            };
            match step {
                Ok(frames) => self.ready.extend(frames),
                Err(e) => {
                    self.finished = true;
                    return Some(Err(e.into()));
                }
            }
        }
    }
}
