//! SNK Neo Geo Pocket and Neo Geo Pocket Color: a TLCS-900/H at 6.144 MHz, a Z80 at half that for
//! the sound, the K1GE / K2GE graphics, the T6W28 sound chip with two DACs, four 8-bit timers,
//! the interrupt controller, four DMA channels, the real-time clock, 16 KB of RAM (the top 4 KB
//! shared with the Z80), cartridges of up to 4 MB that are flash memory (games save by writing
//! into them), and the console's BIOS replaced by high-level stubs at its real entry points.
//!
//! RetroAchievements layout (`peek`): $0000-$3FFF the 16 KB of RAM (console id 14).

pub mod gfx;
pub mod sound;
pub mod tlcs900;

use crate::prelude::*;
use crate::sms::z80::{self, Z80};
use crate::{btn, Core, SAMPLE_RATE};
use gfx::Gfx;
use sound::T6w28;
use tlcs900::{Cpu, Sz};

const CLOCK: u32 = 6_144_000;
const LINE_CYCLES: u32 = 515;
/// The user interrupt vectors in RAM: index * 4 from here (18 of them).
const VECTORS: u32 = 0x6FB8;
const DEFAULT_HANDLER: u32 = 0x00FF23DF;

crate::snap_struct!(Ngp {
    cpu, z80, gfx, snd, ram, trun, t01mod, t23mod, tffcr, trdc, treg, tcount, tbase, tick_acc, prio, pending, hdma_vec, sc0buf,
    dma_s, dma_d, dma_c, dma_m, z80_on, comm, z80_irq, z80_acc, comm_status, flash_cmd, flash_status, blocks, buttons, line_acc, snd_acc, frames, rtc_secs,
});
pub struct Ngp {
    cpu: Cpu,
    z80: Z80,
    gfx: Gfx,
    snd: T6w28,
    rom: Vec<u8>,
    bios: Vec<u8>,
    ram: Vec<u8>,
    colour: bool,
    // timers
    trun: u8, t01mod: u8, t23mod: u8, tffcr: u8, trdc: u8,
    treg: [u8; 4], tcount: [u8; 4], tbase: u32, tick_acc: u32,
    // interrupts
    prio: [u8; 11],
    pending: u32,
    hdma_vec: [u8; 4],
    sc0buf: u8,
    // DMA
    dma_s: [u32; 4], dma_d: [u32; 4], dma_c: [u16; 4], dma_m: [u8; 4],
    // the Z80 side
    z80_on: bool,
    comm: u8,
    z80_irq: bool,
    z80_acc: i32,
    comm_status: u8,
    // flash
    flash_cmd: bool,
    flash_status: bool,
    blocks: Vec<u32>,
    flash_dirty: bool,
    save: Vec<u8>,
    buttons: u32,
    line_acc: i32,
    snd_acc: u64,
    frames: u64,
    rtc_secs: f64,
    audio: Vec<f32>,
}

/// BIOS entry points (index in the SWI 1 table at 0xFFFE00, address).
const BIOS_TABLE: [u32; 27] = [
    0xFF27A2, 0xFF1030, 0xFF1440, 0xFF12B4, 0xFF1222, 0xFF8D8A, 0xFF6FD8, 0xFF7042, 0xFF7082, 0xFF149B, 0xFF1033, 0xFF1487, 0xFF731F, 0xFF70CA, 0xFF17C4, 0xFF1032,
    0xFF2BBD, 0xFF2C0C, 0xFF2C44, 0xFF2C86, 0xFF2CB4, 0xFF2D27, 0xFF2D33, 0xFF2D3A, 0xFF2D4E, 0xFF2D6C, 0xFF2D85,
];

