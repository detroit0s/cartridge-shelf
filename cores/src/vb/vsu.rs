//! VSU, the Virtual Boy's sound unit: five channels playing 32-step waveforms from wave RAM
//! (the fifth can sweep or modulate its pitch) and a noise channel. Output at 48 kHz.

use crate::SAMPLE_RATE;

const CLOCK: f64 = 5_000_000.0;

#[derive(Clone, Copy, Default)]
struct Ch {
    on: bool,
    auto_stop: bool,
    interval: u32,
    stop_clk: f64,
    lvol: u32,
    rvol: u32,
    freq: u32,
    env: u32,
    env_init: u32,
    env_up: bool,
    env_step: u32,
    env_on: bool,
    env_repeat: bool,
    env_clk: f64,
    wave: usize,
    pos: f64,
    // channel 5: sweep / modulation
    sm_on: bool,
    sm_repeat: bool,
    sm_mod: bool,
    sm_clk_sel: bool,
    sm_interval: u32,
    sm_down: bool,
    sm_shift: u32,
    sm_clk: f64,
    mod_pos: usize,
    // channel 6: noise
    tap: u32,
    lfsr: u32,
}

pub struct Vsu {
    wave: [[u8; 32]; 5],
    modt: [i8; 32],
    ch: [Ch; 6],
    pub out: Vec<f32>,
    step: f64,
}

impl Vsu {
    pub fn new() -> Self {
        let mut ch = [Ch::default(); 6];
        for c in ch.iter_mut() { c.lfsr = 0x7FFF; }
        Vsu { wave: [[0; 32]; 5], modt: [0; 32], ch, out: Vec::new(), step: CLOCK / SAMPLE_RATE as f64 }
    }

    pub fn write(&mut self, a: u32, v: u8) {
        let a = a & 0x7FF;
        if a < 0x280 {
            let t = (a >> 7) as usize;
            if t < 5 { self.wave[t][((a >> 2) & 31) as usize] = v & 0x3F; }
            return;
        }
        if a < 0x300 {
            self.modt[((a >> 2) & 31) as usize] = v as i8;
            return;
        }
        if a >= 0x580 && a < 0x584 {
            if v & 1 != 0 { for c in self.ch.iter_mut() { c.on = false; } }
            return;
        }
        if !(0x400..0x580).contains(&a) { return; }
        let n = ((a - 0x400) >> 6) as usize;
        let reg = (a >> 2) & 15;
        let c = &mut self.ch[n];
        match reg {
            0 => {
                c.on = v & 0x80 != 0;
                c.auto_stop = v & 0x20 != 0;
                c.interval = (v & 0x1F) as u32;
                c.stop_clk = 0.0;
                if c.on {
                    c.pos = 0.0;
                    c.env = c.env_init;
                    c.env_clk = 0.0;
                    c.sm_clk = 0.0;
                    c.mod_pos = 0;
                    if n == 5 { c.lfsr = 0x7FFF; }
                }
            }
            1 => { c.lvol = (v >> 4) as u32; c.rvol = (v & 15) as u32; }
            2 => c.freq = (c.freq & 0x700) | v as u32,
            3 => c.freq = (c.freq & 0xFF) | ((v as u32 & 7) << 8),
            4 => {
                c.env_init = (v >> 4) as u32;
                c.env = c.env_init;
                c.env_up = v & 8 != 0;
                c.env_step = (v & 7) as u32;
            }
            5 => {
                c.env_on = v & 1 != 0;
                c.env_repeat = v & 2 != 0;
                if n == 4 { c.sm_on = v & 0x40 != 0; c.sm_repeat = v & 0x20 != 0; c.sm_mod = v & 0x10 != 0; }
                if n == 5 { c.tap = ((v >> 4) & 7) as u32; }
            }
            6 => if n < 5 { c.wave = (v & 7) as usize },
            7 => if n == 4 {
                c.sm_clk_sel = v & 0x80 != 0;
                c.sm_interval = ((v >> 4) & 7) as u32;
                c.sm_down = v & 8 != 0;
                c.sm_shift = (v & 7) as u32;
            },
            _ => {}
        }
    }

