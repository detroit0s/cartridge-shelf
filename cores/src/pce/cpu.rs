//! The HuC6280: a 65C02 core with the PC Engine's additions. Eight mapping registers turn the 16-bit
//! address into a 21-bit one (8 KB pages), the T flag turns ADC / AND / EOR / ORA into memory-to-
//! memory operations, block transfers (TII, TDD, TIN, TIA, TAI), the bit tests (TST, BBR, BBS, RMB,
//! SMB), the register swaps (SXY, SAX, SAY), the clears (CLA, CLX, CLY), the VDC shortcuts (ST0,
//! ST1, ST2) and the two clock speeds (CSH 7.16 MHz, CSL 1.79 MHz). Decimal mode works.
//! Memory goes through [`Bus`] with physical addresses; the CPU does the mapping itself.
//! Cycle counts are the HuC6280's (one more than the 6502 for most memory operands).

pub trait Bus {
    fn read(&mut self, phys: u32) -> u8;
    fn write(&mut self, phys: u32, v: u8);
}

const N: u8 = 0x80; const V: u8 = 0x40; const T: u8 = 0x20; const B: u8 = 0x10; const D: u8 = 0x08; const I: u8 = 0x04; const Z: u8 = 0x02; const C: u8 = 0x01;

/// Where ST0 / ST1 / ST2 write: the VDC's address, data low and data high ports.
pub const VDC_PORT: u32 = 0x1FE000;

pub const VEC_IRQ2: u16 = 0xFFF6;
pub const VEC_IRQ1: u16 = 0xFFF8;
pub const VEC_TIMER: u16 = 0xFFFA;
pub const VEC_NMI: u16 = 0xFFFC;
pub const VEC_RESET: u16 = 0xFFFE;

crate::snap_struct!(Cpu { a, x, y, s, pc, p, mpr, fast });
#[derive(Clone)]
pub struct Cpu {
    pub a: u8, pub x: u8, pub y: u8, pub s: u8, pub pc: u16, pub p: u8,
    pub mpr: [u8; 8],
    /// CSH (7.16 MHz) rather than CSL (1.79 MHz)
    pub fast: bool,
}

impl Default for Cpu { fn default() -> Cpu { Cpu::new() } }

/// Base cycles per opcode (branches: not taken; block transfers: without the per-byte part).
const CYCLES: [u8; 256] = [
    8, 7, 3, 5, 6, 4, 6, 7, 3, 2, 2, 2, 7, 5, 7, 6,
    2, 7, 7, 5, 6, 4, 6, 7, 2, 5, 2, 2, 7, 5, 7, 6,
    7, 7, 3, 5, 4, 4, 6, 7, 4, 2, 2, 2, 5, 5, 7, 6,
    2, 7, 7, 2, 4, 4, 6, 7, 2, 5, 2, 2, 5, 5, 7, 6,
    7, 7, 3, 4, 8, 4, 6, 7, 3, 2, 2, 2, 4, 5, 7, 6,
    2, 7, 7, 5, 3, 4, 6, 7, 2, 5, 3, 2, 2, 5, 7, 6,
    7, 7, 2, 2, 4, 4, 6, 7, 4, 2, 2, 2, 7, 5, 7, 6,
    2, 7, 7, 17, 4, 4, 6, 7, 2, 5, 4, 2, 7, 5, 7, 6,
    4, 7, 2, 7, 4, 4, 4, 7, 2, 2, 2, 2, 5, 5, 5, 6,
    2, 7, 7, 8, 4, 4, 4, 7, 2, 5, 2, 2, 5, 5, 5, 6,
    2, 7, 2, 7, 4, 4, 4, 7, 2, 2, 2, 2, 5, 5, 5, 6,
    2, 7, 7, 8, 4, 4, 4, 7, 2, 5, 2, 2, 5, 5, 5, 6,
    2, 7, 2, 17, 4, 4, 6, 7, 2, 2, 2, 2, 5, 5, 7, 6,
    2, 7, 7, 17, 3, 4, 6, 7, 2, 5, 3, 2, 2, 5, 7, 6,
    2, 7, 2, 17, 4, 4, 6, 7, 2, 2, 2, 2, 5, 5, 7, 6,
    2, 7, 7, 17, 2, 4, 6, 7, 2, 5, 4, 2, 2, 5, 7, 6,
];

impl Cpu {
    pub fn new() -> Cpu {
        let mut mpr = [0u8; 8];
        mpr[0] = 0xFF; mpr[1] = 0xF8;
        Cpu { a: 0, x: 0, y: 0, s: 0xFD, pc: 0, p: I | B, mpr, fast: false }
    }

    /// Reset: the vector at $FFFE, interrupts off, low speed, bank 0 at the top.
    pub fn reset<M: Bus>(&mut self, bus: &mut M) {
        self.mpr[7] = 0;
        self.p = I | B;
        self.fast = false;
        self.pc = self.rd16(bus, VEC_RESET);
    }

