//! The GPU: 1 MB of VRAM as 1024 x 512 halfwords, the GP0 drawing commands (flat and Gouraud
//! polygons, textured with 4-, 8- or 15-bit textures through the palette, modulated or raw,
//! semi-transparent in the four modes, dithered; lines and polylines; rectangles and sprites;
//! VRAM fills and copies in both directions), the drawing environment (texture page and window,
//! drawing area and offset, mask bits), the GP1 display commands (area, ranges, resolution, 15 or
//! 24-bit colour, interlace) and the display picture.

use crate::prelude::*;

pub const VRAM_W: usize = 1024;
pub const VRAM_H: usize = 512;
static DITHER: [[i32; 4]; 4] = [[-4, 0, -3, 1], [2, -2, 3, -1], [-3, 1, -4, 0], [3, -1, 2, -2]];

#[derive(Clone, Copy, PartialEq, Default)]
enum Mode { #[default] Command, ImageIn, Polyline }
crate::snap_enum!(Mode { Command, ImageIn, Polyline });

#[derive(Clone, Copy, Default)]
struct Vertex { x: i32, y: i32, r: i32, g: i32, b: i32, u: i32, v: i32 }

crate::snap_struct!(Gpu {
    vram, fifo, needed, mode, image, texpage, tex_mask_x, tex_mask_y, tex_off_x, tex_off_y, area_x1, area_y1, area_x2, area_y2, off_x, off_y, mask_set, mask_check,
    disp_off, dma_dir, disp_x, disp_y, hrange, vrange, disp_mode, read_word, read_image, irq, odd, field,
});
pub struct Gpu {
    pub vram: Vec<u16>,
    fifo: Vec<u32>,
    needed: usize,
    mode: Mode,
    /// A CPU-to-VRAM or VRAM-to-CPU transfer in progress: x, y, w, h, position.
    image: [u32; 5],
    texpage: u16,
    tex_mask_x: u8, tex_mask_y: u8, tex_off_x: u8, tex_off_y: u8,
    area_x1: i32, area_y1: i32, area_x2: i32, area_y2: i32,
    off_x: i32, off_y: i32,
    mask_set: bool, mask_check: bool,
    disp_off: bool, dma_dir: u8,
    disp_x: u32, disp_y: u32,
    hrange: (u32, u32), vrange: (u32, u32),
    disp_mode: u8,
    read_word: u32,
    read_image: bool,
    pub irq: bool,
    pub odd: bool, field: bool,
    pub fb: Vec<u8>,
    pub fb_w: usize, pub fb_h: usize,
    pub skip: bool,
}

impl Gpu {
    pub fn new() -> Gpu {
        let mut g = Gpu {
            vram: vec![0; VRAM_W * VRAM_H], fifo: Vec::with_capacity(64), needed: 0, mode: Mode::Command, image: [0; 5],
            texpage: 0, tex_mask_x: 0, tex_mask_y: 0, tex_off_x: 0, tex_off_y: 0, area_x1: 0, area_y1: 0, area_x2: 0, area_y2: 0, off_x: 0, off_y: 0,
            mask_set: false, mask_check: false, disp_off: true, dma_dir: 0, disp_x: 0, disp_y: 0, hrange: (0x200, 0xC00), vrange: (0x10, 0x100), disp_mode: 0,
            read_word: 0, read_image: false, irq: false, odd: false, field: false, fb: vec![0; 640 * 480 * 4], fb_w: 320, fb_h: 240, skip: false,
        };
        g.reset();
        g
    }
    fn reset(&mut self) {
        self.fifo.clear(); self.needed = 0; self.mode = Mode::Command; self.irq = false; self.disp_off = true; self.dma_dir = 0;
        self.disp_x = 0; self.disp_y = 0; self.hrange = (0x200, 0x200 + 256 * 10); self.vrange = (0x10, 0x10 + 240); self.disp_mode = 0;
        self.texpage = 0; self.tex_mask_x = 0; self.tex_mask_y = 0; self.tex_off_x = 0; self.tex_off_y = 0;
        self.area_x1 = 0; self.area_y1 = 0; self.area_x2 = 0; self.area_y2 = 0; self.off_x = 0; self.off_y = 0; self.mask_set = false; self.mask_check = false;
    }

