//! Bandai WonderSwan and WonderSwan Color: a V30MZ at 3.072 MHz, 64 KB of RAM, the display chip,
//! the four-channel sound with its DMA, the general DMA, the interrupt controller, the two timers,
//! the keypad, the real-time clock, the internal EEPROM holding the owner's name and the cartridge
//! (ROM banks through ports 0xC0-0xC3, SRAM or an EEPROM for saves as the ROM's footer says). No
//! BIOS is needed: the boot ROM only sets the ports up, which the reset does here.
//! Games made for the vertical hold (the footer says so) come out turned, 144 x 224.
//!
//! RetroAchievements layout (`peek`): $0000-$FFFF the 64 KB of RAM (console id 53).

pub mod gfx;
pub mod sound;
pub mod v30mz;

use crate::prelude::*;
use crate::{btn, Core, SAMPLE_RATE};
use gfx::Gfx;
use sound::Snd;
use v30mz::Cpu;

const CLOCK: u32 = 3_072_000;
const LINE_CYCLES: u32 = 256;

/// Boot-time port values (the real boot ROM leaves these); the index is the port.
const START_IO: &[(u8, u8)] = &[
    (0x02, 0x9D), (0x03, 0xBB), (0x07, 0x26), (0x08, 0xFE), (0x09, 0xDE), (0x0A, 0xF9), (0x0B, 0xFB), (0x0C, 0xDB), (0x0D, 0xD7), (0x0E, 0x7F), (0x0F, 0xF5),
    (0x14, 0x01), (0x16, 0x9E), (0x17, 0x9B), (0x1C, 0x99), (0x1D, 0xFD), (0x1E, 0xB7), (0x1F, 0xDF),
    (0x20, 0x30), (0x21, 0x57), (0x22, 0x75), (0x23, 0x76), (0x24, 0x15), (0x25, 0x73), (0x26, 0x77), (0x27, 0x77), (0x28, 0x20), (0x29, 0x75), (0x2A, 0x50), (0x2B, 0x36), (0x2C, 0x70), (0x2D, 0x67), (0x2E, 0x50), (0x2F, 0x77),
    (0x30, 0x57), (0x31, 0x54), (0x32, 0x75), (0x33, 0x77), (0x34, 0x75), (0x35, 0x17), (0x36, 0x37), (0x37, 0x73), (0x38, 0x50), (0x39, 0x57), (0x3A, 0x60), (0x3B, 0x77), (0x3C, 0x70), (0x3D, 0x77), (0x3E, 0x10), (0x3F, 0x73),
    (0x60, 0x0A), (0x6B, 0x0F), (0x8D, 0x1F), (0x9E, 0x03), (0xA0, 0x85), (0xA6, 0x4F), (0xA7, 0xFF), (0xB1, 0xDB), (0xB5, 0x40), (0xBC, 0x42), (0xBE, 0x83),
    (0xC0, 0x2F), (0xC1, 0x3F), (0xC2, 0xFF), (0xC3, 0xFF),
];

