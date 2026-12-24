//! Nintendo Virtual Boy: a V810 at 20 MHz, 64 KB of work RAM, the VIP display, the VSU sound,
//! the hardware control registers (the timer, the game pad read through its serial port, the wait
//! control), cartridges of up to 16 MB with 64 KB of save RAM. 50.27 frames a second.
//!
//! RetroAchievements layout (`peek`): $00000-$0FFFF the work RAM, $10000-$1FFFF the cartridge RAM
//! (console id 28).

pub mod v810;
pub mod vip;
pub mod vsu;

use crate::prelude::*;
use crate::{btn, Core, SAMPLE_RATE};
use v810::Cpu;
use vip::Vip;
use vsu::Vsu;

const CLOCK: u32 = 20_000_000;
const SLICE: u32 = vip::COLUMN_CLOCKS;
const SLICES: u32 = vip::COLUMNS * 4;

crate::snap_struct!(Vb { cpu, vip, vsu, wram, sram, sram_used, wcr, tcr, treload, tcount, tdiv, tzstat, scr, pad_latched, sdr, read_counter, read_bits, pad, asserted, buttons, line_acc, snd_acc, frames });
pub struct Vb {
    cpu: Cpu,
    vip: Vip,
    vsu: Vsu,
    rom: Vec<u8>,
    rom_mask: u32,
    wram: Vec<u8>,
    sram: Vec<u8>,
    sram_used: bool,
    wcr: u8,
    // timer
    tcr: u8, treload: u16, tcount: u16, tdiv: u32, tzstat: bool,
    // pad
    scr: u8, pad_latched: u16, sdr: u16, read_counter: u32, read_bits: u8, pad: u16,
    /// interrupt lines: bit 0 pad, 1 timer, 2 expansion, 3 link, 4 VIP
    asserted: u8,
    buttons: u32,
    line_acc: i32,
    snd_acc: u64,
    frames: u64,
    audio: Vec<f32>,
}

impl Vb {
    pub fn new(rom: Vec<u8>) -> Vb {
        let mut size = 0x10000usize;
        while size < rom.len() { size *= 2; }
        let mut image = vec![0u8; size];
        if !rom.is_empty() { for i in 0..size { image[i] = rom[i % rom.len()]; } }
        let mut m = Vb {
            cpu: Cpu::new(), vip: Vip::new(), vsu: Vsu::new(), rom: image, rom_mask: size as u32 - 1, wram: vec![0; 0x10000], sram: vec![0; 0x10000], sram_used: false, wcr: 0,
            tcr: 0, treload: 0xFFFF, tcount: 0xFFFF, tdiv: 2000, tzstat: false, scr: 0, pad_latched: 0, sdr: 0, read_counter: 0, read_bits: 0, pad: 2,
            asserted: 0, buttons: 0, line_acc: 0, snd_acc: 0, frames: 0, audio: Vec::with_capacity(4096),
        };
        m.vip.start();
        m
    }

    // ---- hardware control registers at 0x02000000
    fn hw_read(&mut self, a: u32) -> u8 {
        match a & 0x3F {
            0x10 => self.pad as u8,
            0x14 => (self.pad >> 8) as u8,
            0x18 => self.tcount as u8,
            0x1C => (self.tcount >> 8) as u8,
            0x20 => self.tcr | 0xE4 | if self.tzstat { 2 } else { 0 },
            0x24 => self.wcr | 0xFC,
            0x28 => self.scr | 0x4C | if self.read_counter > 0 { 2 } else { 0 },
            _ => 0,
        }
    }
    fn hw_write(&mut self, a: u32, v: u8) {
        match a & 0x3F {
            0x18 => { self.treload = (self.treload & 0xFF00) | v as u16; self.tcount = self.treload; }
            0x1C => { self.treload = (self.treload & 0x00FF) | (v as u16) << 8; self.tcount = self.treload; }
            0x20 => {
                let was = self.tcr;
                if v & 4 != 0 && !(v & 1 != 0 && self.tcount == 0) { self.tzstat = false; }
                if v & 8 == 0 { self.tzstat = false; }
                self.tcr = v & 0x19;
                if was & 1 == 0 && v & 1 != 0 { self.tdiv = if v & 0x10 != 0 { 400 } else { 2000 }; }
                self.set_line(1, self.tzstat && self.tcr & 8 != 0);
            }
            0x24 => self.wcr = v & 3,
            0x28 => {
                if v & 1 != 0 { self.read_counter = 0; self.read_bits = 0; }
                if v & 0x80 != 0 { self.set_line(0, false); }
                if v & 4 != 0 && self.scr & 1 == 0 && self.read_counter == 0 { self.pad_latched = self.pad; self.read_bits = 0; self.read_counter = 640; self.set_line(0, false); }
                self.scr = v & 0xB1;
            }
            _ => {}
        }
    }
    fn set_line(&mut self, bit: u8, on: bool) { if on { self.asserted |= 1 << bit; } else { self.asserted &= !(1 << bit); } }

