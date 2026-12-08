//! `TITLE.DAT`, the opening movie: a plain MPEG-1 program stream that the
//! engine hands to DirectShow (`Movie_Play`, `0x42b3c0`). This module only
//! walks the container and reads the stream headers; it does not decode.

use std::collections::BTreeMap;
use thiserror::Error;

/// Errors produced while walking the stream.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum MovieError {
    #[error("no start code at byte {0:#x}")]
    NoStartCode(usize),
    #[error("not an MPEG-1 pack header at byte {0:#x}")]
    NotMpeg1(usize),
    #[error("packet at byte {0:#x} runs past the end")]
    Truncated(usize),
}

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
        Some(match self.frame_rate_code {
            1 => 24000.0 / 1001.0,
            2 => 24.0,
            3 => 25.0,
            4 => 30000.0 / 1001.0,
            5 => 30.0,
            6 => 50.0,
            7 => 60000.0 / 1001.0,
            8 => 60.0,
            _ => return None,
        })
    }
}

/// The first MPEG audio frame header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioHeader {
    /// 1, 2 or 3.
    pub layer: u8,
    /// In bits per second.
    pub bit_rate: u32,
    pub sample_rate: u32,
    /// 0 stereo, 1 joint stereo, 2 dual channel, 3 mono.
    pub mode: u8,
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
    /// Picture start codes in the first video stream.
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

fn pts(b: &[u8]) -> u64 {
    (((b[0] as u64 >> 1) & 7) << 30)
        | ((b[1] as u64) << 22)
        | (((b[2] as u64) >> 1) << 15)
        | ((b[3] as u64) << 7)
        | ((b[4] as u64) >> 1)
}

/// Walks an MPEG-1 program stream.
pub fn scan(data: &[u8]) -> Result<MovieInfo, MovieError> {
    let mut info = MovieInfo::default();
    let mut video = Vec::new();
    let mut audio_head: Option<[u8; 4]> = None;
    let mut at = 0;
    while at + 4 <= data.len() {
        if data[at..at + 3] != [0, 0, 1] {
            return Err(MovieError::NoStartCode(at));
        }
        let code = data[at + 3];
        match code {
            0xB9 => {
                info.end_code = true;
                break;
            }
            0xBA => {
                let h = data.get(at + 4..at + 12).ok_or(MovieError::Truncated(at))?;
                if h[0] >> 4 != 2 {
                    return Err(MovieError::NotMpeg1(at));
                }
                if info.packs == 0 {
                    let rate =
                        ((h[5] as u32 & 0x7F) << 15) | ((h[6] as u32) << 7) | (h[7] as u32 >> 1);
                    info.mux_rate = rate * 50;
                }
                info.packs += 1;
                at += 12;
            }
            _ => {
                let len = data.get(at + 4..at + 6).ok_or(MovieError::Truncated(at))?;
                let len = u16::from_be_bytes([len[0], len[1]]) as usize;
                let body = data
                    .get(at + 6..at + 6 + len)
                    .ok_or(MovieError::Truncated(at))?;
                at += 6 + len;
                // System header, padding and private 2 carry no time stamps.
                if code == 0xBB || code == 0xBE || code == 0xBF || code < 0xBC {
                    continue;
                }
                let mut p = 0;
                while p < body.len() && body[p] == 0xFF {
                    p += 1;
                }
                if p < body.len() && body[p] >> 6 == 1 {
                    p += 2; // STD buffer size
                }
                let mut stamp = None;
                match body.get(p).map(|b| b >> 4) {
                    Some(2) => {
                        stamp = body.get(p..p + 5).map(pts);
                        p += 5;
                    }
                    Some(3) => {
                        stamp = body.get(p..p + 5).map(pts);
                        p += 10;
                    }
                    _ => p += 1, // 0x0F: no time stamps
                }
                let payload = body.get(p..).unwrap_or(&[]);
                let s = info.streams.entry(code).or_default();
                s.packets += 1;
                s.bytes += payload.len();
                if let Some(t) = stamp {
                    s.first_pts.get_or_insert(t);
                    s.last_pts = Some(s.last_pts.map_or(t, |l| l.max(t)));
                }
                if code == 0xE0 {
                    video.extend_from_slice(payload);
                } else if (0xC0..0xE0).contains(&code) && audio_head.is_none() {
                    audio_head = payload
                        .windows(2)
                        .position(|w| w[0] == 0xFF && w[1] & 0xE0 == 0xE0)
                        .and_then(|i| payload.get(i..i + 4))
                        .map(|h| h.try_into().unwrap());
                }
            }
        }
    }
    let mut i = 0;
    while i + 4 <= video.len() {
        if video[i..i + 3] == [0, 0, 1] {
            match video[i + 3] {
                0x00 => info.pictures += 1,
                0xB3 if info.video.is_none() && i + 12 <= video.len() => {
                    let v = &video[i + 4..i + 12];
                    info.video = Some(VideoHeader {
                        width: ((v[0] as u32) << 4) | (v[1] as u32 >> 4),
                        height: ((v[1] as u32 & 0xF) << 8) | v[2] as u32,
                        aspect_code: v[3] >> 4,
                        frame_rate_code: v[3] & 0xF,
                        bit_rate: (((v[4] as u32) << 10)
                            | ((v[5] as u32) << 2)
                            | (v[6] as u32 >> 6))
                            * 400,
                    });
                }
                _ => {}
            }
            i += 4;
        } else {
            i += 1;
        }
    }
    info.audio = audio_head.and_then(audio_header);
    Ok(info)
}

fn audio_header(h: [u8; 4]) -> Option<AudioHeader> {
    // MPEG-1 only (version bits 11).
    if (h[1] >> 3) & 3 != 3 {
        return None;
    }
    let layer = 4 - ((h[1] >> 1) & 3);
    let index = (h[2] >> 4) as usize;
    let kbps: [u32; 15] = match layer {
        1 => [
            0, 32, 64, 96, 128, 160, 192, 224, 256, 288, 320, 352, 384, 416, 448,
        ],
        2 => [
            0, 32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384,
        ],
        3 => [
            0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
        ],
        _ => return None,
    };
    let sample_rate = [44100, 48000, 32000].get(((h[2] >> 2) & 3) as usize)?;
    Some(AudioHeader {
        layer,
        bit_rate: *kbps.get(index)? * 1000,
        sample_rate: *sample_rate,
        mode: h[3] >> 6,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_a_tiny_stream() {
        let mut s = vec![0, 0, 1, 0xBA, 0x21, 0, 1, 0, 1, 0x80, 0x28, 0x69];
        // Video packet with a PTS, a sequence header and one picture.
        let es = [
            0, 0, 1, 0xB3, 0x14, 0x00, 0xF0, 0x15, 0xFF, 0xFF, 0xE0, 0x00, 0, 0, 1, 0,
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
