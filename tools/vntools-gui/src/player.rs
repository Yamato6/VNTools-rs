//! Plays a sound while it is decoded, in threads of their own.

use std::num::NonZero;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use rodio::cpal::ErrorKind;
use rodio::{DeviceSinkBuilder, MixerDeviceSink, Source};

use crate::browse::{Head, Track};

/// Columns of the drawing of a sound.
pub const PEAKS: usize = 600;
/// Samples that are decoded at most: over 40 minutes of music.
const MAX_SAMPLES: usize = 1 << 28;
/// Reserved before the size is certain.
const MAX_RESERVED: usize = 1 << 25;
/// Moments that the sound card's thread takes at a time.
const BLOCK: usize = 256;

#[derive(Default)]
struct Decoded {
    samples: Vec<i16>,
    /// The lowest and the highest sample of each part.
    peaks: Vec<(i16, i16)>,
    is_done: bool,
    error: Option<String>,
}

/// A sound being decoded and played.
pub struct Tape {
    pub head: Head,
    decoded: Mutex<Decoded>,
    /// In moments, from the start.
    position: AtomicUsize,
    is_playing: AtomicBool,
    is_looping: AtomicBool,
    /// Out of 100.
    volume: AtomicUsize,
}

impl Tape {
    fn new(head: Head) -> Self {
        Tape {
            head,
            decoded: Mutex::default(),
            position: AtomicUsize::new(0),
            is_playing: AtomicBool::new(false),
            is_looping: AtomicBool::new(false),
            volume: AtomicUsize::new(0),
        }
    }

    fn decoded(&self) -> MutexGuard<'_, Decoded> {
        self.decoded.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn channels(&self) -> usize {
        self.head.channels.into()
    }

    /// Decodes a track, until nothing else has the tape.
    fn decode(self: Arc<Self>, track: &Track) {
        let total = self.head.frames.saturating_mul(self.channels());
        self.decoded()
            .samples
            .reserve(total.min(MAX_SAMPLES).min(MAX_RESERVED));
        let mut push = |samples: &[i16]| {
            self.push(samples, total);
            let is_wanted = Arc::strong_count(&self) > 1;
            is_wanted && self.decoded().samples.len() < MAX_SAMPLES
        };
        let result = catch_unwind(AssertUnwindSafe(|| track.decode(&mut push)))
            .unwrap_or_else(|_| Err("the decoder failed on this sound".to_owned()));
        let mut decoded = self.decoded();
        decoded.error = result.err();
        if total == 0 {
            // Now that its length is known.
            decoded.peaks = Vec::new();
            let samples = std::mem::take(&mut decoded.samples);
            let total = samples.len();
            drop(decoded);
            self.push(&samples, total);
            decoded = self.decoded();
        }
        decoded.is_done = true;
    }

    /// Adds samples, `total` being those of the whole sound if it is known.
    fn push(&self, samples: &[i16], total: usize) {
        // Not much at a time, for the sound card's thread not to wait.
        for some in samples.chunks(1 << 16) {
            let mut decoded = self.decoded();
            let Decoded {
                samples: all,
                peaks,
                ..
            } = &mut *decoded;
            if total > 0 {
                let part = total.div_ceil(PEAKS);
                for (i, &sample) in some.iter().enumerate() {
                    let at = ((all.len() + i) / part).min(PEAKS - 1);
                    if peaks.len() <= at {
                        peaks.resize(at + 1, (0, 0));
                    }
                    let (low, high) = &mut peaks[at];
                    (*low, *high) = (sample.min(*low), sample.max(*high));
                }
            }
            all.extend_from_slice(some);
        }
    }

    /// The next samples to hear, silence if there are none.
    fn fill(&self, out: &mut [f32]) {
        out.fill(0.0);
        if !self.is_playing.load(Relaxed) {
            return;
        }
        // As it is heard: half the volume is a quarter of the size.
        let volume = self.volume.load(Relaxed) as f32 / 100.0;
        let scale = volume * volume / 32768.0;
        let channels = self.channels();
        let start = self.position.load(Relaxed);
        let mut position = start;
        let decoded = self.decoded();
        let frames = decoded.samples.len() / channels;
        let loop_start = self.head.loop_start.unwrap_or(0);
        let mut done = 0;
        while done < out.len() {
            if position >= frames {
                if !decoded.is_done {
                    // It is decoded slower than it is heard, or far behind.
                    break;
                }
                if !self.is_looping.load(Relaxed) || frames == 0 {
                    self.is_playing.store(false, Relaxed);
                    position = 0;
                    break;
                }
                position = if loop_start < frames { loop_start } else { 0 };
            }
            let samples = &decoded.samples[position * channels..frames * channels];
            let count = samples.len().min(out.len() - done);
            for (out, &sample) in out[done..].iter_mut().zip(samples) {
                *out = f32::from(sample) * scale;
            }
            done += count;
            position += count / channels;
        }
        // Unless it was moved meanwhile.
        let _ = (self.position).compare_exchange(start, position, Relaxed, Relaxed);
    }
}

