//! AVI (RIFF) files: the stream headers and where each video frame and
//! audio chunk is.
//!
//! The chunks are found by walking the `movi` lists (of the first `AVI `
//! RIFF and of any OpenDML `AVIX` that follows), so a file with a broken
//! or missing `idx1` index still plays.

use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use crate::adpcm::{AdpcmError, MsAdpcm};

#[derive(Debug, thiserror::Error)]
pub enum AviError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("not an AVI file")]
    NotAvi,
    #[error("broken AVI file: {0}")]
    Broken(&'static str),
    #[error("there is no frame {0}")]
    NoFrame(usize),
}

/// Where a chunk's data is in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chunk {
    pub offset: u64,
    pub len: u32,
}

#[derive(Debug, Clone)]
pub struct VideoStream {
    /// Codec FourCC from the format (`biCompression`), e.g. `IV50`.
    pub codec: [u8; 4],
    pub width: u32,
    pub height: u32,
    /// Frame rate as `rate / scale` frames per second.
    pub rate: u32,
    pub scale: u32,
    frames: Vec<Chunk>,
}

impl VideoStream {
    pub fn frame_count(&self) -> usize {
        self.frames.len()
    }

    pub fn fps(&self) -> f64 {
        if self.scale == 0 {
            0.0
        } else {
            f64::from(self.rate) / f64::from(self.scale)
        }
    }

    /// Duration of one frame in microseconds.
    pub fn frame_micros(&self) -> u64 {
        if self.rate == 0 {
            0
        } else {
            u64::from(self.scale) * 1_000_000 / u64::from(self.rate)
        }
    }

    pub fn frames(&self) -> &[Chunk] {
        &self.frames
    }
}

#[derive(Debug, Clone)]
pub struct AudioStream {
    /// `wFormatTag`: 1 is plain PCM, 2 Microsoft ADPCM.
    pub format: u16,
    pub channels: u16,
    pub sample_rate: u32,
    pub bits: u16,
    pub block_align: u16,
    /// The format's extension: the `cbSize` bytes after `WAVEFORMATEX`.
    pub extra: Vec<u8>,
    chunks: Vec<Chunk>,
}

/// Why a sound track cannot be turned into samples.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SoundError {
    #[error("sound format {format:#06x} with {bits} bits is not supported")]
    Unsupported { format: u16, bits: u16 },
    #[error(transparent)]
    Adpcm(#[from] AdpcmError),
}

impl AudioStream {
    pub fn chunks(&self) -> &[Chunk] {
        &self.chunks
    }

    pub fn is_pcm(&self) -> bool {
        self.format == 1
    }

    /// Turns the track's bytes (from [`Avi::read_audio`]) into interleaved
    /// 16-bit samples. Handles 16-bit PCM and Microsoft ADPCM.
    pub fn decode(&self, data: &[u8]) -> Result<Vec<i16>, SoundError> {
        match (self.format, self.bits) {
            (1, 16) => Ok(data
                .chunks_exact(2)
                .map(|b| i16::from_le_bytes([b[0], b[1]]))
                .collect()),
            (2, 4) => Ok(MsAdpcm::new(self.channels, self.block_align, &self.extra)?.decode(data)?),
            (format, bits) => Err(SoundError::Unsupported { format, bits }),
        }
    }
}

pub struct Avi<R> {
    reader: R,
    video: Option<(u32, VideoStream)>,
    audio: Option<(u32, AudioStream)>,
}

impl Avi<BufReader<File>> {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, AviError> {
        Self::new(BufReader::new(File::open(path)?))
    }
}

/// A stream header list (`strl`) as read.
enum Stream {
    Video(VideoStream),
    Audio(AudioStream),
    Other,
}

