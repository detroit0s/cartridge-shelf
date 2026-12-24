//! The HuC6280's sound: six wavetable channels (32 steps of 5 bits each), the last two with a
//! noise mode, a direct (DDA) mode that plays written samples, a 5-bit volume per channel, a
//! left / right balance per channel and a global one, all in 1.5 dB steps. Clocked at 3.58 MHz;
//! samples come out at 48 kHz. The LFO (channel 1 modulating channel 0) is not applied.

use crate::prelude::*;

const CLOCK: u32 = 3_579_545;
const RATE: u32 = crate::SAMPLE_RATE;

crate::snap_struct!(Chan { freq, ctl, bal, wave, widx, dda, acc, noise_ctl, noise_acc, lfsr });
#[derive(Clone, Default)]
pub struct Chan {
    freq: u16,
    ctl: u8,
    bal: u8,
    wave: [u8; 32],
    widx: u8,
    dda: u8,
    acc: u32,
    noise_ctl: u8,
    noise_acc: u32,
    lfsr: u32,
}

crate::snap_struct!(Psg { ch, sel, main_bal, lfo_freq, lfo_ctl });
pub struct Psg {
    ch: Vec<Chan>,
    sel: u8,
    main_bal: u8,
    lfo_freq: u8,
    lfo_ctl: u8,
}

/// Amplitude for an attenuation in 1.5 dB steps (0 = full), 0 after about 45 dB.
fn amp(steps: u32) -> f32 {
    const T: [f32; 32] = [
        1.0, 0.841, 0.708, 0.596, 0.501, 0.422, 0.355, 0.299, 0.251, 0.211, 0.178, 0.150, 0.126, 0.106, 0.089, 0.075,
        0.063, 0.053, 0.045, 0.038, 0.032, 0.027, 0.022, 0.019, 0.016, 0.013, 0.011, 0.009, 0.008, 0.007, 0.006, 0.0,
    ];
    if steps >= 31 { 0.0 } else { T[steps as usize] }
}

impl Psg {
    pub fn new() -> Psg { Psg { ch: (0..6).map(|_| Chan { lfsr: 1, ..Default::default() }).collect(), sel: 0, main_bal: 0xFF, lfo_freq: 0, lfo_ctl: 0 } }

    pub fn write(&mut self, port: u8, v: u8) {
        match port & 0xF {
            0 => self.sel = v & 7,
            1 => self.main_bal = v,
            8 => self.lfo_freq = v,
            9 => self.lfo_ctl = v,
            p => {
                let i = self.sel as usize;
                if i >= 6 { return; }
                let c = &mut self.ch[i];
                match p {
                    2 => c.freq = (c.freq & 0xF00) | v as u16,
                    3 => c.freq = (c.freq & 0x0FF) | ((v & 0xF) as u16) << 8,
                    4 => {
                        // turning the channel off resets the wave index; DDA mode plays writes directly
                        if c.ctl & 0x80 != 0 && v & 0x80 == 0 { c.widx = 0; }
                        if c.ctl & 0x40 == 0 && v & 0x40 != 0 { c.widx = 0; }
                        c.ctl = v;
                    }
                    5 => c.bal = v,
                    6 => {
                        if c.ctl & 0x40 != 0 { c.dda = v & 0x1F; }
                        else if c.ctl & 0x80 == 0 { c.wave[c.widx as usize] = v & 0x1F; c.widx = (c.widx + 1) & 31; }
                    }
                    7 => if i >= 4 { c.noise_ctl = v; },
                    _ => {}
                }
            }
        }
    }

    /// `n` stereo samples at 48 kHz appended to `out`.
    pub fn mix(&mut self, n: usize, out: &mut Vec<f32>) {
        let main_l = (0xF - (self.main_bal >> 4)) as u32 * 2;
        let main_r = (0xF - (self.main_bal & 0xF)) as u32 * 2;
        for _ in 0..n {
            let (mut l, mut r) = (0.0f32, 0.0f32);
            for (i, c) in self.ch.iter_mut().enumerate() {
                if c.ctl & 0x80 == 0 { continue; }
                let sample: i32 = if c.ctl & 0x40 != 0 {
                    c.dda as i32 - 16
                } else if i >= 4 && c.noise_ctl & 0x80 != 0 {
                    let period = (((c.noise_ctl & 0x1F) ^ 0x1F) as u32).max(1) << 6;
                    c.noise_acc += CLOCK;
                    let steps = c.noise_acc / (period * RATE);
                    c.noise_acc %= period * RATE;
                    for _ in 0..steps.min(64) {
                        let bit = (c.lfsr ^ (c.lfsr >> 1) ^ (c.lfsr >> 11) ^ (c.lfsr >> 16)) & 1;   // 17-bit, feeds back on the way out
                        c.lfsr = (c.lfsr >> 1) | bit << 16;
                    }
                    if c.lfsr & 1 != 0 { 15 } else { -16 }
                } else {
                    let f = if c.freq == 0 { 4096 } else { c.freq as u32 };
                    c.acc += CLOCK;
                    let steps = c.acc / (f * RATE);
                    c.acc %= f * RATE;
                    c.widx = ((c.widx as u32 + steps) & 31) as u8;
                    c.wave[c.widx as usize] as i32 - 16
                };
                let vol = (0x1F - (c.ctl & 0x1F)) as u32;
                let al = amp(vol + (0xF - (c.bal >> 4)) as u32 * 2 + main_l);
                let ar = amp(vol + (0xF - (c.bal & 0xF)) as u32 * 2 + main_r);
                let s = sample as f32 / 16.0 * 0.16;
                l += s * al; r += s * ar;
            }
            out.push(l); out.push(r);
        }
    }
}
