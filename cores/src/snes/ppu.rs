//! SNES picture processing unit, drawn one scanline at a time.

pub struct Ppu {
    pub fb: Vec<u8>,
    pub render: bool,
    pub open_bus: u8,
    vram: Vec<u16>,
    cgram: [u16; 256],
    oam: [u8; 544],
    // $2100-$2133
    inidisp: u8,
    obsel: u8,
    oam_addr: u16,
    oam_reload: u16,
    oam_prio: bool,
    oam_latch: u8,
    bgmode: u8,
    mosaic: u8,
    bgsc: [u8; 4],
    nba: [u8; 2],
    hofs: [u16; 4],
    vofs: [u16; 4],
    scroll_prev: u8,
    scroll_prev2: u8,
    vmain: u8,
    vaddr: u16,
    vlatch: u16,
    m7sel: u8,
    m7: [i16; 4],
    m7x: i16,
    m7y: i16,
    m7hofs: i16,
    m7vofs: i16,
    m7prev: u8,
    cgadd: u8,
    cg_latch: u8,
    cg_high: bool,
    wsel: [u8; 3],
    wh: [u8; 4],
    wlog: u16,
    tm: u8,
    ts: u8,
    tmw: u8,
    tsw: u8,
    cgwsel: u8,
    cgadsub: u8,
    fixed: u16,
    setini: u8,
    // counters
    hcount: u16,
    vcount: u16,
    h_hi: bool,
    v_hi: bool,
    latched: bool,
    range_over: bool,
    time_over: bool,
    mosaic_start: usize,
}

// layer numbers used while drawing
const BG1: usize = 0;
const OBJ: usize = 4;
const BACK: usize = 5;

#[derive(Clone, Copy)]
struct Px {
    color: u16,
    layer: u8,  // 0-3 BG, 4 OBJ, 5 backdrop
    depth: u8,  // drawing order: higher wins
    math: bool, // colour math may apply (OBJ palettes 4-7 only)
}

const NONE: Px = Px { color: 0, layer: 255, depth: 0, math: false };

impl Ppu {
    pub fn new() -> Self {
        Ppu {
            fb: vec![0; 256 * 224 * 4], render: true, open_bus: 0,
            vram: vec![0; 0x8000], cgram: [0; 256], oam: [0; 544],
            inidisp: 0x80, obsel: 0, oam_addr: 0, oam_reload: 0, oam_prio: false, oam_latch: 0,
            bgmode: 0, mosaic: 0, bgsc: [0; 4], nba: [0; 2], hofs: [0; 4], vofs: [0; 4],
            scroll_prev: 0, scroll_prev2: 0, vmain: 0, vaddr: 0, vlatch: 0,
            m7sel: 0, m7: [0; 4], m7x: 0, m7y: 0, m7hofs: 0, m7vofs: 0, m7prev: 0,
            cgadd: 0, cg_latch: 0, cg_high: false, wsel: [0; 3], wh: [0; 4], wlog: 0,
            tm: 0, ts: 0, tmw: 0, tsw: 0, cgwsel: 0, cgadsub: 0, fixed: 0, setini: 0,
            hcount: 0, vcount: 0, h_hi: false, v_hi: false, latched: false, range_over: false, time_over: false,
            mosaic_start: 1,
        }
    }

    pub fn debug(&self) -> String {
        format!(
            "inidisp={:02X} mode={:02X} tm={:02X} ts={:02X} obsel={:02X} sc={:02X?} nba={:02X?} hofs={:?} vofs={:?} cgwsel={:02X} cgadsub={:02X} fixed={:04X} cg0={:04X} cg1={:04X} w={:02X?}/{:02X?} tmw={:02X}",
            self.inidisp, self.bgmode, self.tm, self.ts, self.obsel, self.bgsc, self.nba, self.hofs, self.vofs,
            self.cgwsel, self.cgadsub, self.fixed, self.cgram[0], self.cgram[1], self.wsel, self.wh, self.tmw
        )
    }

    pub fn frame_start(&mut self) {
        self.range_over = false;
        self.time_over = false;
        self.mosaic_start = 1;
    }

    pub fn vblank_start(&mut self) {
        if self.inidisp & 0x80 == 0 { self.oam_addr = self.oam_reload << 1; }
    }

