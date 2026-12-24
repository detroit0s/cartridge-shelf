//! The WonderSwan display: 224 x 144, two tile layers of 32 x 32 (8 x 8 tiles of 2 or 4 bits a
//! pixel, planar or packed, with flips), 128 sprites of 8 x 8 with a priority bit against the second
//! layer, a window for the second layer and one for the sprites, 16 palettes of 4 (or of 16 in
//! colour mode), eight shades of grey in a pool for the monochrome modes, the line compare
//! interrupt and the vertical blank. 159 lines a frame by default (port 0x16 sets the total).
//! Tiles, maps, the sprite table and the colour palettes all live in the console's RAM.

use crate::prelude::*;

pub const W: usize = 224;
pub const H: usize = 144;

crate::snap_struct!(Gfx { regs, vmode, line, spr_active, spr_next, spr_count });
pub struct Gfx {
    /// ports 0x00-0x3F
    pub regs: [u8; 0x40],
    /// port 0x60
    pub vmode: u8,
    pub line: u16,
    spr_active: Vec<u8>,
    spr_next: Vec<u8>,
    spr_count: u8,
    pub fb: Vec<u8>,
    pub skip: bool,
    /// the picture turned for a vertical game: 144 wide, 224 tall
    pub vertical: bool,
}

impl Gfx {
    pub fn new(vertical: bool) -> Gfx {
        let mut g = Gfx { regs: [0; 0x40], vmode: 0, line: 0, spr_active: vec![0; 512], spr_next: vec![0; 512], spr_count: 0, fb: vec![0; W * H * 4], skip: false, vertical };
        g.regs[0x03] = 0xBB; g.regs[0x16] = 158;
        g
    }
    pub fn width(&self) -> usize { if self.vertical { H } else { W } }
    pub fn height(&self) -> usize { if self.vertical { W } else { H } }
    pub fn read(&self, port: u8) -> u8 {
        match port {
            0x02 => self.line as u8,
            0x04 => self.regs[4] & 0x3F,
            0x60 => self.vmode,
            0x00..=0x3F => self.regs[port as usize],
            _ => 0,
        }
    }
    pub fn write(&mut self, port: u8, v: u8) {
        match port {
            0x60 => self.vmode = v,
            0x02 => {}
            0x00..=0x3F => self.regs[port as usize] = v,
            _ => {}
        }
    }
    pub fn total_lines(&self) -> u16 { (self.regs[0x16] as u16).max(H as u16 - 1) + 1 }

    /// The start of a line: draws it (lines 0-143), latches the sprite table at 142, swaps it at 144.
    /// Returns true at line 144, the vertical blank.
    pub fn start_line(&mut self, ram: &[u8]) -> bool {
        let y = self.line as usize;
        if y < H && !self.skip { self.render(ram, y); }
        if y == 142 {
            let base = ((self.regs[4] & 0x3F) as usize) * 0x200 + self.regs[5] as usize * 4;
            let count = (self.regs[6] as usize).min(128);
            self.spr_count = count as u8;
            for i in 0..count * 4 { self.spr_next[i] = ram[(base + i) & 0xFFFF]; }
        }
        if y == H { core::mem::swap(&mut self.spr_active, &mut self.spr_next); return true; }
        false
    }
    /// The end of a line: true when the new line is the compare line.
    pub fn end_line(&mut self) -> bool {
        self.line = (self.line + 1) % self.total_lines();
        self.line == self.regs[0x03] as u16
    }

    fn colour_mode(&self) -> bool { self.vmode & 0xE0 != 0 }
    /// A grey shade from the pool (0 = lightest).
    fn grey(&self, pool_index: u8) -> [u8; 4] {
        let r = self.regs[0x1C + (pool_index as usize & 7) / 2];
        let n = if pool_index & 1 != 0 { r >> 4 } else { r & 0xF };
        let v = 255 - n * 17;
        [v, v, (v as u16 * 15 / 16) as u8, 255]
    }
    fn colour_word(ram: &[u8], palette: usize, entry: usize) -> [u8; 4] {
        let o = 0xFE00 + palette * 32 + entry * 2;
        let c = ram[o] as u16 | ((ram[o + 1] & 0xF) as u16) << 8;
        [((c >> 8) * 17) as u8, (((c >> 4) & 0xF) * 17) as u8, ((c & 0xF) * 17) as u8, 255]
    }
    /// One row (8 pixel indices) of a tile.
    fn tile_row(&self, ram: &[u8], tile: usize, bank: bool, row: usize, hflip: bool) -> [u8; 8] {
        let mode = self.vmode >> 5;
        let mut px = [0u8; 8];
        if mode < 6 {
            let base = if bank && mode != 0 { 0x4000 } else { 0x2000 } + tile * 16 + row * 2;
            let (p0, p1) = (ram[base & 0xFFFF], ram[(base + 1) & 0xFFFF]);
            for x in 0..8 { let b = 7 - x; px[x] = (p0 >> b) & 1 | ((p1 >> b) & 1) << 1; }
        } else {
            let base = if bank { 0x8000 } else { 0x4000 } + tile * 32 + row * 4;
            if mode == 6 {
                let p = [ram[base & 0xFFFF], ram[(base + 1) & 0xFFFF], ram[(base + 2) & 0xFFFF], ram[(base + 3) & 0xFFFF]];
                for x in 0..8 { let b = 7 - x; px[x] = (p[0] >> b) & 1 | ((p[1] >> b) & 1) << 1 | ((p[2] >> b) & 1) << 2 | ((p[3] >> b) & 1) << 3; }
            } else {
                for x in 0..8 { let b = ram[(base + x / 2) & 0xFFFF]; px[x] = if x & 1 == 0 { b >> 4 } else { b & 0xF }; }
            }
        }
        if hflip { px.reverse(); }
        px
    }
    fn mono_index(&self, palette: usize, c: usize) -> u8 {
        let r = self.regs[0x20 + palette * 2 + c / 2];
        if c & 1 != 0 { (r >> 4) & 7 } else { r & 7 }
    }
    fn put(&mut self, x: usize, y: usize, c: [u8; 4]) {
        let o = if self.vertical { ((x * H) + (H - 1 - y)) * 4 } else { (y * W + x) * 4 };
        self.fb[o..o + 4].copy_from_slice(&c);
    }

