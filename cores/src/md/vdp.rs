//! The Mega Drive's VDP in its mode 5: 64 KB of VRAM, 64 colours of 9 bits, the vertical scroll
//! RAM, two scrolling planes of 32 / 64 / 128 cells with full, per-cell or per-line horizontal
//! scroll and full or two-cell vertical scroll, the window, 80 sprites (20 a line in the 320-pixel
//! mode, 16 in the 256 one) with their link list, sizes and masking, the priority order between
//! planes and sprites, the shadow / highlight mode, the control port's two-word commands, the data
//! port with auto-increment, the three kinds of DMA, the status register, the HV counter and the
//! line and frame interrupts. 224 or 240 lines of 262 (NTSC).

use crate::prelude::*;

pub const MAX_W: usize = 320;
pub const MAX_H: usize = 240;
pub const LINES: u16 = 262;
pub const LINE_CYCLES: u32 = 3420;

/// What a control write asks the machine to do.
pub enum Dma { None, Bus { src: u32, len: u32 } }

crate::snap_struct!(Vdp { vram, cram, vsram, regs, code, addr, pending, status, hcount, line, fill_pending, fill_len, vint, hint, z80_int_lines, hv_latch });
pub struct Vdp {
    pub vram: Vec<u8>,
    pub cram: Vec<u16>,
    pub vsram: Vec<u16>,
    pub regs: [u8; 24],
    code: u8,
    addr: u16,
    pending: bool,
    pub status: u16,
    hcount: i16,
    pub line: u16,
    fill_pending: bool,
    fill_len: u32,
    pub vint: bool,
    pub hint: bool,
    /// lines the Z80's interrupt line stays asserted after the vertical blank starts
    pub z80_int_lines: u8,
    hv_latch: u16,
    pub fb: Vec<u8>,
    pub skip: bool,
}

impl Vdp {
    pub fn new() -> Vdp {
        let mut v = Vdp { vram: vec![0; 0x10000], cram: vec![0; 64], vsram: vec![0; 40], regs: [0; 24], code: 0, addr: 0, pending: false, status: 0x3400, hcount: 0, line: 0, fill_pending: false, fill_len: 0, vint: false, hint: false, z80_int_lines: 0, hv_latch: 0, fb: vec![0; MAX_W * MAX_H * 4], skip: false };
        v.regs[10] = 0xFF;
        v
    }
    pub fn h40(&self) -> bool { self.regs[12] & 1 != 0 }
    pub fn width(&self) -> usize { if self.h40() { 320 } else { 256 } }
    pub fn height(&self) -> usize { if self.regs[1] & 8 != 0 { 240 } else { 224 } }
    fn mode5(&self) -> bool { self.regs[1] & 4 != 0 }
    pub fn display_on(&self) -> bool { self.regs[1] & 0x40 != 0 }

