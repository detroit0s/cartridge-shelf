//! NES core: 6502 CPU (incl. common unofficial opcodes), PPU (scanline renderer with loopy
//! scrolling), controllers and mappers 0/1/2/3/4/7. Sound lives in `nes_apu.rs`.
use crate::prelude::*;

use crate::nes_apu::Apu;
use crate::{btn, Core};

const W: usize = 256;
const H: usize = 240;

const PALETTE: [u32; 64] = [
    0x7C7C7C, 0x0000FC, 0x0000BC, 0x4428BC, 0x940084, 0xA80020, 0xA81000, 0x881400,
    0x503000, 0x007800, 0x006800, 0x005800, 0x004058, 0x000000, 0x000000, 0x000000,
    0xBCBCBC, 0x0078F8, 0x0058F8, 0x6844FC, 0xD800CC, 0xE40058, 0xF83800, 0xE45C10,
    0xAC7C00, 0x00B800, 0x00A800, 0x00A844, 0x008888, 0x000000, 0x000000, 0x000000,
    0xF8F8F8, 0x3CBCFC, 0x6888FC, 0x9878F8, 0xF878F8, 0xF85898, 0xF87858, 0xFCA044,
    0xF8B800, 0xB8F818, 0x58D854, 0x58F898, 0x00E8D8, 0x787878, 0x000000, 0x000000,
    0xFCFCFC, 0xA4E4FC, 0xB8B8F8, 0xD8B8F8, 0xF8B8F8, 0xF8A4C0, 0xF0D0B0, 0xFCE0A8,
    0xF8D878, 0xD8F878, 0xB8F8B8, 0xB8F8D8, 0x00FCFC, 0xF8D8F8, 0x000000, 0x000000,
];

const CYC: [u8; 256] = [
    7, 6, 2, 8, 3, 3, 5, 5, 3, 2, 2, 2, 4, 4, 6, 6, 2, 5, 2, 8, 4, 4, 6, 6, 2, 4, 2, 7, 4, 4, 7, 7,
    6, 6, 2, 8, 3, 3, 5, 5, 4, 2, 2, 2, 4, 4, 6, 6, 2, 5, 2, 8, 4, 4, 6, 6, 2, 4, 2, 7, 4, 4, 7, 7,
    6, 6, 2, 8, 3, 3, 5, 5, 3, 2, 2, 2, 3, 4, 6, 6, 2, 5, 2, 8, 4, 4, 6, 6, 2, 4, 2, 7, 4, 4, 7, 7,
    6, 6, 2, 8, 3, 3, 5, 5, 4, 2, 2, 2, 5, 4, 6, 6, 2, 5, 2, 8, 4, 4, 6, 6, 2, 4, 2, 7, 4, 4, 7, 7,
    2, 6, 2, 6, 3, 3, 3, 3, 2, 2, 2, 2, 4, 4, 4, 4, 2, 6, 2, 6, 4, 4, 4, 4, 2, 5, 2, 5, 5, 5, 5, 5,
    2, 6, 2, 6, 3, 3, 3, 3, 2, 2, 2, 2, 4, 4, 4, 4, 2, 5, 2, 5, 4, 4, 4, 4, 2, 4, 2, 4, 4, 4, 4, 4,
    2, 6, 2, 8, 3, 3, 5, 5, 2, 2, 2, 2, 4, 4, 6, 6, 2, 5, 2, 8, 4, 4, 6, 6, 2, 4, 2, 7, 4, 4, 7, 7,
    2, 6, 2, 8, 3, 3, 5, 5, 2, 2, 2, 2, 4, 4, 6, 6, 2, 5, 2, 8, 4, 4, 6, 6, 2, 4, 2, 7, 4, 4, 7, 7,
];

// addressing modes
const IMP: u8 = 0;
const IMM: u8 = 1;
const ZP: u8 = 2;
const ZPX: u8 = 3;
const ZPY: u8 = 4;
const ABS: u8 = 5;
const ABX: u8 = 6;
const ABY: u8 = 7;
const IND: u8 = 8;
const IZX: u8 = 9;
const IZY: u8 = 10;
const REL: u8 = 11;
const ACC: u8 = 12;

const fn mode_of(op: u8) -> u8 {
    let col = op & 0x1F;
    match col {
        0x00 => match op { 0x20 => ABS, 0x00 | 0x40 | 0x60 => IMP, _ => IMM },
        0x01 | 0x03 => IZX,
        0x02 => if op >= 0x80 { IMM } else { IMP },
        0x04..=0x07 => ZP,
        0x08 | 0x18 | 0x1A => IMP,
        0x09 | 0x0B => IMM,
        0x0A => if op < 0x80 { ACC } else { IMP },
        0x0C => if op == 0x6C { IND } else { ABS },
        0x0D..=0x0F => ABS,
        0x10 => REL,
        0x11 | 0x13 => IZY,
        0x12 => IMP,
        0x14..=0x17 => if matches!(op, 0x96 | 0x97 | 0xB6 | 0xB7) { ZPY } else { ZPX },
        0x19 | 0x1B => ABY,
        0x1C | 0x1D => ABX,
        _ => if matches!(op, 0x9E | 0x9F | 0xBE | 0xBF) { ABY } else { ABX },
    }
}

/// Addressing mode of every opcode, worked out once at compile time.
const MODE: [u8; 256] = {
    let mut t = [0u8; 256];
    let mut i = 0;
    while i < 256 { t[i] = mode_of(i as u8); i += 1; }
    t
};

