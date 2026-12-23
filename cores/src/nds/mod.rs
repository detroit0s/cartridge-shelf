//! Nintendo DS core. Two CPUs (ARM946E-S "ARM9" at 67 MHz, ARM7TDMI at 33 MHz) share main RAM.
//! Files: mem map + scheduler (here), I/O registers (io.rs), BIOS calls (bios.rs), boot + firmware
//! (boot.rs), cartridge + saves (card.rs), SPI devices + RTC (spi.rs), VRAM banks (vram.rs),
//! 2D engines (gpu2d.rs), 3D engine (gpu3d.rs), sound (spu.rs).

mod bios;
mod boot;
mod card;
mod gpu2d;
mod gpu3d;
mod io;
mod spi;
mod spu;
pub mod vram;

use crate::arm::{Arm, Bus};
use crate::Core;
use std::collections::VecDeque;

pub const W: usize = 256;
pub const H: usize = 192;
const LINE_CYCLES: u32 = 2130; // in 33 MHz cycles
const HBLANK_AT: u32 = 1606;
const LINES: u32 = 263;

#[derive(Clone, Copy, Default)]
pub struct Dma { pub src: u32, pub dst: u32, pub count: u32, pub on: bool }

#[derive(Clone, Copy, Default)]
pub struct Timer { pub counter: u32, pub reload: u16, pub ctl: u8, pub acc: u32 }

crate::snap_struct!(Dma { src, dst, count, on });
crate::snap_struct!(Timer { counter, reload, ctl, acc });
crate::snap_struct!(Side { ie, if_, ime, dma, timers, dispstat, ipcsync, fifocnt, send, last_recv, halt, swi_wait, io });
// the two BIOS images and the diagnostics (log, trace, counters) are left out
crate::snap_struct!(Mem {
    main, swram, wramcnt, wram7, itcm, dtcm, cp15_ctrl, dtcm_reg, itcm_reg, dtcm_base, dtcm_size, itcm_size,
    pal, oam, vram, s9, s7, buttons, touch, lid_closed, mic, powcnt1, exmemcnt, card, spi, rtc, gpu, gx, spu,
    vcount, halt9_req, fb, time, snd_acc, wifi_last, wifi,
});
crate::snap_struct!(Nds { cpu9, cpu7, m, frames, n9, n7 });
const STATE_VERSION: u16 = 1;

/// Per-CPU interrupt, DMA, timer and IPC state.
pub struct Side {
    pub ie: u32,
    pub if_: u32,
    pub ime: bool,
    pub dma: [Dma; 4],
    pub timers: [Timer; 4],
    pub dispstat: u16,
    pub ipcsync: u16,
    pub fifocnt: u16,
    pub send: VecDeque<u32>,
    pub last_recv: u32,
    pub halt: bool,
    pub swi_wait: bool,
    pub io: Vec<u8>,
}

impl Side {
    fn new() -> Side {
        Side {
            ie: 0, if_: 0, ime: false, dma: [Dma::default(); 4], timers: [Timer::default(); 4],
            dispstat: 0, ipcsync: 0, fifocnt: 0x0101, send: VecDeque::new(), last_recv: 0, halt: false, swi_wait: false,
            io: vec![0; 0x2000],
        }
    }
    pub fn pending(&self) -> bool { self.ie & self.if_ != 0 }
}

pub struct Mem {
    pub main: Vec<u8>,
    pub swram: Vec<u8>,
    pub wramcnt: u8,
    pub wram7: Vec<u8>,
    pub itcm: Vec<u8>,
    pub dtcm: Vec<u8>,
    pub cp15_ctrl: u32,
    pub dtcm_reg: u32,
    pub itcm_reg: u32,
    pub dtcm_base: u32,
    pub dtcm_size: u32,
    pub itcm_size: u32,
    pub bios9: Vec<u8>,
    pub bios7: Vec<u8>,
    pub pal: Vec<u8>,
    pub oam: Vec<u8>,
    pub vram: vram::Vram,
    pub s9: Side,
    pub s7: Side,
    pub buttons: u32,
    pub touch: (u16, u16, bool),
    pub lid_closed: bool,
    pub mic: bool,
    pub powcnt1: u16,
    pub exmemcnt: u16,
    pub card: card::Card,
    pub spi: spi::Spi,
    pub rtc: spi::Rtc,
    pub gpu: gpu2d::Gpu2d,
    pub gx: gpu3d::Gpu3d,
    pub spu: spu::Spu,
    pub vcount: u32,
    pub halt9_req: bool,
    pub fb: Vec<u8>,
    pub time: u64,
    pub log: Vec<String>,
    pub trace9: Option<VecDeque<(u32, u32, [u32; 16])>>,
    pub trace7: bool,
    pub wifi_reads: u64,
    pub card_cmds: u64,
    pub fifo_log: Vec<String>,
    pub io_log: Vec<String>,
    pub no2d: bool,
    pub snd_acc: f64,
    pub swi_counts: [u32; 32],
    pub wifi_last: u32,
    pub wifi: Vec<u8>,
}

