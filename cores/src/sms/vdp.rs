//! The Master System / Game Gear video chip (315-5124 / 315-5246) in its mode 4: a 32 x 28 tile map
//! with horizontal and vertical scrolling, the two scroll locks, 64 sprites of 8 x 8 or 8 x 16 (eight
//! per line, collision and overflow flags), two palettes of 16, the line counter interrupt and the
//! frame interrupt. The Game Gear shows a 160 x 144 window of it with 12-bit colours.
//! 192 visible lines of 262 (NTSC); the TMS9918 legacy modes are not drawn.

use crate::prelude::*;

pub const W: usize = 256;
pub const H: usize = 192;
pub const LINES: u16 = 262;
pub const GG_W: usize = 160;
pub const GG_H: usize = 144;
const GG_X0: usize = 48;
const GG_Y0: usize = 24;

crate::snap_struct!(Vdp { vram, cram, regs, addr, code, latch, first, buffer, cram_latch, status, line_counter, line_irq, vcount, gg, hcount });
pub struct Vdp {
    pub vram: Vec<u8>,
    pub cram: Vec<u8>,
    pub regs: [u8; 16],
    addr: u16,
    code: u8,
    latch: bool,
    first: u8,
    buffer: u8,
    cram_latch: u8,
    pub status: u8,
    line_counter: u8,
    line_irq: bool,
    pub vcount: u16,
    pub gg: bool,
    hcount: u8,
    /// RGBA, 256 x 192 (Master System) or 160 x 144 (Game Gear); not in states (redrawn)
    pub fb: Vec<u8>,
    pub skip: bool,
}

impl Vdp {
    pub fn new(gg: bool) -> Vdp {
        let (w, h) = if gg { (GG_W, GG_H) } else { (W, H) };
        let mut v = Vdp { vram: vec![0; 0x4000], cram: vec![0; 64], regs: [0; 16], addr: 0, code: 0, latch: false, first: 0, buffer: 0, cram_latch: 0, status: 0, line_counter: 0, line_irq: false, vcount: 0, gg, hcount: 0, fb: vec![0; w * h * 4], skip: false };
        // what the BIOS leaves behind: mode 4, display off until the game turns it on, 192 lines
        v.regs[0] = 0x36; v.regs[1] = 0x80; v.regs[2] = 0xFF; v.regs[3] = 0xFF; v.regs[4] = 0xFF; v.regs[5] = 0xFF; v.regs[6] = 0xFB; v.regs[10] = 0xFF;
        v
    }
    pub fn width(&self) -> usize { if self.gg { GG_W } else { W } }
    pub fn height(&self) -> usize { if self.gg { GG_H } else { H } }

    /// The interrupt line to the CPU.
    pub fn irq(&self) -> bool { (self.status & 0x80 != 0 && self.regs[1] & 0x20 != 0) || (self.line_irq && self.regs[0] & 0x10 != 0) }

    // ---- ports
    pub fn write_control(&mut self, v: u8) {
        if !self.latch {
            self.first = v; self.latch = true;
            self.addr = (self.addr & 0x3F00) | v as u16;
        } else {
            self.latch = false;
            self.addr = ((v as u16) & 0x3F) << 8 | self.first as u16;
            self.code = v >> 6;
            match self.code {
                0 => { self.buffer = self.vram[(self.addr & 0x3FFF) as usize]; self.addr = (self.addr + 1) & 0x3FFF; }
                2 => { self.regs[(v & 0xF) as usize] = self.first; }
                _ => {}
            }
        }
    }
    pub fn write_data(&mut self, v: u8) {
        self.latch = false;
        if self.code == 3 {
            if self.gg {
                if self.addr & 1 == 0 { self.cram_latch = v; }
                else { let a = (self.addr & 0x3E) as usize; self.cram[a] = self.cram_latch; self.cram[a + 1] = v & 0x0F; }
            } else {
                self.cram[(self.addr & 0x1F) as usize] = v;
            }
        } else {
            self.vram[(self.addr & 0x3FFF) as usize] = v;
        }
        self.buffer = v;
        self.addr = (self.addr + 1) & 0x3FFF;
    }
    pub fn read_data(&mut self) -> u8 {
        self.latch = false;
        let v = self.buffer;
        self.buffer = self.vram[(self.addr & 0x3FFF) as usize];
        self.addr = (self.addr + 1) & 0x3FFF;
        v
    }
    pub fn read_status(&mut self) -> u8 {
        self.latch = false;
        let v = self.status;
        self.status &= !0xE0;
        self.line_irq = false;
        v
    }
    /// The V counter: 0..0xDA, then 0xD5..0xFF (192-line NTSC).
    pub fn vcounter(&self) -> u8 { if self.vcount <= 0xDA { self.vcount as u8 } else { (self.vcount - 6) as u8 } }
    pub fn hcounter(&self) -> u8 { self.hcount }
    pub fn set_hcount(&mut self, cycle_in_line: u32) { self.hcount = ((cycle_in_line * 171 / 228) & 0xFF) as u8; }

