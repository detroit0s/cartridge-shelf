//! Super Nintendo: 65C816 main processor, picture processor (PPU) and the separate sound
//! system (SPC700 + DSP), tied together by the bus below. Timing runs on the 21.477 MHz master
//! clock: 1364 clocks per scanline, 262 lines per frame (NTSC).

mod apu;
mod cpu;
mod dsp;
mod ppu;

use crate::{btn, Core, SAMPLE_RATE};
use cpu::Cpu;

const MASTER_HZ: f64 = 21_477_272.7;
const LINE: u32 = 1364;
const LINES: u32 = 262;
const HDMA_AT: u32 = 1104;

#[derive(Clone, Copy, Default)]
struct Dma {
    ctrl: u8,      // $43x0
    bbad: u8,      // $43x1
    a1t: u16,      // $43x2/3
    a1b: u8,       // $43x4
    das: u16,      // $43x5/6 (byte count, or HDMA indirect address)
    dasb: u8,      // $43x7
    a2a: u16,      // $43x8/9 (HDMA table position)
    ntrl: u8,      // $43xA
    unused: u8,    // $43xB/$43xF
    hdma_done: bool,
    do_transfer: bool,
}

const PATTERN: [&[u8]; 8] = [&[0], &[0, 1], &[0, 0], &[0, 0, 1, 1], &[0, 1, 2, 3], &[0, 1, 0, 1], &[0, 0], &[0, 0, 1, 1]];

#[derive(Clone, Copy, PartialEq)]
enum Map { Lo, Hi, ExHi }

pub struct Sys {
    rom: Vec<u8>,
    map: Map,
    sram: Vec<u8>,
    wram: Vec<u8>,
    wram_addr: u32,
    ppu: ppu::Ppu,
    apu: apu::Apu,
    dma: [Dma; 8],
    hdma_en: u8,
    // timing
    hpos: u32,
    vpos: u32,
    frame_done: bool,
    hdma_line_done: bool,
    apu_owed: f64,
    fastrom: bool,
    // interrupts / IO
    nmitimen: u8,
    nmi_flag: bool,
    nmi_pending: bool,
    irq_flag: bool,
    irq_fired_line: bool,
    htime: u16,
    vtime: u16,
    wrio: u8,
    mul_a: u8,
    div_a: u16,
    rddiv: u16,
    rdmpy: u16,
    open_bus: u8,
    // controllers
    pad: u16,
    joy: [u16; 4],
    joy_latch: bool,
    joy_shift: [u16; 2],
    auto_joy_busy: u32,
    // audio
    audio: Vec<f32>,
    rs_pos: f64,
    rs_last: (f32, f32),
}

pub struct Snes {
    cpu: Cpu,
    sys: Sys,
    frames: u64,
}

fn header_score(rom: &[u8], at: usize) -> i32 {
    if rom.len() < at + 0x40 { return -100; }
    let h = &rom[at..at + 0x40];
    let mut s = 0;
    let csum = u16::from_le_bytes([h[0x1E], h[0x1F]]);
    let comp = u16::from_le_bytes([h[0x1C], h[0x1D]]);
    if csum ^ comp == 0xFFFF { s += 8; }
    let reset = u16::from_le_bytes([h[0x3C], h[0x3D]]);
    if reset >= 0x8000 { s += 4; } else { s -= 8; }
    let mode = h[0x15] & !0x10;
    if (at & 0xFFFF) == 0x7FC0 && (mode == 0x20 || mode == 0x22) { s += 3; }
    if (at & 0xFFFF) == 0xFFC0 && (mode == 0x21 || mode == 0x25) { s += 3; }
    if h[0..21].iter().all(|&c| (0x20..0x7F).contains(&c)) { s += 2; }
    if h[0x17] < 0x0E { s += 1; }
    // the first instruction at the reset vector is usually SEI or CLC
    let off = (if (at & 0xFFFF) == 0x7FC0 { at & !0x7FFF } else { at & !0xFFFF }) + (reset as usize & if (at & 0xFFFF) == 0x7FC0 { 0x7FFF } else { 0xFFFF });
    if let Some(&op) = rom.get(off) { if op == 0x78 || op == 0x18 || op == 0x5C { s += 3; } }
    s
}