impl Mem {
    // ------------------------------------------------------------------ ARM9 map
    #[inline]
    fn tcm9(&self, a: u32) -> Option<(bool, usize)> {
        if self.cp15_ctrl & (1 << 18) != 0 && a < self.itcm_size {
            return Some((true, (a & 0x7FFF) as usize));
        }
        if self.cp15_ctrl & (1 << 16) != 0 && a.wrapping_sub(self.dtcm_base) < self.dtcm_size {
            return Some((false, (a.wrapping_sub(self.dtcm_base) & 0x3FFF) as usize));
        }
        None
    }
    fn swram9(&self, a: u32) -> Option<usize> {
        match self.wramcnt & 3 {
            0 => Some((a & 0x7FFF) as usize),
            1 => Some(0x4000 + (a & 0x3FFF) as usize),
            2 => Some((a & 0x3FFF) as usize),
            _ => None,
        }
    }
    fn swram7(&self, a: u32) -> Option<usize> {
        match self.wramcnt & 3 {
            0 => None,
            1 => Some((a & 0x3FFF) as usize),
            2 => Some(0x4000 + (a & 0x3FFF) as usize),
            _ => Some((a & 0x7FFF) as usize),
        }
    }

    pub fn r8_9(&mut self, a: u32) -> u8 {
        if let Some((i, o)) = self.tcm9(a) { return if i { self.itcm[o] } else { self.dtcm[o] }; }
        match a >> 24 {
            0x02 => self.main[(a & 0x3FFFFF) as usize],
            0x03 => match self.swram9(a) { Some(o) => self.swram[o], None => 0 },
            0x04 => self.io9_read(a, 1) as u8,
            0x05 => self.pal[(a & 0x7FF) as usize],
            0x06 => self.vram.arm9_read8(a),
            0x07 => self.oam[(a & 0x7FF) as usize],
            0x08 | 0x09 | 0x0A => 0xFF,
            0xFF => self.bios9[(a & 0x7FFF) as usize],
            _ => 0,
        }
    }
    pub fn r16_9(&mut self, a: u32) -> u16 {
        if let Some((i, o)) = self.tcm9(a) {
            let m = if i { &self.itcm } else { &self.dtcm };
            return u16::from_le_bytes([m[o], m[o + 1]]);
        }
        match a >> 24 {
            0x02 => { let o = (a & 0x3FFFFF) as usize; u16::from_le_bytes([self.main[o], self.main[o + 1]]) }
            0x04 => self.io9_read(a, 2) as u16,
            _ => self.r8_9(a) as u16 | (self.r8_9(a + 1) as u16) << 8,
        }
    }
    pub fn r32_9(&mut self, a: u32) -> u32 {
        if let Some((i, o)) = self.tcm9(a) {
            let m = if i { &self.itcm } else { &self.dtcm };
            return u32::from_le_bytes([m[o], m[o + 1], m[o + 2], m[o + 3]]);
        }
        match a >> 24 {
            0x02 => { let o = (a & 0x3FFFFC) as usize; u32::from_le_bytes(self.main[o..o + 4].try_into().unwrap()) }
            0x04 => self.io9_read(a, 4),
            _ => self.r16_9(a) as u32 | (self.r16_9(a + 2) as u32) << 16,
        }
    }
    pub fn w8_9(&mut self, a: u32, v: u8) {
        if let Some((i, o)) = self.tcm9(a) { if i { self.itcm[o] = v } else { self.dtcm[o] = v }; return; }
        match a >> 24 {
            0x02 => self.main[(a & 0x3FFFFF) as usize] = v,
            0x03 => if let Some(o) = self.swram9(a) { self.swram[o] = v },
            0x04 => self.io9_write(a, v as u32, 1),
            _ => {} // 8-bit writes to palette / VRAM / OAM are ignored on the DS
        }
    }
    pub fn w16_9(&mut self, a: u32, v: u16) {
        let [lo, hi] = v.to_le_bytes();
        if let Some((i, o)) = self.tcm9(a) {
            let m = if i { &mut self.itcm } else { &mut self.dtcm };
            m[o] = lo; m[o + 1] = hi;
            return;
        }
        match a >> 24 {
            0x02 => { let o = (a & 0x3FFFFF) as usize; self.main[o] = lo; self.main[o + 1] = hi; }
            0x03 => if let Some(o) = self.swram9(a) { self.swram[o] = lo; self.swram[o + 1] = hi; },
            0x04 => self.io9_write(a, v as u32, 2),
            0x05 => { let o = (a & 0x7FE) as usize; self.pal[o] = lo; self.pal[o + 1] = hi; }
            0x06 => { self.vram.arm9_write8(a, lo); self.vram.arm9_write8(a + 1, hi); }
            0x07 => { let o = (a & 0x7FE) as usize; self.oam[o] = lo; self.oam[o + 1] = hi; }
            _ => {}
        }
    }
    pub fn w32_9(&mut self, a: u32, v: u32) {
        if let Some((i, o)) = self.tcm9(a) {
            let m = if i { &mut self.itcm } else { &mut self.dtcm };
            m[o..o + 4].copy_from_slice(&v.to_le_bytes());
            return;
        }
        match a >> 24 {
            0x02 => { let o = (a & 0x3FFFFF) as usize; self.main[o..o + 4].copy_from_slice(&v.to_le_bytes()); }
            0x04 => self.io9_write(a, v, 4),
            _ => { self.w16_9(a, v as u16); self.w16_9(a + 2, (v >> 16) as u16); }
        }
    }