    pub fn status(&self) -> u32 {
        let hres1 = (self.disp_mode & 3) as u32; let hres2 = ((self.disp_mode >> 6) & 1) as u32;
        let mut s = (self.texpage as u32 & 0x7FF) | (self.mask_set as u32) << 11 | (self.mask_check as u32) << 12 | 1 << 13
            | hres2 << 16 | hres1 << 17 | (((self.disp_mode >> 2) & 1) as u32) << 19 | (((self.disp_mode >> 3) & 1) as u32) << 20
            | (((self.disp_mode >> 4) & 1) as u32) << 21 | (((self.disp_mode >> 5) & 1) as u32) << 22 | (self.disp_off as u32) << 23
            | (self.irq as u32) << 24 | 1 << 26 | 1 << 28 | (self.dma_dir as u32) << 29 | (self.odd as u32) << 31;
        if self.read_image { s |= 1 << 27; }
        let dreq = match self.dma_dir { 1 => 1, 2 => 1, 3 => self.read_image as u32, _ => 0 };
        s |= dreq << 25;
        s
    }
    pub fn pal(&self) -> bool { self.disp_mode & 8 != 0 }

    // ---- GP1
    pub fn gp1(&mut self, v: u32) {
        match (v >> 24) & 0x3F {
            0x00 => self.reset(),
            0x01 => { self.fifo.clear(); self.needed = 0; self.mode = Mode::Command; }
            0x02 => self.irq = false,
            0x03 => self.disp_off = v & 1 != 0,
            0x04 => self.dma_dir = (v & 3) as u8,
            0x05 => { self.disp_x = v & 0x3FE; self.disp_y = (v >> 10) & 0x1FF; }
            0x06 => self.hrange = (v & 0xFFF, (v >> 12) & 0xFFF),
            0x07 => self.vrange = (v & 0x3FF, (v >> 10) & 0x3FF),
            0x08 => self.disp_mode = (v & 0x3F) as u8 | ((v & 0x40) as u8) | ((v & 0x80) as u8),
            0x10..=0x1F => {
                self.read_word = match v & 7 {
                    2 => (self.tex_mask_x as u32) | (self.tex_mask_y as u32) << 5 | (self.tex_off_x as u32) << 10 | (self.tex_off_y as u32) << 15,
                    3 => (self.area_x1 as u32) | (self.area_y1 as u32) << 10,
                    4 => (self.area_x2 as u32) | (self.area_y2 as u32) << 10,
                    5 => (self.off_x as u32 & 0x7FF) | (self.off_y as u32 & 0x7FF) << 11,
                    7 => 2,
                    _ => self.read_word,
                };
            }
            _ => {}
        }
    }
    /// GPUREAD.
    pub fn read(&mut self) -> u32 {
        if self.read_image {
            let lo = self.image_out_pixel() as u32; let hi = self.image_out_pixel() as u32;
            return lo | hi << 16;
        }
        self.read_word
    }
    fn image_out_pixel(&mut self) -> u16 {
        if !self.read_image { return 0; }
        let [x, y, w, h, pos] = self.image;
        let px = ((x + pos % w) & 0x3FF) as usize; let py = ((y + pos / w) & 0x1FF) as usize;
        let v = self.vram[py * VRAM_W + px];
        self.image[4] = pos + 1;
        if self.image[4] >= w * h { self.read_image = false; }
        v
    }