crate::snap_struct!(Ws {
    cpu, gfx, snd, ram, sram, eeprom, ieeprom, bank, sys_ctl, int_base, int_enable, int_status, key_which, key_latch, serial_ctl, serial_data,
    timer_ctl, hb_period, vb_period, hb_count, vb_count, dma_src, dma_dst, dma_len, dma_ctl, sdma_src, sdma_len, sdma_src0, sdma_len0, sdma_ctl, sdma_wait,
    ee_data, ee_addr, ee_cmd, cee_data, cee_addr, cee_cmd, rtc_cmd, rtc_buf, rtc_idx, rtc_secs, buttons, keys_were, line_acc, snd_acc, frames,
});
pub struct Ws {
    cpu: Cpu,
    gfx: Gfx,
    snd: Snd,
    rom: Vec<u8>,
    banks_mask: u32,
    ram: Vec<u8>,
    sram: Vec<u8>,
    eeprom: Vec<u8>,
    ieeprom: Vec<u8>,
    bank: [u8; 4],
    sys_ctl: u8,
    int_base: u8, int_enable: u8, int_status: u8,
    key_which: u8, key_latch: u8,
    serial_ctl: u8, serial_data: u8,
    timer_ctl: u8, hb_period: u16, vb_period: u16, hb_count: u16, vb_count: u16,
    dma_src: u32, dma_dst: u16, dma_len: u16, dma_ctl: u8,
    sdma_src: u32, sdma_len: u32, sdma_src0: u32, sdma_len0: u32, sdma_ctl: u8, sdma_wait: u8,
    ee_data: u16, ee_addr: u16, ee_cmd: u8,
    cee_data: u16, cee_addr: u16, cee_cmd: u8,
    rtc_cmd: u8, rtc_buf: [u8; 7], rtc_idx: u8, rtc_secs: f64,
    buttons: u32,
    keys_were: bool,
    line_acc: i32,
    snd_acc: u64,
    frames: u64,
    audio: Vec<f32>,
}

impl Ws {
    pub fn new(rom: Vec<u8>) -> Ws {
        let len = rom.len().max(0x10000);
        let mut size = 0x10000usize;
        while size < len { size *= 2; }
        let mut image = vec![0xFFu8; size];
        image[size - rom.len()..].copy_from_slice(&rom);
        let footer = &image[size - 10..];
        let save = footer[5];
        let vertical = footer[6] & 1 != 0;
        let sram = match save { 1 => 0x2000, 2 => 0x8000, 3 => 0x20000, 4 => 0x40000, 5 => 0x80000, _ => 0 };
        let eeprom = match save { 0x10 => 128, 0x20 => 2048, 0x50 => 1024, _ => 0 };
        let mut m = Ws {
            cpu: Cpu::new(), gfx: Gfx::new(vertical), snd: Snd::new(), rom: image, banks_mask: (size / 0x10000) as u32 - 1, ram: vec![0; 0x10000], sram: vec![0; sram], eeprom: vec![0; eeprom], ieeprom: vec![0; 0x400],
            bank: [0; 4], sys_ctl: 0, int_base: 0, int_enable: 0, int_status: 0, key_which: 0, key_latch: 0, serial_ctl: 0, serial_data: 0,
            timer_ctl: 0, hb_period: 0, vb_period: 0, hb_count: 0, vb_count: 0, dma_src: 0, dma_dst: 0, dma_len: 0, dma_ctl: 0,
            sdma_src: 0, sdma_len: 0, sdma_src0: 0, sdma_len0: 0, sdma_ctl: 0, sdma_wait: 0, ee_data: 0, ee_addr: 0, ee_cmd: 0, cee_data: 0, cee_addr: 0, cee_cmd: 0,
            rtc_cmd: 0, rtc_buf: [0; 7], rtc_idx: 0, rtc_secs: 0.0, buttons: 0, keys_were: false, line_acc: 0, snd_acc: 0, frames: 0, audio: Vec::with_capacity(4096),
        };
        m.init_ieeprom();
        m.reset();
        m
    }
    /// The owner's details the internal EEPROM holds: a name, a birthday, the rest blank.
    fn init_ieeprom(&mut self) {
        let name = b"CARTRIDGE";
        for (i, &ch) in name.iter().enumerate().take(16) {
            self.ieeprom[0x360 + i] = match ch { b' ' => 0, b'0'..=b'9' => ch - b'0' + 1, b'A'..=b'Z' => ch - b'A' + 0x0B, b'a'..=b'z' => ch - b'a' + 0x25, _ => 0 };
        }
        self.ieeprom[0x370] = 0x19; self.ieeprom[0x371] = 0x99;   // 1999
        self.ieeprom[0x372] = 0x01; self.ieeprom[0x373] = 0x01;   // January 1st
        self.ieeprom[0x374] = 1; self.ieeprom[0x375] = 3;         // sex, blood type
    }
    fn reset(&mut self) {
        self.cpu.reset();
        for b in self.ram.iter_mut() { *b = 0; }
        self.ram[0x75AC..0x75B4].copy_from_slice(&[0x41, 0x5F, 0x43, 0x31, 0x6E, 0x5F, 0x63, 0x31]);
        self.gfx = Gfx::new(self.gfx.vertical);
        self.snd = Snd::new();
        self.int_base = 0; self.int_enable = 0; self.int_status = 0;
        self.timer_ctl = 0; self.hb_count = 0; self.vb_count = 0;
        for &(p, v) in START_IO { if !matches!(p, 0xBA | 0xBB | 0xC4 | 0xC5) { self.out(p as u16, v); } }
        self.cpu.seg[v30mz::SS] = 0; self.cpu.r[v30mz::SP] = 0x2000;
    }

