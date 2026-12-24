//! The GTE, coprocessor 2: the 3D maths unit with its 32 data and 32 control registers (vectors,
//! the rotation, light and colour matrices, translation and background colour, the perspective
//! constants), the screen-coordinate and depth FIFOs, the colour FIFO, and every command: the
//! perspective transforms with the chip's Newton-Raphson division, normal clipping, cross product,
//! depth cueing and interpolation, matrix-vector multiply with its documented quirks, the light
//! and colour calculations, squares, averages and the general-purpose interpolations, with the
//! 44-bit accumulator overflow flags and every saturation flag.

crate::snap_struct!(Gte { v, rgbc, otz, ir, sxy, sz, rgb, res1, mac, lzcs, rt, tr, llm, bk, lcm, fc, ofx, ofy, h, dqa, dqb, zsf3, zsf4, flag });
#[derive(Clone, Default)]
pub struct Gte {
    v: [[i16; 3]; 3],
    rgbc: u32,
    otz: u16,
    ir: [i16; 4],
    sxy: [(i16, i16); 3],
    sz: [u16; 4],
    rgb: [u32; 3],
    res1: u32,
    mac: [i32; 4],
    lzcs: u32,
    rt: [[i16; 3]; 3],
    tr: [i32; 3],
    llm: [[i16; 3]; 3],
    bk: [i32; 3],
    lcm: [[i16; 3]; 3],
    fc: [i32; 3],
    ofx: i32, ofy: i32,
    h: u16,
    dqa: i16, dqb: i32,
    zsf3: i16, zsf4: i16,
    flag: u32,
}

#[inline] fn pack(lo: i16, hi: i16) -> u32 { (lo as u16 as u32) | (hi as u16 as u32) << 16 }
#[inline] fn lo16(v: u32) -> i16 { v as i16 }
#[inline] fn hi16(v: u32) -> i16 { (v >> 16) as i16 }

/// The division table of the chip, computed from its documented formula.
fn unr(i: usize) -> u32 { (((0x40000 / (i as i64 + 0x100) + 1) / 2 - 0x101).max(0)) as u32 }

impl Gte {
    pub fn new() -> Gte { Gte::default() }

    fn matrix_read(m: &[[i16; 3]; 3], i: usize) -> u32 {
        match i { 0 => pack(m[0][0], m[0][1]), 1 => pack(m[0][2], m[1][0]), 2 => pack(m[1][1], m[1][2]), 3 => pack(m[2][0], m[2][1]), _ => m[2][2] as i32 as u32 }
    }
    fn matrix_write(m: &mut [[i16; 3]; 3], i: usize, v: u32) {
        match i {
            0 => { m[0][0] = lo16(v); m[0][1] = hi16(v); } 1 => { m[0][2] = lo16(v); m[1][0] = hi16(v); }
            2 => { m[1][1] = lo16(v); m[1][2] = hi16(v); } 3 => { m[2][0] = lo16(v); m[2][1] = hi16(v); } _ => m[2][2] = lo16(v),
        }
    }

