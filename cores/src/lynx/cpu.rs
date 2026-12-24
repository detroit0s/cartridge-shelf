//! The 65C02 inside the Lynx's Mikey (a 65SC02 at 4 MHz): the NMOS 6502 set with the CMOS
//! additions (BRA, PHX / PHY / PLX / PLY, STZ, TRB / TSB, INC / DEC A, the (zp) indirect mode,
//! JMP (abs,X), BIT with an immediate and indexed, the Rockwell bit instructions), the fixed JMP
//! (ind) and decimal flags, the decimal flag cleared on interrupts, and the 65C02 cycle counts.

pub trait Bus {
    fn read(&mut self, a: u16) -> u8;
    fn write(&mut self, a: u16, v: u8);
}

const N: u8 = 0x80; const V: u8 = 0x40; const B: u8 = 0x10; const D: u8 = 0x08; const I: u8 = 0x04; const Z: u8 = 0x02; const C: u8 = 0x01;

crate::snap_struct!(Cpu { a, x, y, s, pc, p, waiting });
#[derive(Clone)]
pub struct Cpu { pub a: u8, pub x: u8, pub y: u8, pub s: u8, pub pc: u16, pub p: u8, pub waiting: bool }
impl Default for Cpu { fn default() -> Cpu { Cpu::new() } }

const CYCLES: [u8; 256] = [
    7, 6, 2, 1, 5, 3, 5, 5, 3, 2, 2, 1, 6, 4, 6, 5, 2, 5, 5, 1, 5, 4, 6, 5, 2, 4, 2, 1, 6, 4, 7, 5,
    6, 6, 2, 1, 3, 3, 5, 5, 4, 2, 2, 1, 4, 4, 6, 5, 2, 5, 5, 1, 4, 4, 6, 5, 2, 4, 2, 1, 4, 4, 7, 5,
    6, 6, 2, 1, 3, 3, 5, 5, 3, 2, 2, 1, 3, 4, 6, 5, 2, 5, 5, 1, 4, 4, 6, 5, 2, 4, 3, 1, 8, 4, 7, 5,
    6, 6, 2, 1, 3, 3, 5, 5, 4, 2, 2, 1, 6, 4, 6, 5, 2, 5, 5, 1, 4, 4, 6, 5, 2, 4, 4, 1, 6, 4, 7, 5,
    3, 6, 2, 1, 3, 3, 3, 5, 2, 2, 2, 1, 4, 4, 4, 5, 2, 6, 5, 1, 4, 4, 4, 5, 2, 5, 2, 1, 4, 5, 5, 5,
    2, 6, 2, 1, 3, 3, 3, 5, 2, 2, 2, 1, 4, 4, 4, 5, 2, 5, 5, 1, 4, 4, 4, 5, 2, 4, 2, 1, 4, 4, 4, 5,
    2, 6, 2, 1, 3, 3, 5, 5, 2, 2, 2, 1, 4, 4, 6, 5, 2, 5, 5, 1, 4, 4, 6, 5, 2, 4, 3, 3, 4, 4, 7, 5,
    2, 6, 2, 1, 3, 3, 5, 5, 2, 2, 2, 1, 4, 4, 6, 5, 2, 5, 5, 1, 4, 4, 6, 5, 2, 4, 4, 1, 4, 4, 7, 5,
];