    #[inline(always)]
    pub fn phys(&self, a: u16) -> u32 { ((self.mpr[(a >> 13) as usize] as u32) << 13) | (a & 0x1FFF) as u32 }
    #[inline(always)]
    fn rd<M: Bus>(&self, bus: &mut M, a: u16) -> u8 { bus.read(self.phys(a)) }
    #[inline(always)]
    fn wr<M: Bus>(&self, bus: &mut M, a: u16, v: u8) { bus.write(self.phys(a), v) }
    fn rd16<M: Bus>(&self, bus: &mut M, a: u16) -> u16 { self.rd(bus, a) as u16 | (self.rd(bus, a.wrapping_add(1)) as u16) << 8 }
    fn fetch<M: Bus>(&mut self, bus: &mut M) -> u8 { let v = self.rd(bus, self.pc); self.pc = self.pc.wrapping_add(1); v }
    fn fetch16<M: Bus>(&mut self, bus: &mut M) -> u16 { let lo = self.fetch(bus) as u16; lo | (self.fetch(bus) as u16) << 8 }
    /// Zero page is logical $2000-$20FF, the stack $2100-$21FF (through MPR1).
    #[inline(always)]
    fn zp(a: u8) -> u16 { 0x2000 | a as u16 }
    fn zp16<M: Bus>(&self, bus: &mut M, a: u8) -> u16 { self.rd(bus, Self::zp(a)) as u16 | (self.rd(bus, Self::zp(a.wrapping_add(1))) as u16) << 8 }
    fn push<M: Bus>(&mut self, bus: &mut M, v: u8) { self.wr(bus, 0x2100 | self.s as u16, v); self.s = self.s.wrapping_sub(1); }
    fn pop<M: Bus>(&mut self, bus: &mut M) -> u8 { self.s = self.s.wrapping_add(1); self.rd(bus, 0x2100 | self.s as u16) }

    #[inline(always)]
    fn nz(&mut self, v: u8) -> u8 { self.p = (self.p & !(N | Z)) | (v & N) | if v == 0 { Z } else { 0 }; v }

    /// An interrupt through `vector`, if interrupts are enabled; the cycles it took (0 = refused).
    pub fn interrupt<M: Bus>(&mut self, bus: &mut M, vector: u16) -> u32 {
        if self.p & I != 0 && vector != VEC_NMI { return 0; }
        self.push(bus, (self.pc >> 8) as u8);
        self.push(bus, self.pc as u8);
        self.push(bus, (self.p & !B) | 0);
        self.p = (self.p | I) & !(D | T);
        self.pc = self.rd16(bus, vector);
        self.cycles(8)
    }

    #[inline(always)]
    fn cycles(&self, c: u32) -> u32 { if self.fast { c } else { c * 4 } }

    // ---- operand addresses
    fn a_zpx<M: Bus>(&mut self, bus: &mut M) -> u16 { let z = self.fetch(bus); Self::zp(z.wrapping_add(self.x)) }
    fn a_zpy<M: Bus>(&mut self, bus: &mut M) -> u16 { let z = self.fetch(bus); Self::zp(z.wrapping_add(self.y)) }
    fn a_izx<M: Bus>(&mut self, bus: &mut M) -> u16 { let z = self.fetch(bus).wrapping_add(self.x); self.zp16(bus, z) }
    fn a_izy<M: Bus>(&mut self, bus: &mut M) -> u16 { let z = self.fetch(bus); self.zp16(bus, z).wrapping_add(self.y as u16) }
    fn a_izp<M: Bus>(&mut self, bus: &mut M) -> u16 { let z = self.fetch(bus); self.zp16(bus, z) }
    fn a_abx<M: Bus>(&mut self, bus: &mut M) -> u16 { self.fetch16(bus).wrapping_add(self.x as u16) }
    fn a_aby<M: Bus>(&mut self, bus: &mut M) -> u16 { self.fetch16(bus).wrapping_add(self.y as u16) }

