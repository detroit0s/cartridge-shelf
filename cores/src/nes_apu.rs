//! NES sound (2A03): two pulse channels, triangle, noise and the sample (DMC) channel.
use crate::prelude::*;

use crate::SAMPLE_RATE;

const CPU_HZ: u32 = 1_789_773;
const LEN: [u8; 32] = [
    10, 254, 20, 2, 40, 4, 80, 6, 160, 8, 60, 10, 14, 12, 26, 14, 12, 16, 24, 18, 48, 20, 96, 22, 192, 24, 72, 26, 16,
    28, 32, 30,
];
const DUTY: [[u8; 8]; 4] = [
    [0, 1, 0, 0, 0, 0, 0, 0],
    [0, 1, 1, 0, 0, 0, 0, 0],
    [0, 1, 1, 1, 1, 0, 0, 0],
    [1, 0, 0, 1, 1, 1, 1, 1],
];
const TRI: [u8; 32] = [
    15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15,
];
const NOISE: [u16; 16] = [4, 8, 16, 32, 64, 96, 128, 160, 202, 254, 380, 508, 762, 1016, 2034, 4068];
const DMC_RATE: [u16; 16] = [428, 380, 340, 320, 286, 254, 226, 214, 190, 160, 142, 128, 106, 84, 72, 54];

#[derive(Default, Clone, Copy)]
struct Envelope { start: bool, div: u8, decay: u8, period: u8, constant: bool, looped: bool }

impl Envelope {
    fn clock(&mut self) {
        if self.start {
            self.start = false;
            self.decay = 15;
            self.div = self.period;
        } else if self.div == 0 {
            self.div = self.period;
            if self.decay > 0 { self.decay -= 1; } else if self.looped { self.decay = 15; }
        } else {
            self.div -= 1;
        }
    }
    fn volume(&self) -> u8 { if self.constant { self.period } else { self.decay } }
}

#[derive(Default)]
struct Pulse {
    enabled: bool, duty: u8, seq: u8, timer: u16, period: u16, length: u8, env: Envelope,
    sw_en: bool, sw_period: u8, sw_neg: bool, sw_shift: u8, sw_reload: bool, sw_div: u8, first: bool,
}

impl Pulse {
    fn target(&self) -> i32 {
        let change = (self.period >> self.sw_shift) as i32;
        if self.sw_neg { self.period as i32 - change - self.first as i32 } else { self.period as i32 + change }
    }
    fn muted(&self) -> bool { self.period < 8 || (!self.sw_neg && self.target() > 0x7FF) }
    fn write(&mut self, r: u16, v: u8) {
        match r & 3 {
            0 => {
                self.duty = v >> 6;
                self.env.looped = v & 0x20 != 0;
                self.env.constant = v & 0x10 != 0;
                self.env.period = v & 0xF;
            }
            1 => {
                self.sw_en = v & 0x80 != 0;
                self.sw_period = (v >> 4) & 7;
                self.sw_neg = v & 8 != 0;
                self.sw_shift = v & 7;
                self.sw_reload = true;
            }
            2 => self.period = (self.period & 0x700) | v as u16,
            _ => {
                self.period = (self.period & 0xFF) | (((v & 7) as u16) << 8);
                if self.enabled { self.length = LEN[(v >> 3) as usize]; }
                self.seq = 0;
                self.env.start = true;
            }
        }
    }
    /// Returns true when the output step changed.
    fn tick(&mut self) -> bool {
        if self.timer == 0 {
            self.timer = self.period;
            self.seq = (self.seq + 1) & 7;
            true
        } else {
            self.timer -= 1;
            false
        }
    }
    fn half(&mut self) {
        if !self.env.looped && self.length > 0 { self.length -= 1; }
        if self.sw_div == 0 && self.sw_en && self.sw_shift > 0 && !self.muted() {
            self.period = self.target().max(0) as u16;
        }
        if self.sw_div == 0 || self.sw_reload {
            self.sw_div = self.sw_period;
            self.sw_reload = false;
        } else {
            self.sw_div -= 1;
        }
    }
    fn out(&self) -> u8 {
        if self.length == 0 || self.muted() || DUTY[self.duty as usize][self.seq as usize] == 0 { 0 } else { self.env.volume() }
    }
}

