//! `TITLE.DAT`, the opening movie: a plain MPEG-1 program stream that the
//! engine hands to DirectShow (`Movie_Play`, `0x42b3c0`). [`scan`] reads
//! its container and stream headers; the [`mpeg1`] crate decodes it
//! (`mpeg1::video_frames`, `mpeg1::audio_samples`).

use std::collections::BTreeMap;

use mpeg1::{Unit, ps, video};

pub use mpeg1::AudioHeader;
pub use mpeg1::DemuxError as MovieError;

/// One elementary stream of the program stream.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StreamInfo {
    pub packets: usize,
    /// Payload bytes, without packet headers.
    pub bytes: usize,
    /// First and last presentation time stamp, in 90 kHz ticks.
    pub first_pts: Option<u64>,
    pub last_pts: Option<u64>,
}

/// The video sequence header (`00 00 01 B3`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoHeader {
    pub width: u32,
    pub height: u32,
    pub aspect_code: u8,
    pub frame_rate_code: u8,
    /// In bits per second.
    pub bit_rate: u32,
}

impl VideoHeader {
    /// Frames per second for the MPEG-1 frame rate codes.
    pub fn frame_rate(&self) -> Option<f64> {
        video::frame_rate(self.frame_rate_code)
    }
}

/// What [`scan`] finds.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MovieInfo {
    pub packs: usize,
    /// Mux rate from the first pack header, in bytes per second.
    pub mux_rate: u32,
    /// Stream id (`0xE0` video, `0xC0` audio, …) to its statistics.
    pub streams: BTreeMap<u8, StreamInfo>,
    pub video: Option<VideoHeader>,
    /// Pictures in the first video stream.
    pub pictures: usize,
    pub audio: Option<AudioHeader>,
    /// Whether the stream ends with `00 00 01 B9`.
    pub end_code: bool,
}

impl MovieInfo {
    /// Length in seconds: pictures over the frame rate.
    pub fn duration(&self) -> Option<f64> {
        Some(self.pictures as f64 / self.video?.frame_rate()?)
    }
}

/// Walks an MPEG-1 program stream.
pub fn scan(data: &[u8]) -> Result<MovieInfo, MovieError> {
    let mut info = MovieInfo::default();
    let mut video_es = Vec::new();
    for unit in ps::units(data) {
        match unit? {
            Unit::Pack { mux_rate, .. } => {
                if info.packs == 0 {
                    info.mux_rate = mux_rate;
                }
                info.packs += 1;
            }
            // Padding and private stream 2 are not counted.
            Unit::Packet(p) if p.stream < 0xBC || p.stream == 0xBE || p.stream == 0xBF => {}
            Unit::Packet(p) => {
                let s = info.streams.entry(p.stream).or_default();
                s.packets += 1;
                s.bytes += p.payload.len();
                if let Some(t) = p.pts {
                    s.first_pts.get_or_insert(t);
                    s.last_pts = Some(s.last_pts.map_or(t, |l| l.max(t)));
                }
                if p.stream == 0xE0 {
                    video_es.extend_from_slice(p.payload);
                } else if (0xC0..0xE0).contains(&p.stream) && info.audio.is_none() {
                    info.audio = p
                        .payload
                        .windows(4)
                        .find_map(|w| AudioHeader::parse(w.try_into().unwrap()));
                }
            }
            Unit::SystemHeader => {}
            Unit::End => info.end_code = true,
        }
    }
    let summary = video::summary(&video_es);
    info.pictures = summary.pictures.len();
    info.video = summary.sequence.map(|s| VideoHeader {
        width: s.width,
        height: s.height,
        aspect_code: s.aspect_code,
        frame_rate_code: s.frame_rate_code,
        bit_rate: s.bit_rate * 400,
    });
    Ok(info)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_a_tiny_stream() {
        let mut s = vec![0, 0, 1, 0xBA, 0x21, 0, 1, 0, 1, 0x80, 0x28, 0x69];
        // Video packet with a PTS, a sequence header and one I picture.
        let es = [
            0, 0, 1, 0xB3, 0x14, 0x00, 0xF0, 0x15, 0xFF, 0xFF, 0xE0, 0x00, 0, 0, 1, 0, 0x00, 0x08,
            0, 0,
        ];
        let mut body = vec![0x21, 0, 1, 0, 1];
        body.extend_from_slice(&es);
        s.extend_from_slice(&[0, 0, 1, 0xE0, 0, body.len() as u8]);
        s.extend_from_slice(&body);
        s.extend_from_slice(&[0, 0, 1, 0xB9]);
        let info = scan(&s).unwrap();
        assert_eq!(info.packs, 1);
        let v = info.video.unwrap();
        assert_eq!((v.width, v.height, v.frame_rate_code), (320, 240, 5));
        assert_eq!(info.pictures, 1);
        assert!(info.end_code);
        assert_eq!(info.streams[&0xE0].first_pts, Some(0));
    }
}
