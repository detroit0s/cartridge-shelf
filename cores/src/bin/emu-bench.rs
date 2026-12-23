//! How fast our cores run on this machine: each system's sample program for a number of frames,
//! as frames per second and as a share of the real console's speed. Meant for the console itself
//! (`/opt/cartridge-shelf/emu-bench`), for the arm64 CI runner and for a PC.
//!   emu-bench [frames] [system…]
//! The samples keep every CPU busy, which real games rarely do: these are worst cases.

use retro_cores::{create, samples};
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let frames: u64 = args.first().and_then(|a| a.parse().ok()).unwrap_or(600);
    let only: Vec<&str> = args.iter().skip(1).map(String::as_str).collect();
    let mut audio = Vec::new();
    let mut rows = vec![];
    for (label, system, rom) in samples::all() {
        if !only.is_empty() && !only.contains(&label) { continue; }
        let Some(mut core) = create(system, rom) else { continue };
        let system = label;
        let n = if system.starts_with("nds") { frames / 2 } else { frames };
        for _ in 0..30 { core.run_frame(); audio.clear(); core.take_audio(&mut audio); }   // warm up
        let t = Instant::now();
        for _ in 0..n { core.run_frame(); audio.clear(); core.take_audio(&mut audio); }
        let s = t.elapsed().as_secs_f64();
        let fps = n as f64 / s;
        let pct = 100.0 * fps / core.fps();
        println!("{system:5} {n:5} frames in {s:6.2} s = {fps:7.1} fps = {pct:5.0}% of the real console");
        rows.push((system, pct));
    }
    let line: Vec<String> = rows.iter().map(|(s, p)| format!("{s} {p:.0}%")).collect();
    println!("summary: {}", line.join(", "));
}