    fn devices(&mut self, cycles: u32) {
        // the timer
        if self.tcr & 1 != 0 {
            let mut left = cycles;
            while left > 0 {
                let take = left.min(self.tdiv);
                self.tdiv -= take; left -= take;
                if self.tdiv == 0 {
                    self.tdiv = if self.tcr & 0x10 != 0 { 400 } else { 2000 };
                    if self.tcount == 0 { self.tcount = self.treload; }
                    if self.tcount != 0 { self.tcount -= 1; }
                    if self.tcount == 0 { self.tzstat = true; if self.tcr & 8 != 0 { self.set_line(1, true); } }
                }
            }
        }
        // the pad's serial read
        if self.read_counter > 0 {
            let mut left = cycles;
            while left > 0 && self.read_counter > 0 {
                let take = left.min(self.read_counter);
                self.read_counter -= take; left -= take;
                if self.read_counter == 0 {
                    let b = self.read_bits as u16;
                    self.sdr = (self.sdr & !(1 << b)) | (self.pad_latched & (1 << b));
                    self.read_bits += 1;
                    if self.read_bits < 16 { self.read_counter = 640; } else if self.scr & 0x80 == 0 { self.set_line(0, true); }
                }
            }
        }
    }
    fn step_cpu(&mut self) -> u32 {
        if self.asserted != 0 {
            let level = 7 - self.asserted.leading_zeros() as u32;
            self.cpu.interrupt(level);
        }
        let mut cpu = core::mem::take(&mut self.cpu);
        let c = cpu.step(self);
        self.cpu = cpu;
        c
    }
    fn slice(&mut self) {
        self.line_acc += SLICE as i32;
        while self.line_acc > 0 {
            let c = if self.cpu.halted && self.asserted == 0 { self.line_acc as u32 } else { self.step_cpu() };
            self.line_acc -= c as i32;
            self.devices(c);
        }
        let done = self.vip.column_done();
        self.set_line(4, self.vip.irq());
        let _ = done;
        self.snd_acc += SLICE as u64 * SAMPLE_RATE as u64;
        let n = (self.snd_acc / CLOCK as u64) as usize;
        self.snd_acc %= CLOCK as u64;
        if self.audio.len() < 48_000 { self.vsu.mix(n, &mut self.audio); }
    }
}

impl v810::Bus for Vb {
    fn read8(&mut self, a: u32) -> u8 {
        let a = a & 0x07FF_FFFF;
        match a >> 24 {
            0 => self.vip.read8(a),
            2 => self.hw_read(a),
            5 => self.wram[(a & 0xFFFF) as usize],
            6 => self.sram[(a & 0xFFFF) as usize],
            7 => self.rom[(a & self.rom_mask) as usize],
            _ => 0,
        }
    }
    fn read16(&mut self, a: u32) -> u16 {
        let a = a & 0x07FF_FFFE;
        match a >> 24 {
            0 => self.vip.read16(a),
            2 => self.hw_read(a) as u16,
            5 => { let i = (a & 0xFFFF) as usize; u16::from_le_bytes([self.wram[i], self.wram[i + 1]]) }
            6 => { let i = (a & 0xFFFF) as usize; u16::from_le_bytes([self.sram[i], self.sram[i + 1]]) }
            7 => { let i = (a & self.rom_mask) as usize; u16::from_le_bytes([self.rom[i], self.rom[i + 1]]) }
            _ => 0,
        }
    }
    fn read32(&mut self, a: u32) -> u32 {
        let a = a & 0x07FF_FFFC;
        match a >> 24 {
            0 => self.vip.read32(a),
            2 => self.hw_read(a) as u32,
            5 => { let i = (a & 0xFFFF) as usize; u32::from_le_bytes([self.wram[i], self.wram[i + 1], self.wram[i + 2], self.wram[i + 3]]) }
            6 => { let i = (a & 0xFFFF) as usize; u32::from_le_bytes([self.sram[i], self.sram[i + 1], self.sram[i + 2], self.sram[i + 3]]) }
            7 => { let i = (a & self.rom_mask) as usize; u32::from_le_bytes([self.rom[i], self.rom[i + 1], self.rom[i + 2], self.rom[i + 3]]) }
            _ => 0,
        }
    }
    fn write8(&mut self, a: u32, v: u8) {
        let a = a & 0x07FF_FFFF;
        match a >> 24 {
            0 => { self.vip.write8(a, v); self.set_line(4, self.vip.irq()); }
            1 => self.vsu.write(a, v),
            2 => self.hw_write(a, v),
            5 => self.wram[(a & 0xFFFF) as usize] = v,
            6 => { self.sram[(a & 0xFFFF) as usize] = v; self.sram_used = true; }
            _ => {}
        }
    }
    fn write16(&mut self, a: u32, v: u16) {
        let a = a & 0x07FF_FFFE;
        match a >> 24 {
            0 => { self.vip.write16(a, v); self.set_line(4, self.vip.irq()); }
            1 => self.vsu.write(a, v as u8),
            2 => self.hw_write(a, v as u8),
            5 => { let i = (a & 0xFFFF) as usize; self.wram[i..i + 2].copy_from_slice(&v.to_le_bytes()); }
            6 => { let i = (a & 0xFFFF) as usize; self.sram[i..i + 2].copy_from_slice(&v.to_le_bytes()); self.sram_used = true; }
            _ => {}
        }
    }
    fn write32(&mut self, a: u32, v: u32) {
        let a = a & 0x07FF_FFFC;
        match a >> 24 {
            0 => { self.vip.write32(a, v); self.set_line(4, self.vip.irq()); }
            1 => self.vsu.write(a, v as u8),
            2 => self.hw_write(a, v as u8),
            5 => { let i = (a & 0xFFFF) as usize; self.wram[i..i + 4].copy_from_slice(&v.to_le_bytes()); }
            6 => { let i = (a & 0xFFFF) as usize; self.sram[i..i + 4].copy_from_slice(&v.to_le_bytes()); self.sram_used = true; }
            _ => {}
        }
    }
}

