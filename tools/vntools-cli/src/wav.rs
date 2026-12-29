//! Minimal PCM WAV writer.

use std::io::{self, Write};

/// A loop to record in a `smpl` chunk, in frames (end inclusive).
#[derive(Debug, Clone, Copy)]
pub struct Loop {
    pub start: u32,
    pub end: u32,
}

/// Writes interleaved 16-bit samples as a WAV file. A loop, when given, is
/// stored in a `smpl` chunk, which most samplers and audio editors read.
pub fn write(
    out: &mut impl Write,
    samples: &[i16],
    channels: u16,
    rate: u32,
    sample_loop: Option<Loop>,
) -> io::Result<()> {
    let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    write_bytes(out, &bytes, channels, 16, rate, sample_loop)
}

/// As [`write`], with the samples as the file has them: 8 bits without sign,
/// or 16 with it.
pub fn write_bytes(
    out: &mut impl Write,
    samples: &[u8],
    channels: u16,
    bits: u16,
    rate: u32,
    sample_loop: Option<Loop>,
) -> io::Result<()> {
    let data_len = u32::try_from(samples.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "audio too long for WAV"))?;
    let smpl_len: u32 = if sample_loop.is_some() { 36 + 24 } else { 0 };
    let riff_len = 4 + (8 + 16) + (8 + data_len) + if smpl_len > 0 { 8 + smpl_len } else { 0 };
    let block_align = channels * (bits / 8);

    out.write_all(b"RIFF")?;
    out.write_all(&riff_len.to_le_bytes())?;
    out.write_all(b"WAVE")?;

    out.write_all(b"fmt ")?;
    out.write_all(&16u32.to_le_bytes())?;
    out.write_all(&1u16.to_le_bytes())?; // PCM
    out.write_all(&channels.to_le_bytes())?;
    out.write_all(&rate.to_le_bytes())?;
    out.write_all(&(rate * u32::from(block_align)).to_le_bytes())?;
    out.write_all(&block_align.to_le_bytes())?;
    out.write_all(&bits.to_le_bytes())?;

    if let Some(Loop { start, end }) = sample_loop {
        out.write_all(b"smpl")?;
        out.write_all(&smpl_len.to_le_bytes())?;
        let period = 1_000_000_000 / rate;
        for word in [0, 0, period, 60, 0, 0, 0, 1, 0] {
            out.write_all(&u32::to_le_bytes(word))?;
        }
        // Cue id, forward loop, start, end, fraction, play forever.
        for word in [0, 0, start, end, 0, 0] {
            out.write_all(&u32::to_le_bytes(word))?;
        }
    }

    out.write_all(b"data")?;
    out.write_all(&data_len.to_le_bytes())?;
    out.write_all(samples)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_layout() {
        let mut buf = Vec::new();
        write(&mut buf, &[1, -1], 2, 44_100, None).unwrap();
        assert_eq!(buf.len(), 44 + 4);
        assert_eq!(&buf[..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(buf[4..8].try_into().unwrap()), 40);
        assert_eq!(&buf[36..40], b"data");
        assert_eq!(&buf[44..], &[1, 0, 0xFF, 0xFF]);

        let mut looped = Vec::new();
        write(
            &mut looped,
            &[0; 4],
            2,
            44_100,
            Some(Loop { start: 1, end: 1 }),
        )
        .unwrap();
        assert_eq!(looped.len(), buf.len() + 4 + 8 + 60);
        assert_eq!(&looped[36..40], b"smpl");
    }
}
