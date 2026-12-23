//! The SN76489 sound chip: three square tones, one noise channel, 4-bit attenuation each, clocked
//! at the CPU clock / 16 (223,721 Hz NTSC). Samples come out at 48 kHz; the Game Gear pans the four
//! channels left / right from its stereo port.

use crate::prelude::*;

const CLOCK: u32 = 3_579_545 / 16;
const RATE: u32 = crate::SAMPLE_RATE;

crate::snap_struct!(Psg { tone, vol, counter, output, noise_ctl, lfsr, latch, acc, pan });
pub struct Psg {
    tone: [u16; 4],      // periods (tone 0-2), noise control reuses [3] through noise_ctl
    vol: [u8; 4],        // attenuation 0 (loud) .. 15 (off)
    counter: [i32; 4],
    output: [bool; 4],
    noise_ctl: u8,
    lfsr: u16,
    latch: u8,
    acc: u32,
    pub pan: u8,         // Game Gear: bits 0-3 right, 4-7 left
}

const VOLUME: [f32; 16] = [1.0, 0.794, 0.631, 0.501, 0.398, 0.316, 0.251, 0.2, 0.158, 0.126, 0.1, 0.079, 0.063, 0.05, 0.04, 0.0];

impl Psg {
    pub fn new() -> Psg { Psg { tone: [0; 4], vol: [15; 4], counter: [0; 4], output: [false; 4], noise_ctl: 0, lfsr: 0x8000, latch: 0, acc: 0, pan: 0xFF } }

    pub fn write(&mut self, v: u8) {
        if v & 0x80 != 0 {
            self.latch = v;
            let ch = ((v >> 5) & 3) as usize;
            if v & 0x10 != 0 { self.vol[ch] = v & 0xF; }
            else if ch == 3 { self.noise_ctl = v & 7; self.lfsr = 0x8000; }
            else { self.tone[ch] = (self.tone[ch] & 0x3F0) | (v & 0xF) as u16; }
        } else {
            let ch = ((self.latch >> 5) & 3) as usize;
            if self.latch & 0x10 != 0 { self.vol[ch] = v & 0xF; }
            else if ch == 3 { self.noise_ctl = v & 7; self.lfsr = 0x8000; }
            else { self.tone[ch] = (self.tone[ch] & 0xF) | ((v & 0x3F) as u16) << 4; }
        }
    }

    fn tick(&mut self) {
        for ch in 0..3 {
            self.counter[ch] -= 1;
            if self.counter[ch] <= 0 {
                let p = self.tone[ch] as i32;
                self.counter[ch] = if p == 0 { 1 } else { p };
                if p <= 1 { self.output[ch] = true; } else { self.output[ch] = !self.output[ch]; }
            }
        }
        // noise: its own rate, or tone 2's
        self.counter[3] -= 1;
        if self.counter[3] <= 0 {
            self.counter[3] = match self.noise_ctl & 3 { 0 => 0x10, 1 => 0x20, 2 => 0x40, _ => (self.tone[2] as i32).max(1) };
            self.output[3] = !self.output[3];
            if self.output[3] {
                let fb = if self.noise_ctl & 4 != 0 { ((self.lfsr & 1) ^ ((self.lfsr >> 3) & 1)) & 1 } else { self.lfsr & 1 };
                self.lfsr = (self.lfsr >> 1) | fb << 15;
            }
        }
    }

    /// `n` samples at 48 kHz, stereo, appended to `out`.
    pub fn mix(&mut self, n: usize, out: &mut Vec<f32>, gg: bool) {
        for _ in 0..n {
            self.acc += CLOCK;
            while self.acc >= RATE { self.acc -= RATE; self.tick(); }
            let (mut l, mut r) = (0.0f32, 0.0f32);
            for ch in 0..4 {
                let on = if ch == 3 { self.lfsr & 1 != 0 } else { self.output[ch] };
                let s = if on { VOLUME[self.vol[ch] as usize] } else { -VOLUME[self.vol[ch] as usize] } * 0.18;
                if !gg || self.pan & (0x10 << ch) != 0 { l += s; }
                if !gg || self.pan & (1 << ch) != 0 { r += s; }
            }
            out.push(l); out.push(r);
        }
    }
}
