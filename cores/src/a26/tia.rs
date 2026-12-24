//! The Atari 2600's TIA: a line of 228 colour clocks (68 of blanking, 160 of picture) drawn one
//! clock at a time as the program races the beam; the 40-bit playfield with its reflect and score
//! modes, two players with copies, stretching, reflection and delayed graphics, two missiles, the
//! ball, the priority order, the fifteen collision bits, horizontal motion with its 8-pixel bar,
//! VSYNC and VBLANK, the paddle and button inputs, and the two sound channels with their polynomial
//! counters. 128 NTSC colours.

use crate::prelude::*;

pub const W: usize = 160;
pub const LINE_CLOCKS: u32 = 228;
const HBLANK: u32 = 68;

crate::snap_struct!(Tia {
    hclock, line, vsync, vblank, colubk, colupf, colup, ctrlpf, pf, nusiz, refp, grp, grp_old, enam, enabl, enabl_old, vdelp, vdelbl, resmp, pos_p, pos_m, pos_bl, hm_p, hm_m, hm_bl,
    hmove_line, cx, inpt, audc, audf, audv, div_cnt, p4, p5, p9, outvol, snd_acc,
});
pub struct Tia {
    pub hclock: u32,
    /// scanline since the end of VSYNC
    pub line: u32,
    pub vsync: bool,
    pub vblank: u8,
    colubk: u8, colupf: u8, colup: [u8; 2],
    ctrlpf: u8,
    pf: u32,
    nusiz: [u8; 2],
    refp: [bool; 2],
    grp: [u8; 2], grp_old: [u8; 2],
    enam: [bool; 2],
    enabl: bool, enabl_old: bool,
    vdelp: [bool; 2], vdelbl: bool,
    resmp: [bool; 2],
    pos_p: [u8; 2], pos_m: [u8; 2], pos_bl: u8,
    hm_p: [i8; 2], hm_m: [i8; 2], hm_bl: i8,
    hmove_line: bool,
    cx: u16,
    pub inpt: [u8; 6],
    audc: [u8; 2], audf: [u8; 2], audv: [u8; 2],
    div_cnt: [u8; 2], p4: [u8; 2], p5: [u8; 2], p9: [u16; 2], outvol: [u8; 2],
    snd_acc: u32,
    /// the line being drawn (colour indexes)
    pub scan: Vec<u8>,
    /// the finished picture, RGBA, 160 x `H` lines
    pub fb: Vec<u8>,
    pub work: Vec<u8>,
    pub skip: bool,
    pub audio: Vec<f32>,
}

pub const H: usize = 210;
/// The first scanline after VSYNC that reaches the picture.
const TOP: u32 = 30;

/// The NTSC palette: hue in the high nibble (0 grey, then gold round the wheel to orange-green), luminance in bits 1-3.
pub fn palette(c: u8) -> [u8; 4] {
    let hue = (c >> 4) as f32;
    let lum = ((c >> 1) & 7) as f32;
    let v = 0.14 + lum * 0.115;
    if hue == 0.0 { let g = (v * 255.0) as u8; return [g, g, g, 255]; }
    let angle = (60.0 - (hue - 1.0) * 24.0 + 360.0) % 360.0;
    let s = 0.55 - lum * 0.04;
    let c1 = v * s;
    let x = c1 * (1.0 - ((angle / 60.0) % 2.0 - 1.0).abs());
    let m = v - c1;
    let (r, g, b) = match (angle / 60.0) as u32 { 0 => (c1, x, 0.0), 1 => (x, c1, 0.0), 2 => (0.0, c1, x), 3 => (0.0, x, c1), 4 => (x, 0.0, c1), _ => (c1, 0.0, x) };
    [((r + m).min(1.0) * 255.0) as u8, ((g + m).min(1.0) * 255.0) as u8, ((b + m).min(1.0) * 255.0) as u8, 255]
}

/// Player copy offsets per NUSIZ and the size multiplier.
fn copies(nusiz: u8) -> (&'static [u8], u8) {
    match nusiz & 7 { 0 => (&[0], 1), 1 => (&[0, 16], 1), 2 => (&[0, 32], 1), 3 => (&[0, 16, 32], 1), 4 => (&[0, 64], 1), 5 => (&[0], 2), 6 => (&[0, 32, 64], 1), _ => (&[0], 4) }
}