const FC: u8 = 0x01;
const FZ: u8 = 0x02;
const FI: u8 = 0x04;
const FD: u8 = 0x08;
const FV: u8 = 0x40;
const FN: u8 = 0x80;

#[derive(Clone, Copy, PartialEq)]
enum Mirror { H, V, S0, S1, Four }
crate::snap_enum!(Mirror { H, V, S0, S1, Four });

struct Cart {
    prg: Vec<u8>,
    chr: Vec<u8>,
    chr_ram: bool,
    ram: Vec<u8>,
    battery: bool,
    mapper: u8,
    mirror: Mirror,
    four: bool,
    prg_map: [usize; 4],
    chr_map: [usize; 8],
    regs: [u8; 8],
    // MMC1
    shift: u8,
    shift_n: u8,
    control: u8,
    // MMC3
    select: u8,
    irq_latch: u8,
    irq_counter: u8,
    irq_reload: bool,
    irq_enable: bool,
    irq: bool,
    ram_on: bool,
}

// the PRG ROM is left out; CHR only when it is RAM
impl crate::state::Snap for Cart {
    fn save(&self, out: &mut Vec<u8>) {
        if self.chr_ram { self.chr.save(out); }
        crate::snap_fields!(save self, out: ram, battery, mapper, mirror, four, prg_map, chr_map, regs, shift, shift_n, control,
            select, irq_latch, irq_counter, irq_reload, irq_enable, irq, ram_on);
    }
    fn load(&mut self, inp: &mut crate::state::Reader) -> Result<(), ()> {
        if self.chr_ram { self.chr.load(inp)?; }
        crate::snap_fields!(load self, inp: ram, battery, mapper, mirror, four, prg_map, chr_map, regs, shift, shift_n, control,
            select, irq_latch, irq_counter, irq_reload, irq_enable, irq, ram_on);
        Ok(())
    }
}

impl Cart {
    fn new(data: &[u8]) -> Option<Cart> {
        if data.len() < 16 || &data[0..4] != b"NES\x1A" {
            return None;
        }
        let prg_len = data[4] as usize * 0x4000;
        let chr_len = data[5] as usize * 0x2000;
        let f6 = data[6];
        let mut f7 = data[7];
        if data[12..16].iter().any(|&b| b != 0) && f7 & 0x0C != 0x08 {
            f7 = 0; // old dumps with garbage in the header tail
        }
        let mapper = (f6 >> 4) | (f7 & 0xF0);
        let start = 16 + if f6 & 4 != 0 { 512 } else { 0 };
        let prg = data.get(start..start + prg_len)?.to_vec();
        let chr_ram = chr_len == 0;
        let chr = if chr_ram { vec![0; 0x2000] } else { data.get(start + prg_len..start + prg_len + chr_len)?.to_vec() };
        let four = f6 & 8 != 0;
        let mut c = Cart {
            prg,
            chr,
            chr_ram,
            ram: vec![0; 0x2000],
            battery: f6 & 2 != 0,
            mapper,
            mirror: if four { Mirror::Four } else if f6 & 1 != 0 { Mirror::V } else { Mirror::H },
            four,
            prg_map: [0; 4],
            chr_map: [0; 8],
            regs: [0; 8],
            shift: 0,
            shift_n: 0,
            control: 0x0C,
            select: 0,
            irq_latch: 0,
            irq_counter: 0,
            irq_reload: false,
            irq_enable: false,
            irq: false,
            ram_on: true,
        };
        if !matches!(mapper, 0 | 1 | 2 | 3 | 4 | 7) {
            return None;
        }
        if mapper == 4 {
            c.regs = [0, 2, 4, 5, 6, 7, 0, 1];
        }
        c.update();
        Some(c)
    }

    fn set_prg8(&mut self, slot: usize, bank: usize) {
        let n = (self.prg.len() / 0x2000).max(1);
        self.prg_map[slot] = (bank % n) * 0x2000;
    }
    fn set_prg16(&mut self, slot: usize, bank: usize) {
        self.set_prg8(slot * 2, bank * 2);
        self.set_prg8(slot * 2 + 1, bank * 2 + 1);
    }
    fn set_chr1(&mut self, slot: usize, bank: usize) {
        let n = (self.chr.len() / 0x400).max(1);
        self.chr_map[slot] = (bank % n) * 0x400;
    }
    fn set_chr4(&mut self, slot: usize, bank: usize) {
        for i in 0..4 { self.set_chr1(slot * 4 + i, bank * 4 + i); }
    }
    fn set_chr8(&mut self, bank: usize) {
        for i in 0..8 { self.set_chr1(i, bank * 8 + i); }
    }

