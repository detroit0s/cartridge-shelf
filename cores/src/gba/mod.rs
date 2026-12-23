//! Game Boy Advance core: ARM7TDMI (cpu.rs), high-level BIOS (bios.rs), PPU (ppu.rs),
//! saves (save.rs). Everything else (bus, I/O, DMA, timers, sound mixing, frame loop) is here.
use crate::prelude::*;

mod bios;
mod cpu;
mod ppu;
mod save;

use crate::gb_apu::Apu;
use crate::Core;
use save::{Kind, Save};

pub const W: usize = 240;
pub const H: usize = 160;
const CLOCK: u32 = 16_777_216;
const SAMPLE_RATE: u32 = crate::SAMPLE_RATE;

/// Tiny BIOS: only the IRQ vector is real code; SWIs are handled in Rust (bios.rs).
const BIOS_IRQ: [u32; 6] = [
    0xE92D500F, // stmfd sp!, {r0-r3, r12, lr}
    0xE3A00301, // mov   r0, #0x04000000
    0xE28FE000, // add   lr, pc, #0
    0xE510F004, // ldr   pc, [r0, #-4]      (user handler at 0x03FFFFFC)
    0xE8BD500F, // ldmfd sp!, {r0-r3, r12, lr}
    0xE25EF004, // subs  pc, lr, #4
];

crate::snap_struct!(Dma { src, dst, count, on });
#[derive(Default, Clone, Copy)]
struct Dma {
    src: u32,
    dst: u32,
    count: u32,
    on: bool,
}

pub struct Gba {
    // ---- cpu (see cpu.rs)
    r: [u32; 16],
    cpsr: u32,
    bank_sp: [u32; 6],
    bank_lr: [u32; 6],
    bank_spsr: [u32; 6],
    fiq_r: [u32; 5],
    usr_r: [u32; 5],
    halted: bool,
    swi_wait: bool,
    wait: u32,
    /// wait states from WAITCNT, kept up to date on writes: ROM 16-bit, ROM 32-bit, save RAM, code 16, code 32
    wc: [u32; 5],
    // ---- memory
    bios: Vec<u8>,
    ewram: Vec<u8>,
    iwram: Vec<u8>,
    io: Vec<u8>,
    pal: Vec<u8>,
    vram: Vec<u8>,
    oam: Vec<u8>,
    rom: Vec<u8>,
    save: Save,
    // ---- timing
    line_cycle: u32,
    vcount: u32,
    hblank_done: bool,
    frame_done: bool,
    // ---- dma / timers
    dma: [Dma; 4],
    tm_counter: [u32; 4],
    tm_reload: [u16; 4],
    tm_acc: [u32; 4],
    // ---- ppu
    fb: Vec<u8>,
    bg_ref: [[i32; 2]; 2],
    // ---- sound
    apu: Apu,
    fifo: [VecDeque<i8>; 2],
    fifo_cur: [i8; 2],
    apu_acc: u32,
    snd_acc: u64,
    audio: Vec<f32>,
    hp: [f32; 2],
    hp_prev: [f32; 2],
    // ---- input
    buttons: u32,
    // ---- diagnostics: a sample of recent PCs
    trail: VecDeque<u32>,
    steps: u32,
    tracing: bool,
    ring: VecDeque<(u32, u32, bool, [u32; 16])>,
    crash: String,
    events: Vec<String>,
    printed: u32,
}