impl Snes {
    pub fn new(mut rom: Vec<u8>) -> Option<Self> {
        if rom.len() % 1024 == 512 { rom.drain(0..512); }
        if rom.len() < 0x8000 { return None; }
        let lo = header_score(&rom, 0x7FC0);
        let hi = header_score(&rom, 0xFFC0);
        let ex = header_score(&rom, 0x40FFC0);
        let (map, hdr) = if ex > lo.max(hi) && ex > 8 { (Map::ExHi, 0x40FFC0) } else if hi > lo { (Map::Hi, 0xFFC0) } else { (Map::Lo, 0x7FC0) };
        let sram_kb = rom[hdr + 0x18];
        let chip = rom[hdr + 0x16];
        // games with an extra chip on the cartridge (Super FX, SA-1, DSP-1, ...) aren't
        // emulated here yet: the player then uses its other emulator
        if chip & 0x0F >= 3 && chip != 0x00 { return None; }
        let has_ram = matches!(chip & 0x0F, 1 | 2);
        let sram_len = if sram_kb > 0 && sram_kb <= 8 && has_ram { 1024usize << sram_kb } else { 0 };
        let fastrom = rom[hdr + 0x15] & 0x10 != 0;
        let mut sys = Sys {
            rom, map, sram: vec![0; sram_len], wram: vec![0x55; 0x20000], wram_addr: 0,
            ppu: ppu::Ppu::new(), apu: apu::Apu::new(), dma: [Dma::default(); 8], hdma_en: 0,
            hpos: 0, vpos: 0, frame_done: false, hdma_line_done: false, apu_owed: 0.0, fastrom: false,
            nmitimen: 0, nmi_flag: false, nmi_pending: false, irq_flag: false, irq_fired_line: false,
            htime: 0x1FF, vtime: 0x1FF, wrio: 0xFF, mul_a: 0xFF, div_a: 0xFFFF, rddiv: 0, rdmpy: 0, open_bus: 0,
            pad: 0, joy: [0; 4], joy_latch: false, joy_shift: [0; 2], auto_joy_busy: 0,
            audio: Vec::new(), rs_pos: 0.0, rs_last: (0.0, 0.0),
        };
        let _ = fastrom;
        let mut cpu = Cpu::new();
        cpu.reset(&mut sys);
        Some(Snes { cpu, sys, frames: 0 })
    }
}

impl Sys {
    // ------------------------------------------------------------------ cartridge mapping
    fn rom_at(&self, off: usize) -> u8 {
        let n = self.rom.len();
        if off < n { return self.rom[off]; }
        // mirror like the cartridge's address lines: a 3 MB ROM shows its last 1 MB twice
        let (mut addr, mut size, mut base) = (off & 0xFF_FFFF, n, 0usize);
        let mut mask = 1usize << 23;
        while addr >= size {
            while addr & mask == 0 { mask >>= 1; }
            addr -= mask;
            if size > mask { size -= mask; base += mask; }
            mask >>= 1;
        }
        self.rom[(base + addr) % n]
    }

    /// Cartridge: ROM or battery RAM. None = nothing there (open bus).
    fn cart(&mut self, bank: u8, addr: u16, write: Option<u8>) -> Option<u8> {
        match self.map {
            Map::Lo => {
                let b = bank & 0x7F;
                if addr >= 0x8000 {
                    if write.is_some() { return None; }
                    return Some(self.rom_at(((b as usize) << 15) | (addr as usize & 0x7FFF)));
                }
                if (0x70..=0x7D).contains(&b) || bank >= 0xF0 {
                    if self.sram.is_empty() { return None; }
                    let i = (((b as usize & 0x0F) << 15) | addr as usize) % self.sram.len();
                    if let Some(v) = write { self.sram[i] = v; return Some(v); }
                    return Some(self.sram[i]);
                }
                if b >= 0x40 {
                    if write.is_some() { return None; }
                    return Some(self.rom_at(((b as usize) << 15) | (addr as usize & 0x7FFF)));
                }
                None
            }
            Map::Hi | Map::ExHi => {
                let b = bank & 0x7F;
                if b < 0x40 && (0x6000..0x8000).contains(&addr) && b >= 0x20 {
                    if self.sram.is_empty() { return None; }
                    let i = (((b as usize & 0x1F) << 13) | (addr as usize - 0x6000)) % self.sram.len();
                    if let Some(v) = write { self.sram[i] = v; return Some(v); }
                    return Some(self.sram[i]);
                }
                if write.is_some() { return None; }
                if b < 0x40 && addr < 0x8000 { return None; }
                let mut off = ((b as usize & 0x3F) << 16) | addr as usize;
                if self.map == Map::ExHi && bank < 0x80 { off |= 0x400000; }
                Some(self.rom_at(off))
            }
        }
    }

