//! Atari 7800: a 6502 at 1.79 MHz, MARIA, the TIA for sound and the joystick buttons, the RIOT for
//! the timer, the joystick directions and the console switches, 4 KB of RAM with its zero-page and
//! stack shadows, and cartridges with the .a78 header's types: plain, SuperGame banking (with its
//! RAM, extra ROM or large variants), Absolute, Activision, and a POKEY at 0x4000 or 0x450. No
//! BIOS: the cartridge is mapped at reset and MARIA is on. 262 lines a frame, 320 x 224 shown.
//!
//! RetroAchievements layout (`peek`): $0000-$0FFF the 4 KB of RAM at 0x1800 (console id 51).

pub mod maria;
pub mod pokey;

use crate::a26::cpu::{self, Cpu};
use crate::a26::tia::Tia;
use crate::prelude::*;
use crate::{btn, Core};
use maria::Maria;
use pokey::Pokey;

const LINE_CYCLES: u32 = 114;
const LINES: u32 = 262;
const CLOCK: f64 = 1_792_080.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Cart { Normal, Super, SuperLarge, SuperRam, SuperRom, Absolute, Activision }
crate::snap_enum!(Cart { Normal, Super, SuperLarge, SuperRam, SuperRom, Absolute, Activision });

crate::snap_struct!(A78 { cpu, maria, tia, pokey, ram, cart_ram, kind, bank, pokey_base, intim, interval, timer_acc, underflow, intflg, dra, drb, ctlswa, ctlswb, wsync, buttons, line_cycles, snd_acc, frames });
pub struct A78 {
    cpu: Cpu,
    maria: Maria,
    tia: Tia,
    pokey: Pokey,
    rom: Vec<u8>,
    ram: Vec<u8>,
    cart_ram: Vec<u8>,
    kind: Cart,
    bank: u8,
    pokey_base: u16,
    intim: u8, interval: u16, timer_acc: u32, underflow: bool, intflg: u8,
    dra: u8, drb: u8, ctlswa: u8, ctlswb: u8,
    wsync: bool,
    buttons: u32,
    line_cycles: i32,
    snd_acc: u32,
    frames: u64,
    audio: Vec<f32>,
}

impl A78 {
    pub fn new(mut rom: Vec<u8>) -> A78 {
        let mut kind = Cart::Normal;
        let mut pokey_base = 0u16;
        if rom.len() > 128 && &rom[1..10] == b"ATARI7800" {
            let t53 = rom[53]; let t54 = rom[54];
            let size = u32::from_be_bytes([rom[49], rom[50], rom[51], rom[52]]);
            kind = match t53 {
                1 => Cart::Absolute, 2 => Cart::Activision,
                _ => if size > 0x20000 { Cart::SuperLarge } else if t54 & 0x10 != 0 || t54 & 0x08 != 0 { Cart::SuperRom } else if t54 & 0x04 != 0 { Cart::SuperRam } else if t54 & 0x02 != 0 { Cart::Super } else { Cart::Normal },
            };
            pokey_base = if t53 & 0x80 != 0 { 0x800 } else if t53 & 0x04 != 0 { 0x440 } else if t54 & 0x40 != 0 { 0x450 } else if t54 & 0x01 != 0 { 0x4000 } else { 0 };
            rom.drain(..128);
        } else if rom.len() > 0xC000 { kind = Cart::Super; }
        if rom.is_empty() { rom = vec![0; 0x4000]; }
        let banks = (rom.len() / 0x4000).max(1) as u8;
        let mut m = A78 {
            cpu: Cpu::new(), maria: Maria::new(), tia: Tia::new(), pokey: Pokey::new(), rom, ram: vec![0; 0x4000], cart_ram: vec![0; 0x4000], kind, bank: 0, pokey_base,
            intim: 0, interval: 1024, timer_acc: 0, underflow: false, intflg: 0, dra: 0, drb: 0, ctlswa: 0, ctlswb: 0, wsync: false, buttons: 0, line_cycles: 0, snd_acc: 0, frames: 0, audio: Vec::with_capacity(4096),
        };
        if kind == Cart::SuperLarge { m.bank = 1; }
        let _ = banks;
        let mut cpu = core::mem::take(&mut m.cpu);
        cpu.reset(&mut m);
        m.cpu = cpu;
        m
    }
    fn cart_read(&self, a: u16) -> u8 { cart_read(&self.rom, &self.cart_ram, self.kind, self.bank, a) }
}