    // ---- GP0
    fn words_needed(cmd: u32) -> usize {
        let op = cmd >> 24;
        match op {
            0x02 => 3,
            0x20..=0x3F => { let verts = if op & 8 != 0 { 4 } else { 3 }; let tex = (op & 4 != 0) as usize; let gour = (op & 0x10 != 0) as usize; 1 + verts + verts * tex + (verts - 1) * gour }
            0x40..=0x5F => if op & 8 != 0 { 0 } else if op & 0x10 != 0 { 4 } else { 3 },
            0x60..=0x7F => 1 + 1 + (op & 4 != 0) as usize + ((op >> 3) & 3 == 0) as usize,
            0x80..=0x9F => 4,
            0xA0..=0xBF => 3,
            0xC0..=0xDF => 3,
            _ => 1,
        }
    }
    pub fn gp0(&mut self, v: u32) {
        match self.mode {
            Mode::ImageIn => {
                self.image_in_pixel(v as u16); self.image_in_pixel((v >> 16) as u16);
                if self.image[4] >= self.image[2] * self.image[3] { self.mode = Mode::Command; }
                return;
            }
            Mode::Polyline => {
                let gour = self.fifo[0] & 0x1000_0000 != 0;
                let at_vertex_start = if gour { (self.fifo.len() - 1) % 2 == 0 } else { true };
                if at_vertex_start && v & 0xF000F000 == 0x50005000 { self.draw_polyline(); self.fifo.clear(); self.mode = Mode::Command; return; }
                self.fifo.push(v);
                if self.fifo.len() > 300 { self.draw_polyline(); self.fifo.clear(); self.mode = Mode::Command; }
                return;
            }
            Mode::Command => {}
        }
        if self.fifo.is_empty() {
            self.needed = Self::words_needed(v);
            if self.needed == 0 { self.fifo.push(v); self.mode = Mode::Polyline; return; }
        }
        self.fifo.push(v);
        if self.fifo.len() < self.needed { return; }
        let cmd = self.fifo[0]; let op = cmd >> 24;
        match op {
            0x00 | 0x03..=0x1E | 0xE0 | 0xE7..=0xFF => {}
            0x01 => {}
            0x02 => self.fill(),
            0x1F => self.irq = true,
            0x20..=0x3F => self.draw_polygon(),
            0x40..=0x5F => self.draw_line_cmd(),
            0x60..=0x7F => self.draw_rect(),
            0x80..=0x9F => self.copy_vram(),
            0xA0..=0xBF => {
                let x = self.fifo[1] & 0x3FF; let y = (self.fifo[1] >> 16) & 0x1FF;
                let w = ((self.fifo[2] & 0xFFFF).wrapping_sub(1) & 0x3FF) + 1; let h = ((self.fifo[2] >> 16).wrapping_sub(1) & 0x1FF) + 1;
                self.image = [x, y, w, h, 0];
                self.mode = Mode::ImageIn;
            }
            0xC0..=0xDF => {
                let x = self.fifo[1] & 0x3FF; let y = (self.fifo[1] >> 16) & 0x1FF;
                let w = ((self.fifo[2] & 0xFFFF).wrapping_sub(1) & 0x3FF) + 1; let h = ((self.fifo[2] >> 16).wrapping_sub(1) & 0x1FF) + 1;
                self.image = [x, y, w, h, 0];
                self.read_image = true;
            }
            0xE1 => self.texpage = (cmd & 0x3FFF) as u16,
            0xE2 => { self.tex_mask_x = (cmd & 0x1F) as u8; self.tex_mask_y = ((cmd >> 5) & 0x1F) as u8; self.tex_off_x = ((cmd >> 10) & 0x1F) as u8; self.tex_off_y = ((cmd >> 15) & 0x1F) as u8; }
            0xE3 => { self.area_x1 = (cmd & 0x3FF) as i32; self.area_y1 = ((cmd >> 10) & 0x1FF) as i32; }
            0xE4 => { self.area_x2 = (cmd & 0x3FF) as i32; self.area_y2 = ((cmd >> 10) & 0x1FF) as i32; }
            0xE5 => { self.off_x = ((cmd & 0x7FF) << 21) as i32 >> 21; self.off_y = (((cmd >> 11) & 0x7FF) << 21) as i32 >> 21; }
            0xE6 => { self.mask_set = cmd & 1 != 0; self.mask_check = cmd & 2 != 0; }
            _ => {}
        }
        self.fifo.clear();
    }
    fn image_in_pixel(&mut self, v: u16) {
        let [x, y, w, h, pos] = self.image;
        if pos >= w * h { return; }
        let px = ((x + pos % w) & 0x3FF) as usize; let py = ((y + pos / w) & 0x1FF) as usize;
        let i = py * VRAM_W + px;
        if !(self.mask_check && self.vram[i] & 0x8000 != 0) { self.vram[i] = v | if self.mask_set { 0x8000 } else { 0 }; }
        self.image[4] = pos + 1;
    }
    fn fill(&mut self) {
        let c = Self::to15(self.fifo[0]);
        let x = (self.fifo[1] & 0x3F0) as usize; let y = ((self.fifo[1] >> 16) & 0x1FF) as usize;
        let w = (((self.fifo[2] & 0x3FF) + 0xF) & !0xF) as usize; let h = ((self.fifo[2] >> 16) & 0x1FF) as usize;
        for j in 0..h { let row = ((y + j) & 0x1FF) * VRAM_W; for i in 0..w { self.vram[row + ((x + i) & 0x3FF)] = c; } }
    }
    fn copy_vram(&mut self) {
        let sx = self.fifo[1] & 0x3FF; let sy = (self.fifo[1] >> 16) & 0x1FF;
        let dx = self.fifo[2] & 0x3FF; let dy = (self.fifo[2] >> 16) & 0x1FF;
        let w = ((self.fifo[3] & 0xFFFF).wrapping_sub(1) & 0x3FF) + 1; let h = ((self.fifo[3] >> 16).wrapping_sub(1) & 0x1FF) + 1;
        for j in 0..h { for i in 0..w {
            let s = (((sy + j) & 0x1FF) as usize) * VRAM_W + ((sx + i) & 0x3FF) as usize;
            let d = (((dy + j) & 0x1FF) as usize) * VRAM_W + ((dx + i) & 0x3FF) as usize;
            let v = self.vram[s];
            if !(self.mask_check && self.vram[d] & 0x8000 != 0) { self.vram[d] = v | if self.mask_set { 0x8000 } else { 0 }; }
        } }
    }
    #[inline] fn to15(c: u32) -> u16 { (((c >> 3) & 0x1F) | ((c >> 11) & 0x1F) << 5 | ((c >> 19) & 0x1F) << 10) as u16 }