    // ---- arithmetic
    fn adc(&mut self, v: u8, a: u8) -> u8 {
        let c = (self.p & C) as u16;
        if self.p & D != 0 {
            let mut lo = (a & 0xF) as u16 + (v & 0xF) as u16 + c;
            let mut hi = (a >> 4) as u16 + (v >> 4) as u16;
            if lo > 9 { lo += 6; hi += 1; }
            let r = ((hi & 0xF) << 4 | (lo & 0xF)) as u8;
            self.p = (self.p & !(C | V)) | if hi > 9 { C } else { 0 } | if !(a ^ v) & (a ^ r) & 0x80 != 0 { V } else { 0 };
            let r = if hi > 9 { r.wrapping_add(0x60) } else { r };
            self.nz(r)
        } else {
            let r = a as u16 + v as u16 + c;
            self.p = (self.p & !(C | V)) | if r > 0xFF { C } else { 0 } | if !(a ^ v) & (a ^ r as u8) & 0x80 != 0 { V } else { 0 };
            self.nz(r as u8)
        }
    }
    fn sbc(&mut self, v: u8) {
        let a = self.a;
        let c = (self.p & C) as i16;
        if self.p & D != 0 {
            let mut lo = (a & 0xF) as i16 - (v & 0xF) as i16 + c - 1;
            let mut hi = (a >> 4) as i16 - (v >> 4) as i16;
            if lo < 0 { lo += 10; hi -= 1; }
            let borrow = hi < 0;
            if borrow { hi += 10; }
            let r = (((hi & 0xF) << 4) | (lo & 0xF)) as u8;
            let bin = a as i16 - v as i16 + c - 1;
            self.p = (self.p & !(C | V)) | if !borrow { C } else { 0 } | if (a ^ v) & (a ^ bin as u8) & 0x80 != 0 { V } else { 0 };
            self.a = self.nz(r);
        } else {
            let r = a as i16 - v as i16 + c - 1;
            self.p = (self.p & !(C | V)) | if r >= 0 { C } else { 0 } | if (a ^ v) & (a ^ r as u8) & 0x80 != 0 { V } else { 0 };
            self.a = self.nz(r as u8);
        }
    }
    fn cmp(&mut self, r: u8, v: u8) { let d = r.wrapping_sub(v); self.p = (self.p & !C) | if r >= v { C } else { 0 }; self.nz(d); }
    fn asl(&mut self, v: u8) -> u8 { self.p = (self.p & !C) | (v >> 7); self.nz(v << 1) }
    fn lsr(&mut self, v: u8) -> u8 { self.p = (self.p & !C) | (v & 1); self.nz(v >> 1) }
    fn rol(&mut self, v: u8) -> u8 { let c = self.p & C; self.p = (self.p & !C) | (v >> 7); self.nz(v << 1 | c) }
    fn ror(&mut self, v: u8) -> u8 { let c = self.p & C; self.p = (self.p & !C) | (v & 1); self.nz(v >> 1 | c << 7) }
    fn bit(&mut self, v: u8) { self.p = (self.p & !(N | V | Z)) | (v & (N | V)) | if self.a & v == 0 { Z } else { 0 }; }
    fn tst(&mut self, imm: u8, v: u8) { self.p = (self.p & !(N | V | Z)) | (v & (N | V)) | if imm & v == 0 { Z } else { 0 }; }
    fn branch<M: Bus>(&mut self, bus: &mut M, cond: bool) -> u32 {
        let off = self.fetch(bus) as i8;
        if cond { self.pc = self.pc.wrapping_add(off as i16 as u16); 2 } else { 0 }
    }
    /// ADC / AND / EOR / ORA with the T flag: on the zero-page byte at X instead of A.
    fn logic<M: Bus>(&mut self, bus: &mut M, t: bool, v: u8, f: fn(&mut Cpu, u8, u8) -> u8) -> u32 {
        if t {
            let a = Self::zp(self.x);
            let m = self.rd(bus, a);
            let r = f(self, m, v);
            self.wr(bus, a, r);
            3
        } else {
            self.a = f(self, self.a, v);
            0
        }
    }
    fn block<M: Bus>(&mut self, bus: &mut M, op: u8) -> u32 {
        let src = self.fetch16(bus);
        let dst = self.fetch16(bus);
        let len = self.fetch16(bus);
        let n = if len == 0 { 0x10000u32 } else { len as u32 };
        let (mut s, mut d) = (src, dst);
        for i in 0..n {
            let v = self.rd(bus, s);
            self.wr(bus, d, v);
            match op {
                0x73 => { s = s.wrapping_add(1); d = d.wrapping_add(1); }                              // TII
                0xC3 => { s = s.wrapping_sub(1); d = d.wrapping_sub(1); }                              // TDD
                0xD3 => { s = s.wrapping_add(1); }                                                      // TIN
                0xE3 => { s = s.wrapping_add(1); d = if i & 1 == 0 { d.wrapping_add(1) } else { d.wrapping_sub(1) }; }   // TIA
                _ => { d = d.wrapping_add(1); s = if i & 1 == 0 { s.wrapping_add(1) } else { s.wrapping_sub(1) }; }      // TAI
            }
        }
        6 * n
    }