fn cart_read(rom: &[u8], cart_ram: &[u8], kind: Cart, bank: u8, a: u16) -> u8 {
    let rom_at = |offset: usize| if offset < rom.len() { rom[offset] } else { 0xFF };
    {
        let len = rom.len();
        let last16 = len.saturating_sub(0x4000);
        match kind {
            Cart::Normal => { let start = 0x10000usize.saturating_sub(len); if (a as usize) >= start { rom_at(a as usize - start) } else { 0xFF } }
            Cart::Super | Cart::SuperRam | Cart::SuperRom | Cart::SuperLarge => {
                match a {
                    0x4000..=0x7FFF => match kind {
                        Cart::SuperRam => cart_ram[(a - 0x4000) as usize],
                        Cart::SuperRom => rom_at(6 * 0x4000 + (a - 0x4000) as usize),
                        Cart::SuperLarge => rom_at((a - 0x4000) as usize),
                        _ => 0xFF,
                    },
                    0x8000..=0xBFFF => rom_at(bank as usize * 0x4000 + (a - 0x8000) as usize),
                    _ => rom_at(last16 + (a - 0xC000) as usize),
                }
            }
            Cart::Absolute => match a {
                0x4000..=0x7FFF => rom_at(bank as usize * 0x4000 + (a - 0x4000) as usize),
                _ => rom_at(0x8000 + (a - 0x8000) as usize),
            },
            Cart::Activision => match a {
                0x4000..=0x5FFF => rom_at(0x1A000 + (a - 0x4000) as usize),
                0x6000..=0x7FFF => rom_at(0x18000 + (a - 0x6000) as usize),
                0x8000..=0x9FFF => rom_at(0x1E000 + (a - 0x8000) as usize),
                0xA000..=0xDFFF => rom_at(bank as usize * 0x4000 + (a - 0xA000) as usize),
                _ => rom_at(0x1C000 + (a - 0xE000) as usize),
            },
        }
    }
}

impl A78 {
    fn cart_write(&mut self, a: u16, v: u8) {
        match self.kind {
            Cart::Super | Cart::SuperRam | Cart::SuperRom => { if (0x8000..=0xBFFF).contains(&a) && v < 9 { self.bank = v; } if self.kind == Cart::SuperRam && (0x4000..=0x7FFF).contains(&a) { self.cart_ram[(a - 0x4000) as usize] = v; } }
            Cart::SuperLarge => if (0x8000..=0xBFFF).contains(&a) && v < 9 { self.bank = v + 1; },
            Cart::Absolute => if a == 0x8000 && (v == 1 || v == 2) { self.bank = v - 1; },
            Cart::Activision => if a >= 0xFF80 { self.bank = (a & 7) as u8; },
            Cart::Normal => {}
        }
    }

