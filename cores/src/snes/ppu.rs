//! The S-PPU: 64 KB of VRAM, 256 colours, 128 sprites, the eight background modes (four layers of
//! 2 bits in mode 0 up to the rotating and scaling plane of mode 7, with the offset-per-tile modes
//! and the 512-pixel modes), 8x8 and 16x16 tiles, per-line scrolling, mosaic, the two windows with
//! their logic, main and sub screens with colour math, direct colour, brightness and forced blank.
//! Drawn one line at a time into a 256-wide picture (the 512-pixel modes are blended down).

use crate::prelude::*;

pub const W: usize = 256;
pub const MAX_H: usize = 240;

/// One entry of a mode's priority order: layer (0-3 backgrounds, 4 objects) and priority.
type Pri = (u8, u8);
static ORDER_0: &[Pri] = &[(4, 3), (0, 1), (1, 1), (4, 2), (0, 0), (1, 0), (4, 1), (2, 1), (3, 1), (4, 0), (2, 0), (3, 0)];
static ORDER_1: &[Pri] = &[(4, 3), (0, 1), (1, 1), (4, 2), (0, 0), (1, 0), (4, 1), (2, 1), (4, 0), (2, 0)];
static ORDER_1P: &[Pri] = &[(2, 1), (4, 3), (0, 1), (1, 1), (4, 2), (0, 0), (1, 0), (4, 1), (4, 0), (2, 0)];
static ORDER_2: &[Pri] = &[(4, 3), (0, 1), (4, 2), (1, 1), (4, 1), (0, 0), (4, 0), (1, 0)];
static ORDER_6: &[Pri] = &[(4, 3), (0, 1), (4, 2), (4, 1), (0, 0), (4, 0)];
static ORDER_7: &[Pri] = &[(4, 3), (4, 2), (1, 1), (4, 1), (0, 0), (4, 0), (1, 0)];
/// (small, large) sprite sizes by OBJSEL bits 5-7.
static OBJ_SIZES: [((u8, u8), (u8, u8)); 8] = [((8, 8), (16, 16)), ((8, 8), (32, 32)), ((8, 8), (64, 64)), ((16, 16), (32, 32)), ((16, 16), (64, 64)), ((32, 32), (64, 64)), ((16, 32), (32, 64)), ((16, 32), (32, 32))];

crate::snap_struct!(Ppu {
    vram, cgram, oam, inidisp, objsel, oam_addr_reload, oam_addr, oam_latch, oam_priority, bgmode, mosaic, bgsc, bgnba, hofs, vofs, bgofs_latch, bgofs_hlatch,
    m7hofs, m7vofs, m7_latch, vmain, vmadd, vm_prefetch, m7sel, m7a, m7b, m7c, m7d, m7x, m7y, cgadd, cg_latch, cg_phase, w12sel, w34sel, wobjsel, wh, wbglog, wobjlog,
    tm, ts, tmw, tsw, cgwsel, cgadsub, coldata, setini, mpy, ophct, opvct, hv_latched, ophct_phase, opvct_phase, obj_range_over, obj_time_over, mosaic_start, field,
});
pub struct Ppu {
    pub vram: Vec<u8>,
    pub cgram: Vec<u16>,
    pub oam: Vec<u8>,
    inidisp: u8, objsel: u8,
    oam_addr_reload: u16, oam_addr: u16, oam_latch: u8, oam_priority: bool,
    bgmode: u8, mosaic: u8,
    bgsc: [u8; 4], bgnba: [u8; 2],
    hofs: [u16; 4], vofs: [u16; 4], bgofs_latch: u8, bgofs_hlatch: u8,
    m7hofs: u16, m7vofs: u16, m7_latch: u8,
    vmain: u8, vmadd: u16, vm_prefetch: u16,
    m7sel: u8, m7a: u16, m7b: u16, m7c: u16, m7d: u16, m7x: u16, m7y: u16,
    cgadd: u8, cg_latch: u8, cg_phase: bool,
    w12sel: u8, w34sel: u8, wobjsel: u8, wh: [u8; 4], wbglog: u8, wobjlog: u8,
    tm: u8, ts: u8, tmw: u8, tsw: u8, cgwsel: u8, cgadsub: u8, coldata: u16, setini: u8,
    mpy: i32,
    ophct: u16, opvct: u16, hv_latched: bool, ophct_phase: bool, opvct_phase: bool,
    obj_range_over: bool, obj_time_over: bool,
    mosaic_start: u16,
    field: bool,
    pub fb: Vec<u8>,
    pub skip: bool,
    // line work buffers (not state)
    bg_col: Vec<[u16; 512]>, bg_pri: Vec<[u8; 512]>,
    obj_col: [u16; 256], obj_pri: [u8; 256], obj_math: [bool; 256],
    win: [[bool; 256]; 6],
}