impl Gba {
    pub fn new(rom: Vec<u8>) -> Gba {
        let mut bios = vec![0u8; 0x4000];
        for (i, w) in BIOS_IRQ.iter().enumerate() {
            bios[0x18 + i * 4..0x1C + i * 4].copy_from_slice(&w.to_le_bytes());
        }
        let save = Save::detect(&rom);
        let mut apu = Apu::new();
        apu.external = true;
        let mut g = Gba {
            r: [0; 16],
            cpsr: 0x1F,
            bank_sp: [0x0300_7F00, 0, 0x0300_7FA0, 0x0300_7FE0, 0, 0],
            bank_lr: [0; 6],
            bank_spsr: [0; 6],
            fiq_r: [0; 5],
            usr_r: [0; 5],
            halted: false,
            swi_wait: false,
            wait: 0,
            bios,
            ewram: vec![0; 0x40000],
            iwram: vec![0; 0x8000],
            io: vec![0; 0x400],
            pal: vec![0; 0x400],
            vram: vec![0; 0x18000],
            oam: vec![0; 0x400],
            rom,
            save,
            wc: [5, 8, 5, 3, 6],
            line_cycle: 0,
            vcount: 0,
            hblank_done: false,
            frame_done: false,
            dma: [Dma::default(); 4],
            tm_counter: [0; 4],
            tm_reload: [0; 4],
            tm_acc: [0; 4],
            fb: vec![0xFF; W * H * 4],
            bg_ref: [[0; 2]; 2],
            apu,
            fifo: [VecDeque::with_capacity(32), VecDeque::with_capacity(32)],
            fifo_cur: [0; 2],
            apu_acc: 0,
            snd_acc: 0,
            audio: Vec::with_capacity(4096),
            hp: [0.0; 2],
            hp_prev: [0.0; 2],
            buttons: 0,
            trail: VecDeque::new(),
            steps: 0,
            tracing: crate::env_flag("EMU_TRACE"),
            ring: VecDeque::new(),
            crash: String::new(),
            events: Vec::new(),
            printed: 0,
        };
        g.r[13] = 0x0300_7F00;
        g.r[15] = 0x0800_0000;
        g.set_io16(0x130, 0x3FF);
        g.set_io16(0x88, 0x200);
        // identity affine matrices for BG2/BG3
        g.set_io16(0x20, 0x100);
        g.set_io16(0x26, 0x100);
        g.set_io16(0x30, 0x100);
        g.set_io16(0x36, 0x100);
        g
    }

    // ===================================================================== raw I/O helpers
    fn io16(&self, off: usize) -> u16 {
        u16::from_le_bytes([self.io[off], self.io[off + 1]])
    }
    fn io32(&self, off: usize) -> u32 {
        self.io16(off) as u32 | (self.io16(off + 2) as u32) << 16
    }
    fn set_io16(&mut self, off: usize, v: u16) {
        self.io[off..off + 2].copy_from_slice(&v.to_le_bytes());
    }
    fn raise(&mut self, bit: u16) {
        let f = self.io16(0x202) | bit;
        self.set_io16(0x202, f);
    }

    // ===================================================================== bus
    fn rom_byte(&self, off: usize) -> u8 {
        match self.rom.get(off) {
            Some(&b) => b,
            None => {
                let h = (off >> 1) as u16; // open bus: address / 2
                if off & 1 == 0 { h as u8 } else { (h >> 8) as u8 }
            }
        }
    }
    fn is_eeprom(&self, a: u32) -> bool {
        self.save.kind == Kind::Eeprom && (a >> 24) == 0x0D && (self.rom.len() <= 0x0100_0000 || a & 0x00FF_FF00 == 0x00FF_FF00)
    }
    fn vram_off(a: u32) -> usize {
        let o = (a & 0x1FFFF) as usize;
        if o >= 0x18000 { o - 0x8000 } else { o }
    }
    fn cost(&self, a: u32, wide: bool) -> u32 {
        match a >> 24 {
            0x02 => if wide { 6 } else { 3 },
            0x05 | 0x06 => if wide { 2 } else { 1 },
            0x08..=0x0D => if wide { self.wc[1] } else { self.wc[0] },
            0x0E | 0x0F => self.wc[2],
            _ => 1,
        }
    }
    /// WAITCNT changed: the costs of ROM and save accesses and of code fetches.
    fn update_wc(&mut self) {
        let wc = self.io16(0x204);
        let n = [5, 4, 3, 9][((wc >> 2) & 3) as usize];
        let s = if wc & 0x4000 != 0 { 1 } else { 1 + if wc & 0x10 != 0 { 1 } else { 2 } };
        self.wc = [n, n + if wc & 0x10 != 0 { 2 } else { 3 }, 1 + [4, 3, 2, 8][(wc & 3) as usize], s, s * 2];
    }

