//! Atari Lynx: a 65C02 at 4 MHz inside Mikey, Suzy's sprite engine and maths, 64 KB of RAM, the
//! memory map register, and cartridges addressed through an 8-bit shifter and an 11-bit counter
//! (.lnx header or bare). No boot ROM is used: the console's boot code only decrypts the
//! cartridge's first frame with a public key and jumps to it, and that is done here directly
//! (the key is public; the ROM itself is not needed). BLL / "BS93" homebrew files load straight
//! into RAM. 160 x 102, turned for the games whose header says so.
//!
//! RetroAchievements layout (`peek`): $0000-$FFFF the 64 KB of RAM (console id 13).

pub mod cpu;
pub mod mikey;
pub mod suzy;

use crate::prelude::*;
use crate::{btn, Core};
use cpu::Cpu;
use mikey::Mikey;
use suzy::Suzy;

/// Master clock cycles per frame at the usual 60 Hz display (159 us x 105 lines).
const FRAME_CAP: u64 = 16_000_000 / 50;

/// The public modulus of the cartridge loader's encryption (51 bytes, most significant first).
const MODULUS: [u8; 51] = [
    0x35, 0xB5, 0xA3, 0x94, 0x28, 0x06, 0xD8, 0xA2, 0x26, 0x95, 0xD7, 0x71, 0xB2, 0x3C, 0xFD, 0x56, 0x1C, 0x4A, 0x19, 0xB6, 0xA3, 0xB0, 0x26, 0x00, 0x36, 0x5A,
    0x30, 0x6E, 0x3C, 0x4D, 0x63, 0x38, 0x1B, 0xD4, 0x1C, 0x13, 0x64, 0x89, 0x36, 0x4C, 0xF2, 0xBA, 0x2A, 0x58, 0xF4, 0xFE, 0xE1, 0xFD, 0xAC, 0x7E, 0x79,
];

crate::snap_struct!(Lynx { cpu, mikey, suzy, ram, mapctl, shifter, counter, strobe_was, buttons, sleep_until, now, frames });
pub struct Lynx {
    cpu: Cpu,
    mikey: Mikey,
    suzy: Suzy,
    ram: Vec<u8>,
    rom: Vec<u8>,
    bank0: Vec<u8>,
    bank1: Vec<u8>,
    shift: u32,
    mapctl: u8,
    shifter: u8,
    counter: u16,
    strobe_was: bool,
    rotate: u8,
    buttons: u32,
    sleep_until: u64,
    now: u64,
    frames: u64,
    fb_rot: Vec<u8>,
}