    pub fn read_data(&self, r: usize) -> u32 {
        match r & 31 {
            0 => pack(self.v[0][0], self.v[0][1]), 1 => self.v[0][2] as i32 as u32,
            2 => pack(self.v[1][0], self.v[1][1]), 3 => self.v[1][2] as i32 as u32,
            4 => pack(self.v[2][0], self.v[2][1]), 5 => self.v[2][2] as i32 as u32,
            6 => self.rgbc, 7 => self.otz as u32,
            8 => self.ir[0] as i32 as u32, 9 => self.ir[1] as i32 as u32, 10 => self.ir[2] as i32 as u32, 11 => self.ir[3] as i32 as u32,
            12 => pack(self.sxy[0].0, self.sxy[0].1), 13 => pack(self.sxy[1].0, self.sxy[1].1), 14 | 15 => pack(self.sxy[2].0, self.sxy[2].1),
            16 => self.sz[0] as u32, 17 => self.sz[1] as u32, 18 => self.sz[2] as u32, 19 => self.sz[3] as u32,
            20 => self.rgb[0], 21 => self.rgb[1], 22 => self.rgb[2], 23 => self.res1,
            24 => self.mac[0] as u32, 25 => self.mac[1] as u32, 26 => self.mac[2] as u32, 27 => self.mac[3] as u32,
            28 | 29 => {
                let c = |v: i16| ((v as i32 / 0x80).clamp(0, 0x1F)) as u32;
                c(self.ir[1]) | c(self.ir[2]) << 5 | c(self.ir[3]) << 10
            }
            30 => self.lzcs,
            _ => { let v = self.lzcs; if v & 0x80000000 != 0 { v.leading_ones() } else { v.leading_zeros() } }
        }
    }
    pub fn write_data(&mut self, r: usize, v: u32) {
        match r & 31 {
            0 => { self.v[0][0] = lo16(v); self.v[0][1] = hi16(v); } 1 => self.v[0][2] = lo16(v),
            2 => { self.v[1][0] = lo16(v); self.v[1][1] = hi16(v); } 3 => self.v[1][2] = lo16(v),
            4 => { self.v[2][0] = lo16(v); self.v[2][1] = hi16(v); } 5 => self.v[2][2] = lo16(v),
            6 => self.rgbc = v, 7 => self.otz = v as u16,
            8 => self.ir[0] = lo16(v), 9 => self.ir[1] = lo16(v), 10 => self.ir[2] = lo16(v), 11 => self.ir[3] = lo16(v),
            12 => self.sxy[0] = (lo16(v), hi16(v)), 13 => self.sxy[1] = (lo16(v), hi16(v)), 14 => self.sxy[2] = (lo16(v), hi16(v)),
            15 => { self.sxy[0] = self.sxy[1]; self.sxy[1] = self.sxy[2]; self.sxy[2] = (lo16(v), hi16(v)); }
            16 => self.sz[0] = v as u16, 17 => self.sz[1] = v as u16, 18 => self.sz[2] = v as u16, 19 => self.sz[3] = v as u16,
            20 => self.rgb[0] = v, 21 => self.rgb[1] = v, 22 => self.rgb[2] = v, 23 => self.res1 = v,
            24 => self.mac[0] = v as i32, 25 => self.mac[1] = v as i32, 26 => self.mac[2] = v as i32, 27 => self.mac[3] = v as i32,
            28 => { self.ir[1] = ((v & 0x1F) * 0x80) as i16; self.ir[2] = (((v >> 5) & 0x1F) * 0x80) as i16; self.ir[3] = (((v >> 10) & 0x1F) * 0x80) as i16; }
            29 | 31 => {}
            _ => self.lzcs = v,
        }
    }
    pub fn read_ctrl(&self, r: usize) -> u32 {
        match r & 31 {
            0..=4 => Self::matrix_read(&self.rt, r & 31),
            5 => self.tr[0] as u32, 6 => self.tr[1] as u32, 7 => self.tr[2] as u32,
            8..=12 => Self::matrix_read(&self.llm, (r & 31) - 8),
            13 => self.bk[0] as u32, 14 => self.bk[1] as u32, 15 => self.bk[2] as u32,
            16..=20 => Self::matrix_read(&self.lcm, (r & 31) - 16),
            21 => self.fc[0] as u32, 22 => self.fc[1] as u32, 23 => self.fc[2] as u32,
            24 => self.ofx as u32, 25 => self.ofy as u32,
            26 => self.h as i16 as i32 as u32,   // the chip's read bug: sign-extended
            27 => self.dqa as i32 as u32, 28 => self.dqb as u32,
            29 => self.zsf3 as i32 as u32, 30 => self.zsf4 as i32 as u32,
            _ => self.flag,
        }
    }
    pub fn write_ctrl(&mut self, r: usize, v: u32) {
        match r & 31 {
            0..=4 => Self::matrix_write(&mut self.rt, r & 31, v),
            5 => self.tr[0] = v as i32, 6 => self.tr[1] = v as i32, 7 => self.tr[2] = v as i32,
            8..=12 => Self::matrix_write(&mut self.llm, (r & 31) - 8, v),
            13 => self.bk[0] = v as i32, 14 => self.bk[1] = v as i32, 15 => self.bk[2] = v as i32,
            16..=20 => Self::matrix_write(&mut self.lcm, (r & 31) - 16, v),
            21 => self.fc[0] = v as i32, 22 => self.fc[1] = v as i32, 23 => self.fc[2] = v as i32,
            24 => self.ofx = v as i32, 25 => self.ofy = v as i32,
            26 => self.h = v as u16,
            27 => self.dqa = v as i16, 28 => self.dqb = v as i32,
            29 => self.zsf3 = v as i16, 30 => self.zsf4 = v as i16,
            _ => { self.flag = v & 0x7FFFF000; self.update_error(); }
        }
    }
    fn update_error(&mut self) { if self.flag & 0x7F87E000 != 0 { self.flag |= 0x80000000; } else { self.flag &= 0x7FFFFFFF; } }

