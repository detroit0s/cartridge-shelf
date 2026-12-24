//! The K1GE (Neo Geo Pocket) and K2GE (Color) graphics: a 160 x 152 screen, two scroll planes of
//! 32 x 32 tiles (8 x 8, 2 bits a pixel, flips), 64 sprites of 8 x 8 with chaining to the previous
//! one and three priority levels, a window with its own outside colour, 16 palettes of 4 for each
//! layer in colour mode, three shades of grey per layer in monochrome mode, a negative switch and
//! the vertical blank and line interrupts. 199 lines a frame, 152 of them drawn.

use crate::prelude::*;

pub const W: usize = 160;
pub const H: usize = 152;
pub const LINES: u16 = 199;

crate::snap_struct!(Gfx { regs, scroll, chars, sprites, spr_pal, pal, mono, line, blank, k2ge_mode, win, s1, s2, spr_off, plane_swap, bgc, oowc, negative });
pub struct Gfx {
    /// 0x8000-0x80FF
    pub regs: Vec<u8>,
    /// 0x9000-0x9FFF
    pub scroll: Vec<u8>,
    /// 0xA000-0xBFFF
    pub chars: Vec<u8>,
    /// 0x8800-0x88FF
    pub sprites: Vec<u8>,
    /// 0x8C00-0x8C3F
    pub spr_pal: Vec<u8>,
    /// 0x8200-0x83FF
    pub pal: Vec<u8>,
    /// 0x8100-0x8117 (the 24 monochrome palette bytes)
    pub mono: Vec<u8>,
    pub line: u16,
    blank: bool,
    pub k2ge_mode: u8,
    // the settings latched at the start of each line
    win: [u8; 4],
    s1: [u8; 2],
    s2: [u8; 2],
    spr_off: [u8; 2],
    plane_swap: bool,
    bgc: u8,
    oowc: u8,
    negative: bool,
    pub fb: Vec<u8>,
    pub skip: bool,
}

impl Gfx {
    pub fn new() -> Gfx {
        let mut g = Gfx {
            regs: vec![0; 0x100], scroll: vec![0; 0x1000], chars: vec![0; 0x2000], sprites: vec![0; 0x100], spr_pal: vec![0; 0x40], pal: vec![0; 0x200], mono: vec![0; 0x18],
            line: 0, blank: false, k2ge_mode: 0, win: [0, 0, 0xFF, 0xFF], s1: [0; 2], s2: [0; 2], spr_off: [0; 2], plane_swap: false, bgc: 7, oowc: 0, negative: false,
            fb: vec![0; W * H * 4], skip: false,
        };
        g.reset(true);
        g
    }
    pub fn reset(&mut self, colour: bool) {
        for b in self.mono.iter_mut() { *b = 7; }
        self.regs[0x00] = 0xC0; self.regs[0x02] = 0; self.regs[0x03] = 0; self.regs[0x04] = 0xFF; self.regs[0x05] = 0xFF; self.regs[0x06] = 0xC6;
        self.regs[0x12] = 0; self.regs[0x18] = 0x80;
        self.pal[0x1E0] = 0xFF; self.pal[0x1E1] = 0x0F; self.pal[0x1F0] = 0xFF; self.pal[0x1F1] = 0x0F;
        self.k2ge_mode = if colour { 0 } else { 0x80 };
        self.line = 0; self.blank = false;
        self.latch();
    }
    pub fn read(&self, a: u32) -> u8 {
        match a {
            0x8008 => 0,
            0x8009 => self.line as u8,
            0x8010 => if self.blank { 0x40 } else { 0 },
            0x8000..=0x80FF => self.regs[(a & 0xFF) as usize],
            0x8100..=0x8117 => self.mono[(a - 0x8100) as usize],
            0x8118 => self.regs[0x18],
            0x8200..=0x83FF => self.pal[(a - 0x8200) as usize],
            0x8800..=0x88FF => self.sprites[(a & 0xFF) as usize],
            0x8C00..=0x8C3F => self.spr_pal[(a & 0x3F) as usize],
            0x87E2 => self.k2ge_mode,
            0x9000..=0x9FFF => self.scroll[(a & 0xFFF) as usize],
            0xA000..=0xBFFF => self.chars[(a & 0x1FFF) as usize],
            _ => 0,
        }
    }
    /// Returns true when the write asks for a console reset (0x52 to 0x87E0).
    pub fn write(&mut self, a: u32, v: u8) -> bool {
        match a {
            0x8000 => self.regs[0] = v & 0xC0,
            0x8012 => self.regs[0x12] = v & 0x87,
            0x8030 => self.regs[0x30] = v & 0x80,
            0x8118 => self.regs[0x18] = v & 0xC7,
            0x8000..=0x80FF => self.regs[(a & 0xFF) as usize] = v,
            0x8100..=0x8117 => self.mono[(a - 0x8100) as usize] = v & 7,
            0x8200..=0x83FF => self.pal[(a - 0x8200) as usize] = v,
            0x8800..=0x88FF => self.sprites[(a & 0xFF) as usize] = v,
            0x8C00..=0x8C3F => self.spr_pal[(a & 0x3F) as usize] = v & 0xF,
            0x87E0 => return v == 0x52,
            0x87E2 => self.k2ge_mode = v & 0x80,
            0x9000..=0x9FFF => self.scroll[(a & 0xFFF) as usize] = v,
            0xA000..=0xBFFF => self.chars[(a & 0x1FFF) as usize] = v,
            _ => {}
        }
        false
    }
    fn latch(&mut self) {
        self.win = [self.regs[2], self.regs[3], self.regs[4], self.regs[5]];
        self.s1 = [self.regs[0x32], self.regs[0x33]];
        self.s2 = [self.regs[0x34], self.regs[0x35]];
        self.spr_off = [self.regs[0x20], self.regs[0x21]];
        self.plane_swap = self.regs[0x30] & 0x80 != 0;
        self.bgc = self.regs[0x18];
        self.oowc = self.regs[0x12] & 7;
        self.negative = self.regs[0x12] & 0x80 != 0;
    }