    fn speed(&self, bank: u8, addr: u16) -> u32 {
        if bank & 0x40 != 0 {
            if bank >= 0x7E && bank <= 0x7F { return 8; }
            return if bank & 0x80 != 0 && self.fastrom { 6 } else { 8 };
        }
        if addr >= 0x8000 { return if bank & 0x80 != 0 && self.fastrom { 6 } else { 8 }; }
        if addr < 0x2000 { return 8; }
        if addr < 0x4000 { return 6; }
        if addr < 0x4200 { return 12; }
        if addr < 0x6000 { return 6; }
        8
    }

    // ------------------------------------------------------------------ timing
    fn tick(&mut self, n: u32) {
        let before = self.hpos;
        self.hpos += n;
        self.apu_owed += n as f64;
        self.check_irq(before, self.hpos);
        if !self.hdma_line_done && self.hpos >= HDMA_AT {
            self.hdma_line_done = true;
            if self.vpos < 225 { self.hdma_run(); }
        }
        if self.hpos >= LINE {
            self.hpos -= LINE;
            self.next_line();
        }
    }

    fn check_irq(&mut self, from: u32, to: u32) {
        let mode = (self.nmitimen >> 4) & 3;
        if mode == 0 || self.irq_fired_line { return; }
        if mode & 2 != 0 && self.vpos != self.vtime as u32 { return; }
        let at = if mode & 1 != 0 { self.htime as u32 * 4 + 14 } else { 10 };
        if from <= at && to > at || (from == 0 && at == 0) {
            self.irq_flag = true;
            self.irq_fired_line = true;
        }
    }

    fn next_line(&mut self) {
        self.vpos += 1;
        self.hdma_line_done = false;
        self.irq_fired_line = false;
        self.sync_apu();
        if self.vpos == LINES {
            self.vpos = 0;
            self.frame_done = true;
            self.nmi_flag = false;
            self.ppu.frame_start();
            self.hdma_init();
        }
        if self.vpos >= 1 && self.vpos <= 224 {
            self.ppu.render_line(self.vpos as usize);
        }
        if self.vpos == 225 {
            self.nmi_flag = true;
            if self.nmitimen & 0x80 != 0 { self.nmi_pending = true; }
            self.ppu.vblank_start();
            if self.nmitimen & 0x01 != 0 {
                self.auto_joy_busy = 3;
                self.joy[0] = self.pad;
                self.joy[1] = 0;
            }
        }
        if self.auto_joy_busy > 0 && self.vpos > 225 { self.auto_joy_busy -= 1; }
    }

    fn sync_apu(&mut self) {
        let cycles = self.apu_owed * (apu::CLOCK as f64 / MASTER_HZ);
        let whole = cycles.floor();
        self.apu_owed -= whole * (MASTER_HZ / apu::CLOCK as f64);
        if whole > 0.0 { self.apu.run(whole as u32); }
        // resample the DSP's 32 kHz output to the page's rate
        let step = 32000.0 / SAMPLE_RATE as f64;
        for &(l, r) in self.apu.dsp.out.iter() {
            let (l, r) = (l as f32 / 32768.0, r as f32 / 32768.0);
            while self.rs_pos < 1.0 {
                let t = self.rs_pos as f32;
                self.audio.push(self.rs_last.0 + (l - self.rs_last.0) * t);
                self.audio.push(self.rs_last.1 + (r - self.rs_last.1) * t);
                self.rs_pos += step;
            }
            self.rs_pos -= 1.0;
            self.rs_last = (l, r);
        }
        self.apu.dsp.out.clear();
    }

