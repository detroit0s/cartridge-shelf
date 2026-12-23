//! DS 3D engine: geometry engine (command FIFO, matrices, lighting, polygon setup, clipping)
//! and a software rasterizer (depth buffer, textures, toon/decal/modulate, translucency).
//! The finished image is handed to 2D engine A as BG0, one line at a time.

use super::vram::{Region, Vram};

const SW: usize = 256;
const SH: usize = 192;
const CLEAR: u32 = 0x8000_0000;

type Mtx = [i32; 16]; // row-major 20.12, row vectors: v' = v * M
const IDENT: Mtx = [4096, 0, 0, 0, 0, 4096, 0, 0, 0, 0, 4096, 0, 0, 0, 0, 4096];

fn mul(a: &Mtx, b: &Mtx) -> Mtx {
    let mut r = [0i32; 16];
    for i in 0..4 {
        for j in 0..4 {
            let mut s: i64 = 0;
            for k in 0..4 { s += a[i * 4 + k] as i64 * b[k * 4 + j] as i64; }
            r[i * 4 + j] = (s >> 12) as i32;
        }
    }
    r
}

fn params(cmd: u8) -> usize {
    match cmd {
        0x10 | 0x12 | 0x13 | 0x14 => 1,
        0x16 | 0x18 => 16,
        0x17 | 0x19 => 12,
        0x1A => 9,
        0x1B | 0x1C => 3,
        0x20..=0x22 | 0x24..=0x2B => 1,
        0x23 => 2,
        0x30..=0x33 => 1,
        0x34 => 32,
        0x40 | 0x50 | 0x60 => 1,
        0x70 => 3,
        0x71 => 2,
        0x72 => 1,
        _ => 0,
    }
}

#[derive(Clone, Copy, Default)]
struct Vtx {
    x: f32, y: f32, z: f32, w: f32, // clip space
    r: f32, g: f32, b: f32,          // 0..31
    s: f32, t: f32,                  // texels
}

crate::snap_struct!(Vtx { x, y, z, w, r, g, b, s, t });
crate::snap_struct!(Poly { v, attr, tex, pal, translucent, ymin, ymax });
#[derive(Clone, Default)]
struct Poly {
    v: Vec<Vtx>,
    attr: u32,
    tex: u32,
    pal: u32,
    translucent: bool,
    ymin: f32,
    ymax: f32,
}

// tex_flat / pal_flat are rebuilt from VRAM each frame; prof_3d is a timing
crate::snap_struct!(Gpu3d {
    regs, pending, fparams, port_cmd, pparams, mode, proj, pos, vec, tex, clip, proj_stack, pos_stack, vec_stack, tex_stack,
    sp, proj_sp, stack_err, color, texcoord, cur_st, last, attr_next, attr, teximage, pltt, prim, strip, vcount, viewport,
    diffuse, ambient, specular, emission, shininess, use_shine, lights, polys, render_list, swap_pending, wbuffer, manual_sort,
    box_result, irq_mode, color_buf, frame_ready, skip_raster,
});
pub struct Gpu3d {
    regs: Vec<u8>,
    // command FIFO state
    pending: std::collections::VecDeque<u8>,
    fparams: Vec<u32>,
    port_cmd: u8,
    pparams: Vec<u32>,
    // matrices
    mode: u32,
    proj: Mtx,
    pos: Mtx,
    vec: Mtx,
    tex: Mtx,
    clip: Mtx,
    proj_stack: Mtx,
    pos_stack: [Mtx; 32],
    vec_stack: [Mtx; 32],
    tex_stack: Mtx,
    sp: usize,
    proj_sp: usize,
    stack_err: bool,
    // vertex state
    color: [f32; 3],
    texcoord: (i32, i32),
    cur_st: (f32, f32),
    last: (i32, i32, i32),
    attr_next: u32,
    attr: u32,
    teximage: u32,
    pltt: u32,
    prim: u32,
    strip: Vec<Vtx>,
    vcount: usize,
    viewport: (i32, i32, i32, i32),
    // lighting
    diffuse: [f32; 3],
    ambient: [f32; 3],
    specular: [f32; 3],
    emission: [f32; 3],
    shininess: [u8; 128],
    use_shine: bool,
    lights: [([f32; 3], [f32; 3]); 4],
    // polygon lists
    polys: Vec<Poly>,
    render_list: Vec<Poly>,
    swap_pending: bool,
    wbuffer: bool,
    manual_sort: bool,
    box_result: bool,
    irq_mode: u32,
    // output
    color_buf: Vec<u32>, // rgb555 | alpha<<16, alpha 0 = empty
    pub frame_ready: bool,
    pub skip_raster: bool,
    tex_flat: Vec<u8>,
    pub prof_3d: f64,
    pal_flat: Vec<u8>,
    /// The frame being rasterised on another core (spawned at vblank, joined at the end of the frame).
    raster: Option<std::thread::JoinHandle<Job>>,
    /// diagnostics: polygons in the last list, swaps, vertices seen, vertices dropped by the clip test
    pub stat: [u32; 4],
}

/// Everything the rasteriser needs, so it can run on another core while the CPUs go on.
struct Job { regs: Vec<u8>, wbuffer: bool, manual_sort: bool, render_list: Vec<Poly>, tex_flat: Vec<u8>, pal_flat: Vec<u8>, color_buf: Vec<u32>, cnt: u16 }

impl Gpu3d {
    pub fn new() -> Gpu3d {
        Gpu3d {
            regs: vec![0; 0x400],
            pending: Default::default(), fparams: Vec::new(), port_cmd: 0, pparams: Vec::new(),
            mode: 0, proj: IDENT, pos: IDENT, vec: IDENT, tex: IDENT, clip: IDENT,
            proj_stack: IDENT, pos_stack: [IDENT; 32], vec_stack: [IDENT; 32], tex_stack: IDENT,
            sp: 0, proj_sp: 0, stack_err: false,
            color: [31.0; 3], texcoord: (0, 0), cur_st: (0.0, 0.0), last: (0, 0, 0),
            attr_next: 0, attr: 0, teximage: 0, pltt: 0, prim: 0, strip: Vec::new(), vcount: 0,
            viewport: (0, 0, 255, 191),
            diffuse: [0.0; 3], ambient: [0.0; 3], specular: [0.0; 3], emission: [0.0; 3],
            shininess: [0; 128], use_shine: false, lights: [([0.0; 3], [0.0; 3]); 4],
            polys: Vec::new(), render_list: Vec::new(), swap_pending: false, wbuffer: false, manual_sort: false,
            box_result: false, irq_mode: 0,
            color_buf: vec![0; SW * SH], frame_ready: false, skip_raster: false, tex_flat: Vec::new(), prof_3d: 0.0, pal_flat: Vec::new(),
            raster: None, stat: [0; 4],
        }
    }

