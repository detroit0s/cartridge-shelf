//! The YM2612 (OPN2): six channels of four-operator FM with the eight algorithms and operator 1
//! feedback, envelopes (attack, decay, sustain, release with key scaling and SSG-EG), detune and
//! multiple, the LFO's tremolo and vibrato, channel 3's independent operator frequencies, the two
//! timers, the 9-bit DAC on channel 6 and stereo panning. One sample every 144 chip clocks
//! (about 53 kHz on the Mega Drive); the tables are generated as the chip's are.

use crate::prelude::*;

const SIN_LEN: usize = 1024;
const TL_TAB_LEN: usize = 13 * 2 * 256;
const ENV_QUIET: i32 = 832;

const EG_INC: [[u8; 8]; 19] = [
    [0, 1, 0, 1, 0, 1, 0, 1], [0, 1, 0, 1, 1, 1, 0, 1], [0, 1, 1, 1, 0, 1, 1, 1], [0, 1, 1, 1, 1, 1, 1, 1],
    [1, 1, 1, 1, 1, 1, 1, 1], [1, 1, 1, 2, 1, 1, 1, 2], [1, 2, 1, 2, 1, 2, 1, 2], [1, 2, 2, 2, 1, 2, 2, 2],
    [2, 2, 2, 2, 2, 2, 2, 2], [2, 2, 2, 4, 2, 2, 2, 4], [2, 4, 2, 4, 2, 4, 2, 4], [2, 4, 4, 4, 2, 4, 4, 4],
    [4, 4, 4, 4, 4, 4, 4, 4], [4, 4, 4, 8, 4, 4, 4, 8], [4, 8, 4, 8, 4, 8, 4, 8], [4, 8, 8, 8, 4, 8, 8, 8],
    [8, 8, 8, 8, 8, 8, 8, 8], [16, 16, 16, 16, 16, 16, 16, 16], [0, 0, 0, 0, 0, 0, 0, 0],
];
const SL_TABLE: [i32; 16] = [0, 32, 64, 96, 128, 160, 192, 224, 256, 288, 320, 352, 384, 416, 448, 992];
const DT_TAB: [[u8; 32]; 4] = [
    [0; 32],
    [0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 3, 3, 3, 4, 4, 4, 5, 5, 6, 6, 7, 8, 8, 8, 8],
    [1, 1, 1, 1, 2, 2, 2, 2, 2, 3, 3, 3, 4, 4, 4, 5, 5, 6, 6, 7, 8, 8, 9, 10, 11, 12, 13, 14, 16, 16, 16, 16],
    [2, 2, 2, 2, 2, 3, 3, 3, 4, 4, 4, 5, 5, 6, 6, 7, 8, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 20, 22, 22, 22, 22],
];
const FKTABLE: [u8; 16] = [0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 3, 3, 3, 3, 3, 3];
const LFO_SAMPLES_PER_STEP: [u8; 8] = [108, 77, 71, 67, 62, 44, 8, 5];
const LFO_AMS_SHIFT: [u8; 4] = [8, 3, 1, 0];
/// Vibrato depth per FNUM bit (bits 4-10) and PMS depth, over the quarter wave of 8 steps.
const LFO_PM_OUTPUT: [[u8; 8]; 56] = [
    [0; 8], [0; 8], [0; 8], [0; 8], [0; 8], [0; 8], [0; 8], [0, 0, 0, 0, 1, 1, 1, 1],
    [0; 8], [0; 8], [0; 8], [0; 8], [0; 8], [0; 8], [0, 0, 0, 0, 1, 1, 1, 1], [0, 0, 1, 1, 2, 2, 2, 3],
    [0; 8], [0; 8], [0; 8], [0; 8], [0, 0, 0, 0, 0, 0, 0, 1], [0, 0, 0, 0, 1, 1, 1, 1], [0, 0, 1, 1, 2, 2, 2, 3], [0, 0, 2, 3, 4, 4, 5, 6],
    [0; 8], [0; 8], [0, 0, 0, 0, 0, 0, 1, 1], [0, 0, 0, 0, 1, 1, 1, 1], [0, 0, 0, 1, 1, 1, 1, 2], [0, 0, 1, 1, 2, 2, 2, 3], [0, 0, 2, 3, 4, 4, 5, 6], [0, 0, 4, 6, 8, 8, 0xA, 0xC],
    [0; 8], [0, 0, 0, 0, 1, 1, 1, 1], [0, 0, 0, 1, 1, 1, 2, 2], [0, 0, 1, 1, 2, 2, 3, 3], [0, 0, 1, 2, 2, 2, 3, 4], [0, 0, 2, 3, 4, 4, 5, 6], [0, 0, 4, 6, 8, 8, 0xA, 0xC], [0, 0, 8, 0xC, 0x10, 0x10, 0x14, 0x18],
    [0; 8], [0, 0, 0, 0, 2, 2, 2, 2], [0, 0, 0, 2, 2, 2, 4, 4], [0, 0, 2, 2, 4, 4, 6, 6], [0, 0, 2, 4, 4, 4, 6, 8], [0, 0, 4, 6, 8, 8, 0xA, 0xC], [0, 0, 8, 0xC, 0x10, 0x10, 0x14, 0x18], [0, 0, 0x10, 0x18, 0x20, 0x20, 0x28, 0x30],
    [0; 8], [0, 0, 0, 0, 4, 4, 4, 4], [0, 0, 0, 4, 4, 4, 8, 8], [0, 0, 4, 4, 8, 8, 0xC, 0xC], [0, 0, 4, 8, 8, 8, 0xC, 0x10], [0, 0, 8, 0xC, 0x10, 0x10, 0x14, 0x18], [0, 0, 0x10, 0x18, 0x20, 0x20, 0x28, 0x30], [0, 0, 0x20, 0x30, 0x40, 0x40, 0x50, 0x60],
];

