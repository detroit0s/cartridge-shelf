//! Game Boy sound: two square channels (one with sweep), wave channel, noise channel.
use crate::prelude::*;

use crate::SAMPLE_RATE;

const CLOCK: f64 = 4_194_304.0;
const DUTY: [[u8; 8]; 4] = [
    [0, 0, 0, 0, 0, 0, 0, 1],
    [1, 0, 0, 0, 0, 0, 0, 1],
    [1, 0, 0, 0, 0, 1, 1, 1],
    [0, 1, 1, 1, 1, 1, 1, 0],
];
const READ_MASK: [u8; 0x30] = [
    0x80, 0x3F, 0x00, 0xFF, 0xBF, 0xFF, 0x3F, 0x00, 0xFF, 0xBF, 0x7F, 0xFF, 0x9F, 0xFF, 0xBF, 0xFF,
    0xFF, 0x00, 0x00, 0xBF, 0x00, 0x00, 0x70, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];

#[derive(Default)]
struct Square {
    on: bool,
    dac: bool,
    duty: u8,
    pos: u8,
    freq: u16,
    timer: i32,
    length: u16,
    len_en: bool,
    vol: u8,
    env_add: bool,
    env_period: u8,
    env_timer: u8,
    // sweep (channel 1 only)
    sw_period: u8,
    sw_neg: bool,
    sw_shift: u8,
    sw_timer: u8,
    sw_on: bool,
    sw_shadow: u16,
}

impl Square {
    fn period(&self) -> i32 { (2048 - self.freq as i32) * 4 }
    fn output(&self) -> f32 {
        if !self.on || !self.dac { return 0.0; }
        (DUTY[self.duty as usize][self.pos as usize] * self.vol) as f32 / 15.0
    }
    fn clock(&mut self, cycles: i32) {
        self.timer -= cycles;
        while self.timer <= 0 {
            self.timer += self.period();
            self.pos = (self.pos + 1) & 7;
        }
    }
    fn envelope(&mut self) {
        if self.env_period == 0 { return; }
        if self.env_timer > 0 { self.env_timer -= 1; }
        if self.env_timer == 0 {
            self.env_timer = self.env_period;
            if self.env_add && self.vol < 15 { self.vol += 1; }
            if !self.env_add && self.vol > 0 { self.vol -= 1; }
        }
    }
    fn sweep_calc(&mut self) -> u16 {
        let d = self.sw_shadow >> self.sw_shift;
        let f = if self.sw_neg { self.sw_shadow.wrapping_sub(d) } else { self.sw_shadow + d };
        if f > 2047 { self.on = false; }
        f
    }
    fn sweep(&mut self) {
        if self.sw_timer > 0 { self.sw_timer -= 1; }
        if self.sw_timer == 0 {
            self.sw_timer = if self.sw_period == 0 { 8 } else { self.sw_period };
            if self.sw_on && self.sw_period != 0 {
                let f = self.sweep_calc();
                if f <= 2047 && self.sw_shift != 0 {
                    self.sw_shadow = f;
                    self.freq = f;
                    self.sweep_calc();
                }
            }
        }
    }
}

#[derive(Default)]
struct Wave {
    on: bool,
    dac: bool,
    freq: u16,
    timer: i32,
    pos: u8,
    length: u16,
    len_en: bool,
    shift: u8, // 0 = mute, 1 = 100%, 2 = 50%, 3 = 25%
    sample: u8,
}

#[derive(Default)]
struct Noise {
    on: bool,
    dac: bool,
    timer: i32,
    lfsr: u16,
    narrow: bool,
    divisor: u8,
    clock_shift: u8,
    length: u16,
    len_en: bool,
    vol: u8,
    env_add: bool,
    env_period: u8,
    env_timer: u8,
}

impl Noise {
    fn period(&self) -> i32 {
        let d = if self.divisor == 0 { 8 } else { self.divisor as i32 * 16 };
        d << self.clock_shift
    }
}

