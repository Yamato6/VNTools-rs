//! 4-bit ADPCM audio: `.adp4` (mono voices and sound effects) and `.adps`
//! (stereo music).
//!
//! Both use the same table-driven ADPCM, decoded by `PMAIL.EXE` itself
//! (`0x41f1c0` for `.adp4`, `0x41f892` for `.adps`); the tables are at
//! `0x44cff8` (sample deltas) and `0x44e5f8` (next state). It works like
//! IMA ADPCM with 88 step sizes of its own: a nibble's bit 3 is the sign,
//! bits 0..=2 pick one of eight deltas for the current state, and the
//! state then moves by `-1, -1, -1, -1, +2, +4, +6, +8`.
//!
//! The engine plays everything as 16-bit stereo; one nibble is one sample.
//! Pure Mail opens the output at 44 100 Hz ([`SAMPLE_RATE`]), build 201
//! (Pleasure Box) at 22 050 Hz ([`SAMPLE_RATE_201`]); the files carry no
//! rate, so it comes from the build ([`crate::pack::Layout::sample_rate`]).
//!
//! Build 201 can also play music as MIDI: `.midd` members are plain
//! Standard MIDI Files ([`check_midd`]).

use thiserror::Error;

/// Playback rate of all audio in Pure Mail.
pub const SAMPLE_RATE: u32 = 44_100;

/// Playback rate of all audio in build 201 (Pleasure Box).
pub const SAMPLE_RATE_201: u32 = 22_050;

const STATES: usize = 88;
const STATE_STEP: [i8; 8] = [-1, -1, -1, -1, 2, 4, 6, 8];

