//! Microsoft ADPCM sound (`WAVE_FORMAT_ADPCM`, format tag 2), as in
//! Microsoft's multimedia format documentation.
//!
//! The stream is a run of blocks of `block_align` bytes; the last one may
//! be shorter. A block starts with a header for each channel: the
//! predictor index (one byte per channel), the step (`i16` per channel),
//! then the newest and the oldest sample (`i16` per channel each). The
//! oldest sample is played first, then the newest, then one sample per
//! 4-bit code: high nibble first, channels interleaved code by code.
//!
//! A code `n` (signed) gives the sample
//! `clamp((s1 * c1 + s2 * c2) / 256 + n * step)` (the division rounding
//! toward zero) from the two previous samples and the predictor's coefficients, which the format extension
//! lists (`wSamplesPerBlock`, `wNumCoef`, then `(c1, c2)` pairs). The step
//! then becomes `step * ADAPT[code] / 256`, at least 16.

/// Step adaptation factors, by the code read as unsigned.
const ADAPT: [i32; 16] = [
    230, 230, 230, 230, 307, 409, 512, 614, 768, 614, 512, 409, 307, 230, 230, 230,
];

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AdpcmError {
    #[error("the ADPCM format extension is missing or short")]
    Format,
    #[error("unsupported ADPCM layout: {0}")]
    Unsupported(&'static str),
    #[error("block {0} uses predictor {1}, beyond the coefficient table")]
    Predictor(usize, u8),
}

/// The parameters of a Microsoft ADPCM stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MsAdpcm {
    pub channels: u16,
    /// Bytes per block (`nBlockAlign`).
    pub block_align: u16,
    /// Samples per channel in a full block (`wSamplesPerBlock`).
    pub samples_per_block: u16,
    /// Predictor coefficients `(c1, c2)`, scaled by 256.
    pub coefficients: Vec<(i16, i16)>,
}

impl MsAdpcm {
    /// Reads the parameters from a stream format's fields and the bytes
    /// that follow `cbSize` in its `WAVEFORMATEX`.
    pub fn new(channels: u16, block_align: u16, extra: &[u8]) -> Result<Self, AdpcmError> {
        if !(1..=2).contains(&channels) {
            return Err(AdpcmError::Unsupported("only mono and stereo"));
        }
        let u16_at = |at: usize| {
            extra
                .get(at..at + 2)
                .map(|b| u16::from_le_bytes([b[0], b[1]]))
        };
        let samples_per_block = u16_at(0).ok_or(AdpcmError::Format)?;
        let count = u16_at(2).ok_or(AdpcmError::Format)? as usize;
        let coefficients = (0..count)
            .map(|i| {
                let c1 = u16_at(4 + 4 * i)? as i16;
                let c2 = u16_at(6 + 4 * i)? as i16;
                Some((c1, c2))
            })
            .collect::<Option<Vec<_>>>()
            .ok_or(AdpcmError::Format)?;
        if usize::from(block_align) < 7 * usize::from(channels) {
            return Err(AdpcmError::Unsupported("blocks shorter than their header"));
        }
        Ok(Self {
            channels,
            block_align,
            samples_per_block,
            coefficients,
        })
    }

    /// Decodes a whole stream to interleaved 16-bit samples. A trailing
    /// piece too short to hold a block header is dropped.
    pub fn decode(&self, data: &[u8]) -> Result<Vec<i16>, AdpcmError> {
        let channels = usize::from(self.channels);
        let mut out = Vec::with_capacity(
            data.len().div_ceil(usize::from(self.block_align))
                * usize::from(self.samples_per_block)
                * channels,
        );
        for (index, block) in data.chunks(usize::from(self.block_align)).enumerate() {
            if block.len() < 7 * channels {
                break;
            }
            self.decode_block(index, block, &mut out)?;
        }
        Ok(out)
    }

    fn decode_block(
        &self,
        index: usize,
        block: &[u8],
        out: &mut Vec<i16>,
    ) -> Result<(), AdpcmError> {
        let channels = usize::from(self.channels);
        let i16_at = |at: usize| i16::from_le_bytes([block[at], block[at + 1]]);
        let mut state = [Channel::default(); 2];
        for (ch, s) in state.iter_mut().enumerate().take(channels) {
            let predictor = block[ch];
            let &(c1, c2) = self
                .coefficients
                .get(usize::from(predictor))
                .ok_or(AdpcmError::Predictor(index, predictor))?;
            s.c1 = i32::from(c1);
            s.c2 = i32::from(c2);
            s.step = i32::from(i16_at(channels + 2 * ch));
            s.s1 = i32::from(i16_at(3 * channels + 2 * ch));
            s.s2 = i32::from(i16_at(5 * channels + 2 * ch));
        }
        for s in &state[..channels] {
            out.push(s.s2 as i16);
        }
        for s in &state[..channels] {
            out.push(s.s1 as i16);
        }
        // Codes alternate between the channels (always channel 0 for mono),
        // up to the block's sample count.
        let codes = (usize::from(self.samples_per_block).saturating_sub(2)) * channels;
        let nibbles = block[7 * channels..]
            .iter()
            .flat_map(|&b| [b >> 4, b & 15])
            .take(codes);
        for (i, code) in nibbles.enumerate() {
            out.push(state[i % channels].next(code));
        }
        Ok(())
    }
}

