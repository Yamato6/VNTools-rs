//! MPEG-1 movie commands: `vntools mpeg ...`.

use std::collections::BTreeMap;
use std::fs;
use std::io::BufWriter;
use std::path::{Path, PathBuf};

use clap::Subcommand;
use mpeg1::{PictureType, Unit, ps, video};

use crate::wav;

#[derive(Subcommand)]
pub enum Command {
    /// Show the streams of an MPEG-1 program stream (.MPG, .DAT, ...).
    Info {
        /// Path to the movie.
        movie: PathBuf,
    },
    /// Decode the frames to PNG files, in display order.
    Frames {
        /// Path to the movie.
        movie: PathBuf,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
        /// Only write every Nth frame.
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..))]
        every: u32,
    },
    /// Decode the sound (Layer II) to a 16-bit WAV file.
    Audio {
        /// Path to the movie.
        movie: PathBuf,
        /// Output .wav file.
        #[arg(short, long)]
        output: PathBuf,
    },
}

pub fn run(command: Command) -> Result<(), String> {
    match command {
        Command::Info { movie } => info(&movie),
        Command::Frames {
            movie,
            output,
            every,
        } => frames(&movie, &output, every as usize),
        Command::Audio { movie, output } => audio(&movie, &output),
    }
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn info(path: &Path) -> Result<(), String> {
    let data = read(path)?;
    let (mut packs, mut mux_rate, mut end) = (0, 0, false);
    let mut streams: BTreeMap<u8, (usize, usize)> = BTreeMap::new();
    for unit in ps::units(&data) {
        match unit.map_err(|e| format!("{}: {e}", path.display()))? {
            Unit::Pack { mux_rate: rate, .. } => {
                if packs == 0 {
                    mux_rate = rate;
                }
                packs += 1;
            }
            Unit::Packet(p) => {
                let s = streams.entry(p.stream).or_default();
                s.0 += 1;
                s.1 += p.payload.len();
            }
            Unit::SystemHeader => {}
            Unit::End => end = true,
        }
    }
    println!(
        "program stream: {packs} packs, mux rate {mux_rate} bytes/s{}",
        if end { "" } else { ", no end code" }
    );
    for (id, (packets, bytes)) in &streams {
        println!("  stream {id:#04x}: {packets} packets, {bytes} bytes");
    }
    let es = ps::elementary_streams(&data).map_err(|e| e.to_string())?;
    if let Some(v) = es.get(&0xE0) {
        let s = video::summary(v);
        match &s.sequence {
            Some(q) => println!(
                "video: MPEG-1 {}x{}, {:.3} fps, aspect code {}, {} pictures \
                 ({} I, {} P, {} B) in {} groups, {:.3} s",
                q.width,
                q.height,
                q.frame_rate().unwrap_or(0.0),
                q.aspect_code,
                s.pictures.len(),
                s.count(PictureType::I),
                s.count(PictureType::P),
                s.count(PictureType::B),
                s.gops,
                s.duration().unwrap_or(0.0)
            ),
            None => println!("video: no sequence header"),
        }
    }
    if let Some(a) = es.get(&0xC0) {
        let header = a
            .windows(4)
            .find_map(|w| mpeg1::AudioHeader::parse(w.try_into().unwrap()));
        match header {
            Some(h) => {
                let mode = ["stereo", "joint stereo", "dual channel", "mono"][usize::from(h.mode)];
                println!(
                    "audio: MPEG-1 Layer {}, {} Hz, {mode}, {} kbit/s",
                    h.layer,
                    h.sample_rate,
                    h.bit_rate / 1000
                );
            }
            None => println!("audio: no frame header"),
        }
    }
    Ok(())
}

fn frames(path: &Path, output: &Path, every: usize) -> Result<(), String> {
    let data = read(path)?;
    fs::create_dir_all(output).map_err(|e| format!("{}: {e}", output.display()))?;
    let mut written = 0;
    for (i, frame) in mpeg1::video_frames(&data).enumerate() {
        let frame = frame.map_err(|e| format!("frame {i}: {e}"))?;
        if i % every != 0 {
            continue;
        }
        let file = output.join(format!("{i:05}.png"));
        let out = fs::File::create(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        let mut encoder =
            png::Encoder::new(BufWriter::new(out), frame.width as u32, frame.height as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        encoder
            .write_header()
            .and_then(|mut w| w.write_image_data(&frame.to_rgba()))
            .map_err(|e| format!("{}: {e}", file.display()))?;
        written += 1;
    }
    println!("{written} frames written to {}", output.display());
    Ok(())
}

fn audio(path: &Path, output: &Path) -> Result<(), String> {
    let data = read(path)?;
    let (header, samples) = mpeg1::audio_samples(&data)
        .map_err(|e| format!("{}: {e}", path.display()))?
        .ok_or("the movie has no sound")?;
    let samples = mpeg1::audio::to_i16(&samples);
    let out = fs::File::create(output).map_err(|e| format!("{}: {e}", output.display()))?;
    wav::write(
        &mut BufWriter::new(out),
        &samples,
        header.channels() as u16,
        header.sample_rate,
        None,
    )
    .map_err(|e| format!("{}: {e}", output.display()))?;
    println!(
        "{} written ({:.3} s)",
        output.display(),
        samples.len() as f64 / header.channels() as f64 / f64::from(header.sample_rate)
    );
    Ok(())
}
