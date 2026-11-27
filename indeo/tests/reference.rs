//! Compares decoded frames with raw frames from another decoder, pixel
//! for pixel.
//!
//! `IV5_MOVIE` is an Indeo 5 AVI and `IV5_REF` the same movie as raw YUV
//! 4:1:0 frames, for example from
//! `ffmpeg -i MOVIE.AVI -f rawvideo -pix_fmt yuv410p ref.yuv`.
//!
//! ```sh
//! IV5_MOVIE=... IV5_REF=ref.yuv cargo test --release -p indeo --test reference -- --ignored
//! ```

#[test]
#[ignore = "needs IV5_MOVIE and IV5_REF"]
fn frames_match_the_reference() {
    let movie = std::env::var("IV5_MOVIE").expect("IV5_MOVIE");
    let reference = std::fs::read(std::env::var("IV5_REF").expect("IV5_REF")).unwrap();
    let mut avi = indeo::Avi::open(movie).unwrap();
    let mut decoder = indeo::Decoder::new();
    let mut at = 0;
    let mut index = 0;
    while at < reference.len() {
        let packet = avi.read_video(index).unwrap();
        let frame = decoder.decode(&packet).unwrap();
        for (name, plane) in [("Y", &frame.y), ("U", &frame.u), ("V", &frame.v)] {
            let want = &reference[at..at + plane.len()];
            at += plane.len();
            if let Some(i) = plane.iter().zip(want).position(|(a, b)| a != b) {
                panic!(
                    "frame {index}, plane {name}: pixel {i} is {} instead of {}",
                    plane[i], want[i]
                );
            }
        }
        index += 1;
    }
    eprintln!("{index} frames match");
}