/// What the sound card's thread reads from.
struct Reader {
    /// Gone when the window has another sound.
    tape: std::sync::Weak<Tape>,
    channels: NonZero<u16>,
    rate: NonZero<u32>,
    block: Vec<f32>,
    at: usize,
}

impl Iterator for Reader {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.at == self.block.len() {
            self.tape.upgrade()?.fill(&mut self.block);
            self.at = 0;
        }
        self.at += 1;
        Some(self.block[self.at - 1])
    }
}

impl Source for Reader {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> NonZero<u16> {
        self.channels
    }

    fn sample_rate(&self) -> NonZero<u32> {
        self.rate
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

/// The sound card.
struct Output {
    sink: MixerDeviceSink,
    is_lost: Arc<AtomicBool>,
}

impl Output {
    fn open() -> Result<Self, String> {
        let is_lost = Arc::new(AtomicBool::new(false));
        let lost = is_lost.clone();
        let on_error = move |e: rodio::cpal::Error| {
            let is_harmless = matches!(
                e.kind(),
                ErrorKind::DeviceChanged | ErrorKind::RealtimeDenied | ErrorKind::Xrun
            );
            if !is_harmless {
                lost.store(true, Relaxed);
            }
        };
        let sink = DeviceSinkBuilder::from_default_device().and_then(|builder| {
            builder
                .with_error_callback(on_error)
                .open_sink_or_fallback()
        });
        let mut sink = sink.map_err(|e| e.to_string())?;
        sink.log_on_drop(false);
        Ok(Output { sink, is_lost })
    }
}

/// How a sound is.
pub struct State {
    pub is_playing: bool,
    /// Moments from the start, and all of them; as many as are decoded if the
    /// sound does not say.
    pub position: usize,
    pub frames: usize,
    pub is_done: bool,
    pub peaks: Vec<(i16, i16)>,
    /// How much of the sound each of them is, from 0 to 1.
    pub part: f32,
    pub error: Option<String>,
}

/// The sound of the preview.
pub struct Player {
    output: Option<Output>,
    tape: Option<Arc<Tape>>,
    /// The tape is already heard through the output.
    is_connected: bool,
    pub is_looping: bool,
    /// Out of 100.
    pub volume: u8,
    /// Of the sound card.
    pub error: Option<String>,
}

impl Player {
    pub fn new(volume: u8) -> Self {
        Player {
            output: None,
            tape: None,
            is_connected: false,
            is_looping: false,
            volume,
            error: None,
        }
    }

    /// Takes the place of the sound before, which ends.
    pub fn load(&mut self, track: &Track) {
        let tape = Arc::new(Tape::new(track.head));
        let (decoding, track) = (tape.clone(), track.clone());
        thread::spawn(move || decoding.decode(&track));
        self.tape = Some(tape);
        self.is_connected = false;
        self.update();
    }

    pub fn clear(&mut self) {
        self.tape = None;
        self.error = None;
    }

    /// Tells the tape how it has to sound.
    pub fn update(&self) {
        if let Some(tape) = &self.tape {
            tape.is_looping.store(self.is_looping, Relaxed);
            tape.volume.store(self.volume.into(), Relaxed);
        }
    }

    pub fn is_playing(&self) -> bool {
        (self.tape.as_ref()).is_some_and(|tape| tape.is_playing.load(Relaxed))
    }

    pub fn play(&mut self) {
        let Some(tape) = &self.tape else {
            return;
        };
        let is_lost = |output: &Output| output.is_lost.load(Relaxed);
        if self.output.as_ref().is_none_or(is_lost) {
            self.output = None;
            self.is_connected = false;
            match Output::open() {
                Ok(output) => (self.output, self.error) = (Some(output), None),
                Err(e) => self.error = Some(e),
            }
        }
        let Some(output) = &self.output else {
            return;
        };
        if !self.is_connected
            && let Some(channels) = NonZero::new(tape.head.channels)
            && let Some(rate) = NonZero::new(tape.head.rate)
        {
            output.sink.mixer().add(Reader {
                tape: Arc::downgrade(tape),
                channels,
                rate,
                block: vec![0.0; BLOCK * tape.channels()],
                at: BLOCK * tape.channels(),
            });
            self.is_connected = true;
        }
        tape.is_playing.store(true, Relaxed);
    }

    pub fn toggle(&mut self) {
        // A sound card that was taken away does not end what it played.
        let is_lost = (self.output.as_ref()).is_some_and(|o| o.is_lost.load(Relaxed));
        if self.is_playing() && !is_lost {
            if let Some(tape) = &self.tape {
                tape.is_playing.store(false, Relaxed);
            }
        } else {
            self.play();
        }
    }

    pub fn seek(&self, position: usize) {
        if let Some(tape) = &self.tape {
            tape.position.store(position, Relaxed);
        }
    }

    pub fn state(&self) -> Option<State> {
        let tape = self.tape.as_ref()?;
        let decoded = tape.decoded();
        let known = decoded.samples.len() / tape.channels();
        let is_exact = decoded.is_done || tape.head.frames == 0;
        let frames = if is_exact { known } else { tape.head.frames };
        let total = match tape.head.frames {
            0 => decoded.samples.len(),
            frames => frames.saturating_mul(tape.channels()),
        };
        Some(State {
            part: total.div_ceil(PEAKS) as f32 / total.max(1) as f32,
            is_playing: tape.is_playing.load(Relaxed),
            position: tape.position.load(Relaxed).min(frames),
            frames,
            is_done: decoded.is_done,
            peaks: decoded.peaks.clone(),
            error: decoded.error.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One channel, with `samples` decoded.
    fn tape(samples: &[i16], loop_start: Option<usize>) -> Tape {
        let tape = Tape::new(Head {
            channels: 1,
            rate: 8000,
            frames: samples.len(),
            loop_start,
        });
        tape.push(samples, samples.len());
        tape.volume.store(100, Relaxed);
        tape.is_playing.store(true, Relaxed);
        tape
    }

    fn heard(tape: &Tape, count: usize) -> Vec<i16> {
        let mut out = vec![1.0; count];
        tape.fill(&mut out);
        out.iter().map(|v| (v * 32768.0) as i16).collect()
    }

    #[test]
    fn a_sound_ends_and_can_be_heard_again() {
        let tape = tape(&[1, 2, 3], None);
        assert_eq!(heard(&tape, 2), [1, 2]);
        // It waits for the rest while it is decoded.
        assert_eq!(heard(&tape, 2), [3, 0]);
        assert_eq!(heard(&tape, 2), [0, 0]);
        assert!(tape.is_playing.load(Relaxed));
        tape.push(&[4], 4);
        tape.decoded().is_done = true;
        assert_eq!(heard(&tape, 2), [4, 0]);
        assert!(!tape.is_playing.load(Relaxed));
        assert_eq!(heard(&tape, 2), [0, 0]);
        tape.is_playing.store(true, Relaxed);
        assert_eq!(heard(&tape, 2), [1, 2]);
    }

    #[test]
    fn a_loop_goes_back_to_its_start() {
        let tape = tape(&[1, 2, 3], Some(1));
        tape.decoded().is_done = true;
        tape.is_looping.store(true, Relaxed);
        assert_eq!(heard(&tape, 8), [1, 2, 3, 2, 3, 2, 3, 2]);
        tape.position.store(0, Relaxed);
        assert_eq!(heard(&tape, 1), [1]);
        // One without samples does not go round for ever.
        let empty = super::tests::tape(&[], None);
        empty.decoded().is_done = true;
        empty.is_looping.store(true, Relaxed);
        assert_eq!(heard(&empty, 2), [0, 0]);
    }

    #[test]
    fn a_sound_is_drawn_whole() {
        let samples: Vec<i16> = (0..PEAKS as i16 * 2).map(|i| i - 5).collect();
        let tape = tape(&samples, None);
        let decoded = tape.decoded();
        assert_eq!(decoded.peaks.len(), PEAKS);
        assert_eq!(decoded.peaks[0], (-5, 0));
        assert_eq!(decoded.peaks[PEAKS - 1], (0, PEAKS as i16 * 2 - 6));
    }

    #[test]
    fn a_track_is_decoded_beside() {
        let file = crate::browse::wav_file(1, 16, &[1, 0, 2, 0]);
        let coded = crate::browse::Coded::Wav;
        let track = Track::new(String::new(), coded, file).unwrap();
        let mut player = Player::new(50);
        player.load(&track);
        while !player.state().unwrap().is_done {
            thread::yield_now();
        }
        let state = player.state().unwrap();
        assert_eq!((state.frames, state.error), (2, None));
        // Two parts, each half of it.
        assert_eq!((&state.peaks[..], state.part), (&[(0, 1), (0, 2)][..], 0.5));
        player.seek(9);
        assert_eq!(player.state().unwrap().position, 2);
        player.clear();
        assert!(player.state().is_none() && !player.is_playing());
    }
}
