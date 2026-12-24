//! The Virtual Boy's VSU: five channels playing 32-step waves of 6 bits (five waves in RAM), a
//! sixth playing noise from a 15-bit shift register with eight tap choices, each with a left and a
//! right volume, an envelope, an interval timer that can stop it, and on channel 5 a sweep or a
//! modulation from a 32-entry table. Clocked at 5 MHz (the CPU clock / 4); samples at 48 kHz.

use crate::prelude::*;

const CLOCK: u32 = 5_000_000;
const RATE: u32 = crate::SAMPLE_RATE;
const TAPS: [u32; 8] = [14, 10, 13, 4, 8, 6, 9, 11];

crate::snap_struct!(Chan { int, lrv, freq, ev0, ev1, ram, enabled, eff_freq, counter, pos, env, env_counter, interval_counter });
#[derive(Clone, Default)]
pub struct Chan {
    int: u8, lrv: u8, freq: u16, ev0: u8, ev1: u8, ram: u8,
    enabled: bool,
    eff_freq: u16,
    counter: i32,
    pos: u8,
    env: u8,
    env_counter: u8,
    interval_counter: u8,
}

crate::snap_struct!(Vsu { ch, wave, modt, swp, sweep_counter, mod_pos, lfsr, noise_latch, acc, effects_div, interval_div, env_div, noise_div });
pub struct Vsu {
    ch: Vec<Chan>,
    wave: Vec<u8>,
    modt: Vec<i8>,
    swp: u8,
    sweep_counter: u8,
    mod_pos: u8,
    lfsr: u16,
    noise_latch: u8,
    acc: u32,
    effects_div: u32,
    interval_div: u32,
    env_div: u32,
    noise_div: u32,
}