    pub fn irq_mode(&self) -> u32 { self.irq_mode }

    fn r32(&self, o: usize) -> u32 { u32::from_le_bytes([self.regs[o], self.regs[o + 1], self.regs[o + 2], self.regs[o + 3]]) }

    // ================================================================== registers
    pub fn read(&self, off: u32) -> u32 {
        match off {
            0x600 => {
                (self.box_result as u32) << 1
                    | ((self.sp as u32 & 0x1F) << 8)
                    | ((self.proj_sp as u32) << 13)
                    | ((self.stack_err as u32) << 15)
                    | (1 << 25) | (1 << 26)
                    | (self.irq_mode << 30)
            }
            0x604 => (self.polys.len() as u32 & 0xFFF) | ((self.polys.iter().map(|p| p.v.len()).sum::<usize>() as u32 & 0x1FFF) << 16),
            0x640..=0x67F => self.clip[((off - 0x640) / 4) as usize] as u32,
            0x680..=0x6A3 => {
                let i = ((off - 0x680) / 4) as usize;
                self.vec[(i / 3) * 4 + i % 3] as u32
            }
            _ => self.r32((off as usize - 0x300) & !3),
        }
    }

    pub fn write(&mut self, off: u32, v: u32, size: u32, iflag: &mut u32) {
        let o = off as usize - 0x300;
        match off {
            0x400..=0x43F => { if size == 4 { self.fifo_write(v); } }
            0x440..=0x5FF => {
                if size != 4 { return; }
                let cmd = ((off - 0x400) >> 2) as u8;
                if cmd != self.port_cmd { self.port_cmd = cmd; self.pparams.clear(); }
                self.pparams.push(v);
                if self.pparams.len() >= params(cmd).max(1) {
                    let p = std::mem::take(&mut self.pparams);
                    self.exec(cmd, &p);
                }
            }
            0x600..=0x603 => {
                if size == 4 || off == 0x603 || (off == 0x602 && size >= 2) {
                    let hi = if off == 0x600 { v >> 24 } else if off == 0x602 { v >> 8 } else { v };
                    self.irq_mode = (hi >> 6) & 3;
                }
                if off == 0x600 && v & 0x8000 != 0 || off == 0x601 && v & 0x80 != 0 { self.stack_err = false; }
            }
            _ => {
                for i in 0..size as usize {
                    if o + i < self.regs.len() { self.regs[o + i] = (v >> (i * 8)) as u8; }
                }
            }
        }
        if self.irq_mode != 0 { *iflag |= 1 << 21; }
    }

    fn fifo_write(&mut self, v: u32) {
        if self.pending.is_empty() {
            for i in 0..4 { self.pending.push_back((v >> (i * 8)) as u8); }
            self.drain();
            return;
        }
        self.fparams.push(v);
        let cmd = *self.pending.front().unwrap();
        if self.fparams.len() >= params(cmd) {
            let p = std::mem::take(&mut self.fparams);
            self.pending.pop_front();
            self.exec(cmd, &p);
            self.drain();
        }
    }
    fn drain(&mut self) {
        while let Some(&c) = self.pending.front() {
            if params(c) != 0 { break; }
            self.pending.pop_front();
            self.exec(c, &[]);
        }
        // a command word made only of NOPs leaves nothing pending
    }

    // ================================================================== commands
    fn cur_mtx(&mut self) -> &mut Mtx {
        match self.mode { 0 => &mut self.proj, 3 => &mut self.tex, _ => &mut self.pos }
    }
    fn update_clip(&mut self) { self.clip = mul(&self.pos, &self.proj); }

    fn load_mtx(&mut self, m: Mtx) {
        match self.mode {
            0 => self.proj = m,
            1 => self.pos = m,
            2 => { self.pos = m; self.vec = m; }
            _ => self.tex = m,
        }
        self.update_clip();
    }
    fn mult_mtx(&mut self, m: Mtx) {
        match self.mode {
            0 => self.proj = mul(&m, &self.proj),
            1 => self.pos = mul(&m, &self.pos),
            2 => { self.pos = mul(&m, &self.pos); self.vec = mul(&m, &self.vec); }
            _ => self.tex = mul(&m, &self.tex),
        }
        self.update_clip();
    }