    pub fn latch_counters(&mut self, hpos: u32, vpos: u32) {
        self.hcount = (hpos / 4) as u16;
        self.vcount = vpos as u16;
        self.latched = true;
    }

    fn vram_step(&self) -> u16 { match self.vmain & 3 { 0 => 1, 1 => 32, _ => 128 } }
    fn vram_remap(&self) -> u16 {
        let a = self.vaddr;
        match (self.vmain >> 2) & 3 {
            0 => a,
            1 => (a & 0xFF00) | ((a & 0x001F) << 3) | ((a >> 5) & 7),
            2 => (a & 0xFE00) | ((a & 0x003F) << 3) | ((a >> 6) & 7),
            _ => (a & 0xFC00) | ((a & 0x007F) << 3) | ((a >> 7) & 7),
        }
    }

    pub fn write(&mut self, reg: u8, v: u8, _vpos: u32) {
        match reg {
            0x00 => self.inidisp = v,
            0x01 => self.obsel = v,
            0x02 => { self.oam_reload = (self.oam_reload & 0x100) | v as u16; self.oam_addr = self.oam_reload << 1; }
            0x03 => {
                self.oam_reload = (self.oam_reload & 0xFF) | ((v as u16 & 1) << 8);
                self.oam_prio = v & 0x80 != 0;
                self.oam_addr = self.oam_reload << 1;
            }
            0x04 => {
                let a = self.oam_addr as usize & 0x3FF;
                if a >= 512 {
                    self.oam[512 + (a & 31)] = v;
                } else if a & 1 == 0 {
                    self.oam_latch = v;
                } else {
                    self.oam[a - 1] = self.oam_latch;
                    self.oam[a] = v;
                }
                self.oam_addr = (self.oam_addr + 1) & 0x3FF;
            }
            0x05 => self.bgmode = v,
            0x06 => self.mosaic = v,
            0x07..=0x0A => self.bgsc[(reg - 7) as usize] = v,
            0x0B => self.nba[0] = v,
            0x0C => self.nba[1] = v,
            0x0D..=0x14 => {
                let i = ((reg - 0x0D) / 2) as usize;
                if reg & 1 == 1 {
                    self.hofs[i] = ((v as u16) << 8 | (self.scroll_prev as u16 & !7) | (self.scroll_prev2 as u16 & 7)) & 0x3FF;
                    self.scroll_prev2 = v;
                } else {
                    self.vofs[i] = ((v as u16) << 8 | self.scroll_prev as u16) & 0x3FF;
                }
                self.scroll_prev = v;
                if reg == 0x0D { self.m7hofs = sign13((v as u16) << 8 | self.m7prev as u16); self.m7prev = v; }
                if reg == 0x0E { self.m7vofs = sign13((v as u16) << 8 | self.m7prev as u16); self.m7prev = v; }
            }
            0x15 => self.vmain = v,
            0x16 => { self.vaddr = (self.vaddr & 0xFF00) | v as u16; self.vlatch = self.vram[(self.vram_remap() & 0x7FFF) as usize]; }
            0x17 => { self.vaddr = (self.vaddr & 0x00FF) | (v as u16) << 8; self.vlatch = self.vram[(self.vram_remap() & 0x7FFF) as usize]; }
            0x18 => {
                let a = (self.vram_remap() & 0x7FFF) as usize;
                self.vram[a] = (self.vram[a] & 0xFF00) | v as u16;
                if self.vmain & 0x80 == 0 { self.vaddr = self.vaddr.wrapping_add(self.vram_step()); }
            }
            0x19 => {
                let a = (self.vram_remap() & 0x7FFF) as usize;
                self.vram[a] = (self.vram[a] & 0x00FF) | (v as u16) << 8;
                if self.vmain & 0x80 != 0 { self.vaddr = self.vaddr.wrapping_add(self.vram_step()); }
            }
            0x1A => self.m7sel = v,
            0x1B..=0x1E => { self.m7[(reg - 0x1B) as usize] = ((v as u16) << 8 | self.m7prev as u16) as i16; self.m7prev = v; }
            0x1F => { self.m7x = sign13((v as u16) << 8 | self.m7prev as u16); self.m7prev = v; }
            0x20 => { self.m7y = sign13((v as u16) << 8 | self.m7prev as u16); self.m7prev = v; }
            0x21 => { self.cgadd = v; self.cg_high = false; }
            0x22 => {
                if !self.cg_high { self.cg_latch = v; } else {
                    self.cgram[self.cgadd as usize] = (self.cg_latch as u16 | (v as u16) << 8) & 0x7FFF;
                    self.cgadd = self.cgadd.wrapping_add(1);
                }
                self.cg_high = !self.cg_high;
            }
            0x23 => self.wsel[0] = v,
            0x24 => self.wsel[1] = v,
            0x25 => self.wsel[2] = v,
            0x26..=0x29 => self.wh[(reg - 0x26) as usize] = v,
            0x2A => self.wlog = (self.wlog & 0xFF00) | v as u16,
            0x2B => self.wlog = (self.wlog & 0x00FF) | (v as u16) << 8,
            0x2C => self.tm = v,
            0x2D => self.ts = v,
            0x2E => self.tmw = v,
            0x2F => self.tsw = v,
            0x30 => self.cgwsel = v,
            0x31 => self.cgadsub = v,
            0x32 => {
                let i = v as u16 & 31;
                if v & 0x20 != 0 { self.fixed = (self.fixed & !0x001F) | i; }
                if v & 0x40 != 0 { self.fixed = (self.fixed & !0x03E0) | i << 5; }
                if v & 0x80 != 0 { self.fixed = (self.fixed & !0x7C00) | i << 10; }
            }
            0x33 => self.setini = v,
            _ => {}
        }
    }

