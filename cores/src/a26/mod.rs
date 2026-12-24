//! Atari 2600: a 6507 at 1.19 MHz, the TIA, the RIOT (128 bytes of RAM, the interval timer, the
//! joystick and console switches), cartridges of 2 to 32 KB with the common bank switching schemes
//! (F8, F6, F4, FA, E0, 3F, with the Superchip RAM where present). The picture is whatever the
//! program draws between its VSYNCs: 160 wide, 210 lines from the top of the frame.
//!
//! RetroAchievements layout (`peek`): $0000-$007F the 128 bytes of RAM (console id 25).

pub mod cpu;
pub mod tia;

use crate::prelude::*;
use crate::{btn, Core};
use cpu::Cpu;
use tia::Tia;

const CLOCK: f64 = 1_193_182.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mapper { None, F8, F6, F4, Fa, E0, M3F }
crate::snap_enum!(Mapper { None, F8, F6, F4, Fa, E0, M3F });

crate::snap_struct!(A26 { cpu, tia, ram, cart_ram, mapper, bank, slices, superchip, intim, interval, timer_acc, underflow, timint, swacnt, swbcnt, buttons, frames });
pub struct A26 {
    cpu: Cpu,
    tia: Tia,
    rom: Vec<u8>,
    ram: Vec<u8>,
    cart_ram: Vec<u8>,
    mapper: Mapper,
    bank: u8,
    slices: [u8; 3],
    superchip: bool,
    intim: u8,
    interval: u16,
    timer_acc: u32,
    underflow: bool,
    timint: u8,
    swacnt: u8,
    swbcnt: u8,
    buttons: u32,
    frames: u64,
}

