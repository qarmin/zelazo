//! Decodes a recorded MJPEG stream in every output and prints the time per frame, for comparing machines and options.
//!
//! usage: `decoder_bench` RECORDING [ROUNDS]
//! The recording holds per frame a little-endian u32 length followed by one JPEG
//! (length-prefixed frames, one after another).
#![allow(clippy::print_stdout, clippy::print_stderr)]

use std::time::Instant;

use zelazo_example_camera_wall::decoder::{MjpegDecoder, MjpegOutput};

fn frames(data: &[u8]) -> Vec<&[u8]> {
    let mut found = Vec::new();
    let mut rest = data;
    while let Some((length, after)) = rest.split_first_chunk::<4>() {
        let length = u32::from_le_bytes(*length) as usize;
        let Some((frame, after)) = after.split_at_checked(length) else {
            break;
        };
        found.push(frame);
        rest = after;
    }
    found
}

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(path) = args.next() else {
        eprintln!("usage: decoder_bench RECORDING [ROUNDS]");
        std::process::exit(2);
    };
    let rounds: usize = args.next().and_then(|rounds| rounds.parse().ok()).unwrap_or(3);
    let data = match std::fs::read(&path) {
        Ok(data) => data,
        Err(error) => {
            eprintln!("{path}: {error}");
            std::process::exit(1);
        }
    };
    let frames = frames(&data);
    println!(
        "{} frames of {} bytes on average",
        frames.len(),
        data.len() / frames.len().max(1)
    );
    for output in [MjpegOutput::I420, MjpegOutput::Rgba] {
        let mut decoder = MjpegDecoder::with_output(output);
        let started = Instant::now();
        let mut decoded = 0_usize;
        for _ in 0..rounds {
            for frame in &frames {
                match decoder.decode(frame) {
                    Ok(_) => decoded += 1,
                    Err(error) => eprintln!("{error}"),
                }
            }
        }
        let per_frame = started.elapsed().as_secs_f64() * 1e6 / decoded.max(1) as f64;
        println!("{output:?}: {per_frame:.0} us per frame");
    }
}
