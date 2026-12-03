//! Times what adding a clip costs: `cargo run --example load_bench -- <file>`.
use std::time::Instant;

fn time<T>(name: &str, f: impl FnOnce() -> T) -> T {
    let t = Instant::now();
    let r = f();
    println!("{name}: {:.0} ms", t.elapsed().as_secs_f64() * 1000.0);
    r
}

fn main() {
    let path = std::env::args().nth(1).expect("path");
    let _ = time("probe", || pamedit_host::media::probe(&path));
    for hw in [false, true] {
        pamedit_media::set_hardware_decode(hw);
        let tag = if hw { "gpu" } else { "cpu" };
        let _ = time(&format!("thumbnail ({tag})"), || pamedit_host::media::still_at(&path, 1.0, 160));
        let r = time(&format!("filmstrip 24 ({tag})"), || pamedit_host::media::filmstrip(&path, 24, 64));
        if let Err(e) = r { println!("  err {e}"); }
    }
    let _ = time("peaks (no cache)", || pamedit_host::media::peaks(&path, None, None));
}