    pub fn read(&mut self, reg: u8, hpos: u32, vpos: u32) -> u8 {
        let v = match reg {
            0x34..=0x36 => {
                let r = self.m7[0] as i32 * ((self.m7[1] as u16 >> 8) as i8 as i32);
                (r >> ((reg - 0x34) * 8)) as u8
            }
            0x37 => { self.latch_counters(hpos, vpos); self.open_bus }
            0x38 => {
                let a = self.oam_addr as usize & 0x3FF;
                let v = if a >= 512 { self.oam[512 + (a & 31)] } else { self.oam[a] };
                self.oam_addr = (self.oam_addr + 1) & 0x3FF;
                v
            }
            0x39 => {
                let v = self.vlatch as u8;
                if self.vmain & 0x80 == 0 {
                    self.vlatch = self.vram[(self.vram_remap() & 0x7FFF) as usize];
                    self.vaddr = self.vaddr.wrapping_add(self.vram_step());
                }
                v
            }
            0x3A => {
                let v = (self.vlatch >> 8) as u8;
                if self.vmain & 0x80 != 0 {
                    self.vlatch = self.vram[(self.vram_remap() & 0x7FFF) as usize];
                    self.vaddr = self.vaddr.wrapping_add(self.vram_step());
                }
                v
            }
            0x3B => {
                let c = self.cgram[self.cgadd as usize];
                let v = if !self.cg_high { c as u8 } else { self.cgadd = self.cgadd.wrapping_add(1); (c >> 8) as u8 | (self.open_bus & 0x80) };
                self.cg_high = !self.cg_high;
                v
            }
            0x3C => { let v = if self.h_hi { (self.hcount >> 8) as u8 & 1 } else { self.hcount as u8 }; self.h_hi = !self.h_hi; v }
            0x3D => { let v = if self.v_hi { (self.vcount >> 8) as u8 & 1 } else { self.vcount as u8 }; self.v_hi = !self.v_hi; v }
            0x3E => (self.time_over as u8) << 7 | (self.range_over as u8) << 6 | 0x01,
            0x3F => {
                let v = (self.latched as u8) << 6 | 0x03;
                self.latched = false;
                self.h_hi = false;
                self.v_hi = false;
                v
            }
            _ => self.open_bus,
        };
        self.open_bus = v;
        v
    }