    pub(crate) fn read8(&mut self, a: u32) -> u8 {
        self.wait += self.cost(a, false);
        match a >> 24 {
            0x00 => if a < 0x4000 { self.bios[a as usize] } else { 0 },
            0x02 => self.ewram[(a & 0x3FFFF) as usize],
            0x03 => self.iwram[(a & 0x7FFF) as usize],
            0x04 => self.io_read8((a & 0xFFFFFF) as usize),
            0x05 => self.pal[(a & 0x3FF) as usize],
            0x06 => self.vram[Self::vram_off(a)],
            0x07 => self.oam[(a & 0x3FF) as usize],
            0x08..=0x0D => {
                if self.is_eeprom(a) { return self.save.ee_read() as u8; }
                self.rom_byte((a & 0x01FF_FFFF) as usize)
            }
            0x0E | 0x0F => self.save.read8(a),
            _ => 0,
        }
    }

    pub(crate) fn read16(&mut self, a: u32) -> u16 {
        let a = a & !1;
        self.wait += self.cost(a, false);
        match a >> 24 {
            0x02 => { let o = (a & 0x3FFFF) as usize; u16::from_le_bytes([self.ewram[o], self.ewram[o + 1]]) }
            0x03 => { let o = (a & 0x7FFF) as usize; u16::from_le_bytes([self.iwram[o], self.iwram[o + 1]]) }
            0x08..=0x0D => {
                if self.is_eeprom(a) { return self.save.ee_read(); }
                let o = (a & 0x01FF_FFFF) as usize;
                if o + 1 < self.rom.len() { u16::from_le_bytes([self.rom[o], self.rom[o + 1]]) } else { (o >> 1) as u16 }
            }
            0x0E | 0x0F => self.save.read8(a) as u16 * 0x0101,
            0x04 => {
                let o = (a & 0xFFFFFF) as usize;
                self.io_read8(o) as u16 | (self.io_read8(o + 1) as u16) << 8
            }
            _ => {
                let w = self.wait;
                let v = self.read8(a) as u16 | (self.read8(a + 1) as u16) << 8;
                self.wait = w;
                v
            }
        }
    }

    pub(crate) fn read32(&mut self, a: u32) -> u32 {
        let a = a & !3;
        match a >> 24 {
            0x03 => {
                self.wait += 1;
                let o = (a & 0x7FFF) as usize;
                u32::from_le_bytes([self.iwram[o], self.iwram[o + 1], self.iwram[o + 2], self.iwram[o + 3]])
            }
            0x0E | 0x0F => {
                self.wait += self.cost(a, false);
                self.save.read8(a) as u32 * 0x0101_0101
            }
            _ => {
                let w = self.wait + self.cost(a, true);
                let v = self.read16(a) as u32 | (self.read16(a + 2) as u32) << 16;
                self.wait = w;
                v
            }
        }
    }

    /// Instruction fetches (no data wait accounting).
    pub(crate) fn fetch16(&mut self, a: u32) -> u16 {
        let w = self.wait;
        let v = self.read16(a);
        self.wait = w;
        v
    }
    pub(crate) fn fetch32(&mut self, a: u32) -> u32 {
        let w = self.wait;
        let v = self.read32(a);
        self.wait = w;
        v
    }
    pub(crate) fn code_cost(&self, pc: u32, thumb: bool) -> u32 {
        match pc >> 24 {
            0x08..=0x0D => if thumb { self.wc[3] } else { self.wc[4] },
            0x02 => if thumb { 3 } else { 6 },
            _ => 1,
        }
    }

    pub(crate) fn write8(&mut self, a: u32, v: u8) {
        self.wait += self.cost(a, false);
        match a >> 24 {
            0x02 => self.ewram[(a & 0x3FFFF) as usize] = v,
            0x03 => self.iwram[(a & 0x7FFF) as usize] = v,
            0x04 => self.io_write8((a & 0xFFFFFF) as usize, v),
            0x05 => { let o = (a & 0x3FE) as usize; self.pal[o] = v; self.pal[o + 1] = v; }
            0x06 => {
                let o = Self::vram_off(a) & !1;
                let limit = if self.io16(0) & 7 >= 3 { 0x14000 } else { 0x10000 };
                if o < limit { self.vram[o] = v; self.vram[o + 1] = v; }
            }
            0x0E | 0x0F => self.save.write8(a, v),
            _ => {}
        }
    }

