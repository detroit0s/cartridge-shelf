//! The WonderSwan's sound: four channels playing 32-step waves of 4 bits from RAM, each with a
//! left and a right volume; channel 2 can play 8-bit samples straight (voice), channel 3 can sweep
//! its period, channel 4 can be noise from a 15-bit shift register with eight tap choices. Clocked
//! at 3.072 MHz, which is exactly 64 clocks per 48 kHz sample.

use crate::prelude::*;

const CLOCKS_PER_SAMPLE: u32 = 64;

crate::snap_struct!(Snd { period, volume, sweep_value, sweep_step, sweep_counter, sweep_div, noise_ctl, wave_base, control, output, lfsr, voice_vol, acc, pos, hv_ctl, hv_chan, hv_sample });
pub struct Snd {
    period: [u16; 4],
    volume: [u8; 4],
    sweep_value: u8,
    sweep_step: u8,
    sweep_counter: i16,
    sweep_div: u32,
    noise_ctl: u8,
    wave_base: u8,
    control: u8,
    output: u8,
    lfsr: u16,
    voice_vol: u8,
    acc: [u32; 4],
    pos: [u8; 4],
    hv_ctl: u8,
    hv_chan: u8,
    hv_sample: u8,
}

const TAPS: [u32; 8] = [14, 10, 13, 4, 8, 6, 9, 11];

impl Snd {
    pub fn new() -> Snd { Snd { period: [0; 4], volume: [0; 4], sweep_value: 0, sweep_step: 0, sweep_counter: 0, sweep_div: 8192, noise_ctl: 0, wave_base: 0, control: 0, output: 0, lfsr: 0, voice_vol: 0, acc: [0; 4], pos: [0; 4], hv_ctl: 0, hv_chan: 0, hv_sample: 0 } }
    pub fn read(&self, port: u8) -> u8 {
        match port {
            0x80 | 0x82 | 0x84 | 0x86 => self.period[((port - 0x80) / 2) as usize] as u8,
            0x81 | 0x83 | 0x85 | 0x87 => (self.period[((port - 0x80) / 2) as usize] >> 8) as u8,
            0x88..=0x8B => self.volume[(port - 0x88) as usize],
            0x8C => self.sweep_value, 0x8D => self.sweep_step, 0x8E => self.noise_ctl, 0x8F => self.wave_base,
            0x90 => self.control, 0x91 => self.output | 0x80,
            0x92 => self.lfsr as u8, 0x93 => (self.lfsr >> 8) as u8,
            0x94 => self.voice_vol,
            0x6A => self.hv_ctl, 0x6B => self.hv_chan,
            _ => 0,
        }
    }
    pub fn write(&mut self, port: u8, v: u8) {
        match port {
            0x80 | 0x82 | 0x84 | 0x86 => { let c = ((port - 0x80) / 2) as usize; self.period[c] = (self.period[c] & 0x700) | v as u16; }
            0x81 | 0x83 | 0x85 | 0x87 => { let c = ((port - 0x80) / 2) as usize; self.period[c] = (self.period[c] & 0xFF) | ((v & 7) as u16) << 8; }
            0x88..=0x8B => self.volume[(port - 0x88) as usize] = v,
            0x8C => self.sweep_value = v,
            0x8D => { self.sweep_step = v; self.sweep_counter = v as i16 + 1; self.sweep_div = 8192; }
            0x8E => { if v & 8 != 0 { self.lfsr = 0; } self.noise_ctl = v & 0x17; }
            0x8F => self.wave_base = v,
            0x90 => { for c in 0..4 { if self.control & 1 << c == 0 && v & 1 << c != 0 { self.acc[c] = 0; self.pos[c] = 0x1F; } } self.control = v; }
            0x91 => self.output = v & 0x0F,
            0x92 => self.lfsr = (self.lfsr & 0x7F00) | v as u16,
            0x93 => self.lfsr = (self.lfsr & 0xFF) | ((v & 0x7F) as u16) << 8,
            0x94 => self.voice_vol = v & 0xF,
            0x95 => self.hv_sample = v,
            0x6A => self.hv_ctl = v,
            0x6B => self.hv_chan = v & 0x6F,
            _ => {}
        }
    }
    /// `n` stereo samples appended to `out`; waves are read from `ram`.
    pub fn mix(&mut self, n: usize, ram: &[u8], out: &mut Vec<f32>) {
        for _ in 0..n {
            let (mut l, mut r) = (0i32, 0i32);
            // sweep on channel 3
            if self.control & 0x44 == 0x44 && self.sweep_value != 0 {
                let mut left = CLOCKS_PER_SAMPLE;
                while left > 0 {
                    let take = left.min(self.sweep_div);
                    self.sweep_div -= take; left -= take;
                    if self.sweep_div == 0 {
                        self.sweep_div = 8192;
                        self.sweep_counter -= 1;
                        if self.sweep_counter <= 0 { self.sweep_counter = self.sweep_step as i16 + 1; self.period[2] = (self.period[2] as i32 + self.sweep_value as i8 as i32) as u16 & 0x7FF; }
                    }
                }
            }
            for c in 0..4 {
                if self.control & 1 << c == 0 { continue; }
                let vol = self.volume[c];
                let (sl, sr): (i32, i32);
                if c == 1 && self.control & 0x20 != 0 {
                    let s = vol as i32;
                    let vv = self.voice_vol;
                    sl = if vv & 4 != 0 { s } else if vv & 8 != 0 { s >> 1 } else { 0 };
                    sr = if vv & 1 != 0 { s } else if vv & 2 != 0 { s >> 1 } else { 0 };
                } else {
                    let step = 2048 - self.period[c] as u32;
                    let noise = c == 3 && self.control & 0x80 != 0 && self.noise_ctl & 0x10 != 0;
                    self.acc[c] += CLOCKS_PER_SAMPLE;
                    let s: i32 = if noise {
                        while self.acc[c] >= step {
                            self.acc[c] -= step;
                            let t = TAPS[(self.noise_ctl & 7) as usize];
                            let fb = (1 ^ (self.lfsr as u32 >> 7) ^ (self.lfsr as u32 >> t)) & 1;
                            self.lfsr = (((self.lfsr as u32) << 1) | fb) as u16 & 0x7FFF;
                        }
                        if self.lfsr & 1 != 0 { 15 } else { 0 }
                    } else {
                        if step > 4 { while self.acc[c] >= step { self.acc[c] -= step; self.pos[c] = (self.pos[c] + 1) & 31; } } else { self.acc[c] = 0; }
                        let p = self.pos[c] as usize;
                        let b = ram[(((self.wave_base as usize) << 6) + (p >> 1) + (c << 4)) & 0xFFFF];
                        (if p & 1 != 0 { b >> 4 } else { b & 0xF }) as i32
                    };
                    sl = s * (vol >> 4) as i32;
                    sr = s * (vol & 0xF) as i32;
                }
                l += sl; r += sr;
            }
            if self.hv_ctl & 0x80 != 0 {
                let shift = 8 - (self.hv_ctl & 3) as i32;
                let s = match self.hv_ctl & 0x0C { 0x00 => (self.hv_sample as i32) << shift, 0x04 => (self.hv_sample as i32 - 256) << shift, 0x08 => (self.hv_sample as i8 as i32) << shift, _ => (self.hv_sample as i32) << 8 } >> 5;
                if self.hv_chan & 0x40 != 0 { l += s; }
                if self.hv_chan & 0x20 != 0 { r += s; }
            }
            out.push(l as f32 / 1024.0 * 0.5); out.push(r as f32 / 1024.0 * 0.5);
        }
    }
}
