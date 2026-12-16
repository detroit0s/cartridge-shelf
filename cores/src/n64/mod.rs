//! Nintendo 64: VR4300 main processor, the RCP (RSP signal processor + RDP pixel processor)
//! and the interfaces around them: video (VI), audio (AI), cartridge (PI), controllers and
//! EEPROM through the PIF (SI), interrupts (MI). 8 MB of RDRAM (Expansion Pak fitted).

mod cpu;
pub mod prof;
mod rdp;
mod rsp;

use crate::{btn, Core, SAMPLE_RATE};
use cpu::Cpu;
use rsp::Rsp;

const CPU_HZ: u32 = 93_750_000;
const LINES: u32 = 262;
const LINE_CYCLES: u32 = CPU_HZ / 60 / LINES;
const RDRAM: usize = 0x80_0000;
const OUT_W: usize = 320;
const OUT_H: usize = 240;

// MI interrupt bits
const MI_SP: u32 = 1;
const MI_SI: u32 = 2;
const MI_AI: u32 = 4;
const MI_VI: u32 = 8;
const MI_PI: u32 = 16;
const MI_DP: u32 = 32;

#[derive(Clone, Copy, PartialEq)]
enum SaveKind { Eeprom4k, Eeprom16k, Sram, Flash }

#[derive(Clone, Copy, PartialEq)]
enum FlashMode { Read, Status, Erase, Write }

pub struct Sys {
    rdram: Vec<u8>,
    spmem: Vec<u8>,
    rom: Vec<u8>,
    pif: [u8; 64],
    rdp: rdp::Rdp,
    // SP
    sp_mem_addr: u32,
    sp_dram_addr: u32,
    sp_status: u32,
    sp_sema: u32,
    sp_pc: u32,
    sp_pc_dirty: bool,
    imem_dirty: bool,
    // DP
    dpc_start: u32,
    dpc_end: u32,
    dpc_current: u32,
    dpc_status: u32,
    // MI
    mi_mode: u32,
    mi_intr: u32,
    mi_mask: u32,
    // VI
    vi: [u32; 14],
    vi_line: u32,
    // AI
    ai_dram: u32,
    ai_fifo: Vec<(u32, u32)>,
    ai_pos: f64,
    ai_dacrate: u32,
    ai_control: u32,
    audio: Vec<f32>,
    rs_acc: f64,
    // PI
    pi_dram: u32,
    pi_cart: u32,
    pi_status: u32,
    pi_regs: [u32; 8],
    pi_busy: i64,
    // SI
    si_dram: u32,
    si_status: u32,
    si_busy: i64,
    ri: [u32; 8],
    // controller
    buttons: u16,
    stick: (i8, i8),
    analog: (i32, i32),
    // saves
    save_kind: SaveKind,
    eeprom: Vec<u8>,
    sram: Vec<u8>,
    flash: Vec<u8>,
    flash_mode: FlashMode,
    flash_status: u32,
    flash_offset: usize,
    flash_page: [u8; 128],
    save_dirty: bool,
}

pub struct N64 {
    cpu: Cpu,
    rsp: Rsp,
    sys: Sys,
    fb: Vec<u8>,
}

#[inline]
fn be32(m: &[u8], a: usize) -> u32 { u32::from_be_bytes(m[a..a + 4].try_into().unwrap()) }
fn put32(m: &mut [u8], a: usize, v: u32) { m[a..a + 4].copy_from_slice(&v.to_be_bytes()); }

impl N64 {
    pub fn new(mut rom: Vec<u8>) -> Option<Self> {
        if rom.len() < 0x101000 { return None; }
        // put the ROM in big-endian byte order (.z64)
        match be32(&rom, 0) {
            0x8037_1240 => {}
            0x3780_4012 => { for c in rom.chunks_exact_mut(2) { c.swap(0, 1); } }
            0x4012_3780 => { for c in rom.chunks_exact_mut(4) { c.reverse(); } }
            _ => return None,
        }
        let id = [rom[0x3B], rom[0x3C], rom[0x3D]];
        let flash_ids: [&[u8; 3]; 8] = [b"NZS", b"NMQ", b"NP3", b"NPF", b"NJF", b"NKJ", b"NDP", b"NCC"];
        let sram_ids: [&[u8; 3]; 10] = [b"CZL", b"NZL", b"NAL", b"NFZ", b"NWR", b"NYW", b"NTE", b"NVL", b"NB5", b"NKG"];
        let eep16_ids: [&[u8; 3]; 6] = [b"NYS", b"NDO", b"NMV", b"NRZ", b"NUB", b"N3D"];
        let save_kind = if flash_ids.iter().any(|x| **x == id) { SaveKind::Flash }
            else if sram_ids.iter().any(|x| **x == id) { SaveKind::Sram }
            else if eep16_ids.iter().any(|x| **x == id) { SaveKind::Eeprom16k }
            else { SaveKind::Eeprom4k };
        let mut sys = Sys {
            rdram: vec![0; RDRAM], spmem: vec![0; 0x2000], rom, pif: [0; 64], rdp: rdp::Rdp::new(),
            sp_mem_addr: 0, sp_dram_addr: 0, sp_status: 1, sp_sema: 0, sp_pc: 0, sp_pc_dirty: false, imem_dirty: true,
            dpc_start: 0, dpc_end: 0, dpc_current: 0, dpc_status: 0,
            mi_mode: 0, mi_intr: 0, mi_mask: 0, vi: [0; 14], vi_line: 0,
            ai_dram: 0, ai_fifo: Vec::new(), ai_pos: 0.0, ai_dacrate: 0, ai_control: 0, audio: Vec::new(), rs_acc: 0.0,
            pi_dram: 0, pi_cart: 0, pi_status: 0, pi_regs: [0; 8], pi_busy: 0, si_dram: 0, si_status: 0, si_busy: 0,
            ri: [0; 8], buttons: 0, stick: (0, 0), analog: (0, 0),
            save_kind, eeprom: vec![0xFF; if save_kind == SaveKind::Eeprom16k { 2048 } else { 512 }],
            sram: vec![0; 0x8000], flash: vec![0xFF; 0x20000], flash_mode: FlashMode::Read, flash_status: 0,
            flash_offset: 0, flash_page: [0; 128], save_dirty: false,
        };
        let mut cpu = Cpu::new();
        sys.boot(&mut cpu);
        prof::start();
        let mut rsp = Rsp::new();
        rsp.after_boot();
        Some(N64 { cpu, rsp, sys, fb: vec![0; OUT_W * OUT_H * 4] })
    }
}