    // ---- RIOT
    fn swcha(&self) -> u8 {
        let b = self.buttons;
        let bit = |m: u32, n: u8| if b & m != 0 { 0 } else { 1 << n };
        ((!self.ctlswa) | self.dra) & (bit(btn::RIGHT, 7) | bit(btn::LEFT, 6) | bit(btn::DOWN, 5) | bit(btn::UP, 4) | 0x0F)
    }
    fn swchb(&self) -> u8 {
        let b = self.buttons;
        let reset = if b & btn::SELECT != 0 && b & btn::START != 0 { 0 } else { 1 };   // both at once: Game Reset
        let select = if b & btn::SELECT != 0 && b & btn::START == 0 { 0 } else { 2 };
        let pause = if b & btn::START != 0 && b & btn::SELECT == 0 { 0 } else { 8 };
        (((!self.ctlswb) | self.drb) & 0x14) | reset | select | pause | 0xC0
    }
    fn two_button(&self) -> bool { self.ctlswb & 4 != 0 && self.drb & 4 == 0 }
    fn inputs(&mut self) {
        let (a, b) = (self.buttons & btn::A != 0, self.buttons & btn::B != 0);
        if self.two_button() {
            self.tia.inpt[4] = 0; self.tia.inpt[1] = if a { 0x80 } else { 0 }; self.tia.inpt[0] = if b { 0x80 } else { 0 };
        } else {
            self.tia.inpt[0] = 0; self.tia.inpt[1] = 0; self.tia.inpt[4] = if a || b { 0 } else { 0x80 };
        }
        self.tia.inpt[2] = 0; self.tia.inpt[3] = 0; self.tia.inpt[5] = 0x80;
    }
    fn timer(&mut self, cycles: u32) {
        for _ in 0..cycles {
            self.timer_acc += 1;
            let period = if self.underflow { 1 } else { self.interval as u32 };
            if self.timer_acc >= period {
                self.timer_acc = 0;
                if self.intim == 0 { self.underflow = true; self.intflg |= 0x80; }
                self.intim = self.intim.wrapping_sub(1);
            }
        }
    }
    fn run_cpu(&mut self, budget: i32) {
        self.line_cycles = budget;
        while self.line_cycles > 0 && !self.wsync {
            let mut cpu = core::mem::take(&mut self.cpu);
            let c = cpu.step(self);
            self.cpu = cpu;
            self.line_cycles -= c as i32;
            self.timer(c);
        }
    }
    fn line(&mut self) {
        self.wsync = false;
        self.run_cpu(7);
        let (stolen, dli) = {
            let mem = MariaMem { ram: &self.ram, rom: &self.rom, cart_ram: &self.cart_ram, kind: self.kind, bank: self.bank };
            self.maria.render_line(&mem)
        };
        if dli {
            let mut cpu = core::mem::take(&mut self.cpu);
            cpu.nmi(self);
            self.cpu = cpu;
            self.timer(7);
        }
        let left = (LINE_CYCLES as i32 - 7 - stolen as i32).max(0);
        if !self.wsync { self.run_cpu(left); }
        // sound: two audio clocks a line
        for _ in 0..2 {
            self.tia.sound_step();
            let mut s = self.tia.sound_level() as f32 / 30.0;
            if self.pokey_base != 0 { s = (s + self.pokey.sample() as f32 / 60.0) * 0.5; }
            self.snd_acc += crate::SAMPLE_RATE;
            while self.snd_acc >= 31_440 {
                self.snd_acc -= 31_440;
                if self.audio.len() < 48_000 { self.audio.push(s * 0.5); self.audio.push(s * 0.5); }
            }
        }
    }
    fn read_mem(&self, a: u16) -> u8 { read_mem(&self.ram, &self.rom, &self.cart_ram, self.kind, self.bank, a) }
}

/// Plain memory (no registers): RAM with its shadows, and the cartridge.
fn read_mem(ram: &[u8], rom: &[u8], cart_ram: &[u8], kind: Cart, bank: u8, a: u16) -> u8 {
    match a {
        0x0040..=0x00FF | 0x0140..=0x01FF => ram[(0x2000 + a) as usize - 0x1800],
        0x1800..=0x27FF => ram[(a - 0x1800) as usize],
        0x2800..=0x2FFF => ram[(a - 0x2000) as usize],
        0x4000..=0xFFFF => cart_read(rom, cart_ram, kind, bank, a),
        _ => 0,
    }
}
/// MARIA.s view of memory (its fetches have no side effects).
struct MariaMem<'a> { ram: &'a [u8], rom: &'a [u8], cart_ram: &'a [u8], kind: Cart, bank: u8 }
impl maria::Mem for MariaMem<'_> { fn fetch(&self, a: u16) -> u8 { read_mem(self.ram, self.rom, self.cart_ram, self.kind, self.bank, a) } }