const STATE_VERSION: u16 = 1;

impl Core for Vb {
    fn run_frame(&mut self) {
        let b = self.buttons;
        let bit = |m: u32, n: u16| if b & m != 0 { 1u16 << n } else { 0 };
        self.pad = 2 | bit(btn::A, 2) | bit(btn::B, 3) | bit(btn::R, 4) | bit(btn::L, 5) | bit(btn::X, 6) | bit(btn::R2, 7)
            | bit(btn::RIGHT, 8) | bit(btn::LEFT, 9) | bit(btn::DOWN, 10) | bit(btn::UP, 11) | bit(btn::START, 12) | bit(btn::SELECT, 13) | bit(btn::Y, 14) | bit(btn::L2, 15);
        for _ in 0..SLICES { self.slice(); }
        self.frames += 1;
    }
    fn framebuffer(&self) -> &[u8] { &self.vip.fb }
    fn width(&self) -> usize { vip::W }
    fn height(&self) -> usize { vip::H }
    fn set_buttons(&mut self, b: u32) { self.buttons = b; }
    fn take_audio(&mut self, out: &mut Vec<f32>) { out.append(&mut self.audio); }
    fn save_ram(&self) -> &[u8] { if self.sram_used { &self.sram } else { &[] } }
    fn load_save_ram(&mut self, data: &[u8]) { if !data.is_empty() { let n = data.len().min(self.sram.len()); self.sram[..n].copy_from_slice(&data[..n]); self.sram_used = true; } }
    fn fps(&self) -> f64 { CLOCK as f64 / vip::FRAME_CLOCKS as f64 }
    fn set_render(&mut self, on: bool) { self.vip.skip = !on; }
    fn save_state(&self) -> Vec<u8> { crate::state::save_all("VB", STATE_VERSION, self) }
    fn load_state(&mut self, data: &[u8]) -> bool {
        let keep = self.save_state();
        if crate::state::load_all("VB", STATE_VERSION, self, data).is_ok() { return true; }
        let _ = crate::state::load_all("VB", STATE_VERSION, self, &keep);
        false
    }
    fn peek(&self, addr: u32) -> Option<u8> { match addr { 0..=0xFFFF => Some(self.wram[addr as usize]), 0x10000..=0x1FFFF => Some(self.sram[(addr - 0x10000) as usize]), _ => None } }
    fn poke(&mut self, addr: u32, val: u8) { match addr { 0..=0xFFFF => self.wram[addr as usize] = val, 0x10000..=0x1FFFF => self.sram[(addr - 0x10000) as usize] = val, _ => {} } }
    fn ra_console(&self) -> u32 { 28 }
    fn rom_region(&self) -> (usize, usize) { (self.rom.as_ptr() as usize, self.rom.len()) }
    fn rom_mut(&mut self) -> &mut [u8] { &mut self.rom }
    fn debug(&self) -> String {
        format!("pc={:08X} psw={:05X} r1={:08X} sp={:08X} halted={} fatal={} lines={:02X} vip pnd={:04X} enb={:04X} dp={} xp={} col={} frames={}",
            self.cpu.pc, self.cpu.psw, self.cpu.r[1], self.cpu.r[3], self.cpu.halted, self.cpu.fatal, self.asserted, self.vip.intpnd, self.vip.intenb, self.vip.read16(0x5F820), self.vip.read16(0x5F840), self.vip.column, self.frames)
    }
}
