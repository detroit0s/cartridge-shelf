//! Sony PlayStation: an R3000A at 33.87 MHz with the GTE, 2 MB of RAM and the 1 KB scratchpad,
//! the GPU, the SPU, the CD-ROM controller with the disc image, the MDEC, seven DMA channels, the
//! three timers, the interrupt controller, the controller and memory card port, and the BIOS
//! from the games card's bios folder (a PS-X EXE runs without it). 263 lines per frame (NTSC).
//!
//! RetroAchievements layout (`peek`): $000000-$1FFFFF the RAM (console id 12).

pub mod cdrom;
pub mod cpu;
pub mod gpu;
pub mod gte;
#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
pub mod jit;
pub mod mdec;
pub mod spu;

use crate::prelude::*;
use crate::{btn, Core, SAMPLE_RATE};
use cdrom::{Cdrom, Disc};
use cpu::Cpu;
use gpu::Gpu;
use mdec::Mdec;
use spu::Spu;
use std::path::Path;

const CPU_HZ: u64 = 33_868_800;
const LINE_CYCLES: u32 = 2172;   // 3413 GPU clocks of the 53.69 MHz clock
const LINES: u32 = 263;
const LINES_PAL: u32 = 314;
const SPU_CYCLES: u32 = 768;      // 44.1 kHz

crate::snap_struct!(Timer { count, mode, target, fired });
#[derive(Clone, Copy, Default)]
struct Timer { count: u32, mode: u32, target: u32, fired: bool }
impl Timer {
    /// `n` ticks of the timer's clock; true when it raises its interrupt.
    fn tick(&mut self, n: u32) -> bool {
        if n == 0 { return false; }
        let mut irq = false;
        let before = self.count;
        self.count += n;
        let target = self.target & 0xFFFF;
        if before <= target && self.count > target || (target == 0 && before == 0) {
            self.mode |= 1 << 11;
            if self.mode & 8 != 0 { self.count = if target == 0 { 0 } else { (self.count - target - 1) % (target + 1) }; }
            if self.mode & 0x10 != 0 { irq = true; }
        }
        if self.count > 0xFFFF { self.mode |= 1 << 12; self.count &= 0xFFFF; if self.mode & 0x20 != 0 { irq = true; } }
        if irq {
            if self.mode & 0x40 == 0 && self.fired { return false; }
            self.fired = true;
            return true;
        }
        false
    }
}

crate::snap_struct!(Sio { ctrl, mode, baud, stat_irq, rx, dev, step, cmd, sector, checksum, ack_delay, card_flag, card_dirty, wr_err });
#[derive(Clone, Default)]
struct Sio { ctrl: u16, mode: u16, baud: u16, stat_irq: bool, rx: VecDeque<u8>, dev: u8, step: u8, cmd: u8, sector: u16, checksum: u8, ack_delay: i32, card_flag: u8, card_dirty: bool, wr_err: bool }

crate::snap_struct!(Psx {
    cpu, gpu, spu, cdrom, mdec, ram, scratch, i_stat, i_mask, dma_madr, dma_bcr, dma_chcr, dpcr, dicr, dma1_pending, timers, sio, memcard, memcard_used, mem_ctrl, ram_size, cache_ctrl,
    line, line_acc, spu_acc, dot_acc, buttons, rs_frac, rs_last, frames, stall,
});
pub struct Psx {
    cpu: Cpu, gpu: Gpu, spu: Spu, cdrom: Cdrom, mdec: Mdec,
    ram: Vec<u8>, scratch: Vec<u8>, bios: Vec<u8>,
    i_stat: u32, i_mask: u32,
    dma_madr: [u32; 7], dma_bcr: [u32; 7], dma_chcr: [u32; 7], dpcr: u32, dicr: u32,
    dma1_pending: bool,
    timers: [Timer; 3],
    sio: Sio,
    memcard: Vec<u8>, memcard_used: bool,
    mem_ctrl: [u32; 9], ram_size: u32, cache_ctrl: u32,
    line: u32, line_acc: i64, spu_acc: u32, dot_acc: u32,
    buttons: u32,
    rs_frac: u32, rs_last: (i16, i16),
    frames: u64,
    stall: u32,
    audio: Vec<f32>,
    /// Decoded instructions for every RAM and BIOS word (RAM entries cleared on writes).
    icache: Vec<cpu::Dec>,
    /// The recompiler (None on targets without one, or with CARTRIDGE_PSX_INTERP set) and what its code reads.
    #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
    jit: Option<Box<jit::Jit>>,
    ram_ptr: *mut u8,
    code_pages_ptr: *mut u8,
    jit_cond: u32,
}
// the raw pointers point into the machine's own vectors
unsafe impl Send for Psx {}

const BIOS_NAMES: &[&str] = &["scph1001.bin", "scph5501.bin", "scph7001.bin", "scph7501.bin", "scph5500.bin", "scph5502.bin", "scph7502.bin", "scph1000.bin", "scph5000.bin", "scph7000.bin", "scph9002.bin", "scph101.bin", "psxonpsp660.bin", "ps1_rom.bin"];