#[inline] fn rgb(c: u16, bright: u32) -> [u8; 4] {
    let r = (c & 31) as u32; let g = ((c >> 5) & 31) as u32; let b = ((c >> 10) & 31) as u32;
    let f = |v: u32| ((v * 255 / 31) * bright / 15) as u8;
    [f(r), f(g), f(b), 255]
}

impl Ppu {
    pub fn new() -> Ppu {
        Ppu {
            vram: vec![0; 0x10000], cgram: vec![0; 256], oam: vec![0; 544],
            inidisp: 0x80, objsel: 0, oam_addr_reload: 0, oam_addr: 0, oam_latch: 0, oam_priority: false,
            bgmode: 0, mosaic: 0, bgsc: [0; 4], bgnba: [0; 2], hofs: [0; 4], vofs: [0; 4], bgofs_latch: 0, bgofs_hlatch: 0,
            m7hofs: 0, m7vofs: 0, m7_latch: 0, vmain: 0, vmadd: 0, vm_prefetch: 0,
            m7sel: 0, m7a: 0, m7b: 0, m7c: 0, m7d: 0, m7x: 0, m7y: 0, cgadd: 0, cg_latch: 0, cg_phase: false,
            w12sel: 0, w34sel: 0, wobjsel: 0, wh: [0; 4], wbglog: 0, wobjlog: 0,
            tm: 0, ts: 0, tmw: 0, tsw: 0, cgwsel: 0, cgadsub: 0, coldata: 0, setini: 0, mpy: 0,
            ophct: 0, opvct: 0, hv_latched: false, ophct_phase: false, opvct_phase: false,
            obj_range_over: false, obj_time_over: false, mosaic_start: 0, field: false,
            fb: vec![0; W * MAX_H * 4], skip: false,
            bg_col: vec![[0; 512]; 4], bg_pri: vec![[0; 512]; 4],
            obj_col: [0; 256], obj_pri: [0; 256], obj_math: [false; 256],
            win: [[false; 256]; 6],
        }
    }
    pub fn height(&self) -> usize { if self.setini & 4 != 0 { 239 } else { 224 } }
    pub fn forced_blank(&self) -> bool { self.inidisp & 0x80 != 0 }
    pub fn overscan(&self) -> bool { self.setini & 4 != 0 }

    // ---- registers
    fn vram_addr(&self) -> usize {
        let a = self.vmadd & 0x7FFF;
        let a = match (self.vmain >> 2) & 3 {
            0 => a,
            1 => (a & 0xFF00) | ((a & 0x1F) << 3) | ((a >> 5) & 7),
            2 => (a & 0xFE00) | ((a & 0x3F) << 3) | ((a >> 6) & 7),
            _ => (a & 0xFC00) | ((a & 0x7F) << 3) | ((a >> 7) & 7),
        };
        (a as usize) << 1
    }
    fn vram_step(&self) -> u16 { match self.vmain & 3 { 0 => 1, 1 => 32, _ => 128 } }
    fn bg_ofs_write(&mut self, i: usize, v: u8, horizontal: bool) {
        if horizontal {
            self.hofs[i] = ((v as u16) << 8 | (self.bgofs_latch as u16 & !7) | (self.bgofs_hlatch as u16 & 7)) & 0x3FF;
            self.bgofs_hlatch = v;
        } else {
            self.vofs[i] = ((v as u16) << 8 | self.bgofs_latch as u16) & 0x3FF;
        }
        self.bgofs_latch = v;
    }
    fn m7_write(&mut self, v: u8) -> u16 { let w = (v as u16) << 8 | self.m7_latch as u16; self.m7_latch = v; w }

