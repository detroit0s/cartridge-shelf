//! The MOS 6507 of the Atari 2600: an NMOS 6502 with 13 address lines and no interrupts. Every
//! documented instruction with the 6502's exact cycle counts (page-crossing penalties included, the
//! RDY line for WSYNC), plus the undocumented ones games use (LAX, SAX, DCP, ISB, SLO, RLA, SRE,
//! RRA, ANC, ALR, ARR, the NOPs). The bus is told how many cycles an instruction will take before
//! it runs, so the TIA can be drawn up to the moment of the instruction's access.

pub trait Bus {
    fn read(&mut self, a: u16) -> u8;
    fn write(&mut self, a: u16, v: u8);
    /// The cycles the instruction about to run will take before its final access.
    fn elapse(&mut self, cycles: u32);
}

const N: u8 = 0x80; const V: u8 = 0x40; const B: u8 = 0x10; const D: u8 = 0x08; const I: u8 = 0x04; const Z: u8 = 0x02; const C: u8 = 0x01;

crate::snap_struct!(Cpu { a, x, y, s, pc, p });
#[derive(Clone)]
pub struct Cpu { pub a: u8, pub x: u8, pub y: u8, pub s: u8, pub pc: u16, pub p: u8 }
impl Default for Cpu { fn default() -> Cpu { Cpu::new() } }

/// Base cycles per opcode.
const CYCLES: [u8; 256] = [
    7, 6, 2, 8, 3, 3, 5, 5, 3, 2, 2, 2, 4, 4, 6, 6, 2, 5, 2, 8, 4, 4, 6, 6, 2, 4, 2, 7, 4, 4, 7, 7,
    6, 6, 2, 8, 3, 3, 5, 5, 4, 2, 2, 2, 4, 4, 6, 6, 2, 5, 2, 8, 4, 4, 6, 6, 2, 4, 2, 7, 4, 4, 7, 7,
    6, 6, 2, 8, 3, 3, 5, 5, 3, 2, 2, 2, 3, 4, 6, 6, 2, 5, 2, 8, 4, 4, 6, 6, 2, 4, 2, 7, 4, 4, 7, 7,
    6, 6, 2, 8, 3, 3, 5, 5, 4, 2, 2, 2, 5, 4, 6, 6, 2, 5, 2, 8, 4, 4, 6, 6, 2, 4, 2, 7, 4, 4, 7, 7,
    2, 6, 2, 6, 3, 3, 3, 3, 2, 2, 2, 2, 4, 4, 4, 4, 2, 6, 2, 6, 4, 4, 4, 4, 2, 5, 2, 5, 5, 5, 5, 5,
    2, 6, 2, 6, 3, 3, 3, 3, 2, 2, 2, 2, 4, 4, 4, 4, 2, 5, 2, 5, 4, 4, 4, 4, 2, 4, 2, 4, 4, 4, 4, 4,
    2, 6, 2, 8, 3, 3, 5, 5, 2, 2, 2, 2, 4, 4, 6, 6, 2, 5, 2, 8, 4, 4, 6, 6, 2, 4, 2, 7, 4, 4, 7, 7,
    2, 6, 2, 8, 3, 3, 5, 5, 2, 2, 2, 2, 4, 4, 6, 6, 2, 5, 2, 8, 4, 4, 6, 6, 2, 4, 2, 7, 4, 4, 7, 7,
];

impl Cpu {
    pub fn new() -> Cpu { Cpu { a: 0, x: 0, y: 0, s: 0xFD, pc: 0, p: 0x24 } }
    pub fn reset<M: Bus>(&mut self, bus: &mut M) { self.s = 0xFD; self.p = 0x24; self.pc = bus.read(0xFFFC) as u16 | (bus.read(0xFFFD) as u16) << 8; }
    /// A non-maskable interrupt (the 7800's display list interrupt): 7 cycles.
    pub fn nmi<M: Bus>(&mut self, bus: &mut M) -> u32 {
        self.push(bus, (self.pc >> 8) as u8); self.push(bus, self.pc as u8); self.push(bus, (self.p & !B) | 0x20);
        self.p |= I;
        self.pc = bus.read(0xFFFA) as u16 | (bus.read(0xFFFB) as u16) << 8;
        bus.elapse(7);
        7
    }

