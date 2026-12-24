//! NEC PC Engine / TurboGrafx-16: the HuC6280 at 7.16 MHz with its mapping registers, 8 KB of
//! RAM, the HuC6270 video controller, the HuC6260 colour encoder, the six-channel wavetable sound,
//! the timer, the joypad port (one pad, read like the five of a multitap), HuCards up to 1 MB
//! (the 384 KB layout mirrored as the hardware does), the 32 KB of cartridge RAM some cards carry
//! at banks $40-$43, and the Street Fighter II mapper.
//!
//! RetroAchievements layout (`peek`): $0000-$1FFF the 8 KB of RAM (console id 8).

pub mod cpu;
pub mod psg;
pub mod vdc;

use crate::prelude::*;
use crate::{btn, Core, SAMPLE_RATE};
use cpu::{Bus, Cpu};
use psg::Psg;
use vdc::Vdc;

const CLOCK: u32 = 7_159_090;
const LINE_CYCLES: u32 = 455;
const TIMER_PERIOD: u32 = 1024;

crate::snap_struct!(Pce { cpu, vdc, psg, ram, cart_ram, cart_ram_used, sf2_bank, irq_mask, irq_status, timer_reload, timer_count, timer_on, timer_acc, joy_sel, joy_clr, joy_index, buttons, line_acc, snd_acc, frames });
pub struct Pce {
    cpu: Cpu,
    vdc: Vdc,
    psg: Psg,
    rom: Vec<u8>,
    /// ROM offset of each 8 KB bank $00-$7F (u32::MAX: nothing there)
    rom_map: Vec<u32>,
    ram: Vec<u8>,
    cart_ram: Vec<u8>,
    cart_ram_used: bool,
    sf2: bool,
    sf2_bank: u8,
    irq_mask: u8,
    irq_status: u8,
    timer_reload: u8,
    timer_count: u8,
    timer_on: bool,
    timer_acc: u32,
    joy_sel: bool,
    joy_clr: bool,
    joy_index: u8,
    buttons: u32,
    line_acc: i32,
    snd_acc: u64,
    frames: u64,
    audio: Vec<f32>,
}