    fn update(&mut self) {
        let n16 = (self.prg.len() / 0x4000).max(1);
        let n8 = (self.prg.len() / 0x2000).max(1);
        match self.mapper {
            0 => { self.set_prg16(0, 0); self.set_prg16(1, n16 - 1); self.set_chr8(0); }
            1 => {
                let c = self.control;
                self.mirror = match c & 3 { 0 => Mirror::S0, 1 => Mirror::S1, 2 => Mirror::V, _ => Mirror::H };
                let outer = if self.prg.len() > 0x40000 { (self.regs[1] & 0x10) as usize } else { 0 };
                let p = (self.regs[3] & 0x0F) as usize;
                match (c >> 2) & 3 {
                    0 | 1 => { self.set_prg16(0, outer | (p & !1)); self.set_prg16(1, outer | (p & !1) | 1); }
                    2 => { self.set_prg16(0, outer); self.set_prg16(1, outer | p); }
                    _ => { self.set_prg16(0, outer | p); self.set_prg16(1, outer | 0x0F); }
                }
                if c & 0x10 != 0 {
                    self.set_chr4(0, self.regs[1] as usize);
                    self.set_chr4(1, self.regs[2] as usize);
                } else {
                    self.set_chr4(0, (self.regs[1] & !1) as usize);
                    self.set_chr4(1, (self.regs[1] | 1) as usize);
                }
                self.ram_on = self.regs[3] & 0x10 == 0;
            }
            2 => { self.set_prg16(0, self.regs[0] as usize); self.set_prg16(1, n16 - 1); self.set_chr8(0); }
            3 => { self.set_prg16(0, 0); self.set_prg16(1, n16 - 1); self.set_chr8(self.regs[0] as usize & 3); }
            4 => {
                let r = self.regs;
                if self.select & 0x40 == 0 {
                    self.set_prg8(0, r[6] as usize);
                    self.set_prg8(2, n8 - 2);
                } else {
                    self.set_prg8(0, n8 - 2);
                    self.set_prg8(2, r[6] as usize);
                }
                self.set_prg8(1, r[7] as usize);
                self.set_prg8(3, n8 - 1);
                let inv = if self.select & 0x80 != 0 { 4 } else { 0 };
                self.set_chr1(inv, (r[0] & 0xFE) as usize);
                self.set_chr1(inv + 1, (r[0] | 1) as usize);
                self.set_chr1(inv + 2, (r[1] & 0xFE) as usize);
                self.set_chr1(inv + 3, (r[1] | 1) as usize);
                for i in 0..4 { self.set_chr1((4 - inv) + i, r[2 + i] as usize); }
            }
            7 => {
                let b = (self.regs[0] & 7) as usize;
                self.set_prg16(0, b * 2);
                self.set_prg16(1, b * 2 + 1);
                self.mirror = if self.regs[0] & 0x10 != 0 { Mirror::S1 } else { Mirror::S0 };
                self.set_chr8(0);
            }
            _ => {}
        }
    }

    fn prg_read(&self, a: u16) -> u8 {
        let a = a as usize - 0x8000;
        self.prg[self.prg_map[a >> 13] + (a & 0x1FFF)]
    }

    fn prg_write(&mut self, a: u16, v: u8) {
        match self.mapper {
            1 => {
                if v & 0x80 != 0 {
                    self.shift = 0;
                    self.shift_n = 0;
                    self.control |= 0x0C;
                } else {
                    self.shift |= (v & 1) << self.shift_n;
                    self.shift_n += 1;
                    if self.shift_n == 5 {
                        match (a >> 13) & 3 {
                            0 => self.control = self.shift,
                            r => self.regs[r as usize] = self.shift,
                        }
                        self.shift = 0;
                        self.shift_n = 0;
                    }
                }
            }
            2 | 3 => self.regs[0] = v & self.prg_read(a), // bus conflict
            7 => self.regs[0] = v,
            4 => match a & 0xE001 {
                0x8000 => self.select = v,
                0x8001 => self.regs[(self.select & 7) as usize] = v,
                0xA000 => if !self.four { self.mirror = if v & 1 != 0 { Mirror::H } else { Mirror::V } },
                0xA001 => self.ram_on = v & 0x80 != 0,
                0xC000 => self.irq_latch = v,
                0xC001 => { self.irq_counter = 0; self.irq_reload = true; }
                0xE000 => { self.irq_enable = false; self.irq = false; }
                _ => self.irq_enable = true,
            },
            _ => {}
        }
        self.update();
    }

    fn scanline(&mut self) {
        if self.mapper != 4 { return; }
        if self.irq_counter == 0 || self.irq_reload {
            self.irq_counter = self.irq_latch;
            self.irq_reload = false;
        } else {
            self.irq_counter -= 1;
        }
        if self.irq_counter == 0 && self.irq_enable {
            self.irq = true;
        }
    }

    fn chr_read(&self, a: u16) -> u8 {
        let a = a as usize;
        self.chr[self.chr_map[a >> 10] + (a & 0x3FF)]
    }
    fn chr_write(&mut self, a: u16, v: u8) {
        if self.chr_ram {
            let a = a as usize;
            let i = self.chr_map[a >> 10] + (a & 0x3FF);
            self.chr[i] = v;
        }
    }
    fn nt_index(&self, a: u16) -> usize {
        let a = (a as usize - 0x2000) & 0xFFF;
        let (table, off) = (a / 0x400, a & 0x3FF);
        match self.mirror {
            Mirror::V => (table & 1) * 0x400 + off,
            Mirror::H => (table >> 1) * 0x400 + off,
            Mirror::S0 => off,
            Mirror::S1 => 0x400 + off,
            Mirror::Four => a,
        }
    }
}

pub struct Nes {
    // cpu
    a: u8, x: u8, y: u8, s: u8, p: u8, pc: u16,
    ram: [u8; 0x800],
    nmi_pending: bool,
    stall: u32,
    // ppu
    ctrl: u8, mask: u8, status: u8, oam_addr: u8, oam: [u8; 256],
    v: u16, t: u16, fx: u8, w: bool, rbuf: u8, latch: u8,
    nt: [u8; 0x1000], pal: [u8; 32],
    dot: u32, line: u32, odd: bool, frame_done: bool,
    fb: Vec<u8>,
    // input
    buttons: u32, pad: u8, pad2: u8, strobe: bool,
    cart: Cart,
    apu: Apu,
}