impl Ngp {
    pub fn new(rom: Vec<u8>) -> Ngp {
        let rom = if rom.len() < 0x40 { let mut r = rom; r.resize(0x40, 0); r } else { rom };
        let colour = rom[0x23] == 0x10;
        let mut bios = vec![0x1Fu8; 0x10000];
        bios[0x23DF] = 0x07;                       // RETI: the default interrupt handler
        bios[0xFFFE] = 0x68; bios[0xFFFF] = 0xFE;  // JR -2
        for (i, a) in BIOS_TABLE.iter().enumerate() { bios[0xFE00 + i * 4..0xFE04 + i * 4].copy_from_slice(&a.to_le_bytes()); }
        let mut m = Ngp {
            cpu: Cpu::new(), z80: Z80::new(), gfx: Gfx::new(), snd: T6w28::new(), rom, bios, ram: vec![0; 0x4000], colour,
            trun: 0, t01mod: 0, t23mod: 0, tffcr: 0, trdc: 0, treg: [0; 4], tcount: [0; 4], tbase: 0, tick_acc: 0,
            prio: [0; 11], pending: 0, hdma_vec: [0; 4], sc0buf: 0, dma_s: [0; 4], dma_d: [0; 4], dma_c: [0; 4], dma_m: [0; 4],
            z80_on: false, comm: 0, z80_irq: false, z80_acc: 0, comm_status: 0, flash_cmd: false, flash_status: false, blocks: Vec::new(), flash_dirty: false, save: Vec::new(),
            buttons: 0, line_acc: 0, snd_acc: 0, frames: 0, rtc_secs: 0.0, audio: Vec::with_capacity(4096),
        };
        m.reset();
        m
    }
    fn reset(&mut self) {
        let colour = self.colour;
        self.gfx.reset(colour);
        self.z80 = Z80::new(); self.z80_on = false; self.z80_irq = false;
        self.trun = 0; self.t01mod = 0; self.t23mod = 0; self.trdc = 0; self.tffcr = 0; self.tcount = [0; 4]; self.hdma_vec = [0; 4]; self.pending = 0; self.prio = [0; 11];
        self.prio[0] = 0x02; self.prio[1] = 0x32;
        self.dma_s = [0; 4]; self.dma_d = [0; 4]; self.dma_c = [0; 4]; self.dma_m = [0; 4];
        for b in self.ram.iter_mut() { *b = 0; }
        let start_pc = u32::from_le_bytes([self.rom[0x1C], self.rom[0x1D], self.rom[0x1E], self.rom[0x1F]]);
        let w32 = |ram: &mut Vec<u8>, a: usize, v: u32| ram[a - 0x4000..a - 0x3FFC].copy_from_slice(&v.to_le_bytes());
        w32(&mut self.ram, 0x6C00, start_pc);
        self.ram[0x6C55 - 0x4000] = 1; self.ram[0x6C58 - 0x4000] = 1; self.ram[0x6C59 - 0x4000] = (self.rom.len() > 0x200000) as u8;
        self.ram[0x6F80 - 0x4000] = 0xFF; self.ram[0x6F81 - 0x4000] = 0x03;   // battery
        self.ram[0x6F84 - 0x4000] = 0x40; self.ram[0x6F85 - 0x4000] = 0; self.ram[0x6F86 - 0x4000] = 0;
        self.ram[0x6F87 - 0x4000] = 1;                                         // English
        let mode = if colour { 0x10 } else { 0x00 };
        self.ram[0x6F91 - 0x4000] = mode; self.ram[0x6F95 - 0x4000] = mode;
        for i in 0..18 { w32(&mut self.ram, VECTORS as usize + i * 4, DEFAULT_HANDLER); }
        self.gfx.write(0x8400, 0xFF); self.gfx.write(0x8402, 0x80);
        let mut cpu = Cpu::new();
        cpu.pc = start_pc & 0xFFFFFF;
        cpu.regs[16] = 0xFF23C3; cpu.regs[17] = 0xFF23DF; cpu.regs[18] = 0x006480; cpu.regs[19] = 0x6C00;
        self.cpu = cpu;
    }