struct Tables { sin: Vec<u16>, tl: Vec<i32> }
fn tables() -> Tables {
    let mut tl = vec![0i32; TL_TAB_LEN];
    for x in 0..256 {
        let m = (65536.0 / libm_pow2((x as f64 + 1.0) / 256.0)).floor() as i32;
        let mut n = m >> 4;
        n = if n & 1 != 0 { (n >> 1) + 1 } else { n >> 1 };
        n <<= 2;
        tl[x * 2] = n; tl[x * 2 + 1] = -n;
        for i in 1..13 { tl[x * 2 + i * 512] = tl[x * 2] >> i; tl[x * 2 + 1 + i * 512] = -tl[x * 2 + i * 512]; }
    }
    let mut sin = vec![0u16; SIN_LEN];
    for i in 0..SIN_LEN {
        let m = libm_sin((2.0 * i as f64 + 1.0) * core::f64::consts::PI / SIN_LEN as f64);
        let o = if m.abs() < 1e-12 { 65535.0 } else { 256.0 * libm_log2(1.0 / m.abs()) };
        let n = (o + 0.5).floor() as u32;
        sin[i] = (2 * n.min(0x7FFF) + if m < 0.0 { 1 } else { 0 }) as u16;
    }
    Tables { sin, tl }
}
fn libm_pow2(x: f64) -> f64 { x.exp2() }
fn libm_sin(x: f64) -> f64 { x.sin() }
fn libm_log2(x: f64) -> f64 { x.log2() }

/// Envelope rate 0-63 (plus 32 offset) to an increment row and a shift.
fn eg_rate(r: i32) -> (usize, u32) {
    let r = r.clamp(0, 95) as usize;
    if r < 32 { return (18, 11); }
    let r = r - 32;
    let (g, j) = (r >> 2, r & 3);
    match g {
        0 => ([18usize, 18, 2, 3][j], 11),
        1..=11 => (j, 11 - g as u32),
        12 => (4 + j, 0), 13 => (8 + j, 0), 14 => (12 + j, 0), _ => (16, 0),
    }
}

