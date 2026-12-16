//! VIP, the Virtual Boy's picture processor. Each game frame it draws up to 32 "worlds"
//! (background maps, H-bias and affine planes, sprite groups) into a pair of framebuffers in
//! video memory, one per eye; the display then scans the other pair out to the LEDs.

pub const W: usize = 384;
pub const H: usize = 224;

// interrupt bits
pub const SCANERR: u16 = 1 << 0;
pub const LFBEND: u16 = 1 << 1;
pub const RFBEND: u16 = 1 << 2;
pub const GAMESTART: u16 = 1 << 3;
pub const FRAMESTART: u16 = 1 << 4;
pub const SBHIT: u16 = 1 << 13;
pub const XPEND: u16 = 1 << 14;

pub struct Vip {
    pub mem: Vec<u8>, // 0x00000-0x3FFFF: framebuffers, characters, maps, worlds, objects
    pub intpnd: u16,
    pub intenb: u16,
    dpctrl: u16,
    xpctrl: u16,
    brt: [u16; 3],
    rest: u16,
    frmcyc: u16,
    spt: [u16; 4],
    gplt: [u16; 4],
    jplt: [u16; 4],
    bkcol: u16,
    pub frame_count: u16,
    pub draw_buf: usize,
    pub drawing: bool,
    pub displaying: u8, // DPSTTS busy bits
    pub fb: Vec<u8>,
    pub anaglyph: bool,
}

fn rd16(m: &[u8], a: usize) -> u16 { u16::from_le_bytes([m[a & 0x3FFFF], m[(a + 1) & 0x3FFFF]]) }

impl Vip {
    pub fn new() -> Self {
        Vip {
            mem: vec![0; 0x40000], intpnd: 0, intenb: 0, dpctrl: 0, xpctrl: 0, brt: [0; 3], rest: 0, frmcyc: 0,
            spt: [0; 4], gplt: [0; 4], jplt: [0; 4], bkcol: 0, frame_count: 0, draw_buf: 0, drawing: false,
            displaying: 0, fb: vec![0; W * H * 4], anaglyph: false,
        }
    }

    /// Address inside the VIP's 512 KB window -> index into `mem` (character mirror included).
    fn map(a: u32) -> Option<usize> {
        let a = (a & 0x7FFFF) as usize;
        if a < 0x40000 { return Some(a); }
        if a >= 0x78000 {
            // characters 0-2047 in a row: four 8 KB slices of the framebuffer gaps
            let o = a - 0x78000;
            return Some(0x06000 + (o / 0x2000) * 0x8000 + (o & 0x1FFF));
        }
        None
    }

    pub fn read8(&mut self, a: u32) -> u8 {
        match Self::map(a) {
            Some(i) => self.mem[i],
            None => { let v = self.reg_read(a & !1); if a & 1 == 0 { v as u8 } else { (v >> 8) as u8 } }
        }
    }
    pub fn read16(&mut self, a: u32) -> u16 {
        match Self::map(a) { Some(i) => rd16(&self.mem, i), None => self.reg_read(a) }
    }
    pub fn write8(&mut self, a: u32, v: u8) {
        if let Some(i) = Self::map(a) { self.mem[i] = v; }
    }
    pub fn write16(&mut self, a: u32, v: u16) {
        match Self::map(a) {
            Some(i) => { let b = v.to_le_bytes(); self.mem[i] = b[0]; self.mem[(i + 1) & 0x3FFFF] = b[1]; }
            None => self.reg_write(a, v),
        }
    }

    fn dpstts(&self) -> u16 {
        let on = self.dpctrl & 2 != 0;
        (on as u16) << 1 | (self.displaying as u16) << 2 | 1 << 6 | (self.dpctrl & 0x0700)
    }
    fn xpstts(&self) -> u16 {
        let on = self.xpctrl & 2 != 0;
        let busy = if self.drawing { 1 << (2 + self.draw_buf) } else { 0 };
        (on as u16) << 1 | busy
    }