    // ------------------------------------------------------------------ ARM7 map
    pub fn r8_7(&mut self, a: u32) -> u8 {
        match a >> 24 {
            0x00 => if a < 0x4000 { self.bios7[a as usize] } else { 0 },
            0x02 => self.main[(a & 0x3FFFFF) as usize],
            0x03 => {
                if a < 0x0380_0000 {
                    if let Some(o) = self.swram7(a) { return self.swram[o]; }
                }
                self.wram7[(a & 0xFFFF) as usize]
            }
            0x04 => self.io7_read(a, 1) as u8,
            0x06 => self.vram.arm7_read8(a),
            0x08 | 0x09 | 0x0A => 0xFF,
            _ => 0,
        }
    }
    #[inline]
    fn wram7_ptr(&self, a: u32) -> Option<(bool, usize)> {
        if a >> 24 != 3 { return None; }
        if a >= 0x0380_0000 { return Some((false, (a & 0xFFFF) as usize)); }
        Some(match self.swram7(a) { Some(o) => (true, o), None => (false, (a & 0xFFFF) as usize) })
    }
    pub fn r16_7(&mut self, a: u32) -> u16 {
        if let Some((sw, o)) = self.wram7_ptr(a) {
            let m = if sw { &self.swram } else { &self.wram7 };
            return u16::from_le_bytes([m[o], m[o + 1]]);
        }
        match a >> 24 {
            0x02 => { let o = (a & 0x3FFFFF) as usize; u16::from_le_bytes([self.main[o], self.main[o + 1]]) }
            0x04 => self.io7_read(a, 2) as u16,
            _ => self.r8_7(a) as u16 | (self.r8_7(a + 1) as u16) << 8,
        }
    }
    pub fn r32_7(&mut self, a: u32) -> u32 {
        match a >> 24 {
            0x02 => { let o = (a & 0x3FFFFC) as usize; u32::from_le_bytes(self.main[o..o + 4].try_into().unwrap()) }
            0x03 => {
                let (sw, o) = self.wram7_ptr(a).unwrap();
                let m = if sw { &self.swram } else { &self.wram7 };
                u32::from_le_bytes([m[o], m[o + 1], m[o + 2], m[o + 3]])
            }
            0x04 => self.io7_read(a, 4),
            _ => self.r16_7(a) as u32 | (self.r16_7(a + 2) as u32) << 16,
        }
    }
    pub fn w8_7(&mut self, a: u32, v: u8) {
        match a >> 24 {
            0x02 => self.main[(a & 0x3FFFFF) as usize] = v,
            0x03 => {
                if a < 0x0380_0000 {
                    if let Some(o) = self.swram7(a) { self.swram[o] = v; return; }
                }
                self.wram7[(a & 0xFFFF) as usize] = v;
            }
            0x04 => self.io7_write(a, v as u32, 1),
            0x06 => self.vram.arm7_write8(a, v),
            _ => {}
        }
    }
    pub fn w16_7(&mut self, a: u32, v: u16) {
        if let Some((sw, o)) = self.wram7_ptr(a) {
            let m = if sw { &mut self.swram } else { &mut self.wram7 };
            m[o..o + 2].copy_from_slice(&v.to_le_bytes());
            return;
        }
        match a >> 24 {
            0x04 => self.io7_write(a, v as u32, 2),
            _ => { let [lo, hi] = v.to_le_bytes(); self.w8_7(a, lo); self.w8_7(a + 1, hi); }
        }
    }
    pub fn w32_7(&mut self, a: u32, v: u32) {
        if let Some((sw, o)) = self.wram7_ptr(a) {
            let m = if sw { &mut self.swram } else { &mut self.wram7 };
            m[o..o + 4].copy_from_slice(&v.to_le_bytes());
            return;
        }
        match a >> 24 {
            0x02 => { let o = (a & 0x3FFFFF) as usize; self.main[o..o + 4].copy_from_slice(&v.to_le_bytes()); }
            0x04 => self.io7_write(a, v, 4),
            _ => { self.w16_7(a, v as u16); self.w16_7(a + 2, (v >> 16) as u16); }
        }
    }