    pub fn write(&mut self, a: u16, v: u8) {
        match a & 0x3F {
            0x00 => self.inidisp = v,
            0x01 => self.objsel = v,
            0x02 => { self.oam_addr_reload = (self.oam_addr_reload & 0x100) | v as u16; self.oam_addr = self.oam_addr_reload << 1; }
            0x03 => { self.oam_addr_reload = (self.oam_addr_reload & 0xFF) | ((v as u16 & 1) << 8); self.oam_priority = v & 0x80 != 0; self.oam_addr = self.oam_addr_reload << 1; }
            0x04 => {
                let addr = self.oam_addr & 0x3FF;
                if addr < 0x200 {
                    if addr & 1 == 0 { self.oam_latch = v; } else { self.oam[addr as usize - 1] = self.oam_latch; self.oam[addr as usize] = v; }
                } else { self.oam[0x200 + (addr & 0x1F) as usize] = v; }
                self.oam_addr = (self.oam_addr + 1) & 0x3FF;
            }
            0x05 => self.bgmode = v,
            0x06 => self.mosaic = v,
            0x07..=0x0A => self.bgsc[(a & 0x3F) as usize - 7] = v,
            0x0B => self.bgnba[0] = v,
            0x0C => self.bgnba[1] = v,
            0x0D => { self.m7hofs = self.m7_write(v) & 0x1FFF; self.bg_ofs_write(0, v, true); }
            0x0E => { self.m7vofs = self.m7_write(v) & 0x1FFF; self.bg_ofs_write(0, v, false); }
            0x0F => self.bg_ofs_write(1, v, true), 0x10 => self.bg_ofs_write(1, v, false),
            0x11 => self.bg_ofs_write(2, v, true), 0x12 => self.bg_ofs_write(2, v, false),
            0x13 => self.bg_ofs_write(3, v, true), 0x14 => self.bg_ofs_write(3, v, false),
            0x15 => self.vmain = v,
            0x16 => { self.vmadd = (self.vmadd & 0xFF00) | v as u16; self.prefetch(); }
            0x17 => { self.vmadd = (self.vmadd & 0x00FF) | (v as u16) << 8; self.prefetch(); }
            0x18 => { let i = self.vram_addr(); self.vram[i] = v; if self.vmain & 0x80 == 0 { self.vmadd = self.vmadd.wrapping_add(self.vram_step()); } }
            0x19 => { let i = self.vram_addr(); self.vram[i + 1] = v; if self.vmain & 0x80 != 0 { self.vmadd = self.vmadd.wrapping_add(self.vram_step()); } }
            0x1A => self.m7sel = v,
            0x1B => { self.m7a = self.m7_write(v); self.mpy = (self.m7a as i16 as i32) * ((self.m7b >> 8) as i8 as i32); }
            0x1C => { self.m7b = self.m7_write(v); self.mpy = (self.m7a as i16 as i32) * ((self.m7b >> 8) as i8 as i32); }
            0x1D => self.m7c = self.m7_write(v),
            0x1E => self.m7d = self.m7_write(v),
            0x1F => self.m7x = self.m7_write(v) & 0x1FFF,
            0x20 => self.m7y = self.m7_write(v) & 0x1FFF,
            0x21 => { self.cgadd = v; self.cg_phase = false; }
            0x22 => {
                if !self.cg_phase { self.cg_latch = v; } else { self.cgram[self.cgadd as usize] = ((v as u16 & 0x7F) << 8) | self.cg_latch as u16; self.cgadd = self.cgadd.wrapping_add(1); }
                self.cg_phase = !self.cg_phase;
            }
            0x23 => self.w12sel = v, 0x24 => self.w34sel = v, 0x25 => self.wobjsel = v,
            0x26..=0x29 => self.wh[(a & 0x3F) as usize - 0x26] = v,
            0x2A => self.wbglog = v, 0x2B => self.wobjlog = v,
            0x2C => self.tm = v, 0x2D => self.ts = v, 0x2E => self.tmw = v, 0x2F => self.tsw = v,
            0x30 => self.cgwsel = v, 0x31 => self.cgadsub = v,
            0x32 => {
                let i = (v & 0x1F) as u16;
                if v & 0x20 != 0 { self.coldata = (self.coldata & !0x001F) | i; }
                if v & 0x40 != 0 { self.coldata = (self.coldata & !0x03E0) | i << 5; }
                if v & 0x80 != 0 { self.coldata = (self.coldata & !0x7C00) | i << 10; }
            }
            0x33 => self.setini = v,
            _ => {}
        }
    }
    fn prefetch(&mut self) { let i = self.vram_addr(); self.vm_prefetch = self.vram[i] as u16 | (self.vram[i + 1] as u16) << 8; }

