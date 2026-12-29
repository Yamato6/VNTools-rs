//! Zlib streams of known size.

use std::io::{Read, Write};

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;

/// Inflates a stream that must give `size` bytes, at most `limit`. The error
/// says what is wrong.
pub(crate) fn inflate(packed: &[u8], size: u32, limit: usize) -> Result<Vec<u8>, &'static str> {
    let size = size as usize;
    if size > limit {
        return Err("a stream is too large");
    }
    let mut out = Vec::new();
    ZlibDecoder::new(packed)
        .take(size as u64 + 1)
        .read_to_end(&mut out)
        .map_err(|_| "a stream does not inflate")?;
    if out.len() != size {
        return Err("a stream has the wrong size");
    }
    Ok(out)
}

pub(crate) fn deflate(data: &[u8]) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::best());
    encoder
        .write_all(data)
        .and_then(|()| encoder.finish())
        .expect("writing to memory does not fail")
}