    // ------------------------------------------------------------------ CP15
    fn cp15_write(&mut self, reg: u32, v: u32) {
        match reg {
            0x100 => self.cp15_ctrl = (v & 0x000F_F085) | 0x78,
            0x910 => {
                self.dtcm_reg = v;
                self.dtcm_size = 512u32.checked_shl((v >> 1) & 0x1F).unwrap_or(0).max(0x1000);
                self.dtcm_base = v & 0xFFFF_F000;
            }
            0x911 => {
                self.itcm_reg = v;
                self.itcm_size = 512u32.checked_shl((v >> 1) & 0x1F).unwrap_or(0);
            }
            0x704 | 0x782 => self.halt9_req = true,
            _ => {}
        }
    }
    fn cp15_read(&self, reg: u32) -> u32 {
        match reg {
            0x000 => 0x4105_9461,
            0x001 => 0x0F0D_2112,
            0x100 => self.cp15_ctrl,
            0x910 => self.dtcm_reg,
            0x911 => self.itcm_reg,
            _ => 0,
        }
    }

    pub fn cp15_write_pub(&mut self, reg: u32, v: u32) { self.cp15_write(reg, v) }
    fn spu_mix(&mut self, n: usize) {
        let mut spu = std::mem::take(&mut self.spu);
        {
            let (main, wram, sw, wramcnt) = (&self.main, &self.wram7, &self.swram, self.wramcnt);
            let rd = |a: u32| -> u8 {
                match a >> 24 {
                    2 => main[(a & 0x3F_FFFF) as usize],
                    3 if a >= 0x0380_0000 => wram[(a & 0xFFFF) as usize],
                    3 => match wramcnt & 3 {
                        0 => wram[(a & 0xFFFF) as usize],
                        1 => sw[(a & 0x3FFF) as usize],
                        2 => sw[0x4000 + (a & 0x3FFF) as usize],
                        _ => sw[(a & 0x7FFF) as usize],
                    },
                    _ => 0,
                }
            };
            spu.mix(n, &rd);
        }
        self.spu = spu;
    }
    pub fn raise9(&mut self, bit: u32) { self.s9.if_ |= bit; }
    pub fn raise7(&mut self, bit: u32) { self.s7.if_ |= bit; }
}

// ---------------------------------------------------------------------- CPU buses
pub struct Bus9<'a>(pub &'a mut Mem);
pub struct Bus7<'a>(pub &'a mut Mem);

