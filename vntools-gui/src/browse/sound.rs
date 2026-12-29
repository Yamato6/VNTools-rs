//! The sound of a member, and its decoding.

use std::borrow::Cow;
use std::fmt;
use std::io::Cursor;
use std::ops::Range;
use std::sync::{Arc, LazyLock};

use cridecoder::{HcaDecoder, HcaDecoderError};
use lewton::inside_ogg::OggStreamReader;
use lewton::samples::InterleavedSamples;

use super::engines::text;

/// How a sound is held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Coded {
    /// An Ogg Vorbis file.
    Vorbis,
    /// CRIWARE's HCA, without encryption.
    Hca,
    /// A WAV file without compression.
    Wav,
    /// Of the SiglusEngine.
    Nwa,
    /// A voice of Overflow's engines, at this rate.
    Adp4(u32),
    /// Music of Overflow's engines, at this rate.
    Adps(u32),
}

/// What is known of a sound before decoding it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Head {
    pub channels: u16,
    pub rate: u32,
    /// Samples of each channel; 0 if it is not known.
    pub frames: usize,
    /// Where it goes on from after its end, if it says so.
    pub loop_start: Option<usize>,
}

/// One sound.
#[derive(Clone, PartialEq, Eq)]
pub struct Track {
    /// Tells it from the member's others; may be empty.
    pub label: String,
    pub head: Head,
    coded: Coded,
    /// Shared by the sounds of an archive, each with its part.
    data: Arc<Vec<u8>>,
    part: Range<usize>,
}

impl fmt::Debug for Track {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let Track { label, coded, .. } = self;
        write!(f, "Track({label:?}, {coded:?}, {:?})", self.head)
    }
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(*data.get(at..)?.first_chunk()?))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(*data.get(at..)?.first_chunk()?))
}

/// The format of a file, if it is a sound that can be decoded.
pub fn detect(data: &[u8]) -> Option<Coded> {
    if data.starts_with(b"OggS") && data.get(28..35) == Some(b"\x01vorbis") {
        Some(Coded::Vorbis)
    } else if criware::is_hca(data) {
        Some(Coded::Hca)
    } else if data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WAVE") {
        Some(Coded::Wav)
    } else {
        None
    }
}

impl Track {
    pub fn new(label: String, coded: Coded, data: Vec<u8>) -> Result<Track, String> {
        let part = 0..data.len();
        Track::part_of(label, coded, Arc::new(data), part)
    }

    /// A sound that is part of `data`.
    pub fn part_of(
        label: String,
        coded: Coded,
        data: Arc<Vec<u8>>,
        part: Range<usize>,
    ) -> Result<Track, String> {
        let sound = data.get(part.clone()).ok_or("the sound is cut short")?;
        let head = match coded {
            Coded::Vorbis => vorbis_head(sound).ok_or("not an Ogg Vorbis file")?,
            Coded::Hca => hca_head(sound)?,
            Coded::Wav => Wav::read(sound)?.head(),
            Coded::Nwa => nwa_head(sound).ok_or("not a NWA sound")?,
            Coded::Adp4(rate) => Head {
                channels: 1,
                rate,
                frames: 0,
                loop_start: None,
            },
            Coded::Adps(rate) => Head {
                channels: 2,
                rate,
                // Two sizes, each of a block with its own; a byte is two
                // samples.
                frames: sound.len().saturating_sub(16),
                loop_start: u32_at(sound, 0).map(|intro| (intro as usize).saturating_sub(4)),
            },
        };
        if head.channels == 0 || head.rate == 0 {
            return Err("a sound without channels or rate".to_owned());
        }
        Ok(Track {
            label,
            head,
            coded,
            data,
            part,
        })
    }