    // ---- the ports
    pub fn read_control(&mut self) -> u16 {
        self.pending = false;
        let mut s = self.status | 0x3400;   // FIFO empty, open bus
        let h = self.height() as u16;
        if self.line >= h || !self.display_on() { s |= 8; }
        if self.vint { s |= 0x80; }
        self.status &= !0x60;
        s
    }
    pub fn write_control(&mut self, v: u16) -> Dma {
        if !self.pending {
            if v & 0xC000 == 0x8000 {
                let r = ((v >> 8) & 0x1F) as usize;
                if r < 24 && (r < 11 || self.mode5()) { self.regs[r] = v as u8; }
                if r == 7 && self.mode5() { }
                return Dma::None;
            }
            self.addr = (self.addr & 0xC000) | (v & 0x3FFF);
            self.code = (self.code & 0x3C) | ((v >> 14) & 3) as u8;
            self.pending = self.mode5();
            return Dma::None;
        }
        self.pending = false;
        self.addr = (self.addr & 0x3FFF) | ((v & 3) << 14);
        self.code = (self.code & 3) | ((v >> 2) & 0x3C) as u8;
        if self.code & 0x20 != 0 && self.regs[1] & 0x10 != 0 {
            let len = { let l = (self.regs[20] as u32) << 8 | self.regs[19] as u32; if l == 0 { 0x10000 } else { l } };
            match self.regs[23] >> 6 {
                2 => { self.fill_pending = true; self.fill_len = len; self.status |= 2; }
                3 => { self.dma_copy(len); }
                _ => { let src = ((self.regs[23] as u32 & 0x7F) << 17) | ((self.regs[22] as u32) << 9) | ((self.regs[21] as u32) << 1); return Dma::Bus { src, len }; }
            }
        }
        Dma::None
    }
    fn dma_end(&mut self, len: u32) {
        let src = ((self.regs[22] as u32) << 8 | self.regs[21] as u32).wrapping_add(len) & 0xFFFF;
        self.regs[21] = src as u8; self.regs[22] = (src >> 8) as u8; self.regs[19] = 0; self.regs[20] = 0;
        self.status &= !2;
    }
    fn dma_copy(&mut self, len: u32) {
        let mut src = (self.regs[22] as u32) << 8 | self.regs[21] as u32;
        for _ in 0..len {
            let v = self.vram[(src & 0xFFFF) as usize];
            let d = (self.addr ^ 1) as usize;
            self.vram[d] = v;
            src += 1;
            self.addr = self.addr.wrapping_add(self.regs[15] as u16);
        }
        self.dma_end(len);
    }
    /// A word arriving from a 68k-bus DMA.
    pub fn dma_word(&mut self, v: u16) { self.write_data_raw(v); }
    pub fn dma_done(&mut self, len: u32) { self.dma_end(len); }
    fn write_data_raw(&mut self, v: u16) {
        match self.code & 0xF {
            1 => { let a = (self.addr & 0xFFFE) as usize; let (hi, lo) = if self.addr & 1 != 0 { (v as u8, (v >> 8) as u8) } else { ((v >> 8) as u8, v as u8) }; self.vram[a] = hi; self.vram[a + 1] = lo; }
            3 => { self.cram[((self.addr >> 1) & 0x3F) as usize] = v & 0x0EEE; }
            5 => { let i = ((self.addr >> 1) & 0x3F) as usize; if i < 40 { self.vsram[i] = v & 0x7FF; } }
            _ => {}
        }
        self.addr = self.addr.wrapping_add(self.regs[15] as u16);
    }
    pub fn write_data(&mut self, v: u16) {
        self.pending = false;
        if self.fill_pending {
            self.fill_pending = false;
            self.write_data_raw(v);
            let fill = (v >> 8) as u8;
            let len = self.fill_len;
            for _ in 0..len {
                if self.code & 0xF == 1 { self.vram[(self.addr ^ 1) as usize] = fill; }
                else if self.code & 0xF == 3 { self.cram[((self.addr >> 1) & 0x3F) as usize] = v & 0x0EEE; }
                else if self.code & 0xF == 5 { let i = ((self.addr >> 1) & 0x3F) as usize; if i < 40 { self.vsram[i] = v & 0x7FF; } }
                self.addr = self.addr.wrapping_add(self.regs[15] as u16);
            }
            self.dma_end(len);
            return;
        }
        self.write_data_raw(v);
    }
    pub fn read_data(&mut self) -> u16 {
        self.pending = false;
        let v = match self.code & 0xF {
            0 => { let a = (self.addr & 0xFFFE) as usize; (self.vram[a] as u16) << 8 | self.vram[a + 1] as u16 }
            4 => { let i = ((self.addr >> 1) & 0x3F) as usize; if i < 40 { self.vsram[i] } else { self.vsram[0] } }
            8 => self.cram[((self.addr >> 1) & 0x3F) as usize],
            0xC => self.vram[(self.addr ^ 1) as usize] as u16,
            _ => 0,
        };
        self.addr = self.addr.wrapping_add(self.regs[15] as u16);
        v
    }
    /// The HV counter for a point `cycle` master clocks into the current line.
    pub fn hv_counter(&self, cycle: u32) -> u16 {
        if self.regs[0] & 2 != 0 && self.mode5() { return self.hv_latch; }
        let h = if self.h40() { let p = cycle * 420 / LINE_CYCLES; if p < 0xB6 { p } else { p + 0xE4 - 0xB6 } } else { let p = cycle * 342 / LINE_CYCLES; if p < 0x94 { p } else { p + 0xE9 - 0x94 } } as u16 & 0xFF;
        let mut v = self.line;
        let jump = if self.height() == 240 { 0x106 } else { 0xEA };
        if v > jump { v = v.wrapping_sub(LINES).wrapping_add(0x100); }
        let v = (v & 0xFF) as u16;
        v << 8 | h
    }
    pub fn latch_hv(&mut self, cycle: u32) { self.hv_latch = self.hv_counter(cycle); }