    /// One instruction; the cycles it took at the current speed.
    pub fn step<M: Bus>(&mut self, bus: &mut M) -> u32 {
        let t = self.p & T != 0;
        self.p &= !T;
        let op = self.fetch(bus);
        let mut c = CYCLES[op as usize] as u32;
        macro_rules! rmw { ($addr:expr, $f:ident) => {{ let a = $addr; let v = self.rd(bus, a); let r = self.$f(v); self.wr(bus, a, r); }} }
        macro_rules! ld { ($reg:ident, $addr:expr) => {{ let a = $addr; let v = self.rd(bus, a); self.$reg = self.nz(v); }} }
        macro_rules! st { ($val:expr, $addr:expr) => {{ let a = $addr; let v = $val; self.wr(bus, a, v); }} }
        macro_rules! lg { ($addr:expr, $f:expr) => {{ let a = $addr; let v = self.rd(bus, a); c += self.logic(bus, t, v, $f); }} }
        macro_rules! lgi { ($f:expr) => {{ let v = self.fetch(bus); c += self.logic(bus, t, v, $f); }} }
        let ora = |cpu: &mut Cpu, a: u8, v: u8| cpu.nz(a | v);
        let and = |cpu: &mut Cpu, a: u8, v: u8| cpu.nz(a & v);
        let eor = |cpu: &mut Cpu, a: u8, v: u8| cpu.nz(a ^ v);
        let adc = |cpu: &mut Cpu, a: u8, v: u8| cpu.adc(v, a);
        match op {
            // ---- loads and stores
            0xA9 => { let v = self.fetch(bus); self.a = self.nz(v); }
            0xA5 => ld!(a, { let z = self.fetch(bus); Self::zp(z) }),
            0xB5 => ld!(a, self.a_zpx(bus)),
            0xAD => ld!(a, self.fetch16(bus)),
            0xBD => ld!(a, self.a_abx(bus)),
            0xB9 => ld!(a, self.a_aby(bus)),
            0xA1 => ld!(a, self.a_izx(bus)),
            0xB1 => ld!(a, self.a_izy(bus)),
            0xB2 => ld!(a, self.a_izp(bus)),
            0xA2 => { let v = self.fetch(bus); self.x = self.nz(v); }
            0xA6 => ld!(x, { let z = self.fetch(bus); Self::zp(z) }),
            0xB6 => ld!(x, self.a_zpy(bus)),
            0xAE => ld!(x, self.fetch16(bus)),
            0xBE => ld!(x, self.a_aby(bus)),
            0xA0 => { let v = self.fetch(bus); self.y = self.nz(v); }
            0xA4 => ld!(y, { let z = self.fetch(bus); Self::zp(z) }),
            0xB4 => ld!(y, self.a_zpx(bus)),
            0xAC => ld!(y, self.fetch16(bus)),
            0xBC => ld!(y, self.a_abx(bus)),
            0x85 => st!(self.a, { let z = self.fetch(bus); Self::zp(z) }),
            0x95 => st!(self.a, self.a_zpx(bus)),
            0x8D => st!(self.a, self.fetch16(bus)),
            0x9D => st!(self.a, self.a_abx(bus)),
            0x99 => st!(self.a, self.a_aby(bus)),
            0x81 => st!(self.a, self.a_izx(bus)),
            0x91 => st!(self.a, self.a_izy(bus)),
            0x92 => st!(self.a, self.a_izp(bus)),
            0x86 => st!(self.x, { let z = self.fetch(bus); Self::zp(z) }),
            0x96 => st!(self.x, self.a_zpy(bus)),
            0x8E => st!(self.x, self.fetch16(bus)),
            0x84 => st!(self.y, { let z = self.fetch(bus); Self::zp(z) }),
            0x94 => st!(self.y, self.a_zpx(bus)),
            0x8C => st!(self.y, self.fetch16(bus)),
            0x64 => st!(0, { let z = self.fetch(bus); Self::zp(z) }),
            0x74 => st!(0, self.a_zpx(bus)),
            0x9C => st!(0, self.fetch16(bus)),
            0x9E => st!(0, self.a_abx(bus)),
            // ---- transfers, stack
            0xAA => self.x = self.nz(self.a),
            0xA8 => self.y = self.nz(self.a),
            0x8A => self.a = self.nz(self.x),
            0x98 => self.a = self.nz(self.y),
            0xBA => self.x = self.nz(self.s),
            0x9A => self.s = self.x,
            0x48 => self.push(bus, self.a),
            0x08 => self.push(bus, self.p | B),
            0xDA => self.push(bus, self.x),
            0x5A => self.push(bus, self.y),
            0x68 => { let v = self.pop(bus); self.a = self.nz(v); }
            0x28 => { self.p = self.pop(bus) | B; }
            0xFA => { let v = self.pop(bus); self.x = self.nz(v); }
            0x7A => { let v = self.pop(bus); self.y = self.nz(v); }
            0x02 => core::mem::swap(&mut self.x, &mut self.y),
            0x22 => core::mem::swap(&mut self.a, &mut self.x),
            0x42 => core::mem::swap(&mut self.a, &mut self.y),
            0x62 => self.a = 0,
            0x82 => self.x = 0,
            0xC2 => self.y = 0,
            // ---- logic and arithmetic
            0x09 => lgi!(ora), 0x05 => lg!({ let z = self.fetch(bus); Self::zp(z) }, ora), 0x15 => lg!(self.a_zpx(bus), ora), 0x0D => lg!(self.fetch16(bus), ora),
            0x1D => lg!(self.a_abx(bus), ora), 0x19 => lg!(self.a_aby(bus), ora), 0x01 => lg!(self.a_izx(bus), ora), 0x11 => lg!(self.a_izy(bus), ora), 0x12 => lg!(self.a_izp(bus), ora),
            0x29 => lgi!(and), 0x25 => lg!({ let z = self.fetch(bus); Self::zp(z) }, and), 0x35 => lg!(self.a_zpx(bus), and), 0x2D => lg!(self.fetch16(bus), and),
            0x3D => lg!(self.a_abx(bus), and), 0x39 => lg!(self.a_aby(bus), and), 0x21 => lg!(self.a_izx(bus), and), 0x31 => lg!(self.a_izy(bus), and), 0x32 => lg!(self.a_izp(bus), and),
            0x49 => lgi!(eor), 0x45 => lg!({ let z = self.fetch(bus); Self::zp(z) }, eor), 0x55 => lg!(self.a_zpx(bus), eor), 0x4D => lg!(self.fetch16(bus), eor),
            0x5D => lg!(self.a_abx(bus), eor), 0x59 => lg!(self.a_aby(bus), eor), 0x41 => lg!(self.a_izx(bus), eor), 0x51 => lg!(self.a_izy(bus), eor), 0x52 => lg!(self.a_izp(bus), eor),
            0x69 => lgi!(adc), 0x65 => lg!({ let z = self.fetch(bus); Self::zp(z) }, adc), 0x75 => lg!(self.a_zpx(bus), adc), 0x6D => lg!(self.fetch16(bus), adc),
            0x7D => lg!(self.a_abx(bus), adc), 0x79 => lg!(self.a_aby(bus), adc), 0x61 => lg!(self.a_izx(bus), adc), 0x71 => lg!(self.a_izy(bus), adc), 0x72 => lg!(self.a_izp(bus), adc),
            0xE9 => { let v = self.fetch(bus); self.sbc(v); }
            0xE5 => { let z = self.fetch(bus); let v = self.rd(bus, Self::zp(z)); self.sbc(v); }
            0xF5 => { let a = self.a_zpx(bus); let v = self.rd(bus, a); self.sbc(v); }
            0xED => { let a = self.fetch16(bus); let v = self.rd(bus, a); self.sbc(v); }
            0xFD => { let a = self.a_abx(bus); let v = self.rd(bus, a); self.sbc(v); }
            0xF9 => { let a = self.a_aby(bus); let v = self.rd(bus, a); self.sbc(v); }
            0xE1 => { let a = self.a_izx(bus); let v = self.rd(bus, a); self.sbc(v); }
            0xF1 => { let a = self.a_izy(bus); let v = self.rd(bus, a); self.sbc(v); }
            0xF2 => { let a = self.a_izp(bus); let v = self.rd(bus, a); self.sbc(v); }
            0xC9 => { let v = self.fetch(bus); self.cmp(self.a, v); }
            0xC5 => { let z = self.fetch(bus); let v = self.rd(bus, Self::zp(z)); self.cmp(self.a, v); }
            0xD5 => { let a = self.a_zpx(bus); let v = self.rd(bus, a); self.cmp(self.a, v); }
            0xCD => { let a = self.fetch16(bus); let v = self.rd(bus, a); self.cmp(self.a, v); }
            0xDD => { let a = self.a_abx(bus); let v = self.rd(bus, a); self.cmp(self.a, v); }
            0xD9 => { let a = self.a_aby(bus); let v = self.rd(bus, a); self.cmp(self.a, v); }
            0xC1 => { let a = self.a_izx(bus); let v = self.rd(bus, a); self.cmp(self.a, v); }
            0xD1 => { let a = self.a_izy(bus); let v = self.rd(bus, a); self.cmp(self.a, v); }
            0xD2 => { let a = self.a_izp(bus); let v = self.rd(bus, a); self.cmp(self.a, v); }
            0xE0 => { let v = self.fetch(bus); self.cmp(self.x, v); }
            0xE4 => { let z = self.fetch(bus); let v = self.rd(bus, Self::zp(z)); self.cmp(self.x, v); }
            0xEC => { let a = self.fetch16(bus); let v = self.rd(bus, a); self.cmp(self.x, v); }
            0xC0 => { let v = self.fetch(bus); self.cmp(self.y, v); }
            0xC4 => { let z = self.fetch(bus); let v = self.rd(bus, Self::zp(z)); self.cmp(self.y, v); }
            0xCC => { let a = self.fetch16(bus); let v = self.rd(bus, a); self.cmp(self.y, v); }
            0x24 => { let z = self.fetch(bus); let v = self.rd(bus, Self::zp(z)); self.bit(v); }
            0x2C => { let a = self.fetch16(bus); let v = self.rd(bus, a); self.bit(v); }
            0x34 => { let a = self.a_zpx(bus); let v = self.rd(bus, a); self.bit(v); }
            0x3C => { let a = self.a_abx(bus); let v = self.rd(bus, a); self.bit(v); }
            0x89 => { let v = self.fetch(bus); self.p = (self.p & !Z) | if self.a & v == 0 { Z } else { 0 }; }
            // ---- shifts, increments
            0x0A => self.a = self.asl(self.a), 0x06 => rmw!({ let z = self.fetch(bus); Self::zp(z) }, asl), 0x16 => rmw!(self.a_zpx(bus), asl), 0x0E => rmw!(self.fetch16(bus), asl), 0x1E => rmw!(self.a_abx(bus), asl),
            0x4A => self.a = self.lsr(self.a), 0x46 => rmw!({ let z = self.fetch(bus); Self::zp(z) }, lsr), 0x56 => rmw!(self.a_zpx(bus), lsr), 0x4E => rmw!(self.fetch16(bus), lsr), 0x5E => rmw!(self.a_abx(bus), lsr),
            0x2A => self.a = self.rol(self.a), 0x26 => rmw!({ let z = self.fetch(bus); Self::zp(z) }, rol), 0x36 => rmw!(self.a_zpx(bus), rol), 0x2E => rmw!(self.fetch16(bus), rol), 0x3E => rmw!(self.a_abx(bus), rol),
            0x6A => self.a = self.ror(self.a), 0x66 => rmw!({ let z = self.fetch(bus); Self::zp(z) }, ror), 0x76 => rmw!(self.a_zpx(bus), ror), 0x6E => rmw!(self.fetch16(bus), ror), 0x7E => rmw!(self.a_abx(bus), ror),
            0x1A => self.a = self.nz(self.a.wrapping_add(1)), 0xE6 => rmw!({ let z = self.fetch(bus); Self::zp(z) }, inc), 0xF6 => rmw!(self.a_zpx(bus), inc), 0xEE => rmw!(self.fetch16(bus), inc), 0xFE => rmw!(self.a_abx(bus), inc),
            0x3A => self.a = self.nz(self.a.wrapping_sub(1)), 0xC6 => rmw!({ let z = self.fetch(bus); Self::zp(z) }, dec), 0xD6 => rmw!(self.a_zpx(bus), dec), 0xCE => rmw!(self.fetch16(bus), dec), 0xDE => rmw!(self.a_abx(bus), dec),
            0xE8 => self.x = self.nz(self.x.wrapping_add(1)), 0xC8 => self.y = self.nz(self.y.wrapping_add(1)),
            0xCA => self.x = self.nz(self.x.wrapping_sub(1)), 0x88 => self.y = self.nz(self.y.wrapping_sub(1)),
            0x04 => rmw!({ let z = self.fetch(bus); Self::zp(z) }, tsb), 0x0C => rmw!(self.fetch16(bus), tsb),
            0x14 => rmw!({ let z = self.fetch(bus); Self::zp(z) }, trb), 0x1C => rmw!(self.fetch16(bus), trb),
            // ---- bit instructions on zero page
            0x07 | 0x17 | 0x27 | 0x37 | 0x47 | 0x57 | 0x67 | 0x77 => { let z = self.fetch(bus); let a = Self::zp(z); let v = self.rd(bus, a) & !(1 << (op >> 4)); self.wr(bus, a, v); }
            0x87 | 0x97 | 0xA7 | 0xB7 | 0xC7 | 0xD7 | 0xE7 | 0xF7 => { let z = self.fetch(bus); let a = Self::zp(z); let v = self.rd(bus, a) | 1 << ((op >> 4) & 7); self.wr(bus, a, v); }
            0x0F | 0x1F | 0x2F | 0x3F | 0x4F | 0x5F | 0x6F | 0x7F => { let z = self.fetch(bus); let v = self.rd(bus, Self::zp(z)); c += self.branch(bus, v & 1 << (op >> 4) == 0); }
            0x8F | 0x9F | 0xAF | 0xBF | 0xCF | 0xDF | 0xEF | 0xFF => { let z = self.fetch(bus); let v = self.rd(bus, Self::zp(z)); c += self.branch(bus, v & 1 << ((op >> 4) & 7) != 0); }
            0x83 => { let i = self.fetch(bus); let z = self.fetch(bus); let v = self.rd(bus, Self::zp(z)); self.tst(i, v); }
            0x93 => { let i = self.fetch(bus); let a = self.fetch16(bus); let v = self.rd(bus, a); self.tst(i, v); }
            0xA3 => { let i = self.fetch(bus); let a = self.a_zpx(bus); let v = self.rd(bus, a); self.tst(i, v); }
            0xB3 => { let i = self.fetch(bus); let a = self.a_abx(bus); let v = self.rd(bus, a); self.tst(i, v); }
            // ---- flags
            0x18 => self.p &= !C, 0x38 => self.p |= C, 0x58 => self.p &= !I, 0x78 => self.p |= I,
            0xB8 => self.p &= !V, 0xD8 => self.p &= !D, 0xF8 => self.p |= D,
            0xF4 => self.p |= T,
            0x54 => self.fast = false,
            0xD4 => self.fast = true,
            // ---- jumps and branches
            0x4C => self.pc = self.fetch16(bus),
            0x6C => { let a = self.fetch16(bus); self.pc = self.rd16(bus, a); }
            0x7C => { let a = self.fetch16(bus).wrapping_add(self.x as u16); self.pc = self.rd16(bus, a); }
            0x20 => { let a = self.fetch16(bus); let r = self.pc.wrapping_sub(1); self.push(bus, (r >> 8) as u8); self.push(bus, r as u8); self.pc = a; }
            0x44 => { let off = self.fetch(bus) as i8; let r = self.pc.wrapping_sub(1); self.push(bus, (r >> 8) as u8); self.push(bus, r as u8); self.pc = self.pc.wrapping_add(off as i16 as u16); }
            0x60 => { let lo = self.pop(bus) as u16; let hi = self.pop(bus) as u16; self.pc = (hi << 8 | lo).wrapping_add(1); }
            0x40 => { self.p = self.pop(bus) | B; let lo = self.pop(bus) as u16; let hi = self.pop(bus) as u16; self.pc = hi << 8 | lo; }
            0x00 => { self.pc = self.pc.wrapping_add(1); self.push(bus, (self.pc >> 8) as u8); self.push(bus, self.pc as u8); self.push(bus, self.p | B); self.p = (self.p | I) & !(D | T); self.pc = self.rd16(bus, VEC_IRQ2); }
            0x80 => { c += self.branch(bus, true) - 2; }
            0x10 => c += self.branch(bus, self.p & N == 0), 0x30 => c += self.branch(bus, self.p & N != 0),
            0x50 => c += self.branch(bus, self.p & V == 0), 0x70 => c += self.branch(bus, self.p & V != 0),
            0x90 => c += self.branch(bus, self.p & C == 0), 0xB0 => c += self.branch(bus, self.p & C != 0),
            0xD0 => c += self.branch(bus, self.p & Z == 0), 0xF0 => c += self.branch(bus, self.p & Z != 0),
            // ---- the PC Engine's own
            0x03 => { let v = self.fetch(bus); bus.write(VDC_PORT, v); }
            0x13 => { let v = self.fetch(bus); bus.write(VDC_PORT + 2, v); }
            0x23 => { let v = self.fetch(bus); bus.write(VDC_PORT + 3, v); }
            0x53 => { let m = self.fetch(bus); for i in 0..8 { if m & 1 << i != 0 { self.mpr[i] = self.a; } } }
            0x43 => { let m = self.fetch(bus); for i in 0..8 { if m & 1 << i != 0 { self.a = self.mpr[i]; } } }
            0x73 | 0xC3 | 0xD3 | 0xE3 | 0xF3 => c += self.block(bus, op),
            0xEA => {}
            _ => {}   // the unused opcodes do nothing (2 cycles)
        }
        self.cycles(c)
    }
    fn inc(&mut self, v: u8) -> u8 { self.nz(v.wrapping_add(1)) }
    fn dec(&mut self, v: u8) -> u8 { self.nz(v.wrapping_sub(1)) }
    fn tsb(&mut self, v: u8) -> u8 { self.p = (self.p & !Z) | if self.a & v == 0 { Z } else { 0 }; v | self.a }
    fn trb(&mut self, v: u8) -> u8 { self.p = (self.p & !Z) | if self.a & v == 0 { Z } else { 0 }; v & !self.a }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;