    /// Reads of the PPU's registers; `open_bus` stands in for the unconnected bits.
    pub fn read(&mut self, a: u16, open_bus: u8) -> u8 {
        match a & 0x3F {
            0x34 => self.mpy as u8, 0x35 => (self.mpy >> 8) as u8, 0x36 => (self.mpy >> 16) as u8,
            0x37 => open_bus,   // the latch itself is done by the machine, which knows the counters
            0x38 => {
                let addr = self.oam_addr & 0x3FF;
                let v = if addr < 0x200 { self.oam[addr as usize] } else { self.oam[0x200 + (addr & 0x1F) as usize] };
                self.oam_addr = (self.oam_addr + 1) & 0x3FF;
                v
            }
            0x39 => { let v = self.vm_prefetch as u8; if self.vmain & 0x80 == 0 { self.prefetch(); self.vmadd = self.vmadd.wrapping_add(self.vram_step()); } v }
            0x3A => { let v = (self.vm_prefetch >> 8) as u8; if self.vmain & 0x80 != 0 { self.prefetch(); self.vmadd = self.vmadd.wrapping_add(self.vram_step()); } v }
            0x3B => {
                let c = self.cgram[self.cgadd as usize];
                let v = if !self.cg_phase { c as u8 } else { self.cgadd = self.cgadd.wrapping_add(1); (c >> 8) as u8 | (open_bus & 0x80) };
                self.cg_phase = !self.cg_phase;
                v
            }
            0x3C => { let v = if !self.ophct_phase { self.ophct as u8 } else { (self.ophct >> 8) as u8 | (open_bus & 0xFE) }; self.ophct_phase = !self.ophct_phase; v }
            0x3D => { let v = if !self.opvct_phase { self.opvct as u8 } else { (self.opvct >> 8) as u8 | (open_bus & 0xFE) }; self.opvct_phase = !self.opvct_phase; v }
            0x3E => (self.obj_time_over as u8) << 7 | (self.obj_range_over as u8) << 6 | 1,
            0x3F => { let v = (self.field as u8) << 7 | (self.hv_latched as u8) << 6 | (open_bus & 0x20) | 2; self.hv_latched = false; self.ophct_phase = false; self.opvct_phase = false; v }
            _ => open_bus,
        }
    }
    pub fn latch_hv(&mut self, h: u16, v: u16) { self.ophct = h; self.opvct = v; self.hv_latched = true; }

    /// Start of the vertical blank: the OAM address returns to its reload value.
    pub fn vblank_start(&mut self) { if !self.forced_blank() { self.oam_addr = self.oam_addr_reload << 1; } }
    /// Start of a frame: the sprite overflow flags clear.
    pub fn frame_start(&mut self) { self.obj_range_over = false; self.obj_time_over = false; self.mosaic_start = 0; self.field = !self.field; }

    // ---- drawing
    fn colour(&self, idx: usize) -> u16 { self.cgram[idx & 0xFF] }
    fn direct_colour(idx: u8, pal: u8) -> u16 {
        let r = ((idx & 7) << 2 | (pal & 1) << 1) as u16;
        let g = (((idx >> 3) & 7) << 2 | (pal & 2)) as u16;
        let b = (((idx >> 6) & 3) << 3 | (pal & 4)) as u16;
        r | g << 5 | b << 10
    }