crate::snap_struct!(Square { on, dac, duty, pos, freq, timer, length, len_en, vol, env_add, env_period, env_timer, sw_period, sw_neg, sw_shift, sw_timer, sw_on, sw_shadow });
crate::snap_struct!(Wave { on, dac, freq, timer, pos, length, len_en, shift, sample });
crate::snap_struct!(Noise { on, dac, timer, lfsr, narrow, divisor, clock_shift, length, len_en, vol, env_add, env_period, env_timer });
crate::snap_struct!(Apu { regs, wave_ram, power, sq1, sq2, wave, noise, seq_timer, seq_step, sample_acc, out, hp_l, hp_r, external });

pub struct Apu {
    regs: [u8; 0x30],
    wave_ram: [u8; 16],
    power: bool,
    sq1: Square,
    sq2: Square,
    wave: Wave,
    noise: Noise,
    seq_timer: i32,
    seq_step: u8,
    sample_acc: f64,
    out: Vec<f32>,
    hp_l: f32,
    hp_r: f32,
    /// When true the owner samples `current()` itself (GBA) and no output is buffered here.
    pub external: bool,
}

impl Apu {
    pub fn new() -> Self {
        Apu {
            regs: [0; 0x30],
            wave_ram: [0; 16],
            power: true,
            sq1: Square::default(),
            sq2: Square::default(),
            wave: Wave::default(),
            noise: Noise { lfsr: 0x7FFF, ..Default::default() },
            seq_timer: 8192,
            seq_step: 0,
            sample_acc: 0.0,
            out: Vec::with_capacity(4096),
            hp_l: 0.0,
            hp_r: 0.0,
            external: false,
        }
    }

    pub fn power_on_defaults(&mut self) {
        let init: [(usize, u8); 21] = [
            (0x10, 0x80), (0x11, 0xBF), (0x12, 0xF3), (0x13, 0xFF), (0x14, 0xBF), (0x16, 0x3F), (0x17, 0x00),
            (0x18, 0xFF), (0x19, 0xBF), (0x1A, 0x7F), (0x1B, 0xFF), (0x1C, 0x9F), (0x1D, 0xFF), (0x1E, 0xBF),
            (0x20, 0xFF), (0x21, 0x00), (0x22, 0x00), (0x23, 0xBF), (0x24, 0x77), (0x25, 0xF3), (0x26, 0xF1),
        ];
        for (r, v) in init {
            self.write(r, v);
        }
        // the boot sound leaves channel 1 off but its DAC on
        self.sq1.on = false;
        self.sq2.on = false;
        self.wave.on = false;
        self.noise.on = false;
    }

    pub fn read(&self, r: usize) -> u8 {
        if (0x30..=0x3F).contains(&r) {
            return self.wave_ram[r - 0x30];
        }
        let i = r - 0x10;
        if r == 0x26 {
            return 0x70
                | ((self.power as u8) << 7)
                | (self.sq1.on as u8)
                | ((self.sq2.on as u8) << 1)
                | ((self.wave.on as u8) << 2)
                | ((self.noise.on as u8) << 3);
        }
        self.regs[i] | READ_MASK[i]
    }

