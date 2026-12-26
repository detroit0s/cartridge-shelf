//! The picture inside a music file: the cover art that MP4 / M4A (a `covr` atom), MP3 (an ID3v2
//! `APIC` frame) and FLAC (a PICTURE block) carry. Only the bytes of the image come out; the shelf
//! decodes them. Written from the formats' public descriptions; nothing is validated beyond what is
//! needed to find the picture, and a file that holds none gives None.

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

pub fn embedded_art(path: &Path) -> Option<(Vec<u8>, &'static str)> {
    let mut f = std::fs::File::open(path).ok()?;
    let mut head = [0u8; 12];
    f.read_exact(&mut head).ok()?;
    f.seek(SeekFrom::Start(0)).ok()?;
    if &head[4..8] == b"ftyp" { return mp4_art(&mut f); }
    if &head[0..3] == b"ID3" { return id3_art(&mut f); }
    if &head[0..4] == b"fLaC" { return flac_art(&mut f); }
    None
}

fn kind_of(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) { "image/png" } else if bytes.starts_with(b"RIFF") { "image/webp" } else { "image/jpeg" }
}

// ---------------------------------------------------------------- MP4 / M4A
// Boxes: a 32-bit size and a 4-letter type; size 1 means a 64-bit size follows, 0 means "to the end".
// The picture sits at moov / udta / meta (whose header carries 4 extra bytes) / ilst / covr / data.
fn mp4_art(f: &mut std::fs::File) -> Option<(Vec<u8>, &'static str)> {
    let end = f.metadata().ok()?.len();
    let moov = find_box(f, 0, end, b"moov", 0)?;
    let udta = find_box(f, moov.0, moov.1, b"udta", 0)?;
    let meta = find_box(f, udta.0, udta.1, b"meta", 0)?;
    let ilst = find_box(f, meta.0 + 4, meta.1, b"ilst", 0)?;
    let covr = find_box(f, ilst.0, ilst.1, b"covr", 0)?;
    let data = find_box(f, covr.0, covr.1, b"data", 0)?;
    // data: 4 bytes of version + type, 4 bytes locale, then the picture
    let len = (data.1 - data.0).checked_sub(8)?;
    if len == 0 || len > 20 << 20 { return None; }
    f.seek(SeekFrom::Start(data.0 + 8)).ok()?;
    let mut bytes = vec![0u8; len as usize];
    f.read_exact(&mut bytes).ok()?;
    let k = kind_of(&bytes);
    Some((bytes, k))
}
/// The payload range (start, end) of the first box named `name` between `from` and `to`.
fn find_box(f: &mut std::fs::File, from: u64, to: u64, name: &[u8; 4], depth: u32) -> Option<(u64, u64)> {
    if depth > 8 { return None; }
    let mut pos = from;
    while pos + 8 <= to {
        f.seek(SeekFrom::Start(pos)).ok()?;
        let mut h = [0u8; 8];
        f.read_exact(&mut h).ok()?;
        let mut size = u32::from_be_bytes([h[0], h[1], h[2], h[3]]) as u64;
        let mut hdr = 8u64;
        if size == 1 { let mut x = [0u8; 8]; f.read_exact(&mut x).ok()?; size = u64::from_be_bytes(x); hdr = 16; }
        if size == 0 { size = to - pos; }
        if size < hdr { return None; }
        if &h[4..8] == name { return Some((pos + hdr, pos.saturating_add(size).min(to))); }
        let next = pos.checked_add(size)?;
        if next <= pos { return None; }
        pos = next;
    }
    None
}

// ---------------------------------------------------------------- MP3 (ID3v2)
fn syncsafe(b: &[u8]) -> u32 { ((b[0] as u32 & 0x7f) << 21) | ((b[1] as u32 & 0x7f) << 14) | ((b[2] as u32 & 0x7f) << 7) | (b[3] as u32 & 0x7f) }
fn id3_art(f: &mut std::fs::File) -> Option<(Vec<u8>, &'static str)> {
    let mut h = [0u8; 10];
    f.read_exact(&mut h).ok()?;
    let (ver, flags) = (h[3], h[5]);
    let total = syncsafe(&h[6..10]) as usize;
    if total == 0 || total > 64 << 20 { return None; }
    let mut tag = vec![0u8; total];
    f.read_exact(&mut tag).ok()?;
    let mut pos = 0usize;
    if flags & 0x40 != 0 {   // an extended header first
        if tag.len() < 4 { return None; }
        let ext = if ver >= 4 { syncsafe(&tag[0..4]) as usize } else { u32::from_be_bytes([tag[0], tag[1], tag[2], tag[3]]) as usize + 4 };
        pos = ext;
    }
    while pos + 10 <= tag.len() {
        let id = &tag[pos..pos + 4];
        if id[0] == 0 { break; }
        let size = if ver >= 4 { syncsafe(&tag[pos + 4..pos + 8]) as usize } else { u32::from_be_bytes([tag[pos + 4], tag[pos + 5], tag[pos + 6], tag[pos + 7]]) as usize };
        let body = pos + 10;
        if body + size > tag.len() { break; }
        if id == b"APIC" {
            let fr = &tag[body..body + size];
            let enc = *fr.first()?;
            let mut i = 1;
            while i < fr.len() && fr[i] != 0 { i += 1; }   // the MIME type
            i += 1;
            i += 1;                                        // the picture type
            // the description: ends with one zero byte, or two for UTF-16
            if enc == 1 || enc == 2 { while i + 1 < fr.len() && !(fr[i] == 0 && fr[i + 1] == 0) { i += 2; } i += 2; }
            else { while i < fr.len() && fr[i] != 0 { i += 1; } i += 1; }
            if i >= fr.len() { return None; }
            let bytes = fr[i..].to_vec();
            let k = kind_of(&bytes);
            return Some((bytes, k));
        }
        pos = body + size;
    }
    None
}