#[derive(Default)]
struct Triangle {
    enabled: bool, control: bool, reload_val: u8, reload: bool, linear: u8,
    timer: u16, period: u16, seq: u8, length: u8,
}

#[derive(Default)]
struct Noise { enabled: bool, mode: bool, timer: u16, period: u16, shift: u16, length: u8, env: Envelope }

#[derive(Default)]
struct Dmc {
    irq_en: bool, looped: bool, rate: u16, timer: u16, output: u8,
    start_addr: u16, start_len: u16, addr: u16, left: u16,
    buffer: Option<u8>, shift: u8, bits: u8, silent: bool,
}

crate::snap_struct!(Envelope { start, div, decay, period, constant, looped });
crate::snap_struct!(Pulse { enabled, duty, seq, timer, period, length, env, sw_en, sw_period, sw_neg, sw_shift, sw_reload, sw_div, first });
crate::snap_struct!(Triangle { enabled, control, reload_val, reload, linear, timer, period, seq, length });
crate::snap_struct!(Noise { enabled, mode, timer, period, shift, length, env });
crate::snap_struct!(Dmc { irq_en, looped, rate, timer, output, start_addr, start_len, addr, left, buffer, shift, bits, silent });
// the two mixing tables are constants
crate::snap_struct!(Apu { p1, p2, tri, noise, dmc, mode5, irq_inhibit, frame_irq, dmc_irq, frame_cycle, odd, acc, sum, sum_n, mix, dirty, hp, hp_prev, out });

pub struct Apu {
    p1: Pulse,
    p2: Pulse,
    tri: Triangle,
    noise: Noise,
    dmc: Dmc,
    mode5: bool,
    irq_inhibit: bool,
    pub frame_irq: bool,
    pub dmc_irq: bool,
    frame_cycle: u32,
    odd: bool,
    pulse_table: [f32; 31],
    tnd_table: [f32; 203],
    acc: u32,   // integer resampling accumulator: the ESP32-P4 has no double-precision FPU
    sum: f32,
    sum_n: u32,
    // the mixed level only changes when a channel steps or a register/frame event happens
    mix: f32,
    dirty: bool,
    hp: f32,
    hp_prev: f32,
    out: Vec<f32>,
}

impl Apu {
    pub fn new() -> Self {
        let mut pulse_table = [0f32; 31];
        for (i, v) in pulse_table.iter_mut().enumerate().skip(1) {
            *v = 95.52 / (8128.0 / i as f32 + 100.0);
        }
        let mut tnd_table = [0f32; 203];
        for (i, v) in tnd_table.iter_mut().enumerate().skip(1) {
            *v = 163.67 / (24329.0 / i as f32 + 100.0);
        }
        Apu {
            p1: Pulse { first: true, ..Default::default() },
            p2: Pulse::default(),
            tri: Triangle::default(),
            noise: Noise { shift: 1, period: NOISE[0], ..Default::default() },
            dmc: Dmc { rate: DMC_RATE[0], bits: 8, silent: true, ..Default::default() },
            mode5: false,
            irq_inhibit: false,
            frame_irq: false,
            dmc_irq: false,
            frame_cycle: 0,
            odd: false,
            pulse_table,
            tnd_table,
            acc: 0,
            sum: 0.0,
            sum_n: 0,
            mix: 0.0,
            dirty: true,
            hp: 0.0,
            hp_prev: 0.0,
            out: Vec::with_capacity(4096),
        }
    }

    pub fn read_status(&mut self) -> u8 {
        let v = (self.p1.length > 0) as u8
            | ((self.p2.length > 0) as u8) << 1
            | ((self.tri.length > 0) as u8) << 2
            | ((self.noise.length > 0) as u8) << 3
            | ((self.dmc.left > 0) as u8) << 4
            | (self.frame_irq as u8) << 6
            | (self.dmc_irq as u8) << 7;
        self.frame_irq = false;
        v
    }