impl Psx {
    fn build(bios: Vec<u8>, disc: Option<Disc>) -> Psx {
        let mut p = Psx {
            cpu: Cpu::new(), gpu: Gpu::new(), spu: Spu::new(), cdrom: Cdrom::new(disc), mdec: Mdec::new(),
            ram: vec![0; 0x200000], scratch: vec![0; 0x400], bios,
            i_stat: 0, i_mask: 0, dma_madr: [0; 7], dma_bcr: [0; 7], dma_chcr: [0; 7], dpcr: 0x07654321, dicr: 0, dma1_pending: false,
            timers: [Timer::default(); 3], sio: Sio::default(), memcard: vec![0; 0x20000], memcard_used: false,
            mem_ctrl: [0; 9], ram_size: 0, cache_ctrl: 0, line: 0, line_acc: 0, spu_acc: 0, dot_acc: 0, buttons: 0, rs_frac: 0, rs_last: (0, 0), frames: 0, stall: 0,
            audio: Vec::with_capacity(8192),
            icache: vec![cpu::Dec { op: cpu::INVALID, ..Default::default() }; 0x80000 + 0x20000],
            #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
            jit: None,
            ram_ptr: core::ptr::null_mut(), code_pages_ptr: core::ptr::null_mut(), jit_cond: 0,
        };
        p.ram_ptr = p.ram.as_mut_ptr();
        #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
        if std::env::var_os("CARTRIDGE_PSX_INTERP").is_none() {
            if let Some(mut j) = jit::Jit::new(jit::layout()) { p.code_pages_ptr = j.code_pages.as_mut_ptr(); p.jit = Some(Box::new(j)); }
        }
        p.sio.card_flag = 0x08;
        // a fresh memory card: the directory frames as the BIOS formats them
        p.memcard[0] = b'M'; p.memcard[1] = b'C'; p.memcard[0x7F] = 0x0E;
        for i in 1..16 { let f = i * 0x80; p.memcard[f] = 0xA0; p.memcard[f + 8] = 0xFF; p.memcard[f + 9] = 0xFF; p.memcard[f + 0x7F] = 0xA0; }
        for i in 16..36 { let f = i * 0x80; p.memcard[f] = 0xFF; p.memcard[f + 1] = 0xFF; p.memcard[f + 2] = 0xFF; p.memcard[f + 3] = 0xFF; }
        p
    }
    /// A disc from its image with the BIOS from `bios_dir`; None without either.
    pub fn new_disc(path: &Path, bios_dir: Option<&Path>) -> Option<Psx> {
        let disc = Disc::open(path)?;
        let dir = bios_dir?;
        let mut bios = None;
        for n in BIOS_NAMES { if let Ok(b) = std::fs::read(dir.join(n)) { if b.len() == 0x80000 { bios = Some(b); break; } } }
        if bios.is_none() {
            if let Ok(rd) = std::fs::read_dir(dir) {
                for e in rd.flatten() {
                    let name = e.file_name().to_string_lossy().to_ascii_lowercase();
                    if (name.starts_with("scph") || name.starts_with("ps1") || name.contains("psx")) && name.ends_with(".bin") { if let Ok(b) = std::fs::read(e.path()) { if b.len() == 0x80000 { bios = Some(b); break; } } }
                }
            }
        }
        Some(Psx::build(bios?, Some(disc)))
    }
    /// A PS-X EXE run straight from RAM (no BIOS).
    pub fn new_exe(exe: Vec<u8>) -> Option<Psx> {
        if exe.len() < 0x800 || &exe[..8] != b"PS-X EXE" { return None; }
        let rd = |o: usize| u32::from_le_bytes([exe[o], exe[o + 1], exe[o + 2], exe[o + 3]]);
        let (pc, gp, dest, size, sp) = (rd(0x10), rd(0x14), rd(0x18), rd(0x1C), rd(0x30));
        let mut p = Psx::build(Vec::new(), None);
        let n = (size as usize).min(exe.len() - 0x800);
        let d = (dest & 0x1FFFFF) as usize;
        if d + n <= p.ram.len() { p.ram[d..d + n].copy_from_slice(&exe[0x800..0x800 + n]); }
        p.cpu.start(pc, gp, if sp == 0 { 0x801FFF00 } else { sp });
        Some(p)
    }

    // ---- interrupts
    fn update_irq(&mut self) { self.cpu.set_irq(self.i_stat & self.i_mask != 0); }
    fn raise(&mut self, bit: u32) { self.i_stat |= 1 << bit; self.update_irq(); }

