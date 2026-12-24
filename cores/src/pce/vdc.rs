//! The HuC6270 video display controller and the HuC6260 colour encoder. 64 KB of VRAM as 32 K
//! words, a background of 8 x 8 tiles in a map of 32 / 64 / 128 by 32 / 64 with 16 palettes of 16,
//! 64 sprites of 16 / 32 wide by 16 / 32 / 64 tall (16 per line, sprite 0 collision), the raster
//! compare interrupt, the vertical blank interrupt, VRAM-to-VRAM and VRAM-to-SATB DMA. The VCE
//! holds 512 colours of 9 bits and picks the dot clock: 256, 352 (we draw 320 or 336 as asked) or
//! 512 pixels wide. 263 lines a frame; the display window is what the game programs (up to 242).

use crate::prelude::*;

pub const LINES: u16 = 263;
pub const MAX_W: usize = 512;
pub const MAX_H: usize = 242;
/// Where the display starts in the frame when the game uses the usual VPR values.
const TOP: u16 = 14;

crate::snap_struct!(Vdc {
    vram, sat, regs, sel, status, irq, vcount, bg_y, byr_written, in_display, display_h, display_w, read_buf,
    cram, cram_addr, vce_ctl, satb_pending,
});
pub struct Vdc {
    pub vram: Vec<u16>,
    sat: Vec<u16>,
    pub regs: [u16; 20],
    sel: u8,
    pub status: u8,
    irq: bool,
    pub vcount: u16,
    bg_y: u16,
    byr_written: bool,
    in_display: bool,
    display_h: u16,
    display_w: u16,
    read_buf: u16,
    // VCE
    pub cram: Vec<u16>,
    cram_addr: u16,
    vce_ctl: u8,
    satb_pending: bool,
    /// RGBA, `width() * height()`; not in states (redrawn)
    pub fb: Vec<u8>,
    pub skip: bool,
    /// How many sprites were dropped on the worst line of the last frame (diagnostics).
    pub dropped: u32,
}

const MAWR: usize = 0; const MARR: usize = 1; const VRW: usize = 2; const CR: usize = 5; const RCR: usize = 6; const BXR: usize = 7; const BYR: usize = 8; const MWR: usize = 9;
const HDR: usize = 11; const VDW: usize = 13; const DCR: usize = 15; const SOUR: usize = 16; const DESR: usize = 17; const LENR: usize = 18; const DVSSB: usize = 19;

impl Vdc {
    pub fn new() -> Vdc {
        let mut v = Vdc {
            vram: vec![0; 0x8000], sat: vec![0; 256], regs: [0; 20], sel: 0, status: 0, irq: false, vcount: 0, bg_y: 0, byr_written: false, in_display: false,
            display_h: 240, display_w: 256, read_buf: 0, cram: vec![0; 512], cram_addr: 0, vce_ctl: 0, satb_pending: false,
            fb: vec![0; MAX_W * MAX_H * 4], skip: false, dropped: 0,
        };
        v.regs[HDR] = 0x031F; v.regs[VDW] = 0x00EF; v.regs[MWR] = 0;
        v
    }
    pub fn width(&self) -> usize { self.display_w as usize }
    pub fn height(&self) -> usize { self.display_h as usize }
    /// The IRQ1 line.
    pub fn irq(&self) -> bool { self.irq }

    fn inc(&self) -> u16 { match (self.regs[CR] >> 11) & 3 { 0 => 1, 1 => 32, 2 => 64, _ => 128 } }