    // ------------------------------------------------------------------ drawing
    fn window_mask(&self, layer: usize) -> [bool; 256] {
        // layer: 0-3 BG, 4 OBJ, 5 colour window
        let sel = (self.wsel[layer / 2] >> ((layer & 1) * 4)) & 0x0F;
        let mut out = [false; 256];
        let w1_on = sel & 0x02 != 0;
        let w2_on = sel & 0x08 != 0;
        if !w1_on && !w2_on { return out; }
        let logic = (self.wlog >> (layer * 2)) & 3;
        let (l1, r1, l2, r2) = (self.wh[0] as usize, self.wh[1] as usize, self.wh[2] as usize, self.wh[3] as usize);
        for x in 0..256 {
            let in1 = (x >= l1 && x <= r1) != (sel & 0x01 != 0);
            let in2 = (x >= l2 && x <= r2) != (sel & 0x04 != 0);
            out[x] = match (w1_on, w2_on) {
                (true, false) => in1,
                (false, true) => in2,
                _ => match logic { 0 => in1 || in2, 1 => in1 && in2, 2 => in1 != in2, _ => in1 == in2 },
            };
        }
        out
    }

    fn bpp(&self, bg: usize) -> u8 {
        match (self.bgmode & 7, bg) {
            (0, _) => 2,
            (1, 0) | (1, 1) => 4, (1, 2) => 2,
            (2, 0) | (2, 1) => 4,
            (3, 0) => 8, (3, 1) => 4,
            (4, 0) => 8, (4, 1) => 2,
            (5, 0) => 4, (5, 1) => 2,
            (6, 0) => 4,
            _ => 0,
        }
    }

    /// Tile-based background line: colour per pixel (15-bit, bit 15 = opaque) and priority bit.
    fn bg_line(&self, bg: usize, y: usize, out: &mut [(u16, bool); 256]) {
        let bpp = self.bpp(bg);
        if bpp == 0 { return; }
        let mode = self.bgmode & 7;
        let hires = mode == 5 || mode == 6;
        let big = self.bgmode & (0x10 << bg) != 0;
        let tw = if big || hires { 16 } else { 8 };
        let th = if big { 16 } else { 8 };
        let sc = self.bgsc[bg];
        let map_base = ((sc as usize & 0xFC) << 8) & 0x7FFF;
        let (w64, h64) = (sc & 1 != 0, sc & 2 != 0);
        let chr_base = (((self.nba[bg / 2] >> ((bg & 1) * 4)) as usize & 0x0F) << 12) & 0x7FFF;
        let mos = if self.mosaic & (1 << bg) != 0 { (self.mosaic >> 4) as usize + 1 } else { 1 };
        let line = if mos > 1 { y - (y.saturating_sub(self.mosaic_start)) % mos } else { y };
        let pal_base = if mode == 0 { bg * 32 } else { 0 };
        let opt = matches!(mode, 2 | 4 | 6) && bg < 2;
        let direct = self.cgwsel & 1 != 0 && bpp == 8;

        let fetch = |hofs: usize, vofs: usize, sx: usize| -> (u16, bool) {
            let px = hofs + sx;
            let py = vofs + line;
            let tx = (px / tw) & if w64 { 63 } else { 31 };
            let ty = (py / th) & if h64 { 63 } else { 31 };
            let mut m = map_base + (ty & 31) * 32 + (tx & 31);
            if tx >= 32 { m += 0x400; }
            if ty >= 32 { m += if w64 { 0x800 } else { 0x400 }; }
            let e = self.vram[m & 0x7FFF];
            let hf = e & 0x4000 != 0;
            let vf = e & 0x8000 != 0;
            let mut cx = px % tw;
            let mut cy = py % th;
            if hf { cx = tw - 1 - cx; }
            if vf { cy = th - 1 - cy; }
            let mut tile = (e & 0x3FF) as usize;
            if cx >= 8 { tile += 1; }
            if cy >= 8 { tile += 16; }
            let (cx, cy) = (cx & 7, cy & 7);
            let words = bpp as usize * 4;
            let addr = chr_base + (tile & 0x3FF) * words + cy;
            let shift = 7 - cx;
            let mut c = 0u16;
            for plane in 0..(bpp as usize / 2) {
                let w = self.vram[(addr + plane * 8) & 0x7FFF];
                c |= ((w >> shift) & 1) << (plane * 2);
                c |= ((w >> (8 + shift)) & 1) << (plane * 2 + 1);
            }
            if c == 0 { return (0, false); }
            let pal = ((e >> 10) & 7) as usize;
            let prio = e & 0x2000 != 0;
            let color = if direct {
                let r = ((c & 7) << 2) | ((pal as u16 & 1) << 1);
                let g = ((c >> 3) & 7) << 2 | (pal as u16 & 2);
                let b = ((c >> 6) & 3) << 3 | (pal as u16 & 4) << 1;
                r | g << 5 | b << 10
            } else {
                let idx = match bpp { 2 => pal_base + pal * 4 + c as usize, 4 => pal * 16 + c as usize, _ => c as usize };
                self.cgram[idx & 0xFF]
            };
            (color | 0x8000, prio)
        };

        let (hofs0, vofs0) = (self.hofs[bg] as usize, self.vofs[bg] as usize);
        for x in 0..256 {
            let sx = if mos > 1 { x - x % mos } else { x };
            let (mut hofs, mut vofs) = (hofs0, vofs0);
            if opt && sx >= 8 {
                let (h, v) = self.opt_offsets(bg, sx, hofs0, vofs0);
                hofs = h;
                vofs = v;
            }
            out[x] = if hires {
                let a = fetch(hofs * 2, vofs, sx * 2);
                let b = fetch(hofs * 2, vofs, sx * 2 + 1);
                match (a.0 & 0x8000 != 0, b.0 & 0x8000 != 0) {
                    (true, true) => (blend_half(a.0, b.0) | 0x8000, a.1 || b.1),
                    (true, false) => a,
                    _ => b,
                }
            } else {
                fetch(hofs, vofs, sx)
            };
        }
    }

