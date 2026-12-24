//! Super NES / Super Famicom: the 65C816 at 3.58 MHz (2.68 for slow memory), 128 KB of work RAM,
//! the S-PPU, the sound unit (SPC700 + S-DSP), eight DMA channels with HDMA, the multiplier and
//! divider, the H/V timer interrupt, the joypads read by hand or automatically, LoROM and HiROM
//! cartridges with battery RAM. Games with a coprocessor in the cartridge (SA-1, Super FX, DSP,
//! Cx4, S-DD1, SPC7110) are refused so the launcher's libretro core takes them.
//! 262 lines of 1364 master clocks (NTSC).
//!
//! RetroAchievements layout (`peek`): $000000-$01FFFF the work RAM, $020000+ the save RAM (id 3).

pub mod apu;
pub mod cpu;
pub mod dsp;
pub mod ppu;
pub mod spc700;

use crate::prelude::*;
use crate::{btn, Core, SAMPLE_RATE};
use apu::Apu;
use cpu::{Bus as _, Cpu};
use ppu::Ppu;

const MASTER: u64 = 21_477_272;
const LINE_CYCLES: u64 = 1364;
const LINES: u16 = 262;
const SPC_RATE: u64 = 1_024_000;
static DMA_PATTERNS: [&[u8]; 8] = [&[0], &[0, 1], &[0, 0], &[0, 0, 1, 1], &[0, 1, 2, 3], &[0, 1, 0, 1], &[0, 0], &[0, 0, 1, 1]];

crate::snap_struct!(Channel { params, bbus, a_addr, a_bank, das, das_bank, table_addr, line_counter, unused, do_transfer, terminated });
#[derive(Clone, Copy, Default)]
struct Channel { params: u8, bbus: u8, a_addr: u16, a_bank: u8, das: u16, das_bank: u8, table_addr: u16, line_counter: u8, unused: u8, do_transfer: bool, terminated: bool }

crate::snap_struct!(Snes {
    cpu, ppu, apu, sram, sram_used, wram, wram_addr, nmi_enabled, nmi_flag, nmi_taken, irq_mode, irq_flag, irq_done, autojoy, htime, vtime, fastrom, wrio,
    mul_a, mul_b, div_a, div_b, rddiv, rdmpy, joy_strobe, joy_shift, joy_auto, dma, hdma_enable, clock, line, line_start, buttons, open_bus, rs_frac, rs_last, frames,
});
pub struct Snes {
    cpu: Cpu,
    ppu: Ppu,
    apu: Apu,
    rom: Vec<u8>,
    rom_mask: usize,
    hirom: bool, exhirom: bool,
    sram: Vec<u8>, sram_mask: usize, sram_used: bool,
    wram: Vec<u8>, wram_addr: u32,
    nmi_enabled: bool, nmi_flag: bool, nmi_taken: bool,
    irq_mode: u8, irq_flag: bool, irq_done: bool,
    autojoy: bool,
    htime: u16, vtime: u16,
    fastrom: bool, wrio: u8,
    mul_a: u8, mul_b: u8, div_a: u16, div_b: u8, rddiv: u16, rdmpy: u16,
    joy_strobe: bool, joy_shift: [u16; 2], joy_auto: [u16; 2],
    dma: [Channel; 8], hdma_enable: u8,
    clock: u64, line: u16, line_start: u64,
    buttons: u32,
    open_bus: u8,
    rs_frac: u32, rs_last: (i16, i16),
    frames: u64,
    audio: Vec<f32>,
}

/// How well a header at `base` matches: the checksum pair, the map mode, the reset vector.
fn header_score(rom: &[u8], base: usize, want_mode: u8) -> i32 {
    if base + 0x40 > rom.len() { return -100; }
    let h = &rom[base..base + 0x40];
    let mut s = 0;
    let checksum = h[0x1E] as u16 | (h[0x1F] as u16) << 8; let comp = h[0x1C] as u16 | (h[0x1D] as u16) << 8;
    if checksum ^ comp == 0xFFFF { s += 4; }
    if h[0x15] & 0xF == want_mode { s += 2; }
    if h[0x15] & 0xE0 == 0x20 { s += 1; }
    let reset = h[0x3C] as u16 | (h[0x3D] as u16) << 8;
    if reset >= 0x8000 { s += 1; }
    if h[0x1A] == 0x33 || h[0x1A] < 0x80 { s += 1; }   // a licensee code
    if h[0x16] <= 0x0F || h[0x16] & 0xF0 >= 0x10 { s += 1; }
    s
}