    fn reg_read(&mut self, a: u32) -> u16 {
        match a & 0x7E {
            0x00 => self.intpnd,
            0x02 => self.intenb,
            0x20 => self.dpstts(),
            0x22 => self.dpctrl,
            0x24 => self.brt[0],
            0x26 => self.brt[1],
            0x28 => self.brt[2],
            0x2A => self.rest,
            0x2E => self.frmcyc,
            0x30 => 0,
            0x40 => self.xpstts(),
            0x42 => self.xpctrl,
            0x44 => 2,
            0x48..=0x4E => self.spt[((a & 0x7E) as usize - 0x48) / 2],
            0x60..=0x66 => self.gplt[((a & 0x7E) as usize - 0x60) / 2],
            0x68..=0x6E => self.jplt[((a & 0x7E) as usize - 0x68) / 2],
            0x70 => self.bkcol,
            _ => 0,
        }
    }

    fn reg_write(&mut self, a: u32, v: u16) {
        match a & 0x7E {
            0x02 => self.intenb = v & 0xE01F,
            0x04 => self.intpnd &= !v,
            0x22 => {
                if v & 1 != 0 { self.intpnd &= !(SCANERR | LFBEND | RFBEND | GAMESTART | FRAMESTART); self.intenb &= !(SCANERR | LFBEND | RFBEND | GAMESTART | FRAMESTART); }
                self.dpctrl = v & 0x0702;
            }
            0x24 => self.brt[0] = v & 0xFF,
            0x26 => self.brt[1] = v & 0xFF,
            0x28 => self.brt[2] = v & 0xFF,
            0x2A => self.rest = v & 0xFF,
            0x2E => self.frmcyc = v & 0xF,
            0x42 => {
                if v & 1 != 0 { self.intpnd &= !(XPEND | SBHIT); self.intenb &= !(XPEND | SBHIT); self.drawing = false; }
                self.xpctrl = v & 0x1F02;
            }
            0x48..=0x4E => self.spt[((a & 0x7E) as usize - 0x48) / 2] = v & 0x3FF,
            0x60..=0x66 => self.gplt[((a & 0x7E) as usize - 0x60) / 2] = v & 0xFC,
            0x68..=0x6E => self.jplt[((a & 0x7E) as usize - 0x68) / 2] = v & 0xFC,
            0x70 => self.bkcol = v & 3,
            _ => {}
        }
    }

    pub fn dbg(&self) -> String { format!("dpctrl={:04X} xpctrl={:04X} frmcyc={} brt={:?} draw_buf={} spt={:?}", self.dpctrl, self.xpctrl, self.frmcyc, self.brt, self.draw_buf, self.spt) }
    pub fn display_on(&self) -> bool { self.dpctrl & 2 != 0 }
    pub fn draw_on(&self) -> bool { self.xpctrl & 2 != 0 }
    pub fn game_frame_len(&self) -> u16 { self.frmcyc + 1 }

    // ------------------------------------------------------------------ drawing
    fn put(&mut self, eye: usize, x: i32, y: i32, c: u8) {
        if !(0..W as i32).contains(&x) || !(0..H as i32).contains(&y) { return; }
        let base = eye * 0x10000 + self.draw_buf * 0x8000;
        let i = base + x as usize * 64 + y as usize / 4;
        let sh = (y as usize & 3) * 2;
        self.mem[i] = (self.mem[i] & !(3 << sh)) | (c << sh);
    }

    /// 2-bit pixel of a character (0 = transparent).
    fn chr_px(&self, ch: usize, x: usize, y: usize) -> u8 {
        let ch = ch & 0x7FF;
        let a = 0x06000 + (ch / 512) * 0x8000 + (ch & 511) * 16 + y * 2;
        let row = rd16(&self.mem, a);
        ((row >> (x * 2)) & 3) as u8
    }

