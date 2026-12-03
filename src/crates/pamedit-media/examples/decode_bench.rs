//! Times the export decoder on one file: `cargo run --example decode_bench -- <file>`.
use pamedit_core::time::{FrameRate, Rational};
use pamedit_media::{DecodeOptions, Decoder, FrameSource, HwDevice, HwPolicy};
use std::time::Instant;

fn run(path: &str, name: &str, options: DecodeOptions, frames: u64) {
    let started = Instant::now();
    let mut decoder = Decoder::open(path, &options).expect("open");
    let mut n = 0;
    while n < frames {
        match decoder.next_frame().expect("frame") {
            Some(_) => n += 1,
            None => break,
        }
    }
    let s = started.elapsed().as_secs_f64();
    println!("{name}: {n} frames in {s:.2}s = {:.0} fps", n as f64 / s);
}

fn main() {
    pamedit_media::init();
    let path = std::env::args().nth(1).expect("path");
    let base = || {
        DecodeOptions::default()
            .starting_at(Rational::ZERO)
            .scaled_to(1920, 1080)
            .deep(true)
    };
    run(&path, "hw paced 24", base().at_rate(FrameRate::from_int(24)), 2000);
    run(&path, "hw unpaced", base(), 2000);
    let mut sw = base().at_rate(FrameRate::from_int(24));
    sw.hardware = HwPolicy::Software;
    run(&path, "sw paced 24", sw, 2000);
    let mut hw = base().at_rate(FrameRate::from_int(24));
    hw.hardware = HwPolicy::Device(HwDevice::D3d11va);
    run(&path, "d3d11va paced 24", hw, 2000);
}