    // ---- the VDC's three ports ($0000 address / status, $0002 data low, $0003 data high)
    pub fn read(&mut self, port: u8) -> u8 {
        match port & 3 {
            0 => { let s = self.status; self.status &= !0x3F; self.irq = false; s }
            2 => self.read_buf as u8,
            3 => {
                let v = (self.read_buf >> 8) as u8;
                if self.sel == VRW as u8 {
                    self.regs[MARR] = self.regs[MARR].wrapping_add(self.inc());
                    self.read_buf = self.vram[(self.regs[MARR] & 0x7FFF) as usize];
                }
                v
            }
            _ => 0,
        }
    }
    pub fn write(&mut self, port: u8, v: u8) {
        match port & 3 {
            0 => self.sel = v & 0x1F,
            2 | 3 => {
                let r = self.sel as usize;
                if r >= 20 { return; }
                if port & 3 == 2 { self.regs[r] = (self.regs[r] & 0xFF00) | v as u16; } else { self.regs[r] = (self.regs[r] & 0x00FF) | (v as u16) << 8; }
                match r {
                    MARR => if port & 3 == 3 { self.read_buf = self.vram[(self.regs[MARR] & 0x7FFF) as usize]; },
                    VRW => if port & 3 == 3 {
                        let a = (self.regs[MAWR] & 0x7FFF) as usize;
                        self.vram[a] = self.regs[VRW];
                        self.regs[MAWR] = self.regs[MAWR].wrapping_add(self.inc());
                    },
                    BYR => { self.byr_written = true; }
                    HDR => if port & 3 == 2 { self.display_w = (((v & 0x7F) as u16 + 1) * 8).clamp(8, MAX_W as u16); },
                    VDW => if port & 3 == 3 { self.display_h = ((self.regs[VDW] & 0x1FF) + 1).min(MAX_H as u16); },
                    LENR => if port & 3 == 3 { self.vram_dma(); },
                    DVSSB => if port & 3 == 3 { self.satb_pending = true; },
                    _ => {}
                }
            }
            _ => {}
        }
    }
    fn vram_dma(&mut self) {
        let (mut s, mut d) = (self.regs[SOUR], self.regs[DESR]);
        let n = self.regs[LENR] as u32 + 1;
        let (si, di) = (if self.regs[DCR] & 4 != 0 { 0xFFFFu16 } else { 1 }, if self.regs[DCR] & 8 != 0 { 0xFFFFu16 } else { 1 });
        for _ in 0..n {
            self.vram[(d & 0x7FFF) as usize] = self.vram[(s & 0x7FFF) as usize];
            s = s.wrapping_add(si); d = d.wrapping_add(di);
        }
        self.regs[SOUR] = s; self.regs[DESR] = d; self.regs[LENR] = 0xFFFF;
        if self.regs[DCR] & 2 != 0 { self.status |= 0x10; self.irq = true; }
    }
    fn satb_dma(&mut self) {
        let base = (self.regs[DVSSB] & 0x7FFF) as usize;
        for i in 0..256 { self.sat[i] = self.vram[(base + i) & 0x7FFF]; }
        if self.regs[DCR] & 1 != 0 { self.status |= 0x08; self.irq = true; }
    }

    // ---- the VCE ($0400-$0407)
    pub fn vce_read(&mut self, port: u8) -> u8 {
        match port & 7 {
            4 => self.cram[(self.cram_addr & 0x1FF) as usize] as u8,
            5 => { let v = (self.cram[(self.cram_addr & 0x1FF) as usize] >> 8) as u8 | 0xFE; self.cram_addr = (self.cram_addr + 1) & 0x1FF; v }
            _ => 0xFF,
        }
    }
    pub fn vce_write(&mut self, port: u8, v: u8) {
        match port & 7 {
            0 => self.vce_ctl = v,
            2 => self.cram_addr = (self.cram_addr & 0x100) | v as u16,
            3 => self.cram_addr = (self.cram_addr & 0xFF) | ((v & 1) as u16) << 8,
            4 => { let a = (self.cram_addr & 0x1FF) as usize; self.cram[a] = (self.cram[a] & 0x100) | v as u16; }
            5 => { let a = (self.cram_addr & 0x1FF) as usize; self.cram[a] = (self.cram[a] & 0xFF) | ((v & 1) as u16) << 8; self.cram_addr = (self.cram_addr + 1) & 0x1FF; }
            _ => {}
        }
    }
    fn colour(&self, index: usize) -> [u8; 4] {
        let c = self.cram[index & 0x1FF];
        let (g, r, b) = ((c >> 6) & 7, (c >> 3) & 7, c & 7);
        if self.vce_ctl & 0x80 != 0 {
            let y = ((r * 77 + g * 151 + b * 28) / 7) as u32;
            let y = (y * 255 / 256).min(255) as u8;
            [y, y, y, 255]
        } else {
            [(r * 255 / 7) as u8, (g * 255 / 7) as u8, (b * 255 / 7) as u8, 255]
        }
    }

    // ---- lines
    /// The first display line of the frame.
    fn top(&self) -> u16 { TOP }

    /// At the start of a line: the raster compare, then the drawing.
    pub fn start_line(&mut self) {
        let top = self.top();
        let rel = (self.vcount + LINES - top) % LINES;            // 0 on the first display line
        let rc = rel + 64;
        if self.regs[CR] & 4 != 0 && rc == (self.regs[RCR] & 0x3FF) { self.status |= 0x04; self.irq = true; }
        self.in_display = rel < self.display_h;
        if self.in_display {
            if rel == 0 || self.byr_written { self.bg_y = self.regs[BYR]; } else { self.bg_y = self.bg_y.wrapping_add(1); }
            self.byr_written = false;
            if rel == 0 { self.dropped = 0; }
            if !self.skip { self.render_line(rel as usize); }
        }
    }
    /// At the end of a line: the vertical blank at the end of the display, the SATB transfer.
    pub fn end_line(&mut self) {
        let top = self.top();
        let rel = (self.vcount + LINES - top) % LINES;
        if rel + 1 == self.display_h {
            if self.regs[CR] & 8 != 0 { self.status |= 0x20; self.irq = true; }
            if self.satb_pending || self.regs[DCR] & 0x10 != 0 { self.satb_dma(); self.satb_pending = false; }
        }
        self.vcount = (self.vcount + 1) % LINES;
    }