    fn exec(&mut self, cmd: u8, p: &[u32]) {
        let pi = |i: usize| -> i32 { *p.get(i).unwrap_or(&0) as i32 };
        match cmd {
            0x10 => self.mode = p[0] & 3,
            0x11 => match self.mode {
                0 => { self.proj_stack = self.proj; self.proj_sp = (self.proj_sp + 1).min(1); }
                3 => self.tex_stack = self.tex,
                _ => {
                    if self.sp >= 31 { self.stack_err = true; }
                    let i = self.sp & 31;
                    self.pos_stack[i] = self.pos;
                    self.vec_stack[i] = self.vec;
                    self.sp = (self.sp + 1).min(31);
                }
            },
            0x12 => match self.mode {
                0 => { self.proj = self.proj_stack; self.proj_sp = 0; self.update_clip(); }
                3 => self.tex = self.tex_stack,
                _ => {
                    let n = ((p[0] << 26) as i32 >> 26) as isize;
                    let nsp = self.sp as isize - n;
                    if !(0..=31).contains(&nsp) { self.stack_err = true; }
                    self.sp = nsp.clamp(0, 31) as usize;
                    self.pos = self.pos_stack[self.sp];
                    self.vec = self.vec_stack[self.sp];
                    self.update_clip();
                }
            },
            0x13 => match self.mode {
                0 => self.proj_stack = self.proj,
                3 => self.tex_stack = self.tex,
                _ => { let i = (p[0] & 31) as usize; self.pos_stack[i] = self.pos; self.vec_stack[i] = self.vec; }
            },
            0x14 => {
                match self.mode {
                    0 => self.proj = self.proj_stack,
                    3 => self.tex = self.tex_stack,
                    _ => { let i = (p[0] & 31) as usize; self.pos = self.pos_stack[i]; self.vec = self.vec_stack[i]; }
                }
                self.update_clip();
            }
            0x15 => self.load_mtx(IDENT),
            0x16 => { let mut m = [0; 16]; for i in 0..16 { m[i] = pi(i); } self.load_mtx(m); }
            0x17 => {
                let mut m = IDENT;
                for r in 0..4 { for c in 0..3 { m[r * 4 + c] = pi(r * 3 + c); } m[r * 4 + 3] = if r == 3 { 4096 } else { 0 }; }
                self.load_mtx(m);
            }
            0x18 => { let mut m = [0; 16]; for i in 0..16 { m[i] = pi(i); } self.mult_mtx(m); }
            0x19 => {
                let mut m = IDENT;
                for r in 0..4 { for c in 0..3 { m[r * 4 + c] = pi(r * 3 + c); } m[r * 4 + 3] = if r == 3 { 4096 } else { 0 }; }
                self.mult_mtx(m);
            }
            0x1A => {
                let mut m = IDENT;
                for r in 0..3 { for c in 0..3 { m[r * 4 + c] = pi(r * 3 + c); } }
                self.mult_mtx(m);
            }
            0x1B => {
                // scale: in mode 2 only the position matrix is scaled
                let s = [pi(0), pi(1), pi(2)];
                let m = self.cur_mtx();
                for r in 0..3 { for c in 0..4 { m[r * 4 + c] = ((m[r * 4 + c] as i64 * s[r] as i64) >> 12) as i32; } }
                self.update_clip();
            }
            0x1C => {
                let t = [pi(0) as i64, pi(1) as i64, pi(2) as i64];
                let apply = |m: &mut Mtx| {
                    for c in 0..4 {
                        let v = t[0] * m[c] as i64 + t[1] * m[4 + c] as i64 + t[2] * m[8 + c] as i64;
                        m[12 + c] = m[12 + c].wrapping_add((v >> 12) as i32);
                    }
                };
                match self.mode {
                    0 => apply(&mut self.proj),
                    1 => apply(&mut self.pos),
                    2 => { apply(&mut self.pos); apply(&mut self.vec); }
                    _ => apply(&mut self.tex),
                }
                self.update_clip();
            }
            0x20 => self.color = Self::rgb(p[0]),
            0x21 => self.normal(p[0]),
            0x22 => {
                self.texcoord = ((p[0] as i16) as i32, ((p[0] >> 16) as i16) as i32);
                if self.teximage >> 30 == 1 {
                    let (s, t) = (self.texcoord.0 as i64, self.texcoord.1 as i64);
                    let m = &self.tex;
                    let ns = (s * m[0] as i64 + t * m[4] as i64 + m[8] as i64 + m[12] as i64) >> 12;
                    let nt = (s * m[1] as i64 + t * m[5] as i64 + m[9] as i64 + m[13] as i64) >> 12;
                    self.cur_st = (ns as f32 / 16.0, nt as f32 / 16.0);
                } else {
                    self.cur_st = (self.texcoord.0 as f32 / 16.0, self.texcoord.1 as f32 / 16.0);
                }
            }
            0x23 => { let (x, y, z) = ((p[0] as i16) as i32, ((p[0] >> 16) as i16) as i32, (p[1] as i16) as i32); self.vertex(x, y, z); }
            0x24 => {
                let f = |v: u32| (((v << 22) as i32) >> 22) << 6;
                self.vertex(f(p[0]), f(p[0] >> 10), f(p[0] >> 20));
            }
            0x25 => { let l = self.last; self.vertex((p[0] as i16) as i32, ((p[0] >> 16) as i16) as i32, l.2); }
            0x26 => { let l = self.last; self.vertex((p[0] as i16) as i32, l.1, ((p[0] >> 16) as i16) as i32); }
            0x27 => { let l = self.last; self.vertex(l.0, (p[0] as i16) as i32, ((p[0] >> 16) as i16) as i32); }
            0x28 => {
                let f = |v: u32| ((v << 22) as i32) >> 22;
                let l = self.last;
                self.vertex(l.0 + f(p[0]), l.1 + f(p[0] >> 10), l.2 + f(p[0] >> 20));
            }
            0x29 => self.attr_next = p[0],
            0x2A => self.teximage = p[0],
            0x2B => self.pltt = p[0] & 0x1FFF,
            0x30 => {
                self.diffuse = Self::rgb(p[0]);
                self.ambient = Self::rgb(p[0] >> 16);
                if p[0] & 0x8000 != 0 { self.color = self.diffuse; }
            }
            0x31 => {
                self.specular = Self::rgb(p[0]);
                self.emission = Self::rgb(p[0] >> 16);
                self.use_shine = p[0] & 0x8000 != 0;
            }
            0x32 => {
                let n = p[0] >> 30;
                let f = |v: u32| (((v << 22) as i32) >> 22) as i64 * 8; // 1.0.9 -> .12
                let (x, y, z) = (f(p[0]), f(p[0] >> 10), f(p[0] >> 20));
                let m = &self.vec;
                let tx = (x * m[0] as i64 + y * m[4] as i64 + z * m[8] as i64) >> 12;
                let ty = (x * m[1] as i64 + y * m[5] as i64 + z * m[9] as i64) >> 12;
                let tz = (x * m[2] as i64 + y * m[6] as i64 + z * m[10] as i64) >> 12;
                self.lights[n as usize].0 = [tx as f32 / 4096.0, ty as f32 / 4096.0, tz as f32 / 4096.0];
            }
            0x33 => self.lights[(p[0] >> 30) as usize].1 = Self::rgb(p[0]),
            0x34 => for i in 0..32 { for k in 0..4 { self.shininess[i * 4 + k] = (p[i] >> (k * 8)) as u8; } },
            0x40 => {
                self.prim = p[0] & 3;
                self.attr = self.attr_next;
                self.strip.clear();
                self.vcount = 0;
            }
            0x41 => {}
            0x50 => {
                self.manual_sort = p[0] & 1 != 0;
                self.wbuffer = p[0] & 2 != 0;
                self.swap_pending = true;
            }
            0x60 => {
                let v = p[0];
                self.viewport = ((v & 0xFF) as i32, ((v >> 8) & 0xFF) as i32, ((v >> 16) & 0xFF) as i32, ((v >> 24) & 0xFF) as i32);
            }
            0x70 => self.box_test(p),
            0x71 => {
                let (x, y, z) = ((p[0] as i16) as i64, ((p[0] >> 16) as i16) as i64, (p[1] as i16) as i64);
                self.last = (x as i32, y as i32, z as i32);
                let m = &self.clip;
                for c in 0..4 {
                    let v = (x * m[c] as i64 + y * m[4 + c] as i64 + z * m[8 + c] as i64 + 4096 * m[12 + c] as i64) >> 12;
                    let o = 0x320 + c * 4;
                    self.regs[o..o + 4].copy_from_slice(&(v as i32).to_le_bytes());
                }
            }
            0x72 => {
                let f = |v: u32| (((v << 22) as i32) >> 22) as i64 * 8;
                let (x, y, z) = (f(p[0]), f(p[0] >> 10), f(p[0] >> 20));
                let m = &self.vec;
                for c in 0..3 {
                    let v = (x * m[c] as i64 + y * m[4 + c] as i64 + z * m[8 + c] as i64) >> 12;
                    let o = 0x330 + c * 2;
                    self.regs[o..o + 2].copy_from_slice(&((v as i32 as i16) as u16).to_le_bytes());
                }
            }
            _ => {}
        }
    }

