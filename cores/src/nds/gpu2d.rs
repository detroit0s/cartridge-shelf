//! DS 2D engines A and B: text / affine / extended (bitmap, 16-bit map) / large BGs, the 3D layer
//! (engine A BG0), sprites (tiled, affine, bitmap), windows, blending and master brightness.

use super::vram::Region;
use super::{Mem, W};

const CLEAR: u32 = 0x8000_0000;
const OBJ_SIZES: [[(i32, i32); 4]; 3] = [
    [(8, 8), (16, 16), (32, 32), (64, 64)],
    [(16, 8), (32, 8), (32, 16), (64, 32)],
    [(8, 16), (8, 32), (16, 32), (32, 64)],
];

#[derive(Clone, Copy, PartialEq)]
enum Kind { Text, Affine, Ext, Large, ThreeD, Off }

crate::snap_struct!(Gpu2d { refs });
pub struct Gpu2d {
    refs: [[[i32; 2]; 2]; 2], // [engine][BG2/BG3][x/y]
}

impl Gpu2d {
    pub fn new() -> Gpu2d { Gpu2d { refs: [[[0; 2]; 2]; 2] } }
    pub fn refs_dbg(&self, e: usize) -> [[i32; 2]; 2] { self.refs[e] }
}

struct Regs<'a> { io: &'a [u8], base: usize }
impl Regs<'_> {
    fn r16(&self, o: usize) -> u16 { u16::from_le_bytes([self.io[self.base + o], self.io[self.base + o + 1]]) }
    fn r32(&self, o: usize) -> u32 { self.r16(o) as u32 | (self.r16(o + 2) as u32) << 16 }
}

impl Mem {
    fn pal(&self, e: usize, idx: usize) -> u32 {
        let o = e * 0x400 + idx * 2;
        u16::from_le_bytes([self.pal[o & 0x7FF], self.pal[(o + 1) & 0x7FF]]) as u32 & 0x7FFF
    }

    pub fn render_line(&mut self, y: usize) {
        if self.no2d { return; }
        if y == 0 {
            self.gx.finish();
            for e in 0..2 {
                let rg = Regs { io: &self.s9.io, base: e * 0x1000 };
                for k in 0..2 {
                    let b = 0x28 + k * 0x10;
                    self.gpu.refs[e][k] = [((rg.r32(b) << 4) as i32) >> 4, ((rg.r32(b + 4) << 4) as i32) >> 4];
                }
            }
        }
        let a_raw = if self.powcnt1 & 2 != 0 { self.engine_line(0, y) } else { [0x7FFF; W] };
        let b_raw = if self.powcnt1 & 0x200 != 0 { self.engine_line(1, y) } else { [0x7FFF; W] };
        self.capture_line(y, &a_raw);
        let a = self.brightness(&Regs { io: &self.s9.io, base: 0 }, a_raw);
        let b = self.brightness(&Regs { io: &self.s9.io, base: 0x1000 }, b_raw);
        let a_top = self.powcnt1 & 0x8000 != 0;
        let lcd_on = self.powcnt1 & 1 != 0;
        for (screen, line) in [(0usize, if a_top { &a } else { &b }), (1, if a_top { &b } else { &a })] {
            let row = (screen * 192 + y) * W * 4;
            for x in 0..W {
                let c = if lcd_on { line[x] } else { 0 };
                let (r, g, bl) = (c & 31, (c >> 5) & 31, (c >> 10) & 31);
                self.fb[row + x * 4] = ((r << 3) | (r >> 2)) as u8;
                self.fb[row + x * 4 + 1] = ((g << 3) | (g >> 2)) as u8;
                self.fb[row + x * 4 + 2] = ((bl << 3) | (bl >> 2)) as u8;
                self.fb[row + x * 4 + 3] = 255;
            }
        }
        for e in 0..2 {
            let base = e * 0x1000;
            for k in 0..2 {
                let b = base + 0x20 + k * 0x10;
                let pb = i16::from_le_bytes([self.s9.io[b + 2], self.s9.io[b + 3]]) as i32;
                let pd = i16::from_le_bytes([self.s9.io[b + 6], self.s9.io[b + 7]]) as i32;
                self.gpu.refs[e][k][0] += pb;
                self.gpu.refs[e][k][1] += pd;
            }
        }
    }