impl<R: Read + Seek> Avi<R> {
    pub fn new(mut reader: R) -> Result<Self, AviError> {
        let len = reader.seek(SeekFrom::End(0))?;
        reader.seek(SeekFrom::Start(0))?;
        let mut head = [0u8; 12];
        reader.read_exact(&mut head).map_err(|_| AviError::NotAvi)?;
        if &head[0..4] != b"RIFF" || &head[8..12] != b"AVI " {
            return Err(AviError::NotAvi);
        }
        let mut streams = Vec::new();
        let mut movi = Vec::new();
        // Every RIFF in the file: `AVI ` first, then `AVIX` extensions.
        let mut riff = 0u64;
        while riff + 12 <= len {
            reader.seek(SeekFrom::Start(riff))?;
            reader.read_exact(&mut head)?;
            if &head[0..4] != b"RIFF" {
                break;
            }
            let size = u64::from(u32_at(&head, 4));
            let end = (riff + 8 + size).min(len);
            let mut hdrl = Vec::new();
            walk(
                &mut reader,
                riff + 12,
                end,
                &mut |_, _, list, offset, size| {
                    let range = (offset + 4, offset + u64::from(size));
                    match list.as_ref() {
                        Some(b"hdrl") => hdrl.push(range),
                        Some(b"movi") => movi.push(range),
                        _ => {}
                    }
                    Ok(())
                },
            )?;
            for (start, end) in hdrl {
                let mut strl = Vec::new();
                walk(&mut reader, start, end, &mut |_, _, list, offset, size| {
                    if list == Some(*b"strl") {
                        strl.push((offset + 4, offset + u64::from(size)));
                    }
                    Ok(())
                })?;
                for (start, end) in strl {
                    streams.push(read_strl(&mut reader, start, end)?);
                }
            }
            riff = end + (end & 1);
        }

        let mut video = None;
        let mut audio = None;
        for (n, stream) in streams.into_iter().enumerate() {
            let n = n as u32;
            match stream {
                Stream::Video(v) if video.is_none() => video = Some((n, v)),
                Stream::Audio(a) if audio.is_none() => audio = Some((n, a)),
                _ => {}
            }
        }
        let mut avi = Self {
            reader,
            video,
            audio,
        };
        for (start, end) in movi {
            avi.index(start, end)?;
        }
        Ok(avi)
    }

    /// Records the chunks of a `movi` list and of the `rec ` lists inside
    /// it, in file order.
    fn index(&mut self, start: u64, end: u64) -> Result<(), AviError> {
        let mut found = Vec::new();
        walk(
            &mut self.reader,
            start,
            end,
            &mut |_, id, list, offset, size| {
                found.push((id, list, offset, size));
                Ok(())
            },
        )?;
        for (id, list, offset, size) in found {
            if list.is_some() {
                self.index(offset + 4, offset + u64::from(size))?;
                continue;
            }
            let chunk = Chunk { offset, len: size };
            let Some(stream) = stream_number(&id) else {
                continue;
            };
            // The stream number decides, not the two letters after it:
            // besides `dc`/`db`, some encoders tag Indeo frames `iv`.
            // Only `pc` (palette change) is not a frame.
            if let Some((n, video)) = self.video.as_mut()
                && *n == stream
            {
                if &id[2..4] != b"pc" {
                    video.frames.push(chunk);
                }
            } else if let Some((n, audio)) = self.audio.as_mut()
                && *n == stream
            {
                audio.chunks.push(chunk);
            }
        }
        Ok(())
    }

    pub fn video(&self) -> Option<&VideoStream> {
        self.video.as_ref().map(|(_, v)| v)
    }

    pub fn audio(&self) -> Option<&AudioStream> {
        self.audio.as_ref().map(|(_, a)| a)
    }

    /// The packet of video frame `index`. An empty packet means "repeat
    /// the previous frame".
    pub fn read_video(&mut self, index: usize) -> Result<Vec<u8>, AviError> {
        let chunk = *self
            .video()
            .and_then(|v| v.frames.get(index))
            .ok_or(AviError::NoFrame(index))?;
        self.read_chunk(chunk)
    }

    /// The whole audio track, the chunks one after another.
    pub fn read_audio(&mut self) -> Result<Vec<u8>, AviError> {
        let Some(audio) = self.audio() else {
            return Ok(Vec::new());
        };
        let chunks = audio.chunks.clone();
        let total = chunks.iter().map(|c| c.len as usize).sum();
        let mut data = Vec::with_capacity(total);
        for chunk in chunks {
            data.extend(self.read_chunk(chunk)?);
        }
        Ok(data)
    }

    pub fn read_chunk(&mut self, chunk: Chunk) -> Result<Vec<u8>, AviError> {
        self.reader.seek(SeekFrom::Start(chunk.offset))?;
        let mut data = vec![0; chunk.len as usize];
        self.reader.read_exact(&mut data)?;
        Ok(data)
    }
}

type Visit<'a, R> =
    dyn FnMut(&mut R, [u8; 4], Option<[u8; 4]>, u64, u32) -> Result<(), AviError> + 'a;