    // ---- interrupts
    fn irq_prio(&self, index: u8) -> u8 {
        match index { 5 => self.prio[1] & 7, 6 => (self.prio[1] >> 4) & 7, 7 => self.prio[3] & 7, 8 => (self.prio[3] >> 4) & 7, 9 => self.prio[4] & 7, 10 => (self.prio[4] >> 4) & 7, 11 => self.prio[7] & 7, 12 => (self.prio[7] >> 4) & 7, 0..=3 => 6, _ => 0 }
    }
    fn int_check(&mut self) {
        if self.pending == 0 { return; }
        let iff = self.cpu.iff();
        for index in 0..18u8 {
            if self.pending & 1 << index == 0 { continue; }
            let p = self.irq_prio(index);
            if p == 0 || p == 7 || iff > p { continue; }
            self.pending &= !(1 << index);
            let vector = self.read32(VECTORS + index as u32 * 4);
            let mut cpu = core::mem::take(&mut self.cpu);
            cpu.interrupt(self, vector, p);
            self.cpu = cpu;
            return;
        }
    }
    fn set_interrupt(&mut self, index: u8) { self.pending |= 1 << index; }
    /// A hardware event: starts a DMA channel waiting on it, or raises the interrupt.
    fn event(&mut self, index: u8, vector: u8) {
        for ch in 0..4 { if self.hdma_vec[ch] == vector { self.dma_update(ch); return; } }
        self.set_interrupt(index);
    }
    fn dma_update(&mut self, ch: usize) {
        let mode = (self.dma_m[ch] >> 2) & 7;
        let sz = match self.dma_m[ch] & 3 { 0 => Some(Sz::B), 1 => Some(Sz::W), 2 => Some(Sz::L), _ => None };
        if self.dma_c[ch] == 0 { return; }
        if let Some(sz) = sz {
            let step = match sz { Sz::B => 1, Sz::W => 2, Sz::L => 4 };
            let (s, d) = (self.dma_s[ch], self.dma_d[ch]);
            let mut copy = |m: &mut Ngp| { let v = m.load(s, sz); m.store(d, sz, v); };
            match mode {
                0 => { copy(self); self.dma_d[ch] = d.wrapping_add(step); }
                1 => { copy(self); self.dma_d[ch] = d.wrapping_sub(step); }
                2 => { copy(self); self.dma_s[ch] = s.wrapping_add(step); }
                3 => { copy(self); self.dma_s[ch] = s.wrapping_sub(step); }
                4 => copy(self),
                5 => self.dma_s[ch] = s.wrapping_add(1),
                _ => {}
            }
        }
        self.dma_c[ch] -= 1;
        if self.dma_c[ch] == 0 {
            let vector = self.read32(VECTORS + (14 + ch as u32) * 4);
            let mut cpu = core::mem::take(&mut self.cpu);
            cpu.interrupt(self, vector, 7);
            self.cpu = cpu;
            self.hdma_vec[ch] = 0;
        }
    }
    fn load(&mut self, a: u32, sz: Sz) -> u32 { match sz { Sz::B => self.read8(a) as u32, Sz::W => self.read16(a) as u32, Sz::L => self.read32(a) } }
    fn store(&mut self, a: u32, sz: Sz, v: u32) { match sz { Sz::B => self.write8(a, v as u8), Sz::W => self.write16(a, v as u16), Sz::L => self.write32(a, v) } }
    fn read8(&mut self, a: u32) -> u8 { <Self as tlcs900::Bus>::read8(self, a) }
    fn read16(&mut self, a: u32) -> u16 { <Self as tlcs900::Bus>::read16(self, a) }
    fn read32(&mut self, a: u32) -> u32 { <Self as tlcs900::Bus>::read32(self, a) }
    fn write8(&mut self, a: u32, v: u8) { <Self as tlcs900::Bus>::write8(self, a, v) }
    fn write16(&mut self, a: u32, v: u16) { <Self as tlcs900::Bus>::write16(self, a, v) }
    fn write32(&mut self, a: u32, v: u32) { <Self as tlcs900::Bus>::write32(self, a, v) }

