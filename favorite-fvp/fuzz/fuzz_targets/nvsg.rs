#![no_main]
use favorite_fvp::nvsg::{self, Picture};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = nvsg::Header::parse(data);
    if let Ok((picture, _)) = nvsg::decode_lenient(data) {
        // Whatever decodes must encode and decode back the same.
        let encoded = nvsg::encode(&picture).unwrap();
        assert_eq!(nvsg::decode(&encoded).unwrap(), picture);
        let png = picture.to_png_pixels();
        let back = Picture::from_png_pixels(picture.header, png).unwrap();
        if picture.header.format != nvsg::Format::Mask {
            assert_eq!(back, picture);
        }
    }
});
