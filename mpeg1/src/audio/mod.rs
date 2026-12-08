//! MPEG-1 Layer II audio (ISO 11172-3) decoder.

mod window;

use std::sync::OnceLock;

use thiserror::Error;

use crate::bits::Bits;

/// Errors produced while decoding audio.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum AudioError {
    #[error("unsupported audio: {0}")]
    Unsupported(&'static str),
    #[error("frame {frame}: bad {what}")]
    Bad { frame: usize, what: &'static str },
}

/// An MPEG-1 audio frame header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioHeader {
    /// 1, 2 or 3.
    pub layer: u8,
    pub protected: bool,
    /// In bits per second.
    pub bit_rate: u32,
    pub sample_rate: u32,
    pub padding: bool,
    /// 0 stereo, 1 joint stereo, 2 dual channel, 3 mono.
    pub mode: u8,
    pub mode_extension: u8,
    pub emphasis: u8,
}

impl AudioHeader {
    /// Parses four header bytes (MPEG-1 only); `None` if they are not one.
    pub fn parse(h: [u8; 4]) -> Option<Self> {
        if h[0] != 0xFF || h[1] & 0xF8 != 0xF8 {
            return None;
        }
        let layer = 4 - ((h[1] >> 1) & 3);
        if layer == 4 {
            return None;
        }
        let index = usize::from(h[2] >> 4);
        let kbps: [u32; 15] = match layer {
            1 => [
                0, 32, 64, 96, 128, 160, 192, 224, 256, 288, 320, 352, 384, 416, 448,
            ],
            2 => [
                0, 32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384,
            ],
            _ => [
                0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
            ],
        };
        let sample_rate = *[44100, 48000, 32000].get(usize::from((h[2] >> 2) & 3))?;
        Some(Self {
            layer,
            protected: h[1] & 1 == 0,
            bit_rate: *kbps.get(index)? * 1000,
            sample_rate,
            padding: h[2] & 2 != 0,
            mode: h[3] >> 6,
            mode_extension: (h[3] >> 4) & 3,
            emphasis: h[3] & 3,
        })
    }

    pub fn channels(&self) -> usize {
        if self.mode == 3 { 1 } else { 2 }
    }

    /// Frame length in bytes (meaningless for free format, bit rate 0).
    pub fn frame_len(&self) -> usize {
        if self.layer == 1 {
            (12 * self.bit_rate / self.sample_rate + u32::from(self.padding)) as usize * 4
        } else {
            (144 * self.bit_rate / self.sample_rate + u32::from(self.padding)) as usize
        }
    }
}

/// Quantization classes of table 3-B.4: levels, bits per code, grouped.
const CLASSES: [(u32, u32, bool); 17] = [
    (3, 5, true),
    (5, 7, true),
    (7, 3, false),
    (9, 10, true),
    (15, 4, false),
    (31, 5, false),
    (63, 6, false),
    (127, 7, false),
    (255, 8, false),
    (511, 9, false),
    (1023, 10, false),
    (2047, 11, false),
    (4095, 12, false),
    (8191, 13, false),
    (16383, 14, false),
    (32767, 15, false),
    (65535, 16, false),
];

/// One row of a bit allocation table: `nbal` and the class of each
/// allocation value from 1 (indices into [`CLASSES`]).
type Row = (u32, &'static [u8]);

const ROW_A_LOW: Row = (4, &[0, 2, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]);
const ROW_A_MID: Row = (4, &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 16]);
const ROW_A_HIGH: Row = (3, &[0, 1, 2, 3, 4, 5, 16]);
const ROW_A_TOP: Row = (2, &[0, 1, 16]);
const ROW_C_LOW: Row = (4, &[0, 1, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]);
const ROW_C_HIGH: Row = (3, &[0, 1, 3, 4, 5, 6, 7]);

/// Tables 3-B.2a–d, by subband.
fn allocation_table(index: usize) -> &'static [Row] {
    static TABLES: OnceLock<[Vec<Row>; 4]> = OnceLock::new();
    let tables = TABLES.get_or_init(|| {
        let ab = |limit: usize| {
            (0..limit)
                .map(|sb| match sb {
                    0..=2 => ROW_A_LOW,
                    3..=10 => ROW_A_MID,
                    11..=22 => ROW_A_HIGH,
                    _ => ROW_A_TOP,
                })
                .collect()
        };
        let cd = |limit: usize| {
            (0..limit)
                .map(|sb| if sb < 2 { ROW_C_LOW } else { ROW_C_HIGH })
                .collect()
        };
        [ab(27), ab(30), cd(8), cd(12)]
    });
    &tables[index]
}

/// Which of tables a–d a frame uses, from its bit rate per channel and
/// sample rate (ISO 11172-3, 2.4.3.3).
fn table_index(h: &AudioHeader) -> usize {
    let per_channel = h.bit_rate / 1000 / h.channels() as u32;
    match (h.sample_rate, per_channel) {
        (48000, 56..) | (_, 56..=80) => 0,
        (44100 | 32000, 96..) => 1,
        (32000, _) => 3,
        _ => 2,
    }
}