    // ---- interrupts
    fn raise(&mut self, bit: u8) { if self.int_enable & 1 << bit != 0 { self.int_status |= 1 << bit; } }
    fn int_check(&mut self) -> u32 {
        let p = self.int_status & self.int_enable;
        if p == 0 { return 0; }
        let bit = p.trailing_zeros() as u8;
        let mut cpu = core::mem::take(&mut self.cpu);
        let c = cpu.interrupt(self, self.int_base.wrapping_add(bit));
        self.cpu = cpu;
        c
    }

    // ---- keypad
    fn key_scan(&mut self) {
        let b = self.buttons;
        let on = |m: u32| b & m != 0;
        let mut latch = 0u8;
        let vertical = self.gfx.vertical;
        if self.key_which & 4 != 0 { latch |= (on(btn::START) as u8) << 1 | ((on(btn::A) || (vertical && on(btn::L))) as u8) << 2 | ((on(btn::B) || (vertical && on(btn::R))) as u8) << 3; }
        if self.key_which & 2 != 0 {
            latch |= if vertical { (on(btn::Y) as u8) | (on(btn::X) as u8) << 1 | (on(btn::A) as u8) << 2 | (on(btn::B) as u8) << 3 }
                     else { (on(btn::UP) as u8) | (on(btn::RIGHT) as u8) << 1 | (on(btn::DOWN) as u8) << 2 | (on(btn::LEFT) as u8) << 3 };
        }
        if self.key_which & 1 != 0 {
            latch |= if vertical { (on(btn::LEFT) as u8) | (on(btn::UP) as u8) << 1 | (on(btn::RIGHT) as u8) << 2 | (on(btn::DOWN) as u8) << 3 }
                     else { ((on(btn::X) || on(btn::R2)) as u8) | (on(btn::R) as u8) << 1 | ((on(btn::Y) || on(btn::L2)) as u8) << 2 | (on(btn::L) as u8) << 3 };
        }
        self.key_latch = latch;
    }

    // ---- DMA
    fn dma(&mut self) {
        if self.dma_ctl & 0x80 == 0 { return; }
        let dec = self.dma_ctl & 0x40 != 0;
        while self.dma_len > 0 {
            let v = self.read8(self.dma_src) as u16 | (self.read8(self.dma_src.wrapping_add(1)) as u16) << 8;
            let d = self.dma_dst as u32;
            self.write8(d, v as u8); self.write8(d.wrapping_add(1) & 0xFFFF, (v >> 8) as u8);
            if dec { self.dma_src = self.dma_src.wrapping_sub(2); self.dma_dst = self.dma_dst.wrapping_sub(2); } else { self.dma_src = self.dma_src.wrapping_add(2); self.dma_dst = self.dma_dst.wrapping_add(2); }
            self.dma_src &= 0xFFFFE;
            self.dma_len = self.dma_len.wrapping_sub(2);
        }
        self.dma_ctl &= !0x80;
    }
    /// Called twice a line (24 kHz): one sample of the sound DMA at its rate.
    fn sound_dma(&mut self) {
        if self.sdma_ctl & 0x80 == 0 { return; }
        if self.sdma_wait > 0 { self.sdma_wait -= 1; return; }
        self.sdma_wait = match self.sdma_ctl & 3 { 0 => 5, 1 => 3, 2 => 1, _ => 0 };
        let v = self.read8(self.sdma_src);
        if self.sdma_ctl & 0x10 != 0 { self.snd.write(0x95, v); } else { self.snd.write(0x89, v); }
        self.sdma_src = if self.sdma_ctl & 0x40 != 0 { self.sdma_src.wrapping_sub(1) } else { self.sdma_src.wrapping_add(1) } & 0xFFFFF;
        self.sdma_len = self.sdma_len.wrapping_sub(1) & 0xFFFFF;
        if self.sdma_len == 0 {
            if self.sdma_ctl & 8 != 0 { self.sdma_src = self.sdma_src0; self.sdma_len = self.sdma_len0; } else { self.sdma_ctl &= !0x80; }
        }
    }

