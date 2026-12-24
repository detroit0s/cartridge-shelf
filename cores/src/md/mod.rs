//! Sega Mega Drive / Genesis: a 68000 at 7.67 MHz, a Z80 at 3.58 MHz for the sound program with
//! its 8 KB and its window into the 68k's space, the VDP, the YM2612 and the SN76489, the two
//! controller ports with 3- and 6-button pads, 64 KB of work RAM, cartridges to 4 MB with the
//! header's save RAM and the 512 KB bank mapper of the largest ones. No TMSS ROM: the game starts
//! from its own vectors. 262 lines of 3420 master clocks (NTSC).
//!
//! RetroAchievements layout (`peek`): $0000-$FFFF the work RAM, $10000+ the save RAM (console id 1).

pub mod m68k;
pub mod vdp;
pub mod ym2612;

use crate::prelude::*;
use crate::sms::psg::Psg;
use crate::sms::z80::{self, Z80};
use crate::{btn, Core, SAMPLE_RATE};
use m68k::{Bus as _, M68k};
use vdp::{Dma, Vdp};
use ym2612::Ym2612;

const MASTER: u32 = 53_693_175;
const M68K_LINE: u32 = vdp::LINE_CYCLES / 7;
const Z80_LINE: u32 = vdp::LINE_CYCLES / 15;
const FM_RATE: u32 = MASTER / 7 / 144;

crate::snap_struct!(Pad { th, counter, timeout });
#[derive(Clone, Copy, Default)]
struct Pad { th: bool, counter: u8, timeout: u8 }

crate::snap_struct!(Md {
    cpu, z80, vdp, ym, psg, ram, zram, sram, sram_used, sram_mapped, banks, z80_reset, z80_busreq, z80_bank, io_data, io_ctrl, pads, buttons, version,
    cpu_acc, z80_acc, fm_acc, psg_acc, dma_stall, frames,
});
pub struct Md {
    cpu: M68k,
    z80: Z80,
    vdp: Vdp,
    ym: Ym2612,
    psg: Psg,
    rom: Vec<u8>,
    ram: Vec<u8>,
    zram: Vec<u8>,
    sram: Vec<u8>,
    sram_start: u32, sram_end: u32,
    sram_used: bool,
    sram_mapped: bool,
    banks: [u8; 8],
    z80_reset: bool,
    z80_busreq: bool,
    z80_bank: u32,
    io_data: [u8; 3], io_ctrl: [u8; 3],
    pads: [Pad; 2],
    buttons: u32,
    version: u8,
    cpu_acc: i32, z80_acc: i32, fm_acc: u32, psg_acc: u64,
    dma_stall: i32,
    frames: u64,
    fm_out: Vec<f32>,
    psg_out: Vec<f32>,
    audio: Vec<f32>,
}

impl Md {
    pub fn new(mut rom: Vec<u8>) -> Md {
        if rom.len() >= 0x200 && &rom[0x100..0x104] != b"SEGA" && rom.len() % 16384 == 512 { rom.drain(..512); }   // a copier header
        if rom.len() < 0x200 { rom.resize(0x200, 0); }
        // interleaved .smd dumps are not handled; .bin / .md / .gen are plain
        let (mut sram_start, mut sram_end, mut sram_on) = (0x200000u32, 0x20FFFFu32, false);
        if &rom[0x1B0..0x1B2] == b"RA" {
            sram_on = true;
            let s = u32::from_be_bytes([rom[0x1B4], rom[0x1B5], rom[0x1B6], rom[0x1B7]]) & 0xFFFFFF;
            let e = u32::from_be_bytes([rom[0x1B8], rom[0x1B9], rom[0x1BA], rom[0x1BB]]) & 0xFFFFFF;
            if s < 0x800000 && s != 0xFF0000 { sram_start = s & !1; sram_end = if e <= s || e - s >= 0x10000 { s + 0xFFFF } else { e | 1 }; }
        }
        let region = &rom[0x1F0..0x1F3];
        let japan_only = region.iter().all(|&c| c == b'J' || c == b' ' || c == 0) && region[0] == b'J';
        let version = if japan_only { 0x20 } else { 0xA0 };
        let mut m = Md {
            cpu: M68k::new(), z80: Z80::new(), vdp: Vdp::new(), ym: Ym2612::new(), psg: Psg::new(), rom, ram: vec![0; 0x10000], zram: vec![0; 0x2000], sram: vec![0xFF; 0x10000],
            sram_start, sram_end, sram_used: false, sram_mapped: sram_on, banks: [0, 1, 2, 3, 4, 5, 6, 7],
            z80_reset: true, z80_busreq: false, z80_bank: 0, io_data: [0; 3], io_ctrl: [0; 3], pads: [Pad::default(); 2], buttons: 0, version,
            cpu_acc: 0, z80_acc: 0, fm_acc: 0, psg_acc: 0, dma_stall: 0, frames: 0, fm_out: Vec::new(), psg_out: Vec::new(), audio: Vec::with_capacity(8192),
        };
        if sram_on && m.rom.len() as u32 > sram_start { m.sram_mapped = false; }   // the bank register chooses between them
        let mut cpu = core::mem::take(&mut m.cpu);
        cpu.reset(&mut m);
        m.cpu = cpu;
        m
    }
    fn rom_byte(&self, a: u32) -> u8 {
        let a = if self.rom.len() > 0x400000 || self.banks != [0, 1, 2, 3, 4, 5, 6, 7] { ((self.banks[(a >> 19) as usize & 7] as u32) << 19) | (a & 0x7FFFF) } else { a };
        if (a as usize) < self.rom.len() { self.rom[a as usize] } else { 0 }
    }
    fn in_sram(&self, a: u32) -> bool { self.sram_mapped && a >= self.sram_start && a <= self.sram_end }