impl Bus for Bus9<'_> {
    fn read8(&mut self, a: u32) -> u8 { self.0.r8_9(a) }
    fn read16(&mut self, a: u32) -> u16 { self.0.r16_9(a) }
    fn read32(&mut self, a: u32) -> u32 { self.0.r32_9(a) }
    fn write8(&mut self, a: u32, v: u8) { self.0.w8_9(a, v) }
    fn write16(&mut self, a: u32, v: u16) { self.0.w16_9(a, v) }
    fn write32(&mut self, a: u32, v: u32) { self.0.w32_9(a, v) }
    fn swi(&mut self, cpu: &mut Arm, n: u32, pc: u32) { bios::swi9(self, cpu, n, pc) }
    fn cp15_read(&mut self, reg: u32) -> u32 { self.0.cp15_read(reg) }
    fn cp15_write(&mut self, reg: u32, v: u32) { self.0.cp15_write(reg, v) }
    fn vectors(&self) -> u32 { if self.0.cp15_ctrl & (1 << 13) != 0 { 0xFFFF_0000 } else { 0 } }
}
impl Bus for Bus7<'_> {
    fn read8(&mut self, a: u32) -> u8 { self.0.r8_7(a) }
    fn read16(&mut self, a: u32) -> u16 { self.0.r16_7(a) }
    fn read32(&mut self, a: u32) -> u32 { self.0.r32_7(a) }
    fn write8(&mut self, a: u32, v: u8) { self.0.w8_7(a, v) }
    fn write16(&mut self, a: u32, v: u16) { self.0.w16_7(a, v) }
    fn write32(&mut self, a: u32, v: u32) { self.0.w32_7(a, v) }
    fn swi(&mut self, cpu: &mut Arm, n: u32, pc: u32) { bios::swi7(self, cpu, n, pc) }
}

// ---------------------------------------------------------------------- system
pub struct Nds {
    pub cpu9: Arm,
    pub cpu7: Arm,
    pub m: Box<Mem>,
    frames: u64,
    pub n9: u64,
    pub n7: u64,
    pub prof: [f64; 3],
}

impl Nds {
    pub fn new(rom: Vec<u8>) -> Option<Nds> {
        if rom.len() < 0x200 { return None; }
        let m = Box::new(Mem {
            main: vec![0; 0x40_0000],
            swram: vec![0; 0x8000],
            wramcnt: 3,
            wram7: vec![0; 0x10000],
            itcm: vec![0; 0x8000],
            dtcm: vec![0; 0x4000],
            cp15_ctrl: 0x78,
            dtcm_reg: 0,
            itcm_reg: 0,
            dtcm_base: 0xFFFF_FFFF,
            dtcm_size: 0,
            itcm_size: 0,
            bios9: vec![0; 0x8000],
            bios7: vec![0; 0x4000],
            pal: vec![0; 0x800],
            oam: vec![0; 0x800],
            vram: vram::Vram::new(),
            s9: Side::new(),
            s7: Side::new(),
            buttons: 0,
            touch: (0, 0, false),
            lid_closed: false,
            mic: false,
            powcnt1: 0,
            exmemcnt: 0,
            card: card::Card::new(rom),
            spi: spi::Spi::new(),
            rtc: spi::Rtc::new(),
            gpu: gpu2d::Gpu2d::new(),
            gx: gpu3d::Gpu3d::new(),
            spu: spu::Spu::new(),
            vcount: 0,
            halt9_req: false,
            fb: vec![0; W * H * 2 * 4],
            time: 0,
            log: Vec::new(),
            trace9: std::env::var_os("EMU_TRACE").map(|_| VecDeque::new()),
            wifi_reads: 0,
            card_cmds: 0,
            fifo_log: Vec::new(),
            io_log: Vec::new(),
            snd_acc: 0.0,
            swi_counts: [0; 32],
            no2d: std::env::var_os("EMU_NO2D").is_some(),
            wifi_last: 0,
            wifi: vec![0; 0x2000],
            trace7: std::env::var("EMU_TRACE").map(|v| v == "7").unwrap_or(false),
        });
        let mut nds = Nds { cpu9: Arm::new(true), cpu7: Arm::new(false), m, frames: 0, n9: 0, n7: 0, prof: [0.0; 3] };
        boot::direct_boot(&mut nds);
        Some(nds)
    }