impl Nes {
    pub fn new(rom: &[u8]) -> Option<Nes> {
        let cart = Cart::new(rom)?;
        let mut n = Nes {
            a: 0, x: 0, y: 0, s: 0xFD, p: 0x24, pc: 0,
            ram: [0; 0x800], nmi_pending: false, stall: 0,
            ctrl: 0, mask: 0, status: 0, oam_addr: 0, oam: [0; 256],
            v: 0, t: 0, fx: 0, w: false, rbuf: 0, latch: 0,
            nt: [0; 0x1000], pal: [0x0F; 32],
            dot: 0, line: 0, odd: false, frame_done: false,
            fb: vec![0; W * H * 4],
            buttons: 0, pad: 0, pad2: 0, strobe: false,
            cart,
            apu: Apu::new(),
        };
        n.pc = n.read16(0xFFFC);
        Some(n)
    }

    // ============================================================== CPU bus
    fn read(&mut self, a: u16) -> u8 {
        match a {
            0x0000..=0x1FFF => self.ram[(a & 0x7FF) as usize],
            0x2000..=0x3FFF => self.ppu_reg_read(a & 7),
            0x4015 => self.apu.read_status(),
            0x4016 => {
                if self.strobe { return 0x40 | (self.pad_byte() & 1); }
                let bit = self.pad & 1;
                self.pad = (self.pad >> 1) | 0x80;
                0x40 | bit
            }
            // player 2: buttons bits 16 and up (same layout as player 1, shifted)
            0x4017 => {
                if self.strobe { return 0x40 | (self.pad_byte_of(self.buttons >> 16) & 1); }
                let bit = self.pad2 & 1;
                self.pad2 = (self.pad2 >> 1) | 0x80;
                0x40 | bit
            }
            0x6000..=0x7FFF => self.cart.ram[(a - 0x6000) as usize],
            0x8000..=0xFFFF => self.cart.prg_read(a),
            _ => 0,
        }
    }
    fn write(&mut self, a: u16, v: u8) {
        match a {
            0x0000..=0x1FFF => self.ram[(a & 0x7FF) as usize] = v,
            0x2000..=0x3FFF => self.ppu_reg_write(a & 7, v),
            0x4014 => {
                let base = (v as u16) << 8;
                for i in 0..256u16 {
                    let b = self.read(base + i);
                    self.oam[self.oam_addr.wrapping_add(i as u8) as usize] = b;
                }
                self.stall += 513;
            }
            0x4016 => {
                self.strobe = v & 1 != 0;
                self.pad = self.pad_byte();
                self.pad2 = self.pad_byte_of(self.buttons >> 16);
            }
            0x4000..=0x4013 | 0x4015 | 0x4017 => self.apu.write(a, v),
            0x6000..=0x7FFF => { if self.cart.ram_on { self.cart.ram[(a - 0x6000) as usize] = v; } }
            0x8000..=0xFFFF => self.cart.prg_write(a, v),
            _ => {}
        }
    }
    fn read16(&mut self, a: u16) -> u16 {
        self.read(a) as u16 | (self.read(a.wrapping_add(1)) as u16) << 8
    }

    fn pad_byte(&self) -> u8 { self.pad_byte_of(self.buttons) }
    fn pad_byte_of(&self, b: u32) -> u8 {
        let mut v = 0u8;
        if b & btn::A != 0 { v |= 1; }
        if b & btn::B != 0 { v |= 2; }
        if b & btn::SELECT != 0 { v |= 4; }
        if b & btn::START != 0 { v |= 8; }
        if b & btn::UP != 0 { v |= 0x10; }
        if b & btn::DOWN != 0 && b & btn::UP == 0 { v |= 0x20; }
        if b & btn::LEFT != 0 { v |= 0x40; }
        if b & btn::RIGHT != 0 && b & btn::LEFT == 0 { v |= 0x80; }
        v
    }

    // ============================================================== PPU
    fn ppu_read(&self, a: u16) -> u8 {
        let a = a & 0x3FFF;
        match a {
            0x0000..=0x1FFF => self.cart.chr_read(a),
            0x2000..=0x3EFF => self.nt[self.cart.nt_index(a)],
            _ => self.pal[Self::pal_index(a)],
        }
    }
    fn ppu_write(&mut self, a: u16, v: u8) {
        let a = a & 0x3FFF;
        match a {
            0x0000..=0x1FFF => self.cart.chr_write(a, v),
            0x2000..=0x3EFF => { let i = self.cart.nt_index(a); self.nt[i] = v; }
            _ => self.pal[Self::pal_index(a)] = v & 0x3F,
        }
    }
    fn pal_index(a: u16) -> usize {
        let i = (a & 0x1F) as usize;
        if i >= 16 && i % 4 == 0 { i - 16 } else { i }
    }

    fn ppu_reg_read(&mut self, r: u16) -> u8 {
        match r {
            2 => {
                let v = (self.status & 0xE0) | (self.latch & 0x1F);
                self.status &= !0x80;
                self.w = false;
                self.latch = v;
                v
            }
            4 => self.oam[self.oam_addr as usize],
            7 => {
                let a = self.v & 0x3FFF;
                let v = if a >= 0x3F00 {
                    self.rbuf = self.ppu_read(a - 0x1000);
                    self.ppu_read(a)
                } else {
                    let old = self.rbuf;
                    self.rbuf = self.ppu_read(a);
                    old
                };
                self.v = self.v.wrapping_add(if self.ctrl & 4 != 0 { 32 } else { 1 });
                self.latch = v;
                v
            }
            _ => self.latch,
        }
    }