impl Lynx {
    pub fn new(data: Vec<u8>) -> Lynx {
        let mut rom = vec![0u8; 512];
        rom[0] = 0x40;                                   // an RTI for stray interrupts through the ROM vectors
        rom[0x1FA] = 0x00; rom[0x1FB] = 0xFE; rom[0x1FC] = 0x00; rom[0x1FD] = 0x02; rom[0x1FE] = 0x00; rom[0x1FF] = 0xFE;
        let mut m = Lynx { cpu: Cpu::new(), mikey: Mikey::new(), suzy: Suzy::new(), ram: vec![0; 0x10000], rom, bank0: Vec::new(), bank1: Vec::new(), shift: 10, mapctl: 0, shifter: 0, counter: 0, strobe_was: false, rotate: 0, buttons: 0, sleep_until: 0, now: 0, frames: 0, fb_rot: Vec::new() };
        let homebrew = data.len() > 10 && &data[6..10] == b"BS93";
        if homebrew {
            let load = (data[2] as u16) << 8 | data[3] as u16;
            let n = data.len() - 10;
            for i in 0..n { m.ram[(load as usize + i) & 0xFFFF] = data[10 + i]; }
            m.cpu.pc = load;
        } else {
            let (page0, page1, body) = if data.len() > 64 && &data[0..4] == b"LYNX" {
                m.rotate = data[58];
                (u16::from_le_bytes([data[4], data[5]]) as usize, u16::from_le_bytes([data[6], data[7]]) as usize, &data[64..])
            } else {
                let page = match data.len() { 0x20000 => 0x200, 0x40000 => 0x400, 0x80000 => 0x800, _ => 0x400 };
                (page, 0, &data[..])
            };
            m.shift = match page0 { 0x100 => 8, 0x200 => 9, 0x800 => 11, _ => 10 };
            let size0 = page0 * 256;
            m.bank0 = body[..size0.min(body.len())].to_vec();
            m.bank0.resize(size0.max(1), 0);
            if page1 != 0 { let size1 = page1 * 256; m.bank1 = body.get(size0..size0 + size1).map(|b| b.to_vec()).unwrap_or_default(); m.bank1.resize(size1, 0); }
            m.boot();
        }
        m.mikey.preset_display();
        m.cpu.s = 0xFF; m.cpu.p = 0x24;
        m
    }
    /// What the boot ROM does: decrypts the cartridge's first frame into $0200 and jumps there.
    fn boot(&mut self) {
        self.shifter = 0; self.counter = 0;
        let n0 = self.cart_read(0);
        let blocks = if n0 == 0 { 256 } else { 256 - n0 as usize };
        let mut input = Vec::with_capacity(blocks * 51);
        for _ in 0..blocks * 51 { input.push(self.cart_read(0)); }
        let out = decrypt(&input, blocks);
        for (i, b) in out.iter().enumerate() { self.ram[0x200 + i] = *b; }
        self.cpu.pc = 0x200;
    }
    fn cart_read(&mut self, bank: u8) -> u8 {
        let addr = ((self.shifter as usize) << self.shift) | (self.counter as usize & ((1 << self.shift) - 1));
        let v = if bank == 0 { self.bank0.get(addr % self.bank0.len().max(1)).copied().unwrap_or(0) } else if !self.bank1.is_empty() { self.bank1[addr % self.bank1.len()] } else { 0xFF };
        if !self.mikey.strobe { self.counter = (self.counter + 1) & 0x7FF; }
        v
    }
    fn cart_strobe(&mut self) {
        let strobe = self.mikey.strobe;
        if strobe { self.counter = 0; }
        if strobe && !self.strobe_was { self.shifter = (self.shifter << 1) | ((self.mikey.iodat >> 1) & 1); }
        self.strobe_was = strobe;
    }

    fn inputs(&mut self) {
        let b = self.buttons;
        let on = |m: u32| b & m != 0;
        let (mut up, mut down, mut left, mut right) = (on(btn::UP), on(btn::DOWN), on(btn::LEFT), on(btn::RIGHT));
        match self.rotate {
            1 => { let (u, d, l, r) = (up, down, left, right); up = r; down = l; left = u; right = d; }   // held with the left side up
            2 => { let (u, d, l, r) = (up, down, left, right); up = l; down = r; left = d; right = u; }
            _ => {}
        }
        // the register's layout: up 0x80, down 0x40, left 0x20, right 0x10, option 1 0x08, option 2 0x04, B 0x02, A 0x01
        let raw = (up as u8) << 7 | (down as u8) << 6 | (left as u8) << 5 | (right as u8) << 4 | ((on(btn::L) || on(btn::X)) as u8) << 3 | ((on(btn::R) || on(btn::Y)) as u8) << 2 | (on(btn::B) as u8) << 1 | on(btn::A) as u8;
        // Suzy's read swaps the directions unless the left-handed bit is set, so store them swapped
        self.suzy.joystick = (raw & 0x0F) | ((raw & 0x10) << 1) | ((raw & 0x20) >> 1) | ((raw & 0x40) << 1) | ((raw & 0x80) >> 1);
        self.suzy.switches = on(btn::START) as u8;
    }
    fn tick(&mut self, master: u32) {
        self.now += master as u64;
        let mut mk = core::mem::replace(&mut self.mikey, Mikey::new_empty());
        mk.update(master, &self.ram);
        self.mikey = mk;
    }
    fn step(&mut self) {
        if self.now < self.sleep_until && !self.mikey.irq() { let d = (self.sleep_until - self.now) as u32; self.tick(d.min(4000)); return; }
        if self.mikey.irq() {
            let mut cpu = core::mem::take(&mut self.cpu);
            let c = cpu.irq(self);
            self.cpu = cpu;
            if c > 0 { self.tick(c * 4); }
        }
        if self.cpu.waiting && !self.mikey.irq() { self.tick(64); return; }
        let mut cpu = core::mem::take(&mut self.cpu);
        let c = cpu.step(self);
        self.cpu = cpu;
        self.tick(c * 4);
    }
}

