//! The NEC V810, the Virtual Boy's 32-bit RISC CPU: 32 registers, 16 and 32-bit instructions,
//! the system registers, five interrupt levels, the exceptions (trap, invalid opcode, zero
//! division, the float faults, the duplexed exception), the bit string instructions and the
//! single-precision float instructions. Cycle counts follow the common emulator tables without
//! the cache model.

pub trait Bus {
    fn read8(&mut self, a: u32) -> u8;
    fn read16(&mut self, a: u32) -> u16;
    fn read32(&mut self, a: u32) -> u32;
    fn write8(&mut self, a: u32, v: u8);
    fn write16(&mut self, a: u32, v: u16);
    fn write32(&mut self, a: u32, v: u32);
}

pub const Z: u32 = 1; pub const S: u32 = 2; pub const OV: u32 = 4; pub const CY: u32 = 8;
pub const FPR: u32 = 0x10; pub const FUD: u32 = 0x20; pub const FOV: u32 = 0x40; pub const FZD: u32 = 0x80; pub const FIV: u32 = 0x100; pub const FRO: u32 = 0x200;
pub const ID: u32 = 0x1000; pub const AE: u32 = 0x2000; pub const EP: u32 = 0x4000; pub const NP: u32 = 0x8000;
const PSW_MASK: u32 = 0xFF3FF;

crate::snap_struct!(Cpu { r, pc, psw, eipc, eipsw, fepc, fepsw, ecr, chcw, adtre, halted, fatal, last });
#[derive(Clone)]
pub struct Cpu {
    pub r: [u32; 32],
    pub pc: u32,
    pub psw: u32,
    pub eipc: u32, pub eipsw: u32, pub fepc: u32, pub fepsw: u32,
    pub ecr: u32,
    pub chcw: u32,
    pub adtre: u32,
    pub halted: bool,
    pub fatal: bool,
    /// 0 other, 1 load, 2 store, 3 heavy (mul, div, float)
    last: u8,
}
impl Default for Cpu { fn default() -> Cpu { Cpu::new() } }

impl Cpu {
    pub fn new() -> Cpu { Cpu { r: [0; 32], pc: 0xFFFFFFF0, psw: NP, eipc: 0, eipsw: 0, fepc: 0, fepsw: 0, ecr: 0xFFF0, chcw: 0, adtre: 0, halted: false, fatal: false, last: 0 } }
    pub fn reset(&mut self) { *self = Cpu::new(); }

    #[inline(always)] fn flag(&self, f: u32) -> bool { self.psw & f != 0 }
    #[inline(always)] fn put(&mut self, f: u32, on: bool) { if on { self.psw |= f; } else { self.psw &= !f; } }
    #[inline(always)] fn zs(&mut self, v: u32) { self.put(Z, v == 0); self.put(S, v & 0x8000_0000 != 0); }
    pub fn int_level(&self) -> u32 { (self.psw >> 16) & 0xF }

    /// An interrupt of `level` (0-4), if the CPU accepts it now.
    pub fn interrupt(&mut self, level: u32) -> bool {
        if self.fatal || self.psw & (NP | EP | ID) != 0 || level < self.int_level() { return false; }
        self.halted = false;
        self.eipc = self.pc; self.eipsw = self.psw;
        self.pc = 0xFFFFFE00 | level << 4;
        self.ecr = 0xFE00 | level << 4;
        self.psw = (self.psw & !(AE | 0xF0000)) | EP | ID | (level + 1).min(15) << 16;
        true
    }
    fn exception(&mut self, handler: u32, code: u32) {
        if self.psw & NP != 0 { self.fatal = true; self.halted = true; return; }
        if self.psw & EP != 0 {
            self.fepc = self.pc; self.fepsw = self.psw;
            self.ecr = (self.ecr & 0xFFFF) | code << 16;
            self.psw = (self.psw & !AE) | NP | ID;
            self.pc = 0xFFFFFFD0;
        } else {
            self.eipc = self.pc; self.eipsw = self.psw;
            self.ecr = (self.ecr & 0xFFFF_0000) | code;
            self.psw = (self.psw & !AE) | EP | ID;
            self.pc = handler;
        }
    }

