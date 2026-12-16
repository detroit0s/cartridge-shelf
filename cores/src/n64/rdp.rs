//! RDP: the N64's pixel processor, as a software renderer. It runs the command lists the RSP
//! (or the CPU) sends: triangles with shading / texturing / depth, rectangles, texture loads
//! into its 4 KB texture memory, the colour combiner and the blender.

#[derive(Clone, Copy, Default)]
struct Tile {
    fmt: u8,
    size: u8,
    line: u32,
    tmem: u32,
    pal: u8,
    ct: bool,
    mt: bool,
    mask_t: u32,
    shift_t: u32,
    cs: bool,
    ms: bool,
    mask_s: u32,
    shift_s: u32,
    sl: u32,
    tl: u32,
    sh: u32,
    th: u32,
}

#[derive(Clone, Copy, Default)]
struct Rgba { r: i32, g: i32, b: i32, a: i32 }
impl Rgba {
    fn from32(v: u32) -> Self { Rgba { r: (v >> 24) as i32, g: ((v >> 16) & 0xFF) as i32, b: ((v >> 8) & 0xFF) as i32, a: (v & 0xFF) as i32 } }
    fn from16(v: u16) -> Self {
        let c = |x: u16| -> i32 { let x = (x & 31) as i32; (x << 3) | (x >> 2) };
        Rgba { r: c(v >> 11), g: c(v >> 6), b: c(v >> 1), a: if v & 1 != 0 { 255 } else { 0 } }
    }
}

pub struct Rdp {
    tmem: Box<[u8; 4096]>,
    pal: Box<[[Rgba; 256]; 2]>,
    pal_dirty: bool,
    tiles: [Tile; 8],
    other_hi: u32,
    other_lo: u32,
    combine: u64,
    cc: [[u64; 8]; 2], // combiner inputs per cycle: rgb a, b, c, d, alpha a, b, c, d
    uses_tex: [[bool; 2]; 2], // per cycle: does the combiner read texel 0 / texel 1
    pass2: bool, // the second combiner cycle just passes the first one through
    fill: u32,
    fog: Rgba,
    blend: Rgba,
    prim: Rgba,
    env: Rgba,
    prim_lod: i32,
    prim_z: u32,
    prim_dz: u32,
    key_center: Rgba,
    key_scale: Rgba,
    convert: [i32; 6],
    sc: (i32, i32, i32, i32), // scissor in 10.2: xh, yh, xl, yl
    tex_img: (u32, u8, u8, u32), // address, format, size, width
    z_img: u32,
    col_img: (u32, u8, u8, u32),
    leftover: Vec<u64>,
    pub frames_drawn: u64,
    pub stats: [u64; 6], // triangles, shaded pixels, fill pixels, texrect pixels, load bytes, commands
    dbg_flags: u32,
}

const SIZES: [usize; 64] = {
    let mut t = [1usize; 64];
    let mut i = 8;
    while i < 16 {
        let mut n = 4;
        if i & 4 != 0 { n += 8; } // shade
        if i & 2 != 0 { n += 8; } // texture
        if i & 1 != 0 { n += 2; } // z
        t[i] = n;
        i += 1;
    }
    t[0x24] = 2;
    t[0x25] = 2;
    t
};