    /// Pixel of a map cell (palette applied), or None when transparent.
    fn cell_px(&self, cell: u16, x: usize, y: usize, obj: bool) -> Option<u8> {
        let x = if cell & 0x2000 != 0 { 7 - x } else { x };
        let y = if cell & 0x1000 != 0 { 7 - y } else { y };
        let c = self.chr_px((cell & 0x7FF) as usize, x, y);
        if c == 0 { return None; }
        let pal = if obj { self.jplt[(cell >> 14) as usize] } else { self.gplt[(cell >> 14) as usize] };
        Some(((pal >> (c * 2)) & 3) as u8)
    }

    /// Draw all worlds into the current drawing buffers (both eyes).
    pub fn draw_frame(&mut self) {
        // clear to the background colour
        let fill = self.bkcol as u8 * 0x55;
        for eye in 0..2 {
            let base = eye * 0x10000 + self.draw_buf * 0x8000;
            for x in 0..W { for b in 0..56 { self.mem[base + x * 64 + b] = fill; } }
        }
        let mut obj_group: i32 = 3;
        for w in (0..32).rev() {
            let wa = 0x3D800 + w * 32;
            let hd = rd16(&self.mem, wa);
            if hd & 0x40 != 0 { break; }
            let (lon, ron) = (hd & 0x8000 != 0, hd & 0x4000 != 0);
            let mode = (hd >> 12) & 3;
            if mode == 3 {
                if obj_group >= 0 { self.draw_objects(obj_group as usize); }
                obj_group -= 1;
                continue;
            }
            if !lon && !ron { continue; }
            for eye in 0..2 {
                if (eye == 0 && lon) || (eye == 1 && ron) { self.draw_world(wa, hd, eye); }
            }
        }
    }

    fn draw_world(&mut self, wa: usize, hd: u16, eye: usize) {
        let s = |v: u16, bits: u32| -> i32 { ((v as i32) << (32 - bits)) >> (32 - bits) };
        let gx = s(rd16(&self.mem, wa + 2), 10);
        let gp = s(rd16(&self.mem, wa + 4), 10);
        let gy = rd16(&self.mem, wa + 6) as i16 as i32;
        let mx = s(rd16(&self.mem, wa + 8), 13);
        let mp = s(rd16(&self.mem, wa + 10), 15);
        let my = s(rd16(&self.mem, wa + 12), 13);
        let w = (rd16(&self.mem, wa + 14) & 0x1FFF) as i32 + 1;
        let mut h = (rd16(&self.mem, wa + 16)) as i32 + 1;
        let param = (rd16(&self.mem, wa + 18) as usize) * 2 + 0x20000;
        let over_cell = rd16(&self.mem, wa + 20) as usize;
        let mode = (hd >> 12) & 3;
        if mode != 2 && h < 8 { h = 8; }
        let scx = (hd >> 10) & 3;
        let scy = (hd >> 8) & 3;
        let over = hd & 0x80 != 0;
        let base_seg = (hd & 0x0F) as usize;
        let map_w = 512i32 << scx;
        let map_h = 512i32 << scy;
        let left = eye == 0;
        let x0 = if left { gx - gp } else { gx + gp };
        let bgx0 = if left { mx - mp } else { mx + mp };

        let cell_at = |vip: &Vip, px: i32, py: i32| -> Option<u8> {
            let (cell, ix, iy);
            if over && (px < 0 || py < 0 || px >= map_w || py >= map_h) {
                cell = rd16(&vip.mem, 0x20000 + over_cell * 2);
                ix = (px & 7) as usize;
                iy = (py & 7) as usize;
            } else {
                let px = px & (map_w - 1);
                let py = py & (map_h - 1);
                let (cx, cy) = ((px >> 3) as usize, (py >> 3) as usize);
                let seg = base_seg + (cy / 64) * (1 << scx) + cx / 64;
                cell = rd16(&vip.mem, 0x20000 + seg * 0x2000 + ((cy & 63) * 64 + (cx & 63)) * 2);
                ix = (px & 7) as usize;
                iy = (py & 7) as usize;
            }
            vip.cell_px(cell, ix, iy, false)
        };

        for row in 0..h {
            let sy = gy + row;
            if !(0..H as i32).contains(&sy) { continue; }
            match mode {
                2 => {
                    let pa = param + row as usize * 16;
                    let amx = rd16(&self.mem, pa) as i16 as i32;       // 13.3
                    let amp = rd16(&self.mem, pa + 2) as i16 as i32;
                    let amy = rd16(&self.mem, pa + 4) as i16 as i32;   // 13.3
                    let dx = rd16(&self.mem, pa + 6) as i16 as i32;    // 7.9
                    let dy = rd16(&self.mem, pa + 8) as i16 as i32;
                    let shift = if left { if amp < 0 { -amp } else { 0 } } else if amp > 0 { amp } else { 0 };
                    for col in 0..w {
                        let i = col + shift;
                        let px = ((amx << 6) + dx * i) >> 9;
                        let py = ((amy << 6) + dy * i) >> 9;
                        if let Some(c) = cell_at(self, px, py) { self.put(eye, x0 + col, sy, c); }
                    }
                }
                _ => {
                    let mut bx = bgx0;
                    if mode == 1 {
                        let pa = param + row as usize * 4;
                        let off = rd16(&self.mem, pa + if left { 0 } else { 2 });
                        bx += s(off, 13);
                    }
                    let py = my + row;
                    for col in 0..w {
                        if let Some(c) = cell_at(self, bx + col, py) { self.put(eye, x0 + col, sy, c); }
                    }
                }
            }
        }
    }