    fn engine_line(&self, e: usize, y: usize) -> [u32; W] {
        let rg = Regs { io: &self.s9.io, base: e * 0x1000 };
        let dispcnt = rg.r32(0);
        let mut out = [0x7FFFu32; W];
        match (dispcnt >> 16) & 3 {
            0 => return out, // display off: white
            2 if e == 0 => {
                let bank = ((dispcnt >> 18) & 3) as usize;
                if let Some(mem) = self.vram.lcdc_bank(bank) {
                    for x in 0..W {
                        let o = (y * W + x) * 2;
                        out[x] = u16::from_le_bytes([mem[o], mem[o + 1]]) as u32 & 0x7FFF;
                    }
                }
                return out;
            }
            1 => {}
            _ => return out,
        }
        if dispcnt & 0x80 != 0 {
            return out;
        }
        let mode = dispcnt & 7;
        let kind = |n: usize| -> Kind {
            if dispcnt & (0x100 << n) == 0 { return Kind::Off; }
            match n {
                0 => if e == 0 && (dispcnt & 8 != 0 || mode == 6) { Kind::ThreeD } else { Kind::Text },
                1 => if mode == 6 { Kind::Off } else { Kind::Text },
                2 => match mode { 0 | 1 | 3 => Kind::Text, 2 | 4 => Kind::Affine, 5 => Kind::Ext, 6 => Kind::Large, _ => Kind::Off },
                _ => match mode { 0 => Kind::Text, 1 | 2 => Kind::Affine, 3..=5 => Kind::Ext, _ => Kind::Off },
            }
        };
        let mut bg = [[CLEAR; W]; 4];
        let mut on = [false; 4];
        for n in 0..4 {
            let k = kind(n);
            match k {
                Kind::Off => continue,
                Kind::Text => self.text_bg(e, &rg, n, y, &mut bg[n]),
                Kind::Affine | Kind::Ext | Kind::Large => self.affine_bg(e, &rg, n, k, &mut bg[n]),
                Kind::ThreeD => self.gx.line(y, &mut bg[n]),
            }
            on[n] = true;
        }
        let mut obj = [CLEAR; W];
        let mut oprio = [4u8; W];
        let mut osemi = [false; W];
        let mut owin = [false; W];
        if dispcnt & 0x1000 != 0 {
            self.sprites(e, &rg, y, &mut obj, &mut oprio, &mut osemi, &mut owin);
        }
        let threed = e == 0 && kind(0) == Kind::ThreeD;

        // composition
        let bgprio: [u8; 4] = std::array::from_fn(|n| (rg.r16(0x08 + n * 2) & 3) as u8);
        // enabled backgrounds, front to back
        let mut order = [0usize; 4];
        let mut norder = 0;
        for p in 0..4u8 { for n in 0..4 { if on[n] && bgprio[n] == p { order[norder] = n; norder += 1; } } }
        let win_any = dispcnt & 0xE000 != 0;
        let (winin, winout) = (rg.r16(0x48), rg.r16(0x4A));
        let bld = rg.r16(0x50);
        let alpha = rg.r16(0x52);
        let eva = ((alpha & 0x1F) as u32).min(16);
        let evb = (((alpha >> 8) & 0x1F) as u32).min(16);
        let evy = ((rg.r16(0x54) & 0x1F) as u32).min(16);
        let backdrop = self.pal(e, 0);
        let in_win = |k: usize, x: usize| -> bool {
            let h = rg.r16(0x40 + k * 2);
            let v = rg.r16(0x44 + k * 2);
            let (x1, x2) = ((h >> 8) as usize, (h & 0xFF) as usize);
            let (y1, y2) = ((v >> 8) as usize, (v & 0xFF) as usize);
            let inx = if x1 <= x2 { x >= x1 && x < x2 } else { x >= x1 || x < x2 };
            let iny = if y1 <= y2 { y >= y1 && y < y2 } else { y >= y1 || y < y2 };
            inx && iny
        };
        for x in 0..W {
            let mut wmask: u16 = 0x3F;
            if win_any {
                wmask = winout & 0x3F;
                if dispcnt & 0x8000 != 0 && owin[x] { wmask = (winout >> 8) & 0x3F; }
                if dispcnt & 0x4000 != 0 && in_win(1, x) { wmask = (winin >> 8) & 0x3F; }
                if dispcnt & 0x2000 != 0 && in_win(0, x) { wmask = winin & 0x3F; }
            }
            let mut top = (5usize, backdrop);
            let mut second = (5usize, backdrop);
            let mut found = 0;
            let obj_here = wmask & 0x10 != 0 && obj[x] & CLEAR == 0;
            let mut obj_done = !obj_here;
            for &n in &order[..norder] {
                if !obj_done && oprio[x] <= bgprio[n] {
                    obj_done = true;
                    if found == 0 { top = (4, obj[x]); } else { second = (4, obj[x]); }
                    found += 1;
                    if found == 2 { break; }
                }
                if wmask & (1 << n) != 0 && bg[n][x] & CLEAR == 0 {
                    if found == 0 { top = (n, bg[n][x]); } else { second = (n, bg[n][x]); }
                    found += 1;
                    if found == 2 { break; }
                }
            }
            if !obj_done && found < 2 {
                if found == 0 { top = (4, obj[x]); } else { second = (4, obj[x]); }
            }
            let effects = wmask & 0x20 != 0;
            let first_t = bld & (1 << top.0) != 0;
            let second_t = (bld >> 8) & (1 << second.0) != 0;
            let mut c = top.1 & 0x7FFF;
            let a3d = (top.1 >> 16) & 0x1F;
            if threed && top.0 == 0 && a3d < 31 && second_t {
                // 3D pixels carry their own alpha
                c = Self::blend(c, second.1 & 0x7FFF, a3d + 1, 31 - a3d);
            } else if top.0 == 4 && osemi[x] && second_t {
                c = Self::blend(c, second.1 & 0x7FFF, eva, evb);
            } else if effects && first_t {
                match (bld >> 6) & 3 {
                    1 if second_t => c = Self::blend(c, second.1 & 0x7FFF, eva, evb),
                    2 => c = Self::fade(c, evy, true),
                    3 => c = Self::fade(c, evy, false),
                    _ => {}
                }
            }
            out[x] = c;
        }
        out
    }