    fn sysreg(&self, n: u32) -> u32 {
        match n { 0 => self.eipc, 1 => self.eipsw, 2 => self.fepc, 3 => self.fepsw, 4 => self.ecr, 5 => self.psw, 6 => 0x5346, 7 => 0xE0, 24 => self.chcw, 25 => self.adtre, _ => 0 }
    }
    fn set_sysreg(&mut self, n: u32, v: u32) {
        match n { 0 => self.eipc = v & !1, 1 => self.eipsw = v & PSW_MASK, 2 => self.fepc = v & !1, 3 => self.fepsw = v & PSW_MASK, 5 => self.psw = v & PSW_MASK, 24 => self.chcw = v & 2, 25 => self.adtre = v & !1, _ => {} }
    }
    pub fn cond(&self, c: u32) -> bool {
        let (z, s, ov, cy) = (self.flag(Z), self.flag(S), self.flag(OV), self.flag(CY));
        match c & 0xF {
            0 => ov, 1 => cy, 2 => z, 3 => z || cy, 4 => s, 5 => true, 6 => s ^ ov, 7 => (s ^ ov) || z,
            8 => !ov, 9 => !cy, 10 => !z, 11 => !(z || cy), 12 => !s, 13 => false, 14 => !(s ^ ov), _ => !((s ^ ov) || z),
        }
    }
    fn add(&mut self, a: u32, b: u32) -> u32 {
        let (r, c) = a.overflowing_add(b);
        self.put(CY, c); self.put(OV, !(a ^ b) & (a ^ r) & 0x8000_0000 != 0); self.zs(r); r
    }
    fn sub(&mut self, a: u32, b: u32) -> u32 {
        let (r, c) = a.overflowing_sub(b);
        self.put(CY, c); self.put(OV, (a ^ b) & (a ^ r) & 0x8000_0000 != 0); self.zs(r); r
    }
    fn logic(&mut self, r: u32) -> u32 { self.put(OV, false); self.zs(r); r }
    fn shl(&mut self, v: u32, n: u32) -> u32 { let n = n & 31; if n == 0 { self.put(CY, false); } else { self.put(CY, (v >> (32 - n)) & 1 != 0); } let r = if n == 0 { v } else { v << n }; self.put(OV, false); self.zs(r); r }
    fn shr(&mut self, v: u32, n: u32) -> u32 { let n = n & 31; if n == 0 { self.put(CY, false); } else { self.put(CY, (v >> (n - 1)) & 1 != 0); } let r = v >> n; self.put(OV, false); self.zs(r); r }
    fn sar(&mut self, v: u32, n: u32) -> u32 { let n = n & 31; if n == 0 { self.put(CY, false); } else { self.put(CY, (v >> (n - 1)) & 1 != 0); } let r = ((v as i32) >> n) as u32; self.put(OV, false); self.zs(r); r }

    /// Float operand check: subnormals, NaNs and infinities are reserved operands.
    fn reserved(v: u32) -> bool { let e = (v >> 23) & 0xFF; (e == 0 && v & 0x7F_FFFF != 0) || e == 0xFF }
    fn float_flags(&mut self, bits: u32) {
        self.put(OV, false);
        if bits & 0x7FFF_FFFF == 0 { self.put(Z, true); self.put(S, false); self.put(CY, false); }
        else { self.put(Z, false); let s = bits & 0x8000_0000 != 0; self.put(S, s); self.put(CY, s); }
    }
    /// A float result: flushes subnormals, raises the overflow fault; Some(bits) to store.
    fn float_result(&mut self, at: u32, f: f32) -> Option<u32> {
        let mut bits = f.to_bits();
        if f.is_nan() { self.psw |= FIV; self.pc = at; self.exception(0xFFFFFF60, 0xFF70); return None; }
        if f.is_infinite() { self.psw |= FOV; self.float_flags(bits); self.pc = at; self.exception(0xFFFFFF60, 0xFF64); return Some(bits); }
        if (bits >> 23) & 0xFF == 0 && bits & 0x7F_FFFF != 0 { bits &= 0x8000_0000; self.psw |= FUD | FPR; }
        self.float_flags(bits);
        Some(bits)
    }