    /// Run both CPUs for `cycles` 33 MHz cycles.
    fn run(&mut self, cycles: u32) {
        let target = self.m.time + cycles as u64;
        while self.m.time < target {
            let slice = ((target - self.m.time) as u32).min(32);
            #[cfg(not(target_arch = "wasm32"))]
            let t0 = std::time::Instant::now();
            // ARM9: 2 cycles per 33 MHz cycle, ~2 cycles per instruction on average
            let mut budget = slice as i32 * 2;
            {
                let m = &mut *self.m;
                if m.s9.pending() {
                    m.s9.halt = false;
                    if m.s9.ime {
                        let vec = if m.cp15_ctrl & (1 << 13) != 0 { 0xFFFF_0000 } else { 0 };
                        self.cpu9.irq(vec);
                    }
                }
            }
            while budget > 0 {
                let m = &mut *self.m;
                if m.s9.halt { break; }
                if m.trace9.is_some() && !m.trace7 {
                    let pc = self.cpu9.r[15];
                    let op = if self.cpu9.thumb() { m.r16_9(pc) as u32 } else { m.r32_9(pc) };
                    let r = self.cpu9.r;
                    let t = m.trace9.as_mut().unwrap();
                    if t.len() >= 3000 { t.pop_front(); }
                    t.push_back((pc, op, r));
                }
                let c = self.cpu9.step(&mut Bus9(m));
                self.n9 += 1;
                budget -= (c * 2) as i32;
                if m.halt9_req { m.halt9_req = false; m.s9.halt = true; }
            }
            #[cfg(not(target_arch = "wasm32"))]
            let t1 = std::time::Instant::now();
            let mut budget = slice as i32;
            {
                let m = &mut *self.m;
                if m.s7.pending() {
                    m.s7.halt = false;
                    if m.s7.ime { self.cpu7.irq(0); }
                }
            }
            while budget > 0 {
                let m = &mut *self.m;
                if m.s7.halt { break; }
                if m.trace7 {
                    let pc = self.cpu7.r[15];
                    let op = if self.cpu7.thumb() { m.r16_7(pc) as u32 } else { m.r32_7(pc) };
                    let r = self.cpu7.r;
                    if let Some(t) = m.trace9.as_mut() {
                        if t.len() >= 3000 { t.pop_front(); }
                        t.push_back((pc, op, r));
                    }
                }
                let c = self.cpu7.step(&mut Bus7(m));
                self.n7 += 1;
                budget -= c as i32;
            }
            #[cfg(not(target_arch = "wasm32"))]
            { let t2 = std::time::Instant::now(); self.prof[0] += (t1 - t0).as_secs_f64(); self.prof[2] += (t2 - t1).as_secs_f64(); }
            if self.m.gx.irq_mode() != 0 { self.m.s9.if_ |= 1 << 21; }
            self.m.time += slice as u64;
            self.m.timers_step(slice);
        }
    }

    fn line(&mut self) {
        let line = self.m.vcount;
        // start of line
        if line == 192 {
            for s in [&mut self.m.s9, &mut self.m.s7] {
                s.dispstat |= 1;
                if s.dispstat & 8 != 0 { s.if_ |= 1; }
            }
            self.m.dma_trigger9(1);
            self.m.dma_trigger7(1);
            let d3 = u16::from_le_bytes([self.m.s9.io[0x60], self.m.s9.io[0x61]]);
            self.m.gx.vblank(&self.m.vram, d3);
        }
        if line == LINES - 1 {
            self.m.s9.dispstat &= !1;
            self.m.s7.dispstat &= !1;
        }
        for (k, s) in [&mut self.m.s9, &mut self.m.s7].into_iter().enumerate() {
            let target = ((s.dispstat >> 8) | ((s.dispstat & 0x80) << 1)) as u32;
            if line == target {
                s.dispstat |= 4;
                if s.dispstat & 0x20 != 0 { s.if_ |= 4; }
            } else {
                s.dispstat &= !4;
            }
            let _ = k;
        }
        self.run(HBLANK_AT);
        // hblank
        for s in [&mut self.m.s9, &mut self.m.s7] {
            s.dispstat |= 2;
            if s.dispstat & 0x10 != 0 { s.if_ |= 2; }
        }
        if line < 192 {
            #[cfg(not(target_arch = "wasm32"))]
            let t = std::time::Instant::now();
            self.m.render_line(line as usize);
            #[cfg(not(target_arch = "wasm32"))]
            { self.prof[1] += t.elapsed().as_secs_f64(); }
            self.m.dma_trigger9(2);
        }
        if line == 0 { self.m.dma_trigger9(3); }
        self.run(LINE_CYCLES - HBLANK_AT);
        self.m.s9.dispstat &= !2;
        self.m.s7.dispstat &= !2;
        self.m.vcount = (line + 1) % LINES;
        self.m.snd_acc += 48_000.0 * (LINE_CYCLES as f64) / 33_513_982.0;
        let n = self.m.snd_acc as usize;
        if n > 0 {
            self.m.snd_acc -= n as f64;
            self.m.spu_mix(n);
        }
    }
}