    // ---- timers
    fn tick_timer(&mut self, i: usize) {
        if self.trun & 1 << i == 0 { return; }
        self.tcount[i] = self.tcount[i].wrapping_add(1);
        if self.treg[i] != 0 && self.tcount[i] == self.treg[i] {
            self.tcount[i] = 0;
            match i {
                0 => { self.event(7, 0x10); if (self.t01mod >> 2) & 3 == 0 { self.tick_timer(1); } }
                1 => self.event(8, 0x11),
                2 => { self.event(9, 0x12); if (self.t23mod >> 2) & 3 == 0 { self.tick_timer(3); } }
                _ => { self.z80_irq = true; self.event(10, 0x13); }
            }
        }
    }
    fn timers(&mut self, cycles: u32) {
        self.tick_acc += cycles;
        while self.tick_acc >= 32 {
            self.tick_acc -= 32;
            self.tbase = self.tbase.wrapping_add(1);
            let b = self.tbase;
            let (t1, t4, t16, t256, half) = (b % 8 == 0, b % 32 == 0, b % 128 == 0, b % 2048 == 0, b % 4 == 0);
            if match self.t01mod & 3 { 1 => t1, 2 => t4, 3 => t16, _ => false } { self.tick_timer(0); }
            if match (self.t01mod >> 2) & 3 { 1 => t1, 2 => t16, 3 => t256, _ => false } { self.tick_timer(1); }
            if match self.t23mod & 3 { 1 => half, 2 => t4, 3 => t16, _ => false } { self.tick_timer(2); }
            if match (self.t23mod >> 2) & 3 { 1 => t1, 2 => t16, 3 => t256, _ => false } { self.tick_timer(3); }
        }
    }

    // ---- the on-chip registers at 0x00-0xFF
    fn io_read(&mut self, a: u32) -> u8 {
        match a {
            0x20..=0x29 => if a == 0x29 { self.trdc } else { 0x04 },
            0x50 => self.sc0buf,
            0x71 => ((self.pending >> 5 & 1) << 3 | (self.pending >> 6 & 1) << 7) as u8,
            0x73 => ((self.pending >> 7 & 1) << 3 | (self.pending >> 8 & 1) << 7) as u8,
            0x74 => ((self.pending >> 9 & 1) << 3 | (self.pending >> 10 & 1) << 7) as u8,
            0x77 => ((self.pending >> 11 & 1) << 3 | (self.pending >> 12 & 1) << 7) as u8,
            0x91..=0x97 => self.rtc(a as u8 - 0x91),
            0xBC => self.comm,
            _ => 0,
        }
    }
    fn io_write(&mut self, a: u32, v: u8) {
        match a {
            0x20 => { for i in 0..4 { if v & 1 << i == 0 { self.tcount[i] = 0; } } self.trun = v; }
            0x22 => self.treg[0] = v, 0x23 => self.treg[1] = v, 0x26 => self.treg[2] = v, 0x27 => self.treg[3] = v,
            0x24 => self.t01mod = v, 0x25 => self.tffcr = v & 0x33, 0x28 => self.t23mod = v, 0x29 => self.trdc = v & 3,
            0x50 => self.sc0buf = v,
            0x70..=0x7A => {
                self.prio[(a - 0x70) as usize] = v;
                let clear = |m: &mut Ngp, lo: u8, hi: u8| { if v & 8 == 0 { m.pending &= !(1 << lo); } if v & 0x80 == 0 { m.pending &= !(1 << hi); } };
                match a { 0x71 => clear(self, 5, 6), 0x73 => clear(self, 7, 8), 0x74 => clear(self, 9, 10), 0x77 => clear(self, 11, 12), _ => {} }
            }
            0x7C..=0x7F => self.hdma_vec[(a - 0x7C) as usize] = v,
            0xA0 => if !self.z80_on { self.snd.write_right(v); },
            0xA1 => if !self.z80_on { self.snd.write_left(v); },
            0xA2 => if !self.z80_on { self.snd.dac_l = v; },
            0xA3 => if !self.z80_on { self.snd.dac_r = v; },
            0xB2 => self.comm_status = v & 1,
            0xB8 => { if v == 0x55 { self.snd.enabled = true; } else if v == 0xAA { self.snd.enabled = false; } }
            0xB9 => { if v == 0x55 { self.z80_on = true; } else if v == 0xAA { self.z80_on = false; self.z80 = Z80::new(); } }
            0xBA => self.z80.nmi = true,
            0xBC => self.comm = v,
            _ => {}
        }
    }
    fn rtc(&self, i: u8) -> u8 {
        // seconds since 2000-01-01 (local) to BCD fields
        let total = self.rtc_secs.max(0.0) as u64;
        let (days, rem) = (total / 86400, total % 86400);
        let (hh, mm, ss) = (rem / 3600, rem % 3600 / 60, rem % 60);
        // civil from days (2000-01-01 was a Saturday, weekday 6)
        let z = days as i64 + 730_119;   // days since 0000-03-01 reckoning
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = (doy - (153 * mp + 2) / 5 + 1) as u64;
        let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u64;
        let y = (yoe + era * 400 + if m <= 2 { 1 } else { 0 }) as u64;
        let bcd = |v: u64| (((v / 10) % 10) << 4 | v % 10) as u8;
        let wday = ((days + 6) % 7) as u8;
        match i { 0 => bcd(y % 100), 1 => bcd(m), 2 => bcd(d), 3 => bcd(hh), 4 => bcd(mm), 5 => bcd(ss), _ => (((y % 100) % 4) as u8) << 4 | wday }
    }