/// The loader decryption: each 51-byte block is raised to the third power modulo the public key,
/// its 50 low bytes are added into a running sum, byte by byte, and the sums are the plaintext.
pub fn decrypt(input: &[u8], blocks: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(blocks * 50);
    let mut acc = 0u8;
    for b in 0..blocks {
        let mut block = [0u8; 51];
        for i in 0..51 { block[i] = input[b * 51 + 50 - i]; }   // the file stores each block least significant first
        let sq = modmul(&block, &block);
        let cube = modmul(&block, &sq);
        for i in 1..51 { acc = acc.wrapping_add(cube[i]); out.push(acc); }
    }
    out
}
fn ge(a: &[u8; 51], b: &[u8; 51]) -> bool { for i in 0..51 { if a[i] != b[i] { return a[i] > b[i]; } } true }
fn sub(a: &mut [u8; 51], b: &[u8; 51]) { let mut borrow = 0i16; for i in (0..51).rev() { let d = a[i] as i16 - b[i] as i16 - borrow; a[i] = d as u8; borrow = if d < 0 { 1 } else { 0 }; } }
fn add(a: &mut [u8; 51], b: &[u8; 51]) -> bool { let mut carry = 0u16; for i in (0..51).rev() { let s = a[i] as u16 + b[i] as u16 + carry; a[i] = s as u8; carry = s >> 8; } carry != 0 }
fn dbl(a: &mut [u8; 51]) -> bool { let mut carry = 0u8; for i in (0..51).rev() { let v = (a[i] as u16) << 1 | carry as u16; a[i] = v as u8; carry = (v >> 8) as u8; } carry != 0 }
/// a * b mod MODULUS by doubling and adding, reducing at every step.
fn modmul(a: &[u8; 51], b: &[u8; 51]) -> [u8; 51] {
    let mut r = [0u8; 51];
    for i in 0..51 {
        for bit in (0..8).rev() {
            let c = dbl(&mut r);
            if c || ge(&r, &MODULUS) { sub(&mut r, &MODULUS); }
            if (a[i] >> bit) & 1 != 0 {
                let c = add(&mut r, b);
                if c || ge(&r, &MODULUS) { sub(&mut r, &MODULUS); }
            }
        }
    }
    r
}

impl Mikey { fn new_empty() -> Mikey { let mut m = Mikey::new(); m.fb = Vec::new(); m } }

impl cpu::Bus for Lynx {
    fn read(&mut self, a: u16) -> u8 {
        match a {
            0xFC00..=0xFCFF if self.mapctl & 1 == 0 => match a { 0xFCB2 => self.cart_read(0), 0xFCB3 => self.cart_read(1), _ => self.suzy.read(a) },
            0xFD00..=0xFDFF if self.mapctl & 2 == 0 => {
                if a == 0xFD8B { let v = self.mikey.read(a); return if self.mikey.iodir & 8 == 0 && self.mikey.rest() { v & !8 } else { v }; }
                self.mikey.read(a)
            }
            0xFE00..=0xFFF7 if self.mapctl & 4 == 0 => self.rom[(a - 0xFE00) as usize],
            0xFFF9 => self.mapctl & 0xF,
            0xFFFA..=0xFFFF if self.mapctl & 8 == 0 => self.rom[(a - 0xFE00) as usize],
            _ => self.ram[a as usize],
        }
    }
    fn write(&mut self, a: u16, v: u8) {
        match a {
            0xFC00..=0xFCFF if self.mapctl & 1 == 0 => self.suzy.write(a, v),
            0xFD00..=0xFDFF if self.mapctl & 2 == 0 => {
                let sleep = self.mikey.write(a, v);
                if a == 0xFD87 { self.cart_strobe(); }
                if sleep {
                    let mut suzy = core::mem::replace(&mut self.suzy, Suzy::new());
                    let cycles = suzy.paint_sprites(&mut self.ram);
                    self.suzy = suzy;
                    self.sleep_until = self.now + cycles as u64;
                }
            }
            0xFFF9 => self.mapctl = v,
            0xFE00..=0xFFFF if (a < 0xFFF8 && self.mapctl & 4 == 0) || (a >= 0xFFFA && self.mapctl & 8 == 0) => {}
            _ => self.ram[a as usize] = v,
        }
    }
}