    /// Draws background `bg` of `bpp` bits for screen line `y` into the line buffers; `hires` tiles
    /// are 16 pixels wide and the line is 512 pixels.
    fn render_bg(&mut self, bg: usize, bpp: u8, y: usize, hires: bool, opt: Option<usize>) {
        let mode = self.bgmode & 7;
        let big = self.bgmode & (0x10 << bg) != 0;
        let (tw, th): (usize, usize) = if hires { (16, if big { 16 } else { 8 }) } else if big { (16, 16) } else { (8, 8) };
        let width = if hires { 512 } else { 256 };
        let sc = self.bgsc[bg];
        let map_base = ((sc as usize & 0xFC) << 8) & 0xFFFF;
        let size = sc & 3;
        let chr_base = (((self.bgnba[bg >> 1] >> ((bg & 1) * 4)) & 0xF) as usize) << 13;
        let mut yy = y;
        // mosaic: the whole block repeats its first line
        let msize = (self.mosaic >> 4) as usize + 1;
        let mosaic = self.mosaic & (1 << bg) != 0 && msize > 1;
        if mosaic { yy = y - (y - self.mosaic_start as usize) % msize; }
        let hofs = self.hofs[bg] as usize; let vofs = self.vofs[bg] as usize;
        let pal_shift = match bpp { 2 => 2, 4 => 4, _ => 0 };
        let pal_base = if mode == 0 { bg * 32 } else { 0 };
        let direct = bpp == 8 && self.cgwsel & 1 != 0;
        let tiles = width / tw + 1;
        let first_col = hofs / tw;
        let mut px = 0usize;
        let start = hofs % tw;
        let mut col_buf = core::mem::replace(&mut self.bg_col[bg], [0; 512]);
        let mut pri_buf = core::mem::replace(&mut self.bg_pri[bg], [0; 512]);
        for t in 0..tiles {
            // offset per tile (modes 2, 4, 6) from BG3's map
            let (mut hofs_t, mut vofs_t) = (hofs, vofs);
            if let Some(opt_bg) = opt { if t > 0 {
                let osc = self.bgsc[opt_bg]; let obase = ((osc as usize & 0xFC) << 8) & 0xFFFF; let osize = osc & 3;
                let ohofs = self.hofs[opt_bg] as usize; let ovofs = self.vofs[opt_bg] as usize;
                let ocol = (t - 1) + (ohofs >> 3); let orow = ovofs >> 3;
                let read = |ppu_vram: &[u8], col: usize, row: usize| -> u16 {
                    let mut a = obase + ((row & 31) << 6) + ((col & 31) << 1);
                    if col & 32 != 0 && osize & 1 != 0 { a += 0x800; }
                    if row & 32 != 0 && osize & 2 != 0 { a += if osize & 1 != 0 { 0x1000 } else { 0x800 }; }
                    ppu_vram[a & 0xFFFF] as u16 | (ppu_vram[(a + 1) & 0xFFFF] as u16) << 8
                };
                let bit = if bg == 0 { 0x2000 } else { 0x4000 };
                if mode == 4 {
                    let e = read(&self.vram, ocol, orow);
                    if e & bit != 0 { if e & 0x8000 != 0 { vofs_t = (e & 0x3FF) as usize; } else { hofs_t = ((e as usize & 0x3F8) | (hofs & 7)) & 0x3FF; } }
                } else {
                    let h = read(&self.vram, ocol, orow); let v = read(&self.vram, ocol, orow + 1);
                    if h & bit != 0 { hofs_t = ((h as usize & 0x3F8) | (hofs & 7)) & 0x3FF; }
                    if v & bit != 0 { vofs_t = (v & 0x3FF) as usize; }
                }
            } }
            let xx = (first_col + t) * tw + if hofs_t != hofs { hofs_t - hofs } else { 0 };
            let col = (xx / tw) & 63; let yy2 = yy + vofs_t; let row = (yy2 / th) & 63;
            let mut a = map_base + ((row & 31) << 6) + ((col & 31) << 1);
            if col & 32 != 0 && size & 1 != 0 { a += 0x800; }
            if row & 32 != 0 && size & 2 != 0 { a += if size & 1 != 0 { 0x1000 } else { 0x800 }; }
            let entry = self.vram[a & 0xFFFF] as u16 | (self.vram[(a + 1) & 0xFFFF] as u16) << 8;
            let mut tile = (entry & 0x3FF) as usize;
            let pal = ((entry >> 10) & 7) as u8;
            let pri = ((entry >> 13) & 1) as u8;
            let hflip = entry & 0x4000 != 0; let vflip = entry & 0x8000 != 0;
            let mut fy = yy2 % th;
            if vflip { fy = th - 1 - fy; }
            if fy >= 8 { tile += 16; fy -= 8; }
            // the tile's pixels across its width (one or two 8-pixel tiles)
            for half in 0..(tw / 8) {
                let ht = if hflip { tw / 8 - 1 - half } else { half };
                let tnum = (tile + ht) & 0x3FF;
                let ca = chr_base + tnum * 8 * bpp as usize + fy * 2;
                let mut planes = [0u8; 8];
                for p in 0..(bpp as usize / 2) { planes[p * 2] = self.vram[(ca + p * 16) & 0xFFFF]; planes[p * 2 + 1] = self.vram[(ca + p * 16 + 1) & 0xFFFF]; }
                for i in 0..8 {
                    let bitpos = if hflip { i } else { 7 - i };
                    let mut idx = 0u8;
                    for p in 0..bpp as usize { idx |= ((planes[p] >> bitpos) & 1) << p; }
                    let sx = half * 8 + i;
                    if t == 0 && sx < start { continue; }
                    if px >= width { break; }
                    if idx == 0 { col_buf[px] = 0; } else {
                        let c = if direct { Self::direct_colour(idx, pal) } else { self.cgram[(pal_base + ((pal as usize) << pal_shift) + idx as usize) & 0xFF] };
                        col_buf[px] = c | 0x8000;
                    }
                    pri_buf[px] = pri;
                    px += 1;
                }
            }
            if px >= width { break; }
        }
        if mosaic {
            let step = if hires { msize * 2 } else { msize };
            let mut x = 0;
            while x < width { let (c, p) = (col_buf[x], pri_buf[x]); for k in 1..step { if x + k < width { col_buf[x + k] = c; pri_buf[x + k] = p; } } x += step; }
        }
        self.bg_col[bg] = col_buf; self.bg_pri[bg] = pri_buf;
    }