    pub(crate) fn write16(&mut self, a: u32, v: u16) {
        let a = a & !1;
        self.wait += self.cost(a, false);
        let [lo, hi] = v.to_le_bytes();
        match a >> 24 {
            0x02 => { let o = (a & 0x3FFFF) as usize; self.ewram[o] = lo; self.ewram[o + 1] = hi; }
            0x03 => {
                let o = (a & 0x7FFF) as usize;
                if self.tracing && (o & !3) == 0x5D90 && self.events.len() < 60 { self.events.push(format!("W16 {a:08X}={v:04X} pc={:08X}", self.r[15])); }
                self.iwram[o] = lo; self.iwram[o + 1] = hi;
            }
            0x04 => { let o = (a & 0xFFFFFF) as usize; self.io_write8(o, lo); self.io_write8(o + 1, hi); }
            0x05 => { let o = (a & 0x3FF) as usize; self.pal[o] = lo; self.pal[o + 1] = hi; }
            0x06 => { let o = Self::vram_off(a); self.vram[o] = lo; self.vram[o + 1] = hi; }
            0x07 => { let o = (a & 0x3FF) as usize; self.oam[o] = lo; self.oam[o + 1] = hi; }
            0x08..=0x0D => if self.is_eeprom(a) { self.save.ee_write(v); },
            0x0E | 0x0F => self.save.write8(a, lo),
            _ => {}
        }
    }

    pub(crate) fn write32(&mut self, a: u32, v: u32) {
        let a = a & !3;
        match a >> 24 {
            0x0E | 0x0F => self.write8(a, v as u8),
            _ => {
                let w = self.wait + self.cost(a, true);
                self.write16(a, v as u16);
                self.write16(a + 2, (v >> 16) as u16);
                self.wait = w;
            }
        }
    }

    // ===================================================================== I/O registers
    fn io_read8(&mut self, o: usize) -> u8 {
        if o >= 0x400 {
            return 0;
        }
        match o {
            0x004 => {
                let mut s = self.io[4] & 0xF8;
                if (160..227).contains(&self.vcount) { s |= 1; }
                if self.line_cycle >= 1006 { s |= 2; }
                if self.vcount == self.io[5] as u32 { s |= 4; }
                s
            }
            0x006 => self.vcount as u8,
            0x007 => 0,
            0x060..=0x09F => match Self::psg_reg(o) {
                Some(r) => self.apu.read(r),
                None => self.io[o],
            },
            0x100..=0x10F => {
                let t = (o - 0x100) / 4;
                match o & 3 {
                    0 => self.tm_counter[t] as u8,
                    1 => (self.tm_counter[t] >> 8) as u8,
                    _ => self.io[o],
                }
            }
            0x130 => !(self.buttons as u8),
            0x131 => (!(self.buttons >> 8) as u8) & 3,
            _ => self.io[o],
        }
    }

    /// GBA sound register byte -> Game Boy register index used by the shared APU.
    fn psg_reg(o: usize) -> Option<usize> {
        Some(match o {
            0x60 => 0x10, 0x62 => 0x11, 0x63 => 0x12, 0x64 => 0x13, 0x65 => 0x14,
            0x68 => 0x16, 0x69 => 0x17, 0x6C => 0x18, 0x6D => 0x19,
            0x70 => 0x1A, 0x72 => 0x1B, 0x73 => 0x1C, 0x74 => 0x1D, 0x75 => 0x1E,
            0x78 => 0x20, 0x79 => 0x21, 0x7C => 0x22, 0x7D => 0x23,
            0x80 => 0x24, 0x81 => 0x25, 0x84 => 0x26,
            0x90..=0x9F => 0x30 + (o - 0x90),
            _ => return None,
        })
    }