    /// 8 KB of RAM at bank 0xF8, 8 KB of program at bank 0 (mapped at $E000 by MPR7 = 0), a
    /// record of writes to the VDC ports.
    struct Mem { ram: Vec<u8>, rom: Vec<u8>, vdc: Vec<(u32, u8)> }
    impl Bus for Mem {
        fn read(&mut self, a: u32) -> u8 {
            match a >> 13 { 0 => self.rom[(a & 0x1FFF) as usize], 0xF8 => self.ram[(a & 0x1FFF) as usize], _ => 0xFF }
        }
        fn write(&mut self, a: u32, v: u8) {
            match a >> 13 { 0xF8 => self.ram[(a & 0x1FFF) as usize] = v, 0xFF => self.vdc.push((a & 0x1FFF, v)), _ => {} }
        }
    }
    fn run(code: &[u8], steps: usize) -> (Cpu, Mem) {
        let mut rom = vec![0u8; 0x2000];
        rom[..code.len()].copy_from_slice(code);
        rom[0x1FFE] = 0x00; rom[0x1FFF] = 0xE0;   // reset to $E000
        let mut m = Mem { ram: vec![0; 0x2000], rom, vdc: Vec::new() };
        let mut cpu = Cpu::new();
        cpu.reset(&mut m);
        for _ in 0..steps { cpu.step(&mut m); }
        (cpu, m)
    }