impl Core for Nds {
    fn save_state(&self) -> Vec<u8> { crate::state::save_all("NDS", STATE_VERSION, self) }
    fn load_state(&mut self, data: &[u8]) -> bool {
        let keep = self.save_state();
        if crate::state::load_all("NDS", STATE_VERSION, self, data).is_ok() { return true; }
        let _ = crate::state::load_all("NDS", STATE_VERSION, self, &keep);
        false
    }
    fn run_frame(&mut self) {
        for _ in 0..LINES {
            self.line();
        }
        self.m.gx.finish();   // the 3D frame rasterised on another core since vblank
        self.frames += 1;
        self.m.rtc.elapsed += 1.0 / 59.8261;
        if self.m.trace9.is_some() {
            let (p9, p7, h9, h7) = (self.cpu9.r[15], self.cpu7.r[15], self.m.s9.halt, self.m.s7.halt);
            self.m.log.push(format!("frame {} cards {} arm9 {:08X}{} arm7 {:08X}{}", self.frames, self.m.card_cmds, p9, if h9 { " (halt)" } else { "" }, p7, if h7 { " (halt)" } else { "" }));
        }
    }
    fn framebuffer(&self) -> &[u8] { &self.m.fb }
    fn width(&self) -> usize { W }
    fn height(&self) -> usize { H * 2 }
    fn set_buttons(&mut self, b: u32) { self.m.buttons = b; }
    fn take_audio(&mut self, out: &mut Vec<f32>) { self.m.spu.take(out); }
    fn save_ram(&self) -> &[u8] { &self.m.card.save.data }
    fn load_save_ram(&mut self, data: &[u8]) { self.m.card.save.load(data); }
    fn fps(&self) -> f64 { 33_513_982.0 / (LINE_CYCLES * LINES) as f64 }
    fn set_touch(&mut self, x: i32, y: i32, down: bool) {
        self.m.touch = (x.clamp(0, 255) as u16, y.clamp(0, 191) as u16, down);
    }
    fn set_lid(&mut self, closed: bool) {
        if self.m.lid_closed && !closed { self.m.raise7(1 << 22); }
        self.m.lid_closed = closed;
    }
    fn set_mic(&mut self, on: bool) { self.m.mic = on; }
    fn set_render(&mut self, on: bool) { self.m.no2d = !on; self.m.gx.skip_raster = !on; }
    fn set_time(&mut self, secs: f64) { self.m.rtc.base = secs; self.m.rtc.elapsed = 0.0; }
    fn rom_region(&self) -> (usize, usize) { (self.m.card.rom.as_ptr() as usize, self.m.card.rom.len()) }
    fn debug(&self) -> String {
        let mut s = format!("instructions per frame: arm9 {} arm7 {}  time: arm9 {:.2}s arm7 {:.2}s 2D+capture {:.2}s 3D raster {:.2}s  3D: polys {} swaps {} vertices {} clipped {}\n", self.n9 / self.frames.max(1), self.n7 / self.frames.max(1), self.prof[0], self.prof[2], self.prof[1], self.m.gx.prof_3d, self.m.gx.stat[0], self.m.gx.stat[1], self.m.gx.stat[2], self.m.gx.stat[3]);
        s += &format!(
            "arm9 pc={:08X} cpsr={:08X} halt={} ie={:08X} if={:08X} ime={}\narm7 pc={:08X} cpsr={:08X} halt={} ie={:08X} if={:08X} ime={}\npowcnt={:04X} dispcnt={:08X} vram={:02X?}\nr9=",
            self.cpu9.r[15], self.cpu9.cpsr, self.m.s9.halt, self.m.s9.ie, self.m.s9.if_, self.m.s9.ime,
            self.cpu7.r[15], self.cpu7.cpsr, self.m.s7.halt, self.m.s7.ie, self.m.s7.if_, self.m.s7.ime,
            self.m.powcnt1, u32::from_le_bytes(self.m.s9.io[0..4].try_into().unwrap()), self.m.vram.cnt,
        );
        s += &format!("dispstat9={:04X} dispstat7={:04X} sync9={:04X} sync7={:04X} fifo9->7={} fifo7->9={} cnt9={:04X} cnt7={:04X} swiwait9={} swiwait7={} dtcm={:08X}\n", self.m.s9.dispstat, self.m.s7.dispstat, self.m.s9.ipcsync, self.m.s7.ipcsync, self.m.s9.send.len(), self.m.s7.send.len(), self.m.s9.fifocnt, self.m.s7.fifocnt, self.m.s9.swi_wait, self.m.s7.swi_wait, self.m.dtcm_base);
        for v in &self.cpu9.r { s += &format!("{v:08X} "); }
        s += "\nIO7: "; s += &self.m.io_log.join(", ");
        s += "\nSAVE SPI: "; s += &self.m.card.spi_log.join(" ");
        for l in self.m.fifo_log.iter().take(0) { s += "\n  FIFO "; s += l; }
        let io = &self.m.s9.io;
        let r16 = |o: usize| u16::from_le_bytes([io[o], io[o + 1]]);
        s += &format!("\nengB dispcnt={:08X} bg0-3={:04X} {:04X} {:04X} {:04X} bright={:04X} bld={:04X} | engA bright={:04X} bg={:04X} {:04X} {:04X} {:04X} cap={:08X}", u32::from_le_bytes([io[0x1000], io[0x1001], io[0x1002], io[0x1003]]), r16(0x1008), r16(0x100A), r16(0x100C), r16(0x100E), r16(0x106C), r16(0x1050), r16(0x6C), r16(0x08), r16(0x0A), r16(0x0C), r16(0x0E), u32::from_le_bytes([io[0x64], io[0x65], io[0x66], io[0x67]]));
        let nz = |v: &[u8]| v.iter().filter(|&&b| b != 0).count();
        let i16at = |o: usize| i16::from_le_bytes([io[o], io[o + 1]]);
        s += &format!("\nengB BG2 pa={} pb={} pc={} pd={} BG3 pa={} pd={} refs={:?} | bankC nz={} bankH nz={} palB nz={} BG1 hofs={} vofs={}", i16at(0x1020), i16at(0x1022), i16at(0x1024), i16at(0x1026), i16at(0x1030), i16at(0x1036), self.m.gpu.refs_dbg(1), nz(&self.m.vram.banks[2]), nz(&self.m.vram.banks[7]), nz(&self.m.pal[0x400..0x800]), r16(0x1014), r16(0x1016));
        s += &format!("\nB line 100: {}", self.m.bg_debug(1, 100));
        let oam = &self.m.oam[0x400..];
        let o16 = |o: usize| u16::from_le_bytes([oam[o], oam[o + 1]]);
        let act: Vec<String> = (0..128).filter(|&i| { let a0 = o16(i * 8); a0 & 0x300 != 0x200 }).take(14).map(|i| format!("#{i}:{:04X}/{:04X}/{:04X}", o16(i * 8), o16(i * 8 + 2), o16(i * 8 + 4))).collect();
        s += &format!("\nOAM B active={} {:?}", (0..128).filter(|&i| o16(i * 8) & 0x300 != 0x200).count(), act);
        s += &format!("\nARM9 SWIs: {:?}", self.m.swi_counts.iter().enumerate().filter(|(_, &n)| n > 0).map(|(i, n)| format!("{i:02X}x{n}")).collect::<Vec<_>>());
        s += &format!("\nwifi reads={} last={:08X}", self.m.wifi_reads, self.m.wifi_last);
        s += "\nr7=";
        for v in &self.cpu7.r { s += &format!("{v:08X} "); }
        for l in self.m.log.iter().rev().take(25).rev() { s += "\n  "; s += l; }
        if let Some(t) = &self.m.trace9 {
            for (pc, op, r) in t { s += &format!("\n  {pc:08X} {op:08X}  r0={:08X} r1={:08X} r2={:08X} r3={:08X} r12={:08X}", r[0], r[1], r[2], r[3], r[12]); }
        }
        s
    }
}