    fn render_mode7(&mut self, y: usize) {
        #[inline] fn clip13(v: u16) -> i32 { ((v as i32) << 19) >> 19 }
        let a = self.m7a as i16 as i32; let b = self.m7b as i16 as i32; let c = self.m7c as i16 as i32; let d = self.m7d as i16 as i32;
        let cx = clip13(self.m7x); let cy = clip13(self.m7y);
        let hofs = clip13(self.m7hofs); let vofs = clip13(self.m7vofs);
        let msize = (self.mosaic >> 4) as usize + 1;
        let mut yy = y as i32;
        if self.mosaic & 1 != 0 && msize > 1 { yy = (y - (y - self.mosaic_start as usize) % msize) as i32; }
        let yv = if self.m7sel & 2 != 0 { 255 - yy } else { yy };
        let ox = clip13(((hofs - cx) & 0x1FFF) as u16); let oy = clip13(((vofs - cy) & 0x1FFF) as u16);
        let px0 = ((a * ox) & !63) + ((b * yv) & !63) + ((b * oy) & !63) + (cx << 8);
        let py0 = ((c * ox) & !63) + ((d * yv) & !63) + ((d * oy) & !63) + (cy << 8);
        let extbg = self.setini & 0x40 != 0;
        let direct = self.cgwsel & 1 != 0;
        for x in 0..256usize {
            let xv = if self.m7sel & 1 != 0 { 255 - x as i32 } else { x as i32 };
            let px = px0 + a * xv; let py = py0 + c * xv;
            let (tx, ty) = (px >> 8, py >> 8);
            let outside = (tx | ty) as u32 & !0x3FF != 0;
            let pixel = if outside && self.m7sel & 0xC0 == 0x80 { 0 } else {
                let tile = if outside && self.m7sel & 0xC0 == 0xC0 { 0 } else { self.vram[((((ty >> 3) & 127) * 128 + ((tx >> 3) & 127)) as usize) * 2] as usize };
                self.vram[(tile * 64 + ((ty & 7) * 8 + (tx & 7)) as usize) * 2 + 1]
            };
            if pixel == 0 { self.bg_col[0][x] = 0; } else { self.bg_col[0][x] = (if direct { Self::direct_colour(pixel, 0) } else { self.cgram[pixel as usize] }) | 0x8000; }
            self.bg_pri[0][x] = 0;
            if extbg {
                let p = pixel & 0x7F;
                if p == 0 { self.bg_col[1][x] = 0; } else { self.bg_col[1][x] = self.cgram[p as usize] | 0x8000; }
                self.bg_pri[1][x] = pixel >> 7;
            }
        }
        if self.mosaic & 1 != 0 && msize > 1 {
            let mut x = 0;
            while x < 256 { for k in 1..msize { if x + k < 256 { self.bg_col[0][x + k] = self.bg_col[0][x]; if extbg { self.bg_col[1][x + k] = self.bg_col[1][x]; self.bg_pri[1][x + k] = self.bg_pri[1][x]; } } } x += msize; }
        }
    }

    fn render_obj(&mut self, y: usize) {
        self.obj_col = [0; 256]; self.obj_pri = [0xFF; 256];
        let (small, large) = OBJ_SIZES[(self.objsel >> 5) as usize];
        let name_base = ((self.objsel & 7) as usize) << 14;
        let name_gap = ((((self.objsel >> 3) & 3) as usize) + 1) << 13;
        let first = if self.oam_priority { ((self.oam_addr >> 2) & 0x7F) as usize } else { 0 };
        let line = y as i32;
        let mut found: Vec<(usize, i32, i32, u8, u8)> = Vec::with_capacity(32);   // index, x, row in sprite, w, h
        for n in 0..128 {
            let i = (first + n) & 0x7F;
            let o = &self.oam[i * 4..i * 4 + 4];
            let hi = (self.oam[0x200 + (i >> 2)] >> ((i & 3) * 2)) & 3;
            let (w, h) = if hi & 2 != 0 { large } else { small };
            let x = o[0] as i32 | ((hi & 1) as i32) << 8;
            let x = if x >= 256 { x - 512 } else { x };
            let sy = o[1] as i32;
            // vertical position wraps at 256; rows above the top come from the bottom
            let row = (line - sy) & 0xFF;
            if row >= h as i32 { continue; }
            if x <= -(w as i32) || x > 255 { if x != -256 { continue; } }
            if found.len() == 32 { self.obj_range_over = true; break; }
            found.push((i, x, row, w, h));
        }
        // tiles are fetched from the last sprite found to the first; past 34 the rest are dropped
        let mut tiles = 0usize;
        for &(i, x, row, w, h) in found.iter().rev() {
            let o = &self.oam[i * 4..i * 4 + 4];
            let tile = o[2] as usize | ((o[3] & 1) as usize) << 8;
            let pal = ((o[3] >> 1) & 7) as u8; let pri = (o[3] >> 4) & 3;
            let hflip = o[3] & 0x40 != 0; let vflip = o[3] & 0x80 != 0;
            let mut r = row as usize; if vflip { r = h as usize - 1 - r; }
            let trow = r >> 3; let fy = r & 7;
            let cols = (w / 8) as usize;
            for c in 0..cols {
                let sx = x + (c as i32) * 8;
                if sx <= -8 || sx > 255 { continue; }
                if tiles >= 34 { self.obj_time_over = true; break; }
                tiles += 1;
                let tc = if hflip { cols - 1 - c } else { c };
                let tn = (tile & 0x100) | ((tile + trow * 16) & 0xF0) | ((tile + tc) & 0x0F);
                let ca = name_base + (if tn & 0x100 != 0 { name_gap } else { 0 }) + (tn & 0xFF) * 32 + fy * 2;
                let p0 = self.vram[ca & 0xFFFF]; let p1 = self.vram[(ca + 1) & 0xFFFF]; let p2 = self.vram[(ca + 16) & 0xFFFF]; let p3 = self.vram[(ca + 17) & 0xFFFF];
                for k in 0..8usize {
                    let px = sx + k as i32;
                    if !(0..256).contains(&px) { continue; }
                    let bit = if hflip { k } else { 7 - k };
                    let idx = ((p0 >> bit) & 1) | ((p1 >> bit) & 1) << 1 | ((p2 >> bit) & 1) << 2 | ((p3 >> bit) & 1) << 3;
                    if idx == 0 { continue; }
                    let px = px as usize;
                    self.obj_col[px] = self.cgram[128 + (pal as usize) * 16 + idx as usize] | 0x8000;
                    self.obj_pri[px] = pri;
                    self.obj_math[px] = pal >= 4;
                }
            }
        }
    }