    fn rgb(v: u32) -> [f32; 3] { [(v & 31) as f32, ((v >> 5) & 31) as f32, ((v >> 10) & 31) as f32] }

    fn box_test(&mut self, p: &[u32]) {
        let x = (p[0] as i16) as i64;
        let y = ((p[0] >> 16) as i16) as i64;
        let z = (p[1] as i16) as i64;
        let w = ((p[1] >> 16) as i16) as i64;
        let h = (p[2] as i16) as i64;
        let d = ((p[2] >> 16) as i16) as i64;
        let m = &self.clip;
        let mut outside = [true; 6];
        for k in 0..8 {
            let (cx, cy, cz) = (x + if k & 1 != 0 { w } else { 0 }, y + if k & 2 != 0 { h } else { 0 }, z + if k & 4 != 0 { d } else { 0 });
            let v: Vec<i64> = (0..4).map(|c| (cx * m[c] as i64 + cy * m[4 + c] as i64 + cz * m[8 + c] as i64 + 4096 * m[12 + c] as i64) >> 12).collect();
            let tests = [v[0] <= v[3], v[0] >= -v[3], v[1] <= v[3], v[1] >= -v[3], v[2] <= v[3], v[2] >= -v[3]];
            for i in 0..6 { if tests[i] { outside[i] = false; } }
        }
        self.box_result = !outside.iter().any(|&o| o);
    }

    fn normal(&mut self, v: u32) {
        let f = |x: u32| (((x << 22) as i32) >> 22) as i64 * 8;
        let (nx, ny, nz) = (f(v), f(v >> 10), f(v >> 20));
        if self.teximage >> 30 == 2 {
            let m = &self.tex;
            let s = (nx * m[0] as i64 + ny * m[4] as i64 + nz * m[8] as i64) >> 12;
            let t = (nx * m[1] as i64 + ny * m[5] as i64 + nz * m[9] as i64) >> 12;
            self.cur_st = (self.texcoord.0 as f32 / 16.0 + s as f32 / 4096.0 * 16.0, self.texcoord.1 as f32 / 16.0 + t as f32 / 4096.0 * 16.0);
        }
        let m = &self.vec;
        let n = [
            ((nx * m[0] as i64 + ny * m[4] as i64 + nz * m[8] as i64) >> 12) as f32 / 4096.0,
            ((nx * m[1] as i64 + ny * m[5] as i64 + nz * m[9] as i64) >> 12) as f32 / 4096.0,
            ((nx * m[2] as i64 + ny * m[6] as i64 + nz * m[10] as i64) >> 12) as f32 / 4096.0,
        ];
        let mut c = self.emission;
        for i in 0..4 {
            if self.attr_next & (1 << i) == 0 { continue; }
            let (l, lc) = self.lights[i];
            let diff = (-(l[0] * n[0] + l[1] * n[1] + l[2] * n[2])).clamp(0.0, 1.0);
            let h = [(l[0]) / 2.0, (l[1]) / 2.0, (l[2] - 1.0) / 2.0];
            let mut sp = (-(h[0] * n[0] + h[1] * n[1] + h[2] * n[2])).clamp(0.0, 1.0);
            sp = (2.0 * sp * sp - 1.0).clamp(0.0, 1.0);
            if self.use_shine { sp = self.shininess[(sp * 127.0) as usize] as f32 / 255.0; }
            for k in 0..3 {
                c[k] += self.specular[k] * lc[k] / 31.0 * sp + self.diffuse[k] * lc[k] / 31.0 * diff + self.ambient[k] * lc[k] / 31.0;
            }
        }
        self.color = [c[0].min(31.0), c[1].min(31.0), c[2].min(31.0)];
    }

    fn vertex(&mut self, x: i32, y: i32, z: i32) {
        self.last = (x, y, z);
        let m = &self.clip;
        let (xi, yi, zi) = (x as i64, y as i64, z as i64);
        let c: Vec<f32> = (0..4)
            .map(|k| ((xi * m[k] as i64 + yi * m[4 + k] as i64 + zi * m[8 + k] as i64 + 4096 * m[12 + k] as i64) >> 12) as f32 / 4096.0)
            .collect();
        if self.teximage >> 30 == 3 {
            let t = &self.tex;
            let s = (xi * t[0] as i64 + yi * t[4] as i64 + zi * t[8] as i64) >> 12;
            let tt = (xi * t[1] as i64 + yi * t[5] as i64 + zi * t[9] as i64) >> 12;
            self.cur_st = (self.texcoord.0 as f32 / 16.0 + s as f32 / 4096.0 * 16.0 / 16.0, self.texcoord.1 as f32 / 16.0 + tt as f32 / 4096.0);
        }
        let v = Vtx { x: c[0], y: c[1], z: c[2], w: c[3], r: self.color[0], g: self.color[1], b: self.color[2], s: self.cur_st.0, t: self.cur_st.1 };
        self.strip.push(v);
        self.vcount += 1;
        match self.prim {
            0 => if self.strip.len() == 3 { let s = std::mem::take(&mut self.strip); self.submit(s); },
            1 => if self.strip.len() == 4 { let s = std::mem::take(&mut self.strip); self.submit(s); },
            2 => {
                if self.strip.len() == 3 {
                    let s = self.strip.clone();
                    // odd triangles of a strip are wound the other way
                    if self.vcount % 2 == 0 { self.submit(vec![s[1], s[0], s[2]]); } else { self.submit(s.clone()); }
                    self.strip.remove(0);
                }
            }
            _ => {
                if self.strip.len() == 4 {
                    let s = self.strip.clone();
                    self.submit(vec![s[0], s[1], s[3], s[2]]);
                    self.strip.drain(0..2);
                }
            }
        }
    }

