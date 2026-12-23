//! Screenshots: the game's frame written as a PNG (stored deflate blocks, no compression library)
//! into `<data>/shots/<game id>/<number>.png`, where the shelf lists them.

use std::path::{Path, PathBuf};

/// The screenshots folder of a game, from its save-state prefix (`<data>/states/<id>`).
pub fn dir(states_prefix: &Path) -> Option<PathBuf> {
    let id = states_prefix.file_name()?.to_string_lossy().to_string();
    let data = states_prefix.parent()?.parent()?;
    Some(data.join("shots").join(id))
}

/// Writes the next numbered screenshot; returns its path.
pub fn save(dir: &Path, rgba: &[u8], w: usize, h: usize) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let n = std::fs::read_dir(dir)?.flatten().filter_map(|e| e.path().file_stem()?.to_string_lossy().parse::<u32>().ok()).max().unwrap_or(0) + 1;
    let p = dir.join(format!("{n:04}.png"));
    std::fs::write(&p, png(rgba, w, h))?;
    Ok(p)
}

fn be32(v: &mut Vec<u8>, n: u32) { v.extend_from_slice(&n.to_be_bytes()); }
fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    be32(out, data.len() as u32);
    let start = out.len();
    out.extend_from_slice(kind); out.extend_from_slice(data);
    let c = retro_cores::patch::crc32(&out[start..]);
    be32(out, c);
}

pub fn png(rgba: &[u8], w: usize, h: usize) -> Vec<u8> {
    // raw scanlines: filter byte 0 + RGB
    let mut raw = Vec::with_capacity(h * (w * 3 + 1));
    for y in 0..h {
        raw.push(0);
        for x in 0..w { let i = (y * w + x) * 4; raw.extend_from_slice(&rgba[i..i + 3]); }
    }
    // zlib stream of stored blocks
    let mut z = vec![0x78, 0x01];
    let mut off = 0;
    while off < raw.len() || raw.is_empty() {
        let n = (raw.len() - off).min(65535);
        let last = off + n >= raw.len();
        z.push(last as u8);
        z.extend_from_slice(&(n as u16).to_le_bytes()); z.extend_from_slice(&(!(n as u16)).to_le_bytes());
        z.extend_from_slice(&raw[off..off + n]);
        off += n;
        if raw.is_empty() { break; }
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &raw { a = (a + x as u32) % 65521; b = (b + a) % 65521; }
    be32(&mut z, (b << 16) | a);
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    let mut ihdr = Vec::new();
    be32(&mut ihdr, w as u32); be32(&mut ihdr, h as u32);
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}