    fn windows(&mut self) {
        let (l1, r1, l2, r2) = (self.wh[0] as usize, self.wh[1] as usize, self.wh[2] as usize, self.wh[3] as usize);
        for layer in 0..6 {
            let (sel, logic) = match layer {
                0 => (self.w12sel & 0xF, self.wbglog & 3), 1 => (self.w12sel >> 4, (self.wbglog >> 2) & 3),
                2 => (self.w34sel & 0xF, (self.wbglog >> 4) & 3), 3 => (self.w34sel >> 4, (self.wbglog >> 6) & 3),
                4 => (self.wobjsel & 0xF, self.wobjlog & 3), _ => (self.wobjsel >> 4, (self.wobjlog >> 2) & 3),
            };
            let en1 = sel & 2 != 0; let inv1 = sel & 1 != 0; let en2 = sel & 8 != 0; let inv2 = sel & 4 != 0;
            let w = &mut self.win[layer];
            if !en1 && !en2 { *w = [false; 256]; continue; }
            for x in 0..256 {
                let a1 = (x >= l1 && x <= r1) != inv1;
                let a2 = (x >= l2 && x <= r2) != inv2;
                w[x] = match (en1, en2) {
                    (true, false) => a1, (false, true) => a2,
                    _ => match logic { 0 => a1 | a2, 1 => a1 & a2, 2 => a1 ^ a2, _ => !(a1 ^ a2) },
                };
            }
        }
    }