    // ---- pixels
    /// Writes one pixel with semi-transparency, dithering and the mask bits.
    #[inline]
    fn put(&mut self, x: i32, y: i32, r: i32, g: i32, b: i32, semi: bool, mask: bool, dither: bool) {
        if x < self.area_x1 || x > self.area_x2 || y < self.area_y1 || y > self.area_y2 { return; }
        let i = (y as usize & 0x1FF) * VRAM_W + (x as usize & 0x3FF);
        let dst = self.vram[i];
        if self.mask_check && dst & 0x8000 != 0 { return; }
        let (mut r, mut g, mut b) = (r, g, b);
        if dither { let d = DITHER[(y & 3) as usize][(x & 3) as usize]; r = (r + d).clamp(0, 255); g = (g + d).clamp(0, 255); b = (b + d).clamp(0, 255); }
        let (mut r5, mut g5, mut b5) = (r >> 3, g >> 3, b >> 3);
        if semi {
            let (br, bg, bb) = ((dst & 0x1F) as i32, ((dst >> 5) & 0x1F) as i32, ((dst >> 10) & 0x1F) as i32);
            let f = |bk: i32, fr: i32| -> i32 { match (self.texpage >> 5) & 3 { 0 => (bk + fr) / 2, 1 => (bk + fr).min(31), 2 => (bk - fr).max(0), _ => (bk + fr / 4).min(31) } };
            r5 = f(br, r5); g5 = f(bg, g5); b5 = f(bb, b5);
        }
        let v = (r5 as u16) | (g5 as u16) << 5 | (b5 as u16) << 10 | if mask || self.mask_set { 0x8000 } else { 0 };
        self.vram[i] = v;
    }
    /// A texel through the current page, window and palette; None where transparent.
    #[inline]
    fn texel(&self, u: i32, v: i32, page: u16, clut: u16) -> Option<u16> {
        let u = ((u as u8 & !(self.tex_mask_x << 3)) | ((self.tex_off_x & self.tex_mask_x) << 3)) as usize;
        let v = ((v as u8 & !(self.tex_mask_y << 3)) | ((self.tex_off_y & self.tex_mask_y) << 3)) as usize;
        let px = (page as usize & 0xF) * 64; let py = ((page as usize >> 4) & 1) * 256;
        let depth = (page >> 7) & 3;
        let c = match depth {
            0 => { let w = self.vram[((py + v) & 0x1FF) * VRAM_W + ((px + u / 4) & 0x3FF)]; let idx = (w >> ((u & 3) * 4)) & 0xF; self.clut(clut, idx as usize) }
            1 => { let w = self.vram[((py + v) & 0x1FF) * VRAM_W + ((px + u / 2) & 0x3FF)]; let idx = (w >> ((u & 1) * 8)) & 0xFF; self.clut(clut, idx as usize) }
            _ => self.vram[((py + v) & 0x1FF) * VRAM_W + ((px + u) & 0x3FF)],
        };
        if c == 0 { None } else { Some(c) }
    }
    #[inline] fn clut(&self, clut: u16, idx: usize) -> u16 { let cx = (clut as usize & 0x3F) * 16; let cy = (clut as usize >> 6) & 0x1FF; self.vram[cy * VRAM_W + ((cx + idx) & 0x3FF)] }