    /// Display capture: copy engine A's picture (or the 3D layer), optionally blended with VRAM,
    /// into a VRAM bank. Games use it for 3D on both screens and for screen effects.
    fn capture_line(&mut self, y: usize, a: &[u32; W]) {
        let io = &self.s9.io;
        let cnt = u32::from_le_bytes([io[0x64], io[0x65], io[0x66], io[0x67]]);
        if cnt & 0x8000_0000 == 0 { return; }
        let (cw, ch) = [(128, 128), (256, 64), (256, 128), (256, 192)][((cnt >> 20) & 3) as usize];
        if y < ch {
            let dispcnt = u32::from_le_bytes([io[0], io[1], io[2], io[3]]);
            let mut src_a = [0u32; W];
            if cnt & (1 << 24) != 0 {
                let mut l = [0u32; W];
                self.gx.line(y, &mut l);
                for x in 0..W { src_a[x] = if l[x] & 0x8000_0000 != 0 { 0 } else { (l[x] & 0x7FFF) | 0x8000 }; }
            } else {
                for x in 0..W { src_a[x] = (a[x] & 0x7FFF) | 0x8000; }
            }
            let rbank = ((dispcnt >> 18) & 3) as usize;
            let roff = ((cnt >> 26) & 3) as usize * 0x8000;
            let wbank = ((cnt >> 16) & 3) as usize;
            let woff = ((cnt >> 18) & 3) as usize * 0x8000;
            let eva = (cnt & 0x1F).min(16);
            let evb = ((cnt >> 8) & 0x1F).min(16);
            let mode = (cnt >> 29) & 3;
            for x in 0..cw {
                let sb = {
                    let b = &self.vram.banks[rbank];
                    let o = (roff + (y * 256 + x) * 2) % b.len();
                    u16::from_le_bytes([b[o], b[o + 1]]) as u32
                };
                let sa = src_a[x];
                let v = match mode {
                    0 => sa,
                    1 => sb,
                    _ => {
                        let (aa, ab) = ((sa >> 15) & 1, (sb >> 15) & 1);
                        let mut o = 0;
                        for s in [0, 5, 10] {
                            let c = (((sa >> s) & 31) * aa * eva + ((sb >> s) & 31) * ab * evb) / 16;
                            o |= c.min(31) << s;
                        }
                        o | if (aa != 0 && eva > 0) || (ab != 0 && evb > 0) { 0x8000 } else { 0 }
                    }
                };
                let b = &mut self.vram.banks[wbank];
                let o = (woff + (y * cw + x) * 2) % b.len();
                b[o..o + 2].copy_from_slice(&(v as u16).to_le_bytes());
            }
        }
        if y == 191 {
            let o = 0x67;
            self.s9.io[o] &= 0x7F; // capture finished
        }
    }