    fn submit(&mut self, verts: Vec<Vtx>) {
        if self.polys.len() >= 4096 { return; }
        let attr = self.attr;
        // clip against the view volume
        let mut v = verts;
        for plane in 0..6 {
            v = clip_plane(&v, plane);
            if v.len() < 3 { return; }
        }
        // to screen space (x, y in pixels with y down, keep w for perspective)
        let (x1, y1, x2, y2) = self.viewport;
        let (vw, vh) = ((x2 - x1 + 1) as f32, (y2 - y1 + 1) as f32);
        let mut sv = Vec::with_capacity(v.len());
        for p in &v {
            let w = if p.w.abs() < 1e-6 { 1e-6 } else { p.w };
            let sx = (p.x / w + 1.0) * vw / 2.0 + x1 as f32;
            let sy_up = (p.y / w + 1.0) * vh / 2.0 + y1 as f32;
            let sy = 192.0 - sy_up;
            sv.push(Vtx { x: sx, y: sy, z: p.z / w, w, ..*p });
        }
        // facing: signed area on screen (y down)
        let mut area = 0.0;
        for i in 0..sv.len() {
            let (a, b) = (sv[i], sv[(i + 1) % sv.len()]);
            area += a.x * b.y - b.x * a.y;
        }
        let front = area < 0.0;
        let show = if front { attr & 0x80 != 0 } else { attr & 0x40 != 0 };
        if !show && area != 0.0 { return; }
        let alpha = (attr >> 16) & 31;
        let fmt = (self.teximage >> 26) & 7;
        let translucent = (alpha != 0 && alpha != 31) || fmt == 1 || fmt == 6;
        let (ymin, ymax) = sv.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| (lo.min(p.y), hi.max(p.y)));
        self.polys.push(Poly { v: sv, attr, tex: self.teximage, pal: self.pltt, translucent, ymin, ymax });
    }

    // ================================================================== rendering
    pub fn vblank(&mut self, vram: &Vram, disp3dcnt: u16) {
        if !self.swap_pending { return; }
        self.swap_pending = false;
        self.finish();
        self.render_list = std::mem::take(&mut self.polys);
        if !self.skip_raster {
            // the textures and palettes as they are now; the rasteriser then needs nothing else of ours
            let mut tex_flat = std::mem::take(&mut self.tex_flat);
            let mut pal_flat = std::mem::take(&mut self.pal_flat);
            if disp3dcnt & 1 != 0 {
                vram.copy_region(Region::Tex, &mut tex_flat);
                vram.copy_region(Region::TexPal, &mut pal_flat);
            }
            self.stat[0] = self.render_list.len() as u32; self.stat[1] += 1;
            let job = Job { regs: self.regs.clone(), wbuffer: self.wbuffer, manual_sort: self.manual_sort, render_list: std::mem::take(&mut self.render_list), tex_flat, pal_flat, color_buf: Vec::new(), cnt: disp3dcnt };
            #[cfg(not(target_arch = "wasm32"))]
            { if std::env::var_os("CARTRIDGE_3D_SYNC").is_some() { let mut j = job; j.render(); self.take(j); }   // one core, for comparisons
              else { self.raster = Some(std::thread::spawn(move || { let mut j = job; j.render(); j })); } }
            #[cfg(target_arch = "wasm32")]
            { let mut j = job; j.render(); self.take(j); }
        }
        self.frame_ready = true;
    }
    /// Waits for the frame being rasterised, if any: called before its lines are read, before a
    /// new frame starts and at the end of every frame (so states and pictures are deterministic).
    pub fn finish(&mut self) {
        if let Some(h) = self.raster.take() {
            #[cfg(not(target_arch = "wasm32"))]
            let t = std::time::Instant::now();
            if let Ok(j) = h.join() { self.take(j); }
            #[cfg(not(target_arch = "wasm32"))]
            { self.prof_3d += t.elapsed().as_secs_f64(); }
        }
    }
    fn take(&mut self, j: Job) {
        self.color_buf = j.color_buf; self.tex_flat = j.tex_flat; self.pal_flat = j.pal_flat;
    }
}

impl Job {
    fn r32(&self, o: usize) -> u32 { u32::from_le_bytes([self.regs[o], self.regs[o + 1], self.regs[o + 2], self.regs[o + 3]]) }