    /// Offset-per-tile (modes 2, 4, 6): BG3's map holds per-column scroll values.
    fn opt_offsets(&self, bg: usize, sx: usize, hofs: usize, vofs: usize) -> (usize, usize) {
        let mode = self.bgmode & 7;
        let sc = self.bgsc[2];
        let map_base = ((sc as usize & 0xFC) << 8) & 0x7FFF;
        let col = ((sx - 8 + (self.hofs[2] as usize & !7)) >> 3) & 63;
        let row = (self.vofs[2] as usize >> 3) & 31;
        let entry = |r: usize| -> u16 {
            let mut m = map_base + (r & 31) * 32 + (col & 31);
            if col >= 32 && sc & 1 != 0 { m += 0x400; }
            self.vram[m & 0x7FFF]
        };
        let bit = if bg == 0 { 0x2000 } else { 0x4000 };
        let (mut h, mut v) = (hofs, vofs);
        if mode == 4 {
            let e = entry(row);
            if e & bit != 0 {
                if e & 0x8000 != 0 { v = (e & 0x3FF) as usize; } else { h = (e & 0x3F8) as usize | (hofs & 7); }
            }
        } else {
            let eh = entry(row);
            let ev = entry(row + 1);
            if eh & bit != 0 { h = (eh & 0x3F8) as usize | (hofs & 7); }
            if ev & bit != 0 { v = (ev & 0x3FF) as usize; }
        }
        (h, v)
    }