impl Snes {
    /// None when the cartridge has a coprocessor this core does not emulate.
    pub fn new(mut rom: Vec<u8>) -> Option<Snes> {
        if rom.len() % 1024 == 512 { rom.drain(..512); }   // a copier header
        if rom.len() < 0x8000 { rom.resize(0x8000, 0); }
        // the header's place tells the mapping
        let lo = header_score(&rom, 0x7FC0, 0); let hi = header_score(&rom, 0xFFC0, 1); let ex = header_score(&rom, 0x40FFC0, 5);
        let (base, hirom, exhirom) = if ex > lo && ex > hi { (0x40FFC0, true, true) } else if hi > lo { (0xFFC0, true, false) } else { (0x7FC0, false, false) };
        let rom_type = rom[base + 0x16];
        let map = rom[base + 0x15];
        if rom_type & 0xF >= 3 || matches!(map, 0x23 | 0x3A | 0x3F) { return None; }
        let sram_kb = rom[base + 0x18];
        let sram_size = if sram_kb == 0 || sram_kb > 7 { if rom_type & 0xF == 1 || rom_type & 0xF == 2 { 8192 } else { 0 } } else { 1024usize << sram_kb };
        // the ROM mirrors up to a power of two (the upper part repeats, as on the real cartridges)
        let len = rom.len();
        if !len.is_power_of_two() {
            let p = len.next_power_of_two(); let half = p / 2;
            let tail = len - half;
            rom.resize(p, 0);
            for i in len..p { rom[i] = rom[half + (i - half) % tail]; }
        }
        let rom_mask = rom.len() - 1;
        let mut s = Snes {
            cpu: Cpu::new(), ppu: Ppu::new(), apu: Apu::new(), rom, rom_mask, hirom, exhirom,
            sram: vec![0xFF; sram_size.max(1)], sram_mask: sram_size.saturating_sub(1), sram_used: false,
            wram: vec![0; 0x20000], wram_addr: 0,
            nmi_enabled: false, nmi_flag: false, nmi_taken: false, irq_mode: 0, irq_flag: false, irq_done: false, autojoy: false,
            htime: 0x1FF, vtime: 0x1FF, fastrom: false, wrio: 0xFF, mul_a: 0xFF, mul_b: 0, div_a: 0xFFFF, div_b: 0, rddiv: 0, rdmpy: 0,
            joy_strobe: false, joy_shift: [0; 2], joy_auto: [0; 2], dma: [Channel::default(); 8], hdma_enable: 0,
            clock: 0, line: 0, line_start: 0, buttons: 0, open_bus: 0, rs_frac: 0, rs_last: (0, 0), frames: 0, audio: Vec::with_capacity(8192),
        };
        if sram_size == 0 { s.sram_mask = usize::MAX; }   // marks "no save RAM"
        let mut cpu = core::mem::take(&mut s.cpu);
        cpu.reset(&mut s);
        s.cpu = cpu;
        Some(s)
    }
    fn has_sram(&self) -> bool { self.sram_mask != usize::MAX }

