//! MPEG-1 program stream (ISO 11172-1): packs of packets, each packet a
//! piece of one elementary stream.

use std::collections::BTreeMap;
use thiserror::Error;

/// Errors produced while walking a program stream.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum DemuxError {
    #[error("no start code at byte {0:#x}")]
    NoStartCode(usize),
    #[error("not an MPEG-1 pack header at byte {0:#x}")]
    NotMpeg1(usize),
    #[error("packet at byte {0:#x} runs past the end")]
    Truncated(usize),
}

/// One packet of an elementary stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Packet<'a> {
    /// Stream id: `0xC0`–`0xDF` audio, `0xE0`–`0xEF` video, others private
    /// or padding.
    pub stream: u8,
    /// Presentation and decoding time stamps, in 90 kHz ticks.
    pub pts: Option<u64>,
    pub dts: Option<u64>,
    pub payload: &'a [u8],
    /// Offset of the packet's start code in the file.
    pub offset: usize,
}

/// What [`units`] yields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit<'a> {
    /// A pack header: system clock reference (90 kHz) and mux rate in
    /// bytes per second.
    Pack {
        scr: u64,
        mux_rate: u32,
    },
    /// The system header (`00 00 01 BB`), skipped.
    SystemHeader,
    Packet(Packet<'a>),
    /// `00 00 01 B9`.
    End,
}

fn timestamp(b: &[u8]) -> u64 {
    ((u64::from(b[0]) >> 1 & 7) << 30)
        | (u64::from(b[1]) << 22)
        | ((u64::from(b[2]) >> 1) << 15)
        | (u64::from(b[3]) << 7)
        | (u64::from(b[4]) >> 1)
}

/// Walks a program stream from its first byte. Stops after the end code.
pub fn units(data: &[u8]) -> impl Iterator<Item = Result<Unit<'_>, DemuxError>> + '_ {
    let mut at = 0;
    let mut done = false;
    std::iter::from_fn(move || {
        if done || at + 4 > data.len() {
            return None;
        }
        let result = next_unit(data, &mut at);
        if matches!(result, Err(_) | Ok(Unit::End)) {
            done = true;
        }
        Some(result)
    })
}

fn next_unit<'a>(data: &'a [u8], at: &mut usize) -> Result<Unit<'a>, DemuxError> {
    let start = *at;
    if data[start..start + 3] != [0, 0, 1] {
        return Err(DemuxError::NoStartCode(start));
    }
    let code = data[start + 3];
    match code {
        0xB9 => {
            *at += 4;
            Ok(Unit::End)
        }
        0xBA => {
            let h = data
                .get(start + 4..start + 12)
                .ok_or(DemuxError::Truncated(start))?;
            if h[0] >> 4 != 2 {
                return Err(DemuxError::NotMpeg1(start));
            }
            let scr = timestamp(&h[..5]);
            let mux_rate =
                ((u32::from(h[5]) & 0x7F) << 15) | (u32::from(h[6]) << 7) | (u32::from(h[7]) >> 1);
            *at += 12;
            Ok(Unit::Pack {
                scr,
                mux_rate: mux_rate * 50,
            })
        }
        _ => {
            let len = data
                .get(start + 4..start + 6)
                .ok_or(DemuxError::Truncated(start))?;
            let len = u16::from_be_bytes([len[0], len[1]]) as usize;
            let body = data
                .get(start + 6..start + 6 + len)
                .ok_or(DemuxError::Truncated(start))?;
            *at += 6 + len;
            if code == 0xBB {
                return Ok(Unit::SystemHeader);
            }
            // Padding and private stream 2 have no packet header fields.
            if code == 0xBE || code == 0xBF || code < 0xBC {
                return Ok(Unit::Packet(Packet {
                    stream: code,
                    pts: None,
                    dts: None,
                    payload: body,
                    offset: start,
                }));
            }
            let mut p = 0;
            while p < body.len() && body[p] == 0xFF && p < 16 {
                p += 1;
            }
            if body.get(p).is_some_and(|b| b >> 6 == 1) {
                p += 2; // STD buffer scale and size
            }
            let (mut pts, mut dts) = (None, None);
            match body.get(p).map(|b| b >> 4) {
                Some(2) => {
                    pts = body.get(p..p + 5).map(timestamp);
                    p += 5;
                }
                Some(3) => {
                    pts = body.get(p..p + 5).map(timestamp);
                    dts = body.get(p + 5..p + 10).map(timestamp);
                    p += 10;
                }
                _ => p += 1, // 0x0F: no time stamps
            }
            Ok(Unit::Packet(Packet {
                stream: code,
                pts,
                dts,
                payload: body.get(p..).unwrap_or(&[]),
                offset: start,
            }))
        }
    }
}

/// Every audio and video stream's bytes, joined in file order.
pub fn elementary_streams(data: &[u8]) -> Result<BTreeMap<u8, Vec<u8>>, DemuxError> {
    let mut streams: BTreeMap<u8, Vec<u8>> = BTreeMap::new();
    for unit in units(data) {
        if let Unit::Packet(p) = unit? {
            if (0xC0..0xF0).contains(&p.stream) {
                streams
                    .entry(p.stream)
                    .or_default()
                    .extend_from_slice(p.payload);
            }
        }
    }
    Ok(streams)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_packs_and_packets() {
        let mut s = vec![0, 0, 1, 0xBA, 0x21, 0, 1, 0, 1, 0x80, 0x28, 0x69];
        let body = [0x21, 0, 1, 0, 1, 0xAA, 0xBB];
        s.extend_from_slice(&[0, 0, 1, 0xE0, 0, body.len() as u8]);
        s.extend_from_slice(&body);
        s.extend_from_slice(&[0, 0, 1, 0xB9]);
        let units: Vec<_> = units(&s).collect::<Result<_, _>>().unwrap();
        assert_eq!(units.len(), 3);
        assert!(matches!(units[0], Unit::Pack { scr: 0, .. }));
        let Unit::Packet(p) = units[1] else {
            panic!("{:?}", units[1])
        };
        assert_eq!(
            (p.stream, p.pts, p.payload),
            (0xE0, Some(0), &[0xAA, 0xBB][..])
        );
        assert_eq!(units[2], Unit::End);
    }

    #[test]
    fn damaged_streams_give_errors() {
        assert_eq!(
            units(&[1, 2, 3, 4]).next(),
            Some(Err(DemuxError::NoStartCode(0)))
        );
        assert_eq!(
            units(&[0, 0, 1, 0xE0, 0, 9]).next(),
            Some(Err(DemuxError::Truncated(0)))
        );
    }
}