    // ---- the pads and the memory card
    fn pad_buttons(&self) -> u16 {
        let b = self.buttons; let on = |m: u32| b & m != 0;
        let mut v = 0u16;
        if on(btn::SELECT) { v |= 1; } if on(btn::START) { v |= 1 << 3; }
        if on(btn::UP) { v |= 1 << 4; } if on(btn::RIGHT) { v |= 1 << 5; } if on(btn::DOWN) { v |= 1 << 6; } if on(btn::LEFT) { v |= 1 << 7; }
        if on(btn::L2) { v |= 1 << 8; } if on(btn::R2) { v |= 1 << 9; } if on(btn::L) { v |= 1 << 10; } if on(btn::R) { v |= 1 << 11; }
        if on(btn::X) { v |= 1 << 12; } if on(btn::A) { v |= 1 << 13; } if on(btn::B) { v |= 1 << 14; } if on(btn::Y) { v |= 1 << 15; }
        !v
    }
    fn sio_byte(&mut self, tx: u8) {
        let buttons = self.pad_buttons();
        let s = &mut self.sio;
        if s.ctrl & 2 == 0 { s.rx.push_back(0xFF); return; }   // nothing selected
        if s.ctrl & 0x2000 != 0 { s.rx.push_back(0xFF); return; }   // port 2: nothing there
        let mut ack = true;
        let reply: u8 = match s.dev {
            0 => match tx { 0x01 => { s.dev = 1; s.step = 1; 0xFF } 0x81 => { s.dev = 2; s.step = 1; 0xFF } _ => { ack = false; 0xFF } },
            1 => {
                let r = match s.step { 1 => if tx == 0x42 { 0x41 } else { ack = false; 0xFF }, 2 => 0x5A, 3 => buttons as u8, 4 => { ack = false; (buttons >> 8) as u8 } _ => { ack = false; 0xFF } };
                s.step += 1; r
            }
            _ => {
                let card = &mut self.memcard;
                let r = match (s.cmd, s.step) {
                    (_, 1) => { s.cmd = tx; if matches!(tx, 0x52 | 0x57 | 0x53) { s.card_flag } else { ack = false; 0xFF } }
                    (_, 2) => 0x5A, (_, 3) => 0x5D,
                    (0x53, 4) => 0x5C, (0x53, 5) => 0x5D, (0x53, 6) => 0x04, (0x53, 7) => 0x00, (0x53, 8) => 0x00, (0x53, 9) => { ack = false; 0x80 }
                    (_, 4) => { s.sector = (tx as u16) << 8; 0x00 }
                    (_, 5) => { s.sector |= tx as u16; s.checksum = (s.sector >> 8) as u8 ^ s.sector as u8; tx }
                    (0x52, 6) => 0x5C, (0x52, 7) => 0x5D,
                    (0x52, 8) => if s.sector < 0x400 { (s.sector >> 8) as u8 } else { 0xFF }, (0x52, 9) => if s.sector < 0x400 { s.sector as u8 } else { 0xFF },
                    (0x52, 10..=137) => { let i = (s.sector as usize & 0x3FF) * 128 + (s.step as usize - 10); let b = card[i]; s.checksum ^= b; b }
                    (0x52, 138) => s.checksum,
                    (0x52, 139) => { ack = false; 0x47 }
                    (0x57, 6..=133) => { if s.sector < 0x400 { let i = (s.sector as usize) * 128 + (s.step as usize - 6); card[i] = tx; s.card_dirty = true; } s.checksum ^= tx; tx }
                    (0x57, 134) => { s.wr_err = tx != s.checksum; tx }
                    (0x57, 135) => 0x5C, (0x57, 136) => 0x5D,
                    (0x57, 137) => { ack = false; s.card_flag &= !0x08; if s.sector >= 0x400 { 0xFF } else if s.wr_err { 0x4E } else { 0x47 } }
                    _ => { ack = false; 0xFF }
                };
                s.step += 1;
                if s.card_dirty { self.memcard_used = true; s.card_dirty = false; }
                r
            }
        };
        s.rx.push_back(reply);
        if ack { s.ack_delay = if s.dev == 2 { 1500 } else { 500 }; } else { s.dev = 0; s.step = 0; }
    }
    fn sio_read(&mut self, off: u32, size: u32) -> u32 {
        let s = &mut self.sio;
        match off {
            0x0 => { let v = s.rx.pop_front().unwrap_or(0xFF) as u32; if size == 4 { v | 0xFFFFFF00 & 0 } else { v } }
            0x4 => 1 | ((!s.rx.is_empty() as u32) << 1) | 1 << 2 | ((s.ack_delay > 0) as u32) << 7 | (s.stat_irq as u32) << 9,
            0x8 => s.mode as u32, 0xA => s.ctrl as u32, 0xE => s.baud as u32,
            _ => 0,
        }
    }
    fn sio_write(&mut self, off: u32, v: u32) {
        match off {
            0x0 => self.sio_byte(v as u8),
            0x8 => self.sio.mode = v as u16,
            0xA => {
                let s = &mut self.sio;
                let was = s.ctrl;
                s.ctrl = v as u16;
                if v & 0x10 != 0 { s.stat_irq = false; }
                if v & 0x40 != 0 { s.ctrl = 0; s.rx.clear(); s.dev = 0; s.step = 0; s.stat_irq = false; }
                if was & 2 != 0 && v & 2 == 0 { s.dev = 0; s.step = 0; }
            }
            0xE => self.sio.baud = v as u16,
            _ => {}
        }
    }

