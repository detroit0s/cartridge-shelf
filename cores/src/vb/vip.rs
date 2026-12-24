//! The Virtual Boy's VIP: two 384 x 224 framebuffers per eye of 2-bit shades, 2048 characters of
//! 8 x 8, 16 background maps of 64 x 64 cells, 32 "worlds" drawn back to front in the normal,
//! line-offset (H-bias), affine and object modes, 1024 objects in four groups, four palettes for
//! each, the brightness registers that turn the shades into light, and the frame timing: a frame of
//! 397,824 CPU clocks in four regions, the left eye shown in the second and the right in the
//! fourth, drawing started by the game-start interrupt and finished 125,440 clocks later.
//! We show the left eye in red on black.

use crate::prelude::*;

pub const W: usize = 384;
pub const H: usize = 224;
/// CPU clocks per column and columns per region; four regions a frame.
pub const COLUMN_CLOCKS: u32 = 259;
pub const COLUMNS: u32 = 384;
pub const FRAME_CLOCKS: u32 = COLUMN_CLOCKS * COLUMNS * 4;
const DRAW_CLOCKS: u32 = 4480 * 28;

const LFBEND: u16 = 0x0002; const RFBEND: u16 = 0x0004; const GAMESTART: u16 = 0x0008; const FRAMESTART: u16 = 0x0010; const XPEND: u16 = 0x4000;

crate::snap_struct!(Vip { vram, intpnd, intenb, dpctrl, display_active, xpctrl, brt, rest, frmcyc, spt, gplt, jplt, bkcol, display_fb, drawing_fb, drawing, draw_start, game_counter, column });
pub struct Vip {
    /// 0x00000-0x3FFFF: framebuffers, characters and the 128 KB of DRAM, as the console lays them out
    pub vram: Vec<u8>,
    pub intpnd: u16,
    pub intenb: u16,
    dpctrl: u16,
    display_active: bool,
    xpctrl: u16,
    brt: [u8; 3],
    rest: u8,
    frmcyc: u8,
    spt: [u16; 4],
    gplt: [u8; 4],
    jplt: [u8; 4],
    bkcol: u8,
    display_fb: u8,
    drawing_fb: u8,
    drawing: bool,
    /// column index (0..1536) in the frame at which drawing started
    draw_start: u32,
    game_counter: u8,
    /// the column (0..1536) the frame is at
    pub column: u32,
    pub fb: Vec<u8>,
    pub skip: bool,
}

impl Vip {
    pub fn new() -> Vip {
        Vip { vram: vec![0; 0x40000], intpnd: 0, intenb: 0, dpctrl: 0, display_active: false, xpctrl: 0, brt: [0; 3], rest: 0, frmcyc: 0, spt: [0; 4], gplt: [0; 4], jplt: [0; 4], bkcol: 0, display_fb: 0, drawing_fb: 0, drawing: false, draw_start: 0, game_counter: 0, column: 0, fb: vec![0; W * H * 4], skip: false }
    }
    pub fn irq(&self) -> bool { self.intpnd & self.intenb != 0 }