    // ---- I/O ports
    fn pad_read(&mut self, port: usize) -> u8 {
        if port != 0 { return 0x3F | (self.io_data[port] & 0x40); }   // nothing in port 2
        let b = self.buttons;
        let on = |m: u32| b & m != 0;
        let th = self.io_data[0] & 0x40 != 0;
        let dirs = (!on(btn::UP) as u8) | (!on(btn::DOWN) as u8) << 1;
        let (a, bb, c, start) = (on(btn::Y) || on(btn::L), on(btn::B), on(btn::A), on(btn::START));
        let (x, y, z, mode) = (on(btn::X), on(btn::R), on(btn::R2) || on(btn::L2), on(btn::SELECT));
        let step = self.pads[0].counter | th as u8;
        let low = match step {
            4 => dirs & 0 | (!start as u8) << 5 | (!a as u8) << 4,                                   // third TH low: Start A 0 0 0 0
            6 => 0x0F | (!start as u8) << 5 | (!a as u8) << 4,                                       // fourth low: Start A 1 1 1 1
            7 => (!c as u8) << 5 | (!bb as u8) << 4 | (!mode as u8) << 3 | (!x as u8) << 2 | (!y as u8) << 1 | (!z as u8),   // fourth high: C B Mode X Y Z
            _ if th => (!c as u8) << 5 | (!bb as u8) << 4 | (!on(btn::RIGHT) as u8) << 3 | (!on(btn::LEFT) as u8) << 2 | dirs,
            _ => (!start as u8) << 5 | (!a as u8) << 4 | dirs,
        };
        (low & 0x3F) | (self.io_data[0] & 0x40)
    }
    fn io_read(&mut self, a: u32) -> u8 {
        let off = (a >> 1) & 0xF;
        match off {
            0 => self.version,
            1..=3 => { let p = (off - 1) as usize; let v = self.pad_read(p); (self.io_data[p] & (0x80 | self.io_ctrl[p])) | (v & !self.io_ctrl[p]) }
            4..=6 => self.io_ctrl[(off - 4) as usize],
            _ => 0,
        }
    }
    fn io_write(&mut self, a: u32, v: u8) {
        let off = (a >> 1) & 0xF;
        match off {
            1..=3 => {
                let p = (off - 1) as usize;
                let th_was = self.io_data[p] & 0x40 != 0;
                self.io_data[p] = v;
                let th = v & 0x40 != 0;
                if p == 0 && th && !th_was { let pad = &mut self.pads[0]; if pad.counter < 8 { pad.counter += 2; } pad.timeout = 0; }
            }
            4..=6 => self.io_ctrl[(off - 4) as usize] = v,
            _ => {}
        }
    }

    // ---- the Z80
    fn z80_running(&self) -> bool { !self.z80_reset && !self.z80_busreq }
    fn run_z80(&mut self, cycles: i32) {
        if !self.z80_running() { return; }
        self.z80_acc += cycles;
        while self.z80_acc > 0 {
            let mut z = core::mem::take(&mut self.z80);
            let mut side = Z80Side { zram: &mut self.zram, ym: &mut self.ym, psg: &mut self.psg, bank: &mut self.z80_bank, rom: &self.rom, ram: &self.ram, banks: &self.banks };
            let mut c = 0;
            if self.vdp.z80_int_lines > 0 { c += z.irq(&mut side); }
            c += z.step(&mut side);
            self.z80 = z;
            self.z80_acc -= c as i32;
        }
    }