    // ---- flash
    fn flash_record(&mut self, addr: u32) {
        let block = addr & 0xFFFF00;
        if let Err(i) = self.blocks.binary_search(&block) { self.blocks.insert(i, block); }
        self.flash_dirty = true;
    }
    fn rom_offset(&self, a: u32) -> Option<usize> {
        match a {
            0x200000..=0x3FFFFF => Some((a - 0x200000) as usize),
            0x800000..=0x9FFFFF => Some((a - 0x800000) as usize + 0x200000),
            _ => None,
        }.filter(|o| *o < self.rom.len())
    }
    fn build_save(&mut self) {
        let mut out = Vec::with_capacity(8 + self.blocks.len() * 260);
        out.extend_from_slice(b"NGPF");
        out.extend_from_slice(&(self.blocks.len() as u32).to_le_bytes());
        for &b in &self.blocks {
            out.extend_from_slice(&b.to_le_bytes());
            match self.rom_offset(b) { Some(o) if o + 256 <= self.rom.len() => out.extend_from_slice(&self.rom[o..o + 256]), _ => out.extend_from_slice(&[0xFF; 256]) }
        }
        self.save = out;
        self.flash_dirty = false;
    }

    // ---- the BIOS stubs
    fn bios_call(&mut self, cpu: &mut Cpu, addr: u32) -> bool {
        match addr {
            0xFF27A2 => { cpu.halted = true; return true; }                                   // SHUTDOWN
            0xFF1440 => {                                                                      // RTCGET
                let p = cpu.reg(0x3C, Sz::L);
                if p < 0xC000 { for i in 0..7 { let v = self.rtc(i); self.write8(p + i as u32, v); } }
            }
            0xFF1222 => {                                                                      // INTLVSET
                let level = cpu.reg(0x35, Sz::B) as u8 & 7; let idx = cpu.reg(0x34, Sz::B) as u8;
                let slot: Option<(usize, bool)> = match idx { 0 => Some((0, false)), 1 => Some((1, true)), 2 => Some((3, false)), 3 => Some((3, true)), 4 => Some((4, false)), 5 => Some((4, true)), 6 => Some((9, false)), 7 => Some((9, true)), 8 => Some((10, false)), 9 => Some((10, true)), _ => None };
                if let Some((r, hi)) = slot { self.prio[r] = if hi { (self.prio[r] & 0x0F) | level << 4 } else { (self.prio[r] & 0xF0) | level }; }
            }
            0xFF6FD8 => {                                                                      // FLASHWRITE
                let base = if cpu.reg(0x30, Sz::B) == 1 { 0x800000 } else { 0x200000 };
                let src = cpu.reg(0x3C, Sz::L); let dst = cpu.reg(0x38, Sz::L) + base; let count = cpu.reg(0x34, Sz::W);
                for i in 0..count * 256 {
                    let v = self.read8(src + i);
                    if let Some(o) = self.rom_offset(dst + i) { self.rom[o] = v; }
                }
                for i in 0..count { self.flash_record(dst + i * 256); }
                cpu.set_reg(0x30, Sz::B, 0);
            }
            0xFF7082 => {                                                                      // FLASHERS
                let bank = cpu.reg(0x30, Sz::B); let block = cpu.reg(0x35, Sz::B);
                if (self.rom.len() & !0x1FFF) == 0x200000 && bank == 0 && block == 31 {
                    for a in (0x3F0000..0x3F8000u32).step_by(256) { if let Some(o) = self.rom_offset(a) { for b in &mut self.rom[o..o + 256] { *b = 0xFF; } } self.flash_record(a); }
                }
                cpu.set_reg(0x30, Sz::B, 0);
            }
            0xFF7042 | 0xFF149B | 0xFF1487 | 0xFF70CA | 0xFF2BBD | 0xFF2C86 => cpu.set_reg(0x30, Sz::B, 0),   // FLASHALLERS, ALARMSET, ALARMDOWNSET, FLASHPROTECT, COMINIT, COMCREATEDATA
            0xFF2CB4 => cpu.set_reg(0x30, Sz::B, 1),                                           // COMGETDATA: nothing received
            0xFF2D27 => self.comm_status = 0,                                                  // COMONRTS
            0xFF2D33 => self.comm_status = 1,                                                  // COMOFFRTS
            0xFF2D3A | 0xFF2D4E => cpu.set_reg(0x30, Sz::W, 0),                                // COMSENDSTATUS, COMRECIVESTATUS
            0xFF2D6C => { let n = cpu.reg(0x35, Sz::B); let p = cpu.reg(0x3C, Sz::L); cpu.set_reg(0x3C, Sz::L, p + n); cpu.set_reg(0x35, Sz::B, 0); }   // COMCREATEBUFDATA
            _ => {}                                                                            // CLOCKGEARSET, SYSFONTSET (no font), GEMODESET, the comms starts, unknown: RET
        }
        false
    }