    pub fn write(&mut self, addr: u16, v: u8) {
        self.dirty = true;
        match addr {
            0x4000..=0x4003 => self.p1.write(addr, v),
            0x4004..=0x4007 => self.p2.write(addr, v),
            0x4008 => {
                self.tri.control = v & 0x80 != 0;
                self.tri.reload_val = v & 0x7F;
            }
            0x400A => self.tri.period = (self.tri.period & 0x700) | v as u16,
            0x400B => {
                self.tri.period = (self.tri.period & 0xFF) | (((v & 7) as u16) << 8);
                if self.tri.enabled { self.tri.length = LEN[(v >> 3) as usize]; }
                self.tri.reload = true;
            }
            0x400C => {
                self.noise.env.looped = v & 0x20 != 0;
                self.noise.env.constant = v & 0x10 != 0;
                self.noise.env.period = v & 0xF;
            }
            0x400E => {
                self.noise.mode = v & 0x80 != 0;
                self.noise.period = NOISE[(v & 0xF) as usize];
            }
            0x400F => {
                if self.noise.enabled { self.noise.length = LEN[(v >> 3) as usize]; }
                self.noise.env.start = true;
            }
            0x4010 => {
                self.dmc.irq_en = v & 0x80 != 0;
                if !self.dmc.irq_en { self.dmc_irq = false; }
                self.dmc.looped = v & 0x40 != 0;
                self.dmc.rate = DMC_RATE[(v & 0xF) as usize];
            }
            0x4011 => self.dmc.output = v & 0x7F,
            0x4012 => self.dmc.start_addr = 0xC000 | ((v as u16) << 6),
            0x4013 => self.dmc.start_len = ((v as u16) << 4) | 1,
            0x4015 => {
                self.p1.enabled = v & 1 != 0;
                self.p2.enabled = v & 2 != 0;
                self.tri.enabled = v & 4 != 0;
                self.noise.enabled = v & 8 != 0;
                if !self.p1.enabled { self.p1.length = 0; }
                if !self.p2.enabled { self.p2.length = 0; }
                if !self.tri.enabled { self.tri.length = 0; }
                if !self.noise.enabled { self.noise.length = 0; }
                self.dmc_irq = false;
                if v & 0x10 == 0 {
                    self.dmc.left = 0;
                } else if self.dmc.left == 0 {
                    self.dmc.addr = self.dmc.start_addr;
                    self.dmc.left = self.dmc.start_len;
                }
            }
            0x4017 => {
                self.mode5 = v & 0x80 != 0;
                self.irq_inhibit = v & 0x40 != 0;
                if self.irq_inhibit { self.frame_irq = false; }
                self.frame_cycle = 0;
                if self.mode5 {
                    self.quarter();
                    self.half();
                }
            }
            _ => {}
        }
    }

    fn quarter(&mut self) {
        self.dirty = true;
        self.p1.env.clock();
        self.p2.env.clock();
        self.noise.env.clock();
        let t = &mut self.tri;
        if t.reload { t.linear = t.reload_val; } else if t.linear > 0 { t.linear -= 1; }
        if !t.control { t.reload = false; }
    }

    fn half(&mut self) {
        self.dirty = true;
        self.p1.half();
        self.p2.half();
        if !self.tri.control && self.tri.length > 0 { self.tri.length -= 1; }
        if !self.noise.env.looped && self.noise.length > 0 { self.noise.length -= 1; }
    }

    /// Address the sample channel wants to read, if its buffer is empty.
    pub fn dmc_request(&self) -> Option<u16> {
        if self.dmc.buffer.is_none() && self.dmc.left > 0 { Some(self.dmc.addr) } else { None }
    }