    // ---- the cartridge
    fn cart_read(&self, a: u32) -> Option<u8> {
        let bank = (a >> 16) as usize; let off = (a & 0xFFFF) as usize;
        if self.hirom {
            if (0x20..0x40).contains(&(bank & 0x7F)) && (0x6000..0x8000).contains(&off) {
                return if self.has_sram() { Some(self.sram[(((bank & 0x1F) << 13) | (off - 0x6000)) & self.sram_mask]) } else { None };
            }
            if bank & 0x7F < 0x40 && off < 0x8000 { return None; }
            let mut idx = ((bank & 0x3F) << 16) | off;
            if self.exhirom && bank < 0x80 { idx |= 0x400000; }
            Some(self.rom[idx & self.rom_mask])
        } else {
            if off >= 0x8000 || (bank & 0x7F) >= 0x40 && (bank & 0x7F) < 0x70 {
                let idx = ((bank & 0x7F) << 15) | (off & 0x7FFF);
                return Some(self.rom[idx & self.rom_mask]);
            }
            if (bank & 0x7F) >= 0x70 && off < 0x8000 {
                return if self.has_sram() { Some(self.sram[(((bank & 0xF) << 15) | off) & self.sram_mask]) } else { None };
            }
            None
        }
    }
    fn cart_write(&mut self, a: u32, v: u8) {
        if !self.has_sram() { return; }
        let bank = (a >> 16) as usize; let off = (a & 0xFFFF) as usize;
        if self.hirom {
            if (0x20..0x40).contains(&(bank & 0x7F)) && (0x6000..0x8000).contains(&off) { let i = (((bank & 0x1F) << 13) | (off - 0x6000)) & self.sram_mask; self.sram[i] = v; self.sram_used = true; }
        } else if (bank & 0x7F) >= 0x70 && off < 0x8000 { let i = (((bank & 0xF) << 15) | off) & self.sram_mask; self.sram[i] = v; self.sram_used = true; }
    }

