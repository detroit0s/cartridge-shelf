//! Sega Master System and Game Gear: a Z80 at 3.58 MHz, the mode 4 video chip, the SN76489, 8 KB of
//! RAM, the Sega mapper (three 16 KB pages, optional cartridge RAM at 0x8000), the joypad ports and
//! the Game Gear's start button, stereo port and 160 x 144 window.
//!
//! RetroAchievements layout (`peek`): $0000-$1FFF the 8 KB of RAM (console ids 11 and 15).

pub mod psg;
pub mod vdp;
pub mod z80;

use crate::prelude::*;
use crate::{btn, Core, SAMPLE_RATE};
use psg::Psg;
use vdp::Vdp;
use z80::{Bus, Z80};

const CLOCK: u32 = 3_579_545;
const LINE_CYCLES: u32 = 228;

crate::snap_struct!(Sms { cpu, vdp, psg, ram, cart_ram, cart_ram_used, pages, ram_ctl, port_3f, gg, buttons, pause_was, line_acc, snd_acc, frames });
pub struct Sms {
    cpu: Z80,
    vdp: Vdp,
    psg: Psg,
    rom: Vec<u8>,
    ram: Vec<u8>,
    cart_ram: Vec<u8>,
    cart_ram_used: bool,
    pages: [u8; 3],
    ram_ctl: u8,
    port_3f: u8,
    gg: bool,
    buttons: u32,
    pause_was: bool,
    line_acc: i32,
    snd_acc: u64,
    frames: u64,
    audio: Vec<f32>,
}

impl Sms {
    pub fn new(mut rom: Vec<u8>, gg: bool) -> Sms {
        if rom.len() % 0x4000 == 512 { rom.drain(..512); }   // a copier header
        if rom.is_empty() { rom = vec![0; 0x4000]; }
        Sms {
            cpu: Z80::new(), vdp: Vdp::new(gg), psg: Psg::new(), rom, ram: vec![0; 0x2000], cart_ram: vec![0; 0x8000], cart_ram_used: false,
            pages: [0, 1, 2], ram_ctl: 0, port_3f: 0xFF, gg, buttons: 0, pause_was: false, line_acc: 0, snd_acc: 0, frames: 0, audio: Vec::with_capacity(4096),
        }
    }
    fn rom_byte(&self, page: u8, off: u16) -> u8 {
        let pages = (self.rom.len() / 0x4000).max(1);
        let p = page as usize % pages;
        self.rom[(p * 0x4000 + off as usize) % self.rom.len()]
    }
    fn step_cpu(&mut self) -> u32 {
        let mut cpu = core::mem::take(&mut self.cpu);
        let mut c = 0;
        if self.vdp.irq() { c += cpu.irq(self); }
        c += cpu.step(self);
        self.cpu = cpu;
        c
    }
    fn line(&mut self) {
        self.vdp.start_line();
        self.line_acc += LINE_CYCLES as i32;
        while self.line_acc > 0 {
            let c = self.step_cpu() as i32;
            self.line_acc -= c;
        }
        self.vdp.set_hcount(0);
        self.vdp.end_line();
        // sound: the samples this line is worth
        self.snd_acc += LINE_CYCLES as u64 * SAMPLE_RATE as u64;
        let n = (self.snd_acc / CLOCK as u64) as usize;
        self.snd_acc %= CLOCK as u64;
        if self.audio.len() < 48_000 { let gg = self.gg; self.psg.mix(n, &mut self.audio, gg); }
    }
}