    fn brightness(&self, rg: &Regs, mut out: [u32; W]) -> [u32; W] {
        let mb = rg.r16(0x6C);
        let f = ((mb & 0x1F) as u32).min(16);
        match mb >> 14 {
            1 if f > 0 => for c in out.iter_mut() { *c = Self::fade(*c, f, true); },
            2 if f > 0 => for c in out.iter_mut() { *c = Self::fade(*c, f, false); },
            _ => {}
        }
        out
    }

    /// Diagnostics: visible pixels per layer on one line, and a sample entry / colour.
    pub fn bg_debug(&self, e: usize, y: usize) -> String {
        let rg = Regs { io: &self.s9.io, base: e * 0x1000 };
        let mut s = String::new();
        for n in 0..4 {
            let mut out = [CLEAR; W];
            let cnt = rg.r16(0x08 + n * 2);
            match n {
                0 | 1 => self.text_bg(e, &rg, n, y, &mut out),
                _ => self.affine_bg(e, &rg, n, Kind::Ext, &mut out),
            }
            let vis = out.iter().filter(|&&p| p & CLEAR == 0).count();
            let reg_bg = if e == 0 { Region::ABg } else { Region::BBg };
            let sb = ((cnt >> 8) & 0x1F) as u32 * 0x800;
            let first = self.vram.read16(reg_bg, sb + ((y as u32 / 8) * 32 + 12) * 2);
            let firstvis: Vec<String> = out.iter().enumerate().filter(|(_, &p)| p & CLEAR == 0).take(3).map(|(x, p)| format!("x{x}={p:04X}")).collect();
            let mut distinct = std::collections::BTreeMap::new();
            for i in 0..1024u32 { *distinct.entry(self.vram.read16(reg_bg, sb + i * 2)).or_insert(0) += 1; }
            let top: Vec<String> = { let mut v: Vec<_> = distinct.iter().collect(); v.sort_by(|a, b| b.1.cmp(a.1)); v.iter().take(4).map(|(k, n)| format!("{k:04X}x{n}")).collect() };
            s += &format!("BG{n} sb={sb:X} visible={vis} first={:?} map distinct={} top={:?}; ", firstvis, distinct.len(), top);
        }
        s
    }