    // ---- the clock
    fn rtc_fill(&mut self) {
        let total = self.rtc_secs.max(0.0) as u64;
        let (days, rem) = (total / 86400, total % 86400);
        let (hh, mm, ss) = (rem / 3600, rem % 3600 / 60, rem % 60);
        let z = days as i64 + 730_119;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = (doy - (153 * mp + 2) / 5 + 1) as u64;
        let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u64;
        let y = (yoe + era * 400 + if m <= 2 { 1 } else { 0 }) as u64;
        let bcd = |v: u64| (((v / 10) % 10) << 4 | v % 10) as u8;
        self.rtc_buf = [bcd(y % 100), bcd(m), bcd(d), ((days + 6) % 7) as u8, bcd(hh), bcd(mm), bcd(ss)];
        self.rtc_idx = 0;
    }

    // ---- ports
    fn inp(&mut self, port: u16) -> u8 {
        let p = port as u8;
        match p {
            0x00..=0x3F | 0x60 => self.gfx.read(p),
            0x40 => self.dma_src as u8, 0x41 => (self.dma_src >> 8) as u8, 0x42 => (self.dma_src >> 16) as u8 & 0xF,
            0x44 => self.dma_dst as u8, 0x45 => (self.dma_dst >> 8) as u8, 0x46 => self.dma_len as u8, 0x47 => (self.dma_len >> 8) as u8, 0x48 => self.dma_ctl,
            0x4A => self.sdma_src as u8, 0x4B => (self.sdma_src >> 8) as u8, 0x4C => (self.sdma_src >> 16) as u8 & 0xF,
            0x4E => self.sdma_len as u8, 0x4F => (self.sdma_len >> 8) as u8, 0x50 => (self.sdma_len >> 16) as u8 & 0xF, 0x52 => self.sdma_ctl,
            0x62 => self.sys_ctl,
            0x6A | 0x6B | 0x80..=0x9F => self.snd.read(p),
            0xA0 => 0x87,
            0xA2 => self.timer_ctl,
            0xA4 => self.hb_period as u8, 0xA5 => (self.hb_period >> 8) as u8, 0xA6 => self.vb_period as u8, 0xA7 => (self.vb_period >> 8) as u8,
            0xA8 => self.hb_count as u8, 0xA9 => (self.hb_count >> 8) as u8, 0xAA => self.vb_count as u8, 0xAB => (self.vb_count >> 8) as u8,
            0xB0 => self.int_base, 0xB2 => self.int_enable, 0xB6 => self.int_status,
            0xB1 => self.serial_data, 0xB3 => (self.serial_ctl & 0xC0) | 0x04,
            0xB5 => (self.key_which << 4) | self.key_latch,
            0xBA => self.ieeprom[((self.ee_addr as usize) << 1) & 0x3FF], 0xBB => self.ieeprom[(((self.ee_addr as usize) << 1) + 1) & 0x3FF],
            0xBC => self.ee_addr as u8, 0xBD => (self.ee_addr >> 8) as u8, 0xBE => Self::ee_status(self.ee_cmd),
            0xC0 => self.bank[0] | 0x20, 0xC1..=0xC3 => self.bank[(p - 0xC0) as usize],
            0xC4 => self.eeprom_read(0), 0xC5 => self.eeprom_read(1),
            0xC6 => self.cee_addr as u8, 0xC7 => (self.cee_addr >> 8) as u8, 0xC8 => Self::ee_status(self.cee_cmd),
            0xCA => self.rtc_cmd | 0x80,
            0xCB => { if self.rtc_cmd == 0x15 && (self.rtc_idx as usize) < 7 { let v = self.rtc_buf[self.rtc_idx as usize]; self.rtc_idx += 1; v } else { 0x80 } }
            0xC9 | 0xCC..=0xFF => 0xD1,
            _ => 0,
        }
    }
    fn ee_status(cmd: u8) -> u8 { if cmd & 0x20 != 0 { cmd | 2 } else if cmd & 0x10 != 0 { cmd | 1 } else { cmd | 3 } }
    fn eeprom_read(&self, hi: usize) -> u8 { if self.eeprom.is_empty() { 0 } else { self.eeprom[(((self.cee_addr as usize) << 1) + hi) & (self.eeprom.len() - 1)] } }
    fn out(&mut self, port: u16, v: u8) {
        let p = port as u8;
        match p {
            0x00..=0x3F | 0x60 => self.gfx.write(p, v),
            0x40 => self.dma_src = (self.dma_src & 0xFFF00) | (v & !1) as u32, 0x41 => self.dma_src = (self.dma_src & 0xF00FF) | (v as u32) << 8, 0x42 => self.dma_src = (self.dma_src & 0x0FFFF) | ((v & 0xF) as u32) << 16,
            0x44 => self.dma_dst = (self.dma_dst & 0xFF00) | (v & !1) as u16, 0x45 => self.dma_dst = (self.dma_dst & 0x00FF) | (v as u16) << 8,
            0x46 => self.dma_len = (self.dma_len & 0xFF00) | (v & !1) as u16, 0x47 => self.dma_len = (self.dma_len & 0x00FF) | (v as u16) << 8,
            0x48 => { self.dma_ctl = v & !0x3F; self.dma(); }
            0x4A => { self.sdma_src = (self.sdma_src & 0xFFF00) | v as u32; self.sdma_src0 = self.sdma_src; }
            0x4B => { self.sdma_src = (self.sdma_src & 0xF00FF) | (v as u32) << 8; self.sdma_src0 = self.sdma_src; }
            0x4C => { self.sdma_src = (self.sdma_src & 0x0FFFF) | ((v & 0xF) as u32) << 16; self.sdma_src0 = self.sdma_src; }
            0x4E => { self.sdma_len = (self.sdma_len & 0xFFF00) | v as u32; self.sdma_len0 = self.sdma_len; }
            0x4F => { self.sdma_len = (self.sdma_len & 0xF00FF) | (v as u32) << 8; self.sdma_len0 = self.sdma_len; }
            0x50 => { self.sdma_len = (self.sdma_len & 0x0FFFF) | ((v & 0xF) as u32) << 16; self.sdma_len0 = self.sdma_len; }
            0x52 => self.sdma_ctl = v & !0x20,
            0x62 => self.sys_ctl = v,
            0x6A | 0x6B | 0x80..=0x9F => self.snd.write(p, v),
            0xA2 => self.timer_ctl = v & 0xF,
            0xA4 => self.hb_period = (self.hb_period & 0xFF00) | v as u16, 0xA5 => { self.hb_period = (self.hb_period & 0xFF) | (v as u16) << 8; self.hb_count = self.hb_period; }
            0xA6 => self.vb_period = (self.vb_period & 0xFF00) | v as u16, 0xA7 => { self.vb_period = (self.vb_period & 0xFF) | (v as u16) << 8; self.vb_count = self.vb_period; }
            0xB0 => self.int_base = v,
            0xB2 => { self.int_enable = v; self.int_status &= v; }
            0xB6 => self.int_status &= !v,
            0xB1 => self.serial_data = v, 0xB3 => self.serial_ctl = v,
            0xB5 => { self.key_which = v >> 4; self.key_scan(); }
            0xBA => { let i = ((self.ee_addr as usize) << 1) & 0x3FF; self.ieeprom[i] = v; }
            0xBB => { let i = (((self.ee_addr as usize) << 1) + 1) & 0x3FF; self.ieeprom[i] = v; }
            0xBC => self.ee_addr = (self.ee_addr & 0xFF00) | v as u16, 0xBD => self.ee_addr = (self.ee_addr & 0xFF) | (v as u16) << 8, 0xBE => self.ee_cmd = v,
            0xC0 => self.bank[0] = v & 0xF, 0xC1..=0xC3 => self.bank[(p - 0xC0) as usize] = v,
            0xC4 | 0xC5 => if !self.eeprom.is_empty() { let i = (((self.cee_addr as usize) << 1) + (p - 0xC4) as usize) & (self.eeprom.len() - 1); self.eeprom[i] = v; },
            0xC6 => self.cee_addr = (self.cee_addr & 0xFF00) | v as u16, 0xC7 => self.cee_addr = (self.cee_addr & 0xFF) | (v as u16) << 8, 0xC8 => self.cee_cmd = v,
            0xCA => { self.rtc_cmd = v & 0x1F; if self.rtc_cmd == 0x15 { self.rtc_fill(); } else { self.rtc_idx = 0; } }
            0xCB => {}
            _ => {}
        }
    }

