//! `.SMFD` music: a compact MIDI event stream the engine feeds to
//! `midiStream*` (`GCMidi`, play at `0x4159f0`).
//!
//! Confirmed in `MAIN.EXE` (`GCMidi_Play` `0x4159f0`, buffer filler
//! `GCMidi_FillBuffer` `0x415ed0`, called from the `MOM_DONE` callback
//! `GCMidi_OnBufferDone` `0x415e50`):
//!
//! ```text
//! u16  division (MIDIPROP_TIMEDIV; 480 in every file); initial tempo
//!      500 000 µs per quarter note (MIDIPROP_TEMPO)
//! events:
//!   delta   1 byte 0nnnnnnn, or 2 bytes 1nnnnnnn nnnnnnnn (big-endian, 15 bits)
//!   status  always present (no running status)
//!   80-BF   channel message, 2 data bytes
//!   C0-DF   channel message, 1 data byte
//!   E0-EF   channel message, 2 data bytes
//!   F0      nothing; its delta is added to the next event's (never used)
//!   F1      tempo: 1 high byte, then a little-endian u16 (MEVT_TEMPO)
//!   F2-FF   end of the track: with looping, play again from the first
//!           event (the end's delta is dropped); else stop
//! ```
//!
//! On every start (not on loops) the engine sends GM System On
//! (`F0 7E 7F 09 01 F7`) before the first event. Volume and fades go
//! through `midiOutSetVolume` (`GCMidi_StartFade` `0x415cf0`).

use thiserror::Error;

/// Errors produced while reading a `.SMFD` file.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SmfdError {
    #[error("music data ended early at {0:#x}")]
    Truncated(usize),
    #[error("unexpected byte {byte:#04x} where a status byte belongs at {at:#x}")]
    BadStatus { byte: u8, at: usize },
}

/// GM System On, sent by the engine before the first event of a song.
pub const GM_SYSTEM_ON: [u8; 6] = [0xF0, 0x7E, 0x7F, 0x09, 0x01, 0xF7];

/// One event of the stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// A channel message (status `0x80..=0xEF`) with its data bytes; `data[1]`
    /// is unused for program change and channel pressure.
    Channel { status: u8, data: [u8; 2] },
    /// Tempo change in µs per quarter note.
    Tempo(u32),
}

/// An event and the ticks since the previous one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimedEvent {
    pub delta: u32,
    pub event: Event,
}

/// A parsed `.SMFD` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Smfd {
    /// Ticks per quarter note.
    pub division: u16,
    pub events: Vec<TimedEvent>,
    /// Ticks between the last event and the end marker.
    pub end_delta: u32,
    /// Offset just past the end marker; the rest is sector padding.
    pub end: usize,
}

/// Number of data bytes after a channel status byte.
fn data_len(status: u8) -> usize {
    match status & 0xF0 {
        0xC0 | 0xD0 => 1,
        _ => 2,
    }
}

impl Smfd {
    /// Parses a `.SMFD` file up to its end marker.
    pub fn parse(data: &[u8]) -> Result<Self, SmfdError> {
        let byte = |at: usize| data.get(at).copied().ok_or(SmfdError::Truncated(at));
        let division = u16::from_le_bytes([byte(0)?, byte(1)?]);
        let mut pos = 2;
        let mut events = Vec::new();
        // Ticks carried over from `F0` events.
        let mut carry = 0u32;
        loop {
            let first = byte(pos)?;
            pos += 1;
            let delta = if first < 0x80 {
                u32::from(first)
            } else {
                let lo = byte(pos)?;
                pos += 1;
                u32::from(first & 0x7F) << 8 | u32::from(lo)
            }
            .wrapping_add(std::mem::take(&mut carry));
            let status = byte(pos)?;
            let at = pos;
            pos += 1;
            let event = match status {
                0x80..=0xEF => {
                    let mut data = [0u8; 2];
                    for slot in data.iter_mut().take(data_len(status)) {
                        *slot = byte(pos)?;
                        pos += 1;
                    }
                    Event::Channel { status, data }
                }
                0xF0 => {
                    carry = delta;
                    continue;
                }
                0xF1 => {
                    let high = u32::from(byte(pos)?);
                    let low = u32::from(u16::from_le_bytes([byte(pos + 1)?, byte(pos + 2)?]));
                    pos += 3;
                    Event::Tempo(high << 16 | low)
                }
                0xF2..=0xFF => {
                    return Ok(Self {
                        division,
                        events,
                        end_delta: delta,
                        end: pos,
                    });
                }
                _ => return Err(SmfdError::BadStatus { byte: status, at }),
            };
            events.push(TimedEvent { delta, event });
        }
    }