impl Vsu {
    pub fn new() -> Vsu {
        Vsu { ch: vec![Chan::default(); 6], wave: vec![0; 5 * 32], modt: vec![0; 32], swp: 0, sweep_counter: 0, mod_pos: 0, lfsr: 1, noise_latch: 0, acc: 0, effects_div: 4800, interval_div: 4, env_div: 4, noise_div: 120 }
    }
    pub fn write(&mut self, a: u32, v: u8) {
        let a = a & 0x7FF;
        if a & 3 != 0 { return; }
        match a {
            0x000..=0x27F => self.wave[((a >> 7) as usize) * 32 + ((a >> 2) & 31) as usize] = v & 0x3F,
            0x280..=0x3FF => self.modt[((a >> 2) & 31) as usize] = v as i8,
            0x400..=0x57F => {
                let c = ((a - 0x400) >> 6) as usize;
                let ch = &mut self.ch[c];
                match (a >> 2) & 0xF {
                    0 => {
                        ch.int = v & !0x40;
                        ch.enabled = v & 0x80 != 0;
                        if ch.enabled {
                            ch.eff_freq = ch.freq;
                            ch.counter = (2048 - ch.eff_freq as i32) * if c == 5 { 10 } else { 1 };
                            ch.interval_counter = (v & 0x1F) + 1;
                            ch.env_counter = (ch.ev0 & 7) + 1;
                            ch.pos = 0;
                            if c == 5 { self.lfsr = 1; }
                            if c == 4 { self.sweep_counter = 0; self.mod_pos = 0; }
                        }
                    }
                    1 => ch.lrv = v,
                    2 => { ch.freq = (ch.freq & 0x700) | v as u16; ch.eff_freq = ch.freq; }
                    3 => { ch.freq = (ch.freq & 0xFF) | ((v & 7) as u16) << 8; ch.eff_freq = ch.freq; }
                    4 => { ch.ev0 = v; ch.env = v >> 4; }
                    5 => ch.ev1 = v,
                    6 => ch.ram = v & 0xF,
                    7 => if c == 4 { self.swp = v; },
                    _ => {}
                }
            }
            0x580 => if v & 1 != 0 { for ch in self.ch.iter_mut() { ch.enabled = false; } },
            _ => {}
        }
    }
    /// The slow clocks: effects every 4800 VSU clocks, intervals every 4 of those, envelopes every 4 of those.
    fn effects_tick(&mut self) {
        // sweep / modulation on channel 5
        let interval = ((self.swp >> 4) & 7) as u8;
        if interval != 0 && self.ch[4].ev1 & 0x40 != 0 && self.ch[4].enabled {
            if self.sweep_counter == 0 {
                self.sweep_counter = interval * if self.swp & 0x80 != 0 { 8 } else { 1 };
                let ch = &mut self.ch[4];
                if ch.ev1 & 0x10 != 0 {
                    ch.eff_freq = (ch.freq as i32 + self.modt[self.mod_pos as usize] as i32) as u16 & 0x7FF;
                    if self.mod_pos < 31 { self.mod_pos += 1; } else if ch.ev1 & 0x20 != 0 { self.mod_pos = 0; }
                } else {
                    let delta = ch.eff_freq >> (self.swp & 7);
                    if self.swp & 8 != 0 { let f = ch.eff_freq as u32 + delta as u32; if f > 0x7FF { ch.enabled = false; } else { ch.eff_freq = f as u16; } }
                    else { ch.eff_freq = ch.eff_freq.saturating_sub(delta); }
                }
            }
            self.sweep_counter -= 1;
        }
        self.interval_div -= 1;
        if self.interval_div == 0 {
            self.interval_div = 4;
            for ch in self.ch.iter_mut() {
                if ch.enabled && ch.int & 0x20 != 0 {
                    ch.interval_counter -= 1;
                    if ch.interval_counter == 0 { ch.enabled = false; }
                }
            }
            self.env_div -= 1;
            if self.env_div == 0 {
                self.env_div = 4;
                for ch in self.ch.iter_mut() {
                    if ch.ev1 & 1 == 0 { continue; }
                    ch.env_counter -= 1;
                    if ch.env_counter == 0 {
                        ch.env_counter = (ch.ev0 & 7) + 1;
                        if ch.ev0 & 8 != 0 { if ch.env < 15 { ch.env += 1; } else if ch.ev1 & 2 != 0 { ch.env = 0; } }
                        else if ch.env > 0 { ch.env -= 1; } else if ch.ev1 & 2 != 0 { ch.env = 15; }
                    }
                }
            }
        }
    }
    fn clocks(&mut self, n: u32) {
        // the slow clocks
        let mut left = n;
        while left > 0 {
            let take = left.min(self.effects_div);
            self.effects_div -= take; left -= take;
            if self.effects_div == 0 { self.effects_div = 4800; self.effects_tick(); }
        }
        // the noise latch
        let mut left = n;
        while left > 0 {
            let take = left.min(self.noise_div);
            self.noise_div -= take; left -= take;
            if self.noise_div == 0 { self.noise_div = 120; self.noise_latch = if self.lfsr & 1 != 0 { 63 } else { 0 }; }
        }
        // the channels' own counters
        for c in 0..6 {
            if !self.ch[c].enabled { continue; }
            let step = (2048 - self.ch[c].eff_freq as i32) * if c == 5 { 10 } else { 1 };
            let ch = &mut self.ch[c];
            ch.counter -= n as i32;
            while ch.counter <= 0 {
                ch.counter += step.max(1);
                if c == 5 {
                    let t = TAPS[((ch.ev1 >> 4) & 7) as usize];
                    let fb = (1 ^ (self.lfsr as u32 >> 7) ^ (self.lfsr as u32 >> t)) & 1;
                    self.lfsr = (((self.lfsr as u32) << 1) | fb) as u16 & 0x7FFF;
                } else {
                    ch.pos = (ch.pos + 1) & 31;
                }
            }
        }
    }
    /// `n` stereo samples appended to `out`.
    pub fn mix(&mut self, n: usize, out: &mut Vec<f32>) {
        for _ in 0..n {
            self.acc += CLOCK;
            let clocks = self.acc / RATE;
            self.acc %= RATE;
            self.clocks(clocks);
            let (mut l, mut r) = (0i32, 0i32);
            for c in 0..6 {
                let ch = &self.ch[c];
                if !ch.enabled { continue; }
                let wd = if c == 5 { self.noise_latch as i32 } else if ch.ram > 4 { 0 } else { self.wave[ch.ram as usize * 32 + ch.pos as usize] as i32 };
                let lv = |vol: u8| { let x = ch.env as i32 * vol as i32; if x == 0 { 0 } else { (x >> 3) + 1 } };
                l += wd * lv(ch.lrv >> 4);
                r += wd * lv(ch.lrv & 0xF);
            }
            out.push(l as f32 / 11000.0 * 0.6); out.push(r as f32 / 11000.0 * 0.6);
        }
    }
}