    fn render_line(&mut self, y: usize) {
        let w = self.display_w as usize;
        let cr = self.regs[CR];
        let mut line = [0u16; MAX_W];          // colour index 0..511; 0 = background colour
        let mut bg_solid = [false; MAX_W];
        if cr & 0x80 != 0 {
            let map_w = 32usize << ((self.regs[MWR] >> 4) & 3);
            let map_h = 32usize << ((self.regs[MWR] >> 6) & 1);
            let bx0 = self.regs[BXR] as usize;
            let by = self.bg_y as usize;
            let row = by & 7;
            let map_row = ((by >> 3) & (map_h - 1)) * map_w;
            let mut x = 0;
            while x < w {
                let bx = bx0 + x;
                let entry = self.vram[(map_row + ((bx >> 3) & (map_w - 1))) & 0x7FFF];
                let pat = ((entry & 0xFFF) as usize) << 4;
                let pal = ((entry >> 12) & 0xF) as u16 * 16;
                let w0 = self.vram[(pat + row) & 0x7FFF];
                let w1 = self.vram[(pat + row + 8) & 0x7FFF];
                let start = bx & 7;
                for px in start..8 {
                    if x >= w { break; }
                    let bit = 7 - px;
                    let c = (w0 >> bit) & 1 | ((w0 >> (8 + bit)) & 1) << 1 | ((w1 >> bit) & 1) << 2 | ((w1 >> (8 + bit)) & 1) << 3;
                    if c != 0 { line[x] = pal + c; bg_solid[x] = true; }
                    x += 1;
                }
            }
        }
        if cr & 0x40 != 0 {
            let mut covered = [0u8; MAX_W];   // 1 = a sprite pixel, 2 = sprite 0's
            let mut count = 0;
            for i in 0..64 {
                let sy = (self.sat[i * 4] & 0x3FF) as i32 - 64;
                let attr = self.sat[i * 4 + 3];
                let cells_h = match (attr >> 12) & 3 { 0 => 1, 1 => 2, _ => 4 };
                let h = cells_h * 16;
                let row = y as i32 - sy;
                if row < 0 || row >= h { continue; }
                count += 1;
                if count > 16 { self.dropped += 1; if cr & 2 != 0 { self.status |= 0x02; self.irq = true; } break; }
                let sx = (self.sat[i * 4 + 1] & 0x3FF) as i32 - 32;
                let cells_w = if attr & 0x100 != 0 { 2 } else { 1 };
                let wd = cells_w * 16;
                let pal = 256 + ((attr & 0xF) as u16) * 16;
                let front = attr & 0x80 != 0;
                let (hflip, vflip) = (attr & 0x800 != 0, attr & 0x8000 != 0);
                let mut code = (self.sat[i * 4 + 2] >> 1) as usize & 0x3FF;
                if cells_w == 2 { code &= !1; }
                if cells_h >= 2 { code &= !2; }
                if cells_h == 4 { code &= !6; }
                let srow = (if vflip { h - 1 - row } else { row }) as usize;
                let cell_y = srow >> 4;
                let r = srow & 15;
                for px in 0..wd {
                    let x = sx + px;
                    if x < 0 || x >= w as i32 { continue; }
                    let spx = (if hflip { wd - 1 - px } else { px }) as usize;
                    let cell = (code + cell_y * 2 + (spx >> 4)) << 6;
                    let bit = 15 - (spx & 15);
                    let c = (self.vram[(cell + r) & 0x7FFF] >> bit) & 1 | ((self.vram[(cell + 16 + r) & 0x7FFF] >> bit) & 1) << 1
                        | ((self.vram[(cell + 32 + r) & 0x7FFF] >> bit) & 1) << 2 | ((self.vram[(cell + 48 + r) & 0x7FFF] >> bit) & 1) << 3;
                    if c == 0 { continue; }
                    let x = x as usize;
                    if covered[x] != 0 {
                        if (covered[x] == 2 || i == 0) && cr & 1 != 0 { self.status |= 0x01; self.irq = true; }
                        continue;   // an earlier sprite is in front
                    }
                    covered[x] = if i == 0 { 2 } else { 1 };
                    if front || !bg_solid[x] { line[x] = pal + c; }
                }
            }
        }
        let bg_off = cr & 0x80 == 0;
        for x in 0..w {
            let idx = if line[x] == 0 { if bg_off { 0x100 } else { 0 } } else { line[x] as usize };
            let c = self.colour(idx);
            let o = (y * w + x) * 4;
            self.fb[o..o + 4].copy_from_slice(&c);
        }
    }
}