    /// Mode 7 line: returns colour (bit 15 = opaque) and, for EXTBG's BG2, the priority bit.
    fn m7_line(&self, y: usize, ext: bool, out: &mut [(u16, bool); 256]) {
        let clip = |v: i32| -> i32 { if v & 0x2000 != 0 { v | !0x3FF } else { v & 0x3FF } };
        let (a, b, c, d) = (self.m7[0] as i32, self.m7[1] as i32, self.m7[2] as i32, self.m7[3] as i32);
        let (cx, cy) = (self.m7x as i32, self.m7y as i32);
        let xx = clip(self.m7hofs as i32 - cx);
        let yy = clip(self.m7vofs as i32 - cy);
        let mos = if self.mosaic & 1 != 0 { (self.mosaic >> 4) as usize + 1 } else { 1 };
        let line = if mos > 1 { y - (y.saturating_sub(self.mosaic_start)) % mos } else { y };
        let ly = if self.m7sel & 2 != 0 { 255 - line as i32 } else { line as i32 };
        let x0 = ((a * xx) & !63) + ((b * ly) & !63) + ((b * yy) & !63) + (cx << 8);
        let y0 = ((c * xx) & !63) + ((d * ly) & !63) + ((d * yy) & !63) + (cy << 8);
        let direct = self.cgwsel & 1 != 0 && !ext;
        for x in 0..256 {
            let sx = if mos > 1 { x - x % mos } else { x };
            let lx = if self.m7sel & 1 != 0 { 255 - sx as i32 } else { sx as i32 };
            let px = (x0 + a * lx) >> 8;
            let py = (y0 + c * lx) >> 8;
            let outside = !(0..1024).contains(&px) || !(0..1024).contains(&py);
            let mut tile = 0usize;
            if outside {
                match self.m7sel >> 6 {
                    2 => { out[x] = (0, false); continue; }
                    3 => tile = 0,
                    _ => tile = (self.vram[(((py as usize & 1023) >> 3) * 128 + ((px as usize & 1023) >> 3)) & 0x7FFF] & 0xFF) as usize,
                }
            } else {
                tile = (self.vram[((py as usize >> 3) * 128 + (px as usize >> 3)) & 0x7FFF] & 0xFF) as usize;
            }
            let (ix, iy) = ((px & 7) as usize, (py & 7) as usize);
            let pix = (self.vram[(tile * 64 + iy * 8 + ix) & 0x7FFF] >> 8) as u16;
            let (c, prio) = if ext { (pix & 0x7F, pix & 0x80 != 0) } else { (pix, false) };
            if c == 0 { out[x] = (0, false); continue; }
            let color = if direct {
                (c & 7) << 2 | ((c >> 3) & 7) << 7 | ((c >> 6) & 3) << 13
            } else {
                self.cgram[c as usize]
            };
            out[x] = (color | 0x8000, prio);
        }
    }

    /// Sprites on this line: colour (bit 15 opaque), priority 0-3, and "palette 4-7" (colour math).
    fn obj_line(&mut self, y: usize, out: &mut [(u16, u8, bool); 256]) {
        const SIZES: [(usize, usize, usize, usize); 8] = [
            (8, 8, 16, 16), (8, 8, 32, 32), (8, 8, 64, 64), (16, 16, 32, 32),
            (16, 16, 64, 64), (32, 32, 64, 64), (16, 32, 32, 64), (16, 32, 32, 32),
        ];
        let sz = SIZES[(self.obsel >> 5) as usize];
        let base = ((self.obsel as usize & 7) << 13) & 0x7FFF;
        let gap = (((self.obsel as usize >> 3) & 3) + 1) << 12;
        let first = if self.oam_prio { (self.oam_reload as usize >> 1) & 127 } else { 0 };
        // which sprites are on this line (max 32), in priority order
        let mut list = [0usize; 32];
        let mut n = 0;
        let row_y = y as i32 - 1;
        for k in 0..128 {
            let i = (first + k) & 127;
            let hi = self.oam[512 + i / 4] >> ((i & 3) * 2);
            let large = hi & 2 != 0;
            let (w, h) = if large { (sz.2, sz.3) } else { (sz.0, sz.1) };
            let mut x = self.oam[i * 4] as i32;
            if hi & 1 != 0 { x -= 256; }
            if x <= -(w as i32) { continue; }
            let sy = self.oam[i * 4 + 1] as i32;
            let dy = (row_y - sy) & 0xFF;
            if dy as usize >= h { continue; }
            if n == 32 { self.range_over = true; break; }
            list[n] = i;
            n += 1;
        }
        // draw back to front so lower-numbered sprites end up on top
        let mut tiles = 0;
        let mut slivers: Vec<(usize, i32, usize, usize, bool)> = Vec::new();
        for &i in list[..n].iter() {
            let hi = self.oam[512 + i / 4] >> ((i & 3) * 2);
            let large = hi & 2 != 0;
            let (w, _h) = if large { (sz.2, sz.3) } else { (sz.0, sz.1) };
            let mut x = self.oam[i * 4] as i32;
            if hi & 1 != 0 { x -= 256; }
            for col in 0..w / 8 {
                let sx = x + col as i32 * 8;
                if sx <= -8 || sx >= 256 { continue; }
                if tiles == 34 { self.time_over = true; break; }
                tiles += 1;
                slivers.push((i, sx, col, w, large));
            }
        }
        for &(i, sx, col, w, large) in slivers.iter().rev() {
            let (_, h) = if large { (sz.2, sz.3) } else { (sz.0, sz.1) };
            let attr = self.oam[i * 4 + 3];
            let sy = self.oam[i * 4 + 1] as i32;
            let mut dy = ((row_y - sy) & 0xFF) as usize;
            let hf = attr & 0x40 != 0;
            let vf = attr & 0x80 != 0;
            if vf { dy = h - 1 - dy; }
            let tcol = if hf { w / 8 - 1 - col } else { col };
            let tile0 = self.oam[i * 4 + 2] as usize;
            let tx = (tile0 & 0x0F) + tcol;
            let ty = (tile0 >> 4) + dy / 8;
            let tile = (tx & 0x0F) | ((ty & 0x0F) << 4);
            let table = if attr & 1 != 0 { base + gap } else { base };
            let addr = (table + tile * 16 + (dy & 7)) & 0x7FFF;
            let w01 = self.vram[addr];
            let w23 = self.vram[(addr + 8) & 0x7FFF];
            let pal = ((attr >> 1) & 7) as usize;
            let prio = (attr >> 4) & 3;
            for px in 0..8 {
                let x = sx + px as i32;
                if !(0..256).contains(&x) { continue; }
                let bit = if hf { px } else { 7 - px };
                let c = ((w01 >> bit) & 1) | ((w01 >> (8 + bit)) & 1) << 1 | ((w23 >> bit) & 1) << 2 | ((w23 >> (8 + bit)) & 1) << 3;
                if c == 0 { continue; }
                out[x as usize] = (self.cgram[128 + pal * 16 + c as usize] | 0x8000, prio, pal >= 4);
            }
        }
    }