    /// The start of a line: latches the registers, draws it; true when the line interrupt fires.
    pub fn start_line(&mut self) -> bool {
        self.latch();
        if (self.line as usize) < H && !self.skip { self.render(self.line as usize); }
        self.regs[0] & 0x40 != 0 && ((self.line as usize) < H - 1 || self.line == LINES - 1)
    }
    /// The end of a line: true when the vertical blank starts (and its interrupt, if enabled, is due).
    pub fn end_line(&mut self) -> bool {
        self.line += 1;
        if self.line as usize == H { self.blank = true; return true; }
        if self.line >= LINES { self.line = 0; self.blank = false; }
        false
    }
    pub fn vblank_irq_enabled(&self) -> bool { self.regs[0] & 0x80 != 0 }

    fn colour12(&self, c: u16) -> [u8; 4] {
        let c = if self.negative { !c } else { c };
        [((c & 0xF) * 17) as u8, (((c >> 4) & 0xF) * 17) as u8, (((c >> 8) & 0xF) * 17) as u8, 255]
    }
    fn pal_word(&self, off: usize) -> u16 { self.pal[off & 0x1FF] as u16 | (self.pal[(off + 1) & 0x1FF] as u16) << 8 }
    /// A monochrome shade 0-7 as a 12-bit colour word (before the negative switch).
    fn mono_word(v: u8) -> u16 { let v = (v & 7) as u16; !((v << 1) | (v << 5) | (v << 9)) & 0xFFF }

