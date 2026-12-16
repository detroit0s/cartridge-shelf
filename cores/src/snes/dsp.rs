//! S-DSP: the SNES sound generator. Eight voices play BRR-compressed samples from the sound
//! RAM with an envelope each, mixed with an echo unit. One call to `sample` makes one 32 kHz
//! stereo sample.

const RATES: [u32; 32] = [
    0, 2048, 1536, 1280, 1024, 768, 640, 512, 384, 320, 256, 192, 160, 128, 96, 80,
    64, 48, 40, 32, 24, 20, 16, 12, 10, 8, 6, 5, 4, 3, 2, 1,
];

#[derive(Clone, Copy, PartialEq)]
enum Env { Release, Attack, Decay, Sustain }

#[derive(Clone, Copy)]
struct Voice {
    buf: [i16; 12],
    buf_pos: usize,
    brr_addr: u16,
    brr_off: u16,
    interp: u32,
    env: i32,
    env_mode: Env,
    kon_delay: u32,
    out: i32,
    header: u8,
}

pub struct Dsp {
    pub regs: [u8; 128],
    v: [Voice; 8],
    counter: u32,
    noise: i32,
    echo_pos: usize,
    echo_hist: [[i32; 2]; 8],
    hist_pos: usize,
    kon: u8,
    koff_pending: u8,
    gauss: [[i32; 4]; 256],
    pub out: Vec<(i16, i16)>,
}

/// A smooth 4-tap kernel close to the hardware's: weights for the samples at distances
/// 1+f, f, 1-f and 2-f from the playing position.
fn make_kernel() -> [[i32; 4]; 256] {
    let mut t = [[0i32; 4]; 256];
    let g = |d: f64| (-(d * d) / (2.0 * 0.58 * 0.58)).exp();
    for (i, row) in t.iter_mut().enumerate() {
        let f = i as f64 / 256.0;
        let w = [g(1.0 + f), g(f), g(1.0 - f), g(2.0 - f)];
        let s: f64 = w.iter().sum();
        for k in 0..4 { row[k] = (w[k] / s * 2048.0).round() as i32; }
    }
    t
}

impl Dsp {
    pub fn new() -> Self {
        let v = Voice { buf: [0; 12], buf_pos: 0, brr_addr: 0, brr_off: 0, interp: 0, env: 0, env_mode: Env::Release, kon_delay: 0, out: 0, header: 0 };
        let mut d = Dsp {
            regs: [0; 128], v: [v; 8], counter: 0, noise: 0x4000, echo_pos: 0, echo_hist: [[0; 2]; 8], hist_pos: 0,
            kon: 0, koff_pending: 0, gauss: make_kernel(), out: Vec::with_capacity(1024),
        };
        d.regs[0x6C] = 0xE0;
        d
    }

    pub fn read(&self, a: u8) -> u8 { self.regs[(a & 0x7F) as usize] }

    pub fn write(&mut self, a: u8, v: u8) {
        if a & 0x80 != 0 { return; }
        match a {
            0x4C => self.kon |= v,
            0x5C => self.koff_pending = v,
            0x7C => { self.regs[0x7C] = 0; return; } // writing ENDX clears it
            _ => {}
        }
        self.regs[a as usize] = v;
    }

    fn r(&self, voice: usize, reg: usize) -> u8 { self.regs[voice * 0x10 + reg] }

    fn rate_hit(&self, rate: u32) -> bool {
        let p = RATES[rate as usize & 31];
        p != 0 && self.counter % p == 0
    }

    fn decode_brr(v: &mut Voice, ram: &[u8]) {
        let addr = v.brr_addr as usize;
        let header = ram[addr];
        v.header = header;
        let shift = header >> 4;
        let filter = (header >> 2) & 3;
        for k in 0..4 {
            let byte = ram[(addr + 1 + v.brr_off as usize + k / 2) & 0xFFFF];
            let nib = if k & 1 == 0 { byte >> 4 } else { byte & 0x0F };
            let mut s = ((nib as i8) << 4 >> 4) as i32;
            s = if shift <= 12 { (s << shift) >> 1 } else { s & !0x7FF };
            let p1 = v.buf[(v.buf_pos + 11) % 12] as i32;
            let p2 = v.buf[(v.buf_pos + 10) % 12] as i32;
            match filter {
                1 => s += p1 + (-p1 >> 4),
                2 => s += (p1 << 1) + ((-p1 * 3) >> 5) - p2 + (p2 >> 4),
                3 => s += (p1 << 1) + ((-p1 * 13) >> 6) - p2 + ((p2 * 3) >> 4),
                _ => {}
            }
            let s = s.clamp(-32768, 32767);
            v.buf[v.buf_pos] = ((s << 1) as i16) >> 1;
            v.buf_pos = (v.buf_pos + 1) % 12;
        }
    }