    // ---- the checks
    /// A 44-bit accumulator step: flags an overflow and keeps the low 44 bits.
    #[inline] fn mac_check(&mut self, i: usize, v: i64) -> i64 {
        if v >= 1 << 43 { self.flag |= 1 << (31 - i); }
        else if v < -(1 << 43) { self.flag |= 1 << (28 - i); }
        (v << 20) >> 20
    }
    #[inline] fn set_mac0(&mut self, v: i64) -> i64 {
        if v > i32::MAX as i64 { self.flag |= 1 << 16; } else if v < i32::MIN as i64 { self.flag |= 1 << 15; }
        self.mac[0] = v as i32;
        v
    }
    #[inline] fn sat_ir(&mut self, i: usize, v: i64, lm: bool) -> i16 {
        let lo = if lm { 0 } else { -0x8000 };
        if v < lo { self.flag |= 1 << (25 - i); lo as i16 } else if v > 0x7FFF { self.flag |= 1 << (25 - i); 0x7FFF } else { v as i16 }
    }
    #[inline] fn sat_colour(&mut self, i: usize, v: i64) -> u32 {
        if v < 0 { self.flag |= 1 << (22 - i); 0 } else if v > 0xFF { self.flag |= 1 << (22 - i); 0xFF } else { v as u32 }
    }
    #[inline] fn sat_sz3(&mut self, v: i64) -> u16 { if v < 0 { self.flag |= 1 << 18; 0 } else if v > 0xFFFF { self.flag |= 1 << 18; 0xFFFF } else { v as u16 } }
    #[inline] fn sat_sxy(&mut self, bit: u32, v: i64) -> i16 { if v < -0x400 { self.flag |= 1 << bit; -0x400 } else if v > 0x3FF { self.flag |= 1 << bit; 0x3FF } else { v as i16 } }
    #[inline] fn sat_ir0(&mut self, v: i64) -> i16 { if v < 0 { self.flag |= 1 << 12; 0 } else if v > 0x1000 { self.flag |= 1 << 12; 0x1000 } else { v as i16 } }

    /// H / SZ3 as the chip computes it (17 bits; 0x1FFFF and the flag on overflow).
    fn divide(&mut self, h: u32, sz3: u16) -> i64 {
        if (h as u32) < (sz3 as u32) * 2 {
            let z = (sz3 as u16).leading_zeros();
            let n = (h as u64) << z;
            let mut d = (sz3 as u64) << z;
            let u = unr(((d - 0x7FC0) >> 7) as usize) as u64 + 0x101;
            d = (0x2000080u64.wrapping_sub(d * u)) >> 8;
            d = (0x80 + d * u) >> 8;
            ((n * d + 0x8000) >> 16).min(0x1FFFF) as i64
        } else { self.flag |= 1 << 17; 0x1FFFF }
    }

    fn set_macs(&mut self, m: [i64; 3], lm: bool) { for i in 0..3 { self.mac[i + 1] = m[i] as i32; self.ir[i + 1] = self.sat_ir(i, m[i], lm); } }
    fn push_colour(&mut self, m: [i64; 3]) {
        let r = self.sat_colour(0, m[0] >> 4); let g = self.sat_colour(1, m[1] >> 4); let b = self.sat_colour(2, m[2] >> 4);
        self.rgb[0] = self.rgb[1]; self.rgb[1] = self.rgb[2];
        self.rgb[2] = r | g << 8 | b << 16 | (self.rgbc & 0xFF000000);
    }
    /// MAC = (T << 12 + M * V) >> sf*12, with the overflow checks after each product.
    fn mul_matrix(&mut self, m: [[i16; 3]; 3], v: [i64; 3], t: [i64; 3], sf: u32) -> [i64; 3] {
        let mut out = [0i64; 3];
        for i in 0..3 {
            let mut acc = t[i] << 12;
            acc = self.mac_check(i, acc + m[i][0] as i64 * v[0]);
            acc = self.mac_check(i, acc + m[i][1] as i64 * v[1]);
            acc = self.mac_check(i, acc + m[i][2] as i64 * v[2]);
            out[i] = acc >> (sf * 12);
        }
        out
    }
    fn ir_vec(&self) -> [i64; 3] { [self.ir[1] as i64, self.ir[2] as i64, self.ir[3] as i64] }
    fn v_vec(&self, n: usize) -> [i64; 3] { [self.v[n][0] as i64, self.v[n][1] as i64, self.v[n][2] as i64] }
    fn rgb_bytes(&self, c: u32) -> [i64; 3] { [(c & 0xFF) as i64, ((c >> 8) & 0xFF) as i64, ((c >> 16) & 0xFF) as i64] }

    /// MAC = MAC + (FC - MAC) * IR0, with the intermediate IR saturated as the chip does.
    fn interpolate(&mut self, m: [i64; 3], sf: u32, lm: bool) {
        let mut out = [0i64; 3];
        for i in 0..3 {
            let d = self.mac_check(i, (self.fc[i] as i64) << 12) - m[i];
            let t = self.sat_ir(i, d >> (sf * 12), false) as i64;
            out[i] = self.mac_check(i, m[i] + t * self.ir[0] as i64) >> (sf * 12);
        }
        self.set_macs(out, lm);
        self.push_colour(out);
    }
    fn shift_push(&mut self, m: [i64; 3], sf: u32, lm: bool) {
        let out = [m[0] >> (sf * 12), m[1] >> (sf * 12), m[2] >> (sf * 12)];
        self.set_macs(out, lm);
        self.push_colour(out);
    }

    fn rtps(&mut self, n: usize, sf: u32, lm: bool, last: bool) {
        let tr = [self.tr[0] as i64, self.tr[1] as i64, self.tr[2] as i64];
        let (rt, v) = (self.rt, self.v_vec(n));
        // the three rows, with the z row kept at full width for SZ3
        let mut full = [0i64; 3];
        for i in 0..3 {
            let mut acc = tr[i] << 12;
            acc = self.mac_check(i, acc + rt[i][0] as i64 * v[0]);
            acc = self.mac_check(i, acc + rt[i][1] as i64 * v[1]);
            acc = self.mac_check(i, acc + rt[i][2] as i64 * v[2]);
            full[i] = acc;
        }
        let m = [full[0] >> (sf * 12), full[1] >> (sf * 12), full[2] >> (sf * 12)];
        self.mac[1] = m[0] as i32; self.mac[2] = m[1] as i32; self.mac[3] = m[2] as i32;
        self.ir[1] = self.sat_ir(0, m[0], lm);
        self.ir[2] = self.sat_ir(1, m[1], lm);
        // IR3: the flag follows lm=0 on the value shifted by 12; the stored value follows lm
        let z12 = full[2] >> 12;
        if z12 < -0x8000 || z12 > 0x7FFF { self.flag |= 1 << 22; }
        self.ir[3] = m[2].clamp(if lm { 0 } else { -0x8000 }, 0x7FFF) as i16;
        let sz3 = self.sat_sz3(z12);
        self.sz[0] = self.sz[1]; self.sz[1] = self.sz[2]; self.sz[2] = self.sz[3]; self.sz[3] = sz3;
        let div = self.divide(self.h as u32, sz3);
        let x = self.set_mac0(div * self.ir[1] as i64 + self.ofx as i64);
        let sx = self.sat_sxy(14, x >> 16);
        let y = self.set_mac0(div * self.ir[2] as i64 + self.ofy as i64);
        let sy = self.sat_sxy(13, y >> 16);
        self.sxy[0] = self.sxy[1]; self.sxy[1] = self.sxy[2]; self.sxy[2] = (sx, sy);
        if last {
            let d = self.set_mac0(div * self.dqa as i64 + self.dqb as i64);
            self.ir[0] = self.sat_ir0(d >> 12);
        }
    }
    /// The normal colour steps shared by NCS / NCCS / NCDS / CC / CDP.
    fn light_vector(&mut self, v: [i64; 3], sf: u32, lm: bool) {
        let m = self.mul_matrix(self.llm, v, [0, 0, 0], sf);
        self.set_macs(m, lm);
    }
    fn light_colour(&mut self, sf: u32, lm: bool) {
        let bk = [self.bk[0] as i64, self.bk[1] as i64, self.bk[2] as i64];
        let m = self.mul_matrix(self.lcm, self.ir_vec(), bk, sf);
        self.set_macs(m, lm);
    }
    fn colour_times_ir(&mut self) -> [i64; 3] {
        let c = self.rgb_bytes(self.rgbc);
        [c[0] * self.ir[1] as i64, c[1] * self.ir[2] as i64, c[2] * self.ir[3] as i64].map(|x| x << 4)
    }

    /// Runs a command; returns its cycles.
    pub fn command(&mut self, op: u32) -> u32 {
        let sf = (op >> 19) & 1; let lm = op & (1 << 10) != 0;
        self.flag = 0;
        let cycles = match op & 0x3F {
            0x01 => { self.rtps(0, sf, lm, true); 15 }
            0x06 => {
                let (s0, s1, s2) = (self.sxy[0], self.sxy[1], self.sxy[2]);
                let v = s0.0 as i64 * s1.1 as i64 + s1.0 as i64 * s2.1 as i64 + s2.0 as i64 * s0.1 as i64
                    - s0.0 as i64 * s2.1 as i64 - s1.0 as i64 * s0.1 as i64 - s2.0 as i64 * s1.1 as i64;
                self.set_mac0(v); 8
            }
            0x0C => {
                let (d1, d2, d3) = (self.rt[0][0] as i64, self.rt[1][1] as i64, self.rt[2][2] as i64);
                let ir = self.ir_vec();
                let m = [self.mac_check(0, ir[2] * d2 - ir[1] * d3) >> (sf * 12), self.mac_check(1, ir[0] * d3 - ir[2] * d1) >> (sf * 12), self.mac_check(2, ir[1] * d1 - ir[0] * d2) >> (sf * 12)];
                self.set_macs(m, lm); 6
            }
            0x10 => { let c = self.rgb_bytes(self.rgbc).map(|x| x << 16); self.interpolate(c, sf, lm); 8 }
            0x11 => { let m = self.ir_vec().map(|x| x << 12); self.interpolate(m, sf, lm); 8 }
            0x12 => {
                let mx = (op >> 17) & 3; let vx = (op >> 15) & 3; let cv = (op >> 13) & 3;
                let r = (self.rgbc & 0xFF) as i16;
                let m = match mx { 0 => self.rt, 1 => self.llm, 2 => self.lcm, _ => [[-(r << 4), r << 4, self.ir[0]], [self.rt[0][2]; 3], [self.rt[1][1]; 3]] };
                let v = match vx { 0 => self.v_vec(0), 1 => self.v_vec(1), 2 => self.v_vec(2), _ => self.ir_vec() };
                let t = match cv { 0 => [self.tr[0] as i64, self.tr[1] as i64, self.tr[2] as i64], 1 => [self.bk[0] as i64, self.bk[1] as i64, self.bk[2] as i64], 2 => [self.fc[0] as i64, self.fc[1] as i64, self.fc[2] as i64], _ => [0, 0, 0] };
                if cv == 2 {
                    // the far-colour case is bugged: the first term and FC are dropped, their flags still set
                    let mut out = [0i64; 3];
                    for i in 0..3 {
                        let first = self.mac_check(i, (t[i] << 12) + m[i][0] as i64 * v[0]);
                        self.sat_ir(i, first >> (sf * 12), false);
                        let mut acc = self.mac_check(i, m[i][1] as i64 * v[1]);
                        acc = self.mac_check(i, acc + m[i][2] as i64 * v[2]);
                        out[i] = acc >> (sf * 12);
                    }
                    self.set_macs(out, lm);
                } else {
                    let out = self.mul_matrix(m, v, t, sf);
                    self.set_macs(out, lm);
                }
                8
            }
            0x13 => { let v = self.v_vec(0); self.light_vector(v, sf, lm); self.light_colour(sf, lm); let m = self.colour_times_ir(); self.interpolate(m, sf, lm); 19 }
            0x14 => { self.light_colour(sf, lm); let m = self.colour_times_ir(); self.interpolate(m, sf, lm); 13 }
            0x16 => { for n in 0..3 { let v = self.v_vec(n); self.light_vector(v, sf, lm); self.light_colour(sf, lm); let m = self.colour_times_ir(); self.interpolate(m, sf, lm); } 44 }
            0x1B => { let v = self.v_vec(0); self.light_vector(v, sf, lm); self.light_colour(sf, lm); let m = self.colour_times_ir(); self.shift_push(m, sf, lm); 17 }
            0x1C => { self.light_colour(sf, lm); let m = self.colour_times_ir(); self.shift_push(m, sf, lm); 11 }
            0x1E => { let v = self.v_vec(0); self.light_vector(v, sf, lm); self.light_colour(sf, lm); let m = [self.mac[1] as i64, self.mac[2] as i64, self.mac[3] as i64]; self.push_colour(m); 14 }
            0x20 => { for n in 0..3 { let v = self.v_vec(n); self.light_vector(v, sf, lm); self.light_colour(sf, lm); let m = [self.mac[1] as i64, self.mac[2] as i64, self.mac[3] as i64]; self.push_colour(m); } 30 }
            0x28 => { let ir = self.ir_vec(); let m = [ir[0] * ir[0] >> (sf * 12), ir[1] * ir[1] >> (sf * 12), ir[2] * ir[2] >> (sf * 12)]; self.set_macs(m, lm); 5 }
            0x29 => { let m = self.colour_times_ir(); self.interpolate(m, sf, lm); 8 }
            0x2A => { for _ in 0..3 { let c = self.rgb_bytes(self.rgb[0]).map(|x| x << 16); self.interpolate(c, sf, lm); } 17 }
            0x2D => { let s = self.sz[1] as i64 + self.sz[2] as i64 + self.sz[3] as i64; let v = self.set_mac0(self.zsf3 as i64 * s); self.otz = self.sat_sz3(v >> 12); 5 }
            0x2E => { let s = self.sz[0] as i64 + self.sz[1] as i64 + self.sz[2] as i64 + self.sz[3] as i64; let v = self.set_mac0(self.zsf4 as i64 * s); self.otz = self.sat_sz3(v >> 12); 6 }
            0x30 => { self.rtps(0, sf, lm, false); self.rtps(1, sf, lm, false); self.rtps(2, sf, lm, true); 23 }
            0x3D => { let ir = self.ir_vec(); let ir0 = self.ir[0] as i64; let m = [ir[0] * ir0, ir[1] * ir0, ir[2] * ir0]; self.shift_push(m, sf, lm); 5 }
            0x3E => {
                let ir = self.ir_vec(); let ir0 = self.ir[0] as i64;
                let mut m = [0i64; 3];
                for i in 0..3 { let base = self.mac_check(i, (self.mac[i + 1] as i64) << (sf * 12)); m[i] = self.mac_check(i, base + ir[i] * ir0); }
                self.shift_push(m, sf, lm); 5
            }
            0x3F => { for n in 0..3 { let v = self.v_vec(n); self.light_vector(v, sf, lm); self.light_colour(sf, lm); let m = self.colour_times_ir(); self.shift_push(m, sf, lm); } 39 }
            _ => 1,
        };
        self.update_error();
        cycles
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn perspective_and_clip() {
        let mut g = Gte::new();
        // identity rotation (1.0 = 0x1000), translation z = 0, H = 0x100, offsets 160/120 in 16.16
        g.write_ctrl(0, 0x1000); g.write_ctrl(2, 0x1000); g.write_ctrl(4, 0x1000);
        g.write_ctrl(26, 0x100); g.write_ctrl(24, 160 << 16); g.write_ctrl(25, 120 << 16);
        g.write_ctrl(27, 0); g.write_ctrl(28, 0);
        // a point at (0x100, -0x80, 0x200): screen x = 160 + 0x100 * (0x100 / 0x200) = 160 + 128
        g.write_data(0, pack(0x100, -0x80)); g.write_data(1, 0x200);
        g.command(0x0008_0001);   // RTPS, sf = 1
        let sxy = g.read_data(14);
        assert_eq!((sxy as i16, (sxy >> 16) as i16), (288, 56), "flag {:08X}", g.read_ctrl(31));
        assert_eq!(g.read_data(19), 0x200);
        assert_eq!(g.read_ctrl(31) & 0x80000000, 0);
        // a point too close: the division overflows and the flag says so
        g.write_data(1, 0x40);
        g.command(0x0008_0001);
        assert_ne!(g.read_ctrl(31) & (1 << 17), 0);
        // NCLIP on a clockwise triangle is positive
        g.write_data(12, pack(0, 0)); g.write_data(13, pack(10, 0)); g.write_data(14, pack(0, 10));
        g.command(0x0140_0006);
        assert_eq!(g.read_data(24) as i32, 100);
        // IRGB / ORGB: writing 0x7FFF sets IR1-3 to 0xF80 and reads back as 0x7FFF
        g.write_data(28, 0x7FFF);
        assert_eq!(g.read_data(9), 0xF80); assert_eq!(g.read_data(29), 0x7FFF);
        // LZCR counts leading zeros or ones
        g.write_data(30, 0x0000FFFF); assert_eq!(g.read_data(31), 16);
        g.write_data(30, 0xFFFF0000); assert_eq!(g.read_data(31), 16);
        // the division table starts at 0xFF and ends at 0
        assert_eq!((unr(0), unr(0x100)), (0xFF, 0));
    }
}