    /// Gives the samples in order, those of each moment together, until
    /// `push` does not want more.
    pub fn decode(&self, push: &mut dyn FnMut(&[i16]) -> bool) -> Result<(), String> {
        let data = &self.data[self.part.clone()];
        match self.coded {
            Coded::Vorbis => {
                let data = with_page_checksums(data);
                let mut reader = OggStreamReader::new(Cursor::new(&data[..])).map_err(text)?;
                let channels = u16::from(reader.ident_hdr.audio_channels);
                let mut left = match self.head.frames {
                    0 => usize::MAX,
                    frames => frames.saturating_mul(channels.into()),
                };
                while let Some(packet) = reader
                    .read_dec_packet_generic::<InterleavedSamples<i16>>()
                    .map_err(text)?
                {
                    if u16::from(reader.ident_hdr.audio_channels) != channels {
                        return Err("the number of channels changes".to_owned());
                    }
                    // The last page tells how much of it is sound, which the
                    // decoder does not see if it is also the first one.
                    let count = packet.samples.len().min(left);
                    left -= count;
                    if !push(&packet.samples[..count]) || left == 0 {
                        break;
                    }
                }
            }
            Coded::Hca => {
                let mut decoder = HcaDecoder::from_reader(Cursor::new(data)).map_err(text)?;
                let info = decoder.info();
                let mut block = vec![0; info.samples_per_block * info.channel_count as usize];
                loop {
                    let count = match decoder.decode_frame_i16(&mut block) {
                        Ok(frames) => frames * usize::from(self.head.channels),
                        Err(HcaDecoderError::Eof) => break,
                        Err(e) => return Err(e.to_string()),
                    };
                    if !push(&block[..count]) {
                        break;
                    }
                }
            }
            Coded::Wav => {
                let wav = Wav::read(data)?;
                push(&wav.samples());
            }
            Coded::Nwa => {
                let sound = visualarts_siglus::nwa::decode(data).map_err(text)?;
                push(&pcm(&sound.samples, sound.bits));
            }
            Coded::Adp4(_) => {
                push(&overflow_adv2::audio::decode_adp4(data).map_err(text)?);
            }
            Coded::Adps(_) => {
                let music = overflow_adv2::audio::decode_adps(data).map_err(text)?;
                let _ = push(&music.intro) && push(&music.looped);
            }
        }
        Ok(())
    }
}

/// Samples of a WAV file, or like them, as 16-bit ones.
fn pcm(data: &[u8], bits: u16) -> Vec<i16> {
    match bits {
        8 => (data.iter()).map(|&v| (i16::from(v) - 128) << 8).collect(),
        24 => (data.as_chunks::<3>().0.iter())
            .map(|v| i16::from_le_bytes([v[1], v[2]]))
            .collect(),
        _ => (data.as_chunks::<2>().0.iter())
            .map(|&v| i16::from_le_bytes(v))
            .collect(),
    }
}

/// Where the page of an Ogg file that starts here ends, if it is whole.
fn page_end(data: &[u8], at: usize) -> Option<usize> {
    if data.get(at..at + 4) != Some(b"OggS") {
        return None;
    }
    let table = at + 27;
    let sizes = data.get(table..table + usize::from(*data.get(at + 26)?))?;
    let size: usize = sizes.iter().map(|&size| usize::from(size)).sum();
    let end = table + sizes.len() + size;
    (end <= data.len()).then_some(end)
}

/// The CRC-32 of a page, which has zeros in its place.
fn page_checksum(page: &[u8]) -> u32 {
    static TABLE: LazyLock<[u32; 256]> = LazyLock::new(|| {
        std::array::from_fn(|i| {
            (0..8).fold((i as u32) << 24, |r, _| {
                (r << 1) ^ if r >> 31 == 1 { 0x04C1_1DB7 } else { 0 }
            })
        })
    });
    let bytes = page.iter().enumerate();
    bytes.fold(0, |sum, (i, &byte)| {
        let byte = if (22..26).contains(&i) { 0 } else { byte };
        (sum << 8) ^ TABLE[usize::from((sum >> 24) as u8 ^ byte)]
    })
}

/// The file with the right checksum in every page: TOPCAT changed a page of
/// each of its files without it, which its engine does not look at.
fn with_page_checksums(data: &[u8]) -> Cow<'_, [u8]> {
    let mut data = Cow::Borrowed(data);
    let mut at = 0;
    while let Some(end) = page_end(&data, at) {
        let sum = page_checksum(&data[at..end]);
        if u32_at(&data, at + 22) != Some(sum) {
            data.to_mut()[at + 22..at + 26].copy_from_slice(&sum.to_le_bytes());
        }
        at = end;
    }
    data
}