    // ---- DMA
    fn dma_write(&mut self, ch: usize, reg: u32, v: u32) {
        match reg {
            0 => self.dma_madr[ch] = v & 0xFFFFFF,
            4 => self.dma_bcr[ch] = v,
            _ => {
                let v = if ch == 6 { (v & 0x5100_0000) | 2 } else { v };
                self.dma_chcr[ch] = v;
                let sync = (v >> 9) & 3;
                if v & (1 << 24) != 0 && (sync != 0 || v & (1 << 28) != 0) && self.dpcr & (8 << (ch * 4)) != 0 { self.dma_run(ch); }
            }
        }
    }
    fn dma_done(&mut self, ch: usize) {
        self.dma_chcr[ch] &= !((1 << 24) | (1 << 28));
        if self.dicr & (1 << (16 + ch)) != 0 && self.dicr & (1 << 23) != 0 {
            let was = self.dicr_master();
            self.dicr |= 1 << (24 + ch);
            if !was && self.dicr_master() { self.raise(3); }
        }
    }
    fn dicr_master(&self) -> bool { self.dicr & (1 << 15) != 0 || (self.dicr & (1 << 23) != 0 && self.dicr & 0x7F00_0000 != 0) }
    fn dma_run(&mut self, ch: usize) {
        let chcr = self.dma_chcr[ch]; let madr = self.dma_madr[ch]; let bcr = self.dma_bcr[ch];
        let to_ram = chcr & 1 == 0; let step: i32 = if chcr & 2 != 0 { -4 } else { 4 };
        let sync = (chcr >> 9) & 3;
        let words = match sync { 0 => { let n = bcr & 0xFFFF; if n == 0 { 0x10000 } else { n } } _ => { let bs = bcr & 0xFFFF; let ba = bcr >> 16; (if bs == 0 { 0x10000 } else { bs }) * (if ba == 0 { 1 } else { ba }) } };
        let mut addr = madr;
        match ch {
            6 => {
                for i in 0..words {
                    let v = if i == words - 1 { 0xFFFFFF } else { addr.wrapping_sub(4) & 0xFFFFFF };
                    self.ram_write32(addr, v);
                    addr = addr.wrapping_sub(4);
                }
                self.stall += words;
            }
            2 if sync == 2 => {
                let mut guard = 0;
                loop {
                    let header = self.ram_read32(addr);
                    let n = header >> 24;
                    for i in 1..=n { let w = self.ram_read32(addr.wrapping_add(i * 4)); self.gpu.gp0(w); }
                    self.stall += n + 1;
                    addr = header & 0xFFFFFF;
                    guard += 1;
                    if addr & 0x800000 != 0 || guard > 0x10000 { break; }
                }
                self.dma_madr[ch] = addr;
            }
            2 => {
                for _ in 0..words {
                    if to_ram { let v = self.gpu.read(); self.ram_write32(addr, v); } else { let v = self.ram_read32(addr); self.gpu.gp0(v); }
                    addr = addr.wrapping_add(step as u32);
                }
                self.stall += words;
            }
            0 => { for _ in 0..words { let v = self.ram_read32(addr); self.mdec.write(v); addr = addr.wrapping_add(step as u32); } self.stall += words; }
            1 => {
                if self.mdec.output.len() < words as usize { self.dma1_pending = true; return; }
                for _ in 0..words { let v = self.mdec.read(); self.ram_write32(addr, v); addr = addr.wrapping_add(step as u32); }
                self.stall += words;
            }
            3 => { for _ in 0..words { let v = self.cdrom.read_data_word(); self.ram_write32(addr, v); addr = addr.wrapping_add(step as u32); } self.stall += words * 40; }
            4 => {
                for _ in 0..words {
                    if to_ram { let v = self.spu.dma_read(); self.ram_write32(addr, v); } else { let v = self.ram_read32(addr); self.spu.dma_write(v); }
                    addr = addr.wrapping_add(step as u32);
                }
                self.stall += words * 4;
            }
            _ => {}
        }
        if sync == 1 { self.dma_madr[ch] = addr & 0xFFFFFF; self.dma_bcr[ch] &= 0xFFFF; }
        self.dma_done(ch);
    }
    fn dma1_retry(&mut self) {
        if !self.dma1_pending { return; }
        let bcr = self.dma_bcr[1]; let bs = bcr & 0xFFFF; let ba = bcr >> 16;
        let words = (if bs == 0 { 0x10000 } else { bs }) * (if ba == 0 { 1 } else { ba });
        if self.mdec.output.len() >= words as usize { self.dma1_pending = false; self.dma_run(1); }
    }

