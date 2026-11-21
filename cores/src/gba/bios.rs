//! High-level emulation of the GBA BIOS software interrupts, so no BIOS file is needed.

use super::Gba;
use std::f64::consts::PI;

impl Gba {
    pub(super) fn swi(&mut self, n: u32, pc: u32) {
        self.wait += 20;
        if self.tracing && self.events.len() < 60 { self.events.push(format!("SWI {n:02X} r0={:08X} r1={:08X} r2={:08X} from {pc:08X}", self.r[0], self.r[1], self.r[2])); }
        match n {
            0x00 => {
                // SoftReset
                self.r = [0; 16];
                self.r[13] = 0x0300_7F00;
                self.cpsr = 0x1F;
                self.r[15] = 0x0800_0000;
            }
            0x01 => self.register_ram_reset(self.r[0]),
            0x02 | 0x03 => self.halted = true,
            0x04 => { let (d, m) = (self.r[0] != 0, self.r[1]); self.intr_wait(d, m, pc); }
            0x05 => { self.r[0] = 1; self.r[1] = 1; self.intr_wait(true, 1, pc); }
            0x06 => self.div(self.r[0] as i32, self.r[1] as i32),
            0x07 => self.div(self.r[1] as i32, self.r[0] as i32),
            0x08 => self.r[0] = (self.r[0] as f64).sqrt() as u32,
            0x09 => self.r[0] = Self::arctan(self.r[0] as i16 as i32) as u32,
            0x0A => {
                let (x, y) = (self.r[0] as i16 as f64, self.r[1] as i16 as f64);
                let mut a = y.atan2(x);
                if a < 0.0 { a += 2.0 * PI; }
                self.r[0] = ((a / (2.0 * PI) * 65536.0) as u32) & 0xFFFF;
            }
            0x0B => self.cpu_set(false),
            0x0C => self.cpu_set(true),
            0x0D => self.r[0] = 0xBAAE_187F,
            0x0E => self.bg_affine_set(),
            0x0F => self.obj_affine_set(),
            0x10 => self.bit_unpack(),
            0x11 => self.lz77(false),
            0x12 => self.lz77(true),
            0x13 => self.huffman(),
            0x14 => self.rl(false),
            0x15 => self.rl(true),
            0x16 => self.diff(false, false),
            0x17 => self.diff(false, true),
            0x18 => self.diff(true, true),
            0x1F => {
                let freq = self.read32(self.r[0].wrapping_add(4)) as f64;
                let key = self.r[1] as f64 + self.r[2] as f64 / 256.0;
                self.r[0] = (freq / 2f64.powf((180.0 - key) / 12.0)) as u32;
            }
            _ => {}
        }
    }

    fn intr_wait(&mut self, discard: bool, mask: u32, pc: u32) {
        self.io[0x208] = 1; // IME on, as the BIOS does
        if !self.swi_wait {
            self.swi_wait = true;
            if discard {
                let f = self.read16(0x0300_7FF8) as u32;
                self.write16(0x0300_7FF8, (f & !mask) as u16);
                self.halted = true;
                self.r[15] = pc;
                return;
            }
        }
        let f = self.read16(0x0300_7FF8) as u32;
        if f & mask != 0 {
            self.write16(0x0300_7FF8, (f & !mask) as u16);
            self.swi_wait = false;
        } else {
            self.halted = true;
            self.r[15] = pc; // run the SWI again after the next interrupt
        }
    }

    fn div(&mut self, num: i32, den: i32) {
        if den == 0 {
            self.r[0] = if num < 0 { -1i32 as u32 } else { 1 };
            self.r[1] = num as u32;
            self.r[3] = 1;
            return;
        }
        let q = num.wrapping_div(den);
        self.r[0] = q as u32;
        self.r[1] = num.wrapping_rem(den) as u32;
        self.r[3] = q.unsigned_abs();
    }

    fn arctan(i: i32) -> i32 {
        let a = -((i * i) >> 14);
        let mut b = ((0xA9 * a) >> 14) + 0x390;
        for k in [0x91C, 0xFB6, 0x16AA, 0x2081, 0x3651, 0xA2F9] {
            b = ((b * a) >> 14) + k;
        }
        (i * b) >> 16
    }