impl Sys {
    /// Start the game the way the boot code leaves the machine: the first megabyte of the
    /// game copied to its entry point, the system variables written, registers set.
    fn boot(&mut self, cpu: &mut Cpu) {
        let entry = be32(&self.rom, 8);
        let dst = (entry & 0x1F_FFFF) as usize;
        let n = (0x10_0000).min(self.rom.len() - 0x1000).min(RDRAM - dst);
        self.rdram[dst..dst + n].copy_from_slice(&self.rom[0x1000..0x1000 + n]);
        self.spmem[..0x1000].copy_from_slice(&self.rom[..0x1000]);
        put32(&mut self.rdram, 0x300, 1);           // TV type: NTSC
        put32(&mut self.rdram, 0x304, 0);           // ROM type: cartridge
        put32(&mut self.rdram, 0x308, 0xB000_0000); // ROM base
        put32(&mut self.rdram, 0x30C, 0);           // cold reset
        put32(&mut self.rdram, 0x310, 6);           // CIC id
        put32(&mut self.rdram, 0x314, 0);
        put32(&mut self.rdram, 0x318, RDRAM as u32); // memory size
        put32(&mut self.rdram, 0x3F0, RDRAM as u32);
        self.ri = [0x0E, 0x40, 0x0, 0x14, 0x63634, 0, 0, 0];
        self.pi_regs = [0x80, 0x37, 0x12, 0x40, 0x80, 0x37, 0x12, 0x40];
        cpu.r[11] = 0xFFFF_FFFF_A400_0040;
        cpu.r[19] = 0;            // s3: ROM type
        cpu.r[20] = 1;            // s4: TV type
        cpu.r[21] = 0;            // s5: reset type
        cpu.r[22] = 0x91;         // s6: CIC seed
        cpu.r[23] = 0;
        cpu.r[29] = 0xFFFF_FFFF_A400_1FF0;
        cpu.r[31] = 0xFFFF_FFFF_A400_1550;
        cpu.jump(entry);
    }

    fn raise(&mut self, bit: u32) { self.mi_intr |= bit; }