impl Tia {
    pub fn new() -> Tia {
        Tia {
            hclock: 0, line: 0, vsync: false, vblank: 0, colubk: 0, colupf: 0, colup: [0; 2], ctrlpf: 0, pf: 0, nusiz: [0; 2], refp: [false; 2], grp: [0; 2], grp_old: [0; 2], enam: [false; 2], enabl: false, enabl_old: false,
            vdelp: [false; 2], vdelbl: false, resmp: [false; 2], pos_p: [0; 2], pos_m: [0; 2], pos_bl: 0, hm_p: [0; 2], hm_m: [0; 2], hm_bl: 0, hmove_line: false, cx: 0, inpt: [0x80, 0x80, 0x80, 0x80, 0x80, 0x80],
            audc: [0; 2], audf: [0; 2], audv: [0; 2], div_cnt: [0; 2], p4: [0; 2], p5: [0; 2], p9: [0; 2], outvol: [0; 2], snd_acc: 0,
            scan: vec![0; W], fb: vec![0; W * H * 4], work: vec![0; W * H * 4], skip: false, audio: Vec::with_capacity(4096),
        }
    }

    pub fn read(&mut self, a: u16) -> u8 {
        match a & 0xF {
            0x0 => (self.cx & 0x8000 != 0) as u8 * 0x80 | (self.cx & 0x4000 != 0) as u8 * 0x40,   // CXM0P: M0-P1, M0-P0
            0x1 => (self.cx & 0x2000 != 0) as u8 * 0x80 | (self.cx & 0x1000 != 0) as u8 * 0x40,   // CXM1P: M1-P0, M1-P1
            0x2 => (self.cx & 0x0800 != 0) as u8 * 0x80 | (self.cx & 0x0400 != 0) as u8 * 0x40,   // CXP0FB: P0-PF, P0-BL
            0x3 => (self.cx & 0x0200 != 0) as u8 * 0x80 | (self.cx & 0x0100 != 0) as u8 * 0x40,   // CXP1FB
            0x4 => (self.cx & 0x0080 != 0) as u8 * 0x80 | (self.cx & 0x0040 != 0) as u8 * 0x40,   // CXM0FB
            0x5 => (self.cx & 0x0020 != 0) as u8 * 0x80 | (self.cx & 0x0010 != 0) as u8 * 0x40,   // CXM1FB
            0x6 => (self.cx & 0x0008 != 0) as u8 * 0x80,                                            // CXBLPF
            0x7 => (self.cx & 0x0004 != 0) as u8 * 0x80 | (self.cx & 0x0002 != 0) as u8 * 0x40,   // CXPPMM: P0-P1, M0-M1
            0x8..=0xD => self.inpt[(a & 0xF) as usize - 8],
            _ => 0,
        }
    }
    /// Returns true for a WSYNC (the CPU waits for the end of the line).
    pub fn write(&mut self, a: u16, v: u8) -> bool {
        match a & 0x3F {
            0x00 => { let on = v & 2 != 0; if on && !self.vsync { self.vsync_started(); } self.vsync = on; }
            0x01 => self.vblank = v,
            0x02 => return true,
            0x03 => { self.hclock = 0; }
            0x04 | 0x05 => self.nusiz[(a & 1) as usize] = v,
            0x06 | 0x07 => self.colup[(a & 1) as usize] = v & 0xFE,
            0x08 => self.colupf = v & 0xFE,
            0x09 => self.colubk = v & 0xFE,
            0x0A => self.ctrlpf = v,
            0x0B | 0x0C => self.refp[(a & 1) as usize] = v & 8 != 0,
            0x0D => self.pf = (self.pf & !0xF) | ((v >> 4) as u32).reverse_bits() >> 28,
            0x0E => self.pf = (self.pf & !0xFF0) | (v as u32) << 4,
            0x0F => self.pf = (self.pf & !0xFF000) | ((v as u32).reverse_bits() >> 24) << 12,
            0x10 | 0x11 => self.pos_p[(a & 1) as usize] = self.respos(5, 3),
            0x12 | 0x13 => self.pos_m[(a & 1) as usize] = self.respos(4, 2),
            0x14 => self.pos_bl = self.respos(4, 2),
            0x15 | 0x16 => { let c = (a & 1) as usize; self.audc[c] = v & 0xF; self.sound_reset(c); }
            0x17 | 0x18 => { let c = (a & 1) as usize; self.audf[c] = v & 0x1F; self.sound_reset(c); }
            0x19 | 0x1A => self.audv[(a & 1) as usize] = v & 0xF,
            0x1B => { self.grp[0] = v; self.grp_old[1] = self.grp[1]; }
            0x1C => { self.grp[1] = v; self.grp_old[0] = self.grp[0]; self.enabl_old = self.enabl; }
            0x1D | 0x1E => self.enam[(a & 1) as usize] = v & 2 != 0,
            0x1F => self.enabl = v & 2 != 0,
            0x20 | 0x21 => self.hm_p[(a & 1) as usize] = (v as i8) >> 4,
            0x22 | 0x23 => self.hm_m[(a & 1) as usize] = (v as i8) >> 4,
            0x24 => self.hm_bl = (v as i8) >> 4,
            0x25 | 0x26 => self.vdelp[(a & 1) as usize] = v & 1 != 0,
            0x27 => self.vdelbl = v & 1 != 0,
            0x28 | 0x29 => { let p = (a & 1) as usize; self.resmp[p] = v & 2 != 0; if self.resmp[p] { self.pos_m[p] = (self.pos_p[p] + if self.nusiz[p] & 7 == 5 { 6 } else if self.nusiz[p] & 7 == 7 { 10 } else { 3 }) % 160; } }
            0x2A => {   // HMOVE
                self.hmove_line = true;
                for p in 0..2 { self.pos_p[p] = Self::moved(self.pos_p[p], self.hm_p[p]); self.pos_m[p] = Self::moved(self.pos_m[p], self.hm_m[p]); }
                self.pos_bl = Self::moved(self.pos_bl, self.hm_bl);
            }
            0x2B => { self.hm_p = [0; 2]; self.hm_m = [0; 2]; self.hm_bl = 0; }
            0x2C => self.cx = 0,
            _ => {}
        }
        false
    }
    fn respos(&self, visible_offset: u32, blank_pos: u8) -> u8 { if self.hclock < HBLANK { blank_pos } else { ((self.hclock - HBLANK + visible_offset) % 160) as u8 } }
    fn moved(pos: u8, hm: i8) -> u8 { ((pos as i32 - hm as i32).rem_euclid(160)) as u8 }
    fn vsync_started(&mut self) {
        // a frame is complete: present the picture
        if !self.skip { self.fb.copy_from_slice(&self.work); }
        self.line = 0;
    }

