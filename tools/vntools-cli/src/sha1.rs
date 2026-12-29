//! SHA-1 (FIPS 180-4), only to name file contents the way the Python
//! VNTools record them (`_images.json`); not for anything secret.

/// The SHA-1 digest of `data` as 40 lower-case hex digits.
pub(crate) fn hex_digest(data: &[u8]) -> String {
    let mut sha1 = Sha1::new();
    sha1.update(data);
    sha1.hex_digest()
}

/// A digest computed piece by piece, for large files.
pub(crate) struct Sha1 {
    state: [u32; 5],
    /// The bytes after the last whole block.
    pending: Vec<u8>,
    len: u64,
}

impl Sha1 {
    pub(crate) fn new() -> Self {
        Sha1 {
            state: [
                0x6745_2301,
                0xEFCD_AB89,
                0x98BA_DCFE,
                0x1032_5476,
                0xC3D2_E1F0,
            ],
            pending: Vec::new(),
            len: 0,
        }
    }

    pub(crate) fn update(&mut self, mut data: &[u8]) {
        self.len += data.len() as u64;
        if !self.pending.is_empty() {
            let (start, rest) = data.split_at(data.len().min(64 - self.pending.len()));
            self.pending.extend_from_slice(start);
            data = rest;
            if self.pending.len() < 64 {
                return;
            }
            let block = std::mem::take(&mut self.pending);
            self.block(&block);
        }
        let blocks = data.chunks_exact(64);
        self.pending.extend_from_slice(blocks.remainder());
        for block in blocks {
            self.block(block);
        }
    }

    pub(crate) fn hex_digest(mut self) -> String {
        let bits = self.len * 8;
        let mut end = vec![0x80];
        while (self.pending.len() + end.len()) % 64 != 56 {
            end.push(0);
        }
        end.extend_from_slice(&bits.to_be_bytes());
        self.update(&end);
        self.state
            .iter()
            .map(|word| format!("{word:08x}"))
            .collect()
    }

    fn block(&mut self, block: &[u8]) {
        let mut w = [0u32; 80];
        for (i, word) in block.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes(word.try_into().unwrap());
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = self.state;
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..20 => ((b & c) | (!b & d), 0x5A82_7999),
                20..40 => (b ^ c ^ d, 0x6ED9_EBA1),
                40..60 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                _ => (b ^ c ^ d, 0xCA62_C1D6),
            };
            let t = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            (e, d, c, b, a) = (d, c, b.rotate_left(30), a, t);
        }
        for (x, y) in self.state.iter_mut().zip([a, b, c, d, e]) {
            *x = x.wrapping_add(y);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Sha1, hex_digest};

    #[test]
    fn standard_vectors() {
        assert_eq!(hex_digest(b""), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        assert_eq!(
            hex_digest(b"abc"),
            "a9993e364706816aba3e25717850c26c9cd0d89d"
        );
        assert_eq!(
            hex_digest(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "84983e441c3bd26ebaae4aa1f95129e5e54670f1"
        );
        assert_eq!(
            hex_digest(&vec![b'a'; 1_000_000]),
            "34aa973cd4c4daa4f61eeb2bdbad27316534016f"
        );
    }

    #[test]
    fn pieces_give_the_same_digest() {
        let data: Vec<u8> = (0..1000u32).map(|i| (i * 7) as u8).collect();
        for size in [1, 63, 64, 65, 200] {
            let mut sha1 = Sha1::new();
            data.chunks(size).for_each(|piece| sha1.update(piece));
            assert_eq!(sha1.hex_digest(), hex_digest(&data), "{size}");
        }
    }
}
