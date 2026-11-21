//! Headless test harness: runs a ROM for some frames with scripted input and saves PNG screenshots.
//!
//! emu-run <system> <rom> <out-prefix> <shots> [inputs]
//!   shots  : comma list of frame numbers to capture, e.g. 60,300,900
//!   inputs : comma list of frame:BUTTONS (BUTTONS joined with +, empty = release),
//!            e.g. 200:START,210:,400:A,405:

use retro_cores::{btn, create};
use std::time::Instant;

fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

fn png(w: usize, h: usize, rgba: &[u8], scale: usize) -> Vec<u8> {
    let (sw, sh) = (w * scale, h * scale);
    let mut raw = Vec::with_capacity((sw * 3 + 1) * sh);
    for y in 0..sh {
        raw.push(0);
        for x in 0..sw {
            let i = ((y / scale) * w + x / scale) * 4;
            raw.extend_from_slice(&rgba[i..i + 3]);
        }
    }
    // zlib, stored blocks
    let mut z = vec![0x78, 0x01];
    for (i, chunk) in raw.chunks(65535).enumerate() {
        let last = (i + 1) * 65535 >= raw.len();
        z.push(last as u8);
        let n = chunk.len() as u16;
        z.extend_from_slice(&n.to_le_bytes());
        z.extend_from_slice(&(!n).to_le_bytes());
        z.extend_from_slice(chunk);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &raw {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());

    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut chunk = |kind: &[u8], data: &[u8]| {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut c = kind.to_vec();
        c.extend_from_slice(data);
        out.extend_from_slice(&c);
        out.extend_from_slice(&crc32(&c).to_be_bytes());
    };
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&(sw as u32).to_be_bytes());
    ihdr.extend_from_slice(&(sh as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(b"IHDR", &ihdr);
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    out
}

/// BUTTONS joined with '+'; a token like T120.80 touches the DS screen at (120, 80).
fn parse_touch(s: &str) -> Option<(i32, i32)> {
    s.split('+').find_map(|t| {
        let t = t.strip_prefix('T')?;
        let (x, y) = t.split_once('.')?;
        Some((x.parse().ok()?, y.parse().ok()?))
    })
}

fn parse_buttons(s: &str) -> u32 {
    s.split('+').filter(|x| !x.is_empty() && !x.starts_with('T')).fold(0, |m, b| {
        m | match b.to_ascii_uppercase().as_str() {
            "A" => btn::A, "B" => btn::B, "SELECT" => btn::SELECT, "START" => btn::START,
            "RIGHT" => btn::RIGHT, "LEFT" => btn::LEFT, "UP" => btn::UP, "DOWN" => btn::DOWN,
            "R" => btn::R, "L" => btn::L, "X" => btn::X, "Y" => btn::Y, other => panic!("unknown button {other}"),
        }
    })
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 5 {
        eprintln!("usage: emu-run <system> <rom> <out-prefix> <shots> [inputs]");
        std::process::exit(2);
    }
    let rom = std::fs::read(&args[2]).expect("read rom");
    let mut core = create(&args[1], rom).expect("no core for system");
    // EMU_SAVE=<file>: start with this battery save, like the app does
    if let Some(p) = std::env::var_os("EMU_SAVE") {
        core.load_save_ram(&std::fs::read(p).expect("read save"));
    }
    let shots: Vec<u32> = args[4].split(',').filter_map(|s| s.parse().ok()).collect();
    let mut inputs: Vec<(u32, u32, Option<(i32, i32)>)> = args
        .get(5)
        .map(|s| {
            s.split(',')
                .filter(|x| !x.is_empty())
                .map(|e| {
                    let (f, b) = e.split_once(':').expect("frame:buttons");
                    (f.parse().unwrap(), parse_buttons(b), parse_touch(b))
                })
                .collect()
        })
        .unwrap_or_default();
    inputs.sort();
    let last = *shots.iter().max().unwrap_or(&60);
    let mut audio = Vec::new();
    let wav_path = std::env::var("EMU_WAV").ok();
    let mut wav: Vec<f32> = Vec::new();
    let mut peak = 0f32;
    let start = Instant::now();
    for frame in 1..=last {
        for &(f, b, t) in &inputs {
            if f == frame {
                core.set_buttons(b);
                match t { Some((x, y)) => core.set_touch(x, y, true), None => core.set_touch(0, 0, false) }
            }
        }
        if std::env::var_os("EMU_FAST").is_some() {
            core.set_render(shots.iter().any(|&s| s >= frame && s - frame < 3));
        }
        core.run_frame();
        if std::env::var_os("EMU_HASH").is_some() {
            let h = core.framebuffer().iter().fold(0x811C_9DC5u32, |h, &b| (h ^ b as u32).wrapping_mul(0x0100_0193));
            println!("hash {frame} {h:08x}");
        }
        audio.clear();
        core.take_audio(&mut audio);
        for s in &audio { peak = peak.max(s.abs()); }
        if wav_path.is_some() && frame + 1800 > last { wav.extend_from_slice(&audio); }
        if shots.contains(&frame) {
            let path = format!("{}-{:05}.png", args[3], frame);
            std::fs::write(&path, png(core.width(), core.height(), core.framebuffer(), 3)).unwrap();
            println!("frame {frame}: {path}");
            if std::env::var_os("EMU_DEBUG").is_some() {
                println!("{}", core.debug());
            }
        }
    }
    if let Some(p) = &wav_path {
        // 16-bit stereo 48 kHz WAV of the last 30 seconds
        let data: Vec<u8> = wav.iter().flat_map(|s| ((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()).collect();
        let mut h = Vec::new();
        h.extend_from_slice(b"RIFF"); h.extend_from_slice(&(36 + data.len() as u32).to_le_bytes()); h.extend_from_slice(b"WAVEfmt ");
        h.extend_from_slice(&16u32.to_le_bytes()); h.extend_from_slice(&1u16.to_le_bytes()); h.extend_from_slice(&2u16.to_le_bytes());
        h.extend_from_slice(&48000u32.to_le_bytes()); h.extend_from_slice(&(48000u32 * 4).to_le_bytes()); h.extend_from_slice(&4u16.to_le_bytes()); h.extend_from_slice(&16u16.to_le_bytes());
        h.extend_from_slice(b"data"); h.extend_from_slice(&(data.len() as u32).to_le_bytes()); h.extend_from_slice(&data);
        std::fs::write(p, h).unwrap();
        let n = wav.len().max(1) as f64;
        let rms = (wav.iter().map(|s| (*s as f64).powi(2)).sum::<f64>() / n).sqrt();
        let clip = wav.iter().filter(|s| s.abs() >= 0.999).count();
        let mean = wav.iter().map(|s| *s as f64).sum::<f64>() / n;
        let silent = wav.chunks(4800).filter(|c| c.iter().all(|s| s.abs() < 0.002)).count();
        println!("audio: {} s, rms {:.3}, clipped samples {}, dc {:.4}, silent 0.05s-blocks {}/{}", wav.len() / 96000, rms, clip, mean, silent, wav.len() / 4800);
    }
    let secs = start.elapsed().as_secs_f64();
    println!(
        "{last} frames in {secs:.2}s = {:.0} fps ({:.1}x real speed), audio peak {peak:.2}, {} samples last frame, save {} bytes",
        last as f64 / secs,
        last as f64 / secs / core.fps(),
        audio.len() / 2,
        core.save_ram().len()
    );
}
