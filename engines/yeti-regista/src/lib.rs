//! Reader and writer for the data of the Yeti/Regista engine, used by
//! CROSS†CHANNEL -Final Complete- (PC, a port of the Xbox 360 release):
//! its LZSS, pak containers, XTX textures and `sn.bin` scripts. The `.cpk`
//! packs that hold them are CRIWARE's, read by the `criware` crate.
//!
//! Format notes live in `FORMATS.md` next to this crate.

pub mod lzss;
pub mod pak;
pub mod script;
pub mod text;
pub mod xtx;

use criware::is_hca;

/// Whether `data` is an XTX texture (`xtx\0`).
pub fn is_xtx(data: &[u8]) -> bool {
    data.starts_with(xtx::MAGIC)
}

/// The leaves of a member named `name` (its ID, `00012`): those of its
/// pak (`00012_003`, `00012_003_001`…, see [`pak::walk`]) or the member
/// itself.
pub fn leaves<'a>(
    data: &'a [u8],
    name: &str,
) -> Result<Vec<(String, &'a [u8])>, pak::TooManyMembers> {
    if pak::is_pak(data) {
        pak::walk(data, &format!("{name}_"))
    } else {
        Ok(vec![(name.to_owned(), data)])
    }
}

/// A `.cpk` member as the game uses it, from its bytes after CRILAYLA
/// (`crilayla` tells whether the pack stored it compressed that way).
/// Members without CRILAYLA may use Yeti's LZSS instead (`sys.cpk`); their
/// header carries no mark, so they count as LZSS only when the result is a
/// pak or an XTX texture. Returns the bytes and whether they were LZSS.
pub fn unpack_member(data: Vec<u8>, crilayla: bool) -> (Vec<u8>, bool) {
    if crilayla || is_xtx(&data) || is_hca(&data) || data.len() < 5 {
        return (data, false);
    }
    let size = u32::from_le_bytes(data[..4].try_into().unwrap());
    if size == 0 || size >= 1 << 30 {
        return (data, false);
    }
    match lzss::decode(&data) {
        Ok(out) if pak::is_pak(&out) || is_xtx(&out) => (out, true),
        _ => (data, false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lzss_members_are_unpacked_only_when_they_give_a_pak_or_texture() {
        let mut texture = b"xtx\0".to_vec();
        texture.extend_from_slice(&[0; 60]);
        let packed = lzss::encode(&texture).unwrap();
        assert_eq!(
            unpack_member(packed.clone(), false),
            (texture.clone(), true)
        );
        assert_eq!(unpack_member(packed.clone(), true), (packed, false));
        assert_eq!(unpack_member(texture.clone(), false), (texture, false));
        let other = lzss::encode(b"plain bytes, not a pak").unwrap();
        assert_eq!(unpack_member(other.clone(), false), (other, false));
    }
}