    // ---- the Z80
    fn run_z80(&mut self, cycles: u32) {
        if !self.z80_on { self.z80_acc = 0; return; }
        self.z80_acc += cycles as i32;
        while self.z80_acc > 0 {
            let mut z = core::mem::take(&mut self.z80);
            let mut to_tlcs = false;
            let c = {
                let mut side = Z80Side { ram: &mut self.ram[0x3000..0x4000], snd: &mut self.snd, comm: &mut self.comm, to_tlcs: &mut to_tlcs, irq_line: &mut self.z80_irq };
                let mut c = 0;
                if *side.irq_line { c += z.irq(&mut side); }
                c + z.step(&mut side)
            };
            self.z80 = z;
            if to_tlcs { self.event(6, 0x0C); }
            self.z80_acc -= 2 * c as i32;
        }
    }

    fn step_cpu(&mut self) -> u32 {
        self.int_check();
        let mut cpu = core::mem::take(&mut self.cpu);
        let c = cpu.step(self);
        self.cpu = cpu;
        c
    }
    fn line(&mut self) {
        if self.gfx.start_line() && self.t01mod & 3 == 0 { self.tick_timer(0); }
        self.line_acc += LINE_CYCLES as i32;
        while self.line_acc > 0 {
            let c = self.step_cpu();
            self.line_acc -= c as i32;
            self.timers(c);
            self.run_z80(c);
        }
        if self.gfx.end_line() && self.gfx.vblank_irq_enabled() { self.event(5, 0x0B); }
        self.snd_acc += LINE_CYCLES as u64 * SAMPLE_RATE as u64;
        let n = (self.snd_acc / CLOCK as u64) as usize;
        self.snd_acc %= CLOCK as u64;
        if self.audio.len() < 48_000 { self.snd.mix(n, &mut self.audio); }
    }
}