    // ---- memory
    fn map(a: u32) -> Option<usize> {
        let a = a & 0x7FFFF;
        match a >> 16 {
            0..=3 => Some(a as usize),
            7 => { let c = (a & 0x7FFF) as usize; Some(0x6000 + (c >> 13) * 0x8000 + (c & 0x1FFF)) }
            _ => None,
        }
    }
    pub fn read8(&self, a: u32) -> u8 { match Self::map(a) { Some(i) => self.vram[i], None => self.read16(a & !1) as u8 } }
    pub fn read16(&self, a: u32) -> u16 {
        if let Some(i) = Self::map(a & !1) { return u16::from_le_bytes([self.vram[i], self.vram[i + 1]]); }
        let a = a & 0x7FFFF;
        if a < 0x5E000 { return 0; }
        match a & 0xFE {
            0x00 => self.intpnd, 0x02 => self.intenb,
            0x20 => {
                let mut v = (self.dpctrl & 0x702) | 0x40;
                let region = self.column / COLUMNS;
                if self.display_active && (region == 1 || region == 3) { v |= if self.display_fb == 0 { 0x04 | 0x08 } else { 0x10 | 0x20 }; }
                v
            }
            0x24 => self.brt[0] as u16, 0x26 => self.brt[1] as u16, 0x28 => self.brt[2] as u16, 0x2A => self.rest as u16,
            0x30 => 0xFFFF,
            0x40 => {
                let mut v = self.xpctrl & 2;
                if self.drawing {
                    v |= if self.drawing_fb == 0 { 0x04 } else { 0x08 };
                    let t = (self.column - self.draw_start) * COLUMN_CLOCKS;
                    if t >= 4480 && t % 4480 < 1120 { v |= 0x8000 | (((t / 4480 - 1) as u16) & 0x1F) << 8; }
                }
                v
            }
            0x44 => 2,
            0x48 | 0x4A | 0x4C | 0x4E => self.spt[((a & 0xE) >> 1) as usize - 4],
            0x60 | 0x62 | 0x64 | 0x66 => self.gplt[((a & 6) >> 1) as usize] as u16,
            0x68 | 0x6A | 0x6C | 0x6E => self.jplt[((a & 6) >> 1) as usize] as u16,
            0x70 => self.bkcol as u16,
            _ => 0,
        }
    }
    pub fn write8(&mut self, a: u32, v: u8) { match Self::map(a) { Some(i) => self.vram[i] = v, None => self.write16(a & !1, v as u16) } }
    pub fn write16(&mut self, a: u32, v: u16) {
        if let Some(i) = Self::map(a & !1) { self.vram[i] = v as u8; self.vram[i + 1] = (v >> 8) as u8; return; }
        let a = a & 0x7FFFF;
        if a < 0x5E000 { return; }
        match a & 0xFE {
            0x02 => self.intenb = v & 0xE01F,
            0x04 => self.intpnd &= !v,
            0x22 => {
                self.dpctrl = v & 0x703;
                if v & 1 != 0 { self.display_active = false; self.intpnd &= !0x801F; }
            }
            0x24 => self.brt[0] = v as u8, 0x26 => self.brt[1] = v as u8, 0x28 => self.brt[2] = v as u8, 0x2A => self.rest = v as u8,
            0x2E => self.frmcyc = (v & 0xF) as u8,
            0x42 => {
                self.xpctrl = v & 0x1F02;
                if v & 1 != 0 { self.drawing = false; self.intpnd &= !0xE000; self.drawing_fb = self.display_fb; self.display_fb ^= 1; }
            }
            0x48 | 0x4A | 0x4C | 0x4E => self.spt[((a & 0xE) >> 1) as usize - 4] = v & 0x3FF,
            0x60 | 0x62 | 0x64 | 0x66 => self.gplt[((a & 6) >> 1) as usize] = (v & 0xFC) as u8,
            0x68 | 0x6A | 0x6C | 0x6E => self.jplt[((a & 6) >> 1) as usize] = (v & 0xFC) as u8,
            0x70 => self.bkcol = (v & 3) as u8,
            _ => {}
        }
    }
    pub fn read32(&self, a: u32) -> u32 { self.read16(a) as u32 | (self.read16(a.wrapping_add(2)) as u32) << 16 }
    pub fn write32(&mut self, a: u32, v: u32) { self.write16(a, v as u16); self.write16(a.wrapping_add(2), (v >> 16) as u16); }

    // ---- timing: one column (259 clocks) at a time
    /// Advances one column; returns true when the frame is complete (after the right eye).
    pub fn column_done(&mut self) -> bool {
        self.column += 1;
        if self.drawing && (self.column - self.draw_start) * COLUMN_CLOCKS >= DRAW_CLOCKS { self.drawing = false; self.intpnd |= XPEND; }
        match self.column {
            768 => { if self.display_active { self.intpnd |= LFBEND; if !self.skip { self.present(); } } false }
            1536 => { if self.display_active { self.intpnd |= RFBEND; } self.column = 0; self.frame_start(); true }
            _ => false,
        }
    }
    /// Region 0 begins: the frame-start and game-start interrupts, the display latch, the drawing.
    fn frame_start(&mut self) {
        self.display_active = self.dpctrl & 2 != 0;
        if self.display_active { self.intpnd |= FRAMESTART; }
        self.game_counter = self.game_counter.wrapping_add(1);
        if self.game_counter > self.frmcyc {
            self.game_counter = 0;
            self.intpnd |= GAMESTART;
            if self.xpctrl & 2 != 0 {
                self.display_fb = self.drawing_fb;
                self.drawing_fb ^= 1;
                self.drawing = true;
                self.draw_start = 0;
                if !self.skip { self.draw(0); }
            }
        }
    }
    pub fn start(&mut self) { self.column = 0; self.frame_start(); }