    fn step_68k(&mut self) -> u32 {
        if self.dma_stall > 0 { let c = self.dma_stall.min(64); self.dma_stall -= c; return c as u32; }
        let level = if self.vdp.vint { 6 } else if self.vdp.hint { 4 } else { 0 };
        if level != 0 {
            let mut cpu = core::mem::take(&mut self.cpu);
            if cpu.interrupt(self, level) { if level == 6 { self.vdp.vint = false; } else { self.vdp.hint = false; } }
            self.cpu = cpu;
        }
        let mut cpu = core::mem::take(&mut self.cpu);
        let c = cpu.step(self);
        self.cpu = cpu;
        c
    }
    fn line(&mut self) {
        self.vdp.start_line();
        self.cpu_acc += M68K_LINE as i32;
        let mut z80_budget = Z80_LINE as i32;
        while self.cpu_acc > 0 {
            let c = self.step_68k() as i32;
            self.cpu_acc -= c;
            // the Z80 keeps pace: 7 master clocks per 68k cycle, 15 per Z80 cycle
            let z = c * 7 / 15 + 1;
            let z = z.min(z80_budget.max(0));
            if z > 0 { self.run_z80(z); z80_budget -= z; }
        }
        if z80_budget > 0 { self.run_z80(z80_budget); }
        self.vdp.end_line();
        // sound: FM samples at the chip rate, PSG at 48 kHz, summed at the end of the frame
        self.fm_acc += vdp::LINE_CYCLES;
        let n = self.fm_acc / 144; self.fm_acc %= 144;
        self.ym.mix(n, &mut self.fm_out, FM_RATE);
        self.psg_acc += vdp::LINE_CYCLES as u64 * SAMPLE_RATE as u64;
        let p = (self.psg_acc / MASTER as u64) as usize; self.psg_acc %= MASTER as u64;
        if self.psg_out.len() < 96_000 { self.psg.mix(p, &mut self.psg_out, false); }
    }
}

/// What the Z80 sees: its RAM, the FM chip, the PSG, the bank register and the 32 KB window.
struct Z80Side<'a> { zram: &'a mut [u8], ym: &'a mut Ym2612, psg: &'a mut Psg, bank: &'a mut u32, rom: &'a [u8], ram: &'a [u8], banks: &'a [u8; 8] }
impl z80::Bus for Z80Side<'_> {
    fn read(&mut self, a: u16) -> u8 {
        match a {
            0x0000..=0x3FFF => self.zram[(a & 0x1FFF) as usize],
            0x4000..=0x5FFF => self.ym.read(),
            0x8000..=0xFFFF => {
                let full = (*self.bank << 15) | (a as u32 & 0x7FFF);
                match full >> 21 {
                    0..=1 => { let b = if self.rom.len() > 0x400000 { ((self.banks[(full >> 19) as usize & 7] as u32) << 19) | (full & 0x7FFFF) } else { full }; self.rom.get(b as usize).copied().unwrap_or(0) }
                    7 => self.ram[(full & 0xFFFF) as usize],
                    _ => 0,
                }
            }
            _ => 0xFF,
        }
    }
    fn write(&mut self, a: u16, v: u8) {
        match a {
            0x0000..=0x3FFF => self.zram[(a & 0x1FFF) as usize] = v,
            0x4000..=0x5FFF => self.ym.write((a & 3) as u8, v),
            0x6000..=0x60FF => *self.bank = ((*self.bank >> 1) | ((v as u32 & 1) << 8)) & 0x1FF,
            0x7F11 | 0x7F13 | 0x7F15 | 0x7F17 => self.psg.write(v),
            _ => {}
        }
    }
    fn input(&mut self, _p: u16) -> u8 { 0xFF }
    fn output(&mut self, _p: u16, _v: u8) {}
}