/// Scale factors of table 3-B.1: 2^(1 - i/3).
fn scale_factor(index: u32) -> f64 {
    2f64.powf(1.0 - f64::from(index) / 3.0)
}

/// The polyphase synthesis filter of one channel.
#[derive(Clone)]
struct Synthesis {
    v: [f64; 1024],
}

impl Default for Synthesis {
    fn default() -> Self {
        Self { v: [0.0; 1024] }
    }
}

/// `N[i][k] = cos((16 + i)(2k + 1)π / 64)`.
fn matrix() -> &'static [[f64; 32]; 64] {
    static N: OnceLock<[[f64; 32]; 64]> = OnceLock::new();
    N.get_or_init(|| {
        std::array::from_fn(|i| {
            std::array::from_fn(|k| {
                ((16 + i) as f64 * (2 * k + 1) as f64 * std::f64::consts::PI / 64.0).cos()
            })
        })
    })
}

impl Synthesis {
    /// Turns 32 subband samples into 32 output samples (ISO 11172-3,
    /// figure 3-A.2).
    fn run(&mut self, subbands: &[f64; 32], out: &mut [f64; 32]) {
        self.v.copy_within(0..960, 64);
        for (i, row) in matrix().iter().enumerate() {
            self.v[i] = row.iter().zip(subbands).map(|(n, s)| n * s).sum();
        }
        for (j, o) in out.iter_mut().enumerate() {
            let mut sum = 0.0;
            for i in 0..8 {
                // U[64i + j] = V[128i + j], U[64i + 32 + j] = V[128i + 96 + j]
                sum += self.v[128 * i + j] * f64::from(window::WINDOW[64 * i + j]);
                sum += self.v[128 * i + 96 + j] * f64::from(window::WINDOW[64 * i + 32 + j]);
            }
            *o = sum / 65536.0;
        }
    }
}

/// Decodes an MPEG-1 Layer II stream fed in pieces of any size.
#[derive(Default)]
pub struct AudioDecoder {
    buffer: Vec<u8>,
    header: Option<AudioHeader>,
    synthesis: [Synthesis; 2],
    frames: usize,
    /// Bytes skipped looking for a frame header.
    skipped: usize,
}

impl AudioDecoder {
    pub fn new() -> Self {
        Self::default()
    }

    /// The header of the last frame decoded.
    pub fn header(&self) -> Option<&AudioHeader> {
        self.header.as_ref()
    }

    /// Frames decoded so far.
    pub fn frames(&self) -> usize {
        self.frames
    }

    /// Bytes skipped so far while looking for frame headers.
    pub fn skipped(&self) -> usize {
        self.skipped
    }

    /// Adds stream bytes; returns the decoded samples, interleaved, in
    /// -1.0..1.0.
    pub fn push(&mut self, data: &[u8]) -> Result<Vec<f32>, AudioError> {
        self.buffer.extend_from_slice(data);
        let mut out = Vec::new();
        let mut at = 0;
        while at + 4 <= self.buffer.len() {
            let bytes: [u8; 4] = self.buffer[at..at + 4].try_into().unwrap();
            let Some(header) = AudioHeader::parse(bytes) else {
                at += 1;
                self.skipped += 1;
                continue;
            };
            if header.layer != 2 {
                return Err(AudioError::Unsupported("only Layer II"));
            }
            if header.bit_rate == 0 {
                return Err(AudioError::Unsupported("free format"));
            }
            let len = header.frame_len();
            if at + len > self.buffer.len() {
                break;
            }
            let frame = self.buffer[at..at + len].to_vec();
            self.decode_frame(&header, &frame, &mut out)?;
            at += len;
        }
        self.buffer.drain(..at);
        Ok(out)
    }