/// Positive deltas for nibbles `0..=7` in each state (`PMAIL.EXE`
/// `0x44cff8`; nibbles `8..=15` are the same values negated).
#[rustfmt::skip]
const DELTAS: [[i32; 8]; STATES] = [
    [0, 2, 4, 6, 7, 9, 11, 13],
    [1, 3, 5, 7, 9, 11, 13, 15],
    [1, 3, 5, 7, 10, 12, 14, 16],
    [1, 3, 6, 8, 11, 13, 16, 18],
    [1, 4, 6, 9, 12, 15, 17, 20],
    [1, 4, 7, 10, 13, 16, 19, 22],
    [1, 4, 8, 11, 14, 17, 21, 24],
    [1, 5, 8, 12, 15, 19, 22, 26],
    [2, 6, 10, 14, 18, 22, 26, 30],
    [2, 6, 10, 14, 19, 23, 27, 31],
    [2, 7, 11, 16, 21, 26, 30, 35],
    [2, 7, 13, 18, 23, 28, 34, 39],
    [2, 8, 14, 20, 25, 31, 37, 43],
    [3, 9, 15, 21, 28, 34, 40, 46],
    [3, 10, 17, 24, 31, 38, 45, 52],
    [3, 11, 19, 27, 34, 42, 50, 58],
    [4, 12, 21, 29, 38, 46, 55, 63],
    [4, 13, 23, 32, 41, 50, 60, 69],
    [5, 15, 25, 35, 46, 56, 66, 76],
    [5, 16, 28, 39, 50, 61, 73, 84],
    [6, 18, 31, 43, 56, 68, 81, 93],
    [6, 20, 34, 48, 61, 75, 89, 103],
    [7, 22, 37, 52, 67, 82, 97, 112],
    [8, 24, 41, 57, 74, 90, 107, 123],
    [9, 27, 45, 63, 82, 100, 118, 136],
    [10, 30, 50, 70, 90, 110, 130, 150],
    [11, 33, 55, 77, 99, 121, 143, 165],
    [12, 36, 60, 84, 109, 133, 157, 181],
    [13, 40, 66, 93, 120, 147, 173, 200],
    [14, 44, 73, 103, 132, 162, 191, 221],
    [16, 48, 81, 113, 146, 178, 211, 243],
    [17, 53, 89, 125, 160, 196, 232, 268],
    [19, 58, 98, 137, 176, 215, 255, 294],
    [21, 64, 108, 151, 194, 237, 281, 324],
    [23, 71, 118, 166, 213, 261, 308, 356],
    [26, 78, 130, 182, 235, 287, 339, 391],
    [28, 86, 143, 201, 258, 316, 373, 431],
    [31, 94, 158, 221, 284, 347, 411, 474],
    [34, 104, 174, 244, 313, 383, 453, 523],
    [38, 115, 191, 268, 345, 422, 498, 575],
    [42, 126, 210, 294, 379, 463, 547, 631],
    [46, 139, 231, 324, 417, 510, 602, 695],
    [51, 153, 255, 357, 459, 561, 663, 765],
    [56, 168, 280, 392, 505, 617, 729, 841],
    [61, 185, 308, 432, 555, 679, 802, 926],
    [68, 204, 340, 476, 612, 748, 884, 1020],
    [74, 224, 373, 523, 672, 822, 971, 1121],
    [82, 246, 411, 575, 740, 904, 1069, 1233],
    [90, 271, 452, 633, 814, 995, 1176, 1357],
    [99, 298, 497, 696, 895, 1094, 1293, 1492],
    [109, 328, 547, 766, 985, 1204, 1423, 1642],
    [120, 361, 601, 842, 1083, 1324, 1564, 1805],
    [132, 397, 662, 927, 1192, 1457, 1722, 1987],
    [145, 437, 728, 1020, 1311, 1603, 1894, 2186],
    [160, 480, 801, 1121, 1442, 1762, 2083, 2403],
    [176, 529, 881, 1234, 1587, 1940, 2292, 2645],
    [194, 582, 970, 1358, 1746, 2134, 2522, 2910],
    [213, 640, 1066, 1493, 1920, 2347, 2773, 3200],
    [234, 704, 1173, 1643, 2112, 2582, 3051, 3521],
    [258, 774, 1291, 1807, 2324, 2840, 3357, 3873],
    [284, 852, 1420, 1988, 2556, 3124, 3692, 4260],
    [312, 937, 1561, 2186, 2811, 3436, 4060, 4685],
    [343, 1030, 1718, 2405, 3092, 3779, 4467, 5154],
    [378, 1134, 1890, 2646, 3402, 4158, 4914, 5670],
    [415, 1247, 2079, 2911, 3742, 4574, 5406, 6238],
    [457, 1372, 2287, 3202, 4117, 5032, 5947, 6862],
    [503, 1509, 2516, 3522, 4529, 5535, 6542, 7548],
    [553, 1660, 2767, 3874, 4981, 6088, 7195, 8302],
    [608, 1826, 3044, 4262, 5479, 6697, 7915, 9133],
    [669, 2009, 3348, 4688, 6027, 7367, 8706, 10046],
    [736, 2210, 3683, 5157, 6630, 8104, 9577, 11051],
    [810, 2431, 4052, 5673, 7294, 8915, 10536, 12157],
    [891, 2674, 4457, 6240, 8023, 9806, 11589, 13372],
    [980, 2941, 4903, 6864, 8825, 10786, 12748, 14709],
    [1078, 3236, 5393, 7551, 9708, 11866, 14023, 16181],
    [1186, 3559, 5933, 8306, 10679, 13052, 15426, 17799],
    [1305, 3915, 6526, 9136, 11747, 14357, 16968, 19578],
    [1435, 4307, 7179, 10051, 12922, 15794, 18666, 21538],
    [1579, 4738, 7896, 11055, 14214, 17373, 20531, 23690],
    [1737, 5212, 8686, 12161, 15636, 19111, 22585, 26060],
    [1911, 5733, 9555, 13377, 17200, 21022, 24844, 28666],
    [2102, 6306, 10511, 14715, 18920, 23124, 27329, 31533],
    [2312, 6937, 11562, 16187, 20812, 25437, 30062, 34687],
    [2543, 7631, 12718, 17806, 22893, 27981, 33068, 38156],
    [2798, 8394, 13990, 19586, 25183, 30779, 36375, 41971],
    [3077, 9233, 15389, 21545, 27700, 33856, 40012, 46168],
    [3385, 10157, 16928, 23700, 30471, 37243, 44014, 50786],
    [3724, 11172, 18621, 26069, 33518, 40966, 48415, 55863],
];