    // ---- drawing
    #[inline(always)] fn dram16(&self, hw_index: u32) -> u16 { let i = 0x20000 + ((hw_index & 0xFFFF) as usize) * 2; u16::from_le_bytes([self.vram[i], self.vram[i + 1]]) }
    #[inline(always)] fn chr_row(&self, ch: usize, row: usize) -> u16 { let c = (ch & 0x7FF) * 16 + row * 2; let i = 0x6000 + (c >> 13) * 0x8000 + (c & 0x1FFF); u16::from_le_bytes([self.vram[i], self.vram[i + 1]]) }
    fn cell_pixel(&self, cell: u16, cx: usize, cy: usize, pal: &[u8; 4]) -> u8 {
        let (cx, cy) = (if cell & 0x2000 != 0 { 7 - cx } else { cx }, if cell & 0x1000 != 0 { 7 - cy } else { cy });
        let v = (self.chr_row(cell as usize, cy) >> (cx * 2)) & 3;
        if v == 0 { 0 } else { (pal[(cell >> 14) as usize] >> (v * 2)) & 3 }
    }
    /// A background pixel of a world's map set at source coordinates (sx, sy); 0 = transparent.
    fn bg_pixel(&self, w: &World, mut sx: i32, mut sy: i32) -> u8 {
        let (mw, mh) = (1i32 << w.scx, 1i32 << w.scy);
        let (set_w, set_h) = (512 * mw, 512 * mh);
        let cell = if w.over {
            sx &= 0x1FFF; sy &= 0x1FFF;
            if sx >= set_w || sy >= set_h { self.dram16(w.overplane as u32) } else { self.map_cell(w, sx, sy, mw) }
        } else {
            sx = sx.rem_euclid(set_w); sy = sy.rem_euclid(set_h);
            self.map_cell(w, sx, sy, mw)
        };
        self.cell_pixel(cell, (sx & 7) as usize, (sy & 7) as usize, &self.gplt)
    }
    #[inline(always)]
    fn map_cell(&self, w: &World, sx: i32, sy: i32, mw: i32) -> u16 {
        let map = (w.bgmap as i32 + (sy >> 9) * mw + (sx >> 9)) & 0xF;
        let i = 0x20000 + map as usize * 0x2000 + ((((sy & 511) >> 3) * 64 + ((sx & 511) >> 3)) as usize) * 2;
        u16::from_le_bytes([self.vram[i], self.vram[i + 1]])
    }