    /// Draws screen line `y` (0-based) into the framebuffer.
    pub fn render_line(&mut self, y: usize) {
        if y >= MAX_H || self.skip { return; }
        let mut fb = core::mem::take(&mut self.fb);
        self.draw(y, &mut fb[y * W * 4..(y + 1) * W * 4]);
        self.fb = fb;
    }
    fn draw(&mut self, y: usize, row: &mut [u8]) {
        if self.forced_blank() { for p in row.chunks_exact_mut(4) { p.copy_from_slice(&[0, 0, 0, 255]); } return; }
        let mode = self.bgmode & 7;
        let hires = mode == 5 || mode == 6;
        let layers = self.tm | self.ts;
        // backgrounds
        match mode {
            0 => for bg in 0..4 { if layers & (1 << bg) != 0 { self.render_bg(bg, 2, y, false, None); } },
            1 => { if layers & 1 != 0 { self.render_bg(0, 4, y, false, None); } if layers & 2 != 0 { self.render_bg(1, 4, y, false, None); } if layers & 4 != 0 { self.render_bg(2, 2, y, false, None); } }
            2 => { if layers & 1 != 0 { self.render_bg(0, 4, y, false, Some(2)); } if layers & 2 != 0 { self.render_bg(1, 4, y, false, Some(2)); } }
            3 => { if layers & 1 != 0 { self.render_bg(0, 8, y, false, None); } if layers & 2 != 0 { self.render_bg(1, 4, y, false, None); } }
            4 => { if layers & 1 != 0 { self.render_bg(0, 8, y, false, Some(2)); } if layers & 2 != 0 { self.render_bg(1, 2, y, false, Some(2)); } }
            5 => { if layers & 1 != 0 { self.render_bg(0, 4, y, true, None); } if layers & 2 != 0 { self.render_bg(1, 2, y, true, None); } }
            6 => { if layers & 1 != 0 { self.render_bg(0, 4, y, true, Some(2)); } }
            _ => self.render_mode7(y),
        }
        if layers & 0x10 != 0 { self.render_obj(y); } else { self.obj_pri = [0xFF; 256]; }
        self.windows();
        let order: &[Pri] = match mode { 0 => ORDER_0, 1 => if self.bgmode & 8 != 0 { ORDER_1P } else { ORDER_1 }, 2..=5 => ORDER_2, 6 => ORDER_6, _ => ORDER_7 };
        let extbg = mode == 7 && self.setini & 0x40 != 0;
        let bright = (self.inidisp & 0xF) as u32;
        let backdrop = self.cgram[0];
        let fixed = self.coldata;
        let (tm, ts, tmw, tsw) = (self.tm, self.ts, self.tmw, self.tsw);
        let (cgwsel, cgadsub) = (self.cgwsel, self.cgadsub);
        let sub_layers = cgwsel & 2 != 0;
        let blend = hires || self.setini & 8 != 0;
        for x in 0..W {
            // pick the frontmost pixel of a screen; returns (colour, layer)
            let pick = |enable: u8, winmask: u8, sub: bool| -> (u16, u8) {
                for &(layer, pri) in order {
                    if enable & (1 << layer) == 0 { continue; }
                    if winmask & (1 << layer) != 0 && self.win[layer as usize][x] { continue; }
                    if layer == 4 {
                        if self.obj_pri[x] == pri { return (self.obj_col[x] & 0x7FFF, 4); }
                    } else {
                        let l = layer as usize;
                        if mode == 7 && l == 1 && !extbg { continue; }
                        let xi = if hires { x * 2 + if sub { 0 } else { 1 } } else { x };
                        let c = self.bg_col[l][xi];
                        if c & 0x8000 != 0 && (self.bg_pri[l][xi] == pri || (mode == 7 && l == 0)) { return (c & 0x7FFF, layer); }
                    }
                }
                (0, 5)
            };
            let (mut mc, ml) = pick(tm, tmw, false);
            if ml == 5 { mc = backdrop; }
            // clip to black and colour math windows
            let in_win = self.win[5][x];
            let clip = match cgwsel >> 6 { 0 => false, 1 => !in_win, 2 => in_win, _ => true };
            let prevent = match (cgwsel >> 4) & 3 { 0 => false, 1 => !in_win, 2 => in_win, _ => true };
            let math_layer = if ml == 4 { self.obj_math[x] && cgadsub & 0x10 != 0 } else if ml == 5 { cgadsub & 0x20 != 0 } else { cgadsub & (1 << ml) != 0 };
            let mut r = (mc & 31) as i32; let mut g = ((mc >> 5) & 31) as i32; let mut b = ((mc >> 10) & 31) as i32;
            if clip { r = 0; g = 0; b = 0; }
            let (sc, sl) = if sub_layers || blend { pick(ts, tsw, true) } else { (0, 5) };
            if math_layer && !prevent {
                let (s, sub_is_fixed) = if sub_layers && sl != 5 { (sc, false) } else { (fixed, true) };
                let (sr, sg, sb) = ((s & 31) as i32, ((s >> 5) & 31) as i32, ((s >> 10) & 31) as i32);
                let half = cgadsub & 0x40 != 0 && !clip && !(sub_layers && sub_is_fixed);
                if cgadsub & 0x80 != 0 { r -= sr; g -= sg; b -= sb; } else { r += sr; g += sg; b += sb; }
                if half { r >>= 1; g >>= 1; b >>= 1; }
                r = r.clamp(0, 31); g = g.clamp(0, 31); b = b.clamp(0, 31);
            } else if blend && sl != 5 {
                // the 512-pixel modes: the two half pixels average out on a television
                r = (r + (sc & 31) as i32) >> 1; g = (g + ((sc >> 5) & 31) as i32) >> 1; b = (b + ((sc >> 10) & 31) as i32) >> 1;
            }
            let c = r as u16 | (g as u16) << 5 | (b as u16) << 10;
            row[x * 4..x * 4 + 4].copy_from_slice(&rgb(c, bright));
        }
    }
    /// The mosaic blocks start over on this line (the first line of the frame).
    pub fn mosaic_reset(&mut self, y: u16) { self.mosaic_start = y; }
}
impl Ppu {
    pub fn bgmode_dbg(&self) -> u8 { self.bgmode }
    pub fn tm_dbg(&self) -> u8 { self.tm }
}