    // ---- time
    #[inline] fn speed(&self, a: u32) -> u64 {
        let bank = a >> 16; let off = a & 0xFFFF;
        if bank & 0x7F < 0x40 {
            if off < 0x2000 { 8 } else if off < 0x4000 { 6 } else if off < 0x4200 { 12 } else if off < 0x6000 { 6 } else if bank >= 0x80 && self.fastrom { 6 } else { 8 }
        } else if bank >= 0xC0 && self.fastrom { 6 } else { 8 }
    }
    #[inline] fn h(&self) -> u64 { self.clock.saturating_sub(self.line_start) }
    fn vblank_line(&self) -> u16 { if self.ppu.overscan() { 241 } else { 226 } }
    fn in_vblank(&self) -> bool { self.line >= self.vblank_line() }
    fn sync_apu(&mut self) {
        let target = (self.clock / MASTER) * SPC_RATE + (self.clock % MASTER) * SPC_RATE / MASTER;
        self.apu.run(target);
    }

    // ---- joypads
    fn pad_bits(&self) -> u16 {
        let b = self.buttons; let on = |m: u32| b & m != 0;
        (on(btn::B) as u16) << 15 | (on(btn::Y) as u16) << 14 | (on(btn::SELECT) as u16) << 13 | (on(btn::START) as u16) << 12
            | (on(btn::UP) as u16) << 11 | (on(btn::DOWN) as u16) << 10 | (on(btn::LEFT) as u16) << 9 | (on(btn::RIGHT) as u16) << 8
            | (on(btn::A) as u16) << 7 | (on(btn::X) as u16) << 6 | (on(btn::L) as u16) << 5 | (on(btn::R) as u16) << 4
    }
    fn joy_read(&mut self, port: usize) -> u8 {
        if self.joy_strobe { self.joy_shift[port] = if port == 0 { self.pad_bits() } else { 0 }; }
        let bit = (self.joy_shift[port] >> 15) as u8;
        self.joy_shift[port] = (self.joy_shift[port] << 1) | 1;
        bit
    }

    // ---- CPU-side registers
    fn reg_read(&mut self, off: u32) -> u8 {
        match off {
            0x4210 => { let v = (self.nmi_flag as u8) << 7 | 2 | (self.open_bus & 0x70); self.nmi_flag = false; v }
            0x4211 => { let v = (self.irq_flag as u8) << 7 | (self.open_bus & 0x7F); self.irq_flag = false; v }
            0x4212 => {
                let vb = self.in_vblank(); let hb = self.h() >= 1096 || self.h() < 4;
                let busy = self.autojoy && self.line >= self.vblank_line() && self.line < self.vblank_line() + 3;
                (vb as u8) << 7 | (hb as u8) << 6 | busy as u8 | (self.open_bus & 0x3E)
            }
            0x4213 => self.wrio,
            0x4214 => self.rddiv as u8, 0x4215 => (self.rddiv >> 8) as u8,
            0x4216 => self.rdmpy as u8, 0x4217 => (self.rdmpy >> 8) as u8,
            0x4218 => self.joy_auto[0] as u8, 0x4219 => (self.joy_auto[0] >> 8) as u8,
            0x421A => self.joy_auto[1] as u8, 0x421B => (self.joy_auto[1] >> 8) as u8,
            0x421C..=0x421F => 0,
            _ => self.open_bus,
        }
    }
    fn reg_write(&mut self, off: u32, v: u8) {
        match off {
            0x4200 => {
                let was = self.nmi_enabled;
                self.nmi_enabled = v & 0x80 != 0; self.irq_mode = (v >> 4) & 3; self.autojoy = v & 1 != 0;
                if self.irq_mode == 0 { self.irq_flag = false; }
                if self.nmi_enabled && !was && self.nmi_flag && !self.nmi_taken { self.nmi_taken = true; let mut cpu = core::mem::take(&mut self.cpu); cpu.nmi(self); self.cpu = cpu; }
            }
            0x4201 => { if self.wrio & 0x80 != 0 && v & 0x80 == 0 { let (h, l) = ((self.h() / 4) as u16, self.line); self.ppu.latch_hv(h, l); } self.wrio = v; }
            0x4202 => self.mul_a = v,
            0x4203 => { self.mul_b = v; self.rdmpy = self.mul_a as u16 * v as u16; self.rddiv = v as u16; }
            0x4204 => self.div_a = (self.div_a & 0xFF00) | v as u16,
            0x4205 => self.div_a = (self.div_a & 0x00FF) | (v as u16) << 8,
            0x4206 => { self.div_b = v; if v == 0 { self.rddiv = 0xFFFF; self.rdmpy = self.div_a; } else { self.rddiv = self.div_a / v as u16; self.rdmpy = self.div_a % v as u16; } }
            0x4207 => self.htime = (self.htime & 0x100) | v as u16,
            0x4208 => self.htime = (self.htime & 0xFF) | ((v as u16 & 1) << 8),
            0x4209 => self.vtime = (self.vtime & 0x100) | v as u16,
            0x420A => self.vtime = (self.vtime & 0xFF) | ((v as u16 & 1) << 8),
            0x420B => self.dma_run(v),
            0x420C => self.hdma_enable = v,
            0x420D => self.fastrom = v & 1 != 0,
            _ => {}
        }
    }
    fn dma_reg_read(&self, off: u32) -> u8 {
        let c = &self.dma[((off >> 4) & 7) as usize];
        match off & 0xF {
            0 => c.params, 1 => c.bbus, 2 => c.a_addr as u8, 3 => (c.a_addr >> 8) as u8, 4 => c.a_bank,
            5 => c.das as u8, 6 => (c.das >> 8) as u8, 7 => c.das_bank, 8 => c.table_addr as u8, 9 => (c.table_addr >> 8) as u8,
            0xA => c.line_counter, 0xB | 0xF => c.unused, _ => self.open_bus,
        }
    }
    fn dma_reg_write(&mut self, off: u32, v: u8) {
        let c = &mut self.dma[((off >> 4) & 7) as usize];
        match off & 0xF {
            0 => c.params = v, 1 => c.bbus = v, 2 => c.a_addr = (c.a_addr & 0xFF00) | v as u16, 3 => c.a_addr = (c.a_addr & 0xFF) | (v as u16) << 8, 4 => c.a_bank = v,
            5 => c.das = (c.das & 0xFF00) | v as u16, 6 => c.das = (c.das & 0xFF) | (v as u16) << 8, 7 => c.das_bank = v,
            8 => c.table_addr = (c.table_addr & 0xFF00) | v as u16, 9 => c.table_addr = (c.table_addr & 0xFF) | (v as u16) << 8,
            0xA => c.line_counter = v, 0xB | 0xF => c.unused = v, _ => {}
        }
    }

    // ---- the bus without the clock (DMA)
    fn peek_bus(&mut self, a: u32) -> u8 {
        let bank = a >> 16; let off = a & 0xFFFF;
        if bank & 0x7F < 0x40 {
            match off {
                0x0000..=0x1FFF => self.wram[off as usize],
                0x2100..=0x213F => self.ppu.read(off as u16, self.open_bus),
                0x2140..=0x217F => self.apu.read_port((off & 3) as usize),
                0x2180 => { let v = self.wram[(self.wram_addr & 0x1FFFF) as usize]; self.wram_addr = (self.wram_addr + 1) & 0x1FFFF; v }
                0x4300..=0x437F => self.dma_reg_read(off),
                0x6000..=0xFFFF => self.cart_read(a).unwrap_or(self.open_bus),
                _ => self.open_bus,
            }
        } else if bank == 0x7E || bank == 0x7F { self.wram[(a & 0x1FFFF) as usize] } else { self.cart_read(a).unwrap_or(self.open_bus) }
    }
    fn poke_bus(&mut self, a: u32, v: u8) {
        let bank = a >> 16; let off = a & 0xFFFF;
        if bank & 0x7F < 0x40 {
            match off {
                0x0000..=0x1FFF => self.wram[off as usize] = v,
                0x2100..=0x213F => self.ppu.write(off as u16, v),
                0x2140..=0x217F => { self.sync_apu(); self.apu.write_port((off & 3) as usize, v); }
                0x2180 => { self.wram[(self.wram_addr & 0x1FFFF) as usize] = v; self.wram_addr = (self.wram_addr + 1) & 0x1FFFF; }
                0x2181 => self.wram_addr = (self.wram_addr & 0x1FF00) | v as u32,
                0x2182 => self.wram_addr = (self.wram_addr & 0x100FF) | (v as u32) << 8,
                0x2183 => self.wram_addr = (self.wram_addr & 0x0FFFF) | ((v as u32 & 1) << 16),
                0x4016 => { let s = v & 1 != 0; if self.joy_strobe && !s { self.joy_shift[0] = self.pad_bits(); self.joy_shift[1] = 0; } self.joy_strobe = s; }
                0x4200..=0x420D => self.reg_write(off, v),
                0x4300..=0x437F => self.dma_reg_write(off, v),
                0x6000..=0xFFFF => self.cart_write(a, v),
                _ => {}
            }
        } else if bank == 0x7E || bank == 0x7F { self.wram[(a & 0x1FFFF) as usize] = v; } else { self.cart_write(a, v); }
    }

    // ---- DMA
    fn dma_run(&mut self, mask: u8) {
        for ch in 0..8 {
            if mask & (1 << ch) == 0 { continue; }
            let c = self.dma[ch];
            let pattern = DMA_PATTERNS[(c.params & 7) as usize];
            let to_a = c.params & 0x80 != 0;
            let step: u16 = match (c.params >> 3) & 3 { 0 => 1, 2 => 0xFFFF, _ => 0 };
            let mut count = if c.das == 0 { 0x10000 } else { c.das as u32 };
            let mut a_addr = c.a_addr;
            let mut i = 0usize;
            while count > 0 {
                let b = 0x2100 | (c.bbus.wrapping_add(pattern[i % pattern.len()]) as u32);
                let a = (c.a_bank as u32) << 16 | a_addr as u32;
                if to_a { let v = self.peek_bus(b); self.poke_bus(a, v); } else { let v = self.peek_bus(a); self.poke_bus(b, v); }
                a_addr = a_addr.wrapping_add(step);
                count -= 1; i += 1;
                self.clock += 8;
            }
            self.clock += 8;
            let c = &mut self.dma[ch]; c.a_addr = a_addr; c.das = 0;
        }
        self.clock += 8;
    }
    fn hdma_reload(&mut self, ch: usize) {
        let c = self.dma[ch];
        let bank = (c.a_bank as u32) << 16;
        let lc = self.peek_bus(bank | c.table_addr as u32);
        let cm = &mut self.dma[ch];
        cm.table_addr = cm.table_addr.wrapping_add(1);
        cm.line_counter = lc;
        self.clock += 8;
        if lc == 0 { cm.terminated = true; cm.do_transfer = false; return; }
        if c.params & 0x40 != 0 {
            let t = self.dma[ch].table_addr;
            let lo = self.peek_bus(bank | t as u32); let hi = self.peek_bus(bank | t.wrapping_add(1) as u32);
            let cm = &mut self.dma[ch];
            cm.das = lo as u16 | (hi as u16) << 8; cm.table_addr = t.wrapping_add(2);
            self.clock += 16;
        }
        self.dma[ch].do_transfer = true;
    }
    fn hdma_init(&mut self) {
        for ch in 0..8 {
            let c = &mut self.dma[ch];
            c.terminated = false; c.do_transfer = false;
            if self.hdma_enable & (1 << ch) == 0 { continue; }
            c.table_addr = c.a_addr; c.line_counter = 0;
            self.hdma_reload(ch);
        }
    }
    fn hdma_run(&mut self) {
        if self.hdma_enable == 0 { return; }
        for ch in 0..8 {
            if self.hdma_enable & (1 << ch) == 0 || self.dma[ch].terminated { continue; }
            let c = self.dma[ch];
            if c.do_transfer {
                let pattern = DMA_PATTERNS[(c.params & 7) as usize];
                for (i, &p) in pattern.iter().enumerate() {
                    let src = if c.params & 0x40 != 0 { (c.das_bank as u32) << 16 | c.das.wrapping_add(i as u16) as u32 } else { (c.a_bank as u32) << 16 | c.table_addr.wrapping_add(i as u16) as u32 };
                    let v = self.peek_bus(src);
                    self.poke_bus(0x2100 | c.bbus.wrapping_add(p) as u32, v);
                    self.clock += 8;
                }
                let cm = &mut self.dma[ch];
                if c.params & 0x40 != 0 { cm.das = cm.das.wrapping_add(pattern.len() as u16); } else { cm.table_addr = cm.table_addr.wrapping_add(pattern.len() as u16); }
            }
            let cm = &mut self.dma[ch];
            cm.line_counter = cm.line_counter.wrapping_sub(1);
            if cm.line_counter & 0x7F == 0 { self.hdma_reload(ch); } else { cm.do_transfer = cm.line_counter & 0x80 != 0; }
        }
    }

    // ---- interrupts
    fn check_irq(&mut self) {
        if self.irq_mode != 0 && !self.irq_done {
            let dot = (self.h() / 4) as u16;
            let hit = match self.irq_mode {
                1 => dot >= self.htime,
                2 => self.line == self.vtime,
                _ => self.line == self.vtime && dot >= self.htime,
            };
            if hit { self.irq_flag = true; self.irq_done = true; }
        }
        if self.irq_flag && (self.cpu.waiting || self.cpu.p & cpu::I == 0) {
            let mut cpu = core::mem::take(&mut self.cpu);
            cpu.irq(self);
            self.cpu = cpu;
        }
    }

    fn run_line(&mut self) {
        let height = self.ppu.height() as u16;
        let vbl = self.vblank_line();
        if self.line == 0 {
            self.ppu.frame_start(); self.nmi_flag = false; self.nmi_taken = false;
            self.hdma_init();
        }
        if self.line == vbl {
            self.ppu.vblank_start();
            self.nmi_flag = true;
            if self.autojoy { self.joy_auto[0] = self.pad_bits(); self.joy_auto[1] = 0; self.joy_shift[0] = 0xFFFF; }
            if self.nmi_enabled && !self.nmi_taken { self.nmi_taken = true; let mut cpu = core::mem::take(&mut self.cpu); cpu.nmi(self); self.cpu = cpu; }
        }
        if self.line >= 1 && self.line <= height { self.hdma_run(); }
        self.irq_done = false;
        let target = self.line_start + LINE_CYCLES;
        while self.clock < target {
            self.check_irq();
            let mut cpu = core::mem::take(&mut self.cpu);
            cpu.step(self);
            self.cpu = cpu;
        }
        if self.line >= 1 && self.line <= height { self.ppu.render_line(self.line as usize - 1); }
        self.line_start = target;
        self.sync_apu();
    }

    fn mix_audio(&mut self) {
        let out = core::mem::take(&mut self.apu.out);
        for s in out.iter() {
            while self.rs_frac < 65536 {
                let f = self.rs_frac as i32;
                let l = self.rs_last.0 as i32 + (((s.0 as i32 - self.rs_last.0 as i32) * f) >> 16);
                let r = self.rs_last.1 as i32 + (((s.1 as i32 - self.rs_last.1 as i32) * f) >> 16);
                if self.audio.len() < 96_000 { self.audio.push(l as f32 / 32768.0); self.audio.push(r as f32 / 32768.0); }
                self.rs_frac += (32_000u64 * 65536 / SAMPLE_RATE as u64) as u32;
            }
            self.rs_frac -= 65536;
            self.rs_last = *s;
        }
        self.apu.out = out; self.apu.out.clear();
    }
}