    // ---- pixels
    fn object_bits(&self, x: u32) -> (bool, bool, bool, bool, bool, bool) {   // p0 p1 m0 m1 bl pf
        let mut r = (false, false, false, false, false, false);
        for p in 0..2 {
            let (offs, size) = copies(self.nusiz[p]);
            let g = if self.vdelp[p] { self.grp_old[p] } else { self.grp[p] };
            let d = (x + 160 - self.pos_p[p] as u32) % 160;
            let mut on = false;
            if g != 0 {
                for &o in offs {
                    let o = o as u32;
                    if d >= o && d < o + 8 * size as u32 {
                        let bit = ((d - o) / size as u32) as u8;
                        on |= if self.refp[p] { g & 1 << bit != 0 } else { g & 0x80 >> bit != 0 };
                    }
                }
            }
            if p == 0 { r.0 = on } else { r.1 = on }
            if self.enam[p] && !self.resmp[p] {
                let width = 1u32 << ((self.nusiz[p] >> 4) & 3);
                let dm = (x + 160 - self.pos_m[p] as u32) % 160;
                let mut mon = false;
                for &o in offs { let o = o as u32; if dm >= o && dm < o + width { mon = true; } }
                if p == 0 { r.2 = mon } else { r.3 = mon }
            }
        }
        if if self.vdelbl { self.enabl_old } else { self.enabl } {
            let width = 1u32 << ((self.ctrlpf >> 4) & 3);
            r.4 = (x + 160 - self.pos_bl as u32) % 160 < width;
        }
        let i = x / 4;
        let bit = if i < 20 { i } else if self.ctrlpf & 1 != 0 { 39 - i } else { i - 20 };
        r.5 = self.pf & 1 << bit != 0;
        r
    }
    /// One colour clock.
    #[inline]
    fn clock(&mut self) {
        if self.hclock >= HBLANK {
            let x = self.hclock - HBLANK;
            let (p0, p1, m0, m1, bl, pf) = self.object_bits(x);
            // collisions
            if m0 && p1 { self.cx |= 0x8000 } if m0 && p0 { self.cx |= 0x4000 }
            if m1 && p0 { self.cx |= 0x2000 } if m1 && p1 { self.cx |= 0x1000 }
            if p0 && pf { self.cx |= 0x0800 } if p0 && bl { self.cx |= 0x0400 }
            if p1 && pf { self.cx |= 0x0200 } if p1 && bl { self.cx |= 0x0100 }
            if m0 && pf { self.cx |= 0x0080 } if m0 && bl { self.cx |= 0x0040 }
            if m1 && pf { self.cx |= 0x0020 } if m1 && bl { self.cx |= 0x0010 }
            if bl && pf { self.cx |= 0x0008 }
            if p0 && p1 { self.cx |= 0x0004 } if m0 && m1 { self.cx |= 0x0002 }
            let pf_colour = if self.ctrlpf & 2 != 0 { if x < 80 { self.colup[0] } else { self.colup[1] } } else { self.colupf };
            let colour = if self.vblank & 2 != 0 || (self.hmove_line && x < 8) { 0 }
                else if self.ctrlpf & 4 != 0 {
                    if pf || bl { pf_colour } else if p0 || m0 { self.colup[0] } else if p1 || m1 { self.colup[1] } else { self.colubk }
                } else if p0 || m0 { self.colup[0] } else if p1 || m1 { self.colup[1] } else if pf || bl { pf_colour } else { self.colubk };
            self.scan[x as usize] = colour;
        }
        self.hclock += 1;
        if self.hclock == LINE_CLOCKS { self.end_line(); }
    }
    fn end_line(&mut self) {
        self.hclock = 0;
        if (TOP..TOP + H as u32).contains(&self.line) && !self.skip {
            let row = (self.line - TOP) as usize;
            for x in 0..W { let c = if self.vblank & 2 != 0 { [0, 0, 0, 255] } else { palette(self.scan[x]) }; self.work[(row * W + x) * 4..(row * W + x) * 4 + 4].copy_from_slice(&c); }
        }
        self.line += 1;
        self.hmove_line = false;
        // sound: two steps a line (31.4 kHz), three or four output samples
        for _ in 0..2 {
            self.sound_step();
            self.snd_acc += crate::SAMPLE_RATE;
            while self.snd_acc >= 31_440 {
                self.snd_acc -= 31_440;
                let s = (self.outvol[0] as f32 + self.outvol[1] as f32) / 30.0 * 0.5;
                if self.audio.len() < 48_000 { self.audio.push(s); self.audio.push(s); }
            }
        }
    }
    /// Advances `cpu_cycles` worth of colour clocks (three each).
    pub fn run(&mut self, cpu_cycles: u32) { for _ in 0..cpu_cycles * 3 { self.clock(); } }
    /// Runs to the end of the line (WSYNC); returns the CPU cycles that took.
    pub fn wsync(&mut self) -> u32 {
        let remaining = LINE_CLOCKS - self.hclock;
        let cycles = (remaining + 2) / 3;
        for _ in 0..cycles * 3 { if self.hclock == 0 && remaining < LINE_CLOCKS { break; } self.clock(); }
        cycles
    }