impl Cpu {
    pub fn new() -> Cpu { Cpu { a: 0, x: 0, y: 0, s: 0xFF, pc: 0, p: 0x24, waiting: false } }
    #[inline(always)] fn nz(&mut self, v: u8) -> u8 { self.p = (self.p & !(N | Z)) | (v & N) | if v == 0 { Z } else { 0 }; v }
    #[inline(always)] fn flag(&self, f: u8) -> bool { self.p & f != 0 }
    fn push<M: Bus>(&mut self, bus: &mut M, v: u8) { bus.write(0x100 | self.s as u16, v); self.s = self.s.wrapping_sub(1); }
    fn pop<M: Bus>(&mut self, bus: &mut M) -> u8 { self.s = self.s.wrapping_add(1); bus.read(0x100 | self.s as u16) }
    fn fetch<M: Bus>(&mut self, bus: &mut M) -> u8 { let v = bus.read(self.pc); self.pc = self.pc.wrapping_add(1); v }
    fn fetch16<M: Bus>(&mut self, bus: &mut M) -> u16 { let lo = self.fetch(bus) as u16; lo | (self.fetch(bus) as u16) << 8 }
    fn rd16<M: Bus>(&self, bus: &mut M, a: u16) -> u16 { bus.read(a) as u16 | (bus.read(a.wrapping_add(1)) as u16) << 8 }
    fn zp16<M: Bus>(&self, bus: &mut M, z: u8) -> u16 { bus.read(z as u16) as u16 | (bus.read(z.wrapping_add(1) as u16) as u16) << 8 }

    /// An IRQ, if enabled: 7 cycles (0 if masked).
    pub fn irq<M: Bus>(&mut self, bus: &mut M) -> u32 {
        self.waiting = false;
        if self.flag(I) { return 0; }
        self.push(bus, (self.pc >> 8) as u8); self.push(bus, self.pc as u8); self.push(bus, (self.p & !B) | 0x20);
        self.p = (self.p | I) & !D;
        self.pc = self.rd16(bus, 0xFFFE);
        7
    }
    pub fn reset<M: Bus>(&mut self, bus: &mut M) { self.s = 0xFF; self.p = 0x24; self.pc = self.rd16(bus, 0xFFFC); self.waiting = false; }

    fn adc(&mut self, v: u8) {
        let a = self.a; let c = (self.p & C) as u16;
        if self.flag(D) {
            let mut lo = (a & 0xF) as u16 + (v & 0xF) as u16 + c;
            let mut hi = (a >> 4) as u16 + (v >> 4) as u16;
            if lo > 9 { lo += 6; hi += 1; }
            let r8 = ((hi & 0xF) << 4 | (lo & 0xF)) as u8;
            self.p = (self.p & !(C | V)) | if !(a ^ v) & (a ^ r8) & 0x80 != 0 { V } else { 0 };
            if hi > 9 { hi += 6; self.p |= C; }
            self.a = self.nz(((hi & 0xF) << 4 | (lo & 0xF)) as u8);
        } else {
            let r = a as u16 + v as u16 + c;
            self.p = (self.p & !(C | V)) | if r > 0xFF { C } else { 0 } | if !(a ^ v) & (a ^ r as u8) & 0x80 != 0 { V } else { 0 };
            self.a = self.nz(r as u8);
        }
    }
    fn sbc(&mut self, v: u8) {
        let a = self.a; let c = (self.p & C) as i16;
        let bin = a as i16 - v as i16 - (1 - c);
        if self.flag(D) {
            let mut lo = (a & 0xF) as i16 - (v & 0xF) as i16 - (1 - c);
            let mut hi = (a >> 4) as i16 - (v >> 4) as i16;
            if lo < 0 { lo -= 6; hi -= 1; }
            if hi < 0 { hi -= 6; }
            self.p = (self.p & !(C | V)) | if bin >= 0 { C } else { 0 } | if (a ^ v) & (a ^ bin as u8) & 0x80 != 0 { V } else { 0 };
            self.a = self.nz((((hi & 0xF) << 4) | (lo & 0xF)) as u8);
        } else {
            self.p = (self.p & !(C | V)) | if bin >= 0 { C } else { 0 } | if (a ^ v) & (a ^ bin as u8) & 0x80 != 0 { V } else { 0 };
            self.a = self.nz(bin as u8);
        }
    }
    fn cmp(&mut self, r: u8, v: u8) { self.p = (self.p & !C) | if r >= v { C } else { 0 }; self.nz(r.wrapping_sub(v)); }
    fn asl(&mut self, v: u8) -> u8 { self.p = (self.p & !C) | (v >> 7); self.nz(v << 1) }
    fn lsr(&mut self, v: u8) -> u8 { self.p = (self.p & !C) | (v & 1); self.nz(v >> 1) }
    fn rol(&mut self, v: u8) -> u8 { let c = self.p & C; self.p = (self.p & !C) | (v >> 7); self.nz(v << 1 | c) }
    fn ror(&mut self, v: u8) -> u8 { let c = self.p & C; self.p = (self.p & !C) | (v & 1); self.nz(v >> 1 | c << 7) }
    fn inc(&mut self, v: u8) -> u8 { self.nz(v.wrapping_add(1)) }
    fn dec(&mut self, v: u8) -> u8 { self.nz(v.wrapping_sub(1)) }
    fn tsb(&mut self, v: u8) -> u8 { self.p = (self.p & !Z) | if self.a & v == 0 { Z } else { 0 }; v | self.a }
    fn trb(&mut self, v: u8) -> u8 { self.p = (self.p & !Z) | if self.a & v == 0 { Z } else { 0 }; v & !self.a }
    fn bit(&mut self, v: u8) { self.p = (self.p & !(N | V | Z)) | (v & (N | V)) | if self.a & v == 0 { Z } else { 0 }; }
    fn branch<M: Bus>(&mut self, bus: &mut M, take: bool) -> u32 {
        let off = self.fetch(bus) as i8;
        if take { let t = self.pc.wrapping_add(off as i16 as u16); let extra = if t & 0xFF00 != self.pc & 0xFF00 { 2 } else { 1 }; self.pc = t; extra } else { 0 }
    }