    fn render(&mut self) {
        let cnt = self.cnt;
        let clear_color = self.r32(0x50);
        let clear_depth = u16::from_le_bytes([self.regs[0x54], self.regs[0x55]]) as u32 & 0x7FFF;
        let ca = (clear_color >> 16) & 31;
        let cc = clear_color & 0x7FFF;
        let mut color = vec![if ca == 0 { 0 } else { cc | ca << 16 }; SW * SH];
        let mut depth = vec![clear_depth * 0x200 + ((clear_depth + 1) / 0x8000) * 0x1FF; SW * SH];
        let mut pid = vec![0xFFu8; SW * SH];
        let mut opaque_id = vec![0xFFu8; SW * SH]; // polygon ID of the opaque pixel (edges, shadows)
        let mut fogged = vec![clear_color & 0x8000 != 0; SW * SH];
        let mut stencil = vec![false; SW * SH];
        let texturing = cnt & 1 != 0;
        let highlight = cnt & 2 != 0;
        let alpha_test = cnt & 4 != 0;
        let blending = cnt & 8 != 0;
        let aref = (self.regs[0x40] & 31) as u32;
        let toon: Vec<[u32; 3]> = (0..32)
            .map(|i| {
                let v = u16::from_le_bytes([self.regs[0x80 + i * 2], self.regs[0x81 + i * 2]]) as u32;
                [v & 31, (v >> 5) & 31, (v >> 10) & 31]
            })
            .collect();

        let tex_flat = std::mem::take(&mut self.tex_flat);
        let pal_flat = std::mem::take(&mut self.pal_flat);
        let mem = TexMem { tex: &tex_flat, pal: &pal_flat };
        let mut list = std::mem::take(&mut self.render_list);
        // opaque first (sorted by y), then translucent
        list.sort_by(|a, b| {
            a.translucent.cmp(&b.translucent).then_with(|| {
                if a.translucent && self.manual_sort { std::cmp::Ordering::Equal } else { a.ymax.partial_cmp(&b.ymax).unwrap_or(std::cmp::Ordering::Equal) }
            })
        });
        for poly in &list {
            let mode = (poly.attr >> 4) & 3;
            let wire = (poly.attr >> 16) & 31 == 0; // alpha 0 = wireframe: edges only, opaque
            let palpha = if wire { 31 } else { (poly.attr >> 16) & 31 };
            let polyid = ((poly.attr >> 24) & 63) as u8;
            let shadow_mask = mode == 3 && polyid == 0;
            let shadow = mode == 3 && polyid != 0;
            let fog_on = poly.attr & (1 << 15) != 0;
            let depth_equal = poly.attr & (1 << 14) != 0;
            let write_depth_trans = poly.attr & (1 << 11) != 0;
            let tex = if texturing { TexInfo::new(poly.tex, poly.pal) } else { None };
            let n = poly.v.len();
            // a pixel belongs to a polygon when its centre is inside (consistent for shared edges)
            let ys = (poly.ymin - 0.5).ceil().max(0.0) as i32;
            let ye = ((poly.ymax - 0.5).ceil() as i32).min(SH as i32);
            for y in ys..ye {
                let fy = y as f32 + 0.5;
                // find span edges
                let mut xl = f32::MAX;
                let mut xr = f32::MIN;
                let mut al = Vtx::default();
                let mut ar = Vtx::default();
                for i in 0..n {
                    let a = poly.v[i];
                    let b = poly.v[(i + 1) % n];
                    if (a.y <= fy && b.y > fy) || (b.y <= fy && a.y > fy) {
                        let t = (fy - a.y) / (b.y - a.y);
                        let x = a.x + (b.x - a.x) * t;
                        let p = lerp_persp(&a, &b, t);
                        if x < xl { xl = x; al = p; al.x = x; }
                        if x > xr { xr = x; ar = p; ar.x = x; }
                    }
                }
                if xl > xr { continue; }
                let xs = (xl - 0.5).ceil().max(0.0) as i32;
                let xe = ((xr - 0.5).ceil() as i32).min(SW as i32);
                // edge pixels on very thin spans
                let (xs, xe) = if xe <= xs && xl >= 0.0 && xl < SW as f32 { (xl as i32, xl as i32 + 1) } else { (xs, xe) };
                let span = (xr - xl).max(1e-6);
                // values divided by w interpolate linearly across the span
                let (il, ir) = (1.0 / al.w, 1.0 / ar.w);
                let la = [al.r * il, al.g * il, al.b * il, al.s * il, al.t * il];
                let ra = [ar.r * ir, ar.g * ir, ar.b * ir, ar.s * ir, ar.t * ir];
                let t0 = ((xs as f32 + 0.5 - xl) / span).clamp(0.0, 1.0);
                let dt = 1.0 / span;
                let mut t = t0;
                for x in xs..xe.min(SW as i32) {
                    let tc = t.clamp(0.0, 1.0);
                    t += dt;
                    let iw = il + (ir - il) * tc;
                    let w = 1.0 / iw;
                    let idx = y as usize * SW + x as usize;
                    let z = al.z + (ar.z - al.z) * tc;
                    let d = if self.wbuffer {
                        ((w * 4096.0) as i64).clamp(0, 0xFF_FFFF) as u32
                    } else {
                        (((z + 1.0) * 0.5 * 0xFF_FFFF as f32) as i64).clamp(0, 0xFF_FFFF) as u32
                    };
                    // cheap early reject for hidden pixels (shadow masks need the failing ones)
                    if !shadow_mask && !depth_equal && d >= depth[idx] { continue; }
                    let at = |k: usize| (la[k] + (ra[k] - la[k]) * tc) * w;
                    let p = Vtx { x: 0.0, y: 0.0, z, w, r: at(0), g: at(1), b: at(2), s: at(3), t: at(4) };
                    let pass = if depth_equal { d.abs_diff(depth[idx]) <= 0x200 } else { d < depth[idx] };
                    if shadow_mask {
                        if !pass { stencil[idx] = true; }
                        continue;
                    }
                    if !pass { continue; }
                    if shadow {
                        if !stencil[idx] || opaque_id[idx] == polyid { continue; }
                        stencil[idx] = false;
                    }
                    if wire && x != xs && x != xe.min(SW as i32) - 1 && y != ys && y != ye - 1 { continue; }
                    // colour
                    let vr = (p.r.clamp(0.0, 31.0)) as u32;
                    let vg = (p.g.clamp(0.0, 31.0)) as u32;
                    let vb = (p.b.clamp(0.0, 31.0)) as u32;
                    let (mut r, mut g, mut b, mut a) = (vr, vg, vb, palpha);
                    let (mut vr2, mut vg2, mut vb2) = (vr, vg, vb);
                    if mode == 2 && !highlight {
                        let t = toon[(vr as usize) & 31];
                        vr2 = t[0]; vg2 = t[1]; vb2 = t[2];
                        r = vr2; g = vg2; b = vb2;
                    }
                    if let Some(ti) = &tex {
                        let (tc, ta) = ti.sample(&mem, p.s, p.t);
                        if ta == 0 { continue; }
                        let (tr, tg, tb) = (tc & 31, (tc >> 5) & 31, (tc >> 10) & 31);
                        if mode == 1 {
                            r = (tr * ta + vr2 * (31 - ta)) / 31;
                            g = (tg * ta + vg2 * (31 - ta)) / 31;
                            b = (tb * ta + vb2 * (31 - ta)) / 31;
                        } else {
                            r = ((tr * 2 + 1) * (vr2 * 2 + 1) - 1) / 128;
                            g = ((tg * 2 + 1) * (vg2 * 2 + 1) - 1) / 128;
                            b = ((tb * 2 + 1) * (vb2 * 2 + 1) - 1) / 128;
                            a = ((ta + 1) * (palpha + 1) - 1) / 32;
                        }
                    }
                    if mode == 2 && highlight {
                        let t = toon[(vr as usize) & 31];
                        r = (r + t[0]).min(31); g = (g + t[1]).min(31); b = (b + t[2]).min(31);
                    }
                    if a == 0 { continue; }
                    if alpha_test && a <= aref { continue; }
                    let src = (r & 31) | (g & 31) << 5 | (b & 31) << 10;
                    if a < 31 {
                        // translucent pixel
                        if pid[idx] == polyid | 0x80 { continue; }
                        let dst = color[idx];
                        let da = (dst >> 16) & 31;
                        if blending && da > 0 {
                            let mut o = 0;
                            for s in [0, 5, 10] {
                                let sc = (src >> s) & 31;
                                let dc = (dst >> s) & 31;
                                o |= ((sc * (a + 1) + dc * (31 - a)) / 32) << s;
                            }
                            color[idx] = o | a.max(da) << 16;
                        } else {
                            color[idx] = src | a << 16;
                        }
                        pid[idx] = polyid | 0x80;
                        fogged[idx] = fogged[idx] && fog_on;
                        if write_depth_trans { depth[idx] = d; }
                    } else {
                        color[idx] = src | 31 << 16;
                        depth[idx] = d;
                        pid[idx] = polyid;
                        opaque_id[idx] = polyid;
                        fogged[idx] = fog_on;
                    }
                }
            }
        }
        // edge marking: outline opaque polygons where a neighbour belongs to another polygon further away
        if cnt & 0x20 != 0 {
            let edge: Vec<u32> = (0..8).map(|i| u16::from_le_bytes([self.regs[0x30 + i * 2], self.regs[0x31 + i * 2]]) as u32 & 0x7FFF).collect();
            let src = color.clone();
            for y in 0..SH {
                for x in 0..SW {
                    let i = y * SW + x;
                    let id = opaque_id[i];
                    // skip empty pixels and pixels covered by a translucent polygon (water, glass)
                    if id == 0xFF || src[i] >> 16 == 0 || pid[i] & 0x80 != 0 { continue; }
                    let d = depth[i];
                    let mut hit = false;
                    for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                        let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                        if nx < 0 || ny < 0 || nx >= SW as i32 || ny >= SH as i32 { continue; }
                        let j = ny as usize * SW + nx as usize;
                        if opaque_id[j] != id && d < depth[j] { hit = true; break; }
                    }
                    if hit { color[i] = edge[(id >> 3) as usize] | (src[i] & 0x1F_0000); }
                }
            }
        }
        // fog: blend towards the fog colour by depth
        if cnt & 0x80 != 0 {
            let fc = self.r32(0x58);
            let fog_rgb = fc & 0x7FFF;
            let fog_a = (fc >> 16) & 31;
            let offset = u16::from_le_bytes([self.regs[0x5C], self.regs[0x5D]]) as i64 & 0x7FFF;
            let shift = ((cnt >> 8) & 15) as i64;
            let step = (0x400i64 >> shift).max(1);
            let table: Vec<i64> = (0..32).map(|i| (self.regs[0x60 + i] & 0x7F) as i64).collect();
            let alpha_only = cnt & 0x40 != 0;
            for i in 0..SW * SH {
                if !fogged[i] || color[i] >> 16 == 0 { continue; }
                let z = (depth[i] >> 9) as i64;
                let pos = (z - offset) * 32 / (step * 32);
                let frac = ((z - offset) % step).max(0) * 128 / step;
                let dens = if pos < 0 {
                    table[0]
                } else if pos >= 31 {
                    table[31]
                } else {
                    let (a, b) = (table[pos as usize], table[pos as usize + 1]);
                    a + (b - a) * frac / 128
                };
                let dens = if dens >= 127 { 128 } else { dens } as u32;
                let c0 = color[i];
                let mut o = c0 & 0x7FFF;
                if !alpha_only {
                    o = 0;
                    for s in [0, 5, 10] {
                        o |= ((((fog_rgb >> s) & 31) * dens + ((c0 >> s) & 31) * (128 - dens)) / 128) << s;
                    }
                }
                let a = (fog_a * dens + ((c0 >> 16) & 31) * (128 - dens)) / 128;
                color[i] = o | a.max(1) << 16;
            }
        }
        self.color_buf = color;
        self.tex_flat = tex_flat;
        self.pal_flat = pal_flat;
    }
}