/// Errors produced while decoding audio.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AudioError {
    #[error("audio data ended early ({0})")]
    Truncated(&'static str),
    #[error("block sizes do not match the file ({0})")]
    BadLayout(&'static str),
    #[error("not a Standard MIDI File ({0})")]
    BadMidi(&'static str),
}

/// Decoder state for one channel.
#[derive(Debug, Clone, Copy, Default)]
struct Channel {
    state: usize,
    sample: i32,
}

impl Channel {
    fn decode(&mut self, nibble: u8, min: i32) -> i16 {
        let magnitude = usize::from(nibble & 7);
        let delta = DELTAS[self.state][magnitude];
        let delta = if nibble & 8 != 0 { -delta } else { delta };
        self.sample = (self.sample + delta).clamp(min, i32::from(i16::MAX));
        self.state = self
            .state
            .saturating_add_signed(isize::from(STATE_STEP[magnitude]))
            .min(STATES - 1);
        self.sample as i16
    }
}

fn u32_at(data: &[u8], at: usize, what: &'static str) -> Result<u32, AudioError> {
    data.get(at..at + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .ok_or(AudioError::Truncated(what))
}

/// Decodes an `.adp4` file into mono 16-bit samples, one per nibble.
///
/// Layout: a `u32` with the length of the sound in bytes of ADPCM (two
/// samples each), then runs:
///
/// * Run types come from flag bytes, read when needed, one bit per run,
///   least significant bit first: `1` = silence, `0` = ADPCM.
/// * Run length: one byte `1nnnnnnn` (`n + 1`), or two bytes
///   `0nnnnnnn nnnnnnnn` (big-endian, `n + 1`). Lengths count bytes of
///   ADPCM, so a run is `2 * length` samples.
/// * A silence run outputs zeros and resets the decoder state.
/// * ADPCM bytes are XORed with a key that starts at 0 and goes up by one
///   (wrapping) after every byte; the low nibble is the earlier sample.
pub fn decode_adp4(data: &[u8]) -> Result<Vec<i16>, AudioError> {
    // The mono decoder clamps to -32767, not -32768.
    const MIN: i32 = -i16::MAX as i32;
    let total = u32_at(data, 0, "header")? as usize;
    // `total` comes from the header and may be huge; ADPCM runs need one
    // input byte per two samples, so only the input bounds the allocation.
    let mut out = Vec::with_capacity(total.min(data.len()).saturating_mul(2));
    let mut pos = 4usize;
    let mut next = |what| {
        let byte = *data.get(pos).ok_or(AudioError::Truncated(what))?;
        pos += 1;
        Ok::<u8, AudioError>(byte)
    };
    let mut channel = Channel::default();
    let mut flags: u32 = 0;
    let mut key: u8 = 0;
    let mut done = 0usize;
    while done < total {
        if flags < 0x100 {
            flags = u32::from(next("run flags")?) | 0x8000;
        }
        let silent = flags & 1 != 0;
        flags >>= 1;
        let first = next("run length")?;
        let len = if first & 0x80 != 0 {
            usize::from(first & 0x7F)
        } else {
            usize::from(u16::from_be_bytes([first, next("run length")?]))
        } + 1;
        done += len;
        if silent {
            channel = Channel::default();
            out.resize(out.len() + len * 2, 0);
        } else {
            for _ in 0..len {
                let byte = next("ADPCM data")? ^ key;
                key = key.wrapping_add(1);
                out.push(channel.decode(byte & 0x0F, MIN));
                out.push(channel.decode(byte >> 4, MIN));
            }
        }
    }
    Ok(out)
}

/// Decoded `.adps` music: interleaved stereo 16-bit samples.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Music {
    /// Played once (often empty).
    pub intro: Vec<i16>,
    /// Played after the intro, repeated.
    pub looped: Vec<i16>,
}

fn decode_stereo(data: &[u8]) -> Vec<i16> {
    let min = i32::from(i16::MIN);
    let (mut left, mut right) = (Channel::default(), Channel::default());
    let mut out = Vec::with_capacity(data.len() * 2);
    for pair in data.chunks_exact(2) {
        let (l, r) = (pair[0], pair[1]);
        out.extend_from_slice(&[
            left.decode(l & 0x0F, min),
            right.decode(r & 0x0F, min),
            left.decode(l >> 4, min),
            right.decode(r >> 4, min),
        ]);
    }
    out
}

/// Decodes an `.adps` file.
///
/// Layout: `u32 a`, `u32 b`, then two blocks of `a` and `b` bytes, the
/// intro and the loop. Each block is a `u32` length followed by that many
/// bytes of ADPCM: byte pairs `(left, right)`, low nibbles first, so each
/// pair gives two stereo frames. The decoder state restarts at each block.
pub fn decode_adps(data: &[u8]) -> Result<Music, AudioError> {
    let intro_size = u32_at(data, 0, "header")? as usize;
    let loop_size = u32_at(data, 4, "header")? as usize;
    if 8usize
        .checked_add(intro_size)
        .and_then(|n| n.checked_add(loop_size))
        != Some(data.len())
    {
        return Err(AudioError::BadLayout("header sizes"));
    }
    let block = |start: usize, size: usize| {
        let len = u32_at(data, start, "block header")? as usize;
        if len.checked_add(4) != Some(size) {
            return Err(AudioError::BadLayout("block header"));
        }
        Ok(decode_stereo(&data[start + 4..start + size]))
    };
    Ok(Music {
        intro: block(8, intro_size)?,
        looped: block(8 + intro_size, loop_size)?,
    })
}

/// Checks that a `.midd` member (build 201 MIDI music, after LZSS
/// decompression) is a Standard MIDI File: an `MThd` chunk, then chunks
/// that end exactly at the end of the data, with at least one `MTrk`.
///
/// The engine writes the member unchanged to a temporary `.MID` file and
/// plays it with the MCI sequencer, so it needs no conversion. All shipped
/// files are format 0 with one track and 480 ticks per quarter note.
pub fn check_midd(data: &[u8]) -> Result<(), AudioError> {
    let chunk = |at: usize| {
        let tag = data.get(at..at + 4)?;
        let len = data.get(at + 4..at + 8)?;
        Some((
            tag,
            u32::from_be_bytes([len[0], len[1], len[2], len[3]]) as usize,
        ))
    };
    match chunk(0) {
        Some((b"MThd", len)) if len >= 6 => {}
        _ => return Err(AudioError::BadMidi("header chunk")),
    }
    let mut at = 0usize;
    let mut tracks = 0usize;
    while at < data.len() {
        let (tag, len) = chunk(at).ok_or(AudioError::BadMidi("chunk header"))?;
        tracks += usize::from(tag == b"MTrk");
        at = at
            .checked_add(8 + len)
            .filter(|&end| end <= data.len())
            .ok_or(AudioError::BadMidi("chunk length"))?;
    }
    if tracks == 0 {
        return Err(AudioError::BadMidi("no track"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adp4_header_size_does_not_size_the_buffer() {
        // The header claims 4G samples; the input runs out first.
        let data = [0xFF, 0xFF, 0xFF, 0xFF, 0x01, 0x80];
        assert!(matches!(decode_adp4(&data), Err(AudioError::Truncated(_))));
    }

    #[test]
    fn deltas_grow_with_state_and_nibble() {
        for state in DELTAS.windows(2) {
            assert!(state[0][7] < state[1][7]);
        }
        for state in &DELTAS {
            assert!(state.windows(2).all(|w| w[0] < w[1]));
        }
    }

    #[test]
    fn channel_steps_through_states() {
        let mut ch = Channel::default();
        assert_eq!(ch.decode(7, -32767), 13);
        assert_eq!(ch.state, 8);
        assert_eq!(i32::from(ch.decode(0x8, -32767)), 13 - DELTAS[8][0]);
        assert_eq!(ch.state, 7);
        // State never goes below 0 or above 87.
        let mut ch = Channel::default();
        ch.decode(0, -32767);
        assert_eq!(ch.state, 0);
        for _ in 0..20 {
            ch.decode(0xF, -32767);
        }
        assert_eq!(ch.state, STATES - 1);
        assert_eq!(ch.sample, -32767);
    }

    #[test]
    fn adp4_runs() {
        // 3 units: an ADPCM run of 2 bytes, then a silence run of 1.
        // Flags 0b10: run 0 is ADPCM, run 1 is silence.
        // ADPCM bytes 0x17 and 0x00, XORed with keys 0 and 1.
        let data = [3, 0, 0, 0, 0b10, 0x81, 0x17, 0x01, 0x80];
        let samples = decode_adp4(&data).unwrap();
        // 0x17: nibble 7 then 1; 0x00: nibbles 0, 0.
        let mut ch = Channel::default();
        let expected: Vec<i16> = [7, 1, 0, 0]
            .into_iter()
            .map(|n| ch.decode(n, -32767))
            .chain([0, 0])
            .collect();
        assert_eq!(samples, expected);
    }

    #[test]
    fn adp4_two_byte_length() {
        let mut data = vec![0x01, 0x01, 0, 0, 0x01, 0x01, 0x00];
        // total 257 = one silence run of 0x0100 + 1.
        data[4] = 1;
        let samples = decode_adp4(&data).unwrap();
        assert_eq!(samples.len(), 514);
        assert!(samples.iter().all(|&s| s == 0));
        assert!(matches!(
            decode_adp4(&data[..6]),
            Err(AudioError::Truncated(_))
        ));
    }

    #[test]
    fn adps_blocks() {
        let mut data = Vec::new();
        data.extend_from_slice(&6u32.to_le_bytes()); // intro block
        data.extend_from_slice(&4u32.to_le_bytes()); // loop block
        data.extend_from_slice(&2u32.to_le_bytes());
        data.extend_from_slice(&[0x07, 0x70]);
        data.extend_from_slice(&0u32.to_le_bytes());
        let music = decode_adps(&data).unwrap();
        // Frames: (L low, R low), (L high, R high). After nibble 7 the left
        // channel is in state 8.
        let left_second = 13 + DELTAS[8][0] as i16;
        assert_eq!(music.intro, [13, 0, left_second, 13]);
        assert!(music.looped.is_empty());
        data.push(0);
        assert!(matches!(decode_adps(&data), Err(AudioError::BadLayout(_))));
    }

    #[test]
    fn midd_chunks() {
        let mut data = b"MThd\0\0\0\x06\0\0\0\x01\x01\xe0MTrk\0\0\0\x04".to_vec();
        data.extend_from_slice(&[0x00, 0xFF, 0x2F, 0x00]);
        check_midd(&data).unwrap();
        // A track that runs past the end, trailing bytes, no track, no header.
        assert!(check_midd(&data[..data.len() - 1]).is_err());
        let mut longer = data.clone();
        longer.push(0);
        assert!(check_midd(&longer).is_err());
        assert!(check_midd(&data[..14]).is_err());
        assert!(check_midd(b"RIFF\0\0\0\0").is_err());
    }
}
