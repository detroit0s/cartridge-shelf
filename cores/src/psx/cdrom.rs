//! The CD-ROM controller and the disc: the four ports with their index, the parameter, result
//! and data FIFOs, the interrupt flags and their acknowledgement, every command with its first
//! and (where the drive has one) second response at the documented delays, data sectors delivered
//! at the single or double speed rate in 800h or 924h form, XA-ADPCM sectors decoded and sent to
//! the SPU through the CD volume matrix, CD-DA playback, and the disc image: a .cue with its
//! .bin tracks (2352-byte raw or 2048-byte data), a bare .bin / .img, or a .iso.

use crate::prelude::*;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

const CPU_HZ: u64 = 33_868_800;
const SECTOR_1X: u64 = CPU_HZ / 75;

#[derive(Clone, Copy, PartialEq)]
pub enum TrackKind { Audio, Mode1, Mode2 }

pub struct Track { pub number: u8, pub kind: TrackKind, pub start: u32, pub end: u32, file: usize, file_offset: u64, sector_size: u64 }

/// The disc image: tracks and the files that hold them.
pub struct Disc { files: Vec<File>, pub tracks: Vec<Track>, pub total: u32 }

fn msf_to_lba(m: u32, s: u32, f: u32) -> u32 { (m * 60 + s) * 75 + f }
fn bcd(v: u32) -> u8 { (((v / 10) << 4) | (v % 10)) as u8 }
fn from_bcd(v: u8) -> u32 { ((v >> 4) as u32) * 10 + (v & 0xF) as u32 }