/// Calls `visit(reader, id, list type, data offset, data size)` for each
/// chunk between `start` and `end`. For a `LIST` the data offset points
/// at its type.
fn walk<R: Read + Seek>(
    reader: &mut R,
    start: u64,
    end: u64,
    visit: &mut Visit<'_, R>,
) -> Result<(), AviError> {
    let mut pos = start;
    while pos + 8 <= end {
        reader.seek(SeekFrom::Start(pos))?;
        let mut head = [0u8; 12];
        reader.read_exact(&mut head[..8])?;
        let id: [u8; 4] = head[0..4].try_into().unwrap();
        let size = u32_at(&head, 4);
        let data = pos + 8;
        if data + u64::from(size) > end {
            // A truncated last chunk: keep what fits.
            let size = (end - data) as u32;
            if id != *b"LIST" && size > 0 {
                visit(reader, id, None, data, size)?;
            }
            break;
        }
        let list = if id == *b"LIST" && size >= 4 {
            reader.read_exact(&mut head[8..12])?;
            Some(head[8..12].try_into().unwrap())
        } else {
            None
        };
        visit(reader, id, list, data, size)?;
        pos = data + u64::from(size) + u64::from(size & 1);
    }
    Ok(())
}

fn read_strl<R: Read + Seek>(reader: &mut R, start: u64, end: u64) -> Result<Stream, AviError> {
    let mut strh = None;
    let mut strf = None;
    let mut found = Vec::new();
    walk(reader, start, end, &mut |_, id, _, offset, size| {
        found.push((id, offset, size));
        Ok(())
    })?;
    for (id, offset, size) in found {
        let wanted = match &id {
            b"strh" => &mut strh,
            b"strf" => &mut strf,
            _ => continue,
        };
        reader.seek(SeekFrom::Start(offset))?;
        let mut data = vec![0; size as usize];
        reader.read_exact(&mut data)?;
        *wanted = Some(data);
    }
    let strh = strh.ok_or(AviError::Broken("stream without a header"))?;
    let strf = strf.ok_or(AviError::Broken("stream without a format"))?;
    if strh.len() < 32 {
        return Err(AviError::Broken("short stream header"));
    }
    let scale = u32_at(&strh, 20);
    let rate = u32_at(&strh, 24);
    Ok(match &strh[0..4] {
        b"vids" => {
            if strf.len() < 20 {
                return Err(AviError::Broken("short video format"));
            }
            Stream::Video(VideoStream {
                codec: strf[16..20].try_into().unwrap(),
                width: u32_at(&strf, 4),
                height: (u32_at(&strf, 8) as i32).unsigned_abs(),
                rate,
                scale,
                frames: Vec::new(),
            })
        }
        b"auds" => {
            if strf.len() < 16 {
                return Err(AviError::Broken("short audio format"));
            }
            Stream::Audio(AudioStream {
                format: u16_at(&strf, 0),
                channels: u16_at(&strf, 2),
                sample_rate: u32_at(&strf, 4),
                block_align: u16_at(&strf, 12),
                bits: u16_at(&strf, 14),
                extra: extension(&strf),
                chunks: Vec::new(),
            })
        }
        _ => Stream::Other,
    })
}

/// The bytes after a `WAVEFORMATEX`'s `cbSize` (at 16), as many as it
/// says and the chunk holds.
fn extension(strf: &[u8]) -> Vec<u8> {
    if strf.len() < 18 {
        return Vec::new();
    }
    let size = usize::from(u16_at(strf, 16));
    strf[18..strf.len().min(18 + size)].to_vec()
}

/// The stream number of a `##xx` chunk id.
fn stream_number(id: &[u8; 4]) -> Option<u32> {
    let digit = |b: u8| (b as char).to_digit(10);
    Some(digit(id[0])? * 10 + digit(id[1])?)
}

fn u32_at(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(data[at..at + 4].try_into().unwrap())
}