    /// Drawing order for (layer, priority) in the current mode: higher is in front; 0 = not shown.
    fn depth(&self, layer: usize, hi: bool, objp: u8) -> u8 {
        let mode = self.bgmode & 7;
        if layer == OBJ {
            return match (mode, objp) {
                (0 | 1, 3) => 12, (0 | 1, 2) => 9, (0 | 1, 1) => 6, (0 | 1, _) => 3,
                (_, 3) => 12, (_, 2) => 10, (_, 1) => 7, _ => 4,
            };
        }
        match mode {
            0 => match (layer, hi) { (0, true) => 11, (1, true) => 10, (0, false) => 8, (1, false) => 7, (2, true) => 5, (3, true) => 4, (2, false) => 2, (3, false) => 1, _ => 0 },
            1 => {
                let bg3_top = self.bgmode & 0x08 != 0;
                match (layer, hi) {
                    (0, true) => 11, (1, true) => 10, (0, false) => 8, (1, false) => 7,
                    (2, true) => if bg3_top { 13 } else { 5 }, (2, false) => 2, _ => 0,
                }
            }
            // front to back: S3 S2 BG2-high S1 BG1 S0 BG2-low
            7 => match (layer, hi) { (0, _) => 6, (1, true) => 9, (1, false) => 3, _ => 0 },
            _ => match (layer, hi) { (0, true) => 11, (1, true) => 9, (0, false) => 6, (1, false) => 3, _ => 0 },
        }
    }