    /// Produce output for `cycles` CPU clocks (20 MHz).
    pub fn run(&mut self, cpu_cycles: u32, acc: &mut f64) {
        *acc += cpu_cycles as f64 * SAMPLE_RATE as f64 / 20_000_000.0;
        while *acc >= 1.0 {
            *acc -= 1.0;
            self.sample();
        }
    }

    fn sample(&mut self) {
        let dt = self.step; // 5 MHz clocks per output sample
        let (mut l, mut r) = (0.0f32, 0.0f32);
        const TAPS: [u32; 8] = [14, 10, 13, 4, 8, 6, 9, 11];
        for n in 0..6 {
            let wave_set = if n < 5 { self.wave[self.ch[n].wave.min(4)] } else { [0; 32] };
            let modt = self.modt;
            let c = &mut self.ch[n];
            if !c.on { continue; }
            // auto stop: (interval + 1) x 3.84 ms
            if c.auto_stop {
                c.stop_clk += dt;
                if c.stop_clk >= (c.interval as f64 + 1.0) * 19200.0 { c.on = false; continue; }
            }
            // envelope: a step every (step + 1) x 15.36 ms
            if c.env_on {
                c.env_clk += dt;
                let period = (c.env_step as f64 + 1.0) * 76800.0;
                while c.env_clk >= period {
                    c.env_clk -= period;
                    if c.env_up { if c.env < 15 { c.env += 1 } else if c.env_repeat { c.env = c.env_init } }
                    else if c.env > 0 { c.env -= 1 } else if c.env_repeat { c.env = c.env_init }
                }
            }
            // channel 5: sweep / modulation every interval x (0.96 or 7.68 ms)
            if n == 4 && c.sm_on && c.sm_interval > 0 {
                c.sm_clk += dt;
                let period = c.sm_interval as f64 * if c.sm_clk_sel { 38400.0 } else { 4800.0 };
                while c.sm_clk >= period {
                    c.sm_clk -= period;
                    if c.sm_mod {
                        let m = modt[c.mod_pos] as i32;
                        c.freq = ((c.freq as i32 + m).clamp(0, 2047)) as u32;
                        c.mod_pos += 1;
                        if c.mod_pos >= 32 { c.mod_pos = if c.sm_repeat { 0 } else { 31 }; }
                    } else {
                        let d = c.freq >> c.sm_shift;
                        let f = if c.sm_down { c.freq as i32 - d as i32 } else { (c.freq + d) as i32 };
                        if f > 2047 { c.on = false; continue; }
                        c.freq = f.max(0) as u32;
                    }
                }
            }
            let period = (2048 - c.freq.min(2047)) as f64;
            let v: f32;
            if n < 5 {
                // one waveform step every period clocks (wave pitch = 5 MHz / (period x 32))
                c.pos += dt / period;
                c.pos %= 32.0;
                v = wave_set[c.pos as usize] as f32 / 63.0 - 0.5;
            } else {
                c.pos += dt / (period * 10.0);
                while c.pos >= 1.0 {
                    c.pos -= 1.0;
                    let bit = ((c.lfsr >> 7) ^ (c.lfsr >> TAPS[c.tap as usize])) & 1;
                    c.lfsr = ((c.lfsr << 1) | bit) & 0x7FFF;
                }
                v = if c.lfsr & 1 != 0 { 0.5 } else { -0.5 };
            }
            let e = c.env as f32 / 15.0;
            l += v * e * c.lvol as f32 / 15.0;
            r += v * e * c.rvol as f32 / 15.0;
        }
        self.out.push(l * 0.3);
        self.out.push(r * 0.3);
    }
}