/// Ceiling for the step. Real streams stay far below it; broken ones
/// could otherwise grow it threefold per code until it overflows.
const MAX_STEP: i32 = i32::MAX / 1024;

#[derive(Debug, Clone, Copy, Default)]
struct Channel {
    c1: i32,
    c2: i32,
    step: i32,
    s1: i32,
    s2: i32,
}

impl Channel {
    fn next(&mut self, code: u8) -> i16 {
        let signed = i32::from(code as i8) << 28 >> 28;
        // Rounded toward zero: a shift would round negative values down.
        let predicted = (i64::from(self.s1) * i64::from(self.c1)
            + i64::from(self.s2) * i64::from(self.c2))
            / 256;
        let sample = (predicted + i64::from(signed) * i64::from(self.step))
            .clamp(i16::MIN.into(), i16::MAX.into()) as i32;
        self.s2 = self.s1;
        self.s1 = sample;
        self.step = ((self.step * ADAPT[usize::from(code)]) >> 8).clamp(16, MAX_STEP);
        sample as i16
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The extension of a common stereo stream: 2036 samples per block and
    /// the seven standard predictors.
    fn extra() -> Vec<u8> {
        let mut e = Vec::new();
        e.extend(2036u16.to_le_bytes());
        e.extend(7u16.to_le_bytes());
        for (c1, c2) in [
            (256i16, 0i16),
            (512, -256),
            (0, 0),
            (192, 64),
            (240, 0),
            (460, -208),
            (392, -232),
        ] {
            e.extend(c1.to_le_bytes());
            e.extend(c2.to_le_bytes());
        }
        e
    }

    #[test]
    fn reads_the_extension() {
        let a = MsAdpcm::new(2, 2048, &extra()).unwrap();
        assert_eq!(a.samples_per_block, 2036);
        assert_eq!(a.coefficients.len(), 7);
        assert_eq!(a.coefficients[5], (460, -208));
        assert_eq!(MsAdpcm::new(2, 2048, &[0xf4, 7]), Err(AdpcmError::Format));
    }

    #[test]
    fn decodes_a_mono_block() {
        // Predictor 1 (512, -256) continues a line; step 16.
        let a = MsAdpcm::new(1, 9, &extra()).unwrap();
        let mut block = vec![1u8];
        block.extend(16i16.to_le_bytes()); // step
        block.extend(200i16.to_le_bytes()); // newest
        block.extend(100i16.to_le_bytes()); // oldest
        block.extend([0x01, 0xF0]); // codes 0, 1, -1, 0
        let out = a.decode(&block).unwrap();
        // 2*200-100 = 300, then step*230/256 = 14 (raised to 16);
        // 2*300-200 + 16 = 416; 2*416-300 - 16 = 516; 2*516-416 = 616.
        assert_eq!(out, [100, 200, 300, 416, 516, 616]);
    }

    #[test]
    fn interleaves_stereo_and_clamps() {
        let a = MsAdpcm::new(2, 16, &extra()).unwrap();
        let mut block = vec![0u8, 0];
        for step in [1000i16, 16] {
            block.extend(step.to_le_bytes());
        }
        for s in [32000i16, -5] {
            block.extend(s.to_le_bytes()); // newest
        }
        for s in [0i16, -6] {
            block.extend(s.to_le_bytes()); // oldest
        }
        block.extend([0x71]); // left +7, right +1
        let out = a.decode(&block).unwrap();
        // Predictor 0 repeats the newest sample: 32000 + 7000 clamps.
        assert_eq!(out, [0, -6, 32000, -5, 32767, 11]);
    }

    #[test]
    fn rounds_predictions_toward_zero() {
        // Predictor 5 (460, -208) on -2, -2: -504 / 256 is -1, not -2.
        let a = MsAdpcm::new(1, 8, &extra()).unwrap();
        let mut block = vec![5u8];
        for v in [16i16, -2, -2] {
            block.extend(v.to_le_bytes());
        }
        block.push(0x00);
        assert_eq!(a.decode(&block).unwrap(), [-2, -2, -1, 0]);
    }

    #[test]
    fn steps_stay_in_range() {
        // Code 8 triples the step every time; extreme samples and
        // predictors must not overflow either.
        let a = MsAdpcm::new(1, 207, &extra()).unwrap();
        let mut block = vec![1u8];
        for v in [i16::MAX, i16::MIN, i16::MIN] {
            block.extend(v.to_le_bytes());
        }
        block.extend([0x88; 200]);
        let out = a.decode(&block).unwrap();
        assert_eq!(out.len(), 402);
    }

    #[test]
    fn rejects_unknown_predictors() {
        let a = MsAdpcm::new(1, 9, &extra()).unwrap();
        let block = [9u8, 16, 0, 0, 0, 0, 0, 0x11];
        assert_eq!(a.decode(&block), Err(AdpcmError::Predictor(0, 9)));
    }
}