    fn ppu_reg_write(&mut self, r: u16, v: u8) {
        self.latch = v;
        match r {
            0 => {
                if self.ctrl & 0x80 == 0 && v & 0x80 != 0 && self.status & 0x80 != 0 {
                    self.nmi_pending = true;
                }
                self.ctrl = v;
                self.t = (self.t & 0xF3FF) | (((v & 3) as u16) << 10);
            }
            1 => self.mask = v,
            3 => self.oam_addr = v,
            4 => { self.oam[self.oam_addr as usize] = v; self.oam_addr = self.oam_addr.wrapping_add(1); }
            5 => {
                if !self.w {
                    self.t = (self.t & 0xFFE0) | (v >> 3) as u16;
                    self.fx = v & 7;
                } else {
                    self.t = (self.t & 0x8C1F) | (((v & 7) as u16) << 12) | (((v & 0xF8) as u16) << 2);
                }
                self.w = !self.w;
            }
            6 => {
                if !self.w {
                    self.t = (self.t & 0x00FF) | (((v & 0x3F) as u16) << 8);
                } else {
                    self.t = (self.t & 0xFF00) | v as u16;
                    self.v = self.t;
                }
                self.w = !self.w;
            }
            7 => {
                self.ppu_write(self.v, v);
                self.v = self.v.wrapping_add(if self.ctrl & 4 != 0 { 32 } else { 1 });
            }
            _ => {}
        }
    }

    fn inc_y(&mut self) {
        if self.v & 0x7000 != 0x7000 {
            self.v += 0x1000;
        } else {
            self.v &= !0x7000;
            let mut y = (self.v & 0x03E0) >> 5;
            if y == 29 {
                y = 0;
                self.v ^= 0x0800;
            } else if y == 31 {
                y = 0;
            } else {
                y += 1;
            }
            self.v = (self.v & !0x03E0) | (y << 5);
        }
    }

    fn ppu_tick(&mut self) {
        let rendering = self.mask & 0x18 != 0;
        let (line, dot) = (self.line, self.dot);
        if line < 240 || line == 261 {
            if line < 240 && dot == 256 {
                self.render_line(line as usize);
            }
            if rendering {
                match dot {
                    256 => self.inc_y(),
                    257 => self.v = (self.v & !0x041F) | (self.t & 0x041F),
                    260 => self.cart.scanline(),
                    280 if line == 261 => self.v = (self.v & !0x7BE0) | (self.t & 0x7BE0),
                    _ => {}
                }
            }
            if line == 261 && dot == 1 {
                self.status &= !0xE0;
            }
        } else if line == 241 && dot == 1 {
            self.status |= 0x80;
            if self.ctrl & 0x80 != 0 { self.nmi_pending = true; }
            self.frame_done = true;
        }
        self.dot += 1;
        if line == 261 && self.dot == 340 && self.odd && rendering {
            self.dot = 341;
        }
        if self.dot > 340 {
            self.dot = 0;
            self.line += 1;
            if self.line > 261 {
                self.line = 0;
                self.odd = !self.odd;
            }
        }
    }