    #[inline(always)] fn nz(&mut self, v: u8) -> u8 { self.p = (self.p & !(N | Z)) | (v & N) | if v == 0 { Z } else { 0 }; v }
    #[inline(always)] fn flag(&self, f: u8) -> bool { self.p & f != 0 }
    fn push<M: Bus>(&mut self, bus: &mut M, v: u8) { bus.write(0x100 | self.s as u16, v); self.s = self.s.wrapping_sub(1); }
    fn pop<M: Bus>(&mut self, bus: &mut M) -> u8 { self.s = self.s.wrapping_add(1); bus.read(0x100 | self.s as u16) }
    fn fetch<M: Bus>(&mut self, bus: &mut M) -> u8 { let v = bus.read(self.pc); self.pc = self.pc.wrapping_add(1); v }
    fn fetch16<M: Bus>(&mut self, bus: &mut M) -> u16 { let lo = self.fetch(bus) as u16; lo | (self.fetch(bus) as u16) << 8 }

    fn adc(&mut self, v: u8) {
        let a = self.a; let c = (self.p & C) as u16;
        if self.flag(D) {
            let mut lo = (a & 0xF) as u16 + (v & 0xF) as u16 + c;
            if lo > 9 { lo += 6; }
            let mut hi = (a >> 4) as u16 + (v >> 4) as u16 + if lo > 0xF { 1 } else { 0 };
            let bin = a as u16 + v as u16 + c;
            self.p = (self.p & !(Z | V | N | C)) | if bin as u8 == 0 { Z } else { 0 };
            let r = ((hi << 4) | (lo & 0xF)) as u8;
            self.p |= r & N;
            self.p |= if !(a ^ v) & (a ^ r) & 0x80 != 0 { V } else { 0 };
            if hi > 9 { hi += 6; }
            if hi > 0xF { self.p |= C; }
            self.a = ((hi << 4) | (lo & 0xF)) as u8;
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
            self.nz(bin as u8);
            self.a = (((hi & 0xF) << 4) | (lo & 0xF)) as u8;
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

    /// One instruction; the cycles it took (the bus is told them before the final access).
    pub fn step<M: Bus>(&mut self, bus: &mut M) -> u32 {
        let op = bus.read(self.pc);
        self.pc = self.pc.wrapping_add(1);
        let mut cycles = CYCLES[op as usize] as u32;
        // operand address by addressing mode; `cross` adds the page-crossing cycle for reads
        let mode = op & 0x1F;
        macro_rules! page_cross { ($a:expr, $b:expr) => { if Self::read_cross(op) && ($a & 0xFF00) != ($b & 0xFF00) { cycles += 1; } } }
        let addr: u16 = match op {
            // immediate
            0x09 | 0x29 | 0x49 | 0x69 | 0xA0 | 0xA2 | 0xA9 | 0xC0 | 0xC9 | 0xE0 | 0xE9 | 0xEB | 0x0B | 0x2B | 0x4B | 0x6B | 0x80 | 0x82 | 0x89 | 0xC2 | 0xE2 => { let a = self.pc; self.pc = self.pc.wrapping_add(1); a }
            0x20 => self.fetch16(bus),
            _ => match mode {
                0x01 | 0x03 => { let z = self.fetch(bus).wrapping_add(self.x); bus.read(z as u16) as u16 | (bus.read(z.wrapping_add(1) as u16) as u16) << 8 }
                0x11 | 0x13 => { let z = self.fetch(bus); let b = bus.read(z as u16) as u16 | (bus.read(z.wrapping_add(1) as u16) as u16) << 8; let a = b.wrapping_add(self.y as u16); page_cross!(a, b); a }
                0x04 | 0x05 | 0x06 | 0x07 => self.fetch(bus) as u16,
                0x14 | 0x15 | 0x16 | 0x17 => { let z = self.fetch(bus); if matches!(op, 0x96 | 0xB6 | 0x97 | 0xB7) { z.wrapping_add(self.y) as u16 } else { z.wrapping_add(self.x) as u16 } }
                0x0C | 0x0D | 0x0E | 0x0F => self.fetch16(bus),
                0x19 | 0x1B => { let b = self.fetch16(bus); let a = b.wrapping_add(self.y as u16); page_cross!(a, b); a }
                0x1C | 0x1D | 0x1E | 0x1F => { let b = self.fetch16(bus); let a = if matches!(op, 0xBE | 0xBF) { b.wrapping_add(self.y as u16) } else { b.wrapping_add(self.x as u16) }; page_cross!(a, b); a }
                _ => 0,
            },
        };
        // the bus gets the cycles before the instruction's final access
        let pre = cycles - 1;
        bus.elapse(pre);
        macro_rules! rd { () => { bus.read(addr) } }
        macro_rules! rmw { ($f:ident) => {{ let v = bus.read(addr); let r = self.$f(v); bus.write(addr, r); }} }
        match op {
            0xA9 | 0xA5 | 0xB5 | 0xAD | 0xBD | 0xB9 | 0xA1 | 0xB1 => { let v = rd!(); self.a = self.nz(v); }
            0xA2 | 0xA6 | 0xB6 | 0xAE | 0xBE => { let v = rd!(); self.x = self.nz(v); }
            0xA0 | 0xA4 | 0xB4 | 0xAC | 0xBC => { let v = rd!(); self.y = self.nz(v); }
            0x85 | 0x95 | 0x8D | 0x9D | 0x99 | 0x81 | 0x91 => bus.write(addr, self.a),
            0x86 | 0x96 | 0x8E => bus.write(addr, self.x),
            0x84 | 0x94 | 0x8C => bus.write(addr, self.y),
            0xAA => self.x = self.nz(self.a), 0xA8 => self.y = self.nz(self.a), 0x8A => self.a = self.nz(self.x), 0x98 => self.a = self.nz(self.y),
            0xBA => self.x = self.nz(self.s), 0x9A => self.s = self.x,
            0x48 => self.push(bus, self.a), 0x08 => self.push(bus, self.p | B | 0x20),
            0x68 => { let v = self.pop(bus); self.a = self.nz(v); } 0x28 => { self.p = (self.pop(bus) & !B) | 0x20; }
            0x69 | 0x65 | 0x75 | 0x6D | 0x7D | 0x79 | 0x61 | 0x71 => { let v = rd!(); self.adc(v); }
            0xE9 | 0xEB | 0xE5 | 0xF5 | 0xED | 0xFD | 0xF9 | 0xE1 | 0xF1 => { let v = rd!(); self.sbc(v); }
            0x29 | 0x25 | 0x35 | 0x2D | 0x3D | 0x39 | 0x21 | 0x31 => { let v = rd!(); self.a = self.nz(self.a & v); }
            0x09 | 0x05 | 0x15 | 0x0D | 0x1D | 0x19 | 0x01 | 0x11 => { let v = rd!(); self.a = self.nz(self.a | v); }
            0x49 | 0x45 | 0x55 | 0x4D | 0x5D | 0x59 | 0x41 | 0x51 => { let v = rd!(); self.a = self.nz(self.a ^ v); }
            0xC9 | 0xC5 | 0xD5 | 0xCD | 0xDD | 0xD9 | 0xC1 | 0xD1 => { let v = rd!(); self.cmp(self.a, v); }
            0xE0 | 0xE4 | 0xEC => { let v = rd!(); self.cmp(self.x, v); }
            0xC0 | 0xC4 | 0xCC => { let v = rd!(); self.cmp(self.y, v); }
            0x24 | 0x2C => { let v = rd!(); self.p = (self.p & !(N | V | Z)) | (v & (N | V)) | if self.a & v == 0 { Z } else { 0 }; }
            0x0A => self.a = self.asl(self.a), 0x06 | 0x16 | 0x0E | 0x1E => rmw!(asl),
            0x4A => self.a = self.lsr(self.a), 0x46 | 0x56 | 0x4E | 0x5E => rmw!(lsr),
            0x2A => self.a = self.rol(self.a), 0x26 | 0x36 | 0x2E | 0x3E => rmw!(rol),
            0x6A => self.a = self.ror(self.a), 0x66 | 0x76 | 0x6E | 0x7E => rmw!(ror),
            0xE6 | 0xF6 | 0xEE | 0xFE => rmw!(inc), 0xC6 | 0xD6 | 0xCE | 0xDE => rmw!(dec),
            0xE8 => self.x = self.nz(self.x.wrapping_add(1)), 0xC8 => self.y = self.nz(self.y.wrapping_add(1)),
            0xCA => self.x = self.nz(self.x.wrapping_sub(1)), 0x88 => self.y = self.nz(self.y.wrapping_sub(1)),
            0x18 => self.p &= !C, 0x38 => self.p |= C, 0x58 => self.p &= !I, 0x78 => self.p |= I, 0xB8 => self.p &= !V, 0xD8 => self.p &= !D, 0xF8 => self.p |= D,
            0x4C => self.pc = addr,
            0x6C => { let lo = bus.read(addr) as u16; let hi = bus.read((addr & 0xFF00) | (addr.wrapping_add(1) & 0xFF)) as u16; self.pc = hi << 8 | lo; }
            0x20 => { let r = self.pc.wrapping_sub(1); self.push(bus, (r >> 8) as u8); self.push(bus, r as u8); self.pc = addr; }
            0x60 => { let lo = self.pop(bus) as u16; let hi = self.pop(bus) as u16; self.pc = (hi << 8 | lo).wrapping_add(1); }
            0x40 => { self.p = (self.pop(bus) & !B) | 0x20; let lo = self.pop(bus) as u16; let hi = self.pop(bus) as u16; self.pc = hi << 8 | lo; }
            0x00 => { let r = self.pc.wrapping_add(1); self.push(bus, (r >> 8) as u8); self.push(bus, r as u8); self.push(bus, self.p | B | 0x20); self.p |= I; self.pc = bus.read(0xFFFE) as u16 | (bus.read(0xFFFF) as u16) << 8; }
            0x10 | 0x30 | 0x50 | 0x70 | 0x90 | 0xB0 | 0xD0 | 0xF0 => {
                let off = self.fetch(bus) as i8;
                let take = match op >> 5 { 0 => !self.flag(N), 1 => self.flag(N), 2 => !self.flag(V), 3 => self.flag(V), 4 => !self.flag(C), 5 => self.flag(C), 6 => !self.flag(Z), _ => self.flag(Z) };
                if take { let t = self.pc.wrapping_add(off as i16 as u16); cycles += 1; if t & 0xFF00 != self.pc & 0xFF00 { cycles += 1; } self.pc = t; }
            }
            // ---- undocumented
            0xA7 | 0xB7 | 0xAF | 0xBF | 0xA3 | 0xB3 => { let v = rd!(); self.a = self.nz(v); self.x = v; }                       // LAX
            0x87 | 0x97 | 0x8F | 0x83 => bus.write(addr, self.a & self.x),                                                   // SAX
            0xC7 | 0xD7 | 0xCF | 0xDF | 0xDB | 0xC3 | 0xD3 => { let v = bus.read(addr).wrapping_sub(1); bus.write(addr, v); self.cmp(self.a, v); }   // DCP
            0xE7 | 0xF7 | 0xEF | 0xFF | 0xFB | 0xE3 | 0xF3 => { let v = bus.read(addr).wrapping_add(1); bus.write(addr, v); self.sbc(v); }          // ISB
            0x07 | 0x17 | 0x0F | 0x1F | 0x1B | 0x03 | 0x13 => { let v = bus.read(addr); let r = self.asl(v); bus.write(addr, r); self.a = self.nz(self.a | r); }   // SLO
            0x27 | 0x37 | 0x2F | 0x3F | 0x3B | 0x23 | 0x33 => { let v = bus.read(addr); let r = self.rol(v); bus.write(addr, r); self.a = self.nz(self.a & r); }   // RLA
            0x47 | 0x57 | 0x4F | 0x5F | 0x5B | 0x43 | 0x53 => { let v = bus.read(addr); let r = self.lsr(v); bus.write(addr, r); self.a = self.nz(self.a ^ r); }   // SRE
            0x67 | 0x77 | 0x6F | 0x7F | 0x7B | 0x63 | 0x73 => { let v = bus.read(addr); let r = self.ror(v); bus.write(addr, r); self.adc(r); }                    // RRA
            0x0B | 0x2B => { let v = rd!(); self.a = self.nz(self.a & v); self.p = (self.p & !C) | (self.a >> 7); }                                                 // ANC
            0x4B => { let v = rd!(); self.a = self.lsr(self.a & v); }                                                                                              // ALR
            0x6B => { let v = rd!(); let r = self.ror(self.a & v); self.a = r; self.p = (self.p & !(C | V)) | ((r >> 6) & 1) | if ((r >> 6) ^ (r >> 5)) & 1 != 0 { V } else { 0 }; }   // ARR
            0xCB => { let v = rd!(); let r = (self.a & self.x).wrapping_sub(v); self.p = (self.p & !C) | if (self.a & self.x) >= v { C } else { 0 }; self.x = self.nz(r); }        // SBX
            0x04 | 0x44 | 0x64 | 0x0C | 0x14 | 0x34 | 0x54 | 0x74 | 0xD4 | 0xF4 | 0x1C | 0x3C | 0x5C | 0x7C | 0xDC | 0xFC | 0x80 | 0x82 | 0x89 | 0xC2 | 0xE2 => { let _ = rd!(); }   // NOPs with an operand
            _ => {}   // NOP and the rest
        }
        bus.elapse(cycles - pre);
        cycles
    }
    fn read_cross(op: u8) -> bool {
        // read instructions in the indexed modes take the extra cycle; stores and RMWs always pay it (counted in the table)
        matches!(op, 0xB1 | 0x11 | 0x31 | 0x51 | 0x71 | 0xD1 | 0xF1 | 0xA1 | 0xB3 | 0xB9 | 0x19 | 0x39 | 0x59 | 0x79 | 0xD9 | 0xF9 | 0xBE | 0xBF | 0xBB | 0xBD | 0x1D | 0x3D | 0x5D | 0x7D | 0xDD | 0xFD | 0xBC | 0x1C | 0x3C | 0x5C | 0x7C | 0xDC | 0xFC)
    }
    fn inc(&mut self, v: u8) -> u8 { self.nz(v.wrapping_add(1)) }
    fn dec(&mut self, v: u8) -> u8 { self.nz(v.wrapping_sub(1)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;

    struct Mem { m: Vec<u8>, ticks: u32 }
    impl Bus for Mem {
        fn read(&mut self, a: u16) -> u8 { self.m[(a & 0x1FFF) as usize] }
        fn write(&mut self, a: u16, v: u8) { self.m[(a & 0x1FFF) as usize] = v; }
        fn elapse(&mut self, c: u32) { self.ticks += c; }
    }
    fn run(code: &[u8], steps: usize) -> (Cpu, Mem) {
        let mut m = Mem { m: vec![0; 0x2000], ticks: 0 };
        m.m[0x1000..0x1000 + code.len()].copy_from_slice(code);
        m.m[0x1FFC] = 0x00; m.m[0x1FFD] = 0xF0;
        let mut cpu = Cpu::new(); cpu.reset(&mut m);
        for _ in 0..steps { cpu.step(&mut m); }
        (cpu, m)
    }

    #[test]
    fn arithmetic_and_cycles() {
        // LDA #$50 ; ADC #$50 -> $A0 V N ; SED ; LDA #$19 ; CLC ; ADC #$01 -> $20
        let (cpu, _) = run(&[0xA9, 0x50, 0x69, 0x50], 2);
        assert_eq!(cpu.a, 0xA0); assert!(cpu.flag(V) && cpu.flag(N) && !cpu.flag(C));
        let (cpu, _) = run(&[0xF8, 0xA9, 0x19, 0x18, 0x69, 0x01], 5);
        assert_eq!(cpu.a, 0x20);
        let (cpu, _) = run(&[0xF8, 0x38, 0xA9, 0x20, 0xE9, 0x01], 4);
        assert_eq!(cpu.a, 0x19); assert!(cpu.flag(C));
        // cycles: LDA abs,X crossing a page costs 5, not crossing 4; STA abs,X always 5; a taken branch to a new page 4
        let mut m = Mem { m: vec![0; 0x2000], ticks: 0 };
        m.m[0x1000..0x1006].copy_from_slice(&[0xA2, 0x10, 0xBD, 0xF8, 0x10, 0x9D]);
        m.m[0x1006..0x1008].copy_from_slice(&[0x00, 0x10]);
        let mut cpu = Cpu::new(); cpu.pc = 0xF000;
        assert_eq!(cpu.step(&mut m), 2);
        assert_eq!(cpu.step(&mut m), 5, "LDA $10F8,X with X=$10 crosses");
        assert_eq!(cpu.step(&mut m), 5, "STA abs,X");
        assert_eq!(m.ticks, 12);
        let (cpu, m) = run(&[0xA9, 0x01, 0xD0, 0x7C], 2);   // BNE +0x7C from $F004 -> $F080 same page: 3
        assert_eq!(cpu.pc, 0xF080); assert_eq!(m.ticks, 5);
    }

    #[test]
    fn memory_stack_and_undocumented() {
        // LDX #4 ; STX $80 ; LDY $80 ; INC $80 ; LDA ($90),Y with ($90) = $1000 -> reads $1004
        let mut m = Mem { m: vec![0; 0x2000], ticks: 0 };
        m.m[0x1000..0x100C].copy_from_slice(&[0xA2, 0x04, 0x86, 0x80, 0xA4, 0x80, 0xE6, 0x80, 0xB1, 0x90, 0xEA, 0xEA]);
        m.m[0x90] = 0x00; m.m[0x91] = 0x18; m.m[0x1804] = 0x77;
        let mut cpu = Cpu::new(); cpu.pc = 0xF000;
        for _ in 0..5 { cpu.step(&mut m); }
        assert_eq!(cpu.y, 4); assert_eq!(m.m[0x80], 5); assert_eq!(cpu.a, 0x77);
        // JSR / RTS / PHA / PLA
        let (cpu, _) = run(&[0xA9, 0x42, 0x48, 0x20, 0x0A, 0xF0, 0x68, 0xEA, 0xEA, 0xEA, 0x60], 5);
        assert_eq!(cpu.pc, 0xF007); assert_eq!(cpu.a, 0x42); assert_eq!(cpu.s, 0xFD);
        // DCP $80 with $80 = 6 and A = 5 -> $80 = 5, Z set ; LAX #? use LAX zp: $81 = $C3 -> A = X = $C3
        let mut m = Mem { m: vec![0; 0x2000], ticks: 0 };
        m.m[0x1000..0x1006].copy_from_slice(&[0xA9, 0x05, 0xC7, 0x80, 0xA7, 0x81]);
        m.m[0x80] = 6; m.m[0x81] = 0xC3;
        let mut cpu = Cpu::new(); cpu.pc = 0xF000;
        for _ in 0..3 { cpu.step(&mut m); }
        assert_eq!(m.m[0x80], 5); assert_eq!((cpu.a, cpu.x), (0xC3, 0xC3)); assert!(cpu.flag(N));
    }
}