impl Rdp {
    pub fn new() -> Self {
        Rdp {
            tmem: Box::new([0; 4096]), pal: Box::new([[Rgba::default(); 256]; 2]), pal_dirty: true, tiles: [Tile::default(); 8], other_hi: 0, other_lo: 0, combine: 0, fill: 0,
            fog: Rgba::default(), blend: Rgba::default(), prim: Rgba::default(), env: Rgba::default(), prim_lod: 0, cc: [[0; 8]; 2], uses_tex: [[true; 2]; 2], pass2: false,
            prim_z: 0, prim_dz: 0, key_center: Rgba::default(), key_scale: Rgba::default(), convert: [0; 6],
            sc: (0, 0, 320 << 2, 240 << 2), tex_img: (0, 0, 0, 0), z_img: 0, col_img: (0, 0, 2, 320), leftover: Vec::new(),
            frames_drawn: 0, stats: [0; 6], dbg_flags: Self::dbg_flags(),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn dbg_flags() -> u32 { std::env::var("N64_RDPDBG").ok().and_then(|s| s.parse().ok()).unwrap_or(0) }
    #[cfg(target_arch = "wasm32")]
    fn dbg_flags() -> u32 { 0 }

    /// A new command buffer starts: commands never span two buffers.
    pub fn new_buffer(&mut self) { self.leftover.clear(); }

    /// Run a list of command words; returns true when a SYNC_FULL was seen (DP interrupt).
    pub fn run(&mut self, words: &[u64], ram: &mut [u8]) -> bool {
        let mut buf = std::mem::take(&mut self.leftover);
        buf.extend_from_slice(words);
        let mut i = 0;
        let mut full = false;
        while i < buf.len() {
            let w0 = buf[i];
            let cmd = ((w0 >> 56) & 0x3F) as usize;
            let n = SIZES[cmd];
            if i + n > buf.len() { break; }
            #[cfg(not(target_arch = "wasm32"))]
            let t0 = std::time::Instant::now();
            if self.command(&buf[i..i + n], ram) { full = true; }
            #[cfg(not(target_arch = "wasm32"))]
            {
                let el = t0.elapsed().as_nanos() as u64;
                let k = match cmd { 0x08..=0x0F => 0, 0x24 | 0x25 => 1, 0x33 | 0x34 | 0x30 => 2, 0x36 => 3, _ => 4 };
                TIMES.with(|t| { let mut v = t.get(); v[k] += el; t.set(v); });
            }
            i += n;
        }
        self.leftover = buf[i..].to_vec();
        full
    }

    fn command(&mut self, w: &[u64], ram: &mut [u8]) -> bool {
        self.stats[5] += 1;
        let w0 = w[0];
        let cmd = ((w0 >> 56) & 0x3F) as u8;
        match cmd {
            0x08..=0x0F => self.triangle(w, cmd, ram),
            0x24 | 0x25 => self.tex_rect(w0, w[1], cmd == 0x25, ram),
            0x29 => return true,
            0x2A => { self.key_center.g = ((w0 >> 24) & 0xFF) as i32; self.key_scale.g = ((w0 >> 16) & 0xFF) as i32; self.key_center.b = ((w0 >> 8) & 0xFF) as i32; self.key_scale.b = (w0 & 0xFF) as i32; }
            0x2B => { self.key_center.r = ((w0 >> 8) & 0xFF) as i32; self.key_scale.r = (w0 & 0xFF) as i32; }
            0x2C => {
                let v = w0 & 0x3F_FFFF_FFFF_FFFF;
                for k in 0..6 { self.convert[k] = (((v >> (45 - k * 9)) & 0x1FF) as i32) << 23 >> 23; }
            }
            0x2D => {
                self.sc = (((w0 >> 44) & 0xFFF) as i32, ((w0 >> 32) & 0xFFF) as i32, ((w0 >> 12) & 0xFFF) as i32, (w0 & 0xFFF) as i32);
            }
            0x2E => { self.prim_z = ((w0 >> 16) & 0xFFFF) as u32; self.prim_dz = (w0 & 0xFFFF) as u32; }
            0x2F => { self.other_hi = ((w0 >> 32) & 0x00FF_FFFF) as u32; self.other_lo = w0 as u32; }
            0x30 => self.load_tlut(w0, ram),
            0x32 => {
                let t = &mut self.tiles[((w0 >> 24) & 7) as usize];
                t.sl = ((w0 >> 44) & 0xFFF) as u32;
                t.tl = ((w0 >> 32) & 0xFFF) as u32;
                t.sh = ((w0 >> 12) & 0xFFF) as u32;
                t.th = (w0 & 0xFFF) as u32;
            }
            0x33 => self.load_block(w0, ram),
            0x34 => self.load_tile(w0, ram),
            0x35 => {
                let t = &mut self.tiles[((w0 >> 24) & 7) as usize];
                t.fmt = ((w0 >> 53) & 7) as u8;
                t.size = ((w0 >> 51) & 3) as u8;
                t.line = ((w0 >> 41) & 0x1FF) as u32;
                t.tmem = ((w0 >> 32) & 0x1FF) as u32;
                t.pal = ((w0 >> 20) & 0xF) as u8;
                t.ct = (w0 >> 19) & 1 != 0;
                t.mt = (w0 >> 18) & 1 != 0;
                t.mask_t = ((w0 >> 14) & 0xF) as u32;
                t.shift_t = ((w0 >> 10) & 0xF) as u32;
                t.cs = (w0 >> 9) & 1 != 0;
                t.ms = (w0 >> 8) & 1 != 0;
                t.mask_s = ((w0 >> 4) & 0xF) as u32;
                t.shift_s = (w0 & 0xF) as u32;
            }
            0x36 => {
                let xl = ((w0 >> 44) & 0xFFF) as i32;
                let yl = ((w0 >> 32) & 0xFFF) as i32;
                let xh = ((w0 >> 12) & 0xFFF) as i32;
                let yh = (w0 & 0xFFF) as i32;
                self.fill_rect(xh, yh, xl, yl, ram);
            }
            0x37 => self.fill = w0 as u32,
            0x38 => self.fog = Rgba::from32(w0 as u32),
            0x39 => self.blend = Rgba::from32(w0 as u32),
            0x3A => { self.prim = Rgba::from32(w0 as u32); self.prim_lod = ((w0 >> 32) & 0xFF) as i32; }
            0x3B => self.env = Rgba::from32(w0 as u32),
            0x3C => {
                let c = w0 & 0x00FF_FFFF_FFFF_FFFF;
                self.combine = c;
                self.cc = [
                    [(c >> 52) & 15, (c >> 28) & 15, (c >> 47) & 31, (c >> 15) & 7, (c >> 44) & 7, (c >> 12) & 7, (c >> 41) & 7, (c >> 9) & 7],
                    [(c >> 37) & 15, (c >> 24) & 15, (c >> 32) & 31, (c >> 6) & 7, (c >> 21) & 7, (c >> 3) & 7, (c >> 18) & 7, c & 7],
                ];
                {
                    // (A - B) * C + D with A == B and D = "combined", for colour and alpha
                    let k = self.cc[1];
                    self.pass2 = k[0] == k[1] && k[3] == 0 && k[4] == k[5] && k[7] == 0;
                }
                for cyc in 0..2 {
                    let k = self.cc[cyc];
                    let rgb_c = |n: u64, t: u64| n == t || n == t + 7; // C also has texel alphas (8, 9)
                    for (ti, t) in [(0usize, 1u64), (1, 2)] {
                        self.uses_tex[cyc][ti] = k[0] == t || k[1] == t || rgb_c(k[2], t) || k[3] == t || k[4] == t || k[5] == t || k[6] == t || k[7] == t;
                    }
                }
            }
            0x3D => self.tex_img = ((w0 & 0x03FF_FFFF) as u32, ((w0 >> 53) & 7) as u8, ((w0 >> 51) & 3) as u8, ((w0 >> 32) & 0x3FF) as u32 + 1),
            0x3E => self.z_img = (w0 & 0x03FF_FFFF) as u32,
            0x3F => {
                self.col_img = ((w0 & 0x03FF_FFFF) as u32, ((w0 >> 53) & 7) as u8, ((w0 >> 51) & 3) as u8, ((w0 >> 32) & 0x3FF) as u32 + 1);
                self.frames_drawn += 1;
            }
            _ => {}
        }
        false
    }

    fn cycle_type(&self) -> u32 { (self.other_hi >> 20) & 3 }

    // ------------------------------------------------------------------ texture loads
    fn img_texel_bytes(&self) -> usize { match self.tex_img.2 { 0 => 0, 1 => 1, 2 => 2, _ => 4 } }

    fn load_block(&mut self, w0: u64, ram: &[u8]) {
        self.pal_dirty = true;
        super::prof::set(11);
        let tile = self.tiles[((w0 >> 24) & 7) as usize];
        let sl = ((w0 >> 44) & 0xFFF) as usize;
        let tl = ((w0 >> 32) & 0xFFF) as usize;
        let sh = ((w0 >> 12) & 0xFFF) as usize;
        let dxt = (w0 & 0xFFF) as u32;
        let bpt = self.img_texel_bytes().max(1);
        let half = self.tex_img.2 == 0;
        let texels = sh.saturating_sub(sl) + 1;
        let bytes = if half { (texels + 1) / 2 } else { texels * bpt };
        let src = self.tex_img.0 as usize + (tl * self.tex_img.3 as usize + sl) * bpt;
        let words = (bytes + 7) / 8;
        let tmem_base = tile.tmem as usize * 8;
        let mut t_acc: u32 = 0;
        for wi in 0..words {
            let odd = (t_acc >> 11) & 1 != 0;
            for b in 0..8 {
                let v = ram.get((src + wi * 8 + b) & 0x7F_FFFF).copied().unwrap_or(0);
                let mut dst = wi * 8 + b;
                if odd { dst ^= 4; }
                if tile.size == 3 {
                    // 32-bit: red/green halves low, blue/alpha halves in the upper 2 KB
                    let pix = dst / 4;
                    let within = dst & 3;
                    let addr = tmem_base + pix * 2 + (within & 1);
                    if within < 2 { self.tmem[addr & 0x7FF] = v; } else { self.tmem[(addr & 0x7FF) | 0x800] = v; }
                } else {
                    self.tmem[(tmem_base + dst) & 0xFFF] = v;
                }
            }
            t_acc = t_acc.wrapping_add(dxt);
        }
    }

    fn load_tile(&mut self, w0: u64, ram: &[u8]) {
        self.pal_dirty = true;
        super::prof::set(11);
        let ti = ((w0 >> 24) & 7) as usize;
        let sl = (((w0 >> 44) & 0xFFF) >> 2) as usize;
        let tl = (((w0 >> 32) & 0xFFF) >> 2) as usize;
        let sh = (((w0 >> 12) & 0xFFF) >> 2) as usize;
        let th = ((w0 & 0xFFF) >> 2) as usize;
        {
            let t = &mut self.tiles[ti];
            t.sl = ((w0 >> 44) & 0xFFF) as u32;
            t.tl = ((w0 >> 32) & 0xFFF) as u32;
            t.sh = ((w0 >> 12) & 0xFFF) as u32;
            t.th = (w0 & 0xFFF) as u32;
        }
        let tile = self.tiles[ti];
        let (img, _, isz, iw) = self.tex_img;
        let bpt_x2 = match isz { 0 => 1, 1 => 2, 2 => 4, _ => 8 }; // bytes per texel x 2
        let line_bytes = tile.line as usize * 8;
        for t in tl..=th {
            let row = t - tl;
            let odd = row & 1 != 0;
            let src_row = img as usize + (t * iw as usize * bpt_x2) / 2;
            let n_bytes = ((sh.saturating_sub(sl) + 1) * bpt_x2 + 1) / 2;
            let src = src_row + (sl * bpt_x2) / 2;
            for b in 0..n_bytes {
                let v = ram.get((src + b) & 0x7F_FFFF).copied().unwrap_or(0);
                if tile.size == 3 {
                    let pix = b / 4;
                    let within = b & 3;
                    let mut addr = tile.tmem as usize * 8 + row * line_bytes + pix * 2 + (within & 1);
                    if odd { addr ^= 4; }
                    if within < 2 { self.tmem[addr & 0x7FF] = v; } else { self.tmem[(addr & 0x7FF) | 0x800] = v; }
                } else {
                    let mut addr = tile.tmem as usize * 8 + row * line_bytes + b;
                    if odd { addr ^= 4; }
                    self.tmem[addr & 0xFFF] = v;
                }
            }
        }
    }

    fn load_tlut(&mut self, w0: u64, ram: &[u8]) {
        self.pal_dirty = true;
        let tile = self.tiles[((w0 >> 24) & 7) as usize];
        let sl = (((w0 >> 44) & 0xFFF) >> 2) as usize;
        let tl = (((w0 >> 32) & 0xFFF) >> 2) as usize;
        let sh = (((w0 >> 12) & 0xFFF) >> 2) as usize;
        let src = self.tex_img.0 as usize + (tl * self.tex_img.3 as usize + sl) * 2;
        for k in 0..=(sh.saturating_sub(sl)) {
            let a = (src + k * 2) & 0x7F_FFFF;
            let (hi, lo) = (ram.get(a).copied().unwrap_or(0), ram.get(a + 1).copied().unwrap_or(0));
            let d = (tile.tmem as usize * 8 + k * 8) & 0xFFF;
            if d + 1 < 4096 { self.tmem[d] = hi; self.tmem[d + 1] = lo; }
        }
    }

    // ------------------------------------------------------------------ texture sampling
    #[inline]
    fn tlut(&self, idx: usize) -> Rgba { self.pal[((self.other_hi >> 14) & 1) as usize][idx & 0xFF] }

    /// Decode both palette forms (RGBA16, IA16) from the upper TMEM after a texture load.
    fn refresh_pal(&mut self) {
        if !self.pal_dirty { return; }
        self.pal_dirty = false;
        for i in 0..256 {
            let a = 0x800 + i * 8;
            let v = (self.tmem[a] as u16) << 8 | self.tmem[a + 1] as u16;
            self.pal[0][i] = Rgba::from16(v);
            let y = (v >> 8) as i32;
            self.pal[1][i] = Rgba { r: y, g: y, b: y, a: (v & 0xFF) as i32 };
        }
    }

    /// How texels of a tile are stored, decided once per sample.
    fn tex_kind(&self, t: &Tile) -> u8 {
        let tlut_on = self.other_hi & (1 << 15) != 0;
        match (t.size, t.fmt) {
            (3, _) => K_RGBA32,
            (2, 3) => K_IA16,
            (2, 2) if tlut_on => K_CI16,
            (2, _) => K_RGBA16,
            (1, f) if tlut_on || f == 2 => K_CI8,
            (1, 3) => K_IA8,
            (1, _) => K_I8,
            (0, f) if tlut_on || f == 2 => K_CI4,
            (0, 3) => K_IA4,
            (0, _) => K_I4,
            _ => K_NONE,
        }
    }

    #[inline]
    fn texel_k(&self, kind: u8, t: &Tile, s: i32, tt: i32) -> Rgba {
        let row = t.tmem as usize * 8 + tt as usize * t.line as usize * 8;
        let x = if tt & 1 != 0 { 4 } else { 0 }; // odd rows: 32-bit words swapped
        let m = &self.tmem;
        let rd = |a: usize| m[a & 0xFFF];
        match kind {
            K_RGBA32 => {
                let a = ((row + s as usize * 2) ^ x) & 0x7FF;
                Rgba { r: rd(a) as i32, g: rd(a + 1) as i32, b: rd(a | 0x800) as i32, a: rd((a + 1) | 0x800) as i32 }
            }
            K_RGBA16 | K_IA16 | K_CI16 => {
                let a = (row + s as usize * 2) ^ x;
                let v = (rd(a) as u16) << 8 | rd(a + 1) as u16;
                match kind {
                    K_RGBA16 => Rgba::from16(v),
                    K_IA16 => { let i = (v >> 8) as i32; Rgba { r: i, g: i, b: i, a: (v & 0xFF) as i32 } }
                    _ => self.tlut((v >> 8) as usize),
                }
            }
            K_CI8 => self.tlut(rd((row + s as usize) ^ x) as usize),
            K_IA8 => { let v = rd((row + s as usize) ^ x); let i = ((v >> 4) * 17) as i32; Rgba { r: i, g: i, b: i, a: ((v & 15) * 17) as i32 } }
            K_I8 => { let i = rd((row + s as usize) ^ x) as i32; Rgba { r: i, g: i, b: i, a: i } }
            K_CI4 | K_IA4 | K_I4 => {
                let byte = rd((row + (s as usize >> 1)) ^ x);
                let n = if s & 1 == 0 { byte >> 4 } else { byte & 15 };
                match kind {
                    K_CI4 => self.tlut(((t.pal as usize) << 4) | n as usize),
                    K_IA4 => { let i = ((n >> 1) * 36) as i32; Rgba { r: i, g: i, b: i, a: if n & 1 != 0 { 255 } else { 0 } } }
                    _ => { let i = (n * 17) as i32; Rgba { r: i, g: i, b: i, a: i } }
                }
            }
            _ => Rgba::default(),
        }
    }

    /// Wrap / mirror / clamp one texture coordinate (integer texels relative to the tile).
    #[inline]
    fn coord(v: i32, mask: u32, mirror: bool, clamp: bool, max: i32) -> i32 {
        let mut v = v;
        if clamp { v = v.clamp(0, max); }
        if mask != 0 {
            let m = (1i32 << mask) - 1;
            if mirror && (v >> mask) & 1 != 0 { v = m - (v & m); } else { v &= m; }
        }
        v
    }

    /// Sample a tile at s / t in 10.5 fixed point (already divided for perspective).
    fn sample(&self, ti: usize, s: i32, t: i32) -> Rgba { self.sample_s(&self.samp(ti), s, t) }

    #[inline]
    fn sample_s(&self, sp: &Samp, s: i32, t: i32) -> Rgba {
        let tile = &self.tiles[sp.ti];
        let shift = |v: i32, sh: u32| -> i32 { if sh == 0 { v } else if sh <= 10 { v >> sh } else { v << (16 - sh) } };
        let s = shift(s, sp.shift_s) - sp.sl3;
        let t = shift(t, sp.shift_t) - sp.tl3;
        let kind = sp.kind;
        if !sp.bilinear {
            let si = Self::coord(s >> 5, sp.mask_s, sp.ms, sp.clamp_s, sp.max_s);
            let tj = Self::coord(t >> 5, sp.mask_t, sp.mt, sp.clamp_t, sp.max_t);
            return self.texel_k(kind, tile, si, tj);
        }
        let (s0, t0) = ((s - 16) >> 5, (t - 16) >> 5);
        let (fs, ft) = ((s - 16) & 31, (t - 16) & 31);
        let sa = Self::coord(s0, sp.mask_s, sp.ms, sp.clamp_s, sp.max_s);
        let sb = Self::coord(s0 + 1, sp.mask_s, sp.ms, sp.clamp_s, sp.max_s);
        let ta = Self::coord(t0, sp.mask_t, sp.mt, sp.clamp_t, sp.max_t);
        let tb = Self::coord(t0 + 1, sp.mask_t, sp.mt, sp.clamp_t, sp.max_t);
        // the N64's 3-point filter: the texel triangle the sample point falls in
        let b = self.texel_k(kind, tile, sb, ta);
        let c = self.texel_k(kind, tile, sa, tb);
        let (base, fx, fy) = if fs + ft < 32 {
            (self.texel_k(kind, tile, sa, ta), fs, ft)
        } else {
            (self.texel_k(kind, tile, sb, tb), 32 - fs, 32 - ft)
        };
        let (hx, hy) = if fs + ft < 32 { (b, c) } else { (c, b) };
        let mix = |o: i32, x: i32, y: i32| -> i32 { o + (((x - o) * fx + (y - o) * fy + 16) >> 5) };
        Rgba { r: mix(base.r, hx.r, hy.r), g: mix(base.g, hx.g, hy.g), b: mix(base.b, hx.b, hy.b), a: mix(base.a, hx.a, hy.a) }
    }

    // ------------------------------------------------------------------ combiner / blender
    fn combine_cycle(&self, cyc: usize, comb: Rgba, t0: Rgba, t1: Rgba, shade: Rgba) -> Rgba {
        let k = &self.cc[cyc];
        let (sa_r, sb_r, mul_r, add_r, sa_a, sb_a, mul_a, add_a) = (k[0], k[1], k[2], k[3], k[4], k[5], k[6], k[7]);
        let one = Rgba { r: 255, g: 255, b: 255, a: 255 };
        let zero = Rgba::default();
        let pick = |n: u64| -> Rgba {
            match n { 0 => comb, 1 => t0, 2 => t1, 3 => self.prim, 4 => shade, 5 => self.env, _ => zero }
        };
        let a = match sa_r { 6 => one, 7 => zero, n => pick(n) };
        let b = match sb_r { 6 => self.key_center, 7 => zero, n => pick(n) };
        let splat = |v: i32| Rgba { r: v, g: v, b: v, a: v };
        let cm = match mul_r {
            0..=5 => pick(mul_r),
            6 => self.key_scale,
            7 => splat(comb.a),
            8 => splat(t0.a),
            9 => splat(t1.a),
            10 => splat(self.prim.a),
            11 => splat(shade.a),
            12 => splat(self.env.a),
            13 => splat(0),
            14 => splat(self.prim_lod),
            _ => zero,
        };
        let d = match add_r { 6 => one, 7 => zero, n => pick(n) };
        let pa = |n: u64| -> i32 { match n { 0 => comb.a, 1 => t0.a, 2 => t1.a, 3 => self.prim.a, 4 => shade.a, 5 => self.env.a, 6 => 255, _ => 0 } };
        let aa = pa(sa_a);
        let ab = pa(sb_a);
        let ac = match mul_a { 0 => 0, 6 => self.prim_lod, 7 => 0, n => pa(n) };
        let ad = pa(add_a);
        let f = |a: i32, b: i32, c: i32, d: i32| -> i32 { (((a - b) * (c + (c >> 7))) + (d << 8) + 128) >> 8 };
        Rgba {
            r: f(a.r, b.r, cm.r, d.r).clamp(0, 255),
            g: f(a.g, b.g, cm.g, d.g).clamp(0, 255),
            b: f(a.b, b.b, cm.b, d.b).clamp(0, 255),
            a: f(aa, ab, ac, ad).clamp(0, 255),
        }
    }

    fn blend_cycle(&self, cyc: usize, pix: Rgba, mem: Rgba, shade_a: i32) -> Rgba {
        let lo = self.other_lo;
        let sh = if cyc == 0 { 0 } else { 2 };
        let m1a = (lo >> (30 - sh)) & 3;
        let m1b = (lo >> (26 - sh)) & 3;
        let m2a = (lo >> (22 - sh)) & 3;
        let m2b = (lo >> (18 - sh)) & 3;
        let col = |n: u32| match n { 0 => pix, 1 => mem, 2 => self.blend, _ => self.fog };
        let p = col(m1a);
        let m = col(m2a);
        let a = match m1b { 0 => pix.a, 1 => self.fog.a, 2 => shade_a, _ => 0 };
        let b = match m2b { 0 => 255 - a, 1 => mem.a, 2 => 255, _ => 0 };
        let sum = a + b;
        if sum == 255 {
            // the usual case (b = 1 - a): a constant divisor the compiler turns into a multiply
            let mixc = |x: i32, y: i32| (x * a + y * b) / 255;
            return Rgba { r: mixc(p.r, m.r), g: mixc(p.g, m.g), b: mixc(p.b, m.b), a: pix.a };
        }
        let sum = sum.max(1);
        let mixc = |x: i32, y: i32| (x * a + y * b) / sum;
        Rgba { r: mixc(p.r, m.r), g: mixc(p.g, m.g), b: mixc(p.b, m.b), a: pix.a }
    }

    // ------------------------------------------------------------------ framebuffer access
    fn read_pixel(&self, ram: &[u8], x: i32, y: i32) -> Rgba {
        let (base, _, size, width) = self.col_img;
        let i = (y as u32 * width + x as u32) as usize;
        if size == 3 {
            let a = (base as usize + i * 4) & 0x7F_FFFC;
            Rgba::from32(u32::from_be_bytes([ram[a], ram[a + 1], ram[a + 2], ram[a + 3]]))
        } else {
            let a = (base as usize + i * 2) & 0x7F_FFFE;
            let mut c = Rgba::from16((ram[a] as u16) << 8 | ram[a + 1] as u16);
            c.a = 255;
            c
        }
    }
    fn write_pixel(&self, ram: &mut [u8], x: i32, y: i32, c: Rgba) {
        let (base, _, size, width) = self.col_img;
        let i = (y as u32 * width + x as u32) as usize;
        if size == 3 {
            let a = (base as usize + i * 4) & 0x7F_FFFC;
            ram[a] = c.r as u8; ram[a + 1] = c.g as u8; ram[a + 2] = c.b as u8; ram[a + 3] = c.a as u8;
        } else {
            let a = (base as usize + i * 2) & 0x7F_FFFE;
            let v = ((c.r as u16 >> 3) << 11) | ((c.g as u16 >> 3) << 6) | ((c.b as u16 >> 3) << 1) | (c.a > 0) as u16;
            ram[a] = (v >> 8) as u8; ram[a + 1] = v as u8;
        }
    }
    fn zbuf(&self, ram: &[u8], x: i32, y: i32) -> u32 {
        let a = (self.z_img as usize + (y as u32 * self.col_img.3 + x as u32) as usize * 2) & 0x7F_FFFE;
        (ram[a] as u32) << 8 | ram[a + 1] as u32
    }
    fn set_zbuf(&self, ram: &mut [u8], x: i32, y: i32, z: u32) {
        let a = (self.z_img as usize + (y as u32 * self.col_img.3 + x as u32) as usize * 2) & 0x7F_FFFE;
        ram[a] = (z >> 8) as u8; ram[a + 1] = z as u8;
    }

    /// Pixel bounds of the scissor box (inclusive start, exclusive end).
    fn clip(&self) -> (i32, i32, i32, i32) {
        let (xh, yh, xl, yl) = self.sc;
        (xh >> 2, yh >> 2, ((xl + 3) >> 2).min(self.col_img.3 as i32), (yl + 3) >> 2)
    }

    fn in_scissor(&self, x: i32, y: i32) -> bool {
        let (xh, yh, xl, yl) = self.sc;
        x * 4 >= xh && x * 4 < xl && y * 4 >= yh && y * 4 < yl && (x as u32) < self.col_img.3
    }

    /// Everything about a tile the sampler needs, worked out once per primitive.
    fn samp(&self, ti: usize) -> Samp {
        let t = &self.tiles[ti & 7];
        Samp {
            ti: ti & 7,
            shift_s: t.shift_s, shift_t: t.shift_t,
            sl3: (t.sl as i32) << 3, tl3: (t.tl as i32) << 3,
            max_s: ((t.sh as i32 - t.sl as i32) >> 2).max(0), max_t: ((t.th as i32 - t.tl as i32) >> 2).max(0),
            clamp_s: t.cs || t.mask_s == 0, clamp_t: t.ct || t.mask_t == 0,
            mask_s: t.mask_s, mask_t: t.mask_t, ms: t.ms, mt: t.mt,
            kind: self.tex_kind(t),
            bilinear: self.other_hi & (1 << 13) != 0 && self.cycle_type() < 2,
        }
    }

    /// The pixel pipeline's settings for one primitive.
    fn pipe(&self, ti: usize) -> Pipe {
        let lo = self.other_lo;
        let two = self.cycle_type() == 1;
        let u = &self.uses_tex;
        Pipe {
            z_cmp: lo & (1 << 4) != 0 && self.z_img != 0,
            z_upd: lo & (1 << 5) != 0 && self.z_img != 0,
            z_prim: lo & (1 << 2) != 0,
            decal: (lo >> 10) & 3 == 3,
            alpha_cmp: lo & 1 != 0,
            cvg_alpha: lo & (1 << 13) != 0,
            blend: (lo & (1 << 14) != 0 || lo & (1 << 6) != 0) && self.dbg_flags & 2 == 0,
            two,
            need0: u[0][0] || (two && u[1][0]) || (!two && u[0][1]),
            need1: two && (u[0][1] || u[1][1]),
            samp: [self.samp(ti), self.samp(ti + 1)],
        }
    }

    /// Shade one pixel through the combiner, depth test and blender, then store it.
    #[allow(clippy::too_many_arguments)]
    fn shade_pixel(&self, p: &Pipe, ram: &mut [u8], x: i32, y: i32, shade: Rgba, tex: Option<(i32, i32)>, z: u32) {
        #[cfg(not(target_arch = "wasm32"))]
        STATS_PX.with(|c| c.set(c.get() + 1));
        if self.dbg_flags & 8 != 0 { return; }
        let z = if p.z_prim { self.prim_z << 1 } else { z };
        if p.z_cmp {
            let old = self.zbuf(ram, x, y);
            let pass = if p.decal { z <= old.saturating_add(0x80) } else { z <= old };
            if !pass { return; }
        }
        super::prof::set(6);
        let (t0, t1) = match tex {
            Some((s, t)) if self.dbg_flags & 1 == 0 => {
                let a = if p.need0 { self.sample_s(&p.samp[0], s, t) } else { Rgba::default() };
                let b = if p.need1 { self.sample_s(&p.samp[1], s, t) } else { a };
                (a, b)
            }
            _ => (Rgba::default(), Rgba::default()),
        };
        super::prof::set(7);
        let mut c = self.combine_cycle(0, Rgba::default(), t0, t1, shade);
        if p.two && !self.pass2 { c = self.combine_cycle(1, c, t0, t1, shade); }
        super::prof::set(8);
        if p.alpha_cmp && c.a < self.blend.a.max(1) { return; }
        if p.cvg_alpha && c.a < 8 { return; }
        let mut out = c;
        if p.blend {
            let mem = self.read_pixel(ram, x, y);
            if p.two {
                let first = self.blend_cycle(0, c, mem, shade.a);
                out = self.blend_cycle(1, first, mem, shade.a);
            } else {
                out = self.blend_cycle(1, c, mem, shade.a);
            }
            out.a = c.a;
        } else if p.two {
            let first = self.blend_cycle(0, c, Rgba::default(), shade.a);
            // first-cycle fog etc.; the second cycle normally passes the pixel through
            out = Rgba { a: c.a, ..first };
        }
        self.write_pixel(ram, x, y, out);
        if p.z_upd { self.set_zbuf(ram, x, y, z.min(0xFFFF)); }
    }

    // ------------------------------------------------------------------ primitives
    fn fill_rect(&mut self, xh: i32, yh: i32, xl: i32, yl: i32, ram: &mut [u8]) {
        self.refresh_pal();
        super::prof::set(9);
        #[cfg(not(target_arch = "wasm32"))]
        if self.col_img.0 < 0x1000 && std::env::var_os("N64_WATCH").is_some() { eprintln!("fill at col_img {:06X} rect {},{}-{},{} fill={:08X} cycle={}", self.col_img.0, xh, yh, xl, yl, self.fill, self.cycle_type()); }
        let pipe = self.pipe(0);
        let ct = self.cycle_type();
        let (x0, y0) = (xh >> 2, yh >> 2);
        let (mut x1, mut y1) = (xl >> 2, yl >> 2);
        if ct >= 2 { x1 += 1; y1 += 1; }
        let (cx0, cy0, cx1, cy1) = self.clip();
        for y in y0.max(cy0).max(0)..y1.min(cy1) {
            for x in x0.max(cx0).max(0)..x1.min(cx1) {
                if ct == 3 {
                    let (base, _, size, width) = self.col_img;
                    let i = (y as u32 * width + x as u32) as usize;
                    if size == 3 {
                        let a = (base as usize + i * 4) & 0x7F_FFFC;
                        ram[a..a + 4].copy_from_slice(&self.fill.to_be_bytes());
                    } else {
                        let a = (base as usize + i * 2) & 0x7F_FFFE;
                        let v = if x & 1 == 0 { (self.fill >> 16) as u16 } else { self.fill as u16 };
                        ram[a] = (v >> 8) as u8;
                        ram[a + 1] = v as u8;
                    }
                } else {
                    self.shade_pixel(&pipe, ram, x, y, Rgba::default(), None, self.prim_z << 1);
                }
            }
        }
    }

    fn tex_rect(&mut self, w0: u64, w1: u64, flip: bool, ram: &mut [u8]) {
        self.refresh_pal();
        super::prof::set(10);
        let xl = ((w0 >> 44) & 0xFFF) as i32;
        let yl = ((w0 >> 32) & 0xFFF) as i32;
        let ti = ((w0 >> 24) & 7) as usize;
        let xh = ((w0 >> 12) & 0xFFF) as i32;
        let yh = (w0 & 0xFFF) as i32;
        let s = ((w1 >> 48) & 0xFFFF) as i16 as i32;
        let t = ((w1 >> 32) & 0xFFFF) as i16 as i32;
        let mut dsdx = ((w1 >> 16) & 0xFFFF) as i16 as i32;
        let dtdy = (w1 & 0xFFFF) as i16 as i32;
        let pipe = self.pipe(ti);
        let ct = self.cycle_type();
        let copy = ct == 2;
        if copy { dsdx >>= 2; }
        let (x0, y0) = (xh >> 2, yh >> 2);
        let (mut x1, mut y1) = ((xl + 3) >> 2, (yl + 3) >> 2);
        if ct >= 2 { x1 = (xl >> 2) + 1; y1 = (yl >> 2) + 1; }
        let (cx0, cy0, cx1, cy1) = self.clip();
        for y in y0.max(cy0).max(0)..y1.min(cy1) {
            for x in x0.max(cx0).max(0)..x1.min(cx1) {
                let (dx, dy) = (x - x0, y - y0);
                let (ss, tt) = if flip { (s + dsdx * dy / 32, t + dtdy * dx / 32) } else { (s + dsdx * dx / 32, t + dtdy * dy / 32) };
                if copy {
                    let c = self.sample(ti, ss, tt);
                    if self.other_lo & 1 != 0 && c.a == 0 { continue; }
                    self.write_pixel(ram, x, y, c);
                } else {
                    self.shade_pixel(&pipe, ram, x, y, Rgba::default(), Some((ss, tt)), self.prim_z << 1);
                }
            }
        }
    }

    fn triangle(&mut self, w: &[u64], cmd: u8, ram: &mut [u8]) {
        self.refresh_pal();
        super::prof::set(5);
        self.stats[0] += 1;
        let shade = cmd & 4 != 0;
        let tex = cmd & 2 != 0;
        let zbuf = cmd & 1 != 0;
        let w0 = w[0];
        let left = (w0 >> 55) & 1 != 0;
        let ti = ((w0 >> 48) & 7) as usize;
        let yl = ((w0 >> 32) & 0x3FFF) as i32;
        let ym = ((w0 >> 16) & 0x3FFF) as i32;
        let yh = (w0 & 0x3FFF) as i32;
        let s14 = |v: i32| (v << 18) >> 18;
        let (yl, ym, yh) = (s14(yl), s14(ym), s14(yh));
        let f = |v: u64| (v as u32) as i32 as f32 / 65536.0;
        let xl = f(w[1] >> 32); let dxldy = f(w[1]);
        let xh = f(w[2] >> 32); let dxhdy = f(w[2]);
        let xm = f(w[3] >> 32); let dxmdy = f(w[3]);
        let mut idx = 4;
        // attribute = base + de * (y - y_top) + dx * (x - x_major)
        let mut sh = [[0f32; 3]; 4]; // r,g,b,a: [base, dx, de]
        if shade {
            let c = &w[idx..idx + 8];
            for k in 0..4 {
                let hi = |word: u64| -> i32 { ((word >> (48 - 16 * k)) & 0xFFFF) as i32 };
                let lo = |word: u64| -> u32 { ((word >> (48 - 16 * k)) & 0xFFFF) as u32 };
                let comb = |h: u64, l: u64| -> f32 { (((hi(h) << 16) as u32 | lo(l)) as i32) as f32 / 65536.0 };
                sh[k] = [comb(c[0], c[2]), comb(c[1], c[3]), comb(c[4], c[6])];
            }
            idx += 8;
        }
        let mut tx = [[0f32; 3]; 3]; // s, t, w
        if tex {
            let c = &w[idx..idx + 8];
            for k in 0..3 {
                let hi = |word: u64| -> i32 { ((word >> (48 - 16 * k)) & 0xFFFF) as i32 };
                let lo = |word: u64| -> u32 { ((word >> (48 - 16 * k)) & 0xFFFF) as u32 };
                let comb = |h: u64, l: u64| -> f32 { (((hi(h) << 16) as u32 | lo(l)) as i32) as f32 / 65536.0 };
                tx[k] = [comb(c[0], c[2]), comb(c[1], c[3]), comb(c[4], c[6])];
            }
            idx += 8;
        }
        let mut zc = [0f32; 3];
        if zbuf {
            let c = &w[idx..idx + 2];
            zc = [f(c[0] >> 32), f(c[0]), f(c[1] >> 32)];
        }
        let persp = self.other_hi & (1 << 19) != 0;
        let pipe = self.pipe(ti);
        let ytop = yh >> 2;
        let ybot = (yl + 3) >> 2;
        let ymid = ym as f32 / 4.0;
        let fy_top = (yh & !3) as f32 / 4.0;
        let (cx0, cy0, cx1, cy1) = self.clip();
        for y in ytop.max(cy0).max(0)..ybot.min(cy1) {
            let fy = y as f32 + 0.5;
            let dy_h = fy - fy_top;
            let xh_y = xh + dxhdy * dy_h;
            let xo_y = if fy < ymid { xm + dxmdy * dy_h } else { xl + dxldy * (fy - ymid) };
            let (a, b) = if left { (xh_y, xo_y) } else { (xo_y, xh_y) };
            let x0 = a.ceil() as i32;
            let x1 = b.ceil() as i32;
            if x1 <= x0 { continue; }
            // attributes start from the top of the triangle at the major edge
            let de = dy_h;
            // the attributes at the first pixel of the span, then one step per pixel
            let xs = x0.max(cx0).max(0);
            let xe = x1.min(cx1);
            if xe <= xs { continue; }
            let dx0 = xs as f32 + 0.5 - xh_y;
            let attrs = [&sh[0], &sh[1], &sh[2], &sh[3], &tx[0], &tx[1], &tx[2], &zc];
            let mut v = [0f32; 8];
            let mut step = [0f32; 8];
            for k in 0..8 { v[k] = attrs[k][0] + attrs[k][2] * de + attrs[k][1] * dx0; step[k] = attrs[k][1]; }
            for x in xs..xe {
                super::prof::set(5);
                let col = if shade {
                    let q = |f: f32| (f as i32).clamp(0, 255);
                    Rgba { r: q(v[0]), g: q(v[1]), b: q(v[2]), a: q(v[3]) }
                } else { Rgba::default() };
                let t = if tex {
                    let (mut s, mut t, wv) = (v[4], v[5], v[6]);
                    if persp && wv > 1.0 { let inv = 32768.0 / wv; s *= inv; t *= inv; }
                    Some((s as i32, t as i32))
                } else { None };
                let z = if zbuf { ((v[7].max(0.0) as u32) << 1).min(0xFFFF) } else { self.prim_z << 1 };
                self.shade_pixel(&pipe, ram, x, y, col, t, z);
                for k in 0..8 { v[k] += step[k]; }
            }
        }
    }
}

thread_local! { pub static STATS_PX: std::cell::Cell<u64> = const { std::cell::Cell::new(0) }; }
thread_local! { pub static TIMES: std::cell::Cell<[u64; 5]> = const { std::cell::Cell::new([0; 5]) }; }

const K_NONE: u8 = 0;
const K_RGBA32: u8 = 1;
const K_RGBA16: u8 = 2;
const K_IA16: u8 = 3;
const K_CI16: u8 = 4;
const K_CI8: u8 = 5;
const K_IA8: u8 = 6;
const K_I8: u8 = 7;
const K_CI4: u8 = 8;
const K_IA4: u8 = 9;
const K_I4: u8 = 10;

#[derive(Clone, Copy)]
struct Samp {
    ti: usize,
    shift_s: u32,
    shift_t: u32,
    sl3: i32,
    tl3: i32,
    max_s: i32,
    max_t: i32,
    clamp_s: bool,
    clamp_t: bool,
    mask_s: u32,
    mask_t: u32,
    ms: bool,
    mt: bool,
    kind: u8,
    bilinear: bool,
}

#[derive(Clone, Copy)]
struct Pipe {
    z_cmp: bool,
    z_upd: bool,
    z_prim: bool,
    decal: bool,
    alpha_cmp: bool,
    cvg_alpha: bool,
    blend: bool,
    two: bool,
    need0: bool,
    need1: bool,
    samp: [Samp; 2],
}