impl Gpu3d {
    /// One line of the rendered 3D image: RGB555 | alpha << 16, bit 31 = transparent.
    pub fn line(&self, y: usize, out: &mut [u32; 256]) {
        for x in 0..SW {
            let c = self.color_buf[y * SW + x];
            out[x] = if c >> 16 == 0 { CLEAR } else { c };
        }
    }
}

fn lerp_persp(a: &Vtx, b: &Vtx, t: f32) -> Vtx {
    // perspective-correct interpolation using 1/w
    let (ia, ib) = (1.0 / a.w, 1.0 / b.w);
    let iw = ia + (ib - ia) * t;
    let f = |va: f32, vb: f32| (va * ia * (1.0 - t) + vb * ib * t) / iw;
    Vtx {
        x: a.x + (b.x - a.x) * t,
        y: a.y + (b.y - a.y) * t,
        z: a.z + (b.z - a.z) * t,
        w: 1.0 / iw,
        r: f(a.r, b.r), g: f(a.g, b.g), b: f(a.b, b.b),
        s: f(a.s, b.s), t: f(a.t, b.t),
    }
}

fn clip_plane(v: &[Vtx], plane: usize) -> Vec<Vtx> {
    let dist = |p: &Vtx| -> f32 {
        match plane {
            0 => p.w - p.x,
            1 => p.w + p.x,
            2 => p.w - p.y,
            3 => p.w + p.y,
            4 => p.w - p.z,
            _ => p.w + p.z,
        }
    };
    let mut out = Vec::with_capacity(v.len() + 2);
    for i in 0..v.len() {
        let a = v[i];
        let b = v[(i + 1) % v.len()];
        let (da, db) = (dist(&a), dist(&b));
        if da >= 0.0 { out.push(a); }
        if (da >= 0.0) != (db >= 0.0) {
            let t = da / (da - db);
            out.push(Vtx {
                x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t, z: a.z + (b.z - a.z) * t, w: a.w + (b.w - a.w) * t,
                r: a.r + (b.r - a.r) * t, g: a.g + (b.g - a.g) * t, b: a.b + (b.b - a.b) * t,
                s: a.s + (b.s - a.s) * t, t: a.t + (b.t - a.t) * t,
            });
        }
    }
    out
}