    // ------------------------------------------------------------------ RDP
    fn dp_run(&mut self) {
        let prev = prof::get();
        prof::set(14);
        let xbus = self.dpc_status & 1 != 0;
        let mut words = Vec::new();
        let mut a = self.dpc_current;
        while a < self.dpc_end {
            let w = if xbus {
                let o = (a & 0xFF8) as usize;
                (be32(&self.spmem, o) as u64) << 32 | be32(&self.spmem, o + 4) as u64
            } else {
                let o = (a & 0x7F_FFF8) as usize;
                (be32(&self.rdram, o) as u64) << 32 | be32(&self.rdram, o + 4) as u64
            };
            words.push(w);
            a += 8;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if std::env::var_os("N64_RDP_LOG").is_some() {
            eprintln!("DP run xbus={} {:06X}..{:06X} n={} w={:016X?}", xbus, self.dpc_current, self.dpc_end, words.len(), &words[..words.len().min(40)]);
        }
        self.dpc_current = self.dpc_end;
        let _guard = ProfRestore(prev);
        #[cfg(not(target_arch = "wasm32"))]
        if std::env::var_os("N64_NORDP").is_some() { if words.iter().any(|w| (w >> 56) as u8 & 0x3F == 0x29) { self.raise(MI_DP); } return; }
        if self.rdp.run(&words, &mut self.rdram) { self.raise(MI_DP); }
    }

    // ------------------------------------------------------------------ SP DMA
    fn sp_dma(&mut self, len_reg: u32, to_rdram: bool) {
        #[cfg(not(target_arch = "wasm32"))]
        if std::env::var_os("N64_SPDMA").is_some() { eprintln!("SP DMA to_rdram={} mem={:04X} dram={:06X} len_reg={:08X}", to_rdram, self.sp_mem_addr, self.sp_dram_addr, len_reg); }
        #[cfg(not(target_arch = "wasm32"))]
        if std::env::var_os("N64_SPDMA").is_some() && self.sp_mem_addr == 0xFC0 && !to_rdram { let d = (self.sp_dram_addr & 0x7FFFF8) as usize; eprintln!("  task: {:08X?}", (0..16).map(|k| be32(&self.rdram, d + k * 4)).collect::<Vec<_>>()); }
        let len = ((len_reg & 0xFFF) | 7) + 1;
        let count = ((len_reg >> 12) & 0xFF) + 1;
        let skip = len_reg >> 20;
        let mut mem = self.sp_mem_addr & 0x1FF8;
        let mut dram = self.sp_dram_addr & 0x7F_FFF8;
        if !to_rdram && mem & 0x1000 != 0 { self.imem_dirty = true; }
        for _ in 0..count {
            let (m0, d0, n) = (mem as usize, dram as usize, len as usize);
            if (m0 & 0xFFF) + n <= 0x1000 && d0 + n <= RDRAM {
                // no wrap-around: one block copy
                if to_rdram { self.rdram[d0..d0 + n].copy_from_slice(&self.spmem[m0..m0 + n]); }
                else { self.spmem[m0..m0 + n].copy_from_slice(&self.rdram[d0..d0 + n]); }
            } else {
                for k in 0..len {
                    let m = ((mem & 0x1000) | ((mem + k) & 0xFFF)) as usize;
                    let d = ((dram + k) as usize) & (RDRAM - 1);
                    if to_rdram { self.rdram[d] = self.spmem[m]; } else { self.spmem[m] = self.rdram[d]; }
                }
            }
            mem = (mem & 0x1000) | ((mem + len) & 0xFFF);
            dram = dram + len + skip;
        }
        self.sp_mem_addr = mem;
        self.sp_dram_addr = dram & 0x7F_FFFF;
    }

    fn sp_status_write(&mut self, v: u32) {
        let mut s = self.sp_status;
        if v & 1 != 0 { s &= !1; }
        if v & 2 != 0 { s |= 1; }
        if v & 4 != 0 { s &= !2; }
        if v & 8 != 0 { self.mi_intr &= !MI_SP; }
        if v & 16 != 0 { self.raise(MI_SP); }
        if v & 32 != 0 { s &= !0x20; }
        if v & 64 != 0 { s |= 0x20; }
        if v & 128 != 0 { s &= !0x40; }
        if v & 256 != 0 { s |= 0x40; }
        for k in 0..8 {
            if v & (1 << (9 + k * 2)) != 0 { s &= !(0x80 << k); }
            if v & (1 << (10 + k * 2)) != 0 { s |= 0x80 << k; }
        }
        self.sp_status = s;
    }

    fn dp_status_write(&mut self, v: u32) {
        let mut s = self.dpc_status;
        if v & 1 != 0 { s &= !1; }
        if v & 2 != 0 { s |= 1; }
        if v & 4 != 0 { s &= !2; }
        if v & 8 != 0 { s |= 2; }
        if v & 16 != 0 { s &= !4; }
        if v & 32 != 0 { s |= 4; }
        self.dpc_status = s;
    }

    // ------------------------------------------------------------------ cartridge (PI)
    fn cart_read(&mut self, a: u32) -> u8 {
        if (0x1000_0000..0x1FC0_0000).contains(&a) {
            return self.rom.get((a - 0x1000_0000) as usize).copied().unwrap_or(0);
        }
        if (0x0800_0000..0x1000_0000).contains(&a) {
            let o = (a - 0x0800_0000) as usize;
            return match self.save_kind {
                SaveKind::Flash => match self.flash_mode {
                    FlashMode::Status => {
                        let st = [0x11u8, 0x11, 0x80, 0x01, 0x00, 0xC2, 0x00, 0x1E];
                        st[o & 7]
                    }
                    _ => self.flash[((o & 0xFFFF) * 2) % self.flash.len()],
                },
                _ => self.sram[o & 0x7FFF],
            };
        }
        0
    }

    fn pi_dma_to_rdram(&mut self, len: u32) {
        let len = (len & 0xFF_FFFF) + 1;
        let mut cart = self.pi_cart;
        let dram = self.pi_dram & 0x7F_FFFE;
        if self.save_kind == SaveKind::Flash && (0x0800_0000..0x1000_0000).contains(&cart) && self.flash_mode == FlashMode::Read {
            let base = ((cart & 0xFFFF) * 2) as usize;
            for k in 0..len as usize {
                self.rdram[(dram as usize + k) & (RDRAM - 1)] = self.flash[(base + k) % self.flash.len()];
            }
        } else if (0x1000_0000..0x1FC0_0000).contains(&cart)
            && (cart - 0x1000_0000) as usize + len as usize <= self.rom.len()
            && dram as usize + len as usize <= RDRAM
        {
            // the usual case: a block of the game ROM into RAM
            let src = (cart - 0x1000_0000) as usize;
            let d = dram as usize;
            self.rdram[d..d + len as usize].copy_from_slice(&self.rom[src..src + len as usize]);
        } else {
            for k in 0..len {
                let v = self.cart_read(cart);
                self.rdram[((dram + k) as usize) & (RDRAM - 1)] = v;
                cart += 1;
            }
        }
        self.pi_dram = (dram + len + 7) & !7;
        self.pi_cart = (self.pi_cart + len + 1) & !1;
        self.pi_status |= 1;
        self.pi_busy = (len as i64) / 4 + 200;
    }

    fn pi_dma_to_cart(&mut self, len: u32) {
        let len = (len & 0xFF_FFFF) + 1;
        let cart = self.pi_cart;
        let dram = self.pi_dram & 0x7F_FFFE;
        if (0x0800_0000..0x1000_0000).contains(&cart) {
            let o = (cart - 0x0800_0000) as usize;
            for k in 0..len as usize {
                let v = self.rdram[(dram as usize + k) & (RDRAM - 1)];
                match self.save_kind {
                    SaveKind::Flash => { if k < 128 { self.flash_page[k] = v; } }
                    _ => { self.sram[(o + k) & 0x7FFF] = v; self.save_dirty = true; }
                }
            }
        }
        self.pi_status |= 1;
        self.pi_busy = (len as i64) / 4 + 200;
    }

    fn flash_command(&mut self, v: u32) {
        match v >> 24 {
            0x4B => { self.flash_mode = FlashMode::Erase; self.flash_offset = ((v & 0xFFFF) * 128) as usize; }
            0x78 => { self.flash_mode = FlashMode::Erase; self.flash_offset = 0; self.flash.fill(0xFF); self.save_dirty = true; }
            0xA5 => { self.flash_mode = FlashMode::Write; self.flash_offset = ((v & 0xFFFF) * 128) as usize; }
            0xB4 => self.flash_mode = FlashMode::Write,
            0xD2 => {
                match self.flash_mode {
                    FlashMode::Erase => { let o = self.flash_offset; for k in 0..128 { if o + k < self.flash.len() { self.flash[o + k] = 0xFF; } } }
                    FlashMode::Write => { let o = self.flash_offset; for k in 0..128 { if o + k < self.flash.len() { self.flash[o + k] = self.flash_page[k]; } } }
                    _ => {}
                }
                self.save_dirty = true;
            }
            0xE1 => self.flash_mode = FlashMode::Status,
            0xF0 => self.flash_mode = FlashMode::Read,
            _ => {}
        }
    }

    // ------------------------------------------------------------------ PIF / controllers
    fn pif_run(&mut self) {
        if self.pif[63] & 1 == 0 { return; }
        let mut i = 0;
        let mut ch = 0;
        while i < 63 && ch < 6 {
            let tx = self.pif[i];
            if tx == 0xFE { break; }
            if tx == 0xFF || tx == 0xFD { i += 1; continue; }
            if tx == 0 { ch += 1; i += 1; continue; }
            if i + 1 >= 63 { break; }
            let rx_at = i + 1;
            let rx = (self.pif[rx_at] & 0x3F) as usize;
            let cmd_at = i + 2;
            let res_at = cmd_at + (tx & 0x3F) as usize;
            if res_at + rx > 64 { break; }
            let cmd = self.pif[cmd_at];
            let mut out = [0u8; 40];
            let mut ok = true;
            match (ch, cmd) {
                (0, 0x00) | (0, 0xFF) => { out[0] = 0x05; out[1] = 0x00; out[2] = 0x02; }
                (0, 0x01) => {
                    out[0] = (self.buttons >> 8) as u8;
                    out[1] = self.buttons as u8;
                    out[2] = self.stick.0 as u8;
                    out[3] = self.stick.1 as u8;
                }
                (4, 0x00) | (4, 0xFF) => {
                    if matches!(self.save_kind, SaveKind::Eeprom4k | SaveKind::Eeprom16k) {
                        out[0] = 0x00;
                        out[1] = if self.save_kind == SaveKind::Eeprom16k { 0xC0 } else { 0x80 };
                        out[2] = 0x00;
                    } else { ok = false; }
                }
                (4, 0x04) => {
                    let blk = self.pif[cmd_at + 1] as usize * 8;
                    for k in 0..8 { out[k] = self.eeprom.get(blk + k).copied().unwrap_or(0); }
                }
                (4, 0x05) => {
                    let blk = self.pif[cmd_at + 1] as usize * 8;
                    for k in 0..8 { if blk + k < self.eeprom.len() { self.eeprom[blk + k] = self.pif[cmd_at + 2 + k]; } }
                    self.save_dirty = true;
                    out[0] = 0;
                }
                _ => ok = false,
            }
            if ok { self.pif[res_at..res_at + rx].copy_from_slice(&out[..rx]); } else { self.pif[rx_at] |= 0x80; }
            i = res_at + rx;
            ch += 1;
        }
        self.pif[63] &= !1;
    }

    // ------------------------------------------------------------------ audio
    fn ai_push(&mut self, len: u32) {
        let len = len & 0x3FFF8;
        if len == 0 || self.ai_fifo.len() >= 2 { return; }
        self.ai_fifo.push((self.ai_dram & 0x7F_FFF8, len));
        if self.ai_fifo.len() == 1 { self.ai_pos = 0.0; self.raise(MI_AI); }
    }

    fn ai_run(&mut self, cycles: u32) {
        let freq = 48_681_812.0 / (self.ai_dacrate + 1) as f64;
        let out_step = SAMPLE_RATE as f64 / freq; // output samples per input sample
        let mut n = cycles as f64 * freq / CPU_HZ as f64;
        while n > 0.0 {
            let Some(&(addr, len)) = self.ai_fifo.first() else {
                // nothing queued: silence
                self.rs_acc += n * out_step;
                while self.rs_acc >= 1.0 { self.rs_acc -= 1.0; self.audio.push(0.0); self.audio.push(0.0); }
                return;
            };
            let total = (len / 4) as f64;
            let take = n.min(total - self.ai_pos);
            let start = self.ai_pos;
            self.ai_pos += take;
            n -= take;
            // emit output samples spread across [start, ai_pos)
            self.rs_acc += take * out_step;
            let mut emitted = 0.0;
            while self.rs_acc >= 1.0 {
                self.rs_acc -= 1.0;
                let p = (start + emitted / out_step).min(total - 1.0).max(0.0) as u32;
                emitted += 1.0;
                let a = (addr + p * 4) as usize & (RDRAM - 1);
                let l = i16::from_be_bytes([self.rdram[a], self.rdram[a + 1]]) as f32 / 32768.0;
                let r = i16::from_be_bytes([self.rdram[a + 2], self.rdram[a + 3]]) as f32 / 32768.0;
                self.audio.push(l);
                self.audio.push(r);
            }
            if self.ai_pos >= total - 1e-6 {
                self.ai_fifo.remove(0);
                self.ai_pos = 0.0;
                if !self.ai_fifo.is_empty() { self.raise(MI_AI); }
            }
        }
    }

    // ------------------------------------------------------------------ registers
    fn reg_read(&mut self, a: u32) -> u32 {
        match a >> 20 {
            0x040 => match a {
                0x0404_0000 => self.sp_mem_addr,
                0x0404_0004 => self.sp_dram_addr,
                0x0404_0010 => self.sp_status,
                0x0404_0014 | 0x0404_0018 => 0,
                0x0404_001C => { let v = self.sp_sema; self.sp_sema = 1; v }
                0x0408_0000 => self.sp_pc,
                _ => 0,
            },
            0x041 => match a & 0x1F {
                0x00 => self.dpc_start, 0x04 => self.dpc_end, 0x08 => self.dpc_current,
                0x0C => self.dpc_status | 0x80, _ => 0,
            },
            0x043 => match a & 0xF { 0x0 => self.mi_mode, 0x4 => 0x0202_0102, 0x8 => self.mi_intr, _ => self.mi_mask },
            0x044 => {
                let i = ((a & 0x3F) / 4) as usize;
                if i == 4 { self.vi_line * 2 } else { self.vi.get(i).copied().unwrap_or(0) }
            }
            0x045 => match a & 0x1F {
                0x04 => self.ai_fifo.first().map(|f| f.1 - (self.ai_pos as u32) * 4).unwrap_or(0),
                0x0C => { let full = self.ai_fifo.len() >= 2; let busy = !self.ai_fifo.is_empty(); (full as u32) << 31 | (busy as u32) << 30 | (full as u32) }
                _ => 0,
            },
            0x046 => match a & 0x3F {
                0x00 => self.pi_dram, 0x04 => self.pi_cart,
                0x10 => self.pi_status,
                o if o >= 0x14 => self.pi_regs[((o - 0x14) / 4) as usize & 7],
                _ => 0,
            },
            0x047 => self.ri[((a & 0x1F) / 4) as usize],
            0x048 => match a & 0x1F { 0x18 => (self.mi_intr & MI_SI != 0) as u32 * 0x1000 | (self.si_busy > 0) as u32, 0x00 => self.si_dram, _ => 0 },
            _ => 0,
        }
    }

    fn reg_write(&mut self, a: u32, v: u32) {
        match a >> 20 {
            0x040 => match a {
                0x0404_0000 => self.sp_mem_addr = v & 0x1FF8,
                0x0404_0004 => self.sp_dram_addr = v & 0xFF_FFF8,
                0x0404_0008 => self.sp_dma(v, false),
                0x0404_000C => self.sp_dma(v, true),
                0x0404_0010 => {
                    #[cfg(not(target_arch = "wasm32"))]
                    if std::env::var_os("N64_SPDMA").is_some() { eprintln!("CPU SP_STATUS write {:08X} (was {:04X}) sp_pc={:03X}", v, self.sp_status, self.sp_pc); }
                    self.sp_status_write(v)
                }
                0x0404_001C => self.sp_sema = 0,
                0x0408_0000 => { self.sp_pc = v & 0xFFC; self.sp_pc_dirty = true; }
                _ => {}
            },
            0x041 => match a & 0x1F {
                0x00 => { self.dpc_start = v & 0xFF_FFF8; self.dpc_current = self.dpc_start; self.rdp.new_buffer(); }
                0x04 => { self.dpc_end = v & 0xFF_FFF8; self.dp_run(); }
                0x0C => self.dp_status_write(v),
                _ => {}
            },
            0x043 => match a & 0xF {
                0x0 => {
                    self.mi_mode = (self.mi_mode & !0x7F) | (v & 0x7F);
                    if v & 0x80 != 0 { self.mi_mode &= !0x80; }
                    if v & 0x100 != 0 { self.mi_mode |= 0x80; }
                    if v & 0x800 != 0 { self.mi_intr &= !MI_DP; }
                }
                0xC => {
                    for k in 0..6 {
                        if v & (1 << (k * 2)) != 0 { self.mi_mask &= !(1 << k); }
                        if v & (1 << (k * 2 + 1)) != 0 { self.mi_mask |= 1 << k; }
                    }
                }
                _ => {}
            },
            0x044 => {
                let i = ((a & 0x3F) / 4) as usize;
                if i == 4 { self.mi_intr &= !MI_VI; } else if i < 14 { self.vi[i] = v; }
            }
            0x045 => match a & 0x1F {
                0x00 => self.ai_dram = v & 0xFF_FFF8,
                0x04 => self.ai_push(v),
                0x08 => self.ai_control = v & 1,
                0x0C => self.mi_intr &= !MI_AI,
                0x10 => self.ai_dacrate = v & 0x3FFF,
                _ => {}
            },
            0x046 => match a & 0x3F {
                0x00 => self.pi_dram = v & 0xFF_FFFF,
                0x04 => self.pi_cart = v,
                0x08 => self.pi_dma_to_cart(v),
                0x0C => self.pi_dma_to_rdram(v),
                0x10 => { if v & 2 != 0 { self.mi_intr &= !MI_PI; } if v & 1 != 0 { self.pi_status = 0; } }
                o if o >= 0x14 => self.pi_regs[((o - 0x14) / 4) as usize & 7] = v & 0xFF,
                _ => {}
            },
            0x047 => self.ri[((a & 0x1F) / 4) as usize] = v,
            0x048 => match a & 0x1F {
                0x00 => self.si_dram = v & 0xFF_FFF8,
                0x04 => {
                    // PIF RAM -> RDRAM
                    self.pif_run();
                    let d = self.si_dram as usize;
                    for k in 0..64 { self.rdram[(d + k) & (RDRAM - 1)] = self.pif[k]; }
                    self.si_busy = 2000;
                }
                0x10 => {
                    // RDRAM -> PIF RAM
                    let d = self.si_dram as usize;
                    for k in 0..64 { self.pif[k] = self.rdram[(d + k) & (RDRAM - 1)]; }
                    self.pif_run();
                    self.si_busy = 2000;
                }
                0x18 => self.mi_intr &= !MI_SI,
                _ => {}
            },
            _ => {}
        }
    }

    /// Time passes for the DMA engines.
    fn tick(&mut self, cycles: u32) {
        if self.pi_busy > 0 {
            self.pi_busy -= cycles as i64;
            if self.pi_busy <= 0 { self.pi_status &= !1; self.raise(MI_PI); }
        }
        if self.si_busy > 0 {
            self.si_busy -= cycles as i64;
            if self.si_busy <= 0 { self.raise(MI_SI); }
        }
        self.ai_run(cycles);
    }
}

impl cpu::Bus for Sys {
    #[inline]
    fn read8(&mut self, p: u32) -> u8 {
        if (p as usize) < RDRAM { return self.rdram[p as usize]; }
        let w = self.read32(p & !3);
        (w >> (24 - (p & 3) * 8)) as u8
    }
    #[inline]
    fn read16(&mut self, p: u32) -> u16 {
        if (p as usize) < RDRAM { return u16::from_be_bytes([self.rdram[p as usize], self.rdram[p as usize + 1]]); }
        let w = self.read32(p & !3);
        (w >> (16 - (p & 2) * 8)) as u16
    }
    #[inline]
    fn read32(&mut self, p: u32) -> u32 {
        let a = p as usize;
        if a < RDRAM { return be32(&self.rdram, a); }
        match p >> 20 {
            0x040 if p < 0x0404_0000 => be32(&self.spmem, (p & 0x1FFC) as usize),
            0x040..=0x048 => self.reg_read(p),
            0x080..=0x0FF | 0x100..=0x1FB => {
                if self.save_kind == SaveKind::Flash && (0x0800_0000..0x1000_0000).contains(&p) {
                    return match self.flash_mode { FlashMode::Status => 0x1111_8001, _ => self.flash_status };
                }
                u32::from_be_bytes([self.cart_read(p), self.cart_read(p + 1), self.cart_read(p + 2), self.cart_read(p + 3)])
            }
            0x1FC => {
                let o = (p & 0x7FF) as usize;
                if o >= 0x7C0 { let i = o - 0x7C0; be32(&self.pif, i & 0x3C) } else { 0 }
            }
            _ => 0,
        }
    }
    #[inline]
    fn read64(&mut self, p: u32) -> u64 {
        let a = p as usize;
        if a + 8 <= RDRAM { return (be32(&self.rdram, a) as u64) << 32 | be32(&self.rdram, a + 4) as u64; }
        (self.read32(p) as u64) << 32 | self.read32(p + 4) as u64
    }
    #[inline]
    fn write8(&mut self, p: u32, v: u8) {
        if (p as usize) < RDRAM { self.rdram[p as usize] = v; return; }
        if (0x0400_0000..0x0404_0000).contains(&p) { self.spmem[(p & 0x1FFF) as usize] = v; if p & 0x1000 != 0 { self.imem_dirty = true; } return; }
        let sh = 24 - (p & 3) * 8;
        self.write32(p & !3, (v as u32) << sh);
    }
    #[inline]
    fn write16(&mut self, p: u32, v: u16) {
        if (p as usize) < RDRAM { self.rdram[p as usize..p as usize + 2].copy_from_slice(&v.to_be_bytes()); return; }
        if (0x0400_0000..0x0404_0000).contains(&p) { let o = (p & 0x1FFE) as usize; self.spmem[o..o + 2].copy_from_slice(&v.to_be_bytes()); if p & 0x1000 != 0 { self.imem_dirty = true; } return; }
        let sh = 16 - (p & 2) * 8;
        self.write32(p & !3, (v as u32) << sh);
    }
    #[inline]
    fn write32(&mut self, p: u32, v: u32) {
        let a = p as usize;
        if a < RDRAM { put32(&mut self.rdram, a, v); return; }
        match p >> 20 {
            0x040 if p < 0x0404_0000 => { put32(&mut self.spmem, (p & 0x1FFC) as usize, v); if p & 0x1000 != 0 { self.imem_dirty = true; } }
            0x040..=0x048 => self.reg_write(p, v),
            0x080..=0x0FF => {
                if self.save_kind == SaveKind::Flash { if p & 0x1_0000 != 0 { self.flash_command(v); } }
                else if self.save_kind == SaveKind::Sram { put32(&mut self.sram, (p & 0x7FFC) as usize, v); self.save_dirty = true; }
            }
            0x1FC => {
                let o = (p & 0x7FF) as usize;
                if o >= 0x7C0 { put32(&mut self.pif, (o - 0x7C0) & 0x3C, v); self.pif_run(); }
            }
            _ => {}
        }
    }
    fn write64(&mut self, p: u32, v: u64) {
        let a = p as usize;
        if a + 8 <= RDRAM { put32(&mut self.rdram, a, (v >> 32) as u32); put32(&mut self.rdram, a + 4, v as u32); return; }
        self.write32(p, (v >> 32) as u32);
        self.write32(p + 4, v as u32);
    }
    fn rcp_irq(&self) -> bool { self.mi_intr & self.mi_mask != 0 }
}

impl rsp::RspBus for Sys {
    fn spmem(&mut self) -> &mut [u8] { &mut self.spmem }
    fn cop0_read(&mut self, r: usize) -> u32 {
        match r {
            0 => self.sp_mem_addr, 1 => self.sp_dram_addr, 4 => self.sp_status,
            5 | 6 => 0,
            7 => { let v = self.sp_sema; self.sp_sema = 1; v }
            8 => self.dpc_start, 9 => self.dpc_end, 10 => self.dpc_current, 11 => self.dpc_status | 0x80,
            _ => 0,
        }
    }
    fn cop0_write(&mut self, r: usize, v: u32) {
        match r {
            0 => self.sp_mem_addr = v & 0x1FF8,
            1 => self.sp_dram_addr = v & 0xFF_FFF8,
            2 | 3 => { let p = prof::get(); prof::set(15); self.sp_dma(v, r == 3); prof::set(p); }
            4 => {
                #[cfg(not(target_arch = "wasm32"))]
                if std::env::var_os("N64_SPDMA").is_some() { eprintln!("RSP SP_STATUS write {:08X} (was {:04X})", v, self.sp_status); }
                self.sp_status_write(v)
            }
            7 => self.sp_sema = 0,
            8 => { self.dpc_start = v & 0xFF_FFF8; self.dpc_current = self.dpc_start; self.rdp.new_buffer(); }
            9 => { self.dpc_end = v & 0xFF_FFF8; self.dp_run(); }
            11 => self.dp_status_write(v),
            _ => {}
        }
    }
    fn halted(&self) -> bool { self.sp_status & 1 != 0 }
    fn take_imem_dirty(&mut self) -> bool { std::mem::replace(&mut self.imem_dirty, false) }
    fn do_break(&mut self) {
        self.sp_status |= 3;
        if self.sp_status & 0x40 != 0 { self.raise(MI_SP); }
    }
}

impl N64 {
    fn output(&mut self) {
        let s = &self.sys;
        let ctrl = s.vi[0];
        let fmt = ctrl & 3;
        let origin = (s.vi[1] & 0xFF_FFFF) as usize;
        let width = (s.vi[2] & 0xFFF) as usize;
        if fmt < 2 || width == 0 || origin == 0 {
            self.fb.chunks_exact_mut(4).for_each(|p| { p[0] = 0; p[1] = 0; p[2] = 0; p[3] = 255; });
            return;
        }
        let h_start = (s.vi[9] >> 16) & 0x3FF;
        let h_end = s.vi[9] & 0x3FF;
        let v_start = (s.vi[10] >> 16) & 0x3FF;
        let v_end = s.vi[10] & 0x3FF;
        let x_scale = (s.vi[12] & 0xFFF).max(1);
        let y_scale = (s.vi[13] & 0xFFF).max(1);
        let src_w = (((h_end.saturating_sub(h_start)) * x_scale) / 1024).clamp(1, 640) as usize;
        let src_h = ((((v_end.saturating_sub(v_start)) / 2) * y_scale) / 1024).clamp(1, 480) as usize;
        let bpp = if fmt == 3 { 4 } else { 2 };
        for oy in 0..OUT_H {
            let sy = oy * src_h / OUT_H;
            for ox in 0..OUT_W {
                let sx = ox * src_w / OUT_W;
                let a = (origin + (sy * width + sx) * bpp) & (RDRAM - 4);
                let (r, g, b) = if bpp == 4 {
                    (s.rdram[a], s.rdram[a + 1], s.rdram[a + 2])
                } else {
                    let v = (s.rdram[a] as u16) << 8 | s.rdram[a + 1] as u16;
                    let c = |x: u16| ((x & 31) << 3 | (x & 31) >> 2) as u8;
                    (c(v >> 11), c(v >> 6), c(v >> 1))
                };
                let o = (oy * OUT_W + ox) * 4;
                self.fb[o] = r;
                self.fb[o + 1] = g;
                self.fb[o + 2] = b;
                self.fb[o + 3] = 255;
            }
        }
    }
}

impl Core for N64 {
    fn run_frame(&mut self) {
        let vintr = (self.sys.vi[3] & 0x3FF) / 2;
        for line in 0..LINES {
            self.sys.vi_line = line;
            if line == vintr { self.sys.raise(MI_VI); }
            let mut left = LINE_CYCLES as i64;
            while left > 0 {
                let slice = left.min(1500) as u32;
                #[cfg(not(target_arch = "wasm32"))]
                let watch_before = self.sys.rdram[0x180..0x190].to_vec();
                prof::set(1);
                let ran = self.cpu.run(&mut self.sys, slice);
                let idle = ran < slice;
                let spent = if idle { slice } else { ran };
                if idle { self.cpu.add_cycles(slice - ran); }
                // the RSP runs at two thirds of the CPU clock
                if self.sys.sp_pc_dirty { self.rsp.set_pc(self.sys.sp_pc); self.sys.sp_pc_dirty = false; }
                if self.sys.sp_status & 1 == 0 {
                    #[cfg(not(target_arch = "wasm32"))]
                    let t0 = std::time::Instant::now();
                    prof::set(2);
                    let ran_rsp = self.rsp.run(&mut self.sys, spent * 2 / 3);
                    #[cfg(not(target_arch = "wasm32"))]
                    rdp::TIMES.with(|t| { let mut v = t.get(); v[4] += t0.elapsed().as_nanos() as u64; t.set(v); });
                    let _ = ran_rsp;
                    #[cfg(not(target_arch = "wasm32"))]
                    RSP_INSTR.with(|c| c.set(c.get() + ran_rsp as u64));
                    self.sys.sp_pc = self.rsp.pc;
                }
                prof::set(13);
                self.sys.tick(spent);
                left -= spent as i64;
                #[cfg(not(target_arch = "wasm32"))]
                if std::env::var_os("N64_WATCH").is_some() && self.sys.rdram[0x180..0x190] != watch_before[..] {
                    eprintln!("vector changed: line {} cpu pc={:08X} rsp_running={} rsp_pc={:03X} now={:02X?}", line, self.cpu.pc, self.sys.sp_status & 1 == 0, self.rsp.pc, &self.sys.rdram[0x180..0x190]);
                }
            }
        }
        prof::set(12);
        self.output();
        prof::set(0);
    }
    fn framebuffer(&self) -> &[u8] { &self.fb }
    fn width(&self) -> usize { OUT_W }
    fn height(&self) -> usize { OUT_H }
    fn set_buttons(&mut self, b: u32) {
        let map = [
            (btn::A, 0x8000u16), (btn::B, 0x4000), (btn::Z, 0x2000), (btn::START, 0x1000),
            (btn::DUP, 0x0800), (btn::DDOWN, 0x0400), (btn::DLEFT, 0x0200), (btn::DRIGHT, 0x0100),
            (btn::L, 0x0020), (btn::R, 0x0010),
            (btn::RUP, 0x0008), (btn::RDOWN, 0x0004), (btn::RLEFT, 0x0002), (btn::RRIGHT, 0x0001),
        ];
        let mut v = 0u16;
        for (m, bit) in map { if b & m != 0 { v |= bit; } }
        self.sys.buttons = v;
        // the stick: the analog value when there is one, otherwise the arrow keys
        let (mut x, mut y) = self.sys.analog;
        if x == 0 && y == 0 {
            if b & btn::LEFT != 0 { x = -80; }
            if b & btn::RIGHT != 0 { x = 80; }
            if b & btn::UP != 0 { y = 80; }
            if b & btn::DOWN != 0 { y = -80; }
        }
        self.sys.stick = (x.clamp(-128, 127) as i8, y.clamp(-128, 127) as i8);
    }
    fn set_stick(&mut self, x: i32, y: i32) { self.sys.analog = (x, y); }
    fn take_audio(&mut self, out: &mut Vec<f32>) {
        out.extend_from_slice(&self.sys.audio);
        self.sys.audio.clear();
    }
    fn save_ram(&self) -> &[u8] {
        match self.sys.save_kind {
            SaveKind::Flash => &self.sys.flash,
            SaveKind::Sram => &self.sys.sram,
            _ => &self.sys.eeprom,
        }
    }
    fn load_save_ram(&mut self, data: &[u8]) {
        match data.len() {
            0x20000 => { self.sys.save_kind = SaveKind::Flash; self.sys.flash.copy_from_slice(data); }
            0x8000 => { self.sys.save_kind = SaveKind::Sram; self.sys.sram.copy_from_slice(data); }
            2048 => { self.sys.save_kind = SaveKind::Eeprom16k; self.sys.eeprom = data.to_vec(); }
            512 => { self.sys.save_kind = SaveKind::Eeprom4k; self.sys.eeprom = data.to_vec(); }
            _ => {}
        }
    }
    fn fps(&self) -> f64 { 60.0 }
    fn rom_region(&self) -> (usize, usize) { (self.sys.rom.as_ptr() as usize, self.sys.rom.len()) }
    fn debug(&self) -> String {
        prof::report() + " | " + &{ #[cfg(feature = "prof")] { rsp::vop_report() + " pcs " + &rsp::pc_report() } #[cfg(not(feature = "prof"))] { String::new() } } + " | " + &format!("rdp stats {:?} px={} instr={} idle_hits={} rsp_instr={} times_ms(tri,rect,load,fill,other)={:?} ", self.sys.rdp.stats, rdp::STATS_PX.with(|c| c.get()), self.cpu.executed, self.cpu.idle_hits, RSP_INSTR.with(|c| c.get()), rdp::TIMES.with(|t| t.get().map(|n| n / 1_000_000))) + &format!(
            "vi={:08X?} pc={:08X} badv={:08X} epc={:08X} status={:08X} cause={:08X} mi_intr={:02X} mask={:02X} sp_status={:04X} rsp_pc={:03X} vi_origin={:06X} vi_ctrl={:X} vi_width={} dp_status={:X} rdp_frames={} ra={:08X} sp={:08X}",
            self.sys.vi,             self.cpu.pc, self.cpu.cp0[8] as u32, self.cpu.cp0[14] as u32, self.cpu.cp0[12], self.cpu.cp0[13], self.sys.mi_intr, self.sys.mi_mask, self.sys.sp_status, self.rsp.pc,
            self.sys.vi[1], self.sys.vi[0], self.sys.vi[2], self.sys.dpc_status, self.sys.rdp.frames_drawn, self.cpu.r[31] as u32, self.cpu.r[29] as u32
        )
    }
}

thread_local! { pub static RSP_INSTR: std::cell::Cell<u64> = const { std::cell::Cell::new(0) }; }

/// Puts the profiler's stage back when dropped.
struct ProfRestore(u8);
impl Drop for ProfRestore { fn drop(&mut self) { prof::set(self.0); } }