    fn register_ram_reset(&mut self, f: u32) {
        if f & 1 != 0 { self.ewram.iter_mut().for_each(|b| *b = 0); }
        if f & 2 != 0 { self.iwram[..0x7E00].iter_mut().for_each(|b| *b = 0); }
        if f & 4 != 0 { self.pal.iter_mut().for_each(|b| *b = 0); }
        if f & 8 != 0 { self.vram.iter_mut().for_each(|b| *b = 0); }
        if f & 16 != 0 { self.oam.iter_mut().for_each(|b| *b = 0); }
    }

    fn cpu_set(&mut self, fast: bool) {
        let (src, dst, ctl) = (self.r[0], self.r[1], self.r[2]);
        let mut count = ctl & 0x1F_FFFF;
        let fill = ctl & (1 << 24) != 0;
        let wide = fast || ctl & (1 << 26) != 0;
        if fast { count = (count + 7) & !7; }
        if wide {
            let (src, dst) = (src & !3, dst & !3);
            let first = self.read32(src);
            for i in 0..count {
                let v = if fill { first } else { self.read32(src.wrapping_add(i * 4)) };
                self.write32(dst.wrapping_add(i * 4), v);
            }
        } else {
            let (src, dst) = (src & !1, dst & !1);
            let first = self.read16(src);
            for i in 0..count {
                let v = if fill { first } else { self.read16(src.wrapping_add(i * 2)) };
                self.write16(dst.wrapping_add(i * 2), v);
            }
        }
        self.wait += count;
    }

    fn rot_scale(&self, sx: i32, sy: i32, angle: u16) -> [i32; 4] {
        let t = (angle >> 8) as f64 * 2.0 * PI / 256.0;
        let (s, c) = t.sin_cos();
        let f = |v: f64| (v * 256.0).round() as i32;
        let (cs, sn) = (f(c), f(s));
        [(sx * cs) >> 8, -((sx * sn) >> 8), (sy * sn) >> 8, (sy * cs) >> 8]
    }

    fn bg_affine_set(&mut self) {
        let (mut s, mut d) = (self.r[0], self.r[1]);
        for _ in 0..self.r[2] {
            let ox = self.read32(s) as i32;
            let oy = self.read32(s + 4) as i32;
            let cx = self.read16(s + 8) as i16 as i32;
            let cy = self.read16(s + 10) as i16 as i32;
            let sx = self.read16(s + 12) as i16 as i32;
            let sy = self.read16(s + 14) as i16 as i32;
            let angle = self.read16(s + 16);
            let [pa, pb, pc, pd] = self.rot_scale(sx, sy, angle);
            self.write16(d, pa as u16);
            self.write16(d + 2, pb as u16);
            self.write16(d + 4, pc as u16);
            self.write16(d + 6, pd as u16);
            self.write32(d + 8, (ox - (pa * cx + pb * cy)) as u32);
            self.write32(d + 12, (oy - (pc * cx + pd * cy)) as u32);
            s += 20;
            d += 16;
        }
    }

    fn obj_affine_set(&mut self) {
        let (mut s, mut d, stride) = (self.r[0], self.r[1], self.r[3]);
        for _ in 0..self.r[2] {
            let sx = self.read16(s) as i16 as i32;
            let sy = self.read16(s + 2) as i16 as i32;
            let angle = self.read16(s + 4);
            let m = self.rot_scale(sx, sy, angle);
            for (k, v) in m.iter().enumerate() {
                self.write16(d.wrapping_add(stride * k as u32), *v as u16);
            }
            s += 8;
            d = d.wrapping_add(stride * 4);
        }
    }

    fn bit_unpack(&mut self) {
        let (src, mut dst, info) = (self.r[0], self.r[1], self.r[2]);
        let len = self.read16(info) as u32;
        let sw = self.read8(info + 2) as u32;
        let dw = self.read8(info + 3) as u32;
        let raw = self.read32(info + 4);
        let (off, zero) = (raw & 0x7FFF_FFFF, raw & 0x8000_0000 != 0);
        if sw == 0 || dw == 0 || sw > 8 || dw > 32 { return; }
        let mut acc: u64 = 0;
        let mut bits = 0;
        for i in 0..len {
            let byte = self.read8(src + i) as u32;
            let mut j = 0;
            while j < 8 {
                let v = (byte >> j) & ((1 << sw) - 1);
                let mut o = v;
                if v != 0 || zero { o = o.wrapping_add(off); }
                let mask = if dw == 32 { u32::MAX } else { (1u32 << dw) - 1 };
                acc |= ((o & mask) as u64) << bits;
                bits += dw;
                if bits >= 32 {
                    self.write32(dst, acc as u32);
                    dst += 4;
                    acc >>= 32;
                    bits -= 32;
                }
                j += sw;
            }
        }
    }