fn u16_at(data: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(data[at..at + 2].try_into().unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn chunk(id: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut out = id.to_vec();
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(data);
        if data.len() % 2 == 1 {
            out.push(0);
        }
        out
    }

    fn list(kind: &[u8; 4], items: &[Vec<u8>]) -> Vec<u8> {
        let mut data = kind.to_vec();
        for item in items {
            data.extend(item);
        }
        chunk(b"LIST", &data)
    }

    fn sample() -> Vec<u8> {
        let mut vstrh = vec![0u8; 56];
        vstrh[0..4].copy_from_slice(b"vids");
        vstrh[4..8].copy_from_slice(b"IV50");
        vstrh[20..24].copy_from_slice(&1u32.to_le_bytes());
        vstrh[24..28].copy_from_slice(&15u32.to_le_bytes());
        let mut vstrf = vec![0u8; 40];
        vstrf[0..4].copy_from_slice(&40u32.to_le_bytes());
        vstrf[4..8].copy_from_slice(&320u32.to_le_bytes());
        vstrf[8..12].copy_from_slice(&240u32.to_le_bytes());
        vstrf[16..20].copy_from_slice(b"IV50");
        let mut astrh = vec![0u8; 56];
        astrh[0..4].copy_from_slice(b"auds");
        let mut astrf = vec![0u8; 16];
        astrf[0..2].copy_from_slice(&1u16.to_le_bytes());
        astrf[2..4].copy_from_slice(&2u16.to_le_bytes());
        astrf[4..8].copy_from_slice(&44100u32.to_le_bytes());
        astrf[12..14].copy_from_slice(&4u16.to_le_bytes());
        astrf[14..16].copy_from_slice(&16u16.to_le_bytes());
        let hdrl = list(
            b"hdrl",
            &[
                chunk(b"avih", &[0; 56]),
                list(b"strl", &[chunk(b"strh", &vstrh), chunk(b"strf", &vstrf)]),
                list(b"strl", &[chunk(b"strh", &astrh), chunk(b"strf", &astrf)]),
            ],
        );
        let movi = list(
            b"movi",
            &[
                chunk(b"00dc", &[1, 2, 3]),
                chunk(b"01wb", &[9, 9, 9, 9]),
                list(b"rec ", &[chunk(b"00dc", &[]), chunk(b"01wb", &[8, 8])]),
                chunk(b"00dc", &[4, 5]),
            ],
        );
        let mut body = b"AVI ".to_vec();
        body.extend(hdrl);
        body.extend(movi);
        chunk(b"RIFF", &body)
    }

    #[test]
    fn reads_streams_and_frames() {
        let mut avi = Avi::new(Cursor::new(sample())).unwrap();
        let video = avi.video().unwrap();
        assert_eq!(&video.codec, b"IV50");
        assert_eq!((video.width, video.height), (320, 240));
        assert_eq!(video.fps(), 15.0);
        assert_eq!(video.frame_count(), 3);
        let audio = avi.audio().unwrap();
        assert!(audio.is_pcm());
        assert_eq!(
            (audio.channels, audio.sample_rate, audio.bits),
            (2, 44100, 16)
        );
        assert_eq!(avi.read_video(0).unwrap(), [1, 2, 3]);
        // The `rec ` list's frame comes in file order: an empty packet.
        assert!(avi.read_video(1).unwrap().is_empty());
        assert_eq!(avi.read_video(2).unwrap(), [4, 5]);
        assert!(matches!(avi.read_video(3), Err(AviError::NoFrame(3))));
        assert_eq!(avi.read_audio().unwrap(), [9, 9, 9, 9, 8, 8]);
    }

    #[test]
    fn takes_frames_by_stream_number() {
        // マジカル★ユニティー tags its Indeo frames `00iv`.
        let movi = list(
            b"movi",
            &[
                chunk(b"00iv", &[1]),
                chunk(b"00pc", &[0; 4]),
                chunk(b"01wb", &[7]),
                chunk(b"ix00", &[0; 8]),
                chunk(b"00iv", &[2]),
            ],
        );
        let mut file = sample();
        let at = file.windows(4).position(|w| w == b"movi").unwrap() - 8;
        file.truncate(at);
        file.extend(movi);
        let size = (file.len() - 8) as u32;
        file[4..8].copy_from_slice(&size.to_le_bytes());
        let mut avi = Avi::new(Cursor::new(file)).unwrap();
        assert_eq!(avi.video().unwrap().frame_count(), 2);
        assert_eq!(avi.read_video(1).unwrap(), [2]);
        assert_eq!(avi.read_audio().unwrap(), [7]);
    }

    #[test]
    fn rejects_other_files() {
        assert!(matches!(
            Avi::new(Cursor::new(b"RIFF\x04\0\0\0WAVE".to_vec())),
            Err(AviError::NotAvi)
        ));
    }
}