    /// Draws a pixel of a textured or plain primitive from its interpolated attributes.
    #[inline]
    fn shade(&mut self, x: i32, y: i32, r: i32, g: i32, b: i32, u: i32, v: i32, textured: bool, raw: bool, semi: bool, page: u16, clut: u16, dither: bool) {
        if textured {
            let Some(t) = self.texel(u, v, page, clut) else { return };
            let (tr, tg, tb) = (((t & 0x1F) << 3) as i32, (((t >> 5) & 0x1F) << 3) as i32, (((t >> 10) & 0x1F) << 3) as i32);
            let (fr, fg, fb) = if raw { (tr, tg, tb) } else { (((tr * r) >> 7).min(255), ((tg * g) >> 7).min(255), ((tb * b) >> 7).min(255)) };
            let semi = semi && t & 0x8000 != 0;
            self.put(x, y, fr, fg, fb, semi, t & 0x8000 != 0, dither && !raw);
        } else {
            self.put(x, y, r, g, b, semi, false, dither);
        }
    }

    fn vertex(&self, word: u32, colour: u32, uv: u32) -> Vertex {
        let x = ((word & 0x7FF) << 21) as i32 >> 21; let y = (((word >> 16) & 0x7FF) << 21) as i32 >> 21;
        Vertex { x: x + self.off_x, y: y + self.off_y, r: (colour & 0xFF) as i32, g: ((colour >> 8) & 0xFF) as i32, b: ((colour >> 16) & 0xFF) as i32, u: (uv & 0xFF) as i32, v: ((uv >> 8) & 0xFF) as i32 }
    }

    fn draw_polygon(&mut self) {
        let cmd = self.fifo[0];
        let quad = cmd & 0x0800_0000 != 0; let tex = cmd & 0x0400_0000 != 0; let gour = cmd & 0x1000_0000 != 0;
        let semi = cmd & 0x0200_0000 != 0; let raw = tex && cmd & 0x0100_0000 != 0;
        let n = if quad { 4 } else { 3 };
        let mut vs = [Vertex::default(); 4];
        let mut i = 1usize; let mut clut = 0u16; let mut page = self.texpage;
        for k in 0..n {
            let colour = if k == 0 { cmd } else if gour { let c = self.fifo[i]; i += 1; c } else { cmd };
            let pos = self.fifo[i]; i += 1;
            let uv = if tex { let w = self.fifo[i]; i += 1; if k == 0 { clut = (w >> 16) as u16; } if k == 1 { page = (self.texpage & !0x1FF) | ((w >> 16) as u16 & 0x1FF); } w } else { 0 };
            vs[k] = self.vertex(pos, colour, uv);
        }
        if tex { self.texpage = (self.texpage & !0x1FF) | (page & 0x1FF); }
        let dither = self.texpage & 0x200 != 0 && (gour || (tex && !raw));
        self.triangle([vs[0], vs[1], vs[2]], tex, raw, semi, page, clut, gour, dither);
        if quad { self.triangle([vs[1], vs[2], vs[3]], tex, raw, semi, page, clut, gour, dither); }
    }