    // ------------------------------------------------------------------ DMA
    fn bus_b_read(&mut self, reg: u8) -> u8 {
        let addr = 0x2100 | reg as u16;
        self.io_read(addr)
    }
    fn bus_b_write(&mut self, reg: u8, v: u8) {
        let addr = 0x2100 | reg as u16;
        self.io_write(addr, v);
    }
    /// A-bus access for DMA (DMA can't reach the B-bus or the DMA registers through it).
    fn dma_a_read(&mut self, a: u32) -> u8 {
        let (bank, addr) = ((a >> 16) as u8, a as u16);
        if bank & 0x40 == 0 && ((0x2100..0x2200).contains(&addr) || (0x4300..0x4380).contains(&addr)) { return self.open_bus; }
        self.peek(a)
    }
    fn dma_a_write(&mut self, a: u32, v: u8) {
        let (bank, addr) = ((a >> 16) as u8, a as u16);
        if bank & 0x40 == 0 && ((0x2100..0x2200).contains(&addr) || (0x4300..0x4380).contains(&addr)) { return; }
        self.poke(a, v);
    }

    fn gdma(&mut self, mask: u8) {
        self.tick(8);
        for ch in 0..8 {
            if mask & (1 << ch) == 0 { continue; }
            self.tick(8);
            let d = self.dma[ch];
            let pat = PATTERN[(d.ctrl & 7) as usize];
            let to_a = d.ctrl & 0x80 != 0;
            let step: i32 = if d.ctrl & 0x08 != 0 { 0 } else if d.ctrl & 0x10 != 0 { -1 } else { 1 };
            let mut count = d.das as u32;
            if count == 0 { count = 0x10000; }
            let mut a = d.a1t;
            let mut i = 0;
            while count > 0 {
                let b = d.bbad.wrapping_add(pat[i % pat.len()]);
                let full = (d.a1b as u32) << 16 | a as u32;
                if to_a { let v = self.bus_b_read(b); self.dma_a_write(full, v); }
                else { let v = self.dma_a_read(full); self.bus_b_write(b, v); }
                self.tick(8);
                a = (a as i32 + step) as u16;
                i += 1;
                count -= 1;
            }
            self.dma[ch].a1t = a;
            self.dma[ch].das = 0;
        }
    }

    fn hdma_init(&mut self) {
        for ch in 0..8 {
            let d = &mut self.dma[ch];
            d.hdma_done = false;
            d.do_transfer = false;
            if self.hdma_en & (1 << ch) == 0 { continue; }
            d.a2a = d.a1t;
            d.ntrl = 0;
            self.hdma_reload(ch);
        }
    }

    fn hdma_reload(&mut self, ch: usize) {
        let d = self.dma[ch];
        let bank = (d.a1b as u32) << 16;
        let n = self.dma_a_read(bank | d.a2a as u32);
        let mut a2a = d.a2a.wrapping_add(1);
        let mut das = d.das;
        if d.ctrl & 0x40 != 0 {
            let lo = self.dma_a_read(bank | a2a as u32) as u16;
            let hi = self.dma_a_read(bank | a2a.wrapping_add(1) as u32) as u16;
            das = lo | hi << 8;
            a2a = a2a.wrapping_add(2);
        }
        let d = &mut self.dma[ch];
        d.ntrl = n;
        d.a2a = a2a;
        d.das = das;
        d.hdma_done = n == 0;
        d.do_transfer = true;
    }

    fn hdma_run(&mut self) {
        let active = self.hdma_en;
        if active == 0 { return; }
        self.tick_quiet(18);
        for ch in 0..8 {
            if active & (1 << ch) == 0 || self.dma[ch].hdma_done { continue; }
            let d = self.dma[ch];
            if d.do_transfer {
                let pat = PATTERN[(d.ctrl & 7) as usize];
                let indirect = d.ctrl & 0x40 != 0;
                let mut a2a = d.a2a;
                let mut das = d.das;
                for &o in pat {
                    let b = d.bbad.wrapping_add(o);
                    let src = if indirect { (d.dasb as u32) << 16 | das as u32 } else { (d.a1b as u32) << 16 | a2a as u32 };
                    if d.ctrl & 0x80 != 0 { let v = self.bus_b_read(b); self.dma_a_write(src, v); }
                    else { let v = self.dma_a_read(src); self.bus_b_write(b, v); }
                    if indirect { das = das.wrapping_add(1) } else { a2a = a2a.wrapping_add(1) }
                }
                self.dma[ch].a2a = a2a;
                self.dma[ch].das = das;
                self.tick_quiet(8 * pat.len() as u32);
            }
            let d = &mut self.dma[ch];
            d.ntrl = d.ntrl.wrapping_sub(1);
            d.do_transfer = d.ntrl & 0x80 != 0;
            if d.ntrl & 0x7F == 0 { self.hdma_reload(ch); }
        }
    }