    fn emit(&mut self, dst: u32, data: &[u8], vram: bool) {
        if vram {
            for (i, ch) in data.chunks(2).enumerate() {
                let v = ch[0] as u16 | (*ch.get(1).unwrap_or(&0) as u16) << 8;
                self.write16(dst + i as u32 * 2, v);
            }
        } else {
            for (i, &b) in data.iter().enumerate() {
                self.write8(dst + i as u32, b);
            }
        }
        self.wait += data.len() as u32;
    }

    fn lz77(&mut self, vram: bool) {
        let mut src = self.r[0];
        let hdr = self.read32(src);
        src += 4;
        let size = ((hdr >> 8) as usize).min(0x40000);
        let mut out: Vec<u8> = Vec::with_capacity(size);
        while out.len() < size {
            let flags = self.read8(src);
            src += 1;
            for bit in (0..8).rev() {
                if out.len() >= size { break; }
                if flags & (1 << bit) == 0 {
                    out.push(self.read8(src));
                    src += 1;
                } else {
                    let b1 = self.read8(src) as usize;
                    let b2 = self.read8(src + 1) as usize;
                    src += 2;
                    let len = (b1 >> 4) + 3;
                    let disp = (((b1 & 0xF) << 8) | b2) + 1;
                    for _ in 0..len {
                        let v = if disp <= out.len() { out[out.len() - disp] } else { 0 };
                        out.push(v);
                    }
                }
            }
        }
        out.truncate(size);
        self.emit(self.r[1], &out, vram);
    }

    fn rl(&mut self, vram: bool) {
        let mut src = self.r[0];
        let hdr = self.read32(src);
        src += 4;
        let size = ((hdr >> 8) as usize).min(0x40000);
        let mut out: Vec<u8> = Vec::with_capacity(size);
        while out.len() < size {
            let f = self.read8(src);
            src += 1;
            if f & 0x80 != 0 {
                let b = self.read8(src);
                src += 1;
                for _ in 0..(f & 0x7F) as usize + 3 { out.push(b); }
            } else {
                for _ in 0..(f & 0x7F) as usize + 1 {
                    out.push(self.read8(src));
                    src += 1;
                }
            }
        }
        out.truncate(size);
        self.emit(self.r[1], &out, vram);
    }

    fn huffman(&mut self) {
        let src = self.r[0];
        let mut dst = self.r[1];
        let hdr = self.read32(src);
        let bits = hdr & 0xF;
        let size = (hdr >> 8).min(0x40000);
        let tree_size = self.read8(src + 4) as u32;
        let root = src + 5;
        let mut stream = src + 4 + (tree_size + 1) * 2;
        let mut out_word: u32 = 0;
        let mut out_bits = 0;
        let mut written = 0;
        let mut cur = root;
        let mut node = self.read8(cur);
        'outer: while written < size {
            let word = self.read32(stream);
            stream += 4;
            for i in (0..32).rev() {
                let bit = (word >> i) & 1;
                let next = (cur & !1) + ((node & 0x3F) as u32) * 2 + 2;
                let (child, leaf) = if bit == 0 { (next, node & 0x80 != 0) } else { (next + 1, node & 0x40 != 0) };
                if leaf {
                    let v = self.read8(child) as u32;
                    out_word |= (v & ((1 << bits) - 1)) << out_bits;
                    out_bits += bits;
                    if out_bits >= 32 {
                        self.write32(dst, out_word);
                        dst += 4;
                        written += 4;
                        out_word = 0;
                        out_bits = 0;
                        if written >= size { break 'outer; }
                    }
                    cur = root;
                    node = self.read8(root);
                } else {
                    cur = child;
                    node = self.read8(child);
                }
            }
        }
    }

    fn diff(&mut self, sixteen: bool, vram: bool) {
        let src = self.r[0];
        let hdr = self.read32(src);
        let size = (hdr >> 8).min(0x40000);
        if sixteen {
            let mut acc: u16 = 0;
            let mut i = 0;
            while i < size {
                acc = acc.wrapping_add(self.read16(src + 4 + i));
                self.write16(self.r[1] + i, acc);
                i += 2;
            }
        } else {
            let mut out = Vec::with_capacity(size as usize);
            let mut acc: u8 = 0;
            for i in 0..size {
                acc = acc.wrapping_add(self.read8(src + 4 + i));
                out.push(acc);
            }
            self.emit(self.r[1], &out, vram);
        }
    }
}