    /// One instruction; the cycles it took.
    pub fn step<M: Bus>(&mut self, bus: &mut M) -> u32 {
        if self.waiting { return 1; }
        let op = self.fetch(bus);
        let mut cycles = CYCLES[op as usize] as u32;
        let cross = |a: u16, b: u16| if a & 0xFF00 != b & 0xFF00 { 1 } else { 0 };
        macro_rules! zp { () => { self.fetch(bus) as u16 } }
        macro_rules! zpx { () => { self.fetch(bus).wrapping_add(self.x) as u16 } }
        macro_rules! zpy { () => { self.fetch(bus).wrapping_add(self.y) as u16 } }
        macro_rules! abs { () => { self.fetch16(bus) } }
        macro_rules! abx { () => {{ let b = self.fetch16(bus); let a = b.wrapping_add(self.x as u16); cycles += cross(a, b); a }} }
        macro_rules! abx_w { () => {{ let b = self.fetch16(bus); b.wrapping_add(self.x as u16) }} }
        macro_rules! aby { () => {{ let b = self.fetch16(bus); let a = b.wrapping_add(self.y as u16); cycles += cross(a, b); a }} }
        macro_rules! aby_w { () => {{ let b = self.fetch16(bus); b.wrapping_add(self.y as u16) }} }
        macro_rules! izx { () => {{ let z = self.fetch(bus).wrapping_add(self.x); self.zp16(bus, z) }} }
        macro_rules! izy { () => {{ let z = self.fetch(bus); let b = self.zp16(bus, z); let a = b.wrapping_add(self.y as u16); cycles += cross(a, b); a }} }
        macro_rules! izy_w { () => {{ let z = self.fetch(bus); self.zp16(bus, z).wrapping_add(self.y as u16) }} }
        macro_rules! izp { () => {{ let z = self.fetch(bus); self.zp16(bus, z) }} }
        macro_rules! ld { ($r:ident, $a:expr) => {{ let a = $a; let v = bus.read(a); self.$r = self.nz(v); }} }
        macro_rules! st { ($v:expr, $a:expr) => {{ let a = $a; let v = $v; bus.write(a, v); }} }
        macro_rules! rmw { ($f:ident, $a:expr) => {{ let a = $a; let v = bus.read(a); let r = self.$f(v); bus.write(a, r); }} }
        macro_rules! alu { ($f:ident, $a:expr) => {{ let a = $a; let v = bus.read(a); self.$f(v); }} }
        macro_rules! lg { ($op:tt, $a:expr) => {{ let a = $a; let v = bus.read(a); self.a = self.nz(self.a $op v); }} }
        match op {
            0xA9 => { let v = self.fetch(bus); self.a = self.nz(v); } 0xA5 => ld!(a, zp!()), 0xB5 => ld!(a, zpx!()), 0xAD => ld!(a, abs!()), 0xBD => ld!(a, abx!()), 0xB9 => ld!(a, aby!()), 0xA1 => ld!(a, izx!()), 0xB1 => ld!(a, izy!()), 0xB2 => ld!(a, izp!()),
            0xA2 => { let v = self.fetch(bus); self.x = self.nz(v); } 0xA6 => ld!(x, zp!()), 0xB6 => ld!(x, zpy!()), 0xAE => ld!(x, abs!()), 0xBE => ld!(x, aby!()),
            0xA0 => { let v = self.fetch(bus); self.y = self.nz(v); } 0xA4 => ld!(y, zp!()), 0xB4 => ld!(y, zpx!()), 0xAC => ld!(y, abs!()), 0xBC => ld!(y, abx!()),
            0x85 => st!(self.a, zp!()), 0x95 => st!(self.a, zpx!()), 0x8D => st!(self.a, abs!()), 0x9D => st!(self.a, abx_w!()), 0x99 => st!(self.a, aby_w!()), 0x81 => st!(self.a, izx!()), 0x91 => st!(self.a, izy_w!()), 0x92 => st!(self.a, izp!()),
            0x86 => st!(self.x, zp!()), 0x96 => st!(self.x, zpy!()), 0x8E => st!(self.x, abs!()),
            0x84 => st!(self.y, zp!()), 0x94 => st!(self.y, zpx!()), 0x8C => st!(self.y, abs!()),
            0x64 => st!(0, zp!()), 0x74 => st!(0, zpx!()), 0x9C => st!(0, abs!()), 0x9E => st!(0, abx_w!()),
            0xAA => self.x = self.nz(self.a), 0xA8 => self.y = self.nz(self.a), 0x8A => self.a = self.nz(self.x), 0x98 => self.a = self.nz(self.y), 0xBA => self.x = self.nz(self.s), 0x9A => self.s = self.x,
            0x48 => self.push(bus, self.a), 0x08 => self.push(bus, self.p | B | 0x20), 0xDA => self.push(bus, self.x), 0x5A => self.push(bus, self.y),
            0x68 => { let v = self.pop(bus); self.a = self.nz(v); } 0x28 => { self.p = (self.pop(bus) & !B) | 0x20; } 0xFA => { let v = self.pop(bus); self.x = self.nz(v); } 0x7A => { let v = self.pop(bus); self.y = self.nz(v); }
            0x69 => { let v = self.fetch(bus); self.adc(v); } 0x65 => alu!(adc, zp!()), 0x75 => alu!(adc, zpx!()), 0x6D => alu!(adc, abs!()), 0x7D => alu!(adc, abx!()), 0x79 => alu!(adc, aby!()), 0x61 => alu!(adc, izx!()), 0x71 => alu!(adc, izy!()), 0x72 => alu!(adc, izp!()),
            0xE9 => { let v = self.fetch(bus); self.sbc(v); } 0xE5 => alu!(sbc, zp!()), 0xF5 => alu!(sbc, zpx!()), 0xED => alu!(sbc, abs!()), 0xFD => alu!(sbc, abx!()), 0xF9 => alu!(sbc, aby!()), 0xE1 => alu!(sbc, izx!()), 0xF1 => alu!(sbc, izy!()), 0xF2 => alu!(sbc, izp!()),
            0x29 => { let v = self.fetch(bus); self.a = self.nz(self.a & v); } 0x25 => lg!(&, zp!()), 0x35 => lg!(&, zpx!()), 0x2D => lg!(&, abs!()), 0x3D => lg!(&, abx!()), 0x39 => lg!(&, aby!()), 0x21 => lg!(&, izx!()), 0x31 => lg!(&, izy!()), 0x32 => lg!(&, izp!()),
            0x09 => { let v = self.fetch(bus); self.a = self.nz(self.a | v); } 0x05 => lg!(|, zp!()), 0x15 => lg!(|, zpx!()), 0x0D => lg!(|, abs!()), 0x1D => lg!(|, abx!()), 0x19 => lg!(|, aby!()), 0x01 => lg!(|, izx!()), 0x11 => lg!(|, izy!()), 0x12 => lg!(|, izp!()),
            0x49 => { let v = self.fetch(bus); self.a = self.nz(self.a ^ v); } 0x45 => lg!(^, zp!()), 0x55 => lg!(^, zpx!()), 0x4D => lg!(^, abs!()), 0x5D => lg!(^, abx!()), 0x59 => lg!(^, aby!()), 0x41 => lg!(^, izx!()), 0x51 => lg!(^, izy!()), 0x52 => lg!(^, izp!()),
            0xC9 => { let v = self.fetch(bus); self.cmp(self.a, v); } 0xC5 => { let a = zp!(); let v = bus.read(a); self.cmp(self.a, v); } 0xD5 => { let a = zpx!(); let v = bus.read(a); self.cmp(self.a, v); } 0xCD => { let a = abs!(); let v = bus.read(a); self.cmp(self.a, v); }
            0xDD => { let a = abx!(); let v = bus.read(a); self.cmp(self.a, v); } 0xD9 => { let a = aby!(); let v = bus.read(a); self.cmp(self.a, v); } 0xC1 => { let a = izx!(); let v = bus.read(a); self.cmp(self.a, v); } 0xD1 => { let a = izy!(); let v = bus.read(a); self.cmp(self.a, v); } 0xD2 => { let a = izp!(); let v = bus.read(a); self.cmp(self.a, v); }
            0xE0 => { let v = self.fetch(bus); self.cmp(self.x, v); } 0xE4 => { let a = zp!(); let v = bus.read(a); self.cmp(self.x, v); } 0xEC => { let a = abs!(); let v = bus.read(a); self.cmp(self.x, v); }
            0xC0 => { let v = self.fetch(bus); self.cmp(self.y, v); } 0xC4 => { let a = zp!(); let v = bus.read(a); self.cmp(self.y, v); } 0xCC => { let a = abs!(); let v = bus.read(a); self.cmp(self.y, v); }
            0x24 => { let a = zp!(); let v = bus.read(a); self.bit(v); } 0x2C => { let a = abs!(); let v = bus.read(a); self.bit(v); } 0x34 => { let a = zpx!(); let v = bus.read(a); self.bit(v); } 0x3C => { let a = abx!(); let v = bus.read(a); self.bit(v); }
            0x89 => { let v = self.fetch(bus); self.p = (self.p & !Z) | if self.a & v == 0 { Z } else { 0 }; }
            0x0A => self.a = self.asl(self.a), 0x06 => rmw!(asl, zp!()), 0x16 => rmw!(asl, zpx!()), 0x0E => rmw!(asl, abs!()), 0x1E => rmw!(asl, abx!()),
            0x4A => self.a = self.lsr(self.a), 0x46 => rmw!(lsr, zp!()), 0x56 => rmw!(lsr, zpx!()), 0x4E => rmw!(lsr, abs!()), 0x5E => rmw!(lsr, abx!()),
            0x2A => self.a = self.rol(self.a), 0x26 => rmw!(rol, zp!()), 0x36 => rmw!(rol, zpx!()), 0x2E => rmw!(rol, abs!()), 0x3E => rmw!(rol, abx!()),
            0x6A => self.a = self.ror(self.a), 0x66 => rmw!(ror, zp!()), 0x76 => rmw!(ror, zpx!()), 0x6E => rmw!(ror, abs!()), 0x7E => rmw!(ror, abx!()),
            0x1A => self.a = self.nz(self.a.wrapping_add(1)), 0xE6 => rmw!(inc, zp!()), 0xF6 => rmw!(inc, zpx!()), 0xEE => rmw!(inc, abs!()), 0xFE => rmw!(inc, abx_w!()),
            0x3A => self.a = self.nz(self.a.wrapping_sub(1)), 0xC6 => rmw!(dec, zp!()), 0xD6 => rmw!(dec, zpx!()), 0xCE => rmw!(dec, abs!()), 0xDE => rmw!(dec, abx_w!()),
            0xE8 => self.x = self.nz(self.x.wrapping_add(1)), 0xC8 => self.y = self.nz(self.y.wrapping_add(1)), 0xCA => self.x = self.nz(self.x.wrapping_sub(1)), 0x88 => self.y = self.nz(self.y.wrapping_sub(1)),
            0x04 => rmw!(tsb, zp!()), 0x0C => rmw!(tsb, abs!()), 0x14 => rmw!(trb, zp!()), 0x1C => rmw!(trb, abs!()),
            0x07 | 0x17 | 0x27 | 0x37 | 0x47 | 0x57 | 0x67 | 0x77 => { let a = zp!(); let v = bus.read(a) & !(1 << (op >> 4)); bus.write(a, v); }
            0x87 | 0x97 | 0xA7 | 0xB7 | 0xC7 | 0xD7 | 0xE7 | 0xF7 => { let a = zp!(); let v = bus.read(a) | 1 << ((op >> 4) & 7); bus.write(a, v); }
            0x0F | 0x1F | 0x2F | 0x3F | 0x4F | 0x5F | 0x6F | 0x7F => { let a = zp!(); let v = bus.read(a); cycles += self.branch(bus, v & 1 << (op >> 4) == 0); }
            0x8F | 0x9F | 0xAF | 0xBF | 0xCF | 0xDF | 0xEF | 0xFF => { let a = zp!(); let v = bus.read(a); cycles += self.branch(bus, v & 1 << ((op >> 4) & 7) != 0); }
            0x18 => self.p &= !C, 0x38 => self.p |= C, 0x58 => self.p &= !I, 0x78 => self.p |= I, 0xB8 => self.p &= !V, 0xD8 => self.p &= !D, 0xF8 => self.p |= D,
            0x4C => self.pc = abs!(),
            0x6C => { let a = abs!(); self.pc = self.rd16(bus, a); }
            0x7C => { let a = abs!().wrapping_add(self.x as u16); self.pc = self.rd16(bus, a); }
            0x20 => { let a = abs!(); let r = self.pc.wrapping_sub(1); self.push(bus, (r >> 8) as u8); self.push(bus, r as u8); self.pc = a; }
            0x60 => { let lo = self.pop(bus) as u16; let hi = self.pop(bus) as u16; self.pc = (hi << 8 | lo).wrapping_add(1); }
            0x40 => { self.p = (self.pop(bus) & !B) | 0x20; let lo = self.pop(bus) as u16; let hi = self.pop(bus) as u16; self.pc = hi << 8 | lo; }
            0x00 => { let r = self.pc.wrapping_add(1); self.push(bus, (r >> 8) as u8); self.push(bus, r as u8); self.push(bus, self.p | B | 0x20); self.p = (self.p | I) & !D; self.pc = self.rd16(bus, 0xFFFE); }
            0x80 => cycles += self.branch(bus, true),
            0x10 => cycles += self.branch(bus, !self.flag(N)), 0x30 => cycles += self.branch(bus, self.flag(N)), 0x50 => cycles += self.branch(bus, !self.flag(V)), 0x70 => cycles += self.branch(bus, self.flag(V)),
            0x90 => cycles += self.branch(bus, !self.flag(C)), 0xB0 => cycles += self.branch(bus, self.flag(C)), 0xD0 => cycles += self.branch(bus, !self.flag(Z)), 0xF0 => cycles += self.branch(bus, self.flag(Z)),
            0xCB => { self.waiting = true; cycles = 3; }   // WAI
            0xDB => { self.waiting = true; cycles = 3; }   // STP (treated as a wait)
            0xEA => {}
            // the 65C02's NOPs: 1-byte (x3, xB), 2-byte (x2 imm, 44, 54, D4, F4), 3-byte (5C, DC, FC)
            0x02 | 0x22 | 0x42 | 0x62 | 0x82 | 0xC2 | 0xE2 | 0x44 | 0x54 | 0xD4 | 0xF4 => { self.pc = self.pc.wrapping_add(1); }
            0x5C | 0xDC | 0xFC => { self.pc = self.pc.wrapping_add(2); }
            _ => {}
        }
        cycles
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;
    struct Mem(Vec<u8>);
    impl Bus for Mem { fn read(&mut self, a: u16) -> u8 { self.0[a as usize] } fn write(&mut self, a: u16, v: u8) { self.0[a as usize] = v; } }
    fn run(code: &[u8], steps: usize) -> (Cpu, Mem) {
        let mut m = Mem(vec![0; 0x10000]);
        m.0[0x200..0x200 + code.len()].copy_from_slice(code);
        let mut cpu = Cpu::new(); cpu.pc = 0x200;
        for _ in 0..steps { cpu.step(&mut m); }
        (cpu, m)
    }
    #[test]
    fn cmos_additions() {
        // LDA #$0F ; STA $10 ; LDA #$F0 ; TSB $10 (-> $FF, Z clear) ; TRB $10 (-> $0F) ; STZ $11 ; INC A ; DEC A ; PHX/PLY ; BRA
        let (cpu, m) = run(&[0xA9, 0x0F, 0x85, 0x10, 0xA9, 0xF0, 0x04, 0x10, 0x14, 0x10, 0x64, 0x11, 0x1A, 0x3A, 0xA2, 0x42, 0xDA, 0x7A, 0x80, 0x02, 0xEA, 0xEA, 0xA9, 0x07], 13);
        assert_eq!(m.0[0x10], 0x0F); assert_eq!(cpu.y, 0x42); assert_eq!(cpu.a, 0x07); assert_eq!(cpu.pc, 0x218);
        // (zp) indirect: $20 -> $0300 holding $5A ; LDA ($20) ; JMP ($0400,X) with X = 2 and $0402 -> $0210
        let mut m = Mem(vec![0; 0x10000]);
        m.0[0x200..0x209].copy_from_slice(&[0xB2, 0x20, 0xA2, 0x02, 0x7C, 0x00, 0x04, 0xEA, 0xEA]);
        m.0[0x20] = 0x00; m.0[0x21] = 0x03; m.0[0x300] = 0x5A; m.0[0x402] = 0x10; m.0[0x403] = 0x02;
        let mut cpu = Cpu::new(); cpu.pc = 0x200;
        for _ in 0..3 { cpu.step(&mut m); }
        assert_eq!(cpu.a, 0x5A); assert_eq!(cpu.pc, 0x210);
        // decimal: $19 + $01 = $20 ; IRQ clears D and jumps through $FFFE
        let (cpu, _) = run(&[0xF8, 0x18, 0xA9, 0x19, 0x69, 0x01], 4);
        assert_eq!(cpu.a, 0x20);
        let mut m = Mem(vec![0; 0x10000]);
        m.0[0xFFFE] = 0x00; m.0[0xFFFF] = 0x30;
        let mut cpu = Cpu::new(); cpu.pc = 0x200; cpu.p = D;
        assert_eq!(cpu.irq(&mut m), 7); assert_eq!(cpu.pc, 0x3000); assert!(cpu.p & D == 0 && cpu.p & I != 0);
    }
}