    fn io_write8(&mut self, o: usize, v: u8) {
        if o >= 0x400 {
            return;
        }
        if o == 0x204 || o == 0x205 { self.io[o] = v; self.update_wc(); return; }
        match o {
            0x004 => self.io[4] = (self.io[4] & 7) | (v & 0xF8),
            0x006 | 0x007 | 0x130 | 0x131 => {}
            0x060..=0x09F => {
                if let Some(r) = Self::psg_reg(o) {
                    self.apu.write(r, v);
                }
                self.io[o] = v;
                if o == 0x83 {
                    if v & 0x08 != 0 { self.fifo[0].clear(); }
                    if v & 0x80 != 0 { self.fifo[1].clear(); }
                    self.io[o] = v & 0x77;
                }
            }
            0x0A0..=0x0A7 => {
                let ch = (o - 0xA0) / 4;
                if self.fifo[ch].len() < 32 {
                    self.fifo[ch].push_back(v as i8);
                }
            }
            0x100..=0x10F => {
                let t = (o - 0x100) / 4;
                match o & 3 {
                    0 => self.tm_reload[t] = (self.tm_reload[t] & 0xFF00) | v as u16,
                    1 => self.tm_reload[t] = (self.tm_reload[t] & 0x00FF) | (v as u16) << 8,
                    2 => {
                        let was = self.io[o] & 0x80 != 0;
                        self.io[o] = v;
                        if !was && v & 0x80 != 0 {
                            self.tm_counter[t] = self.tm_reload[t] as u32;
                            self.tm_acc[t] = 0;
                        }
                    }
                    _ => self.io[o] = v,
                }
            }
            0x202 | 0x203 => self.io[o] &= !v,
            0x301 => {
                if v & 0x80 == 0 { self.halted = true; }
            }
            _ => {
                self.io[o] = v;
                match o {
                    0x28..=0x2F | 0x38..=0x3F => {
                        let k = (o - 0x28) / 0x10;
                        self.latch_ref(k);
                    }
                    0xBB | 0xC7 | 0xD3 | 0xDF => {
                        let ch = (o - 0xBB) / 12;
                        self.dma_control(ch);
                    }
                    _ => {}
                }
            }
        }
    }

    fn latch_ref(&mut self, k: usize) {
        let base = 0x28 + k * 0x10;
        let sx = ((self.io32(base) << 4) as i32) >> 4;
        let sy = ((self.io32(base + 4) << 4) as i32) >> 4;
        self.bg_ref[k] = [sx, sy];
    }

    // ===================================================================== DMA
    fn dma_control(&mut self, ch: usize) {
        let base = 0xB0 + ch * 12;
        let ctl = self.io16(base + 10);
        let on = ctl & 0x8000 != 0;
        if on && !self.dma[ch].on {
            let smask = if ch == 0 { 0x07FF_FFFF } else { 0x0FFF_FFFF };
            let dmask = if ch == 3 { 0x0FFF_FFFF } else { 0x07FF_FFFF };
            let mut count = self.io16(base + 8) as u32;
            if count == 0 { count = if ch == 3 { 0x10000 } else { 0x4000 }; }
            self.dma[ch] = Dma { src: self.io32(base) & smask, dst: self.io32(base + 4) & dmask, count, on: true };
            if (ctl >> 12) & 3 == 0 {
                self.dma_run(ch); // clears `on` itself when finished
            }
            return;
        }
        self.dma[ch].on = on;
    }

    fn dma_trigger(&mut self, timing: u16) {
        for ch in 0..4 {
            if self.dma[ch].on && (self.io16(0xB0 + ch * 12 + 10) >> 12) & 3 == timing {
                self.dma_run(ch);
            }
        }
    }