    fn draw_objects(&mut self, group: usize) {
        let end = self.spt[group] as usize;
        let start = if group == 0 { 0 } else { (self.spt[group - 1] as usize + 1) & 0x3FF };
        let mut i = end;
        loop {
            let oa = 0x3E000 + i * 8;
            let jx = ((rd16(&self.mem, oa) as i32) << 22) >> 22;
            let jp_raw = rd16(&self.mem, oa + 2);
            let jp = ((jp_raw as i32) << 22) >> 22;
            let mut jy = (rd16(&self.mem, oa + 4) & 0xFF) as i32;
            if jy >= 224 { jy -= 256; }
            let cell = rd16(&self.mem, oa + 6);
            for eye in 0..2 {
                let on = if eye == 0 { jp_raw & 0x8000 != 0 } else { jp_raw & 0x4000 != 0 };
                if !on { continue; }
                let x0 = if eye == 0 { jx - jp } else { jx + jp };
                for y in 0..8 {
                    for x in 0..8 {
                        if let Some(c) = self.cell_px(cell, x, y, true) { self.put(eye, x0 + x as i32, jy + y as i32, c); }
                    }
                }
            }
            if i == start { break; }
            i = (i + 1023) & 0x3FF;
        }
    }

    /// Turn the buffer being shown into RGBA (red LEDs; both eyes in red/cyan when anaglyph).
    pub fn output(&mut self) {
        let shown = self.draw_buf ^ 1;
        let lv = |b: &[u16; 3], c: u8| -> u32 {
            let v = match c { 0 => 0, 1 => b[0] as u32, 2 => b[1] as u32, _ => (b[0] + b[1] + b[2]) as u32 };
            (v * 2).min(255)
        };
        let on = self.display_on();
        for y in 0..H {
            for x in 0..W {
                let px = |eye: usize| -> u8 {
                    let i = eye * 0x10000 + shown * 0x8000 + x * 64 + y / 4;
                    (self.mem[i] >> ((y & 3) * 2)) & 3
                };
                let o = (y * W + x) * 4;
                let l = if on { lv(&self.brt, px(0)) } else { 0 };
                if self.anaglyph {
                    let r = if on { lv(&self.brt, px(1)) } else { 0 };
                    self.fb[o] = l as u8;
                    self.fb[o + 1] = (r * 2 / 3) as u8;
                    self.fb[o + 2] = r as u8;
                } else {
                    self.fb[o] = l as u8;
                    self.fb[o + 1] = 0;
                    self.fb[o + 2] = 0;
                }
                self.fb[o + 3] = 255;
            }
        }
    }
}
