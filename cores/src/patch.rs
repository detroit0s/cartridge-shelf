//! ROM patches applied at load: an IPS or BPS file next to the game (`<game>.ips`, `<game>.bps`,
//! or `<game>.<ext>.ips`) patches the ROM in memory. The file on the card is never changed.
//! The patched game is what runs and what RetroAchievements hashes (a patched game is its own game).

use crate::prelude::*;
use alloc::string::ToString;

/// The patch file next to `rom`, if there is one.
#[cfg(feature = "std")]
pub fn find(rom: &std::path::Path) -> Option<std::path::PathBuf> {
    let dir = rom.parent()?;
    let stem = rom.file_stem()?.to_string_lossy().to_string();
    let full = rom.file_name()?.to_string_lossy().to_string();
    for name in [format!("{stem}.ips"), format!("{stem}.bps"), format!("{full}.ips"), format!("{full}.bps"), format!("{stem}.IPS"), format!("{stem}.BPS")] {
        let p = dir.join(&name);
        if p.is_file() { return Some(p); }
    }
    None
}

/// Applies the patch; `Err` says why it did not apply (the game then runs unpatched).
pub fn apply(rom: &[u8], patch: &[u8]) -> Result<Vec<u8>, String> {
    if patch.starts_with(b"PATCH") { ips(rom, patch) }
    else if patch.starts_with(b"BPS1") { bps(rom, patch) }
    else { Err("not an IPS or BPS file".into()) }
}

fn ips(rom: &[u8], p: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = rom.to_vec();
    let mut i = 5;
    let at = |i: usize, n: usize| p.get(i..i + n).ok_or("truncated IPS");
    loop {
        if p.get(i..i + 3) == Some(b"EOF") { break; }
        let o = at(i, 3)?; let off = (o[0] as usize) << 16 | (o[1] as usize) << 8 | o[2] as usize;
        let s = at(i + 3, 2)?; let size = (s[0] as usize) << 8 | s[1] as usize;
        i += 5;
        if size == 0 {
            // run-length: two bytes of length, one byte repeated
            let r = at(i, 2)?; let n = (r[0] as usize) << 8 | r[1] as usize;
            let b = *p.get(i + 2).ok_or("truncated IPS")?;
            i += 3;
            if out.len() < off + n { out.resize(off + n, 0); }
            out[off..off + n].fill(b);
        } else {
            let d = at(i, size)?;
            i += size;
            if out.len() < off + size { out.resize(off + size, 0); }
            out[off..off + size].copy_from_slice(d);
        }
    }
    // an optional truncation length after EOF
    if let Some(t) = p.get(i + 3..i + 6) { let n = (t[0] as usize) << 16 | (t[1] as usize) << 8 | t[2] as usize; if n < out.len() { out.truncate(n); } }
    Ok(out)
}

fn bps(src: &[u8], p: &[u8]) -> Result<Vec<u8>, String> {
    if p.len() < 4 + 12 { return Err("truncated BPS".into()); }
    let body = &p[..p.len() - 12];
    let mut i = 4;
    let mut num = |i: &mut usize| -> Result<u64, String> {
        let (mut data, mut shift) = (0u64, 1u64);
        loop {
            let x = *body.get(*i).ok_or("truncated BPS")?; *i += 1;
            data += ((x & 0x7f) as u64) * shift;
            if x & 0x80 != 0 { return Ok(data); }
            shift <<= 7; data += shift;
        }
    };
    let src_size = num(&mut i)? as usize;
    let dst_size = num(&mut i)? as usize;
    let meta = num(&mut i)? as usize;
    i += meta;
    if src.len() != src_size { return Err(format!("this patch is for a {src_size}-byte game, this one is {} bytes", src.len())); }
    let mut out = vec![0u8; dst_size];
    let (mut o, mut sr, mut tr) = (0usize, 0i64, 0i64);
    while i < body.len() {
        let d = num(&mut i)?;
        let (action, len) = ((d & 3) as u8, (d >> 2) as usize + 1);
        if o + len > dst_size { return Err("bad BPS".into()); }
        match action {
            0 => { out[o..o + len].copy_from_slice(src.get(o..o + len).ok_or("bad BPS")?); o += len; }
            1 => { out[o..o + len].copy_from_slice(body.get(i..i + len).ok_or("truncated BPS")?); i += len; o += len; }
            2 => {
                let r = num(&mut i)?; sr += if r & 1 != 0 { -((r >> 1) as i64) } else { (r >> 1) as i64 };
                for _ in 0..len { out[o] = *src.get(sr as usize).ok_or("bad BPS")?; o += 1; sr += 1; }
            }
            _ => {
                let r = num(&mut i)?; tr += if r & 1 != 0 { -((r >> 1) as i64) } else { (r >> 1) as i64 };
                for _ in 0..len { out[o] = out[tr as usize]; o += 1; tr += 1; }
            }
        }
    }
    let want = u32::from_le_bytes(p[p.len() - 8..p.len() - 4].try_into().unwrap());
    if crc32(&out) != want { return Err("the patched game's checksum is wrong (patch for another version?)".into()); }
    Ok(out)
}

pub fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xffff_ffffu32;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 { c = if c & 1 != 0 { (c >> 1) ^ 0xedb8_8320 } else { c >> 1 }; }
    }
    !c
}

#[cfg(all(test, feature = "std"))]
mod tests {
    use super::*;
    #[test]
    fn ips_records_and_rle() {
        let rom = vec![0u8; 16];
        let mut p = b"PATCH".to_vec();
        p.extend_from_slice(&[0, 0, 2, 0, 2, 0xAA, 0xBB]);            // 2 bytes at 2
        p.extend_from_slice(&[0, 0, 8, 0, 0, 0, 3, 0x77]);             // 3 x 0x77 at 8
        p.extend_from_slice(b"EOF");
        let out = apply(&rom, &p).unwrap();
        assert_eq!(&out[..12], &[0, 0, 0xAA, 0xBB, 0, 0, 0, 0, 0x77, 0x77, 0x77, 0]);
    }
    #[test]
    fn bps_roundtrip_simple() {
        // source "hello", target "hello world": SourceRead 5, TargetRead " world"
        let src = b"hello";
        let mut body = b"BPS1".to_vec();
        let num = |v: &mut Vec<u8>, mut n: u64| { loop { let x = (n & 0x7f) as u8; n >>= 7; if n == 0 { v.push(x | 0x80); break; } v.push(x); n -= 1; } };
        num(&mut body, 5); num(&mut body, 11); num(&mut body, 0);
        num(&mut body, ((5 - 1) << 2) | 0);
        num(&mut body, ((6 - 1) << 2) | 1); body.extend_from_slice(b" world");
        body.extend_from_slice(&crc32(src).to_le_bytes());
        body.extend_from_slice(&crc32(b"hello world").to_le_bytes());
        let c = crc32(&body); body.extend_from_slice(&c.to_le_bytes());
        assert_eq!(apply(src, &body).unwrap(), b"hello world");
    }
}