impl m68k::Bus for Md {
    fn read8(&mut self, a: u32) -> u8 {
        let a = a & 0xFFFFFF;
        match a >> 21 {
            0 | 1 => if self.in_sram(a) { self.sram[(a - self.sram_start) as usize & 0xFFFF] } else { self.rom_byte(a) },
            5 => match a {
                0xA00000..=0xA0FFFF => { if a & 0x6000 == 0x4000 { self.ym.read() } else if a < 0xA04000 { self.zram[(a & 0x1FFF) as usize] } else { 0 } }
                0xA10000..=0xA1001F => self.io_read(a),
                0xA11100 | 0xA11101 => if self.z80_running() { 1 } else { 0 },
                _ => 0,
            },
            6 => match a & 0x1F {
                0x00..=0x03 => { let v = self.vdp.read_data(); if a & 1 != 0 { v as u8 } else { (v >> 8) as u8 } }
                0x04..=0x07 => { let v = self.vdp.read_control(); if a & 1 != 0 { v as u8 } else { (v >> 8) as u8 } }
                0x08..=0x0F => { let v = self.vdp.hv_counter(((M68K_LINE as i32 - self.cpu_acc).max(0) as u32 * 7).min(vdp::LINE_CYCLES - 1)); if a & 1 != 0 { v as u8 } else { (v >> 8) as u8 } }
                _ => 0,
            },
            7 => self.ram[(a & 0xFFFF) as usize],
            _ => 0,
        }
    }
    fn read16(&mut self, a: u32) -> u16 {
        let a = a & 0xFFFFFE;
        match a >> 21 {
            0 | 1 => if self.in_sram(a) { let i = (a - self.sram_start) as usize & 0xFFFF; (self.sram[i] as u16) << 8 | self.sram[(i + 1) & 0xFFFF] as u16 } else { (self.rom_byte(a) as u16) << 8 | self.rom_byte(a + 1) as u16 },
            6 => match a & 0x1F {
                0x00..=0x03 => self.vdp.read_data(),
                0x04..=0x07 => self.vdp.read_control(),
                0x08..=0x0F => self.vdp.hv_counter(((M68K_LINE as i32 - self.cpu_acc).max(0) as u32 * 7).min(vdp::LINE_CYCLES - 1)),
                _ => 0,
            },
            7 => { let i = (a & 0xFFFF) as usize; (self.ram[i] as u16) << 8 | self.ram[i + 1] as u16 }
            _ => { let b = self.read8(a); (b as u16) << 8 | self.read8(a + 1) as u16 }
        }
    }
    fn write8(&mut self, a: u32, v: u8) {
        let a = a & 0xFFFFFF;
        match a >> 21 {
            0 | 1 => if self.in_sram(a) { self.sram[(a - self.sram_start) as usize & 0xFFFF] = v; self.sram_used = true; },
            5 => match a {
                0xA00000..=0xA0FFFF => { if a & 0x6000 == 0x4000 { self.ym.write((a & 3) as u8, v); } else if a < 0xA04000 { self.zram[(a & 0x1FFF) as usize] = v; } else if a & 0x7F00 == 0x6000 { self.z80_bank = ((self.z80_bank >> 1) | ((v as u32 & 1) << 8)) & 0x1FF; } }
                0xA10000..=0xA1001F => if a & 1 != 0 { self.io_write(a, v); },
                0xA11100 => { self.z80_busreq = v & 1 != 0; }
                0xA11101 => {}
                0xA11200 => { let reset = v & 1 == 0; if reset && !self.z80_reset { self.z80 = Z80::new(); self.ym = Ym2612::new(); } self.z80_reset = reset; }
                0xA130F1 => { self.sram_mapped = v & 1 != 0 && self.sram_end > 0; }
                0xA130F3..=0xA130FF if a & 1 != 0 => { let i = ((a - 0xA130F1) / 2) as usize; if i < 8 { self.banks[i] = v & 0x3F; } }
                _ => {}
            },
            6 => match a & 0x1F {
                0x00..=0x03 => self.vdp_write_data((v as u16) << 8 | v as u16),
                0x04..=0x07 => { let w = (v as u16) << 8 | v as u16; self.vdp_write_control(w); }
                0x11 | 0x13 | 0x15 | 0x17 => self.psg.write(v),
                _ => {}
            },
            7 => self.ram[(a & 0xFFFF) as usize] = v,
            _ => {}
        }
    }
    fn write16(&mut self, a: u32, v: u16) {
        let a = a & 0xFFFFFE;
        match a >> 21 {
            0 | 1 => if self.in_sram(a) { let i = (a - self.sram_start) as usize & 0xFFFF; self.sram[i] = (v >> 8) as u8; self.sram[(i + 1) & 0xFFFF] = v as u8; self.sram_used = true; },
            5 => match a {
                0xA11100 => self.z80_busreq = v & 0x100 != 0,
                0xA11200 => { let reset = v & 0x100 == 0; if reset && !self.z80_reset { self.z80 = Z80::new(); self.ym = Ym2612::new(); } self.z80_reset = reset; }
                0xA00000..=0xA0FFFF => self.write8(a, (v >> 8) as u8),
                0xA10000..=0xA1001F => self.io_write(a, v as u8),
                0xA130F0..=0xA130FF => self.write8(a + 1, v as u8),
                _ => {}
            },
            6 => match a & 0x1F {
                0x00..=0x03 => self.vdp_write_data(v),
                0x04..=0x07 => self.vdp_write_control(v),
                0x10 | 0x14 => self.psg.write(v as u8),
                _ => {}
            },
            7 => { let i = (a & 0xFFFF) as usize; self.ram[i] = (v >> 8) as u8; self.ram[i + 1] = v as u8; }
            _ => {}
        }
    }
}