    // ---- memory
    #[inline(always)]
    fn rom_bank(&self, window: u32) -> u32 {
        (match window { 2 => self.bank[2] as u32, 3 => self.bank[3] as u32, w => ((self.bank[0] as u32) << 4) | w }) & self.banks_mask
    }
    fn read8(&mut self, a: u32) -> u8 {
        let a = a & 0xFFFFF;
        match a >> 16 {
            0 => self.ram[a as usize],
            1 => if self.sram.is_empty() { 0 } else { let i = ((a & 0xFFFF) | (self.bank[1] as u32) << 16) as usize & (self.sram.len() - 1); self.sram[i] },
            w => self.rom[(self.rom_bank(w) as usize) << 16 | (a & 0xFFFF) as usize],
        }
    }
    fn write8(&mut self, a: u32, v: u8) {
        let a = a & 0xFFFFF;
        match a >> 16 {
            0 => self.ram[a as usize] = v,
            1 => if !self.sram.is_empty() { let i = ((a & 0xFFFF) | (self.bank[1] as u32) << 16) as usize & (self.sram.len() - 1); self.sram[i] = v; },
            _ => {}
        }
    }

    // ---- timing
    fn run(&mut self, mut cycles: i32) {
        while cycles > 0 {
            let mut cpu = core::mem::take(&mut self.cpu);
            let mut c = cpu.step(self);
            self.cpu = cpu;
            c += self.int_check();
            cycles -= c as i32;
        }
    }
    fn timers(&mut self, vblank: bool) {
        if self.timer_ctl & 1 != 0 && self.hb_count != 0 {
            self.hb_count -= 1;
            if self.hb_count == 0 { self.raise(7); if self.timer_ctl & 2 != 0 { self.hb_count = self.hb_period; } }
        }
        if vblank && self.timer_ctl & 4 != 0 && self.vb_count != 0 {
            self.vb_count -= 1;
            if self.vb_count == 0 { self.raise(5); if self.timer_ctl & 8 != 0 { self.vb_count = self.vb_period; } }
        }
    }
    fn line(&mut self) {
        let vblank = self.gfx.start_line(&self.ram);
        if vblank { self.raise(6); }
        self.timers(vblank);
        self.run(128);
        self.sound_dma();
        self.run(96);
        if self.gfx.end_line() { self.raise(4); }
        self.sound_dma();
        self.run(32);
        self.snd_acc += LINE_CYCLES as u64 * SAMPLE_RATE as u64;
        let n = (self.snd_acc / CLOCK as u64) as usize;
        self.snd_acc %= CLOCK as u64;
        if self.audio.len() < 48_000 { self.snd.mix(n, &self.ram, &mut self.audio); }
    }
}