/// What the Z80 sees: the shared 4 KB, the sound chip, the mailbox byte, the interrupt line.
struct Z80Side<'a> { ram: &'a mut [u8], snd: &'a mut T6w28, comm: &'a mut u8, to_tlcs: &'a mut bool, irq_line: &'a mut bool }
impl z80::Bus for Z80Side<'_> {
    fn read(&mut self, a: u16) -> u8 { match a { 0..=0xFFF => self.ram[a as usize], 0x8000 => *self.comm, _ => 0 } }
    fn write(&mut self, a: u16, v: u8) {
        match a { 0..=0xFFF => self.ram[a as usize] = v, 0x4000 => self.snd.write_right(v), 0x4001 => self.snd.write_left(v), 0x8000 => *self.comm = v, 0xC000 => *self.to_tlcs = true, _ => {} }
    }
    fn input(&mut self, _p: u16) -> u8 { 0 }
    fn output(&mut self, _p: u16, _v: u8) { *self.irq_line = false; }
}

impl tlcs900::Bus for Ngp {
    fn read8(&mut self, a: u32) -> u8 {
        let a = a & 0xFFFFFF;
        match a {
            0x000000..=0x0000FF => self.io_read(a),
            0x004000..=0x007FFF => self.ram[(a - 0x4000) as usize],
            0x008000..=0x00BFFF => self.gfx.read(a),
            0x200000..=0x3FFFFF | 0x800000..=0x9FFFFF => {
                if self.flash_status { self.flash_status = false; if a == 0x220000 || a == 0x230000 { return 0xFF; } }
                match self.rom_offset(a) { Some(o) => self.rom[o], None => 0 }
            }
            0xFF0000..=0xFFFFFF => self.bios[(a & 0xFFFF) as usize],
            _ => 0,
        }
    }
    fn write8(&mut self, a: u32, v: u8) {
        let a = a & 0xFFFFFF;
        match a {
            0x000000..=0x0000FF => self.io_write(a, v),
            0x004000..=0x007FFF => self.ram[(a - 0x4000) as usize] = v,
            0x008000..=0x00BFFF => { if self.gfx.write(a, v) { self.reset(); } }
            0x200000..=0x3FFFFF | 0x800000..=0x9FFFFF => {
                if a == 0x202AAA || a == 0x205555 { self.flash_cmd = true; return; }
                if a == 0x220000 || a == 0x230000 { self.flash_status = true; return; }
                if self.flash_cmd {
                    self.flash_cmd = false;
                    if let Some(o) = self.rom_offset(a) { self.rom[o] = v; self.flash_record(a); }
                }
            }
            _ => {}
        }
    }
    fn read16(&mut self, a: u32) -> u16 {
        let a = a & 0xFFFFFF;
        if (0x4000..0x7FFF).contains(&a) { let i = (a - 0x4000) as usize; return u16::from_le_bytes([self.ram[i], self.ram[i + 1]]); }
        if let Some(o) = self.rom_offset(a) { if o + 1 < self.rom.len() && !self.flash_status { return u16::from_le_bytes([self.rom[o], self.rom[o + 1]]); } }
        self.read8(a) as u16 | (self.read8(a.wrapping_add(1)) as u16) << 8
    }
    fn read32(&mut self, a: u32) -> u32 {
        let a = a & 0xFFFFFF;
        if (0x4000..0x7FFD).contains(&a) { let i = (a - 0x4000) as usize; return u32::from_le_bytes([self.ram[i], self.ram[i + 1], self.ram[i + 2], self.ram[i + 3]]); }
        if let Some(o) = self.rom_offset(a) { if o + 3 < self.rom.len() && !self.flash_status { return u32::from_le_bytes([self.rom[o], self.rom[o + 1], self.rom[o + 2], self.rom[o + 3]]); } }
        self.read16(a) as u32 | (self.read16(a.wrapping_add(2)) as u32) << 16
    }
    fn cr_read(&mut self, cr: u8, sz: Sz) -> u32 {
        let ch = ((cr >> 2) & 3) as usize;
        match (cr & 0xF0, sz) {
            (0x00, Sz::L) => self.dma_s[ch], (0x10, Sz::L) => self.dma_d[ch],
            (0x20, Sz::W) => self.dma_c[ch] as u32, (0x20, Sz::B) => self.dma_m[ch] as u32,
            _ => 0,
        }
    }
    fn cr_write(&mut self, cr: u8, sz: Sz, v: u32) {
        let ch = ((cr >> 2) & 3) as usize;
        match (cr & 0xF0, sz) {
            (0x00, Sz::L) => self.dma_s[ch] = v, (0x10, Sz::L) => self.dma_d[ch] = v,
            (0x20, Sz::W) => self.dma_c[ch] = v as u16, (0x20, Sz::B) => self.dma_m[ch] = v as u8,
            _ => {}
        }
    }
    fn bios(&mut self, cpu: &mut Cpu, addr: u32) -> bool { self.bios_call(cpu, addr) }
    fn swi(&mut self, n: u8) { self.set_interrupt(n); }
}

