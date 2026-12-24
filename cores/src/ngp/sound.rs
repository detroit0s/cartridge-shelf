//! The T6W28: two SN76489-style halves sharing their tone periods, one for each stereo side, each
//! with its own volumes; three tones and a noise channel whose rate is fixed or taken from the right
//! half's third register. Clocked at 3.072 MHz (the Z80 clock); plus the two 8-bit DACs the games
//! use for speech. Samples come out at 48 kHz.

use crate::prelude::*;

const CLOCK: u32 = 3_072_000;
const RATE: u32 = crate::SAMPLE_RATE;
const VOLUME: [f32; 16] = [64.0, 50.0, 39.0, 31.0, 24.0, 19.0, 15.0, 12.0, 9.0, 7.0, 5.0, 4.0, 3.0, 2.0, 1.0, 0.0];

crate::snap_struct!(T6w28 { period, noise_extra, vol_l, vol_r, latch_l, latch_r, counter, phase, noise_sel, noise_tap, lfsr, noise_counter, acc, dac_l, dac_r, enabled });
pub struct T6w28 {
    period: [u16; 3],
    noise_extra: u16,
    vol_l: [u8; 4],
    vol_r: [u8; 4],
    latch_l: u8,
    latch_r: u8,
    counter: [i32; 3],
    phase: [bool; 3],
    noise_sel: u8,
    noise_tap: u8,
    lfsr: u16,
    noise_counter: i32,
    acc: u32,
    pub dac_l: u8,
    pub dac_r: u8,
    pub enabled: bool,
}

impl T6w28 {
    pub fn new() -> T6w28 {
        T6w28 { period: [0; 3], noise_extra: 0, vol_l: [15; 4], vol_r: [15; 4], latch_l: 0, latch_r: 0, counter: [0; 3], phase: [false; 3], noise_sel: 0, noise_tap: 13, lfsr: 0x4000, noise_counter: 0, acc: 0, dac_l: 0x80, dac_r: 0x80, enabled: true }
    }
    pub fn write_left(&mut self, v: u8) {
        if v & 0x80 != 0 { self.latch_l = v; }
        let latch = self.latch_l;
        let i = ((latch >> 5) & 3) as usize;
        if latch & 0x10 != 0 { self.vol_l[i] = v & 0xF; return; }
        if i < 3 {
            if v & 0x80 != 0 { self.period[i] = (self.period[i] & 0x3F0) | (v & 0xF) as u16; } else { self.period[i] = (self.period[i] & 0xF) | ((v & 0x3F) as u16) << 4; }
        }
    }
    pub fn write_right(&mut self, v: u8) {
        if v & 0x80 != 0 { self.latch_r = v; }
        let latch = self.latch_r;
        let i = ((latch >> 5) & 3) as usize;
        if latch & 0x10 != 0 { self.vol_r[i] = v & 0xF; return; }
        match i {
            2 => { if v & 0x80 != 0 { self.noise_extra = (self.noise_extra & 0x3F0) | (v & 0xF) as u16; } else { self.noise_extra = (self.noise_extra & 0xF) | ((v & 0x3F) as u16) << 4; } }
            3 => { self.noise_sel = v & 3; self.noise_tap = if v & 4 != 0 { 13 } else { 16 }; self.lfsr = 0x4000; }
            _ => {}
        }
    }
    /// One chip clock / 16: the tones' counters.
    fn tick(&mut self) {
        for i in 0..3 {
            let p = self.period[i] as i32;
            if p <= 8 { self.phase[i] = true; continue; }   // 16 kHz and above: treated as a constant level
            self.counter[i] -= 1;
            if self.counter[i] <= 0 { self.counter[i] = p; self.phase[i] = !self.phase[i]; }
        }
        let np = match self.noise_sel { 0 => 0x10, 1 => 0x20, 2 => 0x40, _ => self.noise_extra.max(1) as i32 } * 2;
        self.noise_counter -= 1;
        if self.noise_counter <= 0 {
            self.noise_counter = np;
            let s = self.lfsr as u32;
            let fb = if self.noise_tap == 13 { (s ^ (s >> 1)) & 1 } else { s & 1 };
            self.lfsr = ((s >> 1) | fb << 14) as u16;
        }
    }
    /// `n` stereo samples appended to `out`.
    pub fn mix(&mut self, n: usize, out: &mut Vec<f32>) {
        for _ in 0..n {
            self.acc += CLOCK / 16;
            while self.acc >= RATE { self.acc -= RATE; self.tick(); }
            let (mut l, mut r) = (0.0f32, 0.0f32);
            if self.enabled {
                for i in 0..4 {
                    let on = if i == 3 { self.lfsr & 1 != 0 } else { self.phase[i] };
                    let s = if on { 1.0 } else { -1.0 } / 64.0 * 0.12;
                    l += s * VOLUME[self.vol_l[i] as usize];
                    r += s * VOLUME[self.vol_r[i] as usize];
                }
            }
            l += (self.dac_l as f32 - 128.0) / 128.0 * 0.25;
            r += (self.dac_r as f32 - 128.0) / 128.0 * 0.25;
            out.push(l); out.push(r);
        }
    }
}
