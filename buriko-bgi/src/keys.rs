//! The byte generator that hides the tables of DSC and CompressedBG.

pub(crate) struct KeyGen {
    key: u32,
    /// Bits mixed into the high half: DSC takes them from its magic.
    magic: u32,
}

impl KeyGen {
    pub fn new(key: u32, magic: u32) -> Self {
        KeyGen { key, magic }
    }

    pub fn next(&mut self) -> u8 {
        let low = 20021 * (self.key & 0xffff);
        let high = (self.magic | (self.key >> 16))
            .wrapping_mul(20021)
            .wrapping_add(self.key.wrapping_mul(346))
            .wrapping_add(low >> 16)
            & 0xffff;
        self.key = ((high << 16) | (low & 0xffff)).wrapping_add(1);
        high as u8
    }
}