const STATE_VERSION: u16 = 1;

impl Core for Ngp {
    fn run_frame(&mut self) {
        let b = self.buttons;
        let bit = |m: u32, v: u8| if b & m != 0 { v } else { 0 };
        self.ram[0x6F82 - 0x4000] = bit(btn::UP, 1) | bit(btn::DOWN, 2) | bit(btn::LEFT, 4) | bit(btn::RIGHT, 8) | bit(btn::A, 0x10) | bit(btn::B, 0x20) | bit(btn::START, 0x40) | bit(btn::SELECT, 0x40);
        for _ in 0..gfx::LINES { self.line(); }
        if self.flash_dirty { self.build_save(); }
        self.frames += 1;
    }
    fn framebuffer(&self) -> &[u8] { &self.gfx.fb }
    fn width(&self) -> usize { gfx::W }
    fn height(&self) -> usize { gfx::H }
    fn set_buttons(&mut self, b: u32) { self.buttons = b; }
    fn take_audio(&mut self, out: &mut Vec<f32>) { out.append(&mut self.audio); }
    fn save_ram(&self) -> &[u8] { &self.save }
    fn load_save_ram(&mut self, data: &[u8]) {
        if data.len() < 8 || &data[..4] != b"NGPF" { return; }
        let n = u32::from_le_bytes([data[4], data[5], data[6], data[7]]) as usize;
        for i in 0..n {
            let o = 8 + i * 260;
            if o + 260 > data.len() { break; }
            let addr = u32::from_le_bytes([data[o], data[o + 1], data[o + 2], data[o + 3]]);
            if let Some(ro) = self.rom_offset(addr) { if ro + 256 <= self.rom.len() { self.rom[ro..ro + 256].copy_from_slice(&data[o + 4..o + 260]); } }
            self.flash_record(addr);
        }
        self.build_save();
    }
    fn fps(&self) -> f64 { CLOCK as f64 / (LINE_CYCLES * gfx::LINES as u32) as f64 }
    fn set_render(&mut self, on: bool) { self.gfx.skip = !on; }
    fn set_time(&mut self, secs: f64) { self.rtc_secs = secs; }
    fn save_state(&self) -> Vec<u8> { crate::state::save_all("NGP", STATE_VERSION, self) }
    fn load_state(&mut self, data: &[u8]) -> bool {
        let keep = self.save_state();
        if crate::state::load_all("NGP", STATE_VERSION, self, data).is_ok() { return true; }
        let _ = crate::state::load_all("NGP", STATE_VERSION, self, &keep);
        false
    }
    fn peek(&self, addr: u32) -> Option<u8> { if addr < 0x4000 { Some(self.ram[addr as usize]) } else { None } }
    fn poke(&mut self, addr: u32, val: u8) { if addr < 0x4000 { self.ram[addr as usize] = val; } }
    fn ra_console(&self) -> u32 { 14 }
    fn rom_region(&self) -> (usize, usize) { (self.rom.as_ptr() as usize, self.rom.len()) }
    fn rom_mut(&mut self) -> &mut [u8] { &mut self.rom }
    fn debug(&self) -> String {
        format!("pc={:06X} sr={:04X} xwa={:08X} xsp={:08X} halted={} pending={:05X} prio={:02X?} trun={:02X} z80={} line={} gfx ctl={:02X} mode={:02X} frames={}",
            self.cpu.pc, self.cpu.sr, self.cpu.regs[self.cpu.rfp() * 4], self.cpu.xsp(), self.cpu.halted, self.pending, self.prio, self.trun, self.z80_on, self.gfx.line, self.gfx.regs[0], self.gfx.k2ge_mode, self.frames)
    }
}