    /// Rasterises a triangle with the top-left rule, interpolating colour and texture coordinates.
    fn triangle(&mut self, mut v: [Vertex; 3], tex: bool, raw: bool, semi: bool, page: u16, clut: u16, gour: bool, dither: bool) {
        // counter-clockwise order
        let mut area = (v[1].x - v[0].x) as i64 * (v[2].y - v[0].y) as i64 - (v[2].x - v[0].x) as i64 * (v[1].y - v[0].y) as i64;
        if area == 0 { return; }
        if area < 0 { v.swap(1, 2); area = -area; }
        let min_x = v.iter().map(|p| p.x).min().unwrap(); let max_x = v.iter().map(|p| p.x).max().unwrap();
        let min_y = v.iter().map(|p| p.y).min().unwrap(); let max_y = v.iter().map(|p| p.y).max().unwrap();
        if max_x - min_x >= 1024 || max_y - min_y >= 512 { return; }
        let x0 = min_x.max(self.area_x1); let x1 = max_x.min(self.area_x2 + 1);
        let y0 = min_y.max(self.area_y1); let y1 = max_y.min(self.area_y2 + 1);
        if x0 >= x1 || y0 >= y1 { return; }
        // edge functions and their steps
        let edge = |a: &Vertex, b: &Vertex, x: i32, y: i32| -> i64 { (b.x - a.x) as i64 * (y - a.y) as i64 - (b.y - a.y) as i64 * (x - a.x) as i64 };
        let is_top_left = |a: &Vertex, b: &Vertex| -> bool { (a.y == b.y && b.x < a.x) || b.y < a.y };
        let bias = [is_top_left(&v[1], &v[2]), is_top_left(&v[2], &v[0]), is_top_left(&v[0], &v[1])].map(|tl| if tl { 0i64 } else { -1 });
        // attribute planes in 16.16 (per unit of edge weight)
        let plane = |a0: i32, a1: i32, a2: i32| -> (i64, i64, i64) {
            let dx = ((a1 - a0) as i64 * (v[2].y - v[0].y) as i64 - (a2 - a0) as i64 * (v[1].y - v[0].y) as i64) * 65536 / area;
            let dy = ((a2 - a0) as i64 * (v[1].x - v[0].x) as i64 - (a1 - a0) as i64 * (v[2].x - v[0].x) as i64) * 65536 / area;
            ((a0 as i64) * 65536 + 32768, dx, dy)
        };
        let (pr, pg, pb) = (plane(v[0].r, v[1].r, v[2].r), plane(v[0].g, v[1].g, v[2].g), plane(v[0].b, v[1].b, v[2].b));
        let (pu, pv) = (plane(v[0].u, v[1].u, v[2].u), plane(v[0].v, v[1].v, v[2].v));
        // the attributes step along each row instead of being recomputed per pixel
        let start = |p: (i64, i64, i64), y: i32| -> i64 { p.0 + p.1 * (x0 - v[0].x) as i64 + p.2 * (y - v[0].y) as i64 };
        let (s0, s1, s2) = (-((v[2].y - v[1].y) as i64), -((v[0].y - v[2].y) as i64), -((v[1].y - v[0].y) as i64));
        for y in y0..y1 {
            let mut w0 = edge(&v[1], &v[2], x0, y) + bias[0];
            let mut w1 = edge(&v[2], &v[0], x0, y) + bias[1];
            let mut w2 = edge(&v[0], &v[1], x0, y) + bias[2];
            let (mut cr, mut cg, mut cb) = (start(pr, y), start(pg, y), start(pb, y));
            let (mut cu, mut cv) = (start(pu, y), start(pv, y));
            for x in x0..x1 {
                if w0 >= 0 && w1 >= 0 && w2 >= 0 {
                    let (r, g, b) = if gour { (((cr >> 16) as i32).clamp(0, 255), ((cg >> 16) as i32).clamp(0, 255), ((cb >> 16) as i32).clamp(0, 255)) } else { (v[0].r, v[0].g, v[0].b) };
                    let (u, tv) = if tex { (((cu >> 16) as i32).clamp(0, 255), ((cv >> 16) as i32).clamp(0, 255)) } else { (0, 0) };
                    self.shade(x, y, r, g, b, u, tv, tex, raw, semi, page, clut, dither);
                }
                w0 += s0; w1 += s1; w2 += s2;
                cr += pr.1; cg += pg.1; cb += pb.1; cu += pu.1; cv += pv.1;
            }
        }
    }