    fn blend(a: u32, b: u32, ea: u32, eb: u32) -> u32 {
        let d = if ea + eb > 16 { 32 } else { 16 };
        let mut o = 0;
        for s in [0, 5, 10] {
            o |= ((((a >> s) & 31) * ea + ((b >> s) & 31) * eb) / d).min(31) << s;
        }
        o
    }
    fn fade(c: u32, evy: u32, up: bool) -> u32 {
        let mut o = 0;
        for s in [0, 5, 10] {
            let v = (c >> s) & 31;
            o |= (if up { v + (((31 - v) * evy) >> 4) } else { v - ((v * evy) >> 4) }) << s;
        }
        o
    }

    fn text_bg(&self, e: usize, rg: &Regs, n: usize, y: usize, out: &mut [u32; W]) {
        let dispcnt = rg.r32(0);
        let cnt = rg.r16(0x08 + n * 2);
        let (reg_bg, reg_ext) = if e == 0 { (Region::ABg, Region::AExtBg) } else { (Region::BBg, Region::BExtBg) };
        let mut char_base = ((cnt >> 2) & 0xF) as u32 * 0x4000;
        let mut screen_base = ((cnt >> 8) & 0x1F) as u32 * 0x800;
        if e == 0 {
            char_base += ((dispcnt >> 24) & 7) * 0x10000;
            screen_base += ((dispcnt >> 27) & 7) * 0x10000;
        }
        let c256 = cnt & 0x80 != 0;
        let ext = c256 && dispcnt & (1 << 30) != 0;
        let slot = if n < 2 && cnt & 0x2000 != 0 { n + 2 } else { n } as u32;
        let size = (cnt >> 14) as usize;
        let wmask = if size & 1 != 0 { 511 } else { 255 };
        let hmask = if size & 2 != 0 { 511 } else { 255 };
        let hofs = (rg.r16(0x10 + n * 4) & 0x1FF) as usize;
        let vofs = (rg.r16(0x12 + n * 4) & 0x1FF) as usize;
        let py = (y + vofs) & hmask;
        let mut x = 0;
        while x < W {
            let px = (x + hofs) & wmask;
            let mut sb = if px >= 256 { 1 } else { 0 };
            if py >= 256 { sb += if size == 3 { 2 } else { 1 }; }
            let me = screen_base + (sb * 0x800 + ((py & 255) / 8) * 64 + ((px & 255) / 8) * 2) as u32;
            let entry = self.vram.read16(reg_bg, me);
            let tile = (entry & 0x3FF) as u32;
            let ty = if entry & 0x800 != 0 { 7 - (py & 7) } else { py & 7 } as u32;
            let palno = (entry >> 12) as u32;
            // draw the rest of this tile row
            let run = (8 - (px & 7)).min(W - x);
            for k in 0..run {
                let pxx = (px & 7) + k;
                let tx = if entry & 0x400 != 0 { 7 - pxx } else { pxx } as u32;
                let ci = if c256 {
                    self.vram.read8(reg_bg, char_base + tile * 64 + ty * 8 + tx) as u32
                } else {
                    let b = self.vram.read8(reg_bg, char_base + tile * 32 + ty * 4 + tx / 2);
                    ((b >> ((tx & 1) * 4)) & 15) as u32
                };
                out[x + k] = if ci == 0 {
                    CLEAR
                } else if ext {
                    self.vram.read16(reg_ext, slot * 0x2000 + (palno * 256 + ci) * 2) as u32 & 0x7FFF
                } else if c256 {
                    self.pal(e, ci as usize)
                } else {
                    self.pal(e, (palno * 16 + ci) as usize)
                };
            }
            x += run;
        }
    }