impl cpu::Bus for A78 {
    fn read(&mut self, a: u16) -> u8 {
        if self.pokey_base != 0 && a >= self.pokey_base && a < self.pokey_base + 16 { return self.pokey.read((a - self.pokey_base) as u8); }
        match a {
            0x0000..=0x001F | 0x0100..=0x011F => self.tia.read(a),
            0x0028 | 0x0128 => if self.maria.vblank() { 0x80 } else { 0 },
            0x0280..=0x029F | 0x0480..=0x049F | 0x0580..=0x059F => {
                match a & 7 {
                    0 => self.swcha(), 1 => self.ctlswa, 2 => self.swchb(), 3 => self.ctlswb,
                    4 | 6 => { self.intflg &= !0x80; self.underflow = false; self.intim }
                    _ => { let v = self.intflg; self.intflg &= !0x80; v }
                }
            }
            _ => self.read_mem(a),
        }
    }
    fn write(&mut self, a: u16, v: u8) {
        if self.pokey_base != 0 && a >= self.pokey_base && a < self.pokey_base + 16 { self.pokey.write((a - self.pokey_base) as u8, v); return; }
        match a {
            0x0000..=0x001F | 0x0100..=0x011F => { if (0x15..=0x1A).contains(&(a & 0x3F)) { self.tia.write(a & 0x3F, v); } }
            0x0020..=0x003F | 0x0120..=0x013F => { if a & 0x1F == 0x04 { self.wsync = true; } else { self.maria.regs[(a & 0x1F) as usize] = v; } }
            0x0040..=0x00FF | 0x0140..=0x01FF => self.ram[(0x2000 + a) as usize - 0x1800] = v,
            0x0280..=0x029F | 0x0480..=0x049F | 0x0580..=0x059F => {
                if a & 0x14 == 0x14 { self.interval = match a & 3 { 0 => 1, 1 => 8, 2 => 64, _ => 1024 }; self.intim = v; self.timer_acc = 0; self.underflow = false; self.intflg &= !0x80; }
                else { match a & 3 { 0 => self.dra = v, 1 => self.ctlswa = v, 2 => self.drb = v, _ => self.ctlswb = v } }
            }
            0x1800..=0x27FF => self.ram[(a - 0x1800) as usize] = v,
            0x2800..=0x2FFF => self.ram[(a - 0x2000) as usize] = v,
            0x4000..=0xFFFF => self.cart_write(a, v),
            _ => {}
        }
    }
    fn elapse(&mut self, _cycles: u32) {}
}

const STATE_VERSION: u16 = 1;

impl Core for A78 {
    fn run_frame(&mut self) {
        self.inputs();
        loop {
            self.line();
            if self.maria.next_line(LINES) { break; }
        }
        self.frames += 1;
    }
    fn framebuffer(&self) -> &[u8] { &self.maria.fb }
    fn width(&self) -> usize { maria::W }
    fn height(&self) -> usize { maria::H }
    fn set_buttons(&mut self, b: u32) { self.buttons = b; }
    fn take_audio(&mut self, out: &mut Vec<f32>) { out.append(&mut self.audio); }
    fn save_ram(&self) -> &[u8] { &[] }
    fn load_save_ram(&mut self, _data: &[u8]) {}
    fn fps(&self) -> f64 { CLOCK / (LINE_CYCLES as f64 * LINES as f64) }
    fn set_render(&mut self, on: bool) { self.maria.skip = !on; }
    fn save_state(&self) -> Vec<u8> { crate::state::save_all("A78", STATE_VERSION, self) }
    fn load_state(&mut self, data: &[u8]) -> bool {
        let keep = self.save_state();
        if crate::state::load_all("A78", STATE_VERSION, self, data).is_ok() { return true; }
        let _ = crate::state::load_all("A78", STATE_VERSION, self, &keep);
        false
    }
    fn peek(&self, addr: u32) -> Option<u8> { if addr < 0x1000 { Some(self.ram[addr as usize]) } else { None } }
    fn poke(&mut self, addr: u32, val: u8) { if addr < 0x1000 { self.ram[addr as usize] = val; } }
    fn ra_console(&self) -> u32 { 51 }
    fn rom_region(&self) -> (usize, usize) { (self.rom.as_ptr() as usize, self.rom.len()) }
    fn rom_mut(&mut self) -> &mut [u8] { &mut self.rom }
    fn debug(&self) -> String {
        format!("pc={:04X} a={:02X} x={:02X} s={:02X} p={:02X} cart={:?} bank={} pokey={:04X} line={} ctrl={:02X} dpp={:02X}{:02X} intim={:02X} frames={}",
            self.cpu.pc, self.cpu.a, self.cpu.x, self.cpu.s, self.cpu.p, self.kind, self.bank, self.pokey_base, self.maria.line, self.maria.regs[0x1C], self.maria.regs[0x0C], self.maria.regs[0x10], self.intim, self.frames)
    }
}