    /// Time spent by HDMA (no new line handling here: it happens at a fixed point of the line).
    fn tick_quiet(&mut self, n: u32) {
        self.hpos += n;
        self.apu_owed += n as f64;
    }

    // ------------------------------------------------------------------ memory
    fn peek(&mut self, a: u32) -> u8 {
        let bank = (a >> 16) as u8;
        let addr = a as u16;
        if bank == 0x7E || bank == 0x7F { return self.wram[(a & 0x1FFFF) as usize]; }
        if bank & 0x40 == 0 {
            if addr < 0x2000 { return self.wram[addr as usize]; }
            if addr < 0x6000 { return self.io_read(addr); }
        }
        match self.cart(bank, addr, None) { Some(v) => v, None => self.open_bus }
    }

    fn poke(&mut self, a: u32, v: u8) {
        let bank = (a >> 16) as u8;
        let addr = a as u16;
        if bank == 0x7E || bank == 0x7F { self.wram[(a & 0x1FFFF) as usize] = v; return; }
        if bank & 0x40 == 0 {
            if addr < 0x2000 { self.wram[addr as usize] = v; return; }
            if addr < 0x6000 { self.io_write(addr, v); return; }
        }
        self.cart(bank, addr, Some(v));
    }

    fn io_read(&mut self, addr: u16) -> u8 {
        match addr {
            0x2134..=0x213F => self.ppu.read(addr as u8, self.hpos, self.vpos),
            0x2100..=0x2133 => self.ppu.open_bus,
            0x2140..=0x217F => { self.sync_apu(); self.apu.cpu_read((addr & 3) as usize) }
            0x2180 => { let v = self.wram[self.wram_addr as usize]; self.wram_addr = (self.wram_addr + 1) & 0x1FFFF; v }
            0x4016 => {
                let v = if self.joy_latch { (self.pad >> 15) as u8 & 1 } else { let b = (self.joy_shift[0] >> 15) as u8 & 1; self.joy_shift[0] = self.joy_shift[0] << 1 | 1; b };
                (self.open_bus & 0xFC) | v
            }
            0x4017 => (self.open_bus & 0xE0) | 0x1C,
            0x4210 => { let v = (self.nmi_flag as u8) << 7 | 0x02 | (self.open_bus & 0x70); self.nmi_flag = false; v }
            0x4211 => { let v = (self.irq_flag as u8) << 7 | (self.open_bus & 0x7F); self.irq_flag = false; v }
            0x4212 => {
                let vb = self.vpos >= 225;
                let hb = self.hpos < 4 || self.hpos >= 1096;
                (vb as u8) << 7 | (hb as u8) << 6 | (self.auto_joy_busy > 0 && vb) as u8 | (self.open_bus & 0x3E)
            }
            0x4213 => self.wrio,
            0x4214 => self.rddiv as u8,
            0x4215 => (self.rddiv >> 8) as u8,
            0x4216 => self.rdmpy as u8,
            0x4217 => (self.rdmpy >> 8) as u8,
            0x4218..=0x421F => { let j = self.joy[((addr - 0x4218) / 2) as usize]; if addr & 1 == 0 { j as u8 } else { (j >> 8) as u8 } }
            0x4300..=0x437F => {
                let d = &self.dma[((addr >> 4) & 7) as usize];
                match addr & 0xF {
                    0x0 => d.ctrl, 0x1 => d.bbad, 0x2 => d.a1t as u8, 0x3 => (d.a1t >> 8) as u8, 0x4 => d.a1b,
                    0x5 => d.das as u8, 0x6 => (d.das >> 8) as u8, 0x7 => d.dasb,
                    0x8 => d.a2a as u8, 0x9 => (d.a2a >> 8) as u8, 0xA => d.ntrl, _ => d.unused,
                }
            }
            _ => self.open_bus,
        }
    }