    fn decode_frame(
        &mut self,
        h: &AudioHeader,
        frame: &[u8],
        out: &mut Vec<f32>,
    ) -> Result<(), AudioError> {
        let index = self.frames;
        let bad = |what| AudioError::Bad { frame: index, what };
        if self.header.is_some_and(|p| p.channels() != h.channels()) {
            self.synthesis = Default::default();
        }
        let mut b = Bits::new(&frame[4..]);
        if h.protected {
            b.skip(16);
        }
        let channels = h.channels();
        let table = allocation_table(table_index(h));
        let limit = table.len();
        let bound = if h.mode == 1 {
            (usize::from(h.mode_extension) + 1) * 4
        } else {
            limit
        }
        .min(limit);

        // Bit allocation: the class of each subband, per channel.
        let mut class = [[None::<usize>; 32]; 2];
        for (sb, &(nbal, classes)) in table.iter().enumerate() {
            for ch in 0..channels {
                if sb >= bound && ch > 0 {
                    class[1][sb] = class[0][sb];
                    continue;
                }
                let value = b.read(nbal) as usize;
                class[ch][sb] = match value {
                    0 => None,
                    v => Some(usize::from(
                        *classes.get(v - 1).ok_or_else(|| bad("allocation"))?,
                    )),
                };
            }
        }
        // Scale factor selection, then scale factors.
        let mut scfsi = [[0u32; 32]; 2];
        for sb in 0..limit {
            for ch in 0..channels {
                if class[ch][sb].is_some() {
                    scfsi[ch][sb] = b.read(2);
                }
            }
        }
        let mut scale = [[[0f64; 3]; 32]; 2];
        for sb in 0..limit {
            for ch in 0..channels {
                if class[ch][sb].is_none() {
                    continue;
                }
                let mut read = || {
                    let i = b.read(6);
                    if i == 63 { None } else { Some(scale_factor(i)) }
                };
                let s = &mut scale[ch][sb];
                match scfsi[ch][sb] {
                    0 => *s = [read(), read(), read()].map(|v| v.unwrap_or(0.0)),
                    1 => {
                        let (a, c) = (read().unwrap_or(0.0), read().unwrap_or(0.0));
                        *s = [a, a, c];
                    }
                    2 => *s = [read().unwrap_or(0.0); 3],
                    _ => {
                        let (a, c) = (read().unwrap_or(0.0), read().unwrap_or(0.0));
                        *s = [a, c, c];
                    }
                }
            }
        }
        // Twelve granules of three samples per subband.
        let mut pcm = [[0f64; 32]; 2];
        for granule in 0..12 {
            let mut samples = [[[0f64; 32]; 3]; 2];
            let mut fractions = [[0f64; 3]; 32];
            for sb in 0..limit {
                for ch in 0..channels {
                    let Some(c) = class[ch][sb] else { continue };
                    if sb >= bound && ch > 0 {
                        // Joint stereo: the same samples, this channel's
                        // scale factors.
                        for s in 0..3 {
                            samples[1][s][sb] = fractions[sb][s] * scale[1][sb][granule / 4];
                        }
                        continue;
                    }
                    let (levels, bits, grouped) = CLASSES[c];
                    let codes: [u32; 3] = if grouped {
                        let mut code = b.read(bits);
                        std::array::from_fn(|_| {
                            let v = code % levels;
                            code /= levels;
                            v
                        })
                    } else {
                        std::array::from_fn(|_| b.read(bits))
                    };
                    for (s, &v) in codes.iter().enumerate() {
                        let fraction =
                            (2.0 * f64::from(v) + 1.0 - f64::from(levels)) / f64::from(levels);
                        fractions[sb][s] = fraction;
                        samples[ch][s][sb] = fraction * scale[ch][sb][granule / 4];
                    }
                }
            }
            for s in 0..3 {
                let parts = self.synthesis.iter_mut().zip(&samples).zip(&mut pcm);
                for ((synthesis, sample), channel) in parts.take(channels) {
                    synthesis.run(&sample[s], channel);
                }
                for i in 0..32 {
                    for channel in pcm.iter().take(channels) {
                        out.push(channel[i] as f32);
                    }
                }
            }
        }
        if b.overrun() {
            return Err(bad("length (data runs past the frame)"));
        }
        self.header = Some(*h);
        self.frames += 1;
        Ok(())
    }
}

/// Converts samples in -1.0..1.0 to 16-bit, rounding and clamping.
pub fn to_i16(samples: &[f32]) -> Vec<i16> {
    samples
        .iter()
        .map(|&s| (s * 32768.0).round().clamp(-32768.0, 32767.0) as i16)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_is_the_standards() {
        let w = &window::WINDOW;
        assert_eq!(w[256], 75038);
        // D[512 - i] = -D[i], except at multiples of 64.
        for i in 1..256 {
            let sign = if i % 64 == 0 { 1 } else { -1 };
            assert_eq!(w[512 - i], sign * w[i], "{i}");
        }
    }

    #[test]
    fn reads_the_title_movie_header() {
        let h = AudioHeader::parse([0xFF, 0xFD, 0xA0, 0x04]).unwrap();
        assert_eq!(
            (h.layer, h.bit_rate, h.sample_rate, h.mode),
            (2, 192_000, 44100, 0)
        );
        assert_eq!(h.frame_len(), 626);
        assert_eq!(table_index(&h), 1);
    }

    #[test]
    fn silence_decodes_to_silence() {
        // A stereo 192 kbit/s frame with every allocation zero.
        let mut frame = vec![0xFF, 0xFD, 0xA0, 0x04];
        frame.resize(626, 0);
        let mut d = AudioDecoder::new();
        let out = d.push(&frame).unwrap();
        assert_eq!(out.len(), 1152 * 2);
        assert!(out.iter().all(|&s| s == 0.0));
    }
}