/// From the first page and the place that the last one tells.
fn vorbis_head(data: &[u8]) -> Option<Head> {
    if detect(data) != Some(Coded::Vorbis) {
        return None;
    }
    let last = data.windows(4).rposition(|w| w == b"OggS")?;
    let place = data.get(last + 6..)?.first_chunk()?;
    // -1 in a page where nothing ends.
    let frames = usize::try_from(i64::from_le_bytes(*place)).unwrap_or(0);
    Some(Head {
        channels: (*data.get(39)?).into(),
        rate: u32_at(data, 40)?,
        frames,
        loop_start: None,
    })
}

fn hca_head(data: &[u8]) -> Result<Head, String> {
    let decoder = HcaDecoder::from_reader(Cursor::new(data)).map_err(text)?;
    let info = decoder.info();
    if info.encryption_enabled {
        return Err("an encrypted HCA sound, which needs its key".to_owned());
    }
    let block = info.samples_per_block;
    let delay = info.encoder_delay as usize;
    let frames = (info.block_count as usize)
        .saturating_mul(block)
        .saturating_sub(delay + info.encoder_padding as usize);
    let loop_start = (info.loop_start_block as usize)
        .saturating_mul(block)
        .saturating_add(info.loop_start_delay as usize)
        .saturating_sub(delay);
    Ok(Head {
        channels: u16::try_from(info.channel_count).map_err(text)?,
        rate: info.sampling_rate,
        frames,
        loop_start: info.loop_enabled.then_some(loop_start),
    })
}

fn nwa_head(data: &[u8]) -> Option<Head> {
    let channels = u16_at(data, 0)?;
    let samples = u32_at(data, 28)? as usize;
    Some(Head {
        channels,
        rate: u32_at(data, 4)?,
        frames: samples / usize::from(channels.max(1)),
        loop_start: None,
    })
}

struct Wav<'a> {
    channels: u16,
    rate: u32,
    bits: u16,
    data: &'a [u8],
}

impl<'a> Wav<'a> {
    fn read(file: &'a [u8]) -> Result<Self, String> {
        const CUT: &str = "the WAV file is cut short";
        const PCM: u16 = 1;
        const EXTENSIBLE: u16 = 0xFFFE;
        let mut rest = file.get(12..).ok_or(CUT)?;
        let mut format = None;
        loop {
            let size = u32_at(rest, 4).ok_or(CUT)? as usize;
            let body = &rest[8..];
            // Some files say that they have more than they do.
            let chunk = &body[..size.min(body.len())];
            match &rest[..4] {
                b"fmt " => format = Some(chunk),
                b"data" => {
                    let format = format.ok_or("a WAV file without its format")?;
                    let short = |at| u16_at(format, at).ok_or(CUT);
                    let kind = match short(0)? {
                        EXTENSIBLE => short(24)?,
                        kind => kind,
                    };
                    let bits = short(14)?;
                    if kind != PCM || !matches!(bits, 8 | 16 | 24) {
                        return Err(format!("a WAV file of format {kind}, {bits} bits"));
                    }
                    return Ok(Wav {
                        channels: short(2)?,
                        rate: u32_at(format, 4).ok_or(CUT)?,
                        bits,
                        data: chunk,
                    });
                }
                _ => {}
            }
            // Chunks start at even places.
            rest = body.get(size + size % 2..).ok_or(CUT)?;
        }
    }

    fn head(&self) -> Head {
        let frame = usize::from(self.channels) * usize::from(self.bits / 8);
        Head {
            channels: self.channels,
            rate: self.rate,
            frames: self.data.len() / frame.max(1),
            loop_start: None,
        }
    }