    fn run_env(&mut self, i: usize) {
        let adsr1 = self.r(i, 5);
        let adsr2 = self.r(i, 6);
        let gain = self.r(i, 7);
        let mut env = self.v[i].env;
        let mode = self.v[i].env_mode;
        if mode == Env::Release {
            env -= 8;
            if env < 0 { env = 0; }
            self.v[i].env = env;
            return;
        }
        if adsr1 & 0x80 != 0 {
            match mode {
                Env::Attack => {
                    let rate = ((adsr1 & 0x0F) as u32) * 2 + 1;
                    if self.rate_hit(rate) { env += if rate == 31 { 0x400 } else { 0x20 }; }
                    if env > 0x7FF { env = 0x7FF; self.v[i].env_mode = Env::Decay; }
                }
                Env::Decay => {
                    let rate = (((adsr1 >> 4) & 7) as u32) * 2 + 16;
                    if self.rate_hit(rate) { env -= ((env - 1) >> 8) + 1; }
                    if (env >> 8) as u8 <= adsr2 >> 5 { self.v[i].env_mode = Env::Sustain; }
                }
                Env::Sustain => {
                    if self.rate_hit((adsr2 & 0x1F) as u32) { env -= ((env - 1) >> 8) + 1; }
                }
                Env::Release => {}
            }
        } else if gain & 0x80 == 0 {
            env = (gain as i32 & 0x7F) << 4;
        } else if self.rate_hit((gain & 0x1F) as u32) {
            match (gain >> 5) & 3 {
                0 => env -= 0x20,
                1 => env -= ((env - 1) >> 8) + 1,
                2 => env += 0x20,
                _ => env += if env < 0x600 { 0x20 } else { 8 },
            }
        }
        self.v[i].env = env.clamp(0, 0x7FF);
    }