impl Md {
    fn vdp_write_data(&mut self, v: u16) { self.vdp.write_data(v); }
    fn vdp_write_control(&mut self, v: u16) {
        if v & 0xC000 == 0x8000 && (v >> 8) & 0x1F == 0 && v & 2 != 0 { self.vdp.latch_hv(((M68K_LINE as i32 - self.cpu_acc).max(0) as u32 * 7).min(vdp::LINE_CYCLES - 1)); }
        if let Dma::Bus { mut src, len } = self.vdp.write_control(v) {
            for _ in 0..len {
                let w = self.read16(src);
                src = (src & !0x1FFFF) | ((src + 2) & 0x1FFFF);
                self.vdp.dma_word(w);
            }
            self.vdp.dma_done(len);
            self.dma_stall += (len as i32 / 4).max(2);
        }
    }
}

const STATE_VERSION: u16 = 1;

impl Core for Md {
    fn run_frame(&mut self) {
        for p in self.pads.iter_mut() { p.timeout += 1; if p.timeout > 25 { p.timeout = 0; p.counter = 0; } }
        for _ in 0..vdp::LINES { self.line(); }
        // sum the FM and PSG streams
        let n = self.fm_out.len().max(self.psg_out.len());
        let last_fm = self.fm_out.last().copied().unwrap_or(0.0);
        let last_psg = self.psg_out.last().copied().unwrap_or(0.0);
        for i in 0..n {
            let f = self.fm_out.get(i).copied().unwrap_or(last_fm);
            let p = self.psg_out.get(i).copied().unwrap_or(last_psg);
            if self.audio.len() < 96_000 { self.audio.push((f + p).clamp(-1.0, 1.0)); }
        }
        self.fm_out.clear(); self.psg_out.clear();
        self.frames += 1;
    }
    fn framebuffer(&self) -> &[u8] { &self.vdp.fb }
    fn width(&self) -> usize { self.vdp.width() }
    fn height(&self) -> usize { self.vdp.height() }
    fn set_buttons(&mut self, b: u32) { self.buttons = b; }
    fn take_audio(&mut self, out: &mut Vec<f32>) { out.append(&mut self.audio); }
    fn save_ram(&self) -> &[u8] { if self.sram_used { &self.sram } else { &[] } }
    fn load_save_ram(&mut self, data: &[u8]) { if !data.is_empty() { let n = data.len().min(self.sram.len()); self.sram[..n].copy_from_slice(&data[..n]); self.sram_used = true; } }
    fn fps(&self) -> f64 { MASTER as f64 / (vdp::LINE_CYCLES as f64 * vdp::LINES as f64) }
    fn set_render(&mut self, on: bool) { self.vdp.skip = !on; }
    fn save_state(&self) -> Vec<u8> { crate::state::save_all("MD", STATE_VERSION, self) }
    fn load_state(&mut self, data: &[u8]) -> bool {
        let keep = self.save_state();
        if crate::state::load_all("MD", STATE_VERSION, self, data).is_ok() { return true; }
        let _ = crate::state::load_all("MD", STATE_VERSION, self, &keep);
        false
    }
    fn peek(&self, addr: u32) -> Option<u8> { match addr { 0..=0xFFFF => Some(self.ram[addr as usize]), 0x10000..=0x1FFFF => Some(self.sram[(addr - 0x10000) as usize]), _ => None } }
    fn poke(&mut self, addr: u32, val: u8) { match addr { 0..=0xFFFF => self.ram[addr as usize] = val, 0x10000..=0x1FFFF => self.sram[(addr - 0x10000) as usize] = val, _ => {} } }
    fn ra_console(&self) -> u32 { 1 }
    fn rom_region(&self) -> (usize, usize) { (self.rom.as_ptr() as usize, self.rom.len()) }
    fn rom_mut(&mut self) -> &mut [u8] { &mut self.rom }
    fn debug(&self) -> String {
        format!("pc={:06X} sr={:04X} d0={:08X} a7={:08X} stopped={} z80 run={} bank={:03X} vdp line={} regs={:02X?} status={:04X} frames={}",
            self.cpu.pc, self.cpu.sr, self.cpu.d[0], self.cpu.a[7], self.cpu.stopped, self.z80_running(), self.z80_bank, self.vdp.line, &self.vdp.regs[..13], self.vdp.status, self.frames)
    }
}