    // ---- the recompiler
    /// A word of code for the recompiler (RAM or BIOS; anything else reads as a NOP).
    fn code_word(&self, pc: u32) -> u32 {
        let p = pc & 0x1FFFFFFF;
        if p < 0x800000 { self.ram_read32(p) } else if (0x1FC00000..0x1FC80000).contains(&p) && !self.bios.is_empty() { let i = (p & 0x7FFFC) as usize; u32::from_le_bytes(self.bios[i..i + 4].try_into().unwrap()) } else { 0 }
    }
    /// A RAM write at offset `i`: blocks compiled from that page go.
    #[inline] fn jit_touch(&mut self, i: usize) {
        #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
        if let Some(j) = self.jit.as_mut() { let page = i >> 10; if j.code_pages[page] != 0 { j.invalidate_page(page); } }
        let _ = i;
    }
    /// One block through the recompiler (or one instruction interpreted where there is no block).
    #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
    fn jit_step(&mut self) -> u32 {
        self.cpu.set_irq(self.i_stat & self.i_mask != 0);
        if self.cpu.irq_pending() { self.cpu.current_pc = self.cpu.pc; self.cpu.exception(cpu::EXC_INT); return 1; }
        let pc = self.cpu.pc;
        let mut jit = self.jit.take().unwrap();
        let block = jit.block(self, pc);
        let c = match block {
            Some(f) => unsafe { f(self as *mut Psx) },
            None => { let mut cpu = core::mem::take(&mut self.cpu); let c = cpu.run(self, 1); self.cpu = cpu; c }
        };
        self.jit = Some(jit);
        self.cpu.cycles += c as u64;
        c
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    fn jit_step(&mut self) -> u32 { 0 }
    /// Tests: run on the interpreter even where the recompiler exists.
    pub fn disable_jit(&mut self) {
        #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
        { self.jit = None; }
    }
    /// Tests: the CPU registers, HI, LO and the program counter.
    pub fn debug_cpu(&self) -> ([u32; 32], u32, u32, u32) { (self.cpu.regs, self.cpu.hi, self.cpu.lo, self.cpu.pc) }
    /// Tests: a piece of RAM.
    pub fn debug_ram(&self, off: usize, len: usize) -> Vec<u8> { self.ram[off..off + len].to_vec() }
    fn jit_on(&self) -> bool {
        #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
        return self.jit.is_some();
        #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
        return false;
    }

    // ---- memory
    #[inline] fn ram_read32(&self, a: u32) -> u32 { let i = (a & 0x1FFFFC) as usize; u32::from_le_bytes(self.ram[i..i + 4].try_into().unwrap()) }
    #[inline] fn ram_write32(&mut self, a: u32, v: u32) { let i = (a & 0x1FFFFC) as usize; self.ram[i..i + 4].copy_from_slice(&v.to_le_bytes()); self.icache[i >> 2].op = cpu::INVALID; self.jit_touch(i); }

    fn io_read(&mut self, a: u32, size: u32) -> u32 {
        match a {
            0x1F801000..=0x1F801023 => self.mem_ctrl[((a - 0x1F801000) / 4) as usize],
            0x1F801040..=0x1F80104F => self.sio_read(a - 0x1F801040, size),
            0x1F801050..=0x1F80105F => if a == 0x1F801054 { 0x5 } else { 0 },
            0x1F801060 => self.ram_size,
            0x1F801070 => self.i_stat, 0x1F801074 => self.i_mask,
            0x1F801080..=0x1F8010EF => { let ch = ((a - 0x1F801080) / 16) as usize; match a & 0xC { 0 => self.dma_madr[ch], 4 => self.dma_bcr[ch], 8 => self.dma_chcr[ch], _ => 0 } }
            0x1F8010F0 => self.dpcr, 0x1F8010F4 => self.dicr | ((self.dicr_master() as u32) << 31),
            0x1F801100..=0x1F80112F => {
                let t = &mut self.timers[((a - 0x1F801100) / 16) as usize];
                match a & 0xC { 0 => t.count & 0xFFFF, 4 => { let v = t.mode; t.mode &= !0x1800; v } _ => t.target }
            }
            0x1F801800..=0x1F801803 => {
                // 16/32-bit reads take the following ports too
                let mut v = 0u32;
                for i in 0..size { v |= (self.cdrom.read(a + i) as u32) << (i * 8); }
                v
            }
            0x1F801810 => self.gpu.read(), 0x1F801814 => self.gpu.status(),
            0x1F801820 => self.mdec.read(), 0x1F801824 => self.mdec.status(),
            0x1F801C00..=0x1F801FFF => { let off = a - 0x1F801C00; let lo = self.spu.read(off & !1) as u32; if size == 4 { lo | (self.spu.read((off & !1) + 2) as u32) << 16 } else { lo } }
            0x1F802000..=0x1F80207F => 0,
            _ => 0,
        }
    }
    fn io_write(&mut self, a: u32, v: u32, size: u32) {
        match a {
            0x1F801000..=0x1F801023 => self.mem_ctrl[((a - 0x1F801000) / 4) as usize] = v,
            0x1F801040..=0x1F80104F => self.sio_write(a - 0x1F801040, v),
            0x1F801060 => self.ram_size = v,
            0x1F801070 => { self.i_stat &= v; self.update_irq(); }
            0x1F801074 => { self.i_mask = v & 0x7FF; self.update_irq(); }
            0x1F801080..=0x1F8010EF => { let ch = ((a - 0x1F801080) / 16) as usize; self.dma_write(ch, a & 0xC, v); }
            0x1F8010F0 => self.dpcr = v,
            0x1F8010F4 => { let keep = self.dicr & 0x7F00_0000 & !(v & 0x7F00_0000); self.dicr = (v & 0x00FF_803F) | keep; }
            0x1F801100..=0x1F80112F => {
                let t = &mut self.timers[((a - 0x1F801100) / 16) as usize];
                match a & 0xC { 0 => t.count = v & 0xFFFF, 4 => { t.mode = (v & 0x3FF) | 0x400; t.count = 0; t.fired = false; } _ => t.target = v & 0xFFFF }
            }
            0x1F801800..=0x1F801803 => { for i in 0..size { self.cdrom.write(a + i, (v >> (i * 8)) as u8); } }
            0x1F801810 => self.gpu.gp0(v), 0x1F801814 => self.gpu.gp1(v),
            0x1F801820 => { self.mdec.write(v); self.dma1_retry(); }
            0x1F801824 => self.mdec.control(v),
            0x1F801C00..=0x1F801FFF => { let off = a - 0x1F801C00; self.spu.write(off & !1, v as u16); if size == 4 { self.spu.write((off & !1) + 2, (v >> 16) as u16); } }
            _ => {}
        }
    }
    /// Reads `size` bytes (1, 2 or 4) at a physical address.
    fn read(&mut self, va: u32, size: u32) -> u32 {
        let a = if va >= 0xFFFE0000 { return if va == 0xFFFE0130 { self.cache_ctrl } else { 0 }; } else { va & 0x1FFFFFFF };
        match a {
            0x00000000..=0x007FFFFF => { let i = (a & 0x1FFFFF) as usize; match size { 1 => self.ram[i] as u32, 2 => u16::from_le_bytes([self.ram[i], self.ram[i + 1]]) as u32, _ => self.ram_read32(a) } }
            0x1F800000..=0x1F8003FF => { let i = (a & 0x3FF) as usize; match size { 1 => self.scratch[i] as u32, 2 => u16::from_le_bytes([self.scratch[i], self.scratch[i + 1]]) as u32, _ => u32::from_le_bytes([self.scratch[i], self.scratch[i + 1], self.scratch[i + 2], self.scratch[i + 3]]) } }
            0x1F801000..=0x1F802FFF => {
                if (0x1F801C00..=0x1F801FFF).contains(&a) || (0x1F801800..=0x1F801803).contains(&a) || (0x1F801040..=0x1F80105F).contains(&a) { return self.io_read(a, size) & if size == 1 { 0xFF } else if size == 2 { 0xFFFF } else { 0xFFFFFFFF }; }
                let v = self.io_read(a & !3, 4);
                match size { 1 => (v >> ((a & 3) * 8)) & 0xFF, 2 => (v >> ((a & 2) * 8)) & 0xFFFF, _ => v }
            }
            0x1FC00000..=0x1FC7FFFF => { let i = (a & 0x7FFFF) as usize; if self.bios.is_empty() { return 0; } match size { 1 => self.bios[i] as u32, 2 => u16::from_le_bytes([self.bios[i], self.bios[i + 1]]) as u32, _ => u32::from_le_bytes([self.bios[i], self.bios[i + 1], self.bios[i + 2], self.bios[i + 3]]) } }
            0x1F000000..=0x1F7FFFFF => 0xFFFFFFFF,
            _ => 0,
        }
    }
    fn write(&mut self, va: u32, v: u32, size: u32) {
        if va >= 0xFFFE0000 { if va == 0xFFFE0130 { self.cache_ctrl = v; } return; }
        let a = va & 0x1FFFFFFF;
        match a {
            0x00000000..=0x007FFFFF => { let i = (a & 0x1FFFFF) as usize; self.icache[i >> 2].op = cpu::INVALID; self.jit_touch(i); match size { 1 => self.ram[i] = v as u8, 2 => self.ram[i..i + 2].copy_from_slice(&(v as u16).to_le_bytes()), _ => self.ram_write32(a, v) } }
            0x1F800000..=0x1F8003FF => { let i = (a & 0x3FF) as usize; match size { 1 => self.scratch[i] = v as u8, 2 => self.scratch[i..i + 2].copy_from_slice(&(v as u16).to_le_bytes()), _ => self.scratch[i..i + 4].copy_from_slice(&v.to_le_bytes()) } }
            0x1F801000..=0x1F802FFF => self.io_write(a, v, size),
            _ => {}
        }
    }

    // ---- time
    fn timer_sysclk(&mut self, cycles: u32) {
        for i in 0..3 {
            let t = &mut self.timers[i];
            let src_ext = t.mode & 0x100 != 0;
            let n = match i { 0 | 1 => if src_ext { 0 } else { cycles }, _ => if t.mode & 0x200 != 0 { let acc = t.count; let _ = acc; self.dot_acc += cycles; let n = self.dot_acc / 8; self.dot_acc %= 8; n } else { cycles } };
            if i == 2 && t.mode & 1 != 0 && matches!((t.mode >> 1) & 3, 0 | 3) { continue; }
            if self.timers[i].tick(n) { self.raise(4 + i as u32); }
        }
    }
    fn run_line(&mut self) {
        let lines = if self.gpu.pal() { LINES_PAL } else { LINES };
        let vblank_start = if self.gpu.pal() { 288 } else { 240 };
        if self.line == vblank_start {
            self.raise(0);
            if self.timers[1].mode & 1 != 0 && matches!((self.timers[1].mode >> 1) & 3, 1 | 2) { self.timers[1].count = 0; }
        }
        self.gpu.odd = self.line < vblank_start && self.line & 1 != 0;
        self.line_acc += LINE_CYCLES as i64;
        let use_jit = self.jit_on();
        let mut cpu = if use_jit { Cpu::default() } else { core::mem::take(&mut self.cpu) };
        let mut pend = 0u32;
        while self.line_acc > 0 {
            let c = if self.stall > 0 { let s = self.stall.min(64); self.stall -= s; s } else if use_jit { self.jit_step() } else { cpu.set_irq(self.i_stat & self.i_mask != 0); cpu.run(self, 16) };
            self.line_acc -= c as i64;
            pend += c;
            if pend < 128 && self.line_acc > 0 { continue; }
            let c = pend; pend = 0;
            self.timer_sysclk(c);
            // the sound side and the drive
            self.cdrom.run(c as u64, &mut self.spu);
            if self.cdrom.irq { self.cdrom.irq = false; self.raise(2); }
            if self.sio.ack_delay > 0 { self.sio.ack_delay -= c as i32; if self.sio.ack_delay <= 0 { self.sio.ack_delay = 0; if self.sio.ctrl & 0x1000 != 0 { self.sio.stat_irq = true; self.raise(7); } } }
            self.spu_acc += c;
            while self.spu_acc >= SPU_CYCLES { self.spu_acc -= SPU_CYCLES; self.spu.sample(); if self.spu.irq { self.spu.irq = false; self.raise(9); } }
            if self.gpu.irq { self.gpu.irq = false; self.raise(1); }
        }
        if !use_jit { self.cpu = cpu; }
        // hblank: timer 1 counts it, timer 0 counts dots
        let (w, _) = self.gpu.display_size();
        let dots = match w { 256 => 341, 320 => 426, 368 => 487, 512 => 682, _ => 853 };
        if self.timers[0].mode & 0x100 != 0 { if self.timers[0].tick(dots) { self.raise(4); } }
        if self.timers[1].mode & 0x100 != 0 { if self.timers[1].tick(1) { self.raise(5); } }
        if self.timers[0].mode & 1 != 0 && matches!((self.timers[0].mode >> 1) & 3, 1 | 2) { self.timers[0].count = 0; }
        self.dma1_retry();
        self.line += 1;
        if self.line >= lines { self.line = 0; }
    }
    fn mix_audio(&mut self) {
        let out = core::mem::take(&mut self.spu.out);
        for s in out.iter() {
            while self.rs_frac < 65536 {
                let f = self.rs_frac as i32;
                let l = self.rs_last.0 as i32 + (((s.0 as i32 - self.rs_last.0 as i32) * f) >> 16);
                let r = self.rs_last.1 as i32 + (((s.1 as i32 - self.rs_last.1 as i32) * f) >> 16);
                if self.audio.len() < 96_000 { self.audio.push(l as f32 / 32768.0); self.audio.push(r as f32 / 32768.0); }
                self.rs_frac += (44_100u64 * 65536 / SAMPLE_RATE as u64) as u32;
            }
            self.rs_frac -= 65536;
            self.rs_last = *s;
        }
        self.spu.out = out; self.spu.out.clear();
    }
}