    /// One instruction; the cycles it took.
    pub fn step<M: Bus>(&mut self, bus: &mut M) -> u32 {
        if self.halted { return 1; }
        self.r[0] = 0;
        let at = self.pc;
        let hw = bus.read16(at);
        self.pc = at.wrapping_add(2);
        let op = (hw >> 10) as u32;
        let reg2 = ((hw >> 5) & 31) as usize;
        let reg1 = (hw & 31) as usize;
        let imm5 = reg1 as u32;
        let mut cycles = 1u32;
        let mut class = 0u8;
        macro_rules! second { () => {{ let v = bus.read16(self.pc); self.pc = self.pc.wrapping_add(2); cycles += 2; v }} }
        match op {
            0x00 => self.r[reg2] = self.r[reg1],
            0x01 => { let r = self.add(self.r[reg2], self.r[reg1]); self.r[reg2] = r; }
            0x02 => { let r = self.sub(self.r[reg2], self.r[reg1]); self.r[reg2] = r; }
            0x03 => { self.sub(self.r[reg2], self.r[reg1]); }
            0x04 => { let r = self.shl(self.r[reg2], self.r[reg1]); self.r[reg2] = r; }
            0x05 => { let r = self.shr(self.r[reg2], self.r[reg1]); self.r[reg2] = r; }
            0x06 => { self.pc = self.r[reg1] & !1; cycles = 3; }
            0x07 => { let r = self.sar(self.r[reg2], self.r[reg1]); self.r[reg2] = r; }
            0x08 => { let p = self.r[reg2] as i32 as i64 * self.r[reg1] as i32 as i64; self.r[30] = (p >> 32) as u32; self.r[reg2] = p as u32; self.put(OV, p != p as i32 as i64); self.zs(p as u32); cycles = 13; class = 3; }
            0x09 => {
                cycles = 38; class = 3;
                let (a, b) = (self.r[reg2], self.r[reg1]);
                if b == 0 { self.pc = at; self.exception(0xFFFFFF80, 0xFF80); }
                else if a == 0x8000_0000 && b == 0xFFFF_FFFF { self.r[30] = 0; self.r[reg2] = 0x8000_0000; self.put(OV, true); self.zs(0x8000_0000); }
                else { let q = (a as i32).wrapping_div(b as i32); let rem = (a as i32).wrapping_rem(b as i32); self.r[30] = rem as u32; self.r[reg2] = q as u32; self.put(OV, false); self.zs(q as u32); }
            }
            0x0A => { let p = self.r[reg2] as u64 * self.r[reg1] as u64; self.r[30] = (p >> 32) as u32; self.r[reg2] = p as u32; self.put(OV, p >> 32 != 0); self.zs(p as u32); cycles = 13; class = 3; }
            0x0B => {
                cycles = 36; class = 3;
                let (a, b) = (self.r[reg2], self.r[reg1]);
                if b == 0 { self.pc = at; self.exception(0xFFFFFF80, 0xFF80); }
                else { self.r[30] = a % b; let q = a / b; self.r[reg2] = q; self.put(OV, false); self.zs(q); }
            }
            0x0C => { let r = self.logic(self.r[reg2] | self.r[reg1]); self.r[reg2] = r; }
            0x0D => { let r = self.logic(self.r[reg2] & self.r[reg1]); self.r[reg2] = r; }
            0x0E => { let r = self.logic(self.r[reg2] ^ self.r[reg1]); self.r[reg2] = r; }
            0x0F => { let r = self.logic(!self.r[reg1]); self.r[reg2] = r; }
            0x10 => self.r[reg2] = ((imm5 << 27) as i32 >> 27) as u32,
            0x11 => { let r = self.add(self.r[reg2], ((imm5 << 27) as i32 >> 27) as u32); self.r[reg2] = r; }
            0x12 => self.r[reg2] = self.cond(imm5) as u32,
            0x13 => { self.sub(self.r[reg2], ((imm5 << 27) as i32 >> 27) as u32); }
            0x14 => { let r = self.shl(self.r[reg2], imm5); self.r[reg2] = r; }
            0x15 => { let r = self.shr(self.r[reg2], imm5); self.r[reg2] = r; }
            0x16 => self.psw &= !ID,
            0x17 => { let r = self.sar(self.r[reg2], imm5); self.r[reg2] = r; }
            0x18 => { let handler = if imm5 < 16 { 0xFFFFFFA0 } else { 0xFFFFFFB0 }; self.exception(handler, 0xFFA0 + imm5); cycles = 15; }
            0x19 => { if self.psw & NP != 0 { self.pc = self.fepc & !1; self.psw = self.fepsw; } else { self.pc = self.eipc & !1; self.psw = self.eipsw; } cycles = 10; }
            0x1A => { self.halted = true; }
            0x1C => self.set_sysreg(imm5, self.r[reg2]),
            0x1D => self.r[reg2] = self.sysreg(imm5),
            0x1E => self.psw |= ID,
            0x1F => cycles = self.bitstring(bus, imm5, at),
            0x20..=0x27 => {
                let cond = ((hw >> 9) & 0xF) as u32;
                let disp = (((hw & 0x1FF) as u32) << 23) as i32 >> 23;
                if cond == 13 { cycles = 1; }
                else if self.cond(cond) { self.pc = at.wrapping_add(disp as u32 & !1); cycles = 3; }
            }
            0x28 => { let i = second!() as i16 as i32 as u32; self.r[reg2] = self.r[reg1].wrapping_add(i); }
            0x29 => { let i = second!() as i16 as i32 as u32; let r = self.add(self.r[reg1], i); self.r[reg2] = r; }
            0x2A | 0x2B => {
                let lo = second!() as u32;
                let disp = (((hw as u32 & 0x3FF) << 16 | lo) << 6) as i32 >> 6;
                if op == 0x2B { self.r[31] = at.wrapping_add(4); }
                self.pc = at.wrapping_add(disp as u32 & !1); cycles = 3;
            }
            0x2C => { let i = second!() as u32; let r = self.logic(self.r[reg1] | i); self.r[reg2] = r; }
            0x2D => { let i = second!() as u32; let r = self.logic(self.r[reg1] & i); self.r[reg2] = r; }
            0x2E => { let i = second!() as u32; let r = self.logic(self.r[reg1] ^ i); self.r[reg2] = r; }
            0x2F => { let i = second!() as u32; self.r[reg2] = self.r[reg1].wrapping_add(i << 16); }
            0x30 | 0x31 | 0x33 | 0x38 | 0x39 | 0x3B => {
                let d = second!() as i16 as i32 as u32;
                let a = self.r[reg1].wrapping_add(d);
                self.r[reg2] = match op {
                    0x30 => bus.read8(a) as i8 as i32 as u32, 0x31 => bus.read16(a & !1) as i16 as i32 as u32, 0x33 => bus.read32(a & !3),
                    0x38 => bus.read8(a) as u32, 0x39 => bus.read16(a & !1) as u32, _ => bus.read32(a & !3),
                };
                cycles += if op >= 0x38 { 2 } else if self.last == 3 { 0 } else if self.last == 1 { 1 } else { 2 };
                class = 1;
            }
            0x34 | 0x35 | 0x37 | 0x3C | 0x3D | 0x3F => {
                let d = second!() as i16 as i32 as u32;
                let a = self.r[reg1].wrapping_add(d);
                match op & 3 { 0 => bus.write8(a, self.r[reg2] as u8), 1 => bus.write16(a & !1, self.r[reg2] as u16), _ => bus.write32(a & !3, self.r[reg2]) }
                if self.last == 2 { cycles += 1; }
                class = 2;
            }
            0x3A => {
                let d = second!() as i16 as i32 as u32;
                let a = self.r[reg1].wrapping_add(d) & !3;
                let m = bus.read32(a);
                self.sub(self.r[reg2], m);
                if self.flag(Z) { bus.write32(a, self.r[30]); } else { bus.write32(a, m); }
                self.r[reg2] = m;
                cycles = 26;
            }
            0x3E => {
                let sub = (second!() >> 10) as u32;
                class = 3;
                let (d, s) = (self.r[reg2], self.r[reg1]);
                match sub {
                    0x08 => { self.r[reg2] = (d & 0xFFFF_0000) | (d & 0xFF) << 8 | (d >> 8) & 0xFF; cycles += 1; }
                    0x09 => { self.r[reg2] = d.rotate_left(16); cycles += 1; }
                    0x0A => { self.r[reg2] = s.reverse_bits(); cycles += 1; }
                    0x0C => { self.r[reg2] = (d as i32).wrapping_mul((s << 15) as i32 >> 15) as u32; cycles += 8; }
                    0x00 | 0x02..=0x07 | 0x0B => {
                        let (fd, fs) = (f32::from_bits(d), f32::from_bits(s));
                        let check_s = sub != 0x02;
                        let check_d = sub != 0x02 && sub != 0x03 && sub != 0x0B;
                        if (check_s && Self::reserved(s)) || (check_d && Self::reserved(d)) {
                            self.psw |= FRO; self.pc = at; self.exception(0xFFFFFF60, 0xFF60); return cycles + 6;
                        }
                        match sub {
                            0x00 => { self.put(OV, false); if fd == fs { self.put(Z, true); self.put(S, false); self.put(CY, false); } else { self.put(Z, false); let lt = fd < fs; self.put(S, lt); self.put(CY, lt); } cycles += 6; }
                            0x02 => { let f = s as i32 as f32; if let Some(b) = self.float_result(at, f) { self.r[reg2] = b; } cycles += 5; }
                            0x03 | 0x0B => {
                                let v = if sub == 0x03 { fs.round() } else { fs.trunc() };
                                if v >= 2147483648.0 || v < -2147483648.0 || v.is_nan() { self.psw |= FIV; self.pc = at; self.exception(0xFFFFFF60, 0xFF70); }
                                else { let i = v as i32; self.r[reg2] = i as u32; self.put(OV, false); self.zs(i as u32); if v != fs { self.psw |= FPR; } }
                                cycles += 8;
                            }
                            0x04 => { let f = fd + fs; if let Some(b) = self.float_result(at, f) { self.r[reg2] = b; } cycles += 8; }
                            0x05 => { let f = fd - fs; if let Some(b) = self.float_result(at, f) { self.r[reg2] = b; } cycles += 11; }
                            0x06 => { let f = fd * fs; if let Some(b) = self.float_result(at, f) { self.r[reg2] = b; } cycles += 7; }
                            _ => {
                                cycles += 43;
                                if fs == 0.0 {
                                    if fd == 0.0 { self.psw |= FIV; self.pc = at; self.exception(0xFFFFFF60, 0xFF70); }
                                    else { self.psw |= FZD; self.pc = at; self.exception(0xFFFFFF60, 0xFF68); }
                                } else { let f = fd / fs; if let Some(b) = self.float_result(at, f) { self.r[reg2] = b; } }
                            }
                        }
                    }
                    _ => { self.pc = at; self.exception(0xFFFFFF90, 0xFF90); }
                }
            }
            _ => { self.pc = at; self.exception(0xFFFFFF90, 0xFF90); }
        }
        self.last = class;
        cycles
    }