    /// Converts the stream to a Standard MIDI File (format 0, one track).
    pub fn to_smf(&self) -> Vec<u8> {
        fn vlq(out: &mut Vec<u8>, mut value: u32) {
            let mut bytes = [0u8; 5];
            let mut n = 0;
            loop {
                bytes[n] = (value & 0x7F) as u8;
                n += 1;
                value >>= 7;
                if value == 0 {
                    break;
                }
            }
            for i in (0..n).rev() {
                out.push(bytes[i] | if i > 0 { 0x80 } else { 0 });
            }
        }

        let mut track = Vec::new();
        for timed in &self.events {
            vlq(&mut track, timed.delta);
            match timed.event {
                Event::Channel { status, data } => {
                    track.push(status);
                    track.extend_from_slice(&data[..data_len(status)]);
                }
                Event::Tempo(us) => {
                    track.extend_from_slice(&[0xFF, 0x51, 0x03]);
                    track.extend_from_slice(&us.to_be_bytes()[1..]);
                }
            }
        }
        vlq(&mut track, self.end_delta);
        track.extend_from_slice(&[0xFF, 0x2F, 0x00]);

        let mut out = Vec::with_capacity(track.len() + 22);
        out.extend_from_slice(b"MThd");
        out.extend_from_slice(&6u32.to_be_bytes());
        out.extend_from_slice(&0u16.to_be_bytes());
        out.extend_from_slice(&1u16.to_be_bytes());
        out.extend_from_slice(&self.division.to_be_bytes());
        out.extend_from_slice(b"MTrk");
        out.extend_from_slice(&(track.len() as u32).to_be_bytes());
        out.extend_from_slice(&track);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &[u8] = &[
        0xE0, 0x01, // division 480
        0x00, 0xF1, 0x06, 0xC8, 0x11, // tempo 0x0611C8: high byte, then u16 LE
        0x00, 0xC0, 0x03, // program change
        0x81, 0x79, 0x90, 0x3C, 0x64, // delta 0x179, note on
        0x10, 0xFF, // end after 16 ticks
        0xAB, 0xCD, // padding
    ];

    #[test]
    fn long_runs_of_f0_do_not_overflow() {
        let mut data = vec![0xE0, 0x01];
        for _ in 0..140_000 {
            data.extend_from_slice(&[0xFF, 0xFF, 0xF0]);
        }
        data.extend_from_slice(&[0x00, 0xFF]);
        let smfd = Smfd::parse(&data).unwrap();
        assert!(smfd.events.is_empty());
        assert_eq!(smfd.end_delta, 140_000u32.wrapping_mul(0x7FFF));
    }

    #[test]
    fn parses_events() {
        let smfd = Smfd::parse(SAMPLE).unwrap();
        assert_eq!(smfd.division, 480);
        assert_eq!(smfd.end_delta, 16);
        assert_eq!(smfd.end, SAMPLE.len() - 2);
        assert_eq!(
            smfd.events,
            vec![
                TimedEvent {
                    delta: 0,
                    event: Event::Tempo(0x0611C8)
                },
                TimedEvent {
                    delta: 0,
                    event: Event::Channel {
                        status: 0xC0,
                        data: [3, 0]
                    }
                },
                TimedEvent {
                    delta: 0x179,
                    event: Event::Channel {
                        status: 0x90,
                        data: [0x3C, 0x64]
                    }
                },
            ]
        );
    }

    #[test]
    fn writes_standard_midi() {
        let smf = Smfd::parse(SAMPLE).unwrap().to_smf();
        assert_eq!(&smf[..4], b"MThd");
        assert_eq!(&smf[12..14], &[0x01, 0xE0]);
        let track = &smf[22..];
        assert_eq!(
            track,
            &[
                0x00, 0xFF, 0x51, 0x03, 0x06, 0x11, 0xC8, //
                0x00, 0xC0, 0x03, //
                0x82, 0x79, 0x90, 0x3C, 0x64, //
                0x10, 0xFF, 0x2F, 0x00,
            ]
        );
    }

    #[test]
    fn f0_carries_its_delta_and_any_f2_to_ff_ends() {
        let smfd = Smfd::parse(&[0xE0, 0x01, 0x05, 0xF0, 0x03, 0xC0, 0x01, 0x07, 0xF7]).unwrap();
        assert_eq!(
            smfd.events,
            vec![TimedEvent {
                delta: 8,
                event: Event::Channel {
                    status: 0xC0,
                    data: [1, 0]
                }
            }]
        );
        assert_eq!(smfd.end_delta, 7);
    }

    #[test]
    fn rejects_bad_streams() {
        assert_eq!(Smfd::parse(&[0xE0]), Err(SmfdError::Truncated(1)));
        assert!(matches!(
            Smfd::parse(&[0xE0, 0x01, 0x00, 0x40]),
            Err(SmfdError::BadStatus { byte: 0x40, .. })
        ));
        assert_eq!(
            Smfd::parse(&[0xE0, 0x01, 0x00, 0x90, 0x3C]),
            Err(SmfdError::Truncated(5))
        );
    }
}