    pub fn sample(&mut self, ram: &mut [u8]) {
        self.counter = if self.counter == 0 { 0x77FF } else { self.counter - 1 };
        let flg = self.regs[0x6C];
        let dir = (self.regs[0x5D] as usize) << 8;

        // noise generator
        let nrate = (flg & 0x1F) as u32;
        if self.rate_hit(nrate) {
            let fb = (self.noise << 13) ^ (self.noise << 14);
            self.noise = (fb & 0x4000) ^ (self.noise >> 1);
        }

        // key on / key off
        if self.kon != 0 || self.koff_pending != 0 {
            for i in 0..8 {
                if self.kon & (1 << i) != 0 {
                    let srcn = self.r(i, 4) as usize;
                    let e = dir + srcn * 4;
                    let start = ram[e & 0xFFFF] as u16 | (ram[(e + 1) & 0xFFFF] as u16) << 8;
                    let v = &mut self.v[i];
                    v.brr_addr = start;
                    v.brr_off = 0;
                    v.interp = 0;
                    v.buf = [0; 12];
                    v.buf_pos = 0;
                    v.env = 0;
                    v.env_mode = Env::Attack;
                    v.kon_delay = 5;
                    self.regs[0x7C] &= !(1 << i);
                }
                if self.koff_pending & (1 << i) != 0 && self.kon & (1 << i) == 0 {
                    self.v[i].env_mode = Env::Release;
                }
            }
            self.kon = 0;
        }
        if flg & 0x80 != 0 {
            for v in self.v.iter_mut() { v.env_mode = Env::Release; v.env = 0; }
        }

        let (mut main_l, mut main_r, mut echo_l, mut echo_r) = (0i32, 0i32, 0i32, 0i32);
        let pmon = self.regs[0x2D];
        let non = self.regs[0x3D];
        let eon = self.regs[0x4D];
        let mut prev_out = 0i32;
        for i in 0..8 {
            // envelope first so a fresh key-on starts silent
            if self.v[i].kon_delay > 0 {
                self.v[i].kon_delay -= 1;
                if self.v[i].kon_delay == 0 {
                    let mut v = self.v[i];
                    Self::decode_brr(&mut v, ram);
                    v.brr_off = 2;
                    Self::decode_brr(&mut v, ram);
                    v.brr_off = 4;
                    Self::decode_brr(&mut v, ram);
                    v.brr_off = 6;
                    self.v[i] = v;
                }
                self.regs[i * 0x10 + 8] = 0;
                self.regs[i * 0x10 + 9] = 0;
                self.v[i].out = 0;
                prev_out = 0;
                continue;
            }
            let mut pitch = ((self.r(i, 3) as i32 & 0x3F) << 8 | self.r(i, 2) as i32) as i32;
            if i > 0 && pmon & (1 << i) != 0 {
                pitch += ((prev_out >> 5) * pitch) >> 10;
            }
            let v = self.v[i];
            let s = if non & (1 << i) != 0 {
                ((self.noise << 1) as i16) as i32
            } else {
                let idx = (v.interp >> 12) as usize;
                let frac = ((v.interp >> 4) & 0xFF) as usize;
                let g = &self.gauss[frac];
                let at = |k: usize| v.buf[(v.buf_pos + idx + k) % 12] as i32;
                let mut s = (g[0] * at(0)) >> 11;
                s += (g[1] * at(1)) >> 11;
                s += (g[2] * at(2)) >> 11;
                s = ((s as i16) as i32) + ((g[3] * at(3)) >> 11);
                s.clamp(-32768, 32767) & !1
            };
            self.run_env(i);
            let env = self.v[i].env;
            let out = (s * env) >> 11;
            self.v[i].out = out;
            prev_out = out;
            self.regs[i * 0x10 + 8] = (env >> 4) as u8;
            self.regs[i * 0x10 + 9] = (out >> 7) as u8;
            let vl = self.r(i, 0) as i8 as i32;
            let vr = self.r(i, 1) as i8 as i32;
            let (l, r) = ((out * vl) >> 7, (out * vr) >> 7);
            main_l += l;
            main_r += r;
            if eon & (1 << i) != 0 { echo_l += l; echo_r += r; }

            // advance through the sample, decoding 4 new samples each time 4 are used up
            let mut v = self.v[i];
            v.interp += pitch.max(0) as u32;
            while v.interp >= 0x4000 {
                v.interp -= 0x4000;
                if v.brr_off >= 8 {
                    if v.header & 1 != 0 {
                        self.regs[0x7C] |= 1 << i;
                        if v.header & 2 != 0 {
                            let srcn = self.r(i, 4) as usize;
                            let e = dir + srcn * 4 + 2;
                            v.brr_addr = ram[e & 0xFFFF] as u16 | (ram[(e + 1) & 0xFFFF] as u16) << 8;
                        } else {
                            v.env_mode = Env::Release;
                            v.env = 0;
                            v.brr_addr = v.brr_addr.wrapping_add(9);
                        }
                    } else {
                        v.brr_addr = v.brr_addr.wrapping_add(9);
                    }
                    v.brr_off = 0;
                }
                Self::decode_brr(&mut v, ram);
                v.brr_off += 2;
            }
            self.v[i] = v;
        }
        // koff of voices released this sample
        self.koff_pending = self.regs[0x5C];

        // echo
        let esa = (self.regs[0x6D] as usize) << 8;
        let edl = (self.regs[0x7D] & 0x0F) as usize;
        let len = if edl == 0 { 4 } else { edl * 0x800 };
        let ea = (esa + self.echo_pos) & 0xFFFF;
        let rd = |o: usize| -> i32 { i16::from_le_bytes([ram[(ea + o) & 0xFFFF], ram[(ea + o + 1) & 0xFFFF]]) as i32 >> 1 };
        self.echo_hist[self.hist_pos] = [rd(0), rd(2)];
        let mut fir = [0i32; 2];
        for k in 0..8 {
            let c = self.regs[k * 0x10 + 0x0F] as i8 as i32;
            let h = self.echo_hist[(self.hist_pos + 1 + k) % 8];
            fir[0] += (h[0] * c) >> 6;
            fir[1] += (h[1] * c) >> 6;
        }
        self.hist_pos = (self.hist_pos + 1) % 8;
        let fir = [fir[0].clamp(-32768, 32767), fir[1].clamp(-32768, 32767)];
        if flg & 0x20 == 0 {
            let efb = self.regs[0x0D] as i8 as i32;
            let wl = (echo_l + ((fir[0] * efb) >> 7)).clamp(-32768, 32767) & !1;
            let wr = (echo_r + ((fir[1] * efb) >> 7)).clamp(-32768, 32767) & !1;
            let bl = (wl as i16).to_le_bytes();
            let br = (wr as i16).to_le_bytes();
            ram[ea] = bl[0];
            ram[(ea + 1) & 0xFFFF] = bl[1];
            ram[(ea + 2) & 0xFFFF] = br[0];
            ram[(ea + 3) & 0xFFFF] = br[1];
        }
        self.echo_pos += 4;
        if self.echo_pos >= len { self.echo_pos = 0; }

        let mvl = self.regs[0x0C] as i8 as i32;
        let mvr = self.regs[0x1C] as i8 as i32;
        let evl = self.regs[0x2C] as i8 as i32;
        let evr = self.regs[0x3C] as i8 as i32;
        let mut l = ((main_l.clamp(-32768, 32767) * mvl) >> 7) + ((fir[0] * evl) >> 7);
        let mut r = ((main_r.clamp(-32768, 32767) * mvr) >> 7) + ((fir[1] * evr) >> 7);
        if flg & 0x40 != 0 { l = 0; r = 0; }
        self.out.push((l.clamp(-32768, 32767) as i16, r.clamp(-32768, 32767) as i16));
    }
}