impl cpu::Bus for Psx {
    // RAM and the BIOS are nearly every access: straight to the bytes, the decoder for the rest
    #[inline] fn read8(&mut self, a: u32) -> u32 { let p = a & 0x1FFFFFFF; if p < 0x800000 { self.ram[(p & 0x1FFFFF) as usize] as u32 } else { self.read(a, 1) } }
    #[inline] fn read16(&mut self, a: u32) -> u32 { let p = a & 0x1FFFFFFF; if p < 0x800000 { let i = (p & 0x1FFFFE) as usize; u16::from_le_bytes([self.ram[i], self.ram[i + 1]]) as u32 } else { self.read(a, 2) } }
    #[inline] fn read32(&mut self, a: u32) -> u32 {
        let p = a & 0x1FFFFFFF;
        if p < 0x800000 { let i = (p & 0x1FFFFC) as usize; return u32::from_le_bytes(self.ram[i..i + 4].try_into().unwrap()); }
        if (0x1FC00000..0x1FC80000).contains(&p) && !self.bios.is_empty() { let i = (p & 0x7FFFC) as usize; return u32::from_le_bytes(self.bios[i..i + 4].try_into().unwrap()); }
        self.read(a, 4)
    }
    #[inline] fn write8(&mut self, a: u32, v: u32) { let p = a & 0x1FFFFFFF; if p < 0x800000 { let i = (p & 0x1FFFFF) as usize; self.ram[i] = v as u8; self.icache[i >> 2].op = cpu::INVALID; self.jit_touch(i); } else { self.write(a, v & 0xFF, 1) } }
    #[inline] fn write16(&mut self, a: u32, v: u32) { let p = a & 0x1FFFFFFF; if p < 0x800000 { let i = (p & 0x1FFFFE) as usize; self.ram[i..i + 2].copy_from_slice(&(v as u16).to_le_bytes()); self.icache[i >> 2].op = cpu::INVALID; self.jit_touch(i); } else { self.write(a, v & 0xFFFF, 2) } }
    #[inline] fn write32(&mut self, a: u32, v: u32) { let p = a & 0x1FFFFFFF; if p < 0x800000 { let i = (p & 0x1FFFFC) as usize; self.ram[i..i + 4].copy_from_slice(&v.to_le_bytes()); self.icache[i >> 2].op = cpu::INVALID; self.jit_touch(i); } else { self.write(a, v, 4) } }
    #[inline] fn fetch(&mut self, pc: u32) -> cpu::Dec {
        let p = pc & 0x1FFFFFFF;
        let idx = if p < 0x800000 { ((p & 0x1FFFFC) >> 2) as usize } else if (0x1FC00000..0x1FC80000).contains(&p) { 0x80000 + ((p & 0x7FFFC) >> 2) as usize } else { return cpu::decode(self.read32(pc)); };
        let d = self.icache[idx];
        if d.op != cpu::INVALID { return d; }
        let d = cpu::decode(self.read32(pc));
        self.icache[idx] = d;
        d
    }
}

