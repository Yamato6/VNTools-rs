//! AVI movie commands: `vntools avi ...`.

use std::fs;
use std::io::BufWriter;
use std::path::{Path, PathBuf};

use clap::Subcommand;
use indeo::{Avi, Decoder};

use crate::wav;

#[derive(Subcommand)]
pub enum Command {
    /// Show the streams of an AVI file.
    Info {
        /// Path to an .AVI file.
        movie: PathBuf,
    },
    /// Decode the frames (Indeo 5) to PNG files.
    Frames {
        /// Path to an .AVI file.
        movie: PathBuf,
        /// Output folder (created if missing).
        #[arg(short, long)]
        output: PathBuf,
        /// Only write every Nth frame.
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..))]
        every: u32,
    },
    /// Write the sound track (PCM) as a WAV file.
    Audio {
        /// Path to an .AVI file.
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

fn open(path: &Path) -> Result<Avi<std::io::BufReader<fs::File>>, String> {
    Avi::open(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn info(path: &Path) -> Result<(), String> {
    let avi = open(path)?;
    match avi.video() {
        Some(v) => {
            let seconds = v.frame_count() as f64 / v.fps().max(f64::MIN_POSITIVE);
            println!(
                "video: {} {}x{}, {} frames at {:.3} fps ({seconds:.1} s)",
                String::from_utf8_lossy(&v.codec),
                v.width,
                v.height,
                v.frame_count(),
                v.fps(),
            );
        }
        None => println!("video: none"),
    }
    match avi.audio() {
        Some(a) => {
            let bytes: u64 = a.chunks().iter().map(|c| u64::from(c.len)).sum();
            let kind = if a.is_pcm() {
                "PCM".to_string()
            } else {
                format!("format {:#06x}", a.format)
            };
            println!(
                "audio: {kind}, {} channel(s), {} Hz, {} bit, {bytes} bytes",
                a.channels, a.sample_rate, a.bits
            );
        }
        None => println!("audio: none"),
    }
    Ok(())
}

fn frames(path: &Path, output: &Path, every: usize) -> Result<(), String> {
    let mut avi = open(path)?;
    let video = avi.video().ok_or("the movie has no video")?.clone();
    if !video.codec.eq_ignore_ascii_case(b"IV50") {
        return Err(format!(
            "codec {} is not supported (only Indeo 5, IV50)",
            String::from_utf8_lossy(&video.codec)
        ));
    }
    fs::create_dir_all(output).map_err(|e| format!("{}: {e}", output.display()))?;
    let mut decoder = Decoder::new();
    let mut written = 0;
    for i in 0..video.frame_count() {
        let packet = avi.read_video(i).map_err(|e| e.to_string())?;
        let frame = decoder
            .decode(&packet)
            .map_err(|e| format!("frame {i}: {e}"))?;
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
    let mut avi = open(path)?;
    let a = avi.audio().ok_or("the movie has no sound")?.clone();
    if !a.is_pcm() || a.bits != 16 {
        return Err(format!(
            "only 16-bit PCM sound is supported (format {:#06x}, {} bit)",
            a.format, a.bits
        ));
    }
    let data = avi.read_audio().map_err(|e| e.to_string())?;
    let samples: Vec<i16> = data
        .chunks_exact(2)
        .map(|b| i16::from_le_bytes([b[0], b[1]]))
        .collect();
    let out = fs::File::create(output).map_err(|e| format!("{}: {e}", output.display()))?;
    wav::write(
        &mut BufWriter::new(out),
        &samples,
        a.channels,
        a.sample_rate,
        None,
    )
    .map_err(|e| format!("{}: {e}", output.display()))?;
    println!("{} written", output.display());
    Ok(())
}