    fn render_line(&mut self, y: usize) {
        let mut bg = [0u8; W];
        let mut out = [0u8; W];
        if self.mask & 0x08 != 0 {
            let mut v = self.v;
            let fine_y = (v >> 12) & 7;
            let base = if self.ctrl & 0x10 != 0 { 0x1000 } else { 0 };
            // decode 33 whole tiles into a wider line, then take the 256 pixels after the fine scroll
            let mut wide = [0u8; 33 * 8];
            for tile in wide.chunks_exact_mut(8) {
                let idx = self.nt[self.cart.nt_index(0x2000 | (v & 0x0FFF))] as u16;
                let at = self.nt[self.cart.nt_index(0x23C0 | (v & 0x0C00) | ((v >> 4) & 0x38) | ((v >> 2) & 7))];
                let shift = ((v >> 4) & 4) | (v & 2);
                let pal = (at >> shift) & 3;
                let pa = base + idx * 16 + fine_y;          // always below 0x2000: pattern tables
                let lo = self.cart.chr_read(pa);
                let hi = self.cart.chr_read(pa + 8);
                for (px, p) in tile.iter_mut().enumerate() {
                    let bit = 7 - px;
                    let ci = (((hi >> bit) & 1) << 1) | ((lo >> bit) & 1);
                    *p = if ci == 0 { 0 } else { (pal << 2) | ci };
                }
                if v & 0x1F == 31 { v = (v & !0x1F) ^ 0x400; } else { v += 1; }
            }
            let fx = self.fx as usize;
            bg.copy_from_slice(&wide[fx..fx + W]);
            if self.mask & 0x02 == 0 {
                for p in bg.iter_mut().take(8) { *p = 0; }
            }
        }
        for x in 0..W {
            out[x] = self.pal[bg[x] as usize];
        }

        if self.mask & 0x10 != 0 {
            let h: i32 = if self.ctrl & 0x20 != 0 { 16 } else { 8 };
            let mut list = [0usize; 8];
            let mut count = 0;
            for i in 0..64 {
                let row = y as i32 - (self.oam[i * 4] as i32 + 1);
                if (0..h).contains(&row) {
                    if count == 8 {
                        self.status |= 0x20;
                        break;
                    }
                    list[count] = i;
                    count += 1;
                }
            }
            let mut taken = [false; W];
            let spr_base = if self.ctrl & 0x08 != 0 { 0x1000u16 } else { 0 };
            for &i in &list[..count] {
                let sy = self.oam[i * 4] as i32 + 1;
                let tile = self.oam[i * 4 + 1] as u16;
                let attr = self.oam[i * 4 + 2];
                let sx = self.oam[i * 4 + 3] as usize;
                let mut row = y as i32 - sy;
                if attr & 0x80 != 0 { row = h - 1 - row; }
                let addr = if h == 16 {
                    let table = (tile & 1) * 0x1000;
                    let t = (tile & 0xFE) + if row >= 8 { 1 } else { 0 };
                    table + t * 16 + (row as u16 & 7)
                } else {
                    spr_base + tile * 16 + row as u16
                };
                let lo = self.ppu_read(addr);
                let hi = self.ppu_read(addr + 8);
                for px in 0..8 {
                    let x = sx + px;
                    if x >= W { break; }
                    if x < 8 && self.mask & 0x04 == 0 { continue; }
                    let bit = if attr & 0x40 != 0 { px } else { 7 - px };
                    let ci = (((hi >> bit) & 1) << 1) | ((lo >> bit) & 1);
                    if ci == 0 { continue; }
                    if i == 0 && bg[x] & 3 != 0 && x != 255 {
                        self.status |= 0x40;
                    }
                    if taken[x] { continue; }
                    taken[x] = true;
                    if attr & 0x20 == 0 || bg[x] & 3 == 0 {
                        out[x] = self.pal[0x10 + ((attr & 3) as usize) * 4 + ci as usize];
                    }
                }
            }
        }

        let gray = if self.mask & 1 != 0 { 0x30 } else { 0x3F };
        let row = &mut self.fb[y * W * 4..(y + 1) * W * 4];
        for (px, &o) in row.chunks_exact_mut(4).zip(out.iter()) {
            let c = PALETTE[(o & gray) as usize];
            px.copy_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, c as u8, 255]);
        }
    }

    // ============================================================== CPU
    fn fetch(&mut self) -> u8 {
        // code almost always runs from cartridge ROM: skip the general memory map for it
        let v = if self.pc >= 0x8000 { self.cart.prg_read(self.pc) } else { self.read(self.pc) };
        self.pc = self.pc.wrapping_add(1);
        v
    }
    fn push(&mut self, v: u8) {
        self.ram[0x100 | self.s as usize] = v;
        self.s = self.s.wrapping_sub(1);
    }
    fn pop(&mut self) -> u8 {
        self.s = self.s.wrapping_add(1);
        self.ram[0x100 | self.s as usize]
    }
    fn push16(&mut self, v: u16) { self.push((v >> 8) as u8); self.push(v as u8); }
    fn pop16(&mut self) -> u16 { let lo = self.pop() as u16; lo | (self.pop() as u16) << 8 }
    fn nz(&mut self, v: u8) {
        self.p = (self.p & !(FZ | FN)) | if v == 0 { FZ } else { 0 } | (v & FN);
    }
    fn set(&mut self, f: u8, on: bool) { if on { self.p |= f } else { self.p &= !f } }

    fn operand(&mut self, mode: u8) -> (u16, bool) {
        match mode {
            IMM => { let a = self.pc; self.pc = self.pc.wrapping_add(1); (a, false) }
            ZP => (self.fetch() as u16, false),
            ZPX => (self.fetch().wrapping_add(self.x) as u16, false),
            ZPY => (self.fetch().wrapping_add(self.y) as u16, false),
            ABS => { let lo = self.fetch() as u16; (lo | (self.fetch() as u16) << 8, false) }
            ABX | ABY => {
                let lo = self.fetch() as u16;
                let b = lo | (self.fetch() as u16) << 8;
                let a = b.wrapping_add(if mode == ABX { self.x } else { self.y } as u16);
                (a, (a ^ b) & 0xFF00 != 0)
            }
            IND => {
                let lo = self.fetch() as u16;
                let p = lo | (self.fetch() as u16) << 8;
                let hi_addr = (p & 0xFF00) | (p.wrapping_add(1) & 0xFF);
                (self.read(p) as u16 | (self.read(hi_addr) as u16) << 8, false)
            }
            IZX => {
                let z = self.fetch().wrapping_add(self.x);
                (self.ram[z as usize] as u16 | (self.ram[z.wrapping_add(1) as usize] as u16) << 8, false)
            }
            IZY => {
                let z = self.fetch();
                let b = self.ram[z as usize] as u16 | (self.ram[z.wrapping_add(1) as usize] as u16) << 8;
                let a = b.wrapping_add(self.y as u16);
                (a, (a ^ b) & 0xFF00 != 0)
            }
            REL => {
                let off = self.fetch() as i8;
                (self.pc.wrapping_add(off as u16), false)
            }
            _ => (0, false),
        }
    }

    fn adc(&mut self, v: u8) {
        let s = self.a as u16 + v as u16 + (self.p & FC) as u16;
        let r = s as u8;
        self.set(FV, (!(self.a ^ v) & (self.a ^ r) & 0x80) != 0);
        self.set(FC, s > 0xFF);
        self.a = r;
        self.nz(r);
    }
    fn cmp(&mut self, reg: u8, v: u8) {
        self.set(FC, reg >= v);
        self.nz(reg.wrapping_sub(v));
    }
    /// ASL ROL LSR ROR DEC INC on a value
    fn shift_op(&mut self, kind: u8, v: u8) -> u8 {
        let c = self.p & FC;
        let r = match kind {
            0 => { self.set(FC, v & 0x80 != 0); v << 1 }
            1 => { self.set(FC, v & 0x80 != 0); (v << 1) | c }
            2 => { self.set(FC, v & 1 != 0); v >> 1 }
            3 => { self.set(FC, v & 1 != 0); (v >> 1) | (c << 7) }
            6 => v.wrapping_sub(1),
            _ => v.wrapping_add(1),
        };
        self.nz(r);
        r
    }

    fn interrupt(&mut self, vector: u16) {
        self.push16(self.pc);
        self.push((self.p & !0x10) | 0x20);
        self.p |= FI;
        self.pc = self.read16(vector);
    }

    fn step(&mut self) -> u32 {
        if self.nmi_pending {
            self.nmi_pending = false;
            self.interrupt(0xFFFA);
            return 7;
        }
        if self.p & FI == 0 && (self.apu.frame_irq || self.apu.dmc_irq || self.cart.irq) {
            self.interrupt(0xFFFE);
            return 7;
        }
        let op = self.fetch();
        let mode = MODE[op as usize];
        let mut cyc = CYC[op as usize] as u32;
        let (addr, cross) = self.operand(mode);
        match op {
            0x00 => {
                self.pc = self.pc.wrapping_add(1);
                self.push16(self.pc);
                self.push(self.p | 0x30);
                self.p |= FI;
                self.pc = self.read16(0xFFFE);
            }
            0x20 => { let r = self.pc.wrapping_sub(1); self.push16(r); self.pc = addr; }
            0x40 => { self.p = (self.pop() & !0x10) | 0x20; self.pc = self.pop16(); }
            0x60 => self.pc = self.pop16().wrapping_add(1),
            0x4C | 0x6C => self.pc = addr,
            0x08 => self.push(self.p | 0x30),
            0x28 => self.p = (self.pop() & !0x10) | 0x20,
            0x48 => self.push(self.a),
            0x68 => { self.a = self.pop(); self.nz(self.a); }
            0x10 | 0x30 | 0x50 | 0x70 | 0x90 | 0xB0 | 0xD0 | 0xF0 => {
                let flag = [FN, FV, FC, FZ][(op >> 6) as usize];
                if (self.p & flag != 0) == (op & 0x20 != 0) {
                    cyc += 1 + ((self.pc ^ addr) & 0xFF00 != 0) as u32;
                    self.pc = addr;
                }
            }
            0x18 => self.p &= !FC,
            0x38 => self.p |= FC,
            0x58 => self.p &= !FI,
            0x78 => self.p |= FI,
            0xB8 => self.p &= !FV,
            0xD8 => self.p &= !FD,
            0xF8 => self.p |= FD,
            0x88 => { self.y = self.y.wrapping_sub(1); self.nz(self.y); }
            0xC8 => { self.y = self.y.wrapping_add(1); self.nz(self.y); }
            0xCA => { self.x = self.x.wrapping_sub(1); self.nz(self.x); }
            0xE8 => { self.x = self.x.wrapping_add(1); self.nz(self.x); }
            0xAA => { self.x = self.a; self.nz(self.x); }
            0xA8 => { self.y = self.a; self.nz(self.y); }
            0x8A => { self.a = self.x; self.nz(self.a); }
            0x98 => { self.a = self.y; self.nz(self.a); }
            0xBA => { self.x = self.s; self.nz(self.x); }
            0x9A => self.s = self.x,
            0x24 | 0x2C => {
                let v = self.read(addr);
                self.set(FZ, self.a & v == 0);
                self.p = (self.p & 0x3F) | (v & 0xC0);
            }
            0xE0 | 0xE4 | 0xEC => { let v = self.read(addr); self.cmp(self.x, v); }
            0xC0 | 0xC4 | 0xCC => { let v = self.read(addr); self.cmp(self.y, v); }
            0xA0 | 0xA4 | 0xB4 | 0xAC | 0xBC => {
                self.y = self.read(addr);
                self.nz(self.y);
                cyc += cross as u32;
            }
            0x84 | 0x94 | 0x8C => self.write(addr, self.y),
            0xEB => { let v = self.read(addr); self.adc(!v); }
            0x0B | 0x2B => { self.a &= self.read(addr); self.nz(self.a); self.set(FC, self.a & 0x80 != 0); }
            0x4B => { self.a &= self.read(addr); self.set(FC, self.a & 1 != 0); self.a >>= 1; self.nz(self.a); }
            0xCB => {
                let v = self.read(addr);
                let ax = self.a & self.x;
                self.set(FC, ax >= v);
                self.x = ax.wrapping_sub(v);
                self.nz(self.x);
            }
            // NOPs (official + unofficial) and the instructions that jam / are unstable
            0xEA | 0x1A | 0x3A | 0x5A | 0x7A | 0xDA | 0xFA | 0x80 | 0x82 | 0x89 | 0xC2 | 0xE2 | 0x04 | 0x44
            | 0x64 | 0x14 | 0x34 | 0x54 | 0x74 | 0xD4 | 0xF4 | 0x0C | 0x6B | 0x8B | 0x93 | 0x9B | 0x9C
            | 0x9E | 0x9F | 0xAB | 0xBB | 0x02 | 0x12 | 0x22 | 0x32 | 0x42 | 0x52 | 0x62 | 0x72 | 0x92
            | 0xB2 | 0xD2 | 0xF2 => {}
            0x1C | 0x3C | 0x5C | 0x7C | 0xDC | 0xFC => cyc += cross as u32,
            _ => {
                let aaa = op >> 5;
                match op & 3 {
                    1 => {
                        if aaa == 4 {
                            self.write(addr, self.a);
                        } else {
                            let v = self.read(addr);
                            cyc += cross as u32;
                            match aaa {
                                0 => { self.a |= v; self.nz(self.a); }
                                1 => { self.a &= v; self.nz(self.a); }
                                2 => { self.a ^= v; self.nz(self.a); }
                                3 => self.adc(v),
                                5 => { self.a = v; self.nz(v); }
                                6 => self.cmp(self.a, v),
                                _ => self.adc(!v),
                            }
                        }
                    }
                    2 => match aaa {
                        4 => self.write(addr, self.x),
                        5 => { self.x = self.read(addr); self.nz(self.x); cyc += cross as u32; }
                        _ => {
                            if mode == ACC {
                                self.a = self.shift_op(aaa, self.a);
                            } else {
                                let v = self.read(addr);
                                let r = self.shift_op(aaa, v);
                                self.write(addr, r);
                            }
                        }
                    },
                    3 => match aaa {
                        4 => self.write(addr, self.a & self.x),
                        5 => { let v = self.read(addr); self.a = v; self.x = v; self.nz(v); cyc += cross as u32; }
                        _ => {
                            let v = self.read(addr);
                            let kind = match aaa { 0 => 0, 1 => 1, 2 => 2, 3 => 3, 6 => 6, _ => 7 };
                            let r = self.shift_op(kind, v);
                            self.write(addr, r);
                            match aaa {
                                0 => { self.a |= r; self.nz(self.a); }
                                1 => { self.a &= r; self.nz(self.a); }
                                2 => { self.a ^= r; self.nz(self.a); }
                                3 => self.adc(r),
                                6 => self.cmp(self.a, r),
                                _ => self.adc(!r),
                            }
                        }
                    },
                    _ => {}
                }
            }
        }
        cyc
    }

    /// Advance the PPU by `n` dots. Only a few dots per line do anything (drawing the line, scroll
    /// copies, the MMC3 counter, flags, the odd-frame skip and the line wrap); the rest are skipped in
    /// one step. Same result as calling `ppu_tick` `n` times, without ~89,000 calls per frame.
    fn ppu_run(&mut self, mut n: u32) {
        while n > 0 {
            let next = match self.dot { 0..=1 => 1, 2..=256 => 256, 257 => 257, 258..=260 => 260, 261..=280 => 280, 281..=339 => 339, _ => 340 };
            if next > self.dot {
                let k = (next - self.dot).min(n);
                self.dot += k;
                n -= k;
            } else {
                self.ppu_tick();
                n -= 1;
            }
        }
    }

    fn clock(&mut self, cycles: u32) {
        // The PPU and APU don't affect each other within one instruction, so the PPU can run in one go.
        self.ppu_run(cycles * 3);
        let cart = &self.cart;
        self.apu.run(cycles, |a| cart.prg_read(a));
    }
}