crate::snap_struct!(Op { dt, mul, tl, ks, ar, dr, sr, rr, sl, am, ssg, ssgn, key, state, volume, phase, incr, fc, kcode });
#[derive(Clone, Copy, Default)]
struct Op {
    dt: u8, mul: u8, tl: i32, ks: u8, ar: i32, dr: i32, sr: i32, rr: i32, sl: i32, am: bool, ssg: u8, ssgn: u8,
    key: bool,
    /// 0 off, 1 release, 2 sustain, 3 decay, 4 attack
    state: u8,
    volume: i32,
    phase: u32, incr: u32,
    fc: u32, kcode: u8,
}

crate::snap_struct!(Chan { op, fnum, block, fnh_latch, algo, fb, pan_l, pan_r, ams, pms, op1_out, mem });
#[derive(Clone, Copy, Default)]
struct Chan { op: [Op; 4], fnum: u16, block: u8, fnh_latch: u8, algo: u8, fb: u8, pan_l: bool, pan_r: bool, ams: u8, pms: u8, op1_out: [i32; 2], mem: i32 }

crate::snap_struct!(Ym2612 { ch, addr, lfo_en, lfo_freq, lfo_cnt, lfo_timer, lfo_am, lfo_pm, eg_cnt, eg_timer, mode, timer_a, timer_b, ta_count, tb_count, status, dac, dac_en, ch3_fnum, ch3_block, ch3_latch, acc });
pub struct Ym2612 {
    ch: Vec<Chan>,
    addr: [u8; 2],
    lfo_en: bool, lfo_freq: u8, lfo_cnt: u8, lfo_timer: u8, lfo_am: u8, lfo_pm: u8,
    eg_cnt: u32, eg_timer: u8,
    mode: u8,
    timer_a: u16, timer_b: u8, ta_count: i32, tb_count: i32,
    pub status: u8,
    dac: i32, dac_en: bool,
    ch3_fnum: [u16; 3], ch3_block: [u8; 3], ch3_latch: [u8; 3],
    acc: u32,
    #[allow(dead_code)]
    tables_ok: bool,
}
static TABLES: std::sync::OnceLock<Tables> = std::sync::OnceLock::new();