/// Flat copies of texture memory (512 KB) and texture palettes (128 KB).
struct TexMem<'a> { tex: &'a [u8], pal: &'a [u8] }
impl TexMem<'_> {
    #[inline] fn t8(&self, a: u32) -> u8 { self.tex[a as usize & 0x7FFFF] }
    #[inline] fn t16(&self, a: u32) -> u16 { let a = a as usize & 0x7FFFE; u16::from_le_bytes([self.tex[a], self.tex[a + 1]]) }
    #[inline] fn t32(&self, a: u32) -> u32 { self.t16(a) as u32 | (self.t16(a + 2) as u32) << 16 }
    #[inline] fn p16(&self, a: u32) -> u16 { let a = a as usize & 0x1FFFE; u16::from_le_bytes([self.pal[a], self.pal[a + 1]]) }
}

struct TexInfo { addr: u32, w: i32, h: i32, fmt: u32, rep_s: bool, rep_t: bool, flip_s: bool, flip_t: bool, c0_clear: bool, pal: u32 }

impl TexInfo {
    fn new(p: u32, pltt: u32) -> Option<TexInfo> {
        let fmt = (p >> 26) & 7;
        if fmt == 0 { return None; }
        Some(TexInfo {
            addr: (p & 0xFFFF) * 8,
            w: 8 << ((p >> 20) & 7),
            h: 8 << ((p >> 23) & 7),
            fmt,
            rep_s: p & (1 << 16) != 0,
            rep_t: p & (1 << 17) != 0,
            flip_s: p & (1 << 18) != 0,
            flip_t: p & (1 << 19) != 0,
            c0_clear: p & (1 << 29) != 0,
            pal: if fmt == 2 { pltt * 8 } else { pltt * 16 },
        })
    }

    #[inline]
    fn wrap(v: i32, size: i32, rep: bool, flip: bool) -> i32 {
        // texture sizes are powers of two, so wrapping is a mask
        if !rep { return v.clamp(0, size - 1); }
        if flip && v & size != 0 { size - 1 - (v & (size - 1)) } else { v & (size - 1) }
    }

    fn palc(&self, m: &TexMem, idx: u32) -> u32 {
        m.p16(self.pal + idx * 2) as u32 & 0x7FFF
    }

    /// returns (rgb555, alpha 0..31)
    fn sample(&self, m: &TexMem, s: f32, t: f32) -> (u32, u32) {
        let x = Self::wrap(s.floor() as i32, self.w, self.rep_s, self.flip_s) as u32;
        let y = Self::wrap(t.floor() as i32, self.h, self.rep_t, self.flip_t) as u32;
        let w = self.w as u32;
        let i = y * w + x;
        match self.fmt {
            1 => {
                let v = m.t8(self.addr + i) as u32;
                let a = v >> 5;
                (self.palc(m, v & 31), (a * 4 + a / 2))
            }
            2 => {
                let v = (m.t8(self.addr + i / 4) as u32 >> ((i & 3) * 2)) & 3;
                if v == 0 && self.c0_clear { return (0, 0); }
                (self.palc(m, v), 31)
            }
            3 => {
                let v = (m.t8(self.addr + i / 2) as u32 >> ((i & 1) * 4)) & 15;
                if v == 0 && self.c0_clear { return (0, 0); }
                (self.palc(m, v), 31)
            }
            4 => {
                let v = m.t8(self.addr + i) as u32;
                if v == 0 && self.c0_clear { return (0, 0); }
                (self.palc(m, v), 31)
            }
            5 => self.sample_4x4(m, x, y),
            6 => {
                let v = m.t8(self.addr + i) as u32;
                (self.palc(m, v & 7), v >> 3)
            }
            _ => {
                let v = m.t16(self.addr + i * 2) as u32;
                (v & 0x7FFF, if v & 0x8000 != 0 { 31 } else { 0 })
            }
        }
    }

    fn sample_4x4(&self, m: &TexMem, x: u32, y: u32) -> (u32, u32) {
        let blocks_w = self.w as u32 / 4;
        let block = (y / 4) * blocks_w + x / 4;
        let baddr = self.addr + block * 4;
        let bits = m.t32(baddr);
        let texel = (bits >> (((y & 3) * 4 + (x & 3)) * 2)) & 3;
        // palette index data lives in slot 1 (for slot 0 / slot 2 textures)
        let slot = baddr / 0x20000;
        let off = baddr & 0x1FFFF;
        let paddr = 0x20000 + off / 2 + if slot == 2 { 0x10000 } else { 0 };
        let pinfo = m.t16(paddr) as u32;
        let pbase = self.pal + (pinfo & 0x3FFF) * 4;
        let c = |i: u32| m.p16(pbase + i * 2) as u32 & 0x7FFF;
        let mode = pinfo >> 14;
        let mix = |a: u32, b: u32, wa: u32, wb: u32, d: u32| -> u32 {
            let mut o = 0;
            for s in [0, 5, 10] { o |= ((((a >> s) & 31) * wa + ((b >> s) & 31) * wb) / d) << s; }
            o
        };
        match (mode, texel) {
            (_, 0) => (c(0), 31),
            (_, 1) => (c(1), 31),
            (0, 2) | (2, 2) => (c(2), 31),
            (0, 3) | (1, 3) => (0, 0),
            (2, 3) => (c(3), 31),
            (1, 2) => (mix(c(0), c(1), 1, 1, 2), 31),
            (3, 2) => (mix(c(0), c(1), 5, 3, 8), 31),
            _ => (mix(c(0), c(1), 3, 5, 8), 31),
        }
    }
}