    // ---- sound (the polynomial counters of the TIA, one step per audio clock)
    /// The two channels' current levels added (0-30).
    pub fn sound_level(&self) -> u8 { self.outvol[0] + self.outvol[1] }
    fn sound_reset(&mut self, c: usize) {
        let mode = self.audc[c];
        if mode == 0 || mode == 0xB { self.div_cnt[c] = 0; self.outvol[c] = self.audv[c]; }
        else {
            let max = (self.audf[c] as u16 + 1) * if mode & 0xC == 0xC { 3 } else { 1 };
            if self.div_cnt[c] == 0 || self.div_cnt[c] as u16 > max { self.div_cnt[c] = max as u8; }
        }
    }
    /// One audio clock (31.4 kHz) of the two channels.
    pub fn sound_step(&mut self) {
        for c in 0..2 {
            let mode = self.audc[c];
            if mode == 0 || mode == 0xB { self.outvol[c] = self.audv[c]; continue; }
            if self.div_cnt[c] > 1 { self.div_cnt[c] -= 1; continue; }
            let max = (self.audf[c] as u16 + 1) * if mode & 0xC == 0xC { 3 } else { 1 };
            self.div_cnt[c] = max as u8;
            // the 5-bit polynomial always advances
            let p5 = self.p5[c]; let fb5 = ((p5 >> 4) ^ (p5 >> 2)) & 1; self.p5[c] = ((p5 << 1) | fb5) & 0x1F; if self.p5[c] == 0 { self.p5[c] = 1; }
            let bit5 = self.p5[c] & 1 != 0;
            let div31 = self.p5[c] == 0x1F || self.p5[c] == 0x10;
            let vol = self.audv[c];
            let mut poly4 = |s: &mut Tia| { let p = s.p4[c]; let fb = ((p >> 3) ^ (p >> 2)) & 1; s.p4[c] = ((p << 1) | fb) & 0xF; if s.p4[c] == 0 { s.p4[c] = 1; } s.p4[c] & 1 != 0 };
            let out = match mode {
                0x1 => poly4(self),
                0x2 => { if div31 { poly4(self) } else { self.outvol[c] != 0 } }
                0x3 => { if bit5 { poly4(self) } else { self.outvol[c] != 0 } }
                0x4 | 0x5 | 0xC | 0xD => self.outvol[c] == 0,
                0x6 | 0xA | 0xE => { if div31 { self.outvol[c] == 0 } else { self.outvol[c] != 0 } }
                0x7 | 0xF => { if bit5 { self.outvol[c] == 0 } else { self.outvol[c] != 0 } }
                0x8 => { let p = self.p9[c]; let fb = ((p >> 8) ^ (p >> 4)) & 1; self.p9[c] = ((p << 1) | fb) & 0x1FF; if self.p9[c] == 0 { self.p9[c] = 1; } self.p9[c] & 1 != 0 }
                0x9 => bit5,
                _ => false,
            };
            self.outvol[c] = if out { vol } else { 0 };
        }
    }
}