    fn dma_run(&mut self, ch: usize) {
        let base = 0xB0 + ch * 12;
        let ctl = self.io16(base + 10);
        let timing = (ctl >> 12) & 3;
        let sound = timing == 3 && (ch == 1 || ch == 2);
        let wide = ctl & 0x400 != 0 || sound;
        let size = if wide { 4 } else { 2 };
        let dst_ctl = (ctl >> 5) & 3;
        let src_ctl = (ctl >> 7) & 3;
        let count = if sound { 4 } else { self.dma[ch].count };
        let step = |c: u16| -> i32 { match c { 0 | 3 => size, 1 => -size, _ => 0 } };
        let (ds, ss) = (if sound { 0 } else { step(dst_ctl) }, step(src_ctl));
        let (mut src, mut dst) = (self.dma[ch].src, self.dma[ch].dst);
        if self.tracing && self.events.len() < 60 && !sound { self.events.push(format!("DMA{ch} {src:08X}->{dst:08X} n={count} ctl={ctl:04X}")); }
        if ch == 3 && (dst >> 24) == 0x0D && self.save.kind == Kind::Eeprom {
            match count {
                9 | 73 => self.save.set_eeprom_bits(6),
                17 | 81 => self.save.set_eeprom_bits(14),
                _ => {}
            }
        }
        let w = self.wait;
        for _ in 0..count {
            if wide {
                let v = self.read32(src);
                self.write32(dst, v);
            } else {
                let v = self.read16(src);
                self.write16(dst, v);
            }
            src = src.wrapping_add(ss as u32);
            dst = dst.wrapping_add(ds as u32);
        }
        self.wait = w + count * 2 + 2;
        self.dma[ch].src = src;
        self.dma[ch].dst = dst;
        if ctl & 0x4000 != 0 {
            self.raise(1 << (8 + ch));
        }
        if ctl & 0x200 != 0 && timing != 0 {
            let mut c = self.io16(base + 8) as u32;
            if c == 0 { c = if ch == 3 { 0x10000 } else { 0x4000 }; }
            self.dma[ch].count = c;
            if dst_ctl == 3 {
                let dmask = if ch == 3 { 0x0FFF_FFFF } else { 0x07FF_FFFF };
                self.dma[ch].dst = self.io32(base + 4) & dmask;
            }
        } else {
            self.dma[ch].on = false;
            self.set_io16(base + 10, ctl & 0x7FFF);
        }
    }

    // ===================================================================== timers + sound FIFO
    fn timers_step(&mut self, cycles: u32) {
        if (self.io[0x102] | self.io[0x106] | self.io[0x10A] | self.io[0x10E]) & 0x80 == 0 { return; }
        for i in 0..4 {
            let ctl = self.io[0x102 + i * 4];
            if ctl & 0x80 == 0 || (i > 0 && ctl & 4 != 0) {
                continue;
            }
            let shift = [0, 6, 8, 10][(ctl & 3) as usize];
            self.tm_acc[i] += cycles;
            let ticks = self.tm_acc[i] >> shift;
            self.tm_acc[i] &= (1 << shift) - 1;
            if ticks == 0 {
                continue;
            }
            let mut c = self.tm_counter[i] + ticks;
            while c >= 0x10000 {
                c = c - 0x10000 + self.tm_reload[i] as u32;
                self.timer_overflow(i);
            }
            self.tm_counter[i] = c;
        }
    }

    fn timer_overflow(&mut self, i: usize) {
        if self.io[0x102 + i * 4] & 0x40 != 0 {
            self.raise(1 << (3 + i));
        }
        if i < 2 {
            let cnt = self.io16(0x82);
            for ch in 0..2 {
                if ((cnt >> (10 + ch * 4)) & 1) as usize == i {
                    if let Some(s) = self.fifo[ch].pop_front() {
                        self.fifo_cur[ch] = s;
                    }
                    if self.fifo[ch].len() <= 16 {
                        let target = 0x0400_00A0 + ch as u32 * 4;
                        for d in 1..3 {
                            let ctl = self.io16(0xB0 + d * 12 + 10);
                            if self.dma[d].on && (ctl >> 12) & 3 == 3 && self.dma[d].dst == target {
                                self.dma_run(d);
                            }
                        }
                    }
                }
            }
        }
        if i < 3 {
            let next = 0x102 + (i + 1) * 4;
            if self.io[next] & 0x84 == 0x84 {
                self.tm_counter[i + 1] += 1;
                if self.tm_counter[i + 1] >= 0x10000 {
                    self.tm_counter[i + 1] = self.tm_reload[i + 1] as u32;
                    self.timer_overflow(i + 1);
                }
            }
        }
    }