    fn io_write(&mut self, addr: u16, v: u8) {
        match addr {
            0x2100..=0x2133 => self.ppu.write(addr as u8, v, self.vpos),
            0x2140..=0x217F => { self.sync_apu(); self.apu.cpu_write((addr & 3) as usize, v) }
            0x2180 => { self.wram[self.wram_addr as usize] = v; self.wram_addr = (self.wram_addr + 1) & 0x1FFFF; }
            0x2181 => self.wram_addr = (self.wram_addr & 0x1FF00) | v as u32,
            0x2182 => self.wram_addr = (self.wram_addr & 0x100FF) | (v as u32) << 8,
            0x2183 => self.wram_addr = (self.wram_addr & 0x0FFFF) | ((v as u32 & 1) << 16),
            0x4016 => {
                let latch = v & 1 != 0;
                if self.joy_latch && !latch { self.joy_shift = [self.pad, 0]; }
                self.joy_latch = latch;
            }
            0x4200 => {
                let was = self.nmitimen;
                self.nmitimen = v;
                if v & 0x80 != 0 && was & 0x80 == 0 && self.nmi_flag { self.nmi_pending = true; }
                if v & 0x30 == 0 { self.irq_flag = false; }
            }
            0x4201 => { if self.wrio & 0x80 != 0 && v & 0x80 == 0 { self.ppu.latch_counters(self.hpos, self.vpos); } self.wrio = v }
            0x4202 => self.mul_a = v,
            0x4203 => { self.rdmpy = self.mul_a as u16 * v as u16; self.rddiv = v as u16; }
            0x4204 => self.div_a = (self.div_a & 0xFF00) | v as u16,
            0x4205 => self.div_a = (self.div_a & 0x00FF) | (v as u16) << 8,
            0x4206 => {
                if v == 0 { self.rddiv = 0xFFFF; self.rdmpy = self.div_a; }
                else { self.rddiv = self.div_a / v as u16; self.rdmpy = self.div_a % v as u16; }
            }
            0x4207 => self.htime = (self.htime & 0x100) | v as u16,
            0x4208 => self.htime = (self.htime & 0xFF) | ((v as u16 & 1) << 8),
            0x4209 => self.vtime = (self.vtime & 0x100) | v as u16,
            0x420A => self.vtime = (self.vtime & 0xFF) | ((v as u16 & 1) << 8),
            0x420B => self.gdma(v),
            0x420C => self.hdma_en = v,
            0x420D => self.fastrom = v & 1 != 0,
            0x4300..=0x437F => {
                let d = &mut self.dma[((addr >> 4) & 7) as usize];
                match addr & 0xF {
                    0x0 => d.ctrl = v, 0x1 => d.bbad = v,
                    0x2 => d.a1t = (d.a1t & 0xFF00) | v as u16, 0x3 => d.a1t = (d.a1t & 0xFF) | (v as u16) << 8,
                    0x4 => d.a1b = v,
                    0x5 => d.das = (d.das & 0xFF00) | v as u16, 0x6 => d.das = (d.das & 0xFF) | (v as u16) << 8,
                    0x7 => d.dasb = v,
                    0x8 => d.a2a = (d.a2a & 0xFF00) | v as u16, 0x9 => d.a2a = (d.a2a & 0xFF) | (v as u16) << 8,
                    0xA => d.ntrl = v, _ => d.unused = v,
                }
            }
            _ => {}
        }
    }
}

impl cpu::Bus for Sys {
    fn read(&mut self, a: u32) -> u8 {
        let (bank, addr) = ((a >> 16) as u8, a as u16);
        let t = self.speed(bank, addr);
        self.tick(t);
        let v = self.peek(a);
        self.open_bus = v;
        v
    }
    fn write(&mut self, a: u32, v: u8) {
        let (bank, addr) = ((a >> 16) as u8, a as u16);
        let t = self.speed(bank, addr);
        self.tick(t);
        self.open_bus = v;
        self.poke(a, v);
    }
    fn idle(&mut self) { self.tick(6); }
    fn nmi_pending(&mut self) -> bool {
        let p = self.nmi_pending;
        self.nmi_pending = false;
        p
    }
    fn irq_line(&self) -> bool { self.irq_flag }
}