// ---------------------------------------------------------------- FLAC
fn flac_art(f: &mut std::fs::File) -> Option<(Vec<u8>, &'static str)> {
    f.seek(SeekFrom::Start(4)).ok()?;
    loop {
        let mut h = [0u8; 4];
        f.read_exact(&mut h).ok()?;
        let last = h[0] & 0x80 != 0;
        let kind = h[0] & 0x7f;
        let len = ((h[1] as u64) << 16) | ((h[2] as u64) << 8) | h[3] as u64;
        if kind == 6 {
            let mut b = vec![0u8; len as usize];
            f.read_exact(&mut b).ok()?;
            let rd = |i: usize| b.get(i..i + 4).map(|x| u32::from_be_bytes([x[0], x[1], x[2], x[3]]) as usize);
            let mut i = 4;
            let ml = rd(i)?; i += 4 + ml;
            let dl = rd(i)?; i += 4 + dl;
            i += 16;
            let n = rd(i)?; i += 4;
            if i + n > b.len() { return None; }
            let bytes = b[i..i + n].to_vec();
            let k = kind_of(&bytes);
            return Some((bytes, k));
        }
        if last { return None; }
        f.seek(SeekFrom::Current(len as i64)).ok()?;
    }
}

// ---------------------------------------------------------------- title, artist, album, length
#[derive(Default, Clone)]
pub struct Info { pub title: String, pub artist: String, pub album: String, pub genre: String, pub seconds: u32 }

/// What the file says about itself; empty strings and 0 where it says nothing.
pub fn info(path: &Path) -> Info {
    let mut out = Info::default();
    let Ok(mut f) = std::fs::File::open(path) else { return out };
    let mut head = [0u8; 12];
    if f.read_exact(&mut head).is_err() { return out; }
    let _ = f.seek(SeekFrom::Start(0));
    if &head[4..8] == b"ftyp" { mp4_info(&mut f, &mut out); }
    else if &head[0..3] == b"ID3" { id3_info(&mut f, &mut out); }
    else if &head[0..4] == b"fLaC" { flac_info(&mut f, &mut out); }
    out
}

fn mp4_info(f: &mut std::fs::File, out: &mut Info) -> Option<()> {
    let end = f.metadata().ok()?.len();
    let moov = find_box(f, 0, end, b"moov", 0)?;
    if let Some(mvhd) = find_box(f, moov.0, moov.1, b"mvhd", 0) {
        f.seek(SeekFrom::Start(mvhd.0)).ok()?;
        let mut b = [0u8; 32];
        if f.read_exact(&mut b).is_ok() {
            let (scale, dur) = if b[0] == 1 { (u32::from_be_bytes([b[20], b[21], b[22], b[23]]) as u64, u64::from_be_bytes([b[24], b[25], b[26], b[27], b[28], b[29], b[30], b[31]])) }
                else { (u32::from_be_bytes([b[12], b[13], b[14], b[15]]) as u64, u32::from_be_bytes([b[16], b[17], b[18], b[19]]) as u64) };
            if scale > 0 { out.seconds = (dur / scale) as u32; }
        }
    }
    let udta = find_box(f, moov.0, moov.1, b"udta", 0)?;
    let meta = find_box(f, udta.0, udta.1, b"meta", 0)?;
    let ilst = find_box(f, meta.0 + 4, meta.1, b"ilst", 0)?;
    for (name, field) in [(b"\xa9nam", 0), (b"\xa9ART", 1), (b"\xa9alb", 2), (b"\xa9gen", 3)] {
        let Some(item) = find_box(f, ilst.0, ilst.1, name, 0) else { continue };
        let Some(data) = find_box(f, item.0, item.1, b"data", 0) else { continue };
        let len = (data.1 - data.0).saturating_sub(8).min(1024);
        f.seek(SeekFrom::Start(data.0 + 8)).ok()?;
        let mut b = vec![0u8; len as usize];
        if f.read_exact(&mut b).is_err() { continue; }
        let s = String::from_utf8_lossy(&b).trim().to_string();
        match field { 0 => out.title = s, 1 => out.artist = s, 2 => out.album = s, _ => out.genre = s }
    }
    Some(())
}