impl Pce {
    pub fn new(mut rom: Vec<u8>) -> Pce {
        if rom.len() % 0x2000 == 512 { rom.drain(..512); }   // a copier header
        if rom.is_empty() { rom = vec![0; 0x2000]; }
        let banks = (rom.len() + 0x1FFF) / 0x2000;
        let mut rom_map = vec![u32::MAX; 128];
        if rom.len() == 0x60000 {
            // 384 KB: the first 256 KB mirrored over $00-$3F, the last 128 KB over $40-$7F
            for b in 0..64 { rom_map[b] = ((b & 0x1F) * 0x2000) as u32; rom_map[b + 64] = (0x40000 + (b & 0x0F) * 0x2000) as u32; }
        } else {
            for b in 0..128 { rom_map[b] = ((b % banks) * 0x2000) as u32; }
        }
        let sf2 = rom.len() >= 0x280000;
        let mut m = Pce {
            cpu: Cpu::new(), vdc: Vdc::new(), psg: Psg::new(), rom, rom_map, ram: vec![0; 0x2000], cart_ram: vec![0; 0x8000], cart_ram_used: false,
            sf2, sf2_bank: 0, irq_mask: 0, irq_status: 0, timer_reload: 0, timer_count: 0, timer_on: false, timer_acc: 0,
            joy_sel: false, joy_clr: false, joy_index: 0, buttons: 0, line_acc: 0, snd_acc: 0, frames: 0, audio: Vec::with_capacity(4096),
        };
        let mut cpu = core::mem::take(&mut m.cpu);
        cpu.reset(&mut m);
        m.cpu = cpu;
        m
    }
    fn rom_byte(&self, bank: usize, off: u32) -> u8 {
        if self.sf2 && bank >= 0x40 {
            // Street Fighter II: $40-$7F is one of four 512 KB halves of the upper part
            let a = 0x80000 + self.sf2_bank as usize * 0x80000 + ((bank - 0x40) * 0x2000) + off as usize;
            return self.rom.get(a).copied().unwrap_or(0xFF);
        }
        match self.rom_map[bank & 0x7F] { u32::MAX => 0xFF, base => self.rom.get(base as usize + off as usize).copied().unwrap_or(0xFF) }
    }
    fn pad(&self) -> u8 {
        if self.joy_clr { return 0; }
        if self.joy_index != 0 { return 0xF; }
        let b = self.buttons;
        let bit = |m: u32, n: u8| if b & m != 0 { 0 } else { 1 << n };
        if self.joy_sel {
            bit(btn::UP, 0) | bit(btn::RIGHT, 1) | bit(btn::DOWN, 2) | bit(btn::LEFT, 3)
        } else {
            // I = A, II = B (the shelf's layout), Select, Run = Start
            bit(btn::A, 0) | bit(btn::B, 1) | bit(btn::SELECT, 2) | bit(btn::START, 3)
        }
    }
    fn hw_read(&mut self, a: u32) -> u8 {
        match (a >> 10) & 7 {
            0 => self.vdc.read(a as u8),
            1 => self.vdc.vce_read(a as u8),
            2 => 0xFF,
            3 => if a & 1 == 0 { self.timer_count & 0x7F } else { 0xFF },
            4 => self.pad() | 0x30 | 0x40 | 0x80,   // bit 6: a Japanese console; bit 7: no CD-ROM unit
            5 => match a & 3 { 2 => self.irq_mask | 0xF8, 3 => (self.irq_status & 4) | if self.vdc.irq() { 2 } else { 0 }, _ => 0xFF },
            _ => 0xFF,
        }
    }
    fn hw_write(&mut self, a: u32, v: u8) {
        match (a >> 10) & 7 {
            0 => self.vdc.write(a as u8, v),
            1 => self.vdc.vce_write(a as u8, v),
            2 => self.psg.write(a as u8, v),
            3 => if a & 1 == 0 { self.timer_reload = v & 0x7F; } else {
                let on = v & 1 != 0;
                if on && !self.timer_on { self.timer_count = self.timer_reload; self.timer_acc = 0; }
                self.timer_on = on;
            },
            4 => {
                let sel = v & 1 != 0;
                let clr = v & 2 != 0;
                if clr { self.joy_index = 0; } else if sel && !self.joy_sel { self.joy_index = self.joy_index.wrapping_add(1); }
                self.joy_sel = sel; self.joy_clr = clr;
            }
            5 => match a & 3 {
                2 => self.irq_mask = v & 7,
                3 => self.irq_status &= !4,   // acknowledges the timer
                _ => {}
            },
            _ => {}
        }
    }
    fn step_cpu(&mut self) -> u32 {
        let mut cpu = core::mem::take(&mut self.cpu);
        let mut c = 0;
        // IRQ1 follows the VDC's line; the timer's bit sticks until acknowledged
        let status = (self.irq_status & 4) | if self.vdc.irq() { 2 } else { 0 };
        let pending = status & !self.irq_mask;
        if pending & 4 != 0 { c += cpu.interrupt(self, cpu::VEC_TIMER); }
        else if pending & 2 != 0 { c += cpu.interrupt(self, cpu::VEC_IRQ1); }
        c += cpu.step(self);
        self.cpu = cpu;
        c
    }
    fn timer(&mut self, cycles: u32) {
        if !self.timer_on { return; }
        self.timer_acc += cycles;
        while self.timer_acc >= TIMER_PERIOD {
            self.timer_acc -= TIMER_PERIOD;
            if self.timer_count == 0 { self.timer_count = self.timer_reload; self.irq_status |= 4; } else { self.timer_count -= 1; }
        }
    }
    fn line(&mut self) {
        self.vdc.start_line();
        self.line_acc += LINE_CYCLES as i32;
        while self.line_acc > 0 {
            let c = self.step_cpu();
            self.line_acc -= c as i32;
            self.timer(c);
        }
        self.vdc.end_line();
        self.snd_acc += LINE_CYCLES as u64 * SAMPLE_RATE as u64;
        let n = (self.snd_acc / CLOCK as u64) as usize;
        self.snd_acc %= CLOCK as u64;
        if self.audio.len() < 48_000 { self.psg.mix(n, &mut self.audio); }
    }
}