    pub fn render_line(&mut self, v: usize) {
        if self.mosaic_start == 1 && v == 1 { self.mosaic_start = 1; }
        if !self.render { return; }
        let row = v - 1;
        let o = row * 256 * 4;
        if self.inidisp & 0x80 != 0 {
            self.fb[o..o + 1024].fill(0);
            for x in 0..256 { self.fb[o + x * 4 + 3] = 255; }
            return;
        }
        let mode = self.bgmode & 7;
        let mut bgs = [[(0u16, false); 256]; 4];
        let used = self.tm | self.ts;
        for bg in 0..4 {
            if used & (1 << bg) == 0 { continue; }
            if mode == 7 {
                if bg == 0 { let mut l = [(0, false); 256]; self.m7_line(v, false, &mut l); bgs[0] = l; }
                if bg == 1 && self.setini & 0x40 != 0 { let mut l = [(0, false); 256]; self.m7_line(v, true, &mut l); bgs[1] = l; }
            } else {
                let mut l = [(0, false); 256];
                self.bg_line(bg, v, &mut l);
                bgs[bg] = l;
            }
        }
        let mut objs = [(0u16, 0u8, false); 256];
        if used & 0x10 != 0 { self.obj_line(v, &mut objs); }

        let wins: [[bool; 256]; 6] = std::array::from_fn(|l| self.window_mask(l));
        let back = self.cgram[0];
        let half = self.cgadsub & 0x40 != 0;
        let sub = self.cgadsub & 0x80 != 0;
        let use_sub = self.cgwsel & 0x02 != 0;
        let clip_mode = (self.cgwsel >> 6) & 3;
        let prevent_mode = (self.cgwsel >> 4) & 3;
        let bright = (self.inidisp & 0x0F) as u32;

        for x in 0..256 {
            let pick = |enabled: u8, masked: u8| -> Px {
                let mut best = NONE;
                for l in 0..4 {
                    if enabled & (1 << l) == 0 || (masked & (1 << l) != 0 && wins[l][x]) { continue; }
                    let (c, hi) = bgs[l][x];
                    if c & 0x8000 == 0 { continue; }
                    let d = self.depth(l, hi, 0);
                    if d > best.depth { best = Px { color: c & 0x7FFF, layer: l as u8, depth: d, math: true }; }
                }
                if enabled & 0x10 != 0 && !(masked & 0x10 != 0 && wins[OBJ][x]) {
                    let (c, p, m) = objs[x];
                    if c & 0x8000 != 0 {
                        let d = self.depth(OBJ, false, p);
                        if d > best.depth { best = Px { color: c & 0x7FFF, layer: OBJ as u8, depth: d, math: m }; }
                    }
                }
                best
            };
            let mut main = pick(self.tm, self.tmw);
            if main.layer == 255 { main = Px { color: back, layer: BACK as u8, depth: 0, math: true }; }
            let subp = pick(self.ts, self.tsw);

            let in_cw = wins[5][x];
            let region = |m: u8| match m { 0 => false, 1 => !in_cw, 2 => in_cw, _ => true };
            let mut color = main.color;
            if region(clip_mode) { color = 0; }
            let layer_math = self.cgadsub & (1 << main.layer) != 0 && main.math;
            if layer_math && !region(prevent_mode) {
                let (other, from_back) = if use_sub {
                    if subp.layer == 255 { (self.fixed, true) } else { (subp.color, false) }
                } else { (self.fixed, false) };
                let halve = half && !(use_sub && from_back) && !region(clip_mode);
                color = color_math(color, other, sub, halve);
            }
            let r = (color & 31) as u32 * bright / 15;
            let g = ((color >> 5) & 31) as u32 * bright / 15;
            let b = ((color >> 10) & 31) as u32 * bright / 15;
            let p = o + x * 4;
            self.fb[p] = (r << 3 | r >> 2) as u8;
            self.fb[p + 1] = (g << 3 | g >> 2) as u8;
            self.fb[p + 2] = (b << 3 | b >> 2) as u8;
            self.fb[p + 3] = 255;
        }
        let _ = BG1;
    }
}

fn sign13(v: u16) -> i16 { (((v & 0x1FFF) << 3) as i16) >> 3 }

fn blend_half(a: u16, b: u16) -> u16 {
    let r = ((a & 31) + (b & 31)) / 2;
    let g = (((a >> 5) & 31) + ((b >> 5) & 31)) / 2;
    let bl = (((a >> 10) & 31) + ((b >> 10) & 31)) / 2;
    r | g << 5 | bl << 10
}

fn color_math(a: u16, b: u16, sub: bool, half: bool) -> u16 {
    let ch = |s: u16| -> u16 {
        let (x, y) = ((a >> s) & 31, (b >> s) & 31);
        let mut v = if sub { x as i32 - y as i32 } else { (x + y) as i32 };
        if half { v >>= 1; }
        v.clamp(0, 31) as u16
    };
    ch(0) | ch(5) << 5 | ch(10) << 10
}