    #[test]
    fn arithmetic_and_flags() {
        // CSH ; LDA #$50 ; CLC ; ADC #$50 (V set, N set) ; SEC ; SBC #$01 ; SED ; CLC ; LDA #$19 ; ADC #$01 (= $20)
        let (cpu, _) = run(&[0xD4, 0xA9, 0x50, 0x18, 0x69, 0x50], 5);
        assert_eq!(cpu.a, 0xA0); assert!(cpu.p & V != 0 && cpu.p & N != 0 && cpu.p & C == 0);
        let (cpu, _) = run(&[0xF8, 0x18, 0xA9, 0x19, 0x69, 0x01], 4);
        assert_eq!(cpu.a, 0x20, "decimal add");
        let (cpu, _) = run(&[0xF8, 0x38, 0xA9, 0x20, 0xE9, 0x01], 4);
        assert_eq!(cpu.a, 0x19, "decimal subtract"); assert!(cpu.p & C != 0);
        let (cpu, _) = run(&[0xA9, 0x03, 0xC9, 0x05], 2);
        assert!(cpu.p & C == 0 && cpu.p & N != 0 && cpu.p & Z == 0);
    }

    #[test]
    fn memory_and_t_flag() {
        // LDA #$0F ; STA $2010 ; LDX #$10 ; SET ; ORA #$F0  -> zp[$10] = $FF, A unchanged
        let (cpu, m) = run(&[0xA9, 0x0F, 0x8D, 0x10, 0x20, 0xA2, 0x10, 0xF4, 0x09, 0xF0], 5);
        assert_eq!(m.ram[0x10], 0xFF); assert_eq!(cpu.a, 0x0F); assert!(cpu.p & T == 0);
        // STZ $2020 ; SMB3 $20 ; RMB3 $20 ; SMB7 $20 ; TSB $20 with A = $01 ; TRB $20 with A = $80
        let (_, m) = run(&[0x9C, 0x20, 0x20, 0x87, 0x20, 0x37, 0x20, 0xF7, 0x20, 0xA9, 0x01, 0x04, 0x20, 0xA9, 0x80, 0x14, 0x20], 8);
        assert_eq!(m.ram[0x20], 0x01);
        // block: TII $E000 -> $2100, 4 bytes ; TAI $2100 -> $2200, 4 bytes (source alternates)
        let (_, m) = run(&[0x73, 0x00, 0xE0, 0x00, 0x21, 0x04, 0x00, 0xF3, 0x00, 0x21, 0x00, 0x22, 0x04, 0x00], 2);
        assert_eq!(&m.ram[0x100..0x104], &[0x73, 0x00, 0xE0, 0x00]);
        assert_eq!(&m.ram[0x200..0x204], &[0x73, 0x00, 0x73, 0x00]);
    }

