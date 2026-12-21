//! GBA picture processing: scanline renderer for modes 0-5, sprites, windows and blending.

use super::{Gba, W};

const CLEAR: u32 = 0x8000_0000;
const OBJ_SIZES: [[(i32, i32); 4]; 3] = [
    [(8, 8), (16, 16), (32, 32), (64, 64)],
    [(16, 8), (32, 8), (32, 16), (64, 32)],
    [(8, 16), (8, 32), (16, 32), (32, 64)],
];

impl Gba {
    fn vram16(&self, o: usize) -> u16 {
        if o + 1 < self.vram.len() { u16::from_le_bytes([self.vram[o], self.vram[o + 1]]) } else { 0 }
    }
    fn pal16(&self, o: usize) -> u32 {
        u16::from_le_bytes([self.pal[o], self.pal[o + 1]]) as u32 & 0x7FFF
    }
    fn oam16(&self, o: usize) -> u16 {
        u16::from_le_bytes([self.oam[o], self.oam[o + 1]])
    }

    pub(super) fn render_line(&mut self, y: usize) {
        let dispcnt = self.io16(0);
        let row_off = y * W * 4;
        if dispcnt & 0x80 != 0 {
            self.fb[row_off..row_off + W * 4].iter_mut().for_each(|b| *b = 0xFF);
            return;
        }
        let mode = dispcnt & 7;
        let mut bg = [[CLEAR; W]; 4];
        let mut bg_on = [false; 4];
        let enabled = |n: usize| dispcnt & (0x100 << n) != 0;
        match mode {
            0 => for n in 0..4 { if enabled(n) { self.text_bg(n, y, &mut bg[n]); bg_on[n] = true; } },
            1 => {
                for n in 0..2 { if enabled(n) { self.text_bg(n, y, &mut bg[n]); bg_on[n] = true; } }
                if enabled(2) { self.affine_bg(2, &mut bg[2]); bg_on[2] = true; }
            }
            2 => for n in 2..4 { if enabled(n) { self.affine_bg(n, &mut bg[n]); bg_on[n] = true; } },
            3..=5 => if enabled(2) { self.bitmap_bg(mode, dispcnt, &mut bg[2]); bg_on[2] = true; },
            _ => {}
        }
        // advance affine reference points for the next line
        for k in 0..2 {
            let base = 0x20 + k * 0x10;
            self.bg_ref[k][0] += self.io16(base + 2) as i16 as i32;
            self.bg_ref[k][1] += self.io16(base + 6) as i16 as i32;
        }

        // sprites
        let mut obj = [CLEAR; W];
        let mut obj_prio = [4u8; W];
        let mut obj_semi = [false; W];
        let mut obj_win = [false; W];
        if dispcnt & 0x1000 != 0 {
            self.sprites(y, dispcnt, &mut obj, &mut obj_prio, &mut obj_semi, &mut obj_win);
        }

        // composition
        let bg_prio: [u8; 4] = core::array::from_fn(|n| (self.io16(0x08 + n * 2) & 3) as u8);
        let win_any = dispcnt & 0xE000 != 0;
        let winin = self.io16(0x48);
        let winout = self.io16(0x4A);
        let bld = self.io16(0x50);
        let alpha = self.io16(0x52);
        let eva = ((alpha & 0x1F) as u32).min(16);
        let evb = (((alpha >> 8) & 0x1F) as u32).min(16);
        let evy = ((self.io16(0x54) & 0x1F) as u32).min(16);
        let backdrop = self.pal16(0);
        let in_win = |k: usize, x: usize| -> bool {
            let h = self.io16(0x40 + k * 2);
            let v = self.io16(0x44 + k * 2);
            let (x1, x2) = ((h >> 8) as usize, (h & 0xFF) as usize);
            let (y1, y2) = ((v >> 8) as usize, (v & 0xFF) as usize);
            let inx = if x1 <= x2 { x >= x1 && x < x2 } else { x >= x1 || x < x2 };
            let iny = if y1 <= y2 { y >= y1 && y < y2 } else { y >= y1 || y < y2 };
            inx && iny
        };
        let mut line = [0u32; W];
        for x in 0..W {
            let mut wmask: u16 = 0x3F;
            if win_any {
                wmask = winout & 0x3F;
                if dispcnt & 0x8000 != 0 && obj_win[x] { wmask = (winout >> 8) & 0x3F; }
                if dispcnt & 0x4000 != 0 && in_win(1, x) { wmask = (winin >> 8) & 0x3F; }
                if dispcnt & 0x2000 != 0 && in_win(0, x) { wmask = winin & 0x3F; }
            }
            // find the two topmost layers
            let mut top = (5usize, backdrop);
            let mut second = (5usize, backdrop);
            let mut found = 0;
            'prio: for p in 0..4u8 {
                if wmask & 0x10 != 0 && obj[x] & CLEAR == 0 && obj_prio[x] == p {
                    if found == 0 { top = (4, obj[x]); } else { second = (4, obj[x]); }
                    found += 1;
                    if found == 2 { break 'prio; }
                }
                for n in 0..4 {
                    if bg_on[n] && bg_prio[n] == p && wmask & (1 << n) != 0 && bg[n][x] & CLEAR == 0 {
                        if found == 0 { top = (n, bg[n][x]); } else { second = (n, bg[n][x]); }
                        found += 1;
                        if found == 2 { break 'prio; }
                    }
                }
            }
            let effects = wmask & 0x20 != 0;
            let first_t = bld & (1 << top.0) != 0;
            let second_t = (bld >> 8) & (1 << second.0) != 0;
            let mut c = top.1;
            if top.0 == 4 && obj_semi[x] && second_t {
                c = Self::blend(top.1, second.1, eva, evb);
            } else if effects && first_t {
                match (bld >> 6) & 3 {
                    1 if second_t => c = Self::blend(top.1, second.1, eva, evb),
                    2 => c = Self::fade(c, evy, true),
                    3 => c = Self::fade(c, evy, false),
                    _ => {}
                }
            }
            line[x] = c;
        }
        let row = &mut self.fb[row_off..row_off + W * 4];
        for (x, &c) in line.iter().enumerate() {
            let (r, g, b) = (c & 31, (c >> 5) & 31, (c >> 10) & 31);
            row[x * 4] = ((r << 3) | (r >> 2)) as u8;
            row[x * 4 + 1] = ((g << 3) | (g >> 2)) as u8;
            row[x * 4 + 2] = ((b << 3) | (b >> 2)) as u8;
            row[x * 4 + 3] = 255;
        }
    }

    fn blend(a: u32, b: u32, eva: u32, evb: u32) -> u32 {
        let mut out = 0;
        for s in [0, 5, 10] {
            let v = ((((a >> s) & 31) * eva + ((b >> s) & 31) * evb) >> 4).min(31);
            out |= v << s;
        }
        out
    }
    fn fade(c: u32, evy: u32, up: bool) -> u32 {
        let mut out = 0;
        for s in [0, 5, 10] {
            let v = (c >> s) & 31;
            let n = if up { v + (((31 - v) * evy) >> 4) } else { v - ((v * evy) >> 4) };
            out |= n << s;
        }
        out
    }

    fn text_bg(&self, n: usize, y: usize, out: &mut [u32; W]) {
        let cnt = self.io16(0x08 + n * 2);
        let char_base = ((cnt >> 2) & 3) as usize * 0x4000;
        let c256 = cnt & 0x80 != 0;
        let screen_base = ((cnt >> 8) & 0x1F) as usize * 0x800;
        let size = (cnt >> 14) as usize;
        let wmask = if size & 1 != 0 { 511 } else { 255 };
        let hmask = if size & 2 != 0 { 511 } else { 255 };
        let hofs = (self.io16(0x10 + n * 4) & 0x1FF) as usize;
        let vofs = (self.io16(0x12 + n * 4) & 0x1FF) as usize;
        let (mos_x, mos_y) = if cnt & 0x40 != 0 {
            let m = self.io16(0x4C);
            ((m & 15) as usize + 1, ((m >> 4) & 15) as usize + 1)
        } else {
            (1, 1)
        };
        let yy = y - y % mos_y;
        let py = (yy + vofs) & hmask;
        let mut x = 0;
        while x < W {
            let px = ((x - x % mos_x) + hofs) & wmask;
            let mut sb = if px >= 256 { 1 } else { 0 };
            if py >= 256 { sb += if size == 3 { 2 } else { 1 }; }
            let e = self.vram16(screen_base + sb * 0x800 + ((py & 255) / 8) * 64 + ((px & 255) / 8) * 2);
            let tile = (e & 0x3FF) as usize;
            let tx = if e & 0x400 != 0 { 7 - (px & 7) } else { px & 7 };
            let ty = if e & 0x800 != 0 { 7 - (py & 7) } else { py & 7 };
            let ci = if c256 {
                let a = char_base + tile * 64 + ty * 8 + tx;
                if a < 0x10000 { self.vram[a] as usize } else { 0 }
            } else {
                let a = char_base + tile * 32 + ty * 4 + tx / 2;
                if a < 0x10000 { ((self.vram[a] >> ((tx & 1) * 4)) & 15) as usize } else { 0 }
            };
            out[x] = if ci == 0 {
                CLEAR
            } else if c256 {
                self.pal16(ci * 2)
            } else {
                self.pal16(((e >> 12) as usize * 16 + ci) * 2)
            };
            x += 1;
        }
    }

    fn affine_bg(&self, n: usize, out: &mut [u32; W]) {
        let cnt = self.io16(0x08 + n * 2);
        let char_base = ((cnt >> 2) & 3) as usize * 0x4000;
        let screen_base = ((cnt >> 8) & 0x1F) as usize * 0x800;
        let size = 128i32 << (cnt >> 14);
        let wrap = cnt & 0x2000 != 0;
        let k = n - 2;
        let base = 0x20 + k * 0x10;
        let pa = self.io16(base) as i16 as i32;
        let pc = self.io16(base + 4) as i16 as i32;
        let [mut rx, mut ry] = self.bg_ref[k];
        for px in out.iter_mut() {
            let (mut tx, mut ty) = (rx >> 8, ry >> 8);
            rx += pa;
            ry += pc;
            if wrap {
                tx &= size - 1;
                ty &= size - 1;
            } else if tx < 0 || ty < 0 || tx >= size || ty >= size {
                *px = CLEAR;
                continue;
            }
            let tile = self.vram[screen_base + ((ty / 8) * (size / 8) + tx / 8) as usize] as usize;
            let ci = self.vram[(char_base + tile * 64 + ((ty & 7) * 8 + (tx & 7)) as usize).min(0x17FFF)] as usize;
            *px = if ci == 0 { CLEAR } else { self.pal16(ci * 2) };
        }
    }

    fn bitmap_bg(&self, mode: u16, dispcnt: u16, out: &mut [u32; W]) {
        let pa = self.io16(0x20) as i16 as i32;
        let pc = self.io16(0x24) as i16 as i32;
        let [mut rx, mut ry] = self.bg_ref[0];
        let page = if dispcnt & 0x10 != 0 { 0xA000 } else { 0 };
        let (w, h) = if mode == 5 { (160, 128) } else { (240, 160) };
        for px in out.iter_mut() {
            let (tx, ty) = (rx >> 8, ry >> 8);
            rx += pa;
            ry += pc;
            if tx < 0 || ty < 0 || tx >= w || ty >= h {
                *px = CLEAR;
                continue;
            }
            let i = (ty * w + tx) as usize;
            *px = match mode {
                3 => self.vram16(i * 2) as u32 & 0x7FFF,
                4 => {
                    let ci = self.vram[page + i] as usize;
                    if ci == 0 { CLEAR } else { self.pal16(ci * 2) }
                }
                _ => self.vram16(page + i * 2) as u32 & 0x7FFF,
            };
        }
    }

    fn sprites(&self, y: usize, dispcnt: u16, out: &mut [u32; W], prio: &mut [u8; W], semi: &mut [bool; W], win: &mut [bool; W]) {
        let one_d = dispcnt & 0x40 != 0;
        let bitmap = dispcnt & 7 >= 3;
        let y = y as i32;
        for i in 0..128 {
            let a0 = self.oam16(i * 8);
            let a1 = self.oam16(i * 8 + 2);
            let a2 = self.oam16(i * 8 + 4);
            let affine = a0 & 0x100 != 0;
            if !affine && a0 & 0x200 != 0 { continue; }
            let shape = (a0 >> 14) as usize;
            if shape == 3 { continue; }
            let (w, h) = OBJ_SIZES[shape][(a1 >> 14) as usize];
            let double = affine && a0 & 0x200 != 0;
            let (bw, bh) = if double { (w * 2, h * 2) } else { (w, h) };
            let mut sy = (a0 & 0xFF) as i32;
            if sy + bh > 256 { sy -= 256; }
            let dy = y - sy;
            if dy < 0 || dy >= bh { continue; }
            let omode = (a0 >> 10) & 3;
            if omode == 3 { continue; }
            let mut sx = (a1 & 0x1FF) as i32;
            if sx >= 240 { sx -= 512; }
            let c256 = a0 & 0x2000 != 0;
            let tile = (a2 & 0x3FF) as i32;
            if bitmap && tile < 512 { continue; }
            let p = ((a2 >> 10) & 3) as u8;
            let palb = (a2 >> 12) as usize;
            let (pa, pb, pc, pd) = if affine {
                let g = ((a1 >> 9) & 0x1F) as usize * 32;
                (
                    self.oam16(g + 6) as i16 as i32,
                    self.oam16(g + 14) as i16 as i32,
                    self.oam16(g + 22) as i16 as i32,
                    self.oam16(g + 30) as i16 as i32,
                )
            } else {
                (256, 0, 0, 256)
            };
            let hflip = !affine && a1 & 0x1000 != 0;
            let vflip = !affine && a1 & 0x2000 != 0;
            let step = if c256 { 2 } else { 1 };
            let stride = if one_d { (w / 8) * step } else { 32 };
            for bx in 0..bw {
                let x = sx + bx;
                if !(0..W as i32).contains(&x) { continue; }
                let (tx, ty) = if affine {
                    let (cx, cy) = (bx - bw / 2, dy - bh / 2);
                    (((pa * cx + pb * cy) >> 8) + w / 2, ((pc * cx + pd * cy) >> 8) + h / 2)
                } else {
                    (if hflip { w - 1 - bx } else { bx }, if vflip { h - 1 - dy } else { dy })
                };
                if tx < 0 || ty < 0 || tx >= w || ty >= h { continue; }
                let t = ((tile + (ty / 8) * stride + (tx / 8) * step) & 0x3FF) as usize;
                let ci = if c256 {
                    let a = 0x10000 + t * 32 + ((ty & 7) * 8 + (tx & 7)) as usize;
                    if a >= 0x18000 { 0 } else { self.vram[a] as usize }
                } else {
                    let a = 0x10000 + t * 32 + ((ty & 7) * 4 + (tx & 7) / 2) as usize;
                    if a >= 0x18000 { 0 } else { ((self.vram[a] >> ((tx & 1) * 4)) & 15) as usize }
                };
                if ci == 0 { continue; }
                let x = x as usize;
                if omode == 2 {
                    win[x] = true;
                    continue;
                }
                if out[x] & CLEAR == 0 && prio[x] <= p { continue; }
                out[x] = if c256 { self.pal16(0x200 + ci * 2) } else { self.pal16(0x200 + (palb * 16 + ci) * 2) };
                prio[x] = p;
                semi[x] = omode == 1;
            }
        }
    }
}
