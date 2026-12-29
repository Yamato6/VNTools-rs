//! `.omv` movies: a header and an index of frames, and then an Ogg Theora
//! stream as in any `.ogv` file.

use std::io::{self, Read};

/// Far more than the index of any movie.
const MAX_INDEX: u64 = 64 << 20;

/// Where the Ogg stream of a movie starts, if there is one.
pub fn ogg_start(movie: impl Read) -> io::Result<Option<u64>> {
    const MAGIC: &[u8] = b"OggS";
    let mut movie = movie.take(MAX_INDEX);
    // What was read and may hold the start of the magic, and its place.
    let (mut pending, mut place) = (Vec::new(), 0);
    let mut buffer = vec![0; 1 << 16];
    loop {
        let count = movie.read(&mut buffer)?;
        if count == 0 {
            return Ok(None);
        }
        pending.extend_from_slice(&buffer[..count]);
        if let Some(at) = pending.windows(MAGIC.len()).position(|w| w == MAGIC) {
            return Ok(Some(place + at as u64));
        }
        let done = pending.len().saturating_sub(MAGIC.len() - 1);
        pending.drain(..done);
        place += done as u64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_stream_wherever_reads_end() {
        for before in [0, 5, 65533, 65534, 65536, 70000] {
            let mut movie = vec![b'O'; before];
            movie.extend(b"OggS and more OggS");
            assert_eq!(ogg_start(&movie[..]).unwrap(), Some(before as u64));
        }
        assert_eq!(ogg_start(&b"Ogg"[..]).unwrap(), None);
        assert_eq!(ogg_start(&b""[..]).unwrap(), None);
    }
}