    pub fn write(&mut self, r: usize, v: u8) {
        if (0x30..=0x3F).contains(&r) {
            self.wave_ram[r - 0x30] = v;
            return;
        }
        if r == 0x26 {
            let on = v & 0x80 != 0;
            if self.power && !on {
                for x in 0x10..0x26 { self.regs[x - 0x10] = 0; }
                self.sq1 = Square::default();
                self.sq2 = Square::default();
                self.wave = Wave::default();
                self.noise = Noise { lfsr: 0x7FFF, ..Default::default() };
            }
            if !self.power && on {
                self.seq_step = 0;
            }
            self.power = on;
            return;
        }
        if !self.power {
            return;
        }
        self.regs[r - 0x10] = v;
        match r {
            0x10 => {
                self.sq1.sw_period = (v >> 4) & 7;
                self.sq1.sw_neg = v & 8 != 0;
                self.sq1.sw_shift = v & 7;
            }
            0x11 => { self.sq1.duty = v >> 6; self.sq1.length = 64 - (v & 63) as u16; }
            0x16 => { self.sq2.duty = v >> 6; self.sq2.length = 64 - (v & 63) as u16; }
            0x12 | 0x17 => {
                let s = if r == 0x12 { &mut self.sq1 } else { &mut self.sq2 };
                s.dac = v & 0xF8 != 0;
                if !s.dac { s.on = false; }
            }
            0x13 => self.sq1.freq = (self.sq1.freq & 0x700) | v as u16,
            0x18 => self.sq2.freq = (self.sq2.freq & 0x700) | v as u16,
            0x14 | 0x19 => {
                let nrx2 = self.regs[r - 0x10 - 2];
                let s = if r == 0x14 { &mut self.sq1 } else { &mut self.sq2 };
                s.freq = (s.freq & 0xFF) | (((v & 7) as u16) << 8);
                s.len_en = v & 0x40 != 0;
                if v & 0x80 != 0 {
                    s.on = s.dac;
                    if s.length == 0 { s.length = 64; }
                    s.timer = s.period();
                    s.vol = nrx2 >> 4;
                    s.env_add = nrx2 & 8 != 0;
                    s.env_period = nrx2 & 7;
                    s.env_timer = s.env_period;
                    if r == 0x14 {
                        s.sw_shadow = s.freq;
                        s.sw_timer = if s.sw_period == 0 { 8 } else { s.sw_period };
                        s.sw_on = s.sw_period != 0 || s.sw_shift != 0;
                        if s.sw_shift != 0 { s.sweep_calc(); }
                    }
                }
            }
            0x1A => { self.wave.dac = v & 0x80 != 0; if !self.wave.dac { self.wave.on = false; } }
            0x1B => self.wave.length = 256 - v as u16,
            0x1C => self.wave.shift = (v >> 5) & 3,
            0x1D => self.wave.freq = (self.wave.freq & 0x700) | v as u16,
            0x1E => {
                self.wave.freq = (self.wave.freq & 0xFF) | (((v & 7) as u16) << 8);
                self.wave.len_en = v & 0x40 != 0;
                if v & 0x80 != 0 {
                    self.wave.on = self.wave.dac;
                    if self.wave.length == 0 { self.wave.length = 256; }
                    self.wave.timer = (2048 - self.wave.freq as i32) * 2;
                    self.wave.pos = 0;
                }
            }
            0x20 => self.noise.length = 64 - (v & 63) as u16,
            0x21 => { self.noise.dac = v & 0xF8 != 0; if !self.noise.dac { self.noise.on = false; } }
            0x22 => {
                self.noise.clock_shift = v >> 4;
                self.noise.narrow = v & 8 != 0;
                self.noise.divisor = v & 7;
            }
            0x23 => {
                self.noise.len_en = v & 0x40 != 0;
                if v & 0x80 != 0 {
                    let n = &mut self.noise;
                    let nr42 = self.regs[0x21 - 0x10];
                    n.on = n.dac;
                    if n.length == 0 { n.length = 64; }
                    n.timer = n.period();
                    n.lfsr = 0x7FFF;
                    n.vol = nr42 >> 4;
                    n.env_add = nr42 & 8 != 0;
                    n.env_period = nr42 & 7;
                    n.env_timer = n.env_period;
                }
            }
            _ => {}
        }
    }

    fn frame_sequencer(&mut self) {
        let step = self.seq_step;
        self.seq_step = (self.seq_step + 1) & 7;
        if step & 1 == 0 {
            // length counters at 256 Hz
            for (len, en, on) in [
                (&mut self.sq1.length, self.sq1.len_en, &mut self.sq1.on),
                (&mut self.sq2.length, self.sq2.len_en, &mut self.sq2.on),
                (&mut self.noise.length, self.noise.len_en, &mut self.noise.on),
            ] {
                if en && *len > 0 {
                    *len -= 1;
                    if *len == 0 { *on = false; }
                }
            }
            if self.wave.len_en && self.wave.length > 0 {
                self.wave.length -= 1;
                if self.wave.length == 0 { self.wave.on = false; }
            }
        }
        if step == 2 || step == 6 {
            self.sq1.sweep();
        }
        if step == 7 {
            self.sq1.envelope();
            self.sq2.envelope();
            let n = &mut self.noise;
            if n.env_period != 0 {
                if n.env_timer > 0 { n.env_timer -= 1; }
                if n.env_timer == 0 {
                    n.env_timer = n.env_period;
                    if n.env_add && n.vol < 15 { n.vol += 1; }
                    if !n.env_add && n.vol > 0 { n.vol -= 1; }
                }
            }
        }
    }