impl cpu::Bus for Snes {
    fn read(&mut self, a: u32) -> u8 {
        let a = a & 0xFFFFFF;
        self.clock += self.speed(a);
        let bank = a >> 16; let off = a & 0xFFFF;
        let v = if bank & 0x7F < 0x40 {
            match off {
                0x2137 => { let (h, l) = ((self.h() / 4) as u16, self.line); self.ppu.latch_hv(h, l); self.open_bus }
                0x2140..=0x217F => { self.sync_apu(); self.apu.read_port((off & 3) as usize) }
                0x4016 => (self.open_bus & 0xFC) | self.joy_read(0),
                0x4017 => (self.open_bus & 0xE0) | 0x1C | self.joy_read(1),
                0x4200..=0x421F => self.reg_read(off),
                _ => self.peek_bus(a),
            }
        } else { self.peek_bus(a) };
        self.open_bus = v;
        v
    }
    fn write(&mut self, a: u32, v: u8) {
        let a = a & 0xFFFFFF;
        self.clock += self.speed(a);
        self.open_bus = v;
        self.poke_bus(a, v);
    }
    fn idle(&mut self) { self.clock += 6; }
}

const STATE_VERSION: u16 = 1;

impl Core for Snes {
    fn run_frame(&mut self) {
        for _ in 0..LINES { self.run_line(); self.line = (self.line + 1) % LINES; }
        self.mix_audio();
        self.frames += 1;
    }
    fn framebuffer(&self) -> &[u8] { &self.ppu.fb[..ppu::W * self.ppu.height() * 4] }
    fn width(&self) -> usize { ppu::W }
    fn height(&self) -> usize { self.ppu.height() }
    fn set_buttons(&mut self, b: u32) { self.buttons = b; }
    fn take_audio(&mut self, out: &mut Vec<f32>) { out.append(&mut self.audio); }
    fn save_ram(&self) -> &[u8] { if self.has_sram() && self.sram_used { &self.sram } else { &[] } }
    fn load_save_ram(&mut self, data: &[u8]) { if !data.is_empty() && self.has_sram() { let n = data.len().min(self.sram.len()); self.sram[..n].copy_from_slice(&data[..n]); self.sram_used = true; } }
    fn fps(&self) -> f64 { MASTER as f64 / (LINE_CYCLES as f64 * LINES as f64) }
    fn set_render(&mut self, on: bool) { self.ppu.skip = !on; }
    fn save_state(&self) -> Vec<u8> { crate::state::save_all("SNES", STATE_VERSION, self) }
    fn load_state(&mut self, data: &[u8]) -> bool {
        let keep = self.save_state();
        if crate::state::load_all("SNES", STATE_VERSION, self, data).is_ok() { return true; }
        let _ = crate::state::load_all("SNES", STATE_VERSION, self, &keep);
        false
    }
    fn peek(&self, addr: u32) -> Option<u8> { match addr { 0..=0x1FFFF => Some(self.wram[addr as usize]), 0x20000..=0x3FFFF if self.has_sram() => self.sram.get((addr - 0x20000) as usize).copied(), _ => None } }
    fn poke(&mut self, addr: u32, val: u8) { match addr { 0..=0x1FFFF => self.wram[addr as usize] = val, 0x20000..=0x3FFFF if self.has_sram() => { if let Some(b) = self.sram.get_mut((addr - 0x20000) as usize) { *b = val; } } _ => {} } }
    fn ra_console(&self) -> u32 { 3 }
    fn rom_region(&self) -> (usize, usize) { (self.rom.as_ptr() as usize, self.rom.len()) }
    fn rom_mut(&mut self) -> &mut [u8] { &mut self.rom }
    fn debug(&self) -> String {
        format!("pc={:02X}:{:04X} p={:02X} e={} a={:04X} s={:04X} stopped={} waiting={} hirom={} line={} nmi={} inidisp forced={} bgmode={} tm={:02X} spc pc={:04X} frames={}",
            self.cpu.pb, self.cpu.pc, self.cpu.p, self.cpu.e, self.cpu.a, self.cpu.s, self.cpu.stopped, self.cpu.waiting, self.hirom, self.line, self.nmi_enabled, self.ppu.forced_blank(), self.ppu.bgmode_dbg(), self.ppu.tm_dbg(), self.apu.cpu.pc, self.frames)
    }
}