    // ---- lines
    /// At the start of a line: draw it (the registers as the game left them in the last hblank).
    pub fn start_line(&mut self) {
        let y = self.vcount as usize;
        if y < H && !self.skip { self.render_line(y); }
    }
    /// At the end of a line: the line counter, the frame flag, the next line.
    pub fn end_line(&mut self) {
        let line = self.vcount;
        if line <= H as u16 {
            if self.line_counter == 0 { self.line_counter = self.regs[10]; self.line_irq = true; } else { self.line_counter -= 1; }
        } else {
            self.line_counter = self.regs[10];
        }
        if line == H as u16 { self.status |= 0x80; }
        self.vcount = (line + 1) % LINES;
    }

    fn colour(&self, index: usize) -> [u8; 4] {
        if self.gg {
            let (lo, hi) = (self.cram[(index & 31) * 2], self.cram[(index & 31) * 2 + 1]);
            [(lo & 0xF) * 17, (lo >> 4) * 17, (hi & 0xF) * 17, 255]
        } else {
            let c = self.cram[index & 31];
            [(c & 3) * 85, ((c >> 2) & 3) * 85, ((c >> 4) & 3) * 85, 255]
        }
    }

    fn render_line(&mut self, y: usize) {
        let regs = self.regs;
        let mut line = [0u8; W];          // palette index 0..31 per pixel
        let mut prio = [false; W];        // background pixel in front of sprites
        let backdrop = 16 + (regs[7] & 0xF) as usize;
        let display = regs[1] & 0x40 != 0;
        if display {
            // ---- background
            let name_base = ((regs[2] & 0x0E) as usize) << 10;
            let vscroll = regs[9] as usize;
            let hscroll = if regs[0] & 0x40 != 0 && y < 16 { 0 } else { regs[8] as usize };
            for x in 0..W {
                let vs = if regs[0] & 0x80 != 0 && x >= 192 { 0 } else { vscroll };
                let mx = (x.wrapping_sub(hscroll)) & 0xFF;
                let my = (y + vs) % 224;
                let entry = name_base + (my >> 3) * 64 + (mx >> 3) * 2;
                let word = self.vram[entry & 0x3FFF] as u16 | (self.vram[(entry + 1) & 0x3FFF] as u16) << 8;
                let tile = (word & 0x1FF) as usize;
                let (hflip, vflip, pal, pri) = (word & 0x200 != 0, word & 0x400 != 0, word & 0x800 != 0, word & 0x1000 != 0);
                let row = if vflip { 7 - (my & 7) } else { my & 7 };
                let col = if hflip { mx & 7 } else { 7 - (mx & 7) };
                let p = tile * 32 + row * 4;
                let c = (self.vram[p] >> col) & 1 | ((self.vram[p + 1] >> col) & 1) << 1 | ((self.vram[p + 2] >> col) & 1) << 2 | ((self.vram[p + 3] >> col) & 1) << 3;
                line[x] = c | if pal { 16 } else { 0 };
                prio[x] = pri && c != 0;
            }
            // ---- sprites: the first eight on the line, earlier ones in front
            let sat = ((regs[5] & 0x7E) as usize) << 7;
            let tall = regs[1] & 2 != 0;
            let zoom = regs[1] & 1 != 0;
            let height = (if tall { 16 } else { 8 }) * if zoom { 2 } else { 1 };
            let shift = if regs[0] & 8 != 0 { 8 } else { 0 };
            let pattern_base = if regs[6] & 4 != 0 { 256 } else { 0 };
            let mut drawn = [false; W];
            let mut count = 0;
            for i in 0..64 {
                let sy = self.vram[sat + i] as usize;
                if sy == 0xD0 { break; }
                let top = (sy + 1) & 0xFF;
                let row = y.wrapping_sub(top);
                if row >= height { if top > 240 && y + 256 - top < height { } else { continue; } }
                let row = if y >= top { y - top } else { y + 256 - top };
                if row >= height { continue; }
                count += 1;
                if count > 8 { self.status |= 0x40; break; }
                let sx = self.vram[sat + 128 + i * 2] as usize;
                let mut n = self.vram[sat + 129 + i * 2] as usize;
                if tall { n &= 0xFE; }
                let srow = if zoom { row / 2 } else { row };
                let tile = pattern_base + n + (srow >> 3);
                let p = (tile & 0x1FF) * 32 + (srow & 7) * 4;
                for px in 0..8 * if zoom { 2 } else { 1 } {
                    let x = sx + px;
                    if x < shift { continue; }
                    let x = x - shift;
                    if x >= W { break; }
                    let col = 7 - if zoom { px / 2 } else { px };
                    let c = (self.vram[p] >> col) & 1 | ((self.vram[p + 1] >> col) & 1) << 1 | ((self.vram[p + 2] >> col) & 1) << 2 | ((self.vram[p + 3] >> col) & 1) << 3;
                    if c == 0 { continue; }
                    if drawn[x] { self.status |= 0x20; continue; }
                    drawn[x] = true;
                    if !prio[x] { line[x] = 16 + c; }
                }
            }
            if regs[0] & 0x20 != 0 { for x in 0..8 { line[x] = backdrop as u8; } }
        }
        // ---- to the picture
        let (x0, x1, row) = if self.gg { if y < GG_Y0 || y >= GG_Y0 + GG_H { return; } (GG_X0, GG_X0 + GG_W, y - GG_Y0) } else { (0, W, y) };
        let w = self.width();
        for x in x0..x1 {
            let c = if display { self.colour(line[x] as usize) } else { self.colour(backdrop) };
            let o = (row * w + (x - x0)) * 4;
            self.fb[o..o + 4].copy_from_slice(&c);
        }
    }
}