    /// Advance by `cycles` base-clock cycles (4.19 MHz).
    pub fn step(&mut self, cycles: u32) {
        let step_rate = CLOCK / SAMPLE_RATE as f64;
        // run in small chunks so channel timers and sample points stay close together
        let mut left = cycles as i32;
        while left > 0 {
            let chunk = left.min(16);
            left -= chunk;
            if self.power {
                self.seq_timer -= chunk;
                if self.seq_timer <= 0 {
                    self.seq_timer += 8192;
                    self.frame_sequencer();
                }
                self.sq1.clock(chunk);
                self.sq2.clock(chunk);
                // wave
                let w = &mut self.wave;
                w.timer -= chunk;
                while w.timer <= 0 {
                    w.timer += (2048 - w.freq as i32) * 2;
                    w.pos = (w.pos + 1) & 31;
                    let byte = self.wave_ram[(w.pos / 2) as usize];
                    w.sample = if w.pos & 1 == 0 { byte >> 4 } else { byte & 0xF };
                }
                // noise
                let n = &mut self.noise;
                n.timer -= chunk;
                while n.timer <= 0 {
                    n.timer += n.period();
                    let bit = (n.lfsr ^ (n.lfsr >> 1)) & 1;
                    n.lfsr = (n.lfsr >> 1) | (bit << 14);
                    if n.narrow {
                        n.lfsr = (n.lfsr & !0x40) | (bit << 6);
                    }
                }
            }
            if self.external {
                continue;
            }
            self.sample_acc += chunk as f64;
            if self.sample_acc >= step_rate {
                self.sample_acc -= step_rate;
                self.mix();
            }
        }
    }

    pub fn powered(&self) -> bool { self.power }

    fn mix(&mut self) {
        let (l, r) = self.current();
        // remove DC offset (simple high-pass, like the capacitor on real hardware)
        let ol = l - self.hp_l;
        let or = r - self.hp_r;
        self.hp_l = l - ol * 0.996;
        self.hp_r = r - or * 0.996;
        if self.out.len() < 48_000 {
            self.out.push(ol * 0.8);
            self.out.push(or * 0.8);
        }
    }

    /// Current stereo output of the four channels (0..1 range, before filtering).
    pub fn current(&self) -> (f32, f32) {
        let mut l = 0.0f32;
        let mut r = 0.0f32;
        if self.power {
            let ch = [
                self.sq1.output(),
                self.sq2.output(),
                if self.wave.on && self.wave.dac && self.wave.shift != 0 {
                    (self.wave.sample >> (self.wave.shift - 1)) as f32 / 15.0
                } else {
                    0.0
                },
                if self.noise.on && self.noise.dac && self.noise.lfsr & 1 == 0 {
                    self.noise.vol as f32 / 15.0
                } else {
                    0.0
                },
            ];
            let nr51 = self.regs[0x25 - 0x10];
            let nr50 = self.regs[0x24 - 0x10];
            for (i, v) in ch.iter().enumerate() {
                if nr51 & (1 << (i + 4)) != 0 { l += v; }
                if nr51 & (1 << i) != 0 { r += v; }
            }
            l *= ((nr50 >> 4) & 7) as f32 + 1.0;
            r *= (nr50 & 7) as f32 + 1.0;
            l /= 32.0;
            r /= 32.0;
        }
        (l, r)
    }

    pub fn take(&mut self, out: &mut Vec<f32>) {
        out.extend_from_slice(&self.out);
        self.out.clear();
    }
}