impl A26 {
    pub fn new(rom: Vec<u8>) -> A26 {
        let mut rom = if rom.is_empty() { vec![0; 0x1000] } else { rom };
        if rom.len() == 0x800 { let c = rom.clone(); rom.extend(c); }
        if rom.len() < 0x1000 { rom.resize(0x1000, 0); }
        let has = |pat: &[u8]| rom.windows(pat.len()).any(|w| w == pat);
        let mapper = match rom.len() {
            0x2000 => if has(&[0x8D, 0xE0, 0x1F]) || has(&[0x8D, 0xE0, 0xFF]) || has(&[0xAD, 0xE0, 0x1F]) || has(&[0xAD, 0xE0, 0xFF]) { Mapper::E0 } else if has(&[0x85, 0x3F]) { Mapper::M3F } else { Mapper::F8 },
            0x3000 => Mapper::Fa,
            0x4000 => Mapper::F6,
            0x8000 => Mapper::F4,
            _ => Mapper::None,
        };
        let superchip = matches!(mapper, Mapper::F8 | Mapper::F6 | Mapper::F4) && rom.chunks(0x1000).all(|b| b[..0x100].iter().all(|&x| x == 0) || b[..0x100].iter().all(|&x| x == 0xFF));
        let banks = (rom.len() / 0x1000).max(1) as u8;
        let mut m = A26 {
            cpu: Cpu::new(), tia: Tia::new(), rom, ram: vec![0; 128], cart_ram: vec![0; if mapper == Mapper::Fa { 256 } else { 128 }], mapper, bank: banks - 1, slices: [0, 1, 2], superchip,
            intim: 0, interval: 1024, timer_acc: 0, underflow: false, timint: 0, swacnt: 0, swbcnt: 0, buttons: 0, frames: 0,
        };
        if mapper == Mapper::M3F { m.bank = 0; }
        let mut cpu = core::mem::take(&mut m.cpu);
        cpu.reset(&mut m);
        m.cpu = cpu;
        m
    }
    fn rom_byte(&self, a: u16) -> u8 {
        let off = (a & 0xFFF) as usize;
        match self.mapper {
            Mapper::E0 => { let slice = off >> 10; let bank = if slice == 3 { (self.rom.len() / 0x400) - 1 } else { self.slices[slice] as usize }; self.rom[(bank * 0x400 + (off & 0x3FF)) % self.rom.len()] }
            Mapper::M3F => { let bank = if off >= 0x800 { (self.rom.len() / 0x800) - 1 } else { self.bank as usize }; self.rom[(bank * 0x800 + (off & 0x7FF)) % self.rom.len()] }
            _ => self.rom[(self.bank as usize * 0x1000 + off) % self.rom.len()],
        }
    }
    fn hotspot(&mut self, a: u16) {
        let off = a & 0xFFF;
        match self.mapper {
            Mapper::F8 => if (0xFF8..=0xFF9).contains(&off) { self.bank = (off - 0xFF8) as u8; },
            Mapper::F6 => if (0xFF6..=0xFF9).contains(&off) { self.bank = (off - 0xFF6) as u8; },
            Mapper::F4 => if (0xFF4..=0xFFB).contains(&off) { self.bank = (off - 0xFF4) as u8; },
            Mapper::Fa => if (0xFF8..=0xFFA).contains(&off) { self.bank = (off - 0xFF8) as u8; },
            Mapper::E0 => if (0xFE0..=0xFF7).contains(&off) { let n = (off - 0xFE0) as u8; self.slices[(n >> 3) as usize] = n & 7; },
            _ => {}
        }
    }
    fn riot_read(&mut self, a: u16) -> u8 {
        if a & 4 == 0 {
            match a & 3 {
                0 => self.swcha(),
                1 => self.swacnt,
                2 => self.swchb(),
                _ => self.swbcnt,
            }
        } else if a & 1 == 0 {
            self.timint &= !0x80; if self.underflow { self.underflow = false; }
            self.intim
        } else { let v = self.timint; self.timint &= !0x40; v }
    }
    fn swcha(&self) -> u8 {
        let b = self.buttons;
        let bit = |m: u32, n: u8| if b & m != 0 { 0 } else { 1 << n };
        bit(btn::RIGHT, 7) | bit(btn::LEFT, 6) | bit(btn::DOWN, 5) | bit(btn::UP, 4) | 0x0F
    }
    fn swchb(&self) -> u8 {
        let b = self.buttons;
        let reset = if b & btn::START != 0 { 0 } else { 1 };
        let select = if b & btn::SELECT != 0 { 0 } else { 2 };
        // colour TV, both difficulty switches on B (amateur)
        reset | select | 0x08 | 0x30
    }
    fn riot_write(&mut self, a: u16, v: u8) {
        if a & 0x14 == 0x14 {
            self.interval = match a & 3 { 0 => 1, 1 => 8, 2 => 64, _ => 1024 };
            self.intim = v; self.timer_acc = 0; self.underflow = false; self.timint &= !0x80;
        } else if a & 4 == 0 {
            match a & 3 { 1 => self.swacnt = v, 3 => self.swbcnt = v, _ => {} }
        }
    }
    fn timer(&mut self, cycles: u32) {
        for _ in 0..cycles {
            self.timer_acc += 1;
            let period = if self.underflow { 1 } else { self.interval as u32 };
            if self.timer_acc >= period {
                self.timer_acc = 0;
                if self.intim == 0 { self.underflow = true; self.timint |= 0x80; }
                self.intim = self.intim.wrapping_sub(1);
            }
        }
    }
    fn inputs(&mut self) {
        self.tia.inpt[4] = if self.buttons & btn::A != 0 { 0 } else { 0x80 };
        self.tia.inpt[5] = if self.buttons & btn::B != 0 { 0 } else { 0x80 };
    }
}

