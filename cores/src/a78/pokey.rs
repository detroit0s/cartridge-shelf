//! The POKEY some 7800 cartridges carry for sound: four channels with divide-by-N counters off a
//! 64 kHz, 15 kHz or 1.79 MHz clock, 16-bit pairs, pure tones and the 4, 5, 9 and 17-bit
//! polynomial noises, 4-bit volumes. Mixed at 31.4 kHz like the TIA.

use crate::prelude::*;

const CLOCK: u32 = 1_787_520;

crate::snap_struct!(Pokey { audf, audc, audctl, skctl, counter, out, p4, p5, p9, p17, acc });
pub struct Pokey {
    audf: [u8; 4], audc: [u8; 4], audctl: u8, skctl: u8,
    counter: [i32; 4],
    out: [bool; 4],
    p4: u8, p5: u8, p9: u16, p17: u32,
    acc: u32,
}

impl Pokey {
    pub fn new() -> Pokey { Pokey { audf: [0; 4], audc: [0; 4], audctl: 0, skctl: 3, counter: [1; 4], out: [false; 4], p4: 1, p5: 1, p9: 1, p17: 1, acc: 0 } }
    pub fn write(&mut self, reg: u8, v: u8) {
        match reg & 0xF {
            0 | 2 | 4 | 6 => self.audf[(reg >> 1) as usize & 3] = v,
            1 | 3 | 5 | 7 => self.audc[(reg >> 1) as usize & 3] = v,
            8 => self.audctl = v,
            9 => { self.skctl = v; if v & 3 == 0 { self.p4 = 1; self.p5 = 1; self.p9 = 1; self.p17 = 1; } }
            _ => {}
        }
    }
    pub fn read(&self, reg: u8) -> u8 { match reg & 0xF { 0xA => (self.p17 ^ self.p9 as u32) as u8, 0xF => 0xFF, _ => 0xFF } }
    fn period(&self, ch: usize) -> i32 {
        let base = if self.audctl & 1 != 0 { 114 } else { 28 };
        let joined_hi = (ch == 1 && self.audctl & 0x10 != 0) || (ch == 3 && self.audctl & 0x08 != 0);
        let fast = (ch == 0 && self.audctl & 0x40 != 0) || (ch == 2 && self.audctl & 0x20 != 0);
        if joined_hi {
            let n = (self.audf[ch] as i32) << 8 | self.audf[ch - 1] as i32;
            let lo_fast = (ch == 1 && self.audctl & 0x40 != 0) || (ch == 3 && self.audctl & 0x20 != 0);
            if lo_fast { n + 7 } else { (n + 1) * base }
        } else if fast { self.audf[ch] as i32 + 4 } else { (self.audf[ch] as i32 + 1) * base }
    }
    fn step_polys(&mut self, n: u32) {
        for _ in 0..n.min(64) {
            self.p4 = ((self.p4 << 1) | (((self.p4 >> 3) ^ (self.p4 >> 2)) & 1)) & 0xF; if self.p4 == 0 { self.p4 = 1; }
            self.p5 = ((self.p5 << 1) | (((self.p5 >> 4) ^ (self.p5 >> 2)) & 1)) & 0x1F; if self.p5 == 0 { self.p5 = 1; }
            self.p9 = ((self.p9 << 1) | (((self.p9 >> 8) ^ (self.p9 >> 3)) & 1)) & 0x1FF; if self.p9 == 0 { self.p9 = 1; }
            self.p17 = ((self.p17 << 1) | (((self.p17 >> 16) ^ (self.p17 >> 11)) & 1)) & 0x1FFFF; if self.p17 == 0 { self.p17 = 1; }
        }
    }
    /// `clocks` cycles of the 1.79 MHz clock.
    fn run(&mut self, clocks: u32) {
        if self.skctl & 3 == 0 { return; }
        for ch in 0..4 {
            let joined_lo = (ch == 0 && self.audctl & 0x10 != 0) || (ch == 2 && self.audctl & 0x08 != 0);
            let c = self.audc[ch];
            if c & 0x10 != 0 || c & 0xF == 0 { continue; }
            let period = self.period(ch).max(1);
            self.counter[ch] -= clocks as i32;
            while self.counter[ch] <= 0 {
                self.counter[ch] += period;
                self.step_polys(1);
                if joined_lo { continue; }
                if c & 0x80 == 0 && self.p5 & 1 == 0 { continue; }
                self.out[ch] = if c & 0x20 != 0 { !self.out[ch] } else if c & 0x40 != 0 { self.p4 & 1 != 0 } else if self.audctl & 0x80 != 0 { self.p9 & 1 != 0 } else { self.p17 & 1 != 0 };
            }
        }
    }
    /// One output sample at 31.4 kHz: the four volumes summed (0-60).
    pub fn sample(&mut self) -> u8 {
        self.acc += CLOCK;
        let clocks = self.acc / 31_440;
        self.acc %= 31_440;
        self.run(clocks);
        let mut s = 0u8;
        for ch in 0..4 {
            let c = self.audc[ch];
            let vol = c & 0xF;
            if c & 0x10 != 0 || self.out[ch] { s += vol; }
        }
        s
    }
}