    fn render(&mut self, y: usize) {
        let colour = self.k2ge_mode == 0;
        let mut px = [0u16; W];       // 12-bit colour words
        let mut depth = [0u8; W];
        let (wx, wy, ww, wh) = (self.win[0] as usize, self.win[1] as usize, self.win[2] as usize, self.win[3] as usize);
        let oow = if colour { self.pal_word(0x1F0 + (self.oowc as usize) * 2) } else { Self::mono_word(self.oowc) };
        let bg = if colour { self.pal_word(0x1E0 + ((self.bgc & 7) as usize) * 2) } else if self.bgc & 0xC0 == 0x80 { Self::mono_word(self.bgc & 7) } else { 0x0FFF };
        let in_y = y >= wy && y < wy + wh;
        for x in 0..W { px[x] = if in_y && x >= wx && x < wx + ww { bg } else { oow }; }
        if in_y {
            let (x0, x1) = (wx.min(W), (wx + ww).min(W));
            // planes: depth 3 behind, depth 5 in front
            let (back, front) = if self.plane_swap { (0usize, 1usize) } else { (1, 0) };   // 0 = scroll 1, 1 = scroll 2
            self.plane(y, back, 3, &mut px, &mut depth, x0, x1, colour);
            self.plane(y, front, 5, &mut px, &mut depth, x0, x1, colour);
            // sprites
            let (mut lx, mut ly) = (0i32, 0i32);
            for i in 0..64 {
                let b = &self.sprites[i * 4..i * 4 + 4];
                let word = b[0] as u16 | (b[1] as u16) << 8;
                let (mut sx, mut sy) = (b[2] as i32, b[3] as i32);
                if word & 0x400 != 0 { sx += lx; }
                if word & 0x200 != 0 { sy += ly; }
                lx = sx; ly = sy;
                let prio = ((word >> 11) & 3) as u8;
                if prio == 0 { continue; }
                let mut x = sx + self.spr_off[0] as i32;
                let mut yy = sy + self.spr_off[1] as i32;
                x = if (x & 0xFF) > 248 { (x & 0xFF) - 256 } else { x & 0xFF };
                yy = if (yy & 0xFF) > 248 { (yy & 0xFF) - 256 } else { yy & 0xFF };
                let row = y as i32 - yy;
                if row < 0 || row > 7 { continue; }
                let row = if word & 0x4000 != 0 { 7 - row } else { row } as usize;
                let tile = (word & 0x1FF) as usize;
                let mut data = self.chars[tile * 16 + row * 2] as u16 | (self.chars[tile * 16 + row * 2 + 1] as u16) << 8;
                if word & 0x8000 != 0 { data = Self::flip2(data); }
                let d = prio << 1;
                for p in 0..8 {
                    let c = ((data >> (14 - p * 2)) & 3) as usize;
                    if c == 0 { continue; }
                    let xx = x + p as i32;
                    if xx < x0 as i32 || xx >= x1 as i32 { continue; }
                    let xx = xx as usize;
                    if d <= depth[xx] { continue; }
                    let col = if colour { self.pal_word(((self.spr_pal[i] & 0xF) as usize) * 8 + c * 2) }
                              else { Self::mono_word(self.mono[(if word & 0x2000 != 0 { 4 } else { 0 }) + c]) };
                    px[xx] = col; depth[xx] = d;
                }
            }
        }
        let o = y * W * 4;
        for x in 0..W { let c = self.colour12(px[x]); self.fb[o + x * 4..o + x * 4 + 4].copy_from_slice(&c); }
    }
    fn flip2(v: u16) -> u16 {
        let mut r = 0u16;
        for p in 0..8 { r |= ((v >> (p * 2)) & 3) << (14 - p * 2); }
        r
    }
    fn plane(&self, y: usize, which: usize, d: u8, px: &mut [u16; W], depth: &mut [u8; W], x0: usize, x1: usize, colour: bool) {
        let (sx, sy, map, pal_base, mono_base) = if which == 0 { (self.s1[0] as usize, self.s1[1] as usize, 0usize, 0x80usize, 0x08usize) } else { (self.s2[0] as usize, self.s2[1] as usize, 0x800usize, 0x100usize, 0x10usize) };
        let line = (y + sy) & 0xFF;
        let row = line & 7;
        for i in 0..32 {
            let e = map + (i + (line >> 3) * 32) * 2;
            let word = self.scroll[e] as u16 | (self.scroll[e + 1] as u16) << 8;
            let tile = (word & 0x1FF) as usize;
            let r = if word & 0x4000 != 0 { 7 - row } else { row };
            let mut data = self.chars[tile * 16 + r * 2] as u16 | (self.chars[tile * 16 + r * 2 + 1] as u16) << 8;
            if data == 0 { continue; }
            if word & 0x8000 != 0 { data = Self::flip2(data); }
            let base_x = ((i * 8).wrapping_sub(sx)) & 0xFF;
            for p in 0..8 {
                let c = ((data >> (14 - p * 2)) & 3) as usize;
                if c == 0 { continue; }
                let x = (base_x + p) & 0xFF;
                if x < x0 || x >= x1 { continue; }
                if d <= depth[x] { continue; }
                let col = if colour { self.pal_word(pal_base + (((word >> 9) & 0xF) as usize) * 8 + c * 2) }
                          else { Self::mono_word(self.mono[mono_base + (if word & 0x2000 != 0 { 4 } else { 0 }) + c]) };
                px[x] = col; depth[x] = d;
            }
        }
    }
}