    /// Draws the whole frame for `eye` (0 left, 1 right) into the drawing framebuffer.
    fn draw(&mut self, eye: usize) {
        let mut shade = vec![self.bkcol; W * H];
        let mut obj_group = 3i32;
        for wi in (0..32).rev() {
            let base = 0x3D800 + wi * 0x20;
            let hw = |k: usize| u16::from_le_bytes([self.vram[base + k * 2], self.vram[base + k * 2 + 1]]);
            let w0 = hw(0);
            if w0 & 0x40 != 0 { break; }   // END
            let on = if eye == 0 { w0 & 0x8000 != 0 } else { w0 & 0x4000 != 0 };
            let mode = (w0 >> 12) & 3;
            if mode == 3 {
                let group = obj_group.max(0) as usize;
                obj_group -= 1;
                if on { self.draw_objects(group, eye, &mut shade); }
                continue;
            }
            if !on { continue; }
            let sx11 = |v: u16| ((v << 5) as i16 >> 5) as i32;
            let sx9 = |v: u16| ((v << 7) as i16 >> 7) as i32;
            let w = World {
                scx: ((w0 >> 10) & 3) as u32, scy: ((w0 >> 8) & 3) as u32, over: w0 & 0x80 != 0, bgmap: (w0 & 0xF) as u32,
                gx: sx11(hw(1)) as i32, gp: sx9(hw(2)), gy: sx11(hw(3)), mx: hw(4) as i32, mp: sx9(hw(5)), my: hw(6) as i32,
                w: sx11(hw(7)), h: (hw(8) & 0x3FF) as i32, param: hw(9) as u32, overplane: hw(10),
            };
            let dx0 = if eye == 0 { w.gx - w.gp } else { w.gx + w.gp };
            let src_x0 = if eye == 0 { w.mx - w.mp } else { w.mx + w.mp };
            for row in 0..=w.h {
                let y = w.gy + row;
                if y < 0 || y >= H as i32 { continue; }
                match mode {
                    0 | 1 => {
                        let bias = if mode == 1 { self.dram16(w.param.wrapping_add(2 * row as u32 + eye as u32)) as i16 as i32 } else { 0 };
                        let sy = w.my + row;
                        for col in 0..=w.w {
                            let x = dx0 + col;
                            if x < 0 || x >= W as i32 { continue; }
                            let p = self.bg_pixel(&w, src_x0 + col + bias, sy);
                            if p != 0 { shade[y as usize * W + x as usize] = p; }
                        }
                    }
                    _ => {
                        let p = w.param.wrapping_add(8 * row as u32);
                        let (amx, amp, amy, adx, ady) = (self.dram16(p) as i16 as i32, self.dram16(p + 1) as i16 as i32, self.dram16(p + 2) as i16 as i32, self.dram16(p + 3) as i16 as i32, self.dram16(p + 4) as i16 as i32);
                        let par = if eye == 1 && amp >= 0 { amp } else if eye == 0 && amp < 0 { -amp } else { 0 };
                        let mut u = 64 * amx + par * adx;
                        let mut v = 64 * amy + par * ady;
                        for col in 0..=w.w {
                            let x = dx0 + col;
                            if x >= 0 && x < W as i32 {
                                let pix = self.bg_pixel(&w, u >> 9, v >> 9);
                                if pix != 0 { shade[y as usize * W + x as usize] = pix; }
                            }
                            u += adx; v += ady;
                        }
                    }
                }
            }
        }
        // pack into the framebuffer
        let fb = (eye * 0x10000 + self.drawing_fb as usize * 0x8000) as usize;
        for x in 0..W {
            for yq in 0..56 {
                let mut b = 0u8;
                for k in 0..4 { b |= shade[(yq * 4 + k) * W + x] << (k * 2); }
                self.vram[fb + x * 64 + yq] = b;
            }
        }
    }
    fn draw_objects(&self, group: usize, eye: usize, shade: &mut [u8]) {
        let last = self.spt[group] as i32;
        let first = if group == 0 { 0 } else { self.spt[group - 1] as i32 + 1 };
        let mut i = last;
        while i >= first {
            let o = 0x3E000 + (i as usize & 0x3FF) * 8;
            let hw = |k: usize| u16::from_le_bytes([self.vram[o + k * 2], self.vram[o + k * 2 + 1]]);
            let (jx, jp, jy, jca) = (hw(0), hw(1), hw(2), hw(3));
            i -= 1;
            let on = if eye == 0 { jp & 0x8000 != 0 } else { jp & 0x4000 != 0 };
            if !on { continue; }
            let x0 = ((jx << 6) as i16 >> 6) as i32 + if eye == 0 { -((jp & 0x3FFF) as i32) } else { (jp & 0x3FFF) as i32 };
            if x0 < -7 || x0 >= W as i32 { continue; }
            for r in 0..8usize {
                let y = (jy as usize + r) & 0xFF;
                if y >= H { continue; }
                for c in 0..8usize {
                    let x = x0 + c as i32;
                    if x < 0 || x >= W as i32 { continue; }
                    let p = self.cell_pixel(jca, c, r, &self.jplt);
                    if p != 0 { shade[y * W + x as usize] = p; }
                }
            }
        }
    }

    /// The left eye's displayed framebuffer as red light, through the brightness registers.
    fn present(&mut self) {
        let lit = [0u32, self.brt[0] as u32, self.brt[1] as u32, self.brt[0] as u32 + self.brt[1] as u32 + self.brt[2] as u32];
        let period = lit[3] + self.rest as u32 + 5;
        let fb = (self.display_fb as usize) * 0x8000;
        for g in 0..96 {
            let rep = self.vram[0x3DD40 + g * 2 + 1] as u32;
            let cycles = (rep + 1).min((128 / period.max(1)).max(1));
            let mut colour = [[0u8; 4]; 4];
            for s in 0..4 {
                let intensity = (lit[s] * cycles).min(128) as f32 / 128.0;
                let r = (intensity.powf(1.0 / 2.2) * 255.0) as u8;
                colour[s] = [r, 0, 0, 255];
            }
            for x in g * 4..g * 4 + 4 {
                for y in 0..H {
                    let b = self.vram[fb + x * 64 + (y >> 2)];
                    let s = ((b >> ((y & 3) * 2)) & 3) as usize;
                    let o = (y * W + x) * 4;
                    self.fb[o..o + 4].copy_from_slice(&colour[s]);
                }
            }
        }
    }
}

struct World { scx: u32, scy: u32, over: bool, bgmap: u32, gx: i32, gp: i32, gy: i32, mx: i32, mp: i32, my: i32, w: i32, h: i32, param: u32, overplane: u16 }