const STATE_VERSION: u16 = 1;

impl Core for Psx {
    fn run_frame(&mut self) {
        let lines = if self.gpu.pal() { LINES_PAL } else { LINES };
        for _ in 0..lines { self.run_line(); }
        self.gpu.new_field();
        self.gpu.render_display();
        self.mix_audio();
        self.frames += 1;
    }
    fn framebuffer(&self) -> &[u8] { &self.gpu.fb[..self.gpu.fb_w * self.gpu.fb_h * 4] }
    fn width(&self) -> usize { self.gpu.fb_w }
    fn height(&self) -> usize { self.gpu.fb_h }
    fn set_buttons(&mut self, b: u32) { self.buttons = b; }
    fn take_audio(&mut self, out: &mut Vec<f32>) { out.append(&mut self.audio); }
    fn save_ram(&self) -> &[u8] { if self.memcard_used { &self.memcard } else { &[] } }
    fn load_save_ram(&mut self, data: &[u8]) { if data.len() >= 0x20000 { self.memcard[..0x20000].copy_from_slice(&data[..0x20000]); self.memcard_used = true; } }
    fn fps(&self) -> f64 { if self.gpu.pal() { 53_203_425.0 / (3406.0 * LINES_PAL as f64) } else { 53_693_175.0 / (3413.0 * LINES as f64) } }
    fn set_render(&mut self, on: bool) { self.gpu.skip = !on; }
    fn save_state(&self) -> Vec<u8> { crate::state::save_all("PSX", STATE_VERSION, self) }
    fn load_state(&mut self, data: &[u8]) -> bool {
        let keep = self.save_state();
        if crate::state::load_all("PSX", STATE_VERSION, self, data).is_ok() {
            for d in self.icache.iter_mut() { d.op = cpu::INVALID; }
            self.ram_ptr = self.ram.as_mut_ptr();
            #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
            if let Some(j) = self.jit.as_mut() { j.invalidate_all(); }
            return true;
        }
        let _ = crate::state::load_all("PSX", STATE_VERSION, self, &keep);
        false
    }
    fn peek(&self, addr: u32) -> Option<u8> { if addr < 0x200000 { Some(self.ram[addr as usize]) } else { None } }
    fn poke(&mut self, addr: u32, val: u8) { if addr < 0x200000 { self.ram[addr as usize] = val; } }
    fn ra_console(&self) -> u32 { 12 }
    fn debug(&self) -> String {
        let _ = CPU_HZ;
        format!("pc={:08X} sr={:08X} cause={:08X} line={} istat={:03X} imask={:03X} gpustat={:08X} disp={}x{} cd stat={} spc={} frames={}",
            self.cpu.pc, self.cpu.sr, self.cpu.cause, self.line, self.i_stat, self.i_mask, self.gpu.status(), self.gpu.fb_w, self.gpu.fb_h, self.cdrom.has_disc(), self.cpu.cycles, self.frames)
    }
}