    #[test]
    fn jumps_stack_and_mapping() {
        // JSR $E006 ; BRA * ; (3 bytes of filler) ; at $E006: LDA #$F8 ; TAM #$02 ; TMA #$02 ; RTS
        let (cpu, _) = run(&[0x20, 0x06, 0xE0, 0x80, 0xFE, 0xEA, 0xA9, 0xF8, 0x53, 0x02, 0x43, 0x02, 0x60], 5);
        assert_eq!(cpu.pc, 0xE003); assert_eq!(cpu.mpr[1], 0xF8); assert_eq!(cpu.a, 0xF8); assert_eq!(cpu.s, 0xFD);
        // BBR0 forward over a failing instruction; BBS7 taken
        let (cpu, _) = run(&[0x9C, 0x30, 0x20, 0x0F, 0x30, 0x01, 0xEA, 0xA9, 0x80, 0x85, 0x30, 0xFF, 0x30, 0x02, 0xEA, 0xEA, 0xA2, 0x07], 6);
        assert_eq!(cpu.x, 0x07); assert_eq!(cpu.a, 0x80);
        // ST0 / ST1 / ST2
        let (_, m) = run(&[0x03, 0x05, 0x13, 0x34, 0x23, 0x12], 3);
        assert_eq!(m.vdc, vec![(0, 5), (2, 0x34), (3, 0x12)]);
        // CSL cycles are four times CSH cycles
        let mut rom = vec![0u8; 0x2000]; rom[0] = 0xEA; rom[0x1FFF] = 0xE0;
        let mut m = Mem { ram: vec![0; 0x2000], rom, vdc: Vec::new() };
        let mut cpu = Cpu::new(); cpu.reset(&mut m);
        assert_eq!(cpu.step(&mut m), 8);
        cpu.fast = true; cpu.pc = 0xE000;
        assert_eq!(cpu.step(&mut m), 2);
    }

    #[test]
    fn interrupts() {
        let mut rom = vec![0u8; 0x2000];
        rom[0] = 0x58; rom[1] = 0xEA;                       // CLI ; NOP
        rom[0x100] = 0x1A; rom[0x101] = 0x40;               // handler at $E100: INC A ; RTI
        rom[0x1FF8] = 0x00; rom[0x1FF9] = 0xE1;             // IRQ1 vector
        rom[0x1FFE] = 0x00; rom[0x1FFF] = 0xE0;
        let mut m = Mem { ram: vec![0; 0x2000], rom, vdc: Vec::new() };
        let mut cpu = Cpu::new(); cpu.reset(&mut m);
        assert_eq!(cpu.interrupt(&mut m, VEC_IRQ1), 0, "I set: refused");
        cpu.step(&mut m);
        assert!(cpu.interrupt(&mut m, VEC_IRQ1) > 0);
        assert_eq!(cpu.pc, 0xE100); assert!(cpu.p & I != 0);
        cpu.step(&mut m); cpu.step(&mut m);
        assert_eq!(cpu.a, 1); assert_eq!(cpu.pc, 0xE001); assert!(cpu.p & I == 0);
    }
}