impl v30mz::Bus for Ws {
    fn read8(&mut self, a: u32) -> u8 { Ws::read8(self, a) }
    fn write8(&mut self, a: u32, v: u8) { Ws::write8(self, a, v) }
    fn in8(&mut self, port: u16) -> u8 { self.inp(port) }
    fn out8(&mut self, port: u16, v: u8) { self.out(port, v) }
}

const STATE_VERSION: u16 = 1;

impl Core for Ws {
    fn run_frame(&mut self) {
        let pressed = self.buttons & (btn::A | btn::B | btn::X | btn::Y | btn::L | btn::R | btn::L2 | btn::R2 | btn::START | btn::UP | btn::DOWN | btn::LEFT | btn::RIGHT) != 0;
        if pressed { self.raise(1); }
        self.keys_were = pressed;
        let lines = self.gfx.total_lines();
        for _ in 0..lines { self.line(); }
        self.frames += 1;
    }
    fn framebuffer(&self) -> &[u8] { &self.gfx.fb }
    fn width(&self) -> usize { self.gfx.width() }
    fn height(&self) -> usize { self.gfx.height() }
    fn set_buttons(&mut self, b: u32) { self.buttons = b; }
    fn take_audio(&mut self, out: &mut Vec<f32>) { out.append(&mut self.audio); }
    fn save_ram(&self) -> &[u8] { if !self.sram.is_empty() { &self.sram } else { &self.eeprom } }
    fn load_save_ram(&mut self, data: &[u8]) {
        let target = if !self.sram.is_empty() { &mut self.sram } else { &mut self.eeprom };
        let n = data.len().min(target.len());
        target[..n].copy_from_slice(&data[..n]);
    }
    fn fps(&self) -> f64 { CLOCK as f64 / (LINE_CYCLES as f64 * self.gfx.total_lines() as f64) }
    fn set_render(&mut self, on: bool) { self.gfx.skip = !on; }
    fn set_time(&mut self, secs: f64) { self.rtc_secs = secs; }
    fn save_state(&self) -> Vec<u8> { crate::state::save_all("WS", STATE_VERSION, self) }
    fn load_state(&mut self, data: &[u8]) -> bool {
        let keep = self.save_state();
        if crate::state::load_all("WS", STATE_VERSION, self, data).is_ok() { return true; }
        let _ = crate::state::load_all("WS", STATE_VERSION, self, &keep);
        false
    }
    fn peek(&self, addr: u32) -> Option<u8> { if addr < 0x10000 { Some(self.ram[addr as usize]) } else { None } }
    fn poke(&mut self, addr: u32, val: u8) { if addr < 0x10000 { self.ram[addr as usize] = val; } }
    fn ra_console(&self) -> u32 { 53 }
    fn rom_region(&self) -> (usize, usize) { (self.rom.as_ptr() as usize, self.rom.len()) }
    fn rom_mut(&mut self) -> &mut [u8] { &mut self.rom }
    fn debug(&self) -> String {
        format!("cs:ip={:04X}:{:04X} ax={:04X} sp={:04X} flags={:04X} halted={} int base={:02X} en={:02X} st={:02X} banks={:02X?} line={} ctl={:02X} vmode={:02X} vertical={} frames={}",
            self.cpu.seg[v30mz::CS], self.cpu.ip, self.cpu.r[0], self.cpu.r[4], self.cpu.flags, self.cpu.halted, self.int_base, self.int_enable, self.int_status, self.bank, self.gfx.line, self.gfx.regs[0], self.gfx.vmode, self.gfx.vertical, self.frames)
    }
}