    fn draw_line_cmd(&mut self) {
        let cmd = self.fifo[0]; let gour = cmd & 0x1000_0000 != 0; let semi = cmd & 0x0200_0000 != 0;
        let a = self.vertex(self.fifo[1], cmd, 0);
        let b = if gour { self.vertex(self.fifo[3], self.fifo[2], 0) } else { self.vertex(self.fifo[2], cmd, 0) };
        self.line(a, b, semi);
    }
    fn draw_polyline(&mut self) {
        let cmd = self.fifo[0]; let gour = cmd & 0x1000_0000 != 0; let semi = cmd & 0x0200_0000 != 0;
        let words = self.fifo.clone();
        let mut prev: Option<Vertex> = None;
        let mut i = 1;
        let mut colour = cmd;
        while i < words.len() {
            if gour && i > 1 { colour = words[i]; i += 1; if i >= words.len() { break; } }
            let v = self.vertex(words[i], colour, 0); i += 1;
            if let Some(p) = prev { self.line(p, v, semi); }
            prev = Some(v);
        }
    }
    fn line(&mut self, a: Vertex, b: Vertex, semi: bool) {
        let dx = (b.x - a.x).abs(); let dy = (b.y - a.y).abs();
        if dx >= 1024 || dy >= 512 { return; }
        let steps = dx.max(dy).max(1);
        let dither = self.texpage & 0x200 != 0;
        for s in 0..=steps {
            let x = a.x + ((b.x - a.x) as i64 * s as i64 / steps as i64) as i32;
            let y = a.y + ((b.y - a.y) as i64 * s as i64 / steps as i64) as i32;
            let r = a.r + ((b.r - a.r) as i64 * s as i64 / steps as i64) as i32;
            let g = a.g + ((b.g - a.g) as i64 * s as i64 / steps as i64) as i32;
            let bl = a.b + ((b.b - a.b) as i64 * s as i64 / steps as i64) as i32;
            self.put(x, y, r, g, bl, semi, false, dither);
        }
    }
    fn draw_rect(&mut self) {
        let cmd = self.fifo[0]; let tex = cmd & 0x0400_0000 != 0; let semi = cmd & 0x0200_0000 != 0; let raw = tex && cmd & 0x0100_0000 != 0;
        let mut i = 1;
        let pos = self.fifo[i]; i += 1;
        let (uv, clut) = if tex { let w = self.fifo[i]; i += 1; (w, (w >> 16) as u16) } else { (0, 0) };
        let (w, h) = match (cmd >> 27) & 3 { 0 => { let s = self.fifo[i]; ((s & 0x3FF) as i32, ((s >> 16) & 0x1FF) as i32) } 1 => (1, 1), 2 => (8, 8), _ => (16, 16) };
        let v = self.vertex(pos, cmd, uv);
        let page = self.texpage;
        let flip_x = page & 0x1000 != 0; let flip_y = page & 0x2000 != 0;
        for j in 0..h {
            let tv = if flip_y { v.v - j } else { v.v + j };
            for k in 0..w {
                let tu = if flip_x { v.u - k } else { v.u + k };
                self.shade(v.x + k, v.y + j, v.r, v.g, v.b, tu & 0xFF, tv & 0xFF, tex, raw, semi, page, clut, false);
            }
        }
    }

    // ---- display
    pub fn display_size(&self) -> (usize, usize) {
        let w = if self.disp_mode & 0x40 != 0 { 368 } else { match self.disp_mode & 3 { 0 => 256, 1 => 320, 2 => 512, _ => 640 } };
        let h = if self.disp_mode & 0x24 == 0x24 { 480 } else { 240 };
        (w, h)
    }
    /// Builds the picture from VRAM (called once per frame).
    pub fn render_display(&mut self) {
        let (w, h) = self.display_size();
        self.fb_w = w; self.fb_h = h;
        if self.skip { return; }
        if self.fb.len() < w * h * 4 { self.fb.resize(w * h * 4, 0); }
        if self.disp_off { for p in self.fb[..w * h * 4].chunks_exact_mut(4) { p.copy_from_slice(&[0, 0, 0, 255]); } return; }
        let colour24 = self.disp_mode & 0x10 != 0;
        let lines_per_row = if h == 480 { 1 } else { 1 };
        let _ = lines_per_row;
        for y in 0..h {
            let vy = ((self.disp_y as usize) + y) & 0x1FF;
            let row = vy * VRAM_W;
            let out = &mut self.fb[y * w * 4..(y + 1) * w * 4];
            if colour24 {
                let base = (self.disp_x as usize) * 2;
                for x in 0..w {
                    let b = base + x * 3;
                    let word = |i: usize| self.vram[row + ((i / 2) & 0x3FF)];
                    let byte = |i: usize| if i & 1 == 0 { word(i) as u8 } else { (word(i) >> 8) as u8 };
                    out[x * 4..x * 4 + 4].copy_from_slice(&[byte(b), byte(b + 1), byte(b + 2), 255]);
                }
            } else {
                for x in 0..w {
                    let c = self.vram[row + ((self.disp_x as usize + x) & 0x3FF)];
                    let r = ((c & 0x1F) << 3) as u8; let g = (((c >> 5) & 0x1F) << 3) as u8; let b = (((c >> 10) & 0x1F) << 3) as u8;
                    out[x * 4..x * 4 + 4].copy_from_slice(&[r | r >> 5, g | g >> 5, b | b >> 5, 255]);
                }
            }
        }
    }
    pub fn new_field(&mut self) { self.field = !self.field; }
}