impl Bus for Sms {
    fn read(&mut self, a: u16) -> u8 {
        match a >> 14 {
            0 => if a < 0x400 { self.rom_byte(0, a) } else { self.rom_byte(self.pages[0], a) },
            1 => self.rom_byte(self.pages[1], a & 0x3FFF),
            2 => if self.ram_ctl & 8 != 0 { self.cart_ram[((self.ram_ctl as usize & 4) << 12) | (a & 0x3FFF) as usize] } else { self.rom_byte(self.pages[2], a & 0x3FFF) },
            _ => self.ram[(a & 0x1FFF) as usize],
        }
    }
    fn write(&mut self, a: u16, v: u8) {
        match a >> 14 {
            2 => if self.ram_ctl & 8 != 0 { self.cart_ram[((self.ram_ctl as usize & 4) << 12) | (a & 0x3FFF) as usize] = v; self.cart_ram_used = true; },
            3 => {
                self.ram[(a & 0x1FFF) as usize] = v;
                match a {
                    0xFFFC => self.ram_ctl = v,
                    0xFFFD => self.pages[0] = v,
                    0xFFFE => self.pages[1] = v,
                    0xFFFF => self.pages[2] = v,
                    _ => {}
                }
            }
            _ => {}
        }
    }
    fn input(&mut self, port: u16) -> u8 {
        let p = (port & 0xFF) as u8;
        if self.gg && p < 7 {
            return match p {
                0 => (if self.buttons & btn::START != 0 { 0 } else { 0x80 }) | 0x40,   // start (active low), export console
                _ => 0xFF,
            };
        }
        match p & 0xC1 {
            0x40 => self.vdp.vcounter(),
            0x41 => self.vdp.hcounter(),
            0x80 => self.vdp.read_data(),
            0x81 => self.vdp.read_status(),
            0xC0 => {
                let b = self.buttons;
                let bit = |m: u32, n: u8| if b & m != 0 { 0 } else { 1 << n };
                bit(btn::UP, 0) | bit(btn::DOWN, 1) | bit(btn::LEFT, 2) | bit(btn::RIGHT, 3) | bit(btn::B, 4) | bit(btn::A, 5) | 0xC0
            }
            0xC1 => 0x3F | (self.port_3f & 0x80) | ((self.port_3f & 0x20) << 1),   // TH lines as written (an export console)
            _ => 0xFF,
        }
    }
    fn output(&mut self, port: u16, v: u8) {
        let p = (port & 0xFF) as u8;
        if self.gg && p < 7 { if p == 6 { self.psg.pan = v; } return; }
        match p & 0xC1 {
            0x00 => {}                         // memory control
            0x01 => self.port_3f = v,          // I/O control
            0x40 | 0x41 => self.psg.write(v),
            0x80 => self.vdp.write_data(v),
            0x81 => self.vdp.write_control(v),
            _ => {}
        }
    }
}

const STATE_VERSION: u16 = 1;

impl Core for Sms {
    fn run_frame(&mut self) {
        // the pause button: an NMI on its press (Master System); the Game Gear's start is a port bit
        let pause = !self.gg && self.buttons & btn::START != 0;
        if pause && !self.pause_was { self.cpu.nmi = true; }
        self.pause_was = pause;
        for _ in 0..vdp::LINES { self.line(); }
        self.frames += 1;
    }
    fn framebuffer(&self) -> &[u8] { &self.vdp.fb }
    fn width(&self) -> usize { self.vdp.width() }
    fn height(&self) -> usize { self.vdp.height() }
    fn set_buttons(&mut self, b: u32) { self.buttons = b; }
    fn take_audio(&mut self, out: &mut Vec<f32>) { out.append(&mut self.audio); }
    fn save_ram(&self) -> &[u8] { if self.cart_ram_used { &self.cart_ram } else { &[] } }
    fn load_save_ram(&mut self, data: &[u8]) { if !data.is_empty() { let n = data.len().min(self.cart_ram.len()); self.cart_ram[..n].copy_from_slice(&data[..n]); self.cart_ram_used = true; } }
    fn fps(&self) -> f64 { CLOCK as f64 / (LINE_CYCLES * vdp::LINES as u32) as f64 }
    fn set_render(&mut self, on: bool) { self.vdp.skip = !on; }
    fn save_state(&self) -> Vec<u8> { crate::state::save_all(if self.gg { "SGG" } else { "SMS" }, STATE_VERSION, self) }
    fn load_state(&mut self, data: &[u8]) -> bool {
        let tag = if self.gg { "SGG" } else { "SMS" };
        let keep = self.save_state();
        if crate::state::load_all(tag, STATE_VERSION, self, data).is_ok() { return true; }
        let _ = crate::state::load_all(tag, STATE_VERSION, self, &keep);
        false
    }
    fn peek(&self, addr: u32) -> Option<u8> { if addr < 0x2000 { Some(self.ram[addr as usize]) } else { None } }
    fn poke(&mut self, addr: u32, val: u8) { if addr < 0x2000 { self.ram[addr as usize] = val; } }
    fn ra_console(&self) -> u32 { if self.gg { 15 } else { 11 } }
    fn rom_region(&self) -> (usize, usize) { (self.rom.as_ptr() as usize, self.rom.len()) }
    fn rom_mut(&mut self) -> &mut [u8] { &mut self.rom }
    fn debug(&self) -> String {
        format!("pc={:04X} sp={:04X} af={:02X}{:02X} hl={:02X}{:02X} iff1={} im={} halted={} pages={:?} ramctl={:02X} vdp regs={:02X?} status={:02X} vcount={} frames={}",
            self.cpu.pc, self.cpu.sp, self.cpu.a, self.cpu.f, self.cpu.h, self.cpu.l, self.cpu.iff1, self.cpu.im, self.cpu.halted, self.pages, self.ram_ctl, &self.vdp.regs[..11], self.vdp.status, self.vdp.vcount, self.frames)
    }
}