    fn affine_bg(&self, e: usize, rg: &Regs, n: usize, kind: Kind, out: &mut [u32; W]) {
        let dispcnt = rg.r32(0);
        let cnt = rg.r16(0x08 + n * 2);
        let (reg_bg, reg_ext) = if e == 0 { (Region::ABg, Region::AExtBg) } else { (Region::BBg, Region::BExtBg) };
        let mut char_base = ((cnt >> 2) & 0xF) as u32 * 0x4000;
        let mut screen_base = ((cnt >> 8) & 0x1F) as u32 * 0x800;
        if e == 0 {
            char_base += ((dispcnt >> 24) & 7) * 0x10000;
            screen_base += ((dispcnt >> 27) & 7) * 0x10000;
        }
        let sz = (cnt >> 14) as usize;
        let wrap = cnt & 0x2000 != 0;
        let k = n - 2;
        let base = 0x20 + k * 0x10;
        let pa = rg.r16(base) as i16 as i32;
        let pc = rg.r16(base + 4) as i16 as i32;
        let [mut rx, mut ry] = self.gpu.refs[e][k];
        let bitmap = kind == Kind::Large || (kind == Kind::Ext && cnt & 0x80 != 0);
        let (w, h) = match kind {
            Kind::Large => if sz & 1 == 0 { (512, 1024) } else { (1024, 512) },
            Kind::Ext if bitmap => [(128, 128), (256, 256), (512, 256), (512, 512)][sz],
            _ => { let s = 128 << sz; (s, s) }
        };
        let direct = kind == Kind::Ext && bitmap && cnt & 4 != 0;
        let bmp_base = if kind == Kind::Large { 0 } else { ((cnt >> 8) & 0x1F) as u32 * 0x4000 };
        let ext_pal = dispcnt & (1 << 30) != 0;
        for px in out.iter_mut() {
            let (mut tx, mut ty) = (rx >> 8, ry >> 8);
            rx += pa;
            ry += pc;
            if wrap {
                tx = tx.rem_euclid(w);
                ty = ty.rem_euclid(h);
            } else if tx < 0 || ty < 0 || tx >= w || ty >= h {
                *px = CLEAR;
                continue;
            }
            let (tx, ty) = (tx as u32, ty as u32);
            *px = if bitmap {
                if direct {
                    let v = self.vram.read16(reg_bg, bmp_base + (ty * w as u32 + tx) * 2);
                    if v & 0x8000 != 0 { v as u32 & 0x7FFF } else { CLEAR }
                } else {
                    let ci = self.vram.read8(reg_bg, bmp_base + ty * w as u32 + tx) as usize;
                    if ci == 0 { CLEAR } else { self.pal(e, ci) }
                }
            } else if kind == Kind::Ext {
                let entry = self.vram.read16(reg_bg, screen_base + ((ty / 8) * (w as u32 / 8) + tx / 8) * 2);
                let tile = (entry & 0x3FF) as u32;
                let cx = if entry & 0x400 != 0 { 7 - (tx & 7) } else { tx & 7 };
                let cy = if entry & 0x800 != 0 { 7 - (ty & 7) } else { ty & 7 };
                let ci = self.vram.read8(reg_bg, char_base + tile * 64 + cy * 8 + cx) as u32;
                if ci == 0 {
                    CLEAR
                } else if ext_pal {
                    self.vram.read16(reg_ext, n as u32 * 0x2000 + ((entry >> 12) as u32 * 256 + ci) * 2) as u32 & 0x7FFF
                } else {
                    self.pal(e, ci as usize)
                }
            } else {
                let tile = self.vram.read8(reg_bg, screen_base + (ty / 8) * (w as u32 / 8) + tx / 8) as u32;
                let ci = self.vram.read8(reg_bg, char_base + tile * 64 + (ty & 7) * 8 + (tx & 7)) as usize;
                if ci == 0 { CLEAR } else { self.pal(e, ci) }
            };
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn sprites(&self, e: usize, rg: &Regs, y: usize, out: &mut [u32; W], prio: &mut [u8; W], semi: &mut [bool; W], win: &mut [bool; W]) {
        let dispcnt = rg.r32(0);
        let (reg, reg_ext) = if e == 0 { (Region::AObj, Region::AExtObj) } else { (Region::BObj, Region::BExtObj) };
        let oam = &self.oam[e * 0x400..e * 0x400 + 0x400];
        let o16 = |o: usize| u16::from_le_bytes([oam[o], oam[o + 1]]);
        let one_d = dispcnt & 0x10 != 0;
        let boundary = 32u32 << ((dispcnt >> 20) & 3);
        let bmp_1d = dispcnt & 0x40 != 0;
        let bmp_boundary = 128u32 << ((dispcnt >> 22) & 1);
        let bmp_dim256 = dispcnt & 0x20 != 0;
        let ext_pal = dispcnt & (1 << 31) != 0;
        let y = y as i32;
        for i in 0..128 {
            let a0 = o16(i * 8);
            let a1 = o16(i * 8 + 2);
            let a2 = o16(i * 8 + 4);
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
            let mut sx = (a1 & 0x1FF) as i32;
            if sx >= 256 { sx -= 512; }
            let c256 = a0 & 0x2000 != 0;
            let tile = (a2 & 0x3FF) as u32;
            let p = ((a2 >> 10) & 3) as u8;
            let palb = (a2 >> 12) as u32;
            let (pa, pb, pc, pd) = if affine {
                let g = ((a1 >> 9) & 0x1F) as usize * 32;
                (o16(g + 6) as i16 as i32, o16(g + 14) as i16 as i32, o16(g + 22) as i16 as i32, o16(g + 30) as i16 as i32)
            } else {
                (256, 0, 0, 256)
            };
            let hflip = !affine && a1 & 0x1000 != 0;
            let vflip = !affine && a1 & 0x2000 != 0;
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
                let (tx, ty) = (tx as u32, ty as u32);
                let color = if omode == 3 {
                    // bitmap sprite
                    let addr = if bmp_1d {
                        tile * bmp_boundary + (ty * w as u32 + tx) * 2
                    } else if bmp_dim256 {
                        ((tile & 0x1F) * 0x10 + (tile & !0x1F) * 0x80) + (ty * 256 + tx) * 2
                    } else {
                        ((tile & 0x0F) * 0x10 + (tile & !0x0F) * 0x80) + (ty * 128 + tx) * 2
                    };
                    let v = self.vram.read16(reg, addr);
                    if v & 0x8000 == 0 || palb == 0 { continue; }
                    v as u32 & 0x7FFF
                } else {
                    let ci = if c256 {
                        let base = if one_d { tile * boundary + (ty / 8) * (w as u32 / 8) * 64 } else { (tile & !1) * 32 + (ty / 8) * 32 * 32 };
                        self.vram.read8(reg, base + (tx / 8) * 64 + (ty & 7) * 8 + (tx & 7)) as u32
                    } else {
                        let base = if one_d { tile * boundary + (ty / 8) * (w as u32 / 8) * 32 } else { tile * 32 + (ty / 8) * 32 * 32 };
                        let b = self.vram.read8(reg, base + (tx / 8) * 32 + (ty & 7) * 4 + (tx & 7) / 2);
                        ((b >> ((tx & 1) * 4)) & 15) as u32
                    };
                    if ci == 0 { continue; }
                    if omode == 2 { win[x as usize] = true; continue; }
                    if c256 {
                        if ext_pal { self.vram.read16(reg_ext, (palb * 256 + ci) * 2) as u32 & 0x7FFF } else { self.pal(e, 0x100 + ci as usize) }
                    } else {
                        self.pal(e, 0x100 + (palb * 16 + ci) as usize)
                    }
                };
                let x = x as usize;
                if out[x] & CLEAR == 0 && prio[x] <= p { continue; }
                out[x] = color;
                prio[x] = p;
                semi[x] = omode == 1;
            }
        }
    }
}