const STATE_VERSION: u16 = 1;

impl Core for Lynx {
    fn run_frame(&mut self) {
        self.inputs();
        self.mikey.frame_done = false;
        let start = self.now;
        while !self.mikey.frame_done && self.now - start < FRAME_CAP { self.step(); }
        if self.rotate != 0 && !self.mikey.skip {
            // turn the picture for a vertical hold: 102 wide, 160 tall
            if self.fb_rot.len() != mikey::W * mikey::H * 4 { self.fb_rot = vec![0; mikey::W * mikey::H * 4]; }
            for y in 0..mikey::H { for x in 0..mikey::W {
                let (rx, ry) = if self.rotate == 1 { (y, mikey::W - 1 - x) } else { (mikey::H - 1 - y, x) };
                let s = (y * mikey::W + x) * 4; let d = (ry * mikey::H + rx) * 4;
                self.fb_rot[d..d + 4].copy_from_slice(&self.mikey.fb[s..s + 4]);
            } }
        }
        self.frames += 1;
    }
    fn framebuffer(&self) -> &[u8] { if self.rotate != 0 && !self.fb_rot.is_empty() { &self.fb_rot } else { &self.mikey.fb } }
    fn width(&self) -> usize { if self.rotate != 0 { mikey::H } else { mikey::W } }
    fn height(&self) -> usize { if self.rotate != 0 { mikey::W } else { mikey::H } }
    fn set_buttons(&mut self, b: u32) { self.buttons = b; }
    fn take_audio(&mut self, out: &mut Vec<f32>) { out.append(&mut self.mikey.audio_out); }
    fn save_ram(&self) -> &[u8] { &[] }
    fn load_save_ram(&mut self, _data: &[u8]) {}
    fn fps(&self) -> f64 { 16_000_000.0 / (16.0 * 159.0 * 105.0) }
    fn set_render(&mut self, on: bool) { self.mikey.skip = !on; }
    fn save_state(&self) -> Vec<u8> { crate::state::save_all("LNX", STATE_VERSION, self) }
    fn load_state(&mut self, data: &[u8]) -> bool {
        let keep = self.save_state();
        if crate::state::load_all("LNX", STATE_VERSION, self, data).is_ok() { return true; }
        let _ = crate::state::load_all("LNX", STATE_VERSION, self, &keep);
        false
    }
    fn peek(&self, addr: u32) -> Option<u8> { if addr < 0x10000 { Some(self.ram[addr as usize]) } else { None } }
    fn poke(&mut self, addr: u32, val: u8) { if addr < 0x10000 { self.ram[addr as usize] = val; } }
    fn ra_console(&self) -> u32 { 13 }
    fn rom_region(&self) -> (usize, usize) { (self.bank0.as_ptr() as usize, self.bank0.len()) }
    fn rom_mut(&mut self) -> &mut [u8] { &mut self.bank0 }
    fn debug(&self) -> String {
        format!("pc={:04X} a={:02X} s={:02X} p={:02X} wait={} mapctl={:02X} shifter={:02X} counter={:03X} flags={:02X} dispctl={:02X} t0={:02X}/{:02X} t2={:02X}/{:02X} sprgo={:02X} frames={}",
            self.cpu.pc, self.cpu.a, self.cpu.s, self.cpu.p, self.cpu.waiting, self.mapctl, self.shifter, self.counter, self.mikey.flags, self.mikey.dispctl, self.mikey.timers[0].bkup, self.mikey.timers[0].ctla, self.mikey.timers[2].bkup, self.mikey.timers[2].ctla, self.suzy.sprgo, self.frames)
    }
}