impl cpu::Bus for A26 {
    fn read(&mut self, a: u16) -> u8 {
        let a = a & 0x1FFF;
        if a & 0x1000 != 0 {
            self.hotspot(a);
            let off = a & 0xFFF;
            if self.superchip && off < 0x100 { return if off < 0x80 { 0 } else { self.cart_ram[(off - 0x80) as usize] }; }
            if self.mapper == Mapper::Fa && off < 0x200 { return if off < 0x100 { 0 } else { self.cart_ram[(off - 0x100) as usize] }; }
            return self.rom_byte(a);
        }
        if a & 0x80 == 0 { return self.tia.read(a); }
        if a & 0x200 == 0 { self.ram[(a & 0x7F) as usize] } else { self.riot_read(a) }
    }
    fn write(&mut self, a: u16, v: u8) {
        let a = a & 0x1FFF;
        if a & 0x1000 != 0 {
            self.hotspot(a);
            let off = a & 0xFFF;
            if self.superchip && off < 0x80 { self.cart_ram[off as usize] = v; }
            if self.mapper == Mapper::Fa && off < 0x100 { self.cart_ram[off as usize] = v; }
            return;
        }
        if a & 0x80 == 0 {
            if self.mapper == Mapper::M3F && a & 0x3F == 0x3F { self.bank = v & 3; }
            if self.tia.write(a, v) {
                // WSYNC: the CPU waits for the end of the line
                let c = self.tia.wsync();
                self.timer(c);
            }
            return;
        }
        if a & 0x200 == 0 { self.ram[(a & 0x7F) as usize] = v; } else { self.riot_write(a, v); }
    }
    fn elapse(&mut self, cycles: u32) { self.tia.run(cycles); self.timer(cycles); }
}

const STATE_VERSION: u16 = 1;

impl Core for A26 {
    fn run_frame(&mut self) {
        self.inputs();
        // run until the next VSYNC starts a frame (or 300 lines pass without one)
        let start_line = self.tia.line;
        let mut lines = 0u32;
        loop {
            let before = self.tia.line;
            let mut cpu = core::mem::take(&mut self.cpu);
            cpu.step(self);
            self.cpu = cpu;
            if self.tia.line < before { break; }   // VSYNC reset the line counter: a frame was presented
            lines += self.tia.line - before;
            if lines > 300 || (self.tia.line > start_line + 300) { self.tia.fb.copy_from_slice(&self.tia.work); break; }
        }
        self.frames += 1;
    }
    fn framebuffer(&self) -> &[u8] { &self.tia.fb }
    fn width(&self) -> usize { tia::W }
    fn height(&self) -> usize { tia::H }
    fn set_buttons(&mut self, b: u32) { self.buttons = b; }
    fn take_audio(&mut self, out: &mut Vec<f32>) { out.append(&mut self.tia.audio); }
    fn save_ram(&self) -> &[u8] { &[] }
    fn load_save_ram(&mut self, _data: &[u8]) {}
    fn fps(&self) -> f64 { CLOCK / (76.0 * 262.0) }
    fn set_render(&mut self, on: bool) { self.tia.skip = !on; }
    fn save_state(&self) -> Vec<u8> { crate::state::save_all("A26", STATE_VERSION, self) }
    fn load_state(&mut self, data: &[u8]) -> bool {
        let keep = self.save_state();
        if crate::state::load_all("A26", STATE_VERSION, self, data).is_ok() { return true; }
        let _ = crate::state::load_all("A26", STATE_VERSION, self, &keep);
        false
    }
    fn peek(&self, addr: u32) -> Option<u8> { if addr < 0x80 { Some(self.ram[addr as usize]) } else { None } }
    fn poke(&mut self, addr: u32, val: u8) { if addr < 0x80 { self.ram[addr as usize] = val; } }
    fn ra_console(&self) -> u32 { 25 }
    fn rom_region(&self) -> (usize, usize) { (self.rom.as_ptr() as usize, self.rom.len()) }
    fn rom_mut(&mut self) -> &mut [u8] { &mut self.rom }
    fn debug(&self) -> String {
        format!("pc={:04X} a={:02X} x={:02X} y={:02X} s={:02X} p={:02X} mapper={:?} bank={} sc={} line={} hclock={} vsync={} vblank={:02X} intim={:02X} frames={}",
            self.cpu.pc, self.cpu.a, self.cpu.x, self.cpu.y, self.cpu.s, self.cpu.p, self.mapper, self.bank, self.superchip, self.tia.line, self.tia.hclock, self.tia.vsync, self.tia.vblank, self.intim, self.frames)
    }
}