    // ---- lines
    /// The start of a line: the line interrupt counter and drawing. Returns true when HInt fires.
    pub fn start_line(&mut self) -> bool {
        let y = self.line as usize;
        let h = self.height();
        let mut hint = false;
        if y <= h {
            if self.hcount < 0 { self.hcount = self.regs[10] as i16; if self.regs[0] & 0x10 != 0 { hint = true; self.hint = true; } }
            else { self.hcount -= 1; }
            if y < h && !self.skip { self.render_line(y); }
        } else {
            self.hcount = self.regs[10] as i16;
        }
        if self.z80_int_lines > 0 { self.z80_int_lines -= 1; }
        hint
    }
    /// The end of a line: the vertical blank at the end of the picture. Returns true when VInt fires.
    pub fn end_line(&mut self) -> bool {
        self.line += 1;
        if self.line >= LINES { self.line = 0; }
        if self.line as usize == self.height() {
            self.z80_int_lines = 1;
            if self.regs[1] & 0x20 != 0 { self.vint = true; return true; }
        }
        false
    }

    // ---- drawing
    fn colour(&self, index: usize) -> [u8; 4] {
        let c = self.cram[index & 0x3F];
        let (r, g, b) = ((c & 0xE) as u8, ((c >> 4) & 0xE) as u8, ((c >> 8) & 0xE) as u8);
        [r * 18, g * 18, b * 18, 255]
    }
    fn shade(c: [u8; 4], s: i8) -> [u8; 4] { match s { -1 => [c[0] / 2, c[1] / 2, c[2] / 2, 255], 1 => [c[0] / 2 + 128, c[1] / 2 + 128, c[2] / 2 + 128, 255], _ => c } }
    #[inline(always)]
    fn tile_pixel(&self, name: u16, mut px: usize, mut py: usize) -> u8 {
        if name & 0x800 != 0 { px = 7 - px; }
        if name & 0x1000 != 0 { py = 7 - py; }
        let a = ((name & 0x7FF) as usize) * 32 + py * 4 + px / 2;
        let b = self.vram[a];
        if px & 1 == 0 { b >> 4 } else { b & 0xF }
    }
    /// A plane's pixel at screen x for line y: (colour index 0-63 with 0 transparent, priority).
    fn plane_pixel(&self, plane: usize, x: usize, y: usize, hscroll: i32, cell_w: usize, cell_h: usize, base: usize) -> (u8, bool) {
        let vs_i = if self.regs[11] & 4 != 0 { ((x / 16) * 2 + plane).min(39) } else { plane };
        let vscroll = self.vsram[vs_i] as usize;
        let sy = (y + vscroll) & (cell_h * 8 - 1);
        let sx = ((x as i32 - hscroll).rem_euclid((cell_w * 8) as i32)) as usize;
        let e = base + ((sy / 8) * cell_w + sx / 8) * 2;
        let name = (self.vram[e & 0xFFFF] as u16) << 8 | self.vram[(e + 1) & 0xFFFF] as u16;
        let c = self.tile_pixel(name, sx & 7, sy & 7);
        let col = if c == 0 { 0 } else { (((name >> 13) & 3) as u8) * 16 + c };
        (col, name & 0x8000 != 0)
    }
    fn render_line(&mut self, y: usize) {
        let w = self.width();
        let sh = self.regs[12] & 8 != 0;
        let backdrop = (self.regs[7] & 0x3F) as usize;
        let cell_w = [32usize, 64, 32, 128][(self.regs[16] & 3) as usize];
        let cell_h = [32usize, 64, 32, 128][((self.regs[16] >> 4) & 3) as usize];
        let base_a = ((self.regs[2] as usize) << 10) & 0xE000;
        let base_b = ((self.regs[4] as usize) << 13) & 0xE000;
        let base_w = if self.h40() { ((self.regs[3] as usize) << 10) & 0xF000 } else { ((self.regs[3] as usize) << 10) & 0xF800 };
        let hs_base = ((self.regs[13] as usize) << 10) & 0xFC00;
        let hs_row = match self.regs[11] & 3 { 0 => 0, 2 => y & !7, _ => y } * 4;
        let hs = |vram: &[u8], off: usize| ((vram[(hs_base + hs_row + off) & 0xFFFF] as u16) << 8 | vram[(hs_base + hs_row + off + 1) & 0xFFFF] as u16) as i32 & 0x3FF;
        let (hsa, hsb) = (hs(&self.vram, 0), hs(&self.vram, 2));
        // the window: right/left of a column, below/above a row
        let win_x = (self.regs[17] & 0x1F) as usize * 16; let win_right = self.regs[17] & 0x80 != 0;
        let win_y = (self.regs[18] & 0x1F) as usize * 8; let win_down = self.regs[18] & 0x80 != 0;
        let win_line = if win_down { y >= win_y } else { y < win_y && win_y > 0 };
        let win_cells = if self.h40() { 64 } else { 32 };
        let display = self.display_on();
        // sprites of this line
        let mut spr = [0u8; MAX_W]; let mut spr_pri = [false; MAX_W];
        if display { self.sprites_line(y, w, &mut spr, &mut spr_pri); }
        let o = y * MAX_W * 4;
        for x in 0..w {
            if !display { let c = self.colour(backdrop); self.fb[o + x * 4..o + x * 4 + 4].copy_from_slice(&c); continue; }
            let in_window = win_line || (if win_right { x >= win_x } else { x < win_x && win_x > 0 });
            let (a, a_pri) = if in_window {
                let e = base_w + ((y / 8) * win_cells + x / 8) * 2;
                let name = (self.vram[e & 0xFFFF] as u16) << 8 | self.vram[(e + 1) & 0xFFFF] as u16;
                let c = self.tile_pixel(name, x & 7, y & 7);
                (if c == 0 { 0 } else { (((name >> 13) & 3) as u8) * 16 + c }, name & 0x8000 != 0)
            } else { self.plane_pixel(0, x, y, hsa, cell_w, cell_h, base_a) };
            let (b, b_pri) = self.plane_pixel(1, x, y, hsb, cell_w, cell_h, base_b);
            let (s, s_pri) = (spr[x], spr_pri[x]);
            let mut shade: i8 = if sh && !a_pri && !b_pri { -1 } else { 0 };
            let mut pix = backdrop as u8;
            if b != 0 { pix = b; }
            if a != 0 && (a_pri || !b_pri || b == 0) { pix = a; }
            if b != 0 && b_pri && !(a != 0 && a_pri) { pix = b; }
            if a != 0 && a_pri { pix = a; }
            if s != 0 {
                let top_plane_pri = (a != 0 && a_pri) || (b != 0 && b_pri);
                if sh && (s == 0x3E || s == 0x3F) {
                    if s_pri || !top_plane_pri { if s == 0x3E { shade = -1; } else { shade = if shade < 0 { 0 } else { 1 }; } }
                } else if s_pri || !top_plane_pri {
                    pix = s;
                    if sh && s_pri { shade = 0; }
                }
            }
            let c = Self::shade(self.colour(pix as usize), shade);
            self.fb[o + x * 4..o + x * 4 + 4].copy_from_slice(&c);
        }
    }
    fn sprites_line(&mut self, y: usize, w: usize, out: &mut [u8; MAX_W], pri: &mut [bool; MAX_W]) {
        let h40 = self.h40();
        let sat = ((self.regs[5] as usize) << 9) & if h40 { 0xFC00 } else { 0xFE00 };
        let (max_sprites, max_line, max_px) = if h40 { (80, 20, 320) } else { (64, 16, 256) };
        let mut index = 0usize;
        let mut on_line = 0; let mut pixels = 0;
        let mut drawn = [false; MAX_W];
        let mut any = false;
        for _ in 0..max_sprites {
            let e = sat + index * 8;
            let sy = (((self.vram[e] as usize) << 8 | self.vram[e + 1] as usize) & 0x3FF) as i32 - 128;
            let size = self.vram[e + 2];
            let link = (self.vram[e + 3] & 0x7F) as usize;
            let attr = (self.vram[e + 4] as u16) << 8 | self.vram[e + 5] as u16;
            let sx = (((self.vram[e + 6] as usize) << 8 | self.vram[e + 7] as usize) & 0x1FF) as i32 - 128;
            let (cw, ch) = ((((size >> 2) & 3) + 1) as i32, ((size & 3) + 1) as i32);
            let row = y as i32 - sy;
            if row >= 0 && row < ch * 8 {
                on_line += 1;
                if on_line > max_line { self.status |= 0x40; break; }
                if sx == -128 && any { break; }   // a sprite at x = 0 masks the rest of the line
                any = true;
                let vflip = attr & 0x1000 != 0; let hflip = attr & 0x800 != 0;
                let r = if vflip { ch * 8 - 1 - row } else { row };
                let pal = ((attr >> 13) & 3) as u8 * 16;
                let p = attr & 0x8000 != 0;
                for col in 0..cw * 8 {
                    if pixels >= max_px { break; }
                    pixels += 1;
                    let x = sx + col;
                    if x < 0 || x >= w as i32 { continue; }
                    let c = if hflip { cw * 8 - 1 - col } else { col };
                    let tile = (attr & 0x7FF) as i32 + (c / 8) * ch + r / 8;
                    let px = self.tile_pixel((attr & !0x7FF & !0x1800) | (tile as u16 & 0x7FF), (c & 7) as usize, (r & 7) as usize);
                    if px == 0 { continue; }
                    let x = x as usize;
                    if drawn[x] { self.status |= 0x20; continue; }
                    drawn[x] = true;
                    out[x] = pal + px; pri[x] = p;
                }
            }
            if link == 0 { break; }
            index = link;
        }
    }
}