    fn render(&mut self, ram: &[u8], y: usize) {
        let colour = self.colour_mode();
        let ctl = self.regs[0];
        let zero_transparent_always = self.vmode & 0x40 != 0;   // modes 2, 3, 6, 7
        let mut px = [[0u8; 4]; W];
        let mut s2_solid = [false; W];
        // background colour
        let bgc = self.regs[1];
        let bg = if colour { Self::colour_word(ram, (bgc >> 4) as usize, (bgc & 0xF) as usize) } else { self.grey(bgc & 7) };
        for p in px.iter_mut() { *p = bg; }
        // the two layers
        for layer in 0..2 {
            if ctl & (1 << layer) == 0 { continue; }
            let (map, sx, sy) = if layer == 0 { ((self.regs[7] & 0xF) as usize * 0x800, self.regs[0x10] as usize, self.regs[0x11] as usize) } else { ((self.regs[7] >> 4) as usize * 0x800, self.regs[0x12] as usize, self.regs[0x13] as usize) };
            let (win_on, win_outside, wx0, wy0, wx1, wy1) = if layer == 1 && ctl & 0x20 != 0 { (true, ctl & 0x10 != 0, self.regs[8] as usize, self.regs[9] as usize, self.regs[0xA] as usize, self.regs[0xB] as usize) } else { (false, false, 0, 0, 0, 0) };
            let line = (y + sy) & 0xFF;
            let row = line & 7;
            for i in 0..29 {
                let col = ((sx >> 3) + i) & 31;
                let e = map + (line >> 3) * 64 + col * 2;
                let word = ram[e & 0xFFFF] as u16 | (ram[(e + 1) & 0xFFFF] as u16) << 8;
                let tile = (word & 0x1FF) as usize;
                let palette = ((word >> 9) & 0xF) as usize;
                let r = if word & 0x8000 != 0 { 7 - row } else { row };
                let pixels = self.tile_row(ram, tile, word & 0x2000 != 0, r, word & 0x4000 != 0);
                let x0 = (i * 8).wrapping_sub(sx & 7);
                for p in 0..8 {
                    let x = x0.wrapping_add(p);
                    if x >= W { continue; }
                    let c = pixels[p] as usize;
                    if c == 0 && (zero_transparent_always || palette & 4 != 0) { continue; }
                    if win_on {
                        let inside = x >= wx0 && x <= wx1 && y >= wy0 && y <= wy1;
                        if inside == win_outside { continue; }
                    }
                    px[x] = if colour { Self::colour_word(ram, palette, c) } else { self.grey(self.mono_index(palette, c)) };
                    if layer == 1 { s2_solid[x] = true; }
                }
            }
        }
        // sprites: lower indexes in front
        if ctl & 4 != 0 {
            let mut taken = [false; W];
            let (swin, sx0, sy0, sx1, sy1) = (ctl & 8 != 0, self.regs[0xC] as usize, self.regs[0xD] as usize, self.regs[0xE] as usize, self.regs[0xF] as usize);
            for i in 0..self.spr_count as usize {
                let s = &self.spr_active[i * 4..i * 4 + 4];
                let attr = s[1];
                let sy = s[2] as i32; let sy = if sy > 150 { sy - 256 } else { sy };
                let row = y as i32 - sy;
                if row < 0 || row > 7 { continue; }
                let sx = s[3] as i32; let sx = if sx >= 249 { sx - 256 } else { sx };
                if sx >= W as i32 { continue; }
                let tile = s[0] as usize | ((attr & 1) as usize) << 8;
                let palette = 8 + ((attr >> 1) & 7) as usize;
                let r = if attr & 0x80 != 0 { 7 - row } else { row } as usize;
                let pixels = self.tile_row(ram, tile, false, r, attr & 0x40 != 0);
                for p in 0..8 {
                    let x = sx + p as i32;
                    if x < 0 || x >= W as i32 { continue; }
                    let x = x as usize;
                    let c = pixels[p] as usize;
                    if c == 0 && (zero_transparent_always || attr & 8 != 0) { continue; }
                    if taken[x] { continue; }
                    if swin {
                        let inside = x >= sx0 && x <= sx1 && y >= sy0 && y <= sy1;
                        if inside == (attr & 0x10 != 0) { continue; }
                    }
                    if attr & 0x20 == 0 && s2_solid[x] { continue; }
                    taken[x] = true;
                    px[x] = if colour { Self::colour_word(ram, palette, c) } else { self.grey(self.mono_index(palette, c)) };
                }
            }
        }
        for x in 0..W { self.put(x, y, px[x]); }
    }
}