impl Disc {
    pub fn open(path: &Path) -> Option<Disc> {
        let ext = path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).unwrap_or_default();
        match ext.as_str() {
            "cue" => Disc::open_cue(path),
            "iso" => Disc::single(path, 2048, TrackKind::Mode1),
            "bin" | "img" => Disc::single(path, 2352, TrackKind::Mode2),
            _ => None,
        }
    }
    fn single(path: &Path, sector_size: u64, kind: TrackKind) -> Option<Disc> {
        let f = File::open(path).ok()?;
        let len = f.metadata().ok()?.len();
        let sectors = (len / sector_size) as u32;
        Some(Disc { files: vec![f], tracks: vec![Track { number: 1, kind, start: 150, end: 150 + sectors, file: 0, file_offset: 0, sector_size }], total: 150 + sectors })
    }
    fn open_cue(path: &Path) -> Option<Disc> {
        let text = std::fs::read_to_string(path).ok()?;
        let dir = path.parent().map(|p| p.to_path_buf()).unwrap_or_default();
        let mut files: Vec<File> = Vec::new(); let mut lens: Vec<u64> = Vec::new();
        let mut tracks: Vec<Track> = Vec::new();
        let mut cur_file: Option<usize> = None;
        let mut lba = 150u32;   // the lead-in and the 2-second pregap
        let mut file_sectors_used = 0u64;
        let mut pending: Option<(u8, TrackKind, u64)> = None;   // number, kind, sector size
        let mut index1_frames: Option<u64> = None; let mut index0_frames: Option<u64> = None;
        let finish = |tracks: &mut Vec<Track>, pending: &mut Option<(u8, TrackKind, u64)>, idx1: Option<u64>, idx0: Option<u64>, file: Option<usize>, lba: &mut u32, used: &mut u64, lens: &[u64]| {
            if let (Some((num, kind, size)), Some(file)) = (pending.take(), file) {
                let i1 = idx1.unwrap_or(0);
                let i0 = idx0.unwrap_or(i1);
                // the frames before index 1 within the file belong to this track's pregap
                let in_file_start = i1 * size;
                let pregap_in_file = i1.saturating_sub(i0);
                *lba += pregap_in_file as u32;
                let remaining = lens[file].saturating_sub(in_file_start) / size;
                let start = *lba;
                tracks.push(Track { number: num, kind, start, end: start + remaining as u32, file, file_offset: in_file_start, sector_size: size });
                *used = (lens[file] / size).max(*used);
                *lba = start + remaining as u32;
            }
        };
        let mut multi_file = false;
        for line in text.lines() {
            let line = line.trim();
            let mut parts = line.splitn(2, ' ');
            let key = parts.next().unwrap_or("").to_ascii_uppercase();
            let rest = parts.next().unwrap_or("").trim();
            match key.as_str() {
                "FILE" => {
                    finish(&mut tracks, &mut pending, index1_frames, index0_frames, cur_file, &mut lba, &mut file_sectors_used, &lens);
                    index1_frames = None; index0_frames = None;
                    let name = if let Some(q) = rest.strip_prefix('"') { q.split('"').next().unwrap_or("") } else { rest.split(' ').next().unwrap_or("") };
                    let p: PathBuf = dir.join(name);
                    let p = if p.exists() { p } else {
                        // the cue may name the file with a different case
                        std::fs::read_dir(&dir).ok().and_then(|d| d.flatten().map(|e| e.path()).find(|e| e.file_name().and_then(|n| n.to_str()).map(|n| n.eq_ignore_ascii_case(name)).unwrap_or(false))).unwrap_or(p)
                    };
                    let f = File::open(&p).ok()?;
                    lens.push(f.metadata().ok()?.len());
                    files.push(f);
                    if files.len() > 1 { multi_file = true; }
                    cur_file = Some(files.len() - 1);
                    file_sectors_used = 0;
                }
                "TRACK" => {
                    finish(&mut tracks, &mut pending, index1_frames, index0_frames, cur_file, &mut lba, &mut file_sectors_used, &lens);
                    index1_frames = None; index0_frames = None;
                    let mut p = rest.split_whitespace();
                    let num: u8 = p.next().and_then(|n| n.parse().ok()).unwrap_or(1);
                    let mode = p.next().unwrap_or("MODE2/2352").to_ascii_uppercase();
                    let (kind, size) = if mode.starts_with("AUDIO") { (TrackKind::Audio, 2352) } else if mode.starts_with("MODE1/2048") { (TrackKind::Mode1, 2048) } else if mode.starts_with("MODE1") { (TrackKind::Mode1, 2352) } else if mode.starts_with("MODE2/2336") { (TrackKind::Mode2, 2336) } else { (TrackKind::Mode2, 2352) };
                    pending = Some((num, kind, size));
                }
                "INDEX" => {
                    let mut p = rest.split_whitespace();
                    let idx: u32 = p.next().and_then(|n| n.parse().ok()).unwrap_or(1);
                    let msf: Vec<u32> = p.next().unwrap_or("0:0:0").split(':').filter_map(|n| n.parse().ok()).collect();
                    if msf.len() == 3 {
                        let frames = msf_to_lba(msf[0], msf[1], msf[2]) as u64;
                        if idx == 1 { index1_frames = Some(frames); } else if idx == 0 { index0_frames = Some(frames); }
                    }
                }
                "PREGAP" => {
                    let msf: Vec<u32> = rest.split(':').filter_map(|n| n.parse().ok()).collect();
                    if msf.len() == 3 { lba += msf_to_lba(msf[0], msf[1], msf[2]); }
                }
                _ => {}
            }
        }
        finish(&mut tracks, &mut pending, index1_frames, index0_frames, cur_file, &mut lba, &mut file_sectors_used, &lens);
        if tracks.is_empty() { return None; }
        // in a single-file cue the tracks follow each other inside the file: their ends are the next starts
        if !multi_file {
            let n = tracks.len();
            for i in 0..n - 1 { let next_off = tracks[i + 1].file_offset; let size = tracks[i].sector_size; tracks[i].end = tracks[i].start + ((next_off - tracks[i].file_offset) / size) as u32; }
            // positions were advanced by whole-file lengths above; recompute the starts from the file offsets
            let mut lba0 = tracks[0].start;
            for i in 0..n { let size = tracks[i].sector_size; let len = if i + 1 < n { (tracks[i + 1].file_offset - tracks[i].file_offset) / size } else { lens[0].saturating_sub(tracks[i].file_offset) / size }; tracks[i].start = lba0; tracks[i].end = lba0 + len as u32; lba0 += len as u32; if i + 1 < n { let gap = (tracks[i + 1].start as i64 - lba0 as i64).max(0); let _ = gap; } }
        }
        let total = tracks.last().map(|t| t.end).unwrap_or(150);
        Some(Disc { files, tracks, total })
    }
    pub fn track_at(&self, lba: u32) -> Option<&Track> { self.tracks.iter().find(|t| lba >= t.start && lba < t.end).or_else(|| self.tracks.iter().rev().find(|t| lba >= t.start)) }
    /// A raw 2352-byte sector by absolute position (including the 150-sector lead-in).
    pub fn read(&mut self, lba: u32, out: &mut [u8; 2352]) -> bool {
        let Some(t) = self.track_at(lba) else { return false };
        if lba < t.start || lba >= t.end { return false; }
        let (file, off, size, kind) = (t.file, t.file_offset + (lba - t.start) as u64 * t.sector_size, t.sector_size, t.kind);
        let f = &mut self.files[file];
        if f.seek(SeekFrom::Start(off)).is_err() { return false; }
        match size {
            2352 => f.read_exact(out).is_ok(),
            2336 => { out[..16].fill(0); Self::header(out, lba, 2); f.read_exact(&mut out[16..]).is_ok() }
            _ => {
                out.fill(0);
                Self::header(out, lba, if kind == TrackKind::Mode2 { 2 } else { 1 });
                if kind == TrackKind::Mode2 { out[16..24].copy_from_slice(&[0, 0, 8, 0, 0, 0, 8, 0]); f.read_exact(&mut out[24..24 + 2048]).is_ok() } else { f.read_exact(&mut out[16..16 + 2048]).is_ok() }
            }
        }
    }
    fn header(out: &mut [u8; 2352], lba: u32, mode: u8) {
        out[0] = 0; for i in 1..11 { out[i] = 0xFF; } out[11] = 0;
        out[12] = bcd(lba / 75 / 60); out[13] = bcd(lba / 75 % 60); out[14] = bcd(lba % 75); out[15] = mode;
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Ev { First(u8), Second(u8), Sector }

crate::snap_struct!(Cdrom {
    index, params, results, data, data_pos, irq_enable, irq_flag, stat, mode, setloc, seek_target, lba, reading, playing, read_double, events, queued,
    filter_file, filter_channel, vol, vol_pending, mute, xa_old, xa_frac, want_data, id_response, timeline,
});
pub struct Cdrom {
    pub disc: Option<Disc>,
    index: u8,
    params: Vec<u8>,
    results: Vec<u8>,
    data: Vec<u8>, data_pos: usize,
    irq_enable: u8, irq_flag: u8,
    stat: u8, mode: u8,
    setloc: u32, seek_target: u32, lba: u32,
    reading: bool, playing: bool, read_double: bool,
    /// (when, kind) pending in CPU cycles on the controller's own timeline.
    events: Vec<(u64, u8, u8)>,
    /// Responses waiting for an acknowledgement: (interrupt, results).
    queued: Vec<(u8, Vec<u8>)>,
    filter_file: u8, filter_channel: u8,
    vol: [u8; 4], vol_pending: [u8; 4], mute: bool,
    xa_old: [(i32, i32); 2],
    xa_frac: u32,
    want_data: bool,
    id_response: u8,
    timeline: u64,
    pub irq: bool,
    /// Sector read just now (raw), for the sound side.
    sector: Vec<u8>,
}

impl Cdrom {
    pub fn new(disc: Option<Disc>) -> Cdrom {
        Cdrom {
            disc, index: 0, params: Vec::new(), results: Vec::new(), data: Vec::new(), data_pos: 0, irq_enable: 0, irq_flag: 0,
            stat: 0x10, mode: 0, setloc: 150, seek_target: 150, lba: 150, reading: false, playing: false, read_double: false,
            events: Vec::new(), queued: Vec::new(), filter_file: 0, filter_channel: 0, vol: [0x80, 0, 0x80, 0], vol_pending: [0x80, 0, 0x80, 0], mute: false,
            xa_old: [(0, 0); 2], xa_frac: 0, want_data: false, id_response: 0, timeline: 0, irq: false, sector: vec![0; 2352],
        }
    }
    pub fn has_disc(&self) -> bool { self.disc.is_some() }

    fn schedule(&mut self, delay: u64, kind: Ev) {
        let (k, arg) = match kind { Ev::First(c) => (0, c), Ev::Second(c) => (1, c), Ev::Sector => (2, 0) };
        self.events.push((self.timeline + delay, k, arg));
    }
    fn respond(&mut self, irq: u8, results: &[u8]) {
        if self.irq_flag != 0 { self.queued.push((irq, results.to_vec())); return; }
        self.results = results.to_vec();
        self.irq_flag = irq;
        if self.irq_enable & irq != 0 { self.irq = true; }
    }
    fn motor_on(&self) -> bool { self.stat & 2 != 0 }

    // ---- the ports
    pub fn read(&mut self, port: u32) -> u8 {
        match port & 3 {
            0 => {
                let busy = self.events.iter().any(|e| e.1 == 0);
                self.index | ((self.params.is_empty() as u8) << 3) | ((self.params.len() < 16) as u8) << 4 | ((!self.results.is_empty() as u8) << 5) | ((self.data_pos < self.data.len()) as u8) << 6 | (busy as u8) << 7
            }
            1 => { if self.results.is_empty() { 0 } else { self.results.remove(0) } }
            2 => self.read_data_byte(),
            _ => match self.index & 1 { 0 => self.irq_enable | 0xE0, _ => self.irq_flag | 0xE0 },
        }
    }
    pub fn read_data_byte(&mut self) -> u8 {
        if !self.want_data || self.data.is_empty() { return 0; }
        if self.data_pos < self.data.len() { let v = self.data[self.data_pos]; self.data_pos += 1; v } else {
            let pad = if self.data.len() == 0x924 { self.data.len() - 4 } else { self.data.len() - 8 };
            self.data[pad]
        }
    }
    /// A data word for DMA channel 3.
    pub fn read_data_word(&mut self) -> u32 {
        let b = [self.read_data_byte(), self.read_data_byte(), self.read_data_byte(), self.read_data_byte()];
        u32::from_le_bytes(b)
    }
    pub fn write(&mut self, port: u32, v: u8) {
        match (port & 3, self.index) {
            (0, _) => self.index = v & 3,
            (1, 0) => self.command(v),
            (1, 1) => {}   // sound map data
            (1, 2) => {}   // sound map coding info
            (1, 3) => self.vol_pending[2] = v,
            (2, 0) => { if self.params.len() < 16 { self.params.push(v); } }
            (2, 1) => self.irq_enable = v & 0x1F,
            (2, 2) => self.vol_pending[0] = v,
            (2, 3) => self.vol_pending[3] = v,
            (3, 0) => {
                self.want_data = v & 0x80 != 0;
                if !self.want_data { self.data_pos = self.data.len(); }
            }
            (3, 1) => {
                self.irq_flag &= !(v & 0x1F);
                if v & 0x40 != 0 { self.params.clear(); }
                if self.irq_flag == 0 {
                    self.irq = false;
                    if !self.queued.is_empty() { let (i, r) = self.queued.remove(0); self.results = r; self.irq_flag = i; if self.irq_enable & i != 0 { self.irq = true; } }
                }
            }
            (3, 2) => self.vol_pending[1] = v,
            (3, 3) => { self.mute = v & 1 != 0; if v & 0x20 != 0 { self.vol = self.vol_pending; } }
            _ => {}
        }
    }

    fn command(&mut self, cmd: u8) {
        // the controller takes about 50 000 cycles to answer
        let delay = match cmd { 0x0A => 0x13CCE, 0x1E => 0x13CCE, _ => 0xC4E1 };
        self.schedule(delay, Ev::First(cmd));
    }
    fn error(&mut self, code: u8) { let s = self.stat | 1; self.respond(5, &[s, code]); self.params.clear(); }

    fn first_response(&mut self, cmd: u8) {
        let p: Vec<u8> = core::mem::take(&mut self.params);
        if self.disc.is_none() && matches!(cmd, 0x02 | 0x03 | 0x06 | 0x1B | 0x15 | 0x16 | 0x13 | 0x14 | 0x10 | 0x11) { self.error(0x80); return; }
        match cmd {
            0x01 => { let s = self.stat; self.respond(3, &[s]); self.stat &= !0x10; }
            0x02 => {
                if p.len() < 3 { self.error(0x20); return; }
                let (m, s, f) = (from_bcd(p[0]), from_bcd(p[1]), from_bcd(p[2]));
                if s >= 60 || f >= 75 || p.iter().any(|&b| b & 0xF > 9 || b >> 4 > 9) { self.error(0x10); return; }
                self.setloc = msf_to_lba(m, s, f);
                let st = self.stat; self.respond(3, &[st]);
            }
            0x03 => {
                self.stat = (self.stat & !0x60) | 0x82; self.reading = false; self.playing = true;
                if let Some(track) = p.first().copied().filter(|&t| t != 0) {
                    if let Some(d) = &self.disc { if let Some(t) = d.tracks.iter().find(|t| t.number == from_bcd(track) as u8) { self.setloc = t.start; } }
                }
                self.lba = self.setloc;
                let st = self.stat; self.respond(3, &[st]);
                self.events.retain(|e| e.1 != 2);
                self.schedule(self.sector_period(), Ev::Sector);
            }
            0x06 | 0x1B => {
                self.stat = (self.stat & !0xE0) | 0x22; self.reading = true; self.playing = false;
                let st = self.stat; self.respond(3, &[st]);
                self.lba = self.setloc;
                self.events.retain(|e| e.1 != 2);
                self.schedule(self.seek_time(self.setloc) + self.sector_period(), Ev::Sector);
            }
            0x07 => { if self.motor_on() { self.error(0x20); return; } let st = self.stat; self.respond(3, &[st]); self.stat |= 2; self.schedule(0x20000, Ev::Second(cmd)); }
            0x08 => { self.stat &= !0xE0; self.reading = false; self.playing = false; self.events.retain(|e| e.1 != 2); let st = self.stat; self.respond(3, &[st]); self.schedule(if self.read_double { 0x18A6076 } else { 0xD38ACA }, Ev::Second(cmd)); }
            0x09 => {
                let was = self.reading || self.playing;
                let st = self.stat; self.respond(3, &[st]);
                self.reading = false; self.playing = false; self.events.retain(|e| e.1 != 2);
                self.schedule(if !was { 0x1DF2 } else if self.read_double { 0x10BD93 } else { 0x21181C }, Ev::Second(cmd));
            }
            0x0A => {
                self.mode = 0x20; self.stat = 0x02; self.reading = false; self.playing = false; self.events.retain(|e| e.1 != 2);
                let st = self.stat; self.respond(3, &[st]); self.schedule(0x20000, Ev::Second(cmd));
            }
            0x0B => { self.mute = true; let st = self.stat; self.respond(3, &[st]); }
            0x0C => { self.mute = false; let st = self.stat; self.respond(3, &[st]); }
            0x0D => { if p.len() < 2 { self.error(0x20); return; } self.filter_file = p[0]; self.filter_channel = p[1]; let st = self.stat; self.respond(3, &[st]); }
            0x0E => { if p.is_empty() { self.error(0x20); return; } self.mode = p[0]; self.read_double = p[0] & 0x80 != 0; let st = self.stat; self.respond(3, &[st]); }
            0x0F => { let r = [self.stat, self.mode, 0, self.filter_file, self.filter_channel]; self.respond(3, &r); }
            0x10 => { let s = self.sector.clone(); self.respond(3, &s[12..20]); }
            0x11 => {
                let lba = self.lba;
                let (track, rel) = match self.disc.as_ref().and_then(|d| d.track_at(lba)) { Some(t) => (t.number, lba.saturating_sub(t.start)), None => (1, lba.saturating_sub(150)) };
                let r = [bcd(track as u32), 1, bcd(rel / 75 / 60), bcd(rel / 75 % 60), bcd(rel % 75), bcd(lba / 75 / 60), bcd(lba / 75 % 60), bcd(lba % 75)];
                self.respond(3, &r);
            }
            0x12 => { if p.first() == Some(&0) { self.error(0x10); return; } let st = self.stat; self.respond(3, &[st]); self.schedule(0x20000, Ev::Second(cmd)); }
            0x13 => { let (first, last) = self.disc.as_ref().map(|d| (d.tracks.first().map(|t| t.number).unwrap_or(1), d.tracks.last().map(|t| t.number).unwrap_or(1))).unwrap_or((1, 1)); let r = [self.stat, bcd(first as u32), bcd(last as u32)]; self.respond(3, &r); }
            0x14 => {
                let t = p.first().map(|&b| from_bcd(b)).unwrap_or(0);
                let lba = match (&self.disc, t) { (Some(d), 0) => d.total, (Some(d), n) => match d.tracks.iter().find(|tr| tr.number as u32 == n) { Some(tr) => tr.start, None => { self.error(0x10); return; } }, _ => 150 };
                let r = [self.stat, bcd(lba / 75 / 60), bcd(lba / 75 % 60)]; self.respond(3, &r);
            }
            0x15 | 0x16 => {
                self.stat = (self.stat & !0xE0) | 0x42; self.reading = false; self.playing = false; self.events.retain(|e| e.1 != 2);
                let st = self.stat; self.respond(3, &[st]);
                self.seek_target = self.setloc;
                self.schedule(self.seek_time(self.setloc), Ev::Second(cmd));
            }
            0x19 => match p.first() {
                Some(0x20) => self.respond(3, &[0x94, 0x09, 0x19, 0xC0]),
                Some(0x04) | Some(0x05) => { let st = self.stat; self.respond(3, &[st]); }
                _ => self.error(0x10),
            },
            0x1A => { let st = self.stat; self.respond(3, &[st]); self.schedule(0x4A00, Ev::Second(cmd)); }
            0x1C => { let st = self.stat; self.respond(3, &[st]); self.mode = 0; }
            0x1E => { let st = self.stat; self.respond(3, &[st]); self.schedule(0x40000, Ev::Second(cmd)); }
            0x00 | 0x17 | 0x18 | 0x20..=0xFF => self.error(0x40),
            _ => self.error(0x40),
        }
    }
    fn second_response(&mut self, cmd: u8) {
        match cmd {
            0x1A => {
                if self.disc.is_none() { self.respond(5, &[0x08, 0x40, 0, 0, 0, 0, 0, 0]); return; }
                let st = self.stat;
                let audio_only = self.disc.as_ref().map(|d| d.tracks.iter().all(|t| t.kind == TrackKind::Audio)).unwrap_or(false);
                if audio_only { self.respond(5, &[st | 0x08, 0x90, 0, 0, 0, 0, 0, 0]); return; }
                self.respond(2, &[st, 0x00, 0x20, 0x00, b'S', b'C', b'E', self.region_letter()]);
            }
            0x15 | 0x16 => { self.lba = self.seek_target; self.stat &= !0x40; let st = self.stat; self.respond(2, &[st]); }
            0x08 => { self.stat &= !2; let st = self.stat; self.respond(2, &[st]); }
            0x09 => { self.stat &= !0xE0; let st = self.stat; self.respond(2, &[st]); }
            _ => { let st = self.stat; self.respond(2, &[st]); }
        }
    }
    fn region_letter(&self) -> u8 { b'A' }
    fn sector_period(&self) -> u64 { if self.read_double { SECTOR_1X / 2 } else { SECTOR_1X } }
    fn seek_time(&self, target: u32) -> u64 {
        let dist = (target as i64 - self.lba as i64).unsigned_abs();
        0x30000 + dist.min(400_000) * 8
    }

    /// One sector arrives from the drive.
    fn sector_event(&mut self, spu: &mut super::spu::Spu) {
        if !(self.reading || self.playing) { return; }
        let lba = self.lba;
        let mut raw = [0u8; 2352];
        let ok = self.disc.as_mut().map(|d| d.read(lba, &mut raw)).unwrap_or(false);
        if !ok {
            // end of the disc
            self.reading = false; self.playing = false; self.stat &= !0xE0;
            let st = self.stat; self.respond(4, &[st]);
            return;
        }
        self.lba += 1;
        self.schedule(self.sector_period(), Ev::Sector);
        let track_kind = self.disc.as_ref().and_then(|d| d.track_at(lba)).map(|t| t.kind).unwrap_or(TrackKind::Mode2);
        if self.playing {
            if track_kind == TrackKind::Audio && !self.mute {
                for i in 0..588 { let l = i16::from_le_bytes([raw[i * 4], raw[i * 4 + 1]]) as i32; let r = i16::from_le_bytes([raw[i * 4 + 2], raw[i * 4 + 3]]) as i32; self.push_cd(spu, l, r); }
            }
            if self.mode & 4 != 0 && lba % 10 == 0 { let st = self.stat; let rel = lba.saturating_sub(150); let r = [st, 1, 1, bcd(rel / 75 / 60), bcd(rel / 75 % 60), bcd(rel % 75), 0, 0]; self.respond(1, &r); }
            return;
        }
        self.sector.copy_from_slice(&raw);
        // XA audio sectors go to the sound side
        let submode = raw[18]; let coding = raw[19];
        if self.mode & 0x40 != 0 && raw[15] == 2 && submode & 0x44 == 0x44 {
            let pass = self.mode & 8 == 0 || (raw[16] == self.filter_file && raw[17] == self.filter_channel);
            if pass { if !self.mute { self.decode_xa(spu, &raw, coding); } return; }
            if self.mode & 8 != 0 { return; }
        }
        // a data sector
        let st = self.stat;
        if self.mode & 0x20 != 0 { self.data = raw[12..12 + 0x924].to_vec(); } else { self.data = raw[24..24 + 0x800].to_vec(); }
        self.data_pos = 0;
        self.respond(1, &[st]);
    }
    fn push_cd(&mut self, spu: &mut super::spu::Spu, l: i32, r: i32) {
        let v = |x: u8| x as i32;
        let (ll, lr, rr, rl) = (v(self.vol[0]), v(self.vol[1]), v(self.vol[2]), v(self.vol[3]));
        let out_l = ((l * ll + r * rl) >> 7).clamp(-32768, 32767);
        let out_r = ((r * rr + l * lr) >> 7).clamp(-32768, 32767);
        spu.push_cd(out_l as i16, out_r as i16);
    }
    /// XA-ADPCM: 18 sound groups of 128 bytes, 4- or 8-bit, mono or stereo, 37.8 or 18.9 kHz,
    /// decoded and resampled to 44.1 kHz.
    fn decode_xa(&mut self, spu: &mut super::spu::Spu, raw: &[u8; 2352], coding: u8) {
        let stereo = coding & 1 != 0; let rate = if coding & 4 != 0 { 18900u32 } else { 37800 }; let bits8 = coding & 0x10 != 0;
        let mut samples: Vec<(i32, i32)> = Vec::with_capacity(4032);
        let mut mono_last = 0i32;
        for g in 0..18 {
            let group = &raw[24 + g * 128..24 + (g + 1) * 128];
            let units = if bits8 { 4 } else { 8 };
            for u in 0..units {
                let param = if bits8 { group[4 + u] } else { group[u + if u >= 4 { 4 } else { 0 }] };
                let shift = { let s = (param & 0xF) as i32; if s > 12 { 9 } else { s } };
                let filter = ((param >> 4) & 3) as usize;
                let ch = if stereo { u & 1 } else { 0 };
                let (mut old, mut older) = self.xa_old[ch];
                let mut unit_samples = [0i32; 28];
                for i in 0..28 {
                    let nib: u32 = if bits8 { group[16 + i * 4 + u] as u32 } else { let b = group[16 + i * 4 + u / 2]; if u & 1 == 0 { (b & 0xF) as u32 } else { (b >> 4) as u32 } };
                    let mut s = if bits8 { ((nib << 8) as i16 as i32) >> shift } else { ((nib << 12) as i16 as i32) >> shift };
                    s += (old * K0[filter] + older * K1[filter] + 32) >> 6;
                    let s = s.clamp(-32768, 32767);
                    unit_samples[i] = s; older = old; old = s;
                }
                self.xa_old[ch] = (old, older);
                if stereo {
                    if u & 1 == 0 { for &s in &unit_samples { samples.push((s, 0)); } }
                    else { let base = samples.len() - 28; for (i, &s) in unit_samples.iter().enumerate() { samples[base + i].1 = s; } }
                } else {
                    for &s in &unit_samples { samples.push((s, s)); }
                }
                mono_last = old;
            }
        }
        let _ = mono_last;
        // resample to 44.1 kHz
        let step = (rate as u64 * 65536 / 44100) as u32;
        let mut pos = self.xa_frac;
        let mut i = 0usize;
        while i < samples.len() {
            let (l, r) = samples[i];
            let next = samples.get(i + 1).copied().unwrap_or((l, r));
            let f = (pos & 0xFFFF) as i32;
            let ol = l + (((next.0 - l) * f) >> 16); let or = r + (((next.1 - r) * f) >> 16);
            self.push_cd(spu, ol, or);
            pos += step;
            i += (pos >> 16) as usize; pos &= 0xFFFF;
        }
        self.xa_frac = pos;
    }

    /// Advances the controller by `cycles` CPU cycles.
    pub fn run(&mut self, cycles: u64, spu: &mut super::spu::Spu) {
        self.timeline += cycles;
        if self.events.is_empty() { return; }
        loop {
            let Some(idx) = self.events.iter().enumerate().filter(|(_, e)| e.0 <= self.timeline).min_by_key(|(_, e)| e.0).map(|(i, _)| i) else { break };
            let (_, kind, arg) = self.events.remove(idx);
            match kind { 0 => self.first_response(arg), 1 => self.second_response(arg), _ => self.sector_event(spu) }
        }
    }
}

static K0: [i32; 5] = [0, 60, 115, 98, 122];
static K1: [i32; 5] = [0, 0, -52, -55, -60];