    fn push_sample(&mut self) {
        let mut out = [0f32; 2];
        if self.apu.powered() {
            let (pl, pr) = self.apu.current();
            let cnt = self.io16(0x82);
            let psg = [0.25, 0.5, 1.0, 0.0][(cnt & 3) as usize] * 0.5;
            out = [pl * psg, pr * psg];
            for ch in 0..2 {
                let vol = if cnt & (4 << ch) != 0 { 1.0 } else { 0.5 };
                let s = self.fifo_cur[ch] as f32 / 128.0 * vol;
                if cnt & (0x200 << (ch * 4)) != 0 { out[0] += s; }
                if cnt & (0x100 << (ch * 4)) != 0 { out[1] += s; }
            }
        }
        for c in 0..2 {
            let o = out[c] - self.hp_prev[c] + 0.996 * self.hp[c];
            self.hp_prev[c] = out[c];
            self.hp[c] = o;
        }
        if self.audio.len() < 48_000 {
            self.audio.push((self.hp[0] * 0.7).clamp(-1.0, 1.0));
            self.audio.push((self.hp[1] * 0.7).clamp(-1.0, 1.0));
        }
    }

    // ===================================================================== time
    fn advance(&mut self, cycles: u32) {
        self.timers_step(cycles);
        self.apu_acc += cycles;
        let gb = self.apu_acc / 4;
        self.apu_acc %= 4;
        if gb > 0 {
            self.apu.step(gb);
        }
        self.snd_acc += cycles as u64 * SAMPLE_RATE as u64;
        while self.snd_acc >= CLOCK as u64 {
            self.snd_acc -= CLOCK as u64;
            self.push_sample();
        }

        self.line_cycle += cycles;
        if !self.hblank_done && self.line_cycle >= 1006 {
            self.hblank_done = true;
            if self.vcount < 160 {
                self.render_line(self.vcount as usize);
                self.dma_trigger(2);
            }
            if self.io[4] & 0x10 != 0 {
                self.raise(2);
            }
        }
        if self.line_cycle >= 1232 {
            self.line_cycle -= 1232;
            self.hblank_done = false;
            self.vcount += 1;
            if self.vcount == 160 {
                if self.io[4] & 0x08 != 0 {
                    self.raise(1);
                }
                self.dma_trigger(1);
                self.latch_ref(0);
                self.latch_ref(1);
                self.frame_done = true;
            } else if self.vcount == 228 {
                self.vcount = 0;
            }
            if self.vcount == self.io[5] as u32 && self.io[4] & 0x20 != 0 {
                self.raise(4);
            }
        }
    }

    fn next_event(&self) -> u32 {
        let to = if self.line_cycle < 1006 { 1006 - self.line_cycle } else { 1232 - self.line_cycle };
        to.clamp(1, 64)
    }
}

// the BIOS, the ROM and the diagnostics (trail, ring, crash, events) are left out
crate::snap_struct!(Gba {
    r, cpsr, bank_sp, bank_lr, bank_spsr, fiq_r, usr_r, halted, swi_wait, wait,
    ewram, iwram, io, pal, vram, oam, save,
    line_cycle, vcount, hblank_done, frame_done, dma, tm_counter, tm_reload, tm_acc, fb, bg_ref,
    apu, fifo, fifo_cur, apu_acc, snd_acc, audio, hp, hp_prev, buttons,
});
const STATE_VERSION: u16 = 1;