impl Core for Snes {
    fn run_frame(&mut self) {
        self.sys.frame_done = false;
        let mut guard = 0u32;
        #[cfg(not(target_arch = "wasm32"))]
        let trace = std::env::var("SNES_TRACE").ok().and_then(|s| {
            let (a, b) = s.split_once(':')?;
            Some((a.parse::<u64>().ok()?, b.parse::<u64>().ok()?))
        });
        while !self.sys.frame_done {
            #[cfg(not(target_arch = "wasm32"))]
            if let Some((from, to)) = trace {
                if self.frames >= from && self.frames <= to {
                    let c = &self.cpu;
                    let op = self.sys.peek_quiet((c.pb as u32) << 16 | c.pc as u32);
                    eprintln!("{:02X}:{:04X} {:02X} a={:04X} x={:04X} y={:04X} s={:04X} d={:04X} db={:02X} p={:02X} v={}", c.pb, c.pc, op, c.a, c.x, c.y, c.s, c.d, c.db, c.p, self.sys.vpos);
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            let before = (self.cpu.pb, self.cpu.pc, self.cpu.d);
            self.cpu.step(&mut self.sys);
            #[cfg(not(target_arch = "wasm32"))]
            if self.cpu.d != before.2 && std::env::var_os("SNES_DWATCH").is_some() {
                eprintln!("frame {} {:02X}:{:04X} d {:04X} -> {:04X} a={:04X} s={:04X}", self.frames, before.0, before.1, before.2, self.cpu.d, self.cpu.a, self.cpu.s);
            }
            guard += 1;
            if guard > 2_000_000 { break; }
        }
        self.frames += 1;
    }
    fn framebuffer(&self) -> &[u8] { &self.sys.ppu.fb }
    fn width(&self) -> usize { 256 }
    fn height(&self) -> usize { 224 }
    fn set_buttons(&mut self, b: u32) {
        // SNES pad, as shifted out: B Y Select Start Up Down Left Right A X L R 0 0 0 0
        let map = [(btn::B, 15), (btn::Y, 14), (btn::SELECT, 13), (btn::START, 12), (btn::UP, 11), (btn::DOWN, 10),
            (btn::LEFT, 9), (btn::RIGHT, 8), (btn::A, 7), (btn::X, 6), (btn::L, 5), (btn::R, 4)];
        let mut p = 0u16;
        for (m, bit) in map { if b & m != 0 { p |= 1 << bit; } }
        // a real pad can't press opposite directions at once
        if p & (3 << 10) == 3 << 10 { p &= !(3 << 10); }
        if p & (3 << 8) == 3 << 8 { p &= !(3 << 8); }
        self.sys.pad = p;
    }
    fn take_audio(&mut self, out: &mut Vec<f32>) {
        out.extend_from_slice(&self.sys.audio);
        self.sys.audio.clear();
    }
    fn save_ram(&self) -> &[u8] { &self.sys.sram }
    fn load_save_ram(&mut self, data: &[u8]) {
        let n = self.sys.sram.len().min(data.len());
        self.sys.sram[..n].copy_from_slice(&data[..n]);
    }
    fn fps(&self) -> f64 { MASTER_HZ / (LINE * LINES) as f64 }
    fn rom_region(&self) -> (usize, usize) { (self.sys.rom.as_ptr() as usize, self.sys.rom.len()) }
    fn set_render(&mut self, on: bool) { self.sys.ppu.render = on; }
    fn debug(&self) -> String {
        let c = &self.cpu;
        format!(
            "pc={:02X}:{:04X} a={:04X} x={:04X} y={:04X} s={:04X} d={:04X} db={:02X} p={:02X} e={} wait={} stop={} v={} nmitimen={:02X} map={} sram={} spc_pc={:04X} ports_in={:?} ports_out={:?}",
            c.pb, c.pc, c.a, c.x, c.y, c.s, c.d, c.db, c.p, c.e, c.waiting, c.stopped, self.sys.vpos, self.sys.nmitimen,
            match self.sys.map { Map::Lo => "lo", Map::Hi => "hi", Map::ExHi => "exhi" }, self.sys.sram.len(),
            self.sys.apu.pc(), self.sys.apu.ports_in, self.sys.apu.ports_out,
        ) + "\n" + &self.sys.ppu.debug()
    }
}

impl Sys {
    /// Memory as the CPU would see it, without side effects (debugging only).
    fn peek_quiet(&self, a: u32) -> u8 {
        let (bank, addr) = ((a >> 16) as u8, a as u16);
        if bank == 0x7E || bank == 0x7F { return self.wram[(a & 0x1FFFF) as usize]; }
        if bank & 0x40 == 0 && addr < 0x2000 { return self.wram[addr as usize]; }
        match self.map {
            Map::Lo if addr >= 0x8000 => self.rom_at((((bank & 0x7F) as usize) << 15) | (addr as usize & 0x7FFF)),
            Map::Hi | Map::ExHi if addr >= 0x8000 || bank & 0x40 != 0 => self.rom_at((((bank & 0x3F) as usize) << 16) | addr as usize),
            _ => 0,
        }
    }
}