crate::snap_struct!(Nes {
    a, x, y, s, p, pc, ram, nmi_pending, stall,
    ctrl, mask, status, oam_addr, oam, v, t, fx, w, rbuf, latch, nt, pal, dot, line, odd, frame_done, fb,
    buttons, pad, pad2, strobe, cart, apu,
});
const STATE_VERSION: u16 = 1;

impl Core for Nes {
    // RetroAchievements layout: the CPU's addresses (RAM mirrored to $1FFF, cartridge RAM at $6000, PRG at $8000)
    fn peek(&self, addr: u32) -> Option<u8> {
        Some(match addr {
            0x0000..=0x1FFF => self.ram[(addr & 0x7FF) as usize],
            0x6000..=0x7FFF => *self.cart.ram.get((addr - 0x6000) as usize).unwrap_or(&0),
            0x8000..=0xFFFF => self.cart.prg_read(addr as u16),
            0x2000..=0x5FFF => 0,
            _ => return None,
        })
    }
    fn ra_console(&self) -> u32 { 7 }
    fn poke(&mut self, addr: u32, val: u8) {
        match addr {
            0x0000..=0x1FFF => self.ram[(addr & 0x7FF) as usize] = val,
            0x6000..=0x7FFF => if let Some(b) = self.cart.ram.get_mut((addr - 0x6000) as usize) { *b = val; },
            _ => {}
        }
    }
    fn rom_mut(&mut self) -> &mut [u8] { &mut self.cart.prg }
    fn save_state(&self) -> Vec<u8> { crate::state::save_all("NES", STATE_VERSION, self) }
    fn load_state(&mut self, data: &[u8]) -> bool {
        let keep = self.save_state();
        if crate::state::load_all("NES", STATE_VERSION, self, data).is_ok() { return true; }
        let _ = crate::state::load_all("NES", STATE_VERSION, self, &keep);
        false
    }
    fn run_frame(&mut self) {
        self.frame_done = false;
        let mut spent = 0u32;
        while !self.frame_done && spent < 40_000 {
            let mut c = self.step();
            c += core::mem::take(&mut self.stall);
            self.clock(c);
            spent += c;
        }
    }
    fn framebuffer(&self) -> &[u8] { &self.fb }
    fn width(&self) -> usize { W }
    fn height(&self) -> usize { H }
    fn set_buttons(&mut self, b: u32) { self.buttons = b; }
    fn take_audio(&mut self, out: &mut Vec<f32>) { self.apu.take(out); }
    fn save_ram(&self) -> &[u8] { if self.cart.battery { &self.cart.ram } else { &[] } }
    fn load_save_ram(&mut self, data: &[u8]) {
        let n = data.len().min(self.cart.ram.len());
        self.cart.ram[..n].copy_from_slice(&data[..n]);
    }
    fn fps(&self) -> f64 { 60.0988 }
}