    fn samples(&self) -> Vec<i16> {
        pcm(self.data, self.bits)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn wav(channels: u16, bits: u16, data: &[u8]) -> Vec<u8> {
        let mut file = b"RIFF\0\0\0\0WAVEodd \x01\0\0\0..fmt \x10\0\0\0\x01\0".to_vec();
        file.extend(channels.to_le_bytes());
        file.extend(8000u32.to_le_bytes());
        file.extend([0; 6]);
        file.extend(bits.to_le_bytes());
        file.extend(b"data");
        file.extend((data.len() as u32).to_le_bytes());
        file.extend(data);
        file
    }

    fn samples(track: &Track) -> Vec<i16> {
        let mut all = Vec::new();
        let decoded = track.decode(&mut |some| {
            all.extend_from_slice(some);
            true
        });
        decoded.unwrap();
        all
    }

    #[test]
    fn wav_files_are_read() {
        let track = |channels, bits, data: &[u8]| {
            let file = wav(channels, bits, data);
            assert_eq!(detect(&file), Some(Coded::Wav));
            Track::new(String::new(), Coded::Wav, file)
        };
        let stereo = track(2, 16, &[1, 0, 0xFF, 0xFF, 2, 0, 3, 0]).unwrap();
        assert_eq!((stereo.head.channels, stereo.head.rate), (2, 8000));
        assert_eq!(stereo.head.frames, 2);
        assert_eq!(samples(&stereo), [1, -1, 2, 3]);
        assert_eq!(
            samples(&track(1, 8, &[0, 128, 255]).unwrap()),
            [-32768, 0, 32512]
        );
        assert_eq!(samples(&track(1, 24, &[9, 1, 2]).unwrap()), [0x201]);
        assert!(track(1, 4, &[0]).is_err());
        assert!(track(0, 16, &[0]).is_err());
    }

    #[test]
    fn damaged_sounds_are_errors() {
        let whole = wav(1, 16, &[]);
        for end in 0..whole.len() {
            let track = Track::new(String::new(), Coded::Wav, whole[..end].to_vec());
            assert!(track.is_err(), "{end}");
        }
        let mut page = b"OggS".to_vec();
        page.resize(28, 0);
        page.extend(b"\x01vorbis");
        assert_eq!(detect(&page), Some(Coded::Vorbis));
        for coded in [Coded::Vorbis, Coded::Hca, Coded::Nwa] {
            assert!(Track::new(String::new(), coded, page.clone()).is_err());
        }
        let data = Arc::new(vec![0; 4]);
        assert!(Track::part_of(String::new(), Coded::Adp4(1), data, 2..5).is_err());
    }

    #[test]
    fn page_checksums_are_repaired() {
        // The first page of a file of TOPCAT's, with the checksum it had.
        let mut page = b"OggS\0\x02".to_vec();
        page.extend([0; 8]);
        page.extend([0x31, 0x49, 0, 0, 0, 0, 0, 0, 0x8E, 0x62, 0xE6, 0x2D, 1, 30]);
        page.extend(b"\x01vorbis\0\0\0\0\x02\x44\xAC\0\0\0\0\0\0");
        page.extend([0, 0xF4, 1, 0, 0, 0, 0, 0, 0xB8, 1]);
        assert_eq!(page_end(&page, 0), Some(58));
        assert!(matches!(with_page_checksums(&page), Cow::Borrowed(_)));
        let mut wrong = [&page[..], &page[..]].concat();
        wrong[58 + 23] ^= 1;
        wrong.extend(b"OggS");
        let mut right = [&page[..], &page[..]].concat();
        right.extend(b"OggS");
        assert_eq!(with_page_checksums(&wrong)[..], right);
    }

    #[test]
    fn music_goes_back_to_its_loop() {
        // An intro of 2 bytes and a loop of 4.
        let mut file = Vec::new();
        for size in [6u32, 8, 2] {
            file.extend(size.to_le_bytes());
        }
        file.extend([0, 0]);
        file.extend(4u32.to_le_bytes());
        file.extend([0; 4]);
        let track = Track::new(String::new(), Coded::Adps(22050), file).unwrap();
        assert_eq!((track.head.frames, track.head.loop_start), (6, Some(2)));
        assert_eq!(samples(&track).len(), 12);
    }
}
