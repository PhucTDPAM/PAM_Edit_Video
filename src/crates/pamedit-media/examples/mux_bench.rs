//! Times the final mux: `cargo run --example mux_bench -- <video> <audio> <out>`.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let t = std::time::Instant::now();
    pamedit_media::audio::mux(a[1].as_ref(), a[2].as_ref(), a[3].as_ref()).expect("mux");
    println!("mux: {:.1}s", t.elapsed().as_secs_f64());
}