    /// The bit string instructions: r30 source word, r27 source bit, r29 destination word (or the
    /// skip count for searches), r26 destination bit, r28 the length.
    fn bitstring<M: Bus>(&mut self, bus: &mut M, sub: u32, at: u32) -> u32 {
        if !(sub < 4 || (8..16).contains(&sub)) { self.pc = at; self.exception(0xFFFFFF90, 0xFF90); return 1; }
        let mut cycles = 1u32;
        let mut len = self.r[28];
        let mut src = self.r[30] & !3;
        let mut soff = self.r[27] & 31;
        if sub < 4 {
            let down = sub & 1 != 0;
            let want = (sub >> 1) & 1;
            let mut skipped = self.r[29];
            let mut found = false;
            let mut word = bus.read32(src); cycles += 3;
            while len > 0 {
                let bit = (word >> soff) & 1;
                if bit == want { found = true; break; }
                skipped = skipped.wrapping_add(1);
                len -= 1;
                if down {
                    if soff == 0 { soff = 31; src = src.wrapping_sub(4); if len > 0 { word = bus.read32(src); cycles += 3; } } else { soff -= 1; }
                } else if soff == 31 { soff = 0; src = src.wrapping_add(4); if len > 0 { word = bus.read32(src); cycles += 3; } } else { soff += 1; }
            }
            self.put(Z, !found);
            self.r[27] = soff; self.r[28] = len; self.r[29] = skipped; self.r[30] = src;
            return cycles;
        }
        let mut dst = self.r[29] & !3;
        let mut doff = self.r[26] & 31;
        if len == 0 { return cycles; }
        let mut sword = bus.read32(src);
        let mut dword = bus.read32(dst);
        cycles += 4;
        while len > 0 {
            let s = (sword >> soff) & 1 != 0;
            let d = (dword >> doff) & 1 != 0;
            let r = match sub { 0x08 => d | s, 0x09 => d & s, 0x0A => d ^ s, 0x0B => s, 0x0C => d | !s, 0x0D => d & !s, 0x0E => d ^ !s, _ => !s };
            dword = if r { dword | 1 << doff } else { dword & !(1 << doff) };
            len -= 1;
            soff += 1; if soff == 32 { soff = 0; src = src.wrapping_add(4); if len > 0 { sword = bus.read32(src); cycles += 2; } }
            doff += 1; if doff == 32 { doff = 0; bus.write32(dst, dword); dst = dst.wrapping_add(4); if len > 0 { dword = bus.read32(dst); cycles += 4; } }
        }
        if doff != 0 { bus.write32(dst, dword); cycles += 2; }
        self.r[26] = doff; self.r[27] = soff; self.r[28] = 0; self.r[29] = dst; self.r[30] = src;
        cycles
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;

    struct Mem(Vec<u8>);
    impl Mem { fn at(a: u32) -> usize { (a & 0xFFFFF) as usize } }
    impl Bus for Mem {
        fn read8(&mut self, a: u32) -> u8 { self.0[Self::at(a)] }
        fn read16(&mut self, a: u32) -> u16 { u16::from_le_bytes([self.0[Self::at(a)], self.0[Self::at(a + 1)]]) }
        fn read32(&mut self, a: u32) -> u32 { u32::from_le_bytes([self.0[Self::at(a)], self.0[Self::at(a + 1)], self.0[Self::at(a + 2)], self.0[Self::at(a + 3)]]) }
        fn write8(&mut self, a: u32, v: u8) { self.0[Self::at(a)] = v; }
        fn write16(&mut self, a: u32, v: u16) { self.0[Self::at(a)..Self::at(a) + 2].copy_from_slice(&v.to_le_bytes()); }
        fn write32(&mut self, a: u32, v: u32) { self.0[Self::at(a)..Self::at(a) + 4].copy_from_slice(&v.to_le_bytes()); }
    }
    /// Encodes format I/II (op, reg2, reg1/imm5) as one halfword.
    fn i1(op: u16, reg2: u16, reg1: u16) -> [u8; 2] { (op << 10 | reg2 << 5 | reg1).to_le_bytes() }
    fn i5(op: u16, reg2: u16, reg1: u16, imm: u16) -> [u8; 4] { let a = i1(op, reg2, reg1); [a[0], a[1], imm as u8, (imm >> 8) as u8] }
    fn run(code: &[u8], steps: usize) -> (Cpu, Mem) {
        let mut m = Mem(vec![0; 0x100000]);
        m.0[0x1000..0x1000 + code.len()].copy_from_slice(code);
        let mut cpu = Cpu::new(); cpu.pc = 0x1000; cpu.psw = 0;
        for _ in 0..steps { cpu.step(&mut m); }
        (cpu, m)
    }

    #[test]
    fn arithmetic_and_flags() {
        // MOV 5,r1 ; MOV -3,r2 ; ADD r1,r2 -> 2 ; CMP r2,r1 ; SHL 31,r1 -> 0x80000000 with CY from bit 1? (5<<31: CY = bit 1 of 5 = 0)
        let mut code = Vec::new();
        code.extend(i1(0x10, 1, 5)); code.extend(i1(0x10, 2, 0x1D)); code.extend(i1(0x01, 2, 1)); code.extend(i1(0x03, 1, 2)); code.extend(i1(0x14, 1, 31));
        let (cpu, _) = run(&code, 3);
        assert_eq!(cpu.r[2], 2); assert!(cpu.flag(CY) && !cpu.flag(Z) && !cpu.flag(S));
        let (cpu, _) = run(&code, 5);
        assert_eq!(cpu.r[1], 0x8000_0000); assert!(!cpu.flag(CY) && cpu.flag(S));
        // MOVHI 0x1234,r0,r3 ; MOVEA -1,r3,r3 -> 0x1233FFFF ; MUL: MOV 7,r4 ; MOV -2,r5 ; MUL r4,r5 -> -14, r30 = -1
        let mut code = Vec::new();
        code.extend(i5(0x2F, 3, 0, 0x1234)); code.extend(i5(0x28, 3, 3, 0xFFFF)); code.extend(i1(0x10, 4, 7)); code.extend(i1(0x10, 5, 0x1E)); code.extend(i1(0x08, 5, 4));
        let (cpu, _) = run(&code, 5);
        assert_eq!(cpu.r[3], 0x1233_FFFF); assert_eq!(cpu.r[5] as i32, -14); assert_eq!(cpu.r[30], 0xFFFF_FFFF); assert!(!cpu.flag(OV));
        // DIVU: MOVEA 100,r0,r6 ; MOV 7,r7 ; DIVU r7,r6 -> 14 rem 2
        let mut code = Vec::new();
        code.extend(i5(0x28, 6, 0, 100)); code.extend(i1(0x10, 7, 7)); code.extend(i1(0x0B, 6, 7));
        let (cpu, _) = run(&code, 3);
        assert_eq!(cpu.r[6], 14); assert_eq!(cpu.r[30], 2);
        // SETF: after CMP 3,3 (Z): SETF Z,r8 -> 1 ; SETF NZ,r9 -> 0
        let mut code = Vec::new();
        code.extend(i1(0x10, 1, 3)); code.extend(i1(0x13, 1, 3)); code.extend(i1(0x12, 8, 2)); code.extend(i1(0x12, 9, 10));
        let (cpu, _) = run(&code, 4);
        assert_eq!((cpu.r[8], cpu.r[9]), (1, 0));
    }

    #[test]
    fn memory_bitstrings_and_floats() {
        // MOVHI 0x0005,r0,r1 ; MOVEA 0x1234,r0,r2 ; ST.W r2,0x10[r1] ; LD.H 0x10[r1],r3 ; LD.B 0x11[r1],r4 (sign extended 0x12)
        let mut code = Vec::new();
        code.extend(i5(0x2F, 1, 0, 0x0005)); code.extend(i5(0x28, 2, 0, 0x1234)); code.extend(i5(0x37, 2, 1, 0x10)); code.extend(i5(0x31, 3, 1, 0x10)); code.extend(i5(0x30, 4, 1, 0x11));
        let (cpu, m) = run(&code, 5);
        assert_eq!(&m.0[0x50010..0x50014], &[0x34, 0x12, 0, 0]); assert_eq!(cpu.r[3], 0x1234); assert_eq!(cpu.r[4], 0x12);
        // MOVBSU: copy 40 bits from 0x2000 bit 4 to 0x3000 bit 0
        let mut m = Mem(vec![0; 0x100000]);
        m.0[0x2000..0x2008].copy_from_slice(&[0xF0, 0xFF, 0x00, 0xAA, 0x5F, 0x00, 0x00, 0x00]);
        m.0[0x1000..0x1002].copy_from_slice(&i1(0x1F, 0, 0x0B));
        let mut cpu = Cpu::new(); cpu.pc = 0x1000; cpu.psw = 0;
        cpu.r[30] = 0x2000; cpu.r[27] = 4; cpu.r[29] = 0x3000; cpu.r[26] = 0; cpu.r[28] = 40;
        cpu.step(&mut m);
        // source bits 4..43 of F0 FF 00 AA 5F -> 0xF5FAA00FFF >> 4 = 0x5FAA00FFF (40 bits) -> bytes FF 0F A0 FA 5
        assert_eq!(&m.0[0x3000..0x3005], &[0xFF, 0x0F, 0xA0, 0xFA, 0x05]); assert_eq!(cpu.r[28], 0); assert_eq!(cpu.r[26], 8); assert_eq!(cpu.r[29], 0x3004);
        // SCH1BSU: first set bit of 0x00000100 from bit 0 -> 8 skipped, Z clear
        let mut m = Mem(vec![0; 0x100000]);
        m.0[0x2000..0x2004].copy_from_slice(&[0x00, 0x01, 0, 0]);
        m.0[0x1000..0x1002].copy_from_slice(&i1(0x1F, 0, 0x02));
        let mut cpu = Cpu::new(); cpu.pc = 0x1000; cpu.psw = 0;
        cpu.r[30] = 0x2000; cpu.r[27] = 0; cpu.r[29] = 0; cpu.r[28] = 32;
        cpu.step(&mut m);
        assert_eq!(cpu.r[29], 8); assert!(!cpu.flag(Z)); assert_eq!(cpu.r[27], 8);
        // floats: CVT.WS r1(=3) -> r2 ; MOVHI 0x4000,r0,r3 (2.0) ; MULF.S r3,r2 -> 6.0 ; TRNC.SW r2,r4 -> 6 ; DIVF.S r0,r2 -> zero division fault
        let mut code = Vec::new();
        code.extend(i1(0x10, 1, 3)); code.extend(i5(0x3E, 2, 1, 0x02 << 10)); code.extend(i5(0x2F, 3, 0, 0x4000)); code.extend(i5(0x3E, 2, 3, 0x06 << 10)); code.extend(i5(0x3E, 4, 2, 0x0B << 10)); code.extend(i5(0x3E, 2, 0, 0x07 << 10));
        let (cpu, _) = run(&code, 5);
        assert_eq!(f32::from_bits(cpu.r[2]), 6.0); assert_eq!(cpu.r[4], 6);
        let (cpu, _) = run(&code, 6);
        assert_eq!(cpu.pc, 0xFFFFFF60); assert!(cpu.psw & FZD != 0); assert_eq!(cpu.ecr & 0xFFFF, 0xFF68); assert_eq!(cpu.eipc, 0x1000 + 2 + 4 + 4 + 4 + 4);
    }

    #[test]
    fn flow_and_interrupts() {
        // JAL +8 ; (skipped 4 bytes) ; MOV 9,r1 ; at +8: MOV 2,r2 ; JMP [r31]
        let mut code = Vec::new();
        // JR/JAL format: first halfword = op<<10 | high 10 bits of disp; second = low 16
        let jal = |d: u32| { let a = ((0x2Bu16 << 10) | ((d >> 16) as u16 & 0x3FF)).to_le_bytes(); [a[0], a[1], d as u8, (d >> 8) as u8] };
        code.extend(jal(8)); code.extend(i1(0x10, 1, 9)); code.extend(i1(0x00, 0, 0)); code.extend(i1(0x10, 2, 2)); code.extend(i1(0x06, 0, 31));
        let (cpu, _) = run(&code, 4);
        assert_eq!(cpu.r[31], 0x1004); assert_eq!(cpu.r[2], 2); assert_eq!(cpu.r[1], 9); assert_eq!(cpu.pc, 0x1006);
        // Bcond: CMP 0,r0 -> Z ; BE +4 (skips MOV 7,r5) ; BNE -? not taken
        let mut code = Vec::new();
        code.extend(i1(0x13, 0, 0)); code.extend(((0x20u16 << 10) | (2 << 9) | 4).to_le_bytes()); code.extend(i1(0x10, 5, 7)); code.extend(i1(0x10, 6, 1));
        let (cpu, _) = run(&code, 3);
        assert_eq!(cpu.r[5], 0); assert_eq!(cpu.r[6], 1);
        // an interrupt at level 2: vector 0xFFFFFE20, EIPC saved, I field = 3; RETI returns
        let mut m = Mem(vec![0; 0x100000]);
        m.0[0xFFE20..0xFFE22].copy_from_slice(&i1(0x19, 0, 0));   // RETI (the test bus masks to 20 bits)
        let mut cpu = Cpu::new(); cpu.pc = 0x1000; cpu.psw = 0;
        assert!(cpu.interrupt(2));
        assert_eq!(cpu.pc, 0xFFFFFE20); assert_eq!(cpu.eipc, 0x1000); assert_eq!(cpu.int_level(), 3); assert!(cpu.psw & (EP | ID) == (EP | ID));
        assert!(!cpu.interrupt(1), "a lower level is refused while EP is set");
        cpu.step(&mut m);
        assert_eq!(cpu.pc, 0x1000); assert_eq!(cpu.psw, 0);
        // TRAP 3 -> 0xFFFFFFA0, ECR 0xFFA3, EIPC after the trap; LDSR/STSR round trip
        let mut code = Vec::new();
        code.extend(i1(0x18, 0, 3));
        let (cpu, _) = run(&code, 1);
        assert_eq!(cpu.pc, 0xFFFFFFA0); assert_eq!(cpu.ecr & 0xFFFF, 0xFFA3); assert_eq!(cpu.eipc, 0x1002);
        let mut code = Vec::new();
        code.extend(i5(0x28, 1, 0, 0x4321)); code.extend(i1(0x1C, 1, 2)); code.extend(i1(0x1D, 3, 2));   // LDSR r1 -> FEPC ; STSR FEPC -> r3
        let (cpu, _) = run(&code, 3);
        assert_eq!(cpu.r[3], 0x4320);
    }
}