impl Bus for Pce {
    fn read(&mut self, a: u32) -> u8 {
        let bank = (a >> 13) as usize;
        match bank {
            0x00..=0x3F => self.rom_byte(bank, a & 0x1FFF),
            0x40..=0x43 if !self.sf2 && self.rom.len() <= 0x80000 => self.cart_ram[(a & 0x7FFF) as usize],
            0x44..=0x7F | 0x40..=0x43 => self.rom_byte(bank, a & 0x1FFF),
            0xF8 => self.ram[(a & 0x1FFF) as usize],
            0xFF => self.hw_read(a & 0x1FFF),
            _ => 0xFF,
        }
    }
    fn write(&mut self, a: u32, v: u8) {
        let bank = (a >> 13) as usize;
        match bank {
            0x00..=0x7F if self.sf2 && a & 0x1FFC == 0x1FF0 => self.sf2_bank = (a & 3) as u8,
            0x40..=0x43 if !self.sf2 && self.rom.len() <= 0x80000 => { self.cart_ram[(a & 0x7FFF) as usize] = v; self.cart_ram_used = true; }
            0xF8 => self.ram[(a & 0x1FFF) as usize] = v,
            0xFF => self.hw_write(a & 0x1FFF, v),
            _ => {}
        }
    }
}

const STATE_VERSION: u16 = 1;

impl Core for Pce {
    fn run_frame(&mut self) {
        for _ in 0..vdc::LINES { self.line(); }
        self.frames += 1;
    }
    fn framebuffer(&self) -> &[u8] { &self.vdc.fb[..self.width() * self.height() * 4] }
    fn width(&self) -> usize { self.vdc.width() }
    fn height(&self) -> usize { self.vdc.height() }
    fn set_buttons(&mut self, b: u32) { self.buttons = b; }
    fn take_audio(&mut self, out: &mut Vec<f32>) { out.append(&mut self.audio); }
    fn save_ram(&self) -> &[u8] { if self.cart_ram_used { &self.cart_ram } else { &[] } }
    fn load_save_ram(&mut self, data: &[u8]) { if !data.is_empty() { let n = data.len().min(self.cart_ram.len()); self.cart_ram[..n].copy_from_slice(&data[..n]); self.cart_ram_used = true; } }
    fn fps(&self) -> f64 { CLOCK as f64 / (LINE_CYCLES * vdc::LINES as u32) as f64 }
    fn set_render(&mut self, on: bool) { self.vdc.skip = !on; }
    fn save_state(&self) -> Vec<u8> { crate::state::save_all("PCE", STATE_VERSION, self) }
    fn load_state(&mut self, data: &[u8]) -> bool {
        let keep = self.save_state();
        if crate::state::load_all("PCE", STATE_VERSION, self, data).is_ok() { return true; }
        let _ = crate::state::load_all("PCE", STATE_VERSION, self, &keep);
        false
    }
    fn peek(&self, addr: u32) -> Option<u8> { if addr < 0x2000 { Some(self.ram[addr as usize]) } else { None } }
    fn poke(&mut self, addr: u32, val: u8) { if addr < 0x2000 { self.ram[addr as usize] = val; } }
    fn ra_console(&self) -> u32 { 8 }
    fn rom_region(&self) -> (usize, usize) { (self.rom.as_ptr() as usize, self.rom.len()) }
    fn rom_mut(&mut self) -> &mut [u8] { &mut self.rom }
    fn debug(&self) -> String {
        format!("pc={:04X} a={:02X} x={:02X} y={:02X} s={:02X} p={:02X} mpr={:02X?} fast={} irq mask={:X} status={:X} timer={}/{} on={} vdc cr={:04X} status={:02X} w={} h={} vcount={} dropped={} frames={}",
            self.cpu.pc, self.cpu.a, self.cpu.x, self.cpu.y, self.cpu.s, self.cpu.p, self.cpu.mpr, self.cpu.fast, self.irq_mask, self.irq_status, self.timer_count, self.timer_reload, self.timer_on,
            self.vdc.regs[5], self.vdc.status, self.vdc.width(), self.vdc.height(), self.vdc.vcount, self.vdc.dropped, self.frames)
    }
}