    pub fn dmc_fill(&mut self, b: u8) {
        let d = &mut self.dmc;
        d.buffer = Some(b);
        d.addr = if d.addr == 0xFFFF { 0x8000 } else { d.addr + 1 };
        d.left -= 1;
        if d.left == 0 {
            if d.looped {
                d.addr = d.start_addr;
                d.left = d.start_len;
            } else if d.irq_en {
                self.dmc_irq = true;
            }
        }
    }

    /// Run `cycles` CPU cycles. `prg` reads a byte of the cartridge for the sample channel.
    pub fn run(&mut self, cycles: u32, mut prg: impl FnMut(u16) -> u8) {
        for _ in 0..cycles {
            self.tick();
            if let Some(a) = self.dmc_request() {
                let b = prg(a.max(0x8000));
                self.dmc_fill(b);
            }
        }
    }

    /// One CPU cycle.
    #[inline(always)]
    fn tick(&mut self) {
        // frame counter
        self.frame_cycle += 1;
        match (self.frame_cycle, self.mode5) {
            (7457, _) | (22371, _) => self.quarter(),
            (14913, _) => { self.quarter(); self.half(); }
            (29829, false) => {
                self.quarter();
                self.half();
                if !self.irq_inhibit { self.frame_irq = true; }
            }
            (29830, false) => self.frame_cycle = 0,
            (37281, true) => { self.quarter(); self.half(); }
            (37282, true) => self.frame_cycle = 0,
            _ => {}
        }

        // timers
        self.odd = !self.odd;
        if self.odd {
            let a = self.p1.tick();
            let b = self.p2.tick();
            if a | b { self.dirty = true; }
        }
        let t = &mut self.tri;
        if t.timer == 0 {
            t.timer = t.period;
            if t.length > 0 && t.linear > 0 { t.seq = (t.seq + 1) & 31; self.dirty = true; }
        } else {
            t.timer -= 1;
        }
        let n = &mut self.noise;
        if n.timer == 0 {
            n.timer = n.period - 1;
            let fb = (n.shift & 1) ^ ((n.shift >> if n.mode { 6 } else { 1 }) & 1);
            n.shift = (n.shift >> 1) | (fb << 14);
            self.dirty = true;
        } else {
            n.timer -= 1;
        }
        let d = &mut self.dmc;
        if d.timer == 0 {
            d.timer = d.rate - 1;
            self.dirty = true;
            if !d.silent {
                if d.shift & 1 != 0 {
                    if d.output <= 125 { d.output += 2; }
                } else if d.output >= 2 {
                    d.output -= 2;
                }
            }
            d.shift >>= 1;
            d.bits -= 1;
            if d.bits == 0 {
                d.bits = 8;
                match d.buffer.take() {
                    Some(b) => { d.shift = b; d.silent = false; }
                    None => d.silent = true,
                }
            }
        } else {
            d.timer -= 1;
        }

        // mix + resample (box filter)
        if self.dirty {
            self.dirty = false;
            let tri_out = if self.tri.period < 2 { 7 } else { TRI[self.tri.seq as usize] };
            let noise_out = if self.noise.length == 0 || self.noise.shift & 1 != 0 { 0 } else { self.noise.env.volume() };
            self.mix = self.pulse_table[(self.p1.out() + self.p2.out()) as usize]
                + self.tnd_table[(3 * tri_out as usize + 2 * noise_out as usize + self.dmc.output as usize).min(202)];
        }
        self.sum += self.mix;
        self.sum_n += 1;
        self.acc += SAMPLE_RATE;
        if self.acc >= CPU_HZ {
            self.acc -= CPU_HZ;
            let v = self.sum / self.sum_n as f32;
            self.sum = 0.0;
            self.sum_n = 0;
            // high-pass to remove the DC offset
            let o = v - self.hp_prev + 0.996 * self.hp;
            self.hp_prev = v;
            self.hp = o;
            if self.out.len() < 48_000 {
                self.out.push(o);
                self.out.push(o);
            }
        }
    }

    pub fn take(&mut self, out: &mut Vec<f32>) {
        out.extend_from_slice(&self.out);
        self.out.clear();
    }
}