impl Core for Gba {
    // RetroAchievements layout: $000000 IWRAM (32 KB), $008000 EWRAM (256 KB), $048000 save RAM (64 KB)
    fn peek(&self, addr: u32) -> Option<u8> {
        let a = addr as usize;
        Some(match addr {
            0x000000..=0x007FFF => self.iwram[a],
            0x008000..=0x047FFF => self.ewram[a - 0x8000],
            0x048000..=0x057FFF => *self.save.data.get(a - 0x48000).unwrap_or(&0xFF),
            _ => return None,
        })
    }
    fn ra_console(&self) -> u32 { 5 }
    fn poke(&mut self, addr: u32, val: u8) {
        let a = addr as usize;
        match addr {
            0x000000..=0x007FFF => self.iwram[a] = val,
            0x008000..=0x047FFF => self.ewram[a - 0x8000] = val,
            _ => {}
        }
    }
    fn save_state(&self) -> Vec<u8> { crate::state::save_all("GBA", STATE_VERSION, self) }
    fn load_state(&mut self, data: &[u8]) -> bool {
        let keep = self.save_state();
        if crate::state::load_all("GBA", STATE_VERSION, self, data).is_ok() { return true; }
        let _ = crate::state::load_all("GBA", STATE_VERSION, self, &keep);
        false
    }
    fn run_frame(&mut self) {
        self.frame_done = false;
        let mut spent = 0u32;
        while !self.frame_done && spent < 280_896 * 2 {
            let pending = self.io16(0x200) & self.io16(0x202) & 0x3FFF;
            if pending != 0 {
                self.halted = false;
                if self.io[0x208] & 1 != 0 && self.cpsr & 0x80 == 0 {
                    self.irq();
                }
            }
            self.steps = self.steps.wrapping_add(1);
            if self.steps & 0xFFF == 0 {
                if self.trail.len() == 12 { self.trail.pop_front(); }
                self.trail.push_back(self.r[15]);
            }
            let c = if self.halted { self.next_event() } else { self.cpu_step() };
            self.advance(c);
            spent += c;
        }
    }
    fn framebuffer(&self) -> &[u8] { &self.fb }
    fn width(&self) -> usize { W }
    fn height(&self) -> usize { H }
    fn set_buttons(&mut self, b: u32) {
        self.buttons = b & 0x3FF;
        // keypad interrupt
        let cnt = self.io16(0x132);
        if cnt & 0x4000 != 0 {
            let sel = cnt & 0x3FF;
            let hit = if cnt & 0x8000 != 0 { self.buttons as u16 & sel == sel } else { self.buttons as u16 & sel != 0 };
            if hit { self.raise(0x1000); }
        }
    }
    fn take_audio(&mut self, out: &mut Vec<f32>) {
        out.extend_from_slice(&self.audio);
        self.audio.clear();
    }
    fn save_ram(&self) -> &[u8] { &self.save.data }
    fn load_save_ram(&mut self, data: &[u8]) { self.save.load(data); }
    fn fps(&self) -> f64 { CLOCK as f64 / 280_896.0 }
    fn rom_region(&self) -> (usize, usize) { (self.rom.as_ptr() as usize, self.rom.len()) }
    fn debug(&self) -> String {
        let mut s = format!(
            "pc={:08X} cpsr={:08X} halted={} swi_wait={} dispcnt={:04X} ie={:04X} if={:04X} ime={} vcount={} save={:?}/{}\nr=",
            self.r[15], self.cpsr, self.halted, self.swi_wait, self.io16(0), self.io16(0x200), self.io16(0x202),
            self.io[0x208], self.vcount, self.save.kind, self.save.ee_bits
        );
        for v in &self.r { s += &format!("{v:08X} "); }
        let nz = |v: &[u8]| v.iter().filter(|&&b| b != 0).count();
        s += &format!(
            "\nvram_nz={} pal_nz={} oam_nz={} bg0cnt={:04X} bg0hofs={:04X} pal0-7={:02X?}",
            nz(&self.vram), nz(&self.pal), nz(&self.oam), self.io16(8), self.io16(0x10), &self.pal[0..16]
        );
        s += "\ntrail=";
        for v in &self.trail { s += &format!("{v:08X} "); }
        s += "\nEVENTS:\n"; s += &self.events.join("\n");
        if !self.crash.is_empty() { s += "\nFIRST BAD JUMP:\n"; s += &self.crash; }
        s
    }
}