fn id3_text(fr: &[u8]) -> String {
    let Some((&enc, body)) = fr.split_first() else { return String::new() };
    let s = match enc {
        1 | 2 => {   // UTF-16, with or without a byte-order mark
            let (be, b) = if body.starts_with(&[0xff, 0xfe]) { (false, &body[2..]) } else if body.starts_with(&[0xfe, 0xff]) { (true, &body[2..]) } else { (enc == 2, body) };
            let units: Vec<u16> = b.chunks_exact(2).map(|c| if be { u16::from_be_bytes([c[0], c[1]]) } else { u16::from_le_bytes([c[0], c[1]]) }).collect();
            String::from_utf16_lossy(&units)
        }
        3 => String::from_utf8_lossy(body).to_string(),
        _ => body.iter().map(|&c| c as char).collect(),
    };
    s.trim_end_matches('\0').trim().to_string()
}
fn id3_info(f: &mut std::fs::File, out: &mut Info) -> Option<()> {
    let mut h = [0u8; 10];
    f.read_exact(&mut h).ok()?;
    let (ver, flags) = (h[3], h[5]);
    let total = syncsafe(&h[6..10]) as usize;
    if total == 0 || total > 64 << 20 { return None; }
    let mut tag = vec![0u8; total];
    f.read_exact(&mut tag).ok()?;
    let mut pos = 0usize;
    if flags & 0x40 != 0 { if tag.len() < 4 { return None; } pos = if ver >= 4 { syncsafe(&tag[0..4]) as usize } else { u32::from_be_bytes([tag[0], tag[1], tag[2], tag[3]]) as usize + 4 }; }
    while pos + 10 <= tag.len() {
        let id = &tag[pos..pos + 4];
        if id[0] == 0 { break; }
        let size = if ver >= 4 { syncsafe(&tag[pos + 4..pos + 8]) as usize } else { u32::from_be_bytes([tag[pos + 4], tag[pos + 5], tag[pos + 6], tag[pos + 7]]) as usize };
        let body = pos + 10;
        if body + size > tag.len() { break; }
        let fr = &tag[body..body + size];
        match id {
            b"TIT2" => out.title = id3_text(fr),
            b"TPE1" => out.artist = id3_text(fr),
            b"TALB" => out.album = id3_text(fr),
            b"TCON" => out.genre = id3_text(fr).trim_start_matches(|c: char| c == '(' || c.is_ascii_digit() || c == ')').trim().to_string(),
            b"TLEN" => out.seconds = (id3_text(fr).parse::<u64>().unwrap_or(0) / 1000) as u32,
            _ => {}
        }
        pos = body + size;
    }
    Some(())
}

fn flac_info(f: &mut std::fs::File, out: &mut Info) -> Option<()> {
    f.seek(SeekFrom::Start(4)).ok()?;
    loop {
        let mut h = [0u8; 4];
        f.read_exact(&mut h).ok()?;
        let last = h[0] & 0x80 != 0;
        let kind = h[0] & 0x7f;
        let len = ((h[1] as u64) << 16) | ((h[2] as u64) << 8) | h[3] as u64;
        if kind == 0 && len >= 18 {
            let mut b = vec![0u8; len as usize];
            f.read_exact(&mut b).ok()?;
            let rate = ((b[10] as u64) << 12) | ((b[11] as u64) << 4) | ((b[12] as u64) >> 4);
            let samples = ((b[13] as u64 & 0x0f) << 32) | ((b[14] as u64) << 24) | ((b[15] as u64) << 16) | ((b[16] as u64) << 8) | b[17] as u64;
            if rate > 0 { out.seconds = (samples / rate) as u32; }
        } else if kind == 4 {
            let mut b = vec![0u8; len as usize];
            f.read_exact(&mut b).ok()?;
            let rd = |i: usize| b.get(i..i + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]) as usize);
            let mut i = 0;
            let vl = rd(i)?; i += 4 + vl;
            let n = rd(i)?; i += 4;
            for _ in 0..n {
                if i + 4 > b.len() { break; }
                let Some(l) = rd(i) else { break }; i += 4;
                if i + l > b.len() { break; }
                let c = String::from_utf8_lossy(&b[i..i + l]).to_string(); i += l;
                let (k, v) = c.split_once('=').unwrap_or(("", ""));
                match k.to_ascii_uppercase().as_str() { "TITLE" => out.title = v.trim().into(), "ARTIST" => out.artist = v.trim().into(), "ALBUM" => out.album = v.trim().into(), "GENRE" => out.genre = v.trim().into(), _ => {} }
            }
        } else {
            f.seek(SeekFrom::Current(len as i64)).ok()?;
        }
        if last { return Some(()); }
    }
}