impl Ym2612 {
    pub fn new() -> Ym2612 {
        TABLES.get_or_init(tables);
        let mut y = Ym2612 { ch: vec![Chan::default(); 6], addr: [0; 2], lfo_en: false, lfo_freq: 0, lfo_cnt: 0, lfo_timer: 0, lfo_am: 126, lfo_pm: 0, eg_cnt: 1, eg_timer: 0, mode: 0, timer_a: 0, timer_b: 0, ta_count: 0, tb_count: 0, status: 0, dac: 0, dac_en: false, ch3_fnum: [0; 3], ch3_block: [0; 3], ch3_latch: [0; 3], acc: 0, tables_ok: true };
        for c in y.ch.iter_mut() { for o in c.op.iter_mut() { o.volume = 1023; o.tl = 127 << 3; } c.pan_l = true; c.pan_r = true; }
        y
    }
    pub fn read(&self) -> u8 { self.status }
    pub fn write(&mut self, port: u8, v: u8) {
        let part = ((port >> 1) & 1) as usize;
        if port & 1 == 0 { self.addr[part] = v; return; }
        let r = self.addr[part];
        if part == 0 && r < 0x30 {
            match r {
                0x22 => { self.lfo_en = v & 8 != 0; self.lfo_freq = v & 7; if !self.lfo_en { self.lfo_cnt = 0; self.lfo_timer = 0; self.lfo_pm = 0; self.lfo_am = 126; } }
                0x24 => self.timer_a = (self.timer_a & 3) | (v as u16) << 2,
                0x25 => self.timer_a = (self.timer_a & 0x3FC) | (v & 3) as u16,
                0x26 => self.timer_b = v,
                0x27 => {
                    if v & 1 != 0 && self.mode & 1 == 0 { self.ta_count = 1024 - self.timer_a as i32; }
                    if v & 2 != 0 && self.mode & 2 == 0 { self.tb_count = (256 - self.timer_b as i32) * 16; }
                    if v & 0x10 != 0 { self.status &= !1; } if v & 0x20 != 0 { self.status &= !2; }
                    self.mode = v;
                }
                0x28 => {
                    let c = (v & 3) as usize; if c == 3 { return; }
                    let c = c + if v & 4 != 0 { 3 } else { 0 };
                    for (i, &bit) in [0x10u8, 0x40, 0x20, 0x80].iter().enumerate() { self.key(c, i, v & bit != 0); }
                }
                0x2A => self.dac = (v as i32 - 0x80) << 6,
                0x2B => self.dac_en = v & 0x80 != 0,
                _ => {}
            }
            return;
        }
        let c = (r & 3) as usize; if c == 3 { return; }
        let c = c + part * 3;
        let slot = match (r >> 2) & 3 { 0 => 0, 1 => 2, 2 => 1, _ => 3 };
        match r & 0xF0 {
            0x30 => { let o = &mut self.ch[c].op[slot]; o.mul = v & 0xF; o.dt = (v >> 4) & 7; self.refresh(c); }
            0x40 => self.ch[c].op[slot].tl = ((v & 0x7F) as i32) << 3,
            0x50 => { let o = &mut self.ch[c].op[slot]; o.ar = if v & 0x1F != 0 { 32 + 2 * (v & 0x1F) as i32 } else { 0 }; o.ks = 3 - (v >> 6); self.refresh(c); }
            0x60 => { let o = &mut self.ch[c].op[slot]; o.am = v & 0x80 != 0; o.dr = if v & 0x1F != 0 { 32 + 2 * (v & 0x1F) as i32 } else { 0 }; }
            0x70 => { let o = &mut self.ch[c].op[slot]; o.sr = if v & 0x1F != 0 { 32 + 2 * (v & 0x1F) as i32 } else { 0 }; }
            0x80 => { let o = &mut self.ch[c].op[slot]; o.sl = SL_TABLE[(v >> 4) as usize]; o.rr = 34 + 4 * (v & 0xF) as i32; }
            0x90 => self.ch[c].op[slot].ssg = v & 0xF,
            0xA0 => match r & 0xC {
                0x0 => { let ch = &mut self.ch[c]; ch.fnum = ((ch.fnh_latch & 7) as u16) << 8 | v as u16; ch.block = ch.fnh_latch >> 3; self.refresh(c); }
                0x4 => self.ch[c].fnh_latch = v & 0x3F,
                0x8 => if part == 0 { let i = (r & 3) as usize; self.ch3_fnum[i] = ((self.ch3_latch[i] & 7) as u16) << 8 | v as u16; self.ch3_block[i] = self.ch3_latch[i] >> 3; self.refresh(2); },
                _ => if part == 0 { self.ch3_latch[(r & 3) as usize] = v & 0x3F; },
            },
            0xB0 => {
                if r & 4 == 0 { let ch = &mut self.ch[c]; ch.algo = v & 7; ch.fb = (v >> 3) & 7; }
                else { let ch = &mut self.ch[c]; ch.pan_l = v & 0x80 != 0; ch.pan_r = v & 0x40 != 0; ch.ams = (v >> 4) & 3; ch.pms = v & 7; }
            }
            _ => {}
        }
    }
    /// Recomputes the phase increments and key codes of a channel.
    fn refresh(&mut self, c: usize) {
        let ch3 = c == 2 && self.mode & 0xC0 != 0;
        let (fnum, block) = (self.ch[c].fnum, self.ch[c].block);
        for s in 0..4 {
            let (f, b) = if ch3 && s < 3 { let i = [1usize, 2, 0][s]; (self.ch3_fnum[i], self.ch3_block[i]) } else { (fnum, block) };   // ops 1, 2, 3 of channel 3 use A9, AA, A8
            let kcode = (b << 2) | FKTABLE[(f >> 7) as usize];
            let fc = ((f as u32) << b) >> 1;
            let o = &mut self.ch[c].op[s];
            o.fc = fc; o.kcode = kcode;
            let dt = DT_TAB[(o.dt & 3) as usize][kcode as usize] as i32 * if o.dt & 4 != 0 { -1 } else { 1 };
            let fcd = (fc as i32 + dt) as u32 & 0x1FFFF;
            o.incr = (fcd * if o.mul == 0 { 1 } else { o.mul as u32 * 2 }) >> 1;
        }
    }
    fn key(&mut self, c: usize, s: usize, on: bool) {
        let o = &mut self.ch[c].op[s];
        if on && !o.key {
            o.key = true; o.phase = 0; o.ssgn = 0;
            let rate = o.ar + (o.kcode >> o.ks) as i32;
            if rate >= 94 { o.volume = 0; o.state = if o.sl == 0 { 2 } else { 3 }; } else { o.state = 4; }
        } else if !on && o.key {
            o.key = false;
            if o.state > 1 { o.state = 1; }
        }
    }
    fn envelope(&mut self) {
        self.eg_cnt += 1; if self.eg_cnt >= 4096 { self.eg_cnt = 1; }
        let cnt = self.eg_cnt;
        for c in 0..6 {
            for s in 0..4 {
                let o = &mut self.ch[c].op[s];
                if o.state == 0 { continue; }
                let ksr = (o.kcode >> o.ks) as i32;
                let (rate, next_cond): (i32, bool) = match o.state { 4 => (o.ar, true), 3 => (o.dr, true), 2 => (o.sr, true), _ => (o.rr, true) };
                let _ = next_cond;
                let (row, shift) = eg_rate(rate + ksr);
                if cnt & ((1 << shift) - 1) != 0 { continue; }
                let inc = EG_INC[row][((cnt >> shift) & 7) as usize] as i32;
                let ssg_fast = o.ssg & 8 != 0 && o.state != 4;
                match o.state {
                    4 => { o.volume += (!o.volume * inc) >> 4; if o.volume <= 0 { o.volume = 0; o.state = if o.sl == 0 { 2 } else { 3 }; } }
                    3 => { o.volume += inc * if ssg_fast { 4 } else { 1 }; if o.volume >= o.sl { o.state = 2; } }
                    2 => { o.volume += inc * if ssg_fast { 4 } else { 1 }; if o.volume >= 1023 { o.volume = 1023; } }
                    _ => { o.volume += inc * if ssg_fast { 4 } else { 1 }; if o.volume >= 1023 { o.volume = 1023; o.state = 0; } }
                }
                // SSG-EG: at the end of a decay the envelope restarts, holds or inverts
                if o.ssg & 8 != 0 && o.volume >= 0x200 && o.state > 1 {
                    if o.ssg & 1 != 0 { if o.ssg & 2 != 0 { o.ssgn = 4; } if o.state != 4 && (o.ssgn ^ (o.ssg & 4)) == 0 { o.volume = 1023; } }
                    else { if o.ssg & 2 != 0 { o.ssgn ^= 4; } else { o.phase = 0; } if o.state != 4 { let rate = o.ar + ksr; if rate >= 94 { o.volume = 0; o.state = if o.sl == 0 { 2 } else { 3 }; } else { o.state = 4; } } }
                }
            }
        }
    }
    fn lfo(&mut self) {
        if !self.lfo_en { return; }
        self.lfo_timer += 1;
        if self.lfo_timer >= LFO_SAMPLES_PER_STEP[self.lfo_freq as usize] {
            self.lfo_timer = 0;
            self.lfo_cnt = (self.lfo_cnt + 1) & 127;
            let c = self.lfo_cnt;
            self.lfo_am = if c < 64 { (c ^ 63) << 1 } else { (c & 63) << 1 };
            self.lfo_pm = c >> 2;
        }
    }
    /// Vibrato offset for a channel: the sum of the depth table rows of the set FNUM bits.
    fn pm_offset(&self, c: usize) -> i32 {
        let ch = &self.ch[c];
        if ch.pms == 0 { return 0; }
        let step = self.lfo_pm as usize;
        let (quarter, idx) = (step / 8, step & 7);
        let idx = if quarter & 1 != 0 { 7 - idx } else { idx };
        let fnum7 = (ch.fnum >> 4) & 0x7F;
        let mut sum = 0i32;
        for b in 0..7 { if fnum7 & 1 << b != 0 { sum += LFO_PM_OUTPUT[b * 8 + ch.pms as usize - 1 + 1][idx] as i32; } }
        if quarter >= 2 { -sum } else { sum }
    }
    #[inline(always)]
    fn op_out(t: &Tables, o: &Op, phase_in: u32, am: i32) -> i32 {
        let env = if o.ssg & 8 != 0 && (o.ssgn ^ (o.ssg & 4)) != 0 && o.state > 1 { ((0x200 - o.volume) & 1023) + o.tl } else { o.volume + o.tl } + if o.am { am } else { 0 };
        if env >= ENV_QUIET { return 0; }
        let p = ((env as u32) << 3) as usize + t.sin[((phase_in >> 10) & 1023) as usize] as usize;
        if p >= TL_TAB_LEN { 0 } else { t.tl[p] }
    }
    /// One stereo sample (14-bit range).
    pub fn sample(&mut self) -> (i32, i32) {
        let t = TABLES.get().unwrap();
        // timers
        if self.mode & 1 != 0 { self.ta_count -= 1; if self.ta_count <= 0 { self.ta_count += 1024 - self.timer_a as i32; if self.mode & 4 != 0 { self.status |= 1; } if self.mode & 0xC0 == 0x80 { for s in 0..4 { self.key(2, s, true); } } } }
        if self.mode & 2 != 0 { self.tb_count -= 1; if self.tb_count <= 0 { self.tb_count += (256 - self.timer_b as i32) * 16; if self.mode & 8 != 0 { self.status |= 2; } } }
        self.lfo();
        self.eg_timer += 1; if self.eg_timer >= 3 { self.eg_timer = 0; self.envelope(); }
        let (mut l, mut r) = (0i32, 0i32);
        let am_base = self.lfo_am as i32;
        for c in 0..6 {
            if c == 5 && self.dac_en {
                if self.ch[5].pan_l { l += self.dac; } if self.ch[5].pan_r { r += self.dac; }
                continue;
            }
            let pm = if self.lfo_en { self.pm_offset(c) } else { 0 };
            let ch = &self.ch[c];
            let am = am_base >> LFO_AMS_SHIFT[ch.ams as usize];
            // operator outputs: 1 (with feedback), then the chain by algorithm
            let mut out = [0i32; 4];
            let fb_in = if ch.fb != 0 { (ch.op1_out[0] + ch.op1_out[1]) >> (10 - ch.fb) } else { 0 };
            out[0] = Self::op_out(t, &ch.op[0], ch.op[0].phase.wrapping_add((fb_in as u32) << 10), am);
            let m1 = out[0];
            let (c1, m2, c2);
            match ch.algo {
                0 => { c1 = Self::op_out(t, &ch.op[1], ch.op[1].phase.wrapping_add((m1 as u32) << 10), am); m2 = Self::op_out(t, &ch.op[2], ch.op[2].phase.wrapping_add((ch.mem as u32) << 10), am); c2 = Self::op_out(t, &ch.op[3], ch.op[3].phase.wrapping_add((m2 as u32) << 10), am); }
                1 => { c1 = Self::op_out(t, &ch.op[1], ch.op[1].phase, am); m2 = Self::op_out(t, &ch.op[2], ch.op[2].phase.wrapping_add((ch.mem as u32) << 10), am); c2 = Self::op_out(t, &ch.op[3], ch.op[3].phase.wrapping_add((m2 as u32) << 10), am); }
                2 => { c1 = Self::op_out(t, &ch.op[1], ch.op[1].phase, am); m2 = Self::op_out(t, &ch.op[2], ch.op[2].phase.wrapping_add((ch.mem as u32) << 10), am); c2 = Self::op_out(t, &ch.op[3], ch.op[3].phase.wrapping_add(((m1 + m2) as u32) << 10), am); }
                3 => { c1 = Self::op_out(t, &ch.op[1], ch.op[1].phase.wrapping_add((m1 as u32) << 10), am); m2 = Self::op_out(t, &ch.op[2], ch.op[2].phase, am); c2 = Self::op_out(t, &ch.op[3], ch.op[3].phase.wrapping_add(((ch.mem + m2) as u32) << 10), am); }
                4 => { c1 = Self::op_out(t, &ch.op[1], ch.op[1].phase.wrapping_add((m1 as u32) << 10), am); m2 = Self::op_out(t, &ch.op[2], ch.op[2].phase, am); c2 = Self::op_out(t, &ch.op[3], ch.op[3].phase.wrapping_add((m2 as u32) << 10), am); }
                5 => { c1 = Self::op_out(t, &ch.op[1], ch.op[1].phase.wrapping_add((m1 as u32) << 10), am); m2 = Self::op_out(t, &ch.op[2], ch.op[2].phase.wrapping_add((ch.mem as u32) << 10), am); c2 = Self::op_out(t, &ch.op[3], ch.op[3].phase.wrapping_add((m1 as u32) << 10), am); }
                6 => { c1 = Self::op_out(t, &ch.op[1], ch.op[1].phase.wrapping_add((m1 as u32) << 10), am); m2 = Self::op_out(t, &ch.op[2], ch.op[2].phase, am); c2 = Self::op_out(t, &ch.op[3], ch.op[3].phase, am); }
                _ => { c1 = Self::op_out(t, &ch.op[1], ch.op[1].phase, am); m2 = Self::op_out(t, &ch.op[2], ch.op[2].phase, am); c2 = Self::op_out(t, &ch.op[3], ch.op[3].phase, am); }
            }
            let mix = match ch.algo { 0..=3 => c2, 4 => c1 + c2, 5 | 6 => c1 + m2 + c2, _ => m1 + c1 + m2 + c2 };
            let mix = mix.clamp(-8192, 8191) & !0x1F;
            // the memory operator for the next sample and the feedback history
            let ch = &mut self.ch[c];
            ch.mem = match ch.algo { 0 => c1, 1 => m1 + c1, 2 => c1, 3 => c1, 5 => m1, _ => 0 };
            ch.op1_out[0] = ch.op1_out[1]; ch.op1_out[1] = m1;
            // phases advance, with vibrato
            for s in 0..4 {
                let o = &mut ch.op[s];
                let incr = if pm != 0 {
                    let f = (((ch.fnum as i32) << 1) + pm) as u32 & 0xFFF;
                    let fc = (f << ch.block) >> 2;
                    let dt = DT_TAB[(o.dt & 3) as usize][o.kcode as usize] as i32 * if o.dt & 4 != 0 { -1 } else { 1 };
                    ((fc as i32 + dt) as u32 & 0x1FFFF) * if o.mul == 0 { 1 } else { o.mul as u32 * 2 } >> 1
                } else { o.incr };
                o.phase = o.phase.wrapping_add(incr);
            }
            if ch.pan_l { l += mix; } if ch.pan_r { r += mix; }
        }
        (l.clamp(-32768, 32767), r.clamp(-32768, 32767))
    }
    /// `n` samples at the chip's own rate (clock / 144), resampled to `out` at 48 kHz by `rate`.
    pub fn mix(&mut self, chip_samples: u32, out: &mut Vec<f32>, rate: u32) {
        for _ in 0..chip_samples {
            let (l, r) = self.sample();
            self.acc += crate::SAMPLE_RATE;
            while self.acc >= rate {
                self.acc -= rate;
                if out.len() < 96_000 { out.push(l as f32 / 32768.0 * 0.9); out.push(r as f32 / 32768.0 * 0.9); }
            }
        }
    }
}
