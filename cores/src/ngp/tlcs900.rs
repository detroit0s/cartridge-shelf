//! The TLCS-900/H, Toshiba's 16/32-bit CPU inside the Neo Geo Pocket: four banks of XWA / XBC /
//! XDE / XHL plus XIX / XIY / XIZ / XSP, 8 / 16 / 32-bit operations, the register-code and memory
//! operand prefixes, block moves, bit tests, multiply and divide, DAA, the control registers of the
//! on-chip DMA (through [`Bus::cr_read`] / [`Bus::cr_write`]) and the software interrupts. Opcode 0x1F
//! is undefined on the chip; here it is the hook the console's high-level BIOS uses ([`Bus::bios`]).
//! Cycle counts follow the common emulator tables.

pub trait Bus {
    fn read8(&mut self, a: u32) -> u8;
    fn write8(&mut self, a: u32, v: u8);
    fn read16(&mut self, a: u32) -> u16 { self.read8(a) as u16 | (self.read8(a.wrapping_add(1)) as u16) << 8 }
    fn read32(&mut self, a: u32) -> u32 { self.read16(a) as u32 | (self.read16(a.wrapping_add(2)) as u32) << 16 }
    fn write16(&mut self, a: u32, v: u16) { self.write8(a, v as u8); self.write8(a.wrapping_add(1), (v >> 8) as u8); }
    fn write32(&mut self, a: u32, v: u32) { self.write16(a, v as u16); self.write16(a.wrapping_add(2), (v >> 16) as u16); }
    /// DMA control registers (LDC).
    fn cr_read(&mut self, _cr: u8, _sz: Sz) -> u32 { 0 }
    fn cr_write(&mut self, _cr: u8, _sz: Sz, _v: u32) {}
    /// The BIOS hook (opcode 0x1F) at `addr`; true when it handled the call.
    fn bios(&mut self, _cpu: &mut Cpu, _addr: u32) -> bool { false }
    /// SWI 3..6: a software interrupt the console routes through its own vectors.
    fn swi(&mut self, _n: u8) {}
}

pub const S: u8 = 0x80; pub const Z: u8 = 0x40; pub const H: u8 = 0x10; pub const V: u8 = 0x04; pub const N: u8 = 0x02; pub const C: u8 = 0x01;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sz { B, W, L }
impl Sz {
    #[inline(always)] fn bits(self) -> u32 { match self { Sz::B => 8, Sz::W => 16, Sz::L => 32 } }
    #[inline(always)] fn mask(self) -> u32 { match self { Sz::B => 0xFF, Sz::W => 0xFFFF, Sz::L => 0xFFFF_FFFF } }
    #[inline(always)] fn sign(self) -> u32 { 1 << (self.bits() - 1) }
    #[inline(always)] fn bytes(self) -> u32 { self.bits() / 8 }
    fn from_row(op: u8) -> Sz { match (op >> 4) & 3 { 0 => Sz::B, 1 => Sz::W, _ => Sz::L } }
}

#[derive(Clone, Copy, PartialEq)]
enum Opnd { M(u32), R(u8) }

crate::snap_struct!(Cpu { regs, pc, sr, f2, halted });
#[derive(Clone)]
pub struct Cpu {
    /// banks 0-3 of XWA, XBC, XDE, XHL (index bank * 4 + reg), then XIX, XIY, XIZ, XSP
    pub regs: [u32; 20],
    pub pc: u32,
    pub sr: u16,
    pub f2: u8,
    pub halted: bool,
    /// the first opcode byte of the current instruction (block moves and MUL look at it)
    last_first: u8,
}
impl Default for Cpu { fn default() -> Cpu { Cpu::new() } }

const SHORT_B: [u8; 8] = [0xE1, 0xE0, 0xE5, 0xE4, 0xE9, 0xE8, 0xED, 0xEC];

impl Cpu {
    pub fn new() -> Cpu { Cpu { regs: [0; 20], pc: 0xFFFFFE, sr: 0xF800, f2: 0, halted: false, last_first: 0 } }

    // ---- status
    #[inline(always)] pub fn f(&self) -> u8 { self.sr as u8 }
    #[inline(always)] fn set_f(&mut self, f: u8) { self.sr = (self.sr & 0xFF00) | f as u16; }
    #[inline(always)] pub fn rfp(&self) -> usize { ((self.sr >> 8) & 3) as usize }
    pub fn set_rfp(&mut self, r: u16) { self.sr = (self.sr & 0xF8FF) | (r & 3) << 8; }
    pub fn iff(&self) -> u8 { let i = ((self.sr >> 12) & 7) as u8; if i == 1 { 0 } else { i } }
    pub fn set_iff(&mut self, i: u8) { self.sr = (self.sr & 0x8FFF) | ((i & 7) as u16) << 12; }
    #[inline(always)] fn flag(&self, m: u8) -> bool { self.sr as u8 & m != 0 }
    #[inline(always)] fn put(&mut self, m: u8, on: bool) { if on { self.sr |= m as u16; } else { self.sr &= !(m as u16); } }

    // ---- registers by code
    fn idx(&self, code: u8) -> Option<usize> {
        match code {
            0x00..=0x3F => Some(((code >> 4) & 3) as usize * 4 + ((code >> 2) & 3) as usize),
            0xD0..=0xDF => { let r = self.rfp(); if r == 0 { None } else { Some((r - 1) * 4 + ((code >> 2) & 3) as usize) } }
            0xE0..=0xEF => Some(self.rfp() * 4 + ((code >> 2) & 3) as usize),
            0xF0..=0xFF => Some(16 + ((code >> 2) & 3) as usize),
            _ => None,
        }
    }
    pub fn reg(&self, code: u8, sz: Sz) -> u32 {
        let Some(i) = self.idx(code) else { return 0 };
        let v = self.regs[i];
        match sz { Sz::B => (v >> ((code & 3) * 8)) & 0xFF, Sz::W => (v >> ((code & 2) * 8)) & 0xFFFF, Sz::L => v }
    }
    pub fn set_reg(&mut self, code: u8, sz: Sz, val: u32) {
        let Some(i) = self.idx(code) else { return };
        let v = &mut self.regs[i];
        match sz {
            Sz::B => { let s = (code & 3) as u32 * 8; *v = (*v & !(0xFF << s)) | (val & 0xFF) << s; }
            Sz::W => { let s = (code & 2) as u32 * 8; *v = (*v & !(0xFFFF << s)) | (val & 0xFFFF) << s; }
            Sz::L => *v = val,
        }
    }
    fn short(r: u8, sz: Sz) -> u8 { if sz == Sz::B { SHORT_B[(r & 7) as usize] } else { 0xE0 + (r & 7) * 4 } }
    /// XWA..XSP of the current bank by the 3-bit field.
    #[inline(always)] fn xr(&self, r: u8) -> u32 { self.reg(0xE0 + (r & 7) * 4, Sz::L) }
    #[inline(always)] fn set_xr(&mut self, r: u8, v: u32) { self.set_reg(0xE0 + (r & 7) * 4, Sz::L, v) }
    pub fn xsp(&self) -> u32 { self.regs[19] }
    pub fn set_xsp(&mut self, v: u32) { self.regs[19] = v; }
    fn a(&self) -> u8 { self.reg(0xE0, Sz::B) as u8 }
    fn set_a(&mut self, v: u8) { self.set_reg(0xE0, Sz::B, v as u32) }

    // ---- memory helpers
    fn fetch8<M: Bus>(&mut self, bus: &mut M) -> u8 { let v = bus.read8(self.pc & 0xFFFFFF); self.pc = self.pc.wrapping_add(1); v }
    fn fetch16<M: Bus>(&mut self, bus: &mut M) -> u16 { let lo = self.fetch8(bus) as u16; lo | (self.fetch8(bus) as u16) << 8 }
    fn fetch24<M: Bus>(&mut self, bus: &mut M) -> u32 { let lo = self.fetch16(bus) as u32; lo | (self.fetch8(bus) as u32) << 16 }
    fn fetch32<M: Bus>(&mut self, bus: &mut M) -> u32 { let lo = self.fetch16(bus) as u32; lo | (self.fetch16(bus) as u32) << 16 }
    fn fetch_sz<M: Bus>(&mut self, bus: &mut M, sz: Sz) -> u32 { match sz { Sz::B => self.fetch8(bus) as u32, Sz::W => self.fetch16(bus) as u32, Sz::L => self.fetch32(bus) } }
    fn load<M: Bus>(&mut self, bus: &mut M, a: u32, sz: Sz) -> u32 { let a = a & 0xFFFFFF; match sz { Sz::B => bus.read8(a) as u32, Sz::W => bus.read16(a) as u32, Sz::L => bus.read32(a) } }
    fn store<M: Bus>(&mut self, bus: &mut M, a: u32, sz: Sz, v: u32) { let a = a & 0xFFFFFF; match sz { Sz::B => bus.write8(a, v as u8), Sz::W => bus.write16(a, v as u16), Sz::L => bus.write32(a, v) } }
    pub fn push<M: Bus>(&mut self, bus: &mut M, sz: Sz, v: u32) { let sp = self.xsp().wrapping_sub(sz.bytes()); self.set_xsp(sp); self.store(bus, sp, sz, v); }
    pub fn pop<M: Bus>(&mut self, bus: &mut M, sz: Sz) -> u32 { let sp = self.xsp(); let v = self.load(bus, sp, sz); self.set_xsp(sp.wrapping_add(sz.bytes())); v }
    fn get<M: Bus>(&mut self, bus: &mut M, o: Opnd, sz: Sz) -> u32 { match o { Opnd::M(a) => self.load(bus, a, sz), Opnd::R(c) => self.reg(c, sz) } }
    fn set<M: Bus>(&mut self, bus: &mut M, o: Opnd, sz: Sz, v: u32) { match o { Opnd::M(a) => self.store(bus, a, sz, v), Opnd::R(c) => self.set_reg(c, sz, v) } }

    /// An interrupt: pushes PC and SR, raises the mask to `level + 1`, jumps to `vector`.
    pub fn interrupt<M: Bus>(&mut self, bus: &mut M, vector: u32, level: u8) {
        self.halted = false;
        self.push(bus, Sz::L, self.pc);
        self.push(bus, Sz::W, self.sr as u32);
        self.set_iff(if level < 7 { level + 1 } else { 7 });
        self.pc = vector & 0xFFFFFF;
    }

    // ---- flags
    #[inline(always)]
    fn sz_flags(&mut self, v: u32, sz: Sz) { self.put(S, v & sz.sign() != 0); self.put(Z, v & sz.mask() == 0); }
    fn parity_flag(&mut self, v: u32, sz: Sz) { if sz != Sz::L { self.put(V, (v & sz.mask()).count_ones() % 2 == 0); } }
    fn add(&mut self, a: u32, b: u32, carry: bool, sz: Sz) -> u32 {
        let c = carry as u64;
        let r = a as u64 + b as u64 + c;
        let res = (r as u32) & sz.mask();
        self.sz_flags(res, sz);
        self.put(H, ((a & 0xF) + (b & 0xF) + c as u32) > 0xF);
        self.put(V, !(a ^ b) & (a ^ res) & sz.sign() != 0);
        self.put(N, false);
        self.put(C, r > sz.mask() as u64);
        res
    }
    fn sub(&mut self, a: u32, b: u32, carry: bool, sz: Sz) -> u32 {
        let c = carry as u64;
        let r = (a as u64).wrapping_sub(b as u64).wrapping_sub(c);
        let res = (r as u32) & sz.mask();
        self.sz_flags(res, sz);
        self.put(H, (a & 0xF).wrapping_sub(b & 0xF).wrapping_sub(c as u32) > 0xF);
        self.put(V, (a ^ b) & (a ^ res) & sz.sign() != 0);
        self.put(N, true);
        self.put(C, (a as u64) < b as u64 + c);
        res
    }
    fn logic(&mut self, r: u32, sz: Sz, h: bool) -> u32 {
        let r = r & sz.mask();
        self.sz_flags(r, sz); self.put(H, h); self.put(N, false); self.put(C, false); self.parity_flag(r, sz);
        r
    }
    fn inc_flags(&mut self, old: u32, res: u32, sz: Sz) {
        self.sz_flags(res, sz); self.put(H, (old & 0xF) + 1 > 0xF); self.put(V, old & sz.sign() == 0 && res & sz.sign() != 0); self.put(N, false);
    }
    fn dec_flags(&mut self, old: u32, res: u32, sz: Sz) {
        self.sz_flags(res, sz); self.put(H, old & 0xF == 0); self.put(V, old & sz.sign() != 0 && res & sz.sign() == 0); self.put(N, true);
    }
    pub fn cond(&self, cc: u8) -> bool {
        let (s, z, v, c) = (self.flag(S), self.flag(Z), self.flag(V), self.flag(C));
        match cc & 0xF {
            0 => false, 1 => s ^ v, 2 => z | (s ^ v), 3 => c | z, 4 => v, 5 => s, 6 => z, 7 => c,
            8 => true, 9 => !(s ^ v), 10 => !(z | (s ^ v)), 11 => !(c | z), 12 => !v, 13 => !s, 14 => !z, _ => !c,
        }
    }

    /// Rotates and shifts: `kind` 0 RLC, 1 RRC, 2 RL, 3 RR, 4 SLA, 5 SRA, 6 SLL, 7 SRL.
    fn shift(&mut self, kind: u8, mut v: u32, count: u32, sz: Sz) -> u32 {
        let n = if count == 0 { 16 } else { count };
        let (bits, mask, sign) = (sz.bits(), sz.mask(), sz.sign());
        v &= mask;
        for _ in 0..n {
            match kind {
                0 => { let c = v & sign != 0; v = ((v << 1) | c as u32) & mask; self.put(C, c); }
                1 => { let c = v & 1 != 0; v = (v >> 1) | if c { sign } else { 0 }; self.put(C, c); }
                2 => { let c = v & sign != 0; v = ((v << 1) | self.flag(C) as u32) & mask; self.put(C, c); }
                3 => { let c = v & 1 != 0; v = (v >> 1) | if self.flag(C) { sign } else { 0 }; self.put(C, c); }
                4 => { let c = v & sign != 0; v = (v << 1) & mask; self.put(C, c); }
                5 => { let c = v & 1 != 0; v = (v >> 1) | (v & sign); self.put(C, c); }
                6 => { let c = v & sign != 0; v = (v << 1) & mask; self.put(C, c); }
                _ => { let c = v & 1 != 0; v >>= 1; self.put(C, c); }
            }
        }
        let _ = bits;
        self.sz_flags(v, sz); self.put(H, false); self.put(N, false); self.parity_flag(v, sz);
        v
    }
    fn daa(&mut self, v: u8) -> u8 {
        let (c, h, n) = (self.flag(C), self.flag(H), self.flag(N));
        let mut adj = 0u8;
        let mut carry = c;
        if h || (v & 0xF) > 9 { adj |= 6; }
        if c || v > 0x99 { adj |= 0x60; carry = true; }
        let r = if n { v.wrapping_sub(adj) } else { v.wrapping_add(adj) };
        self.put(C, carry);
        self.put(H, if n { h && (v & 0xF) < 6 } else { (v & 0xF) + (adj & 0xF) > 0xF });
        self.sz_flags(r as u32, Sz::B); self.parity_flag(r as u32, Sz::B);
        r
    }
    /// MUL / DIV target: the 3-bit field names a word register (byte source) or a long one (word source).
    fn rr_target(r: u8, sz: Sz) -> Option<u8> {
        match sz {
            Sz::B => match r & 7 { 1 => Some(0xE0), 3 => Some(0xE4), 5 => Some(0xE8), 7 => Some(0xEC), _ => None },
            Sz::W => Some(0xE0 + (r & 7) * 4),
            Sz::L => None,
        }
    }
    fn div(&mut self, target: u8, divisor: u32, signed: bool, sz: Sz) {
        let tsz = if sz == Sz::B { Sz::W } else { Sz::L };
        let val = self.reg(target, tsz);
        let half = sz.bits();
        let dmask = sz.mask();
        if divisor & dmask == 0 {
            self.put(V, true);
            let r = ((val << half) | ((val >> half) ^ dmask)) & tsz.mask();
            self.set_reg(target, tsz, r);
            return;
        }
        let (quo, rem): (u32, u32) = if signed {
            let d = if sz == Sz::B { divisor as u8 as i8 as i64 } else { divisor as u16 as i16 as i64 };
            let v = if sz == Sz::B { val as u16 as i16 as i64 } else { val as i32 as i64 };
            let q = v / d; let r = v % d;
            self.put(V, q > dmask as i64 || q < -(dmask as i64) - 1);
            (q as u32, r as u32)
        } else {
            let q = val / (divisor & dmask); let r = val % (divisor & dmask);
            self.put(V, q > dmask);
            (q, r)
        };
        self.set_reg(target, tsz, (quo & dmask) | (rem & dmask) << half);
    }
    fn mul(&mut self, target: u8, b: u32, signed: bool, sz: Sz) {
        let tsz = if sz == Sz::B { Sz::W } else { Sz::L };
        let a = self.reg(target, tsz) & sz.mask();
        let r = if signed {
            if sz == Sz::B { (a as u8 as i8 as i32 * b as u8 as i8 as i32) as u32 } else { (a as u16 as i16 as i32 * b as u16 as i16 as i32) as u32 }
        } else { a * (b & sz.mask()) };
        self.set_reg(target, tsz, r & tsz.mask());
    }

    // ---- operand decoding
    /// The memory operand of first bytes 0x80-0xBF and 0xC0-0xF5; cycles it cost.
    fn mem_operand<M: Bus>(&mut self, bus: &mut M, op: u8) -> (u32, u32) {
        if op < 0xC0 {
            let base = self.xr(op & 7);
            if op & 8 != 0 { let d = self.fetch8(bus) as i8 as i32; return (base.wrapping_add(d as u32), 2); }
            return (base, 0);
        }
        match op & 0xF {
            0 => (self.fetch8(bus) as u32, 2),
            1 => (self.fetch16(bus) as u32, 2),
            2 => (self.fetch24(bus), 3),
            3 => {
                let m = self.fetch8(bus);
                match m {
                    0x03 => { let r32 = self.fetch8(bus); let r8 = self.fetch8(bus); let b = self.reg(r32, Sz::L); let d = self.reg(r8, Sz::B) as u8 as i8 as i32; (b.wrapping_add(d as u32), 8) }
                    0x07 => { let r32 = self.fetch8(bus); let r16 = self.fetch8(bus); let b = self.reg(r32, Sz::L); let d = self.reg(r16, Sz::W) as u16 as i16 as i32; (b.wrapping_add(d as u32), 8) }
                    0x13 => { let d = self.fetch16(bus) as i16 as i32; (self.pc.wrapping_add(d as u32), 8) }
                    _ => {
                        let b = self.reg(m & 0xFC, Sz::L);
                        if m & 3 == 1 { let d = self.fetch16(bus) as i16 as i32; (b.wrapping_add(d as u32), 5) } else { (b, 5) }
                    }
                }
            }
            4 => { let m = self.fetch8(bus); let step = [1u32, 2, 4, 0][(m & 3) as usize]; let v = self.reg(m & 0xFC, Sz::L).wrapping_sub(step); self.set_reg(m & 0xFC, Sz::L, v); (v, 3) }
            _ => { let m = self.fetch8(bus); let step = [1u32, 2, 4, 0][(m & 3) as usize]; let v = self.reg(m & 0xFC, Sz::L); self.set_reg(m & 0xFC, Sz::L, v.wrapping_add(step)); (v, 3) }
        }
    }

    /// One instruction; the cycles it took.
    pub fn step<M: Bus>(&mut self, bus: &mut M) -> u32 {
        if self.halted { return 8; }
        let op = self.fetch8(bus);
        self.last_first = op;
        match op {
            0x00..=0x7F => self.single(bus, op),
            0x80..=0xBF => {
                let (addr, extra) = self.mem_operand(bus, op);
                if op >= 0xB0 { self.dst(bus, addr) + extra } else { self.src(bus, Sz::from_row(op - 0x80), Opnd::M(addr)) + extra }
            }
            0xC0..=0xF6 => {
                let row = (op >> 4) - 0xC;
                let low = op & 0xF;
                if row == 3 {
                    if low <= 5 { let (addr, extra) = self.mem_operand(bus, op); return self.dst(bus, addr) + extra; }
                    return 4;
                }
                let sz = match row { 0 => Sz::B, 1 => Sz::W, _ => Sz::L };
                match low {
                    0..=5 => { let (addr, extra) = self.mem_operand(bus, op); self.src(bus, sz, Opnd::M(addr)) + extra }
                    6 => 4,
                    7 => { let code = self.fetch8(bus); self.regop(bus, sz, code, true) + 1 }
                    _ => self.regop(bus, sz, Self::short(op, sz), false),
                }
            }
            0xF7 => { self.fetch8(bus); let d = self.fetch8(bus) as u32; self.fetch8(bus); let v = self.fetch8(bus); self.fetch8(bus); bus.write8(d, v); 9 }
            _ => {   // SWI n
                let n = op & 7;
                match n {
                    1 => { let f = self.reg(0x31, Sz::B) & 0x1F; let v = bus.read32(0xFFFE00 + f * 4); self.push(bus, Sz::L, self.pc); self.pc = v & 0xFFFFFF; }
                    3..=6 => bus.swi(n - 3),
                    _ => {}
                }
                16
            }
        }
    }

    fn single<M: Bus>(&mut self, bus: &mut M, op: u8) -> u32 {
        match op {
            0x00 => 2,
            0x01 | 0x04 => 4,                                                  // NORMAL, MAX
            0x02 => { self.push(bus, Sz::W, self.sr as u32); 4 }
            0x03 => { self.sr = self.pop(bus, Sz::W) as u16; 6 }
            0x05 => { self.halted = true; 8 }
            0x06 => { let n = self.fetch8(bus); self.set_iff(n); 5 }
            0x07 => { self.sr = self.pop(bus, Sz::W) as u16; self.pc = self.pop(bus, Sz::L) & 0xFFFFFF; 12 }
            0x08 => { let d = self.fetch8(bus) as u32; let v = self.fetch8(bus); bus.write8(d, v); 5 }
            0x09 => { let v = self.fetch8(bus); self.push(bus, Sz::B, v as u32); 4 }
            0x0A => { let d = self.fetch8(bus) as u32; let v = self.fetch16(bus); bus.write16(d, v); 6 }
            0x0B => { let v = self.fetch16(bus); self.push(bus, Sz::W, v as u32); 5 }
            0x0C => { let r = self.rfp() as u16; self.set_rfp(r + 1); 2 }
            0x0D => { let r = self.rfp() as u16; self.set_rfp(r.wrapping_sub(1)); 2 }
            0x0E => { self.pc = self.pop(bus, Sz::L) & 0xFFFFFF; 9 }
            0x0F => { let d = self.fetch16(bus) as i16 as i32; self.pc = self.pop(bus, Sz::L) & 0xFFFFFF; let sp = self.xsp().wrapping_add(d as u32); self.set_xsp(sp); 9 }
            0x10 => { self.put(C, false); 2 }
            0x11 => { self.put(C, true); 2 }
            0x12 => { let c = self.flag(C); self.put(C, !c); 2 }
            0x13 => { let z = self.flag(Z); self.put(C, !z); 2 }
            0x14 => { self.push(bus, Sz::B, self.a() as u32); 3 }
            0x15 => { let v = self.pop(bus, Sz::B); self.set_a(v as u8); 4 }
            0x16 => { let f = self.f(); self.set_f(self.f2); self.f2 = f; 2 }
            0x17 => { let n = self.fetch8(bus); self.set_rfp(n as u16); 2 }
            0x18 => { self.push(bus, Sz::B, self.f() as u32); 3 }
            0x19 => { let v = self.pop(bus, Sz::B); self.set_f(v as u8); 4 }
            0x1A => { self.pc = self.fetch16(bus) as u32; 7 }
            0x1B => { self.pc = self.fetch24(bus); 7 }
            0x1C => { let t = self.fetch16(bus) as u32; self.push(bus, Sz::L, self.pc); self.pc = t; 12 }
            0x1D => { let t = self.fetch24(bus); self.push(bus, Sz::L, self.pc); self.pc = t; 12 }
            0x1E => { let d = self.fetch16(bus) as i16 as i32; let t = self.pc.wrapping_add(d as u32); self.push(bus, Sz::L, self.pc); self.pc = t & 0xFFFFFF; 12 }
            0x1F => { let at = self.pc.wrapping_sub(1) & 0xFFFFFF; if !bus.bios(self, at) { self.pc = self.pop(bus, Sz::L) & 0xFFFFFF; } 8 }
            0x20..=0x27 => { let v = self.fetch8(bus); self.set_reg(Self::short(op, Sz::B), Sz::B, v as u32); 2 }
            0x28..=0x2F => { let v = self.reg(Self::short(op, Sz::W), Sz::W); self.push(bus, Sz::W, v); 3 }
            0x30..=0x37 => { let v = self.fetch16(bus); self.set_reg(Self::short(op, Sz::W), Sz::W, v as u32); 3 }
            0x38..=0x3F => { let v = self.xr(op); self.push(bus, Sz::L, v); 5 }
            0x40..=0x47 => { let v = self.fetch32(bus); self.set_xr(op, v); 5 }
            0x48..=0x4F => { let v = self.pop(bus, Sz::W); self.set_reg(Self::short(op, Sz::W), Sz::W, v); 4 }
            0x58..=0x5F => { let v = self.pop(bus, Sz::L); self.set_xr(op, v); 6 }
            0x60..=0x6F => { let d = self.fetch8(bus) as i8 as i32; if self.cond(op) { self.pc = self.pc.wrapping_add(d as u32) & 0xFFFFFF; 8 } else { 4 } }
            0x70..=0x7F => { let d = self.fetch16(bus) as i16 as i32; if self.cond(op) { self.pc = self.pc.wrapping_add(d as u32) & 0xFFFFFF; 8 } else { 4 } }
            _ => 2,
        }
    }

    /// The src table: a memory operand of size `sz` and a second opcode byte.
    fn src<M: Bus>(&mut self, bus: &mut M, sz: Sz, m: Opnd) -> u32 {
        let second = self.fetch8(bus);
        let r = second & 7;
        let rc = Self::short(r, sz);
        let rsz = sz;
        match second {
            0x04 => { let v = self.get(bus, m, sz); self.push(bus, sz, v); 7 }
            0x06 | 0x07 => {   // RLD / RRD
                let a = self.a() as u32; let mem = self.get(bus, m, Sz::B);
                let (na, nm) = if second == 0x06 { ((a & 0xF0) | (mem >> 4), ((mem << 4) & 0xF0) | (a & 0xF)) } else { ((a & 0xF0) | (mem & 0xF), (mem >> 4) | ((a & 0xF) << 4)) };
                self.set_a(na as u8); self.set(bus, m, Sz::B, nm);
                self.sz_flags(na, Sz::B); self.parity_flag(na, Sz::B); self.put(H, false); self.put(N, false);
                12
            }
            0x10..=0x13 => self.block_ld(bus, sz, second, m),
            0x14..=0x17 => self.block_cp(bus, sz, second, m),
            0x19 => { let d = self.fetch16(bus) as u32; let v = self.get(bus, m, sz); self.store(bus, d, sz, v); 8 }
            0x20..=0x27 => { let v = self.get(bus, m, sz); self.set_reg(rc, rsz, v); 4 }
            0x30..=0x37 => { let a = self.get(bus, m, sz); let b = self.reg(rc, rsz); self.set(bus, m, sz, b); self.set_reg(rc, rsz, a); 6 }
            0x38..=0x3F => {
                let imm = self.fetch_sz(bus, sz); let a = self.get(bus, m, sz);
                let res = self.alu(second & 7, a, imm, sz);
                if second != 0x3F { self.set(bus, m, sz, res); }
                7
            }
            0x40..=0x5F => {
                let Some(t) = Self::rr_target(r, sz) else { return 8 };
                let v = self.get(bus, m, sz);
                match (second >> 3) & 3 { 0 => self.mul(t, v, false, sz), 1 => self.mul(t, v, true, sz), 2 => self.div(t, v, false, sz), _ => self.div(t, v, true, sz) }
                if second < 0x50 { 18 } else { 22 }
            }
            0x60..=0x6F => {
                let n = if r == 0 { 8 } else { r as u32 };
                let old = self.get(bus, m, sz);
                let res = if second < 0x68 { old.wrapping_add(n) } else { old.wrapping_sub(n) } & sz.mask();
                if second < 0x68 { self.inc_flags(old, res, sz); } else { self.dec_flags(old, res, sz); }
                self.set(bus, m, sz, res);
                6
            }
            0x78..=0x7F => { let v = self.get(bus, m, sz); let res = self.shift(second & 7, v, 1, sz); self.set(bus, m, sz, res); 8 }
            0x80..=0xFF => {
                let kind = (second >> 4) - 8;
                let v = self.get(bus, m, sz);
                if second & 8 == 0 {
                    let a = self.reg(rc, rsz);
                    let res = self.alu(kind, a, v, sz);
                    if kind != 7 { self.set_reg(rc, rsz, res); }
                    4
                } else {
                    let b = self.reg(rc, rsz);
                    let res = self.alu(kind, v, b, sz);
                    if kind != 7 { self.set(bus, m, sz, res); }
                    6
                }
            }
            _ => 4,
        }
    }
    /// ADD ADC SUB SBC AND XOR OR CP by kind 0..7.
    fn alu(&mut self, kind: u8, a: u32, b: u32, sz: Sz) -> u32 {
        match kind {
            0 => self.add(a, b, false, sz),
            1 => { let c = self.flag(C); self.add(a, b, c, sz) }
            2 => self.sub(a, b, false, sz),
            3 => { let c = self.flag(C); self.sub(a, b, c, sz) }
            4 => self.logic(a & b, sz, true),
            5 => self.logic(a ^ b, sz, false),
            6 => self.logic(a | b, sz, false),
            _ => self.sub(a, b, false, sz),
        }
    }
    fn block_ld<M: Bus>(&mut self, bus: &mut M, sz: Sz, second: u8, m: Opnd) -> u32 {
        let (dst, src) = if matches!(m, Opnd::M(_)) && self.last_first & 0xF == 5 { (0xF0u8, 0xF4u8) } else { (0xE8, 0xEC) };
        let step = sz.bytes();
        let mut cycles = 10;
        loop {
            let s = self.reg(src, Sz::L); let d = self.reg(dst, Sz::L);
            let v = self.load(bus, s, sz); self.store(bus, d, sz, v);
            if second & 2 == 0 { self.set_reg(src, Sz::L, s.wrapping_add(step)); self.set_reg(dst, Sz::L, d.wrapping_add(step)); }
            else { self.set_reg(src, Sz::L, s.wrapping_sub(step)); self.set_reg(dst, Sz::L, d.wrapping_sub(step)); }
            let bc = self.reg(0xE4, Sz::W).wrapping_sub(1) & 0xFFFF;
            self.set_reg(0xE4, Sz::W, bc);
            self.put(V, bc != 0); self.put(H, false); self.put(N, false);
            if second & 1 == 0 || bc == 0 { break; }
            cycles += 14;
        }
        cycles
    }
    fn block_cp<M: Bus>(&mut self, bus: &mut M, sz: Sz, second: u8, _m: Opnd) -> u32 {
        let ptr = 0xE0 + (self.last_first & 7) * 4;
        let step = sz.bytes();
        let mut cycles = 8;
        loop {
            let p = self.reg(ptr, Sz::L);
            let v = self.load(bus, p, sz);
            let a = self.reg(0xE0, sz);
            self.sub(a, v, false, sz);
            self.set_reg(ptr, Sz::L, if second & 2 == 0 { p.wrapping_add(step) } else { p.wrapping_sub(step) });
            let bc = self.reg(0xE4, Sz::W).wrapping_sub(1) & 0xFFFF;
            self.set_reg(0xE4, Sz::W, bc);
            self.put(V, bc != 0);
            if second & 1 == 0 || bc == 0 || self.flag(Z) { break; }
            cycles += 14;
        }
        cycles
    }

    /// The dst table: a memory address and a second opcode byte.
    fn dst<M: Bus>(&mut self, bus: &mut M, addr: u32) -> u32 {
        let second = self.fetch8(bus);
        let r = second & 7;
        match second {
            0x00 => { let v = self.fetch8(bus); bus.write8(addr & 0xFFFFFF, v); 5 }
            0x02 => { let v = self.fetch16(bus); bus.write16(addr & 0xFFFFFF, v); 6 }
            0x04 => { let v = self.pop(bus, Sz::B); self.store(bus, addr, Sz::B, v); 6 }
            0x06 => { let v = self.pop(bus, Sz::W); self.store(bus, addr, Sz::W, v); 6 }
            0x14 => { let s = self.fetch16(bus) as u32; let v = bus.read8(s); self.store(bus, addr, Sz::B, v as u32); 8 }
            0x16 => { let s = self.fetch16(bus) as u32; let v = bus.read16(s); self.store(bus, addr, Sz::W, v as u32); 8 }
            0x20..=0x27 => { self.set_reg(Self::short(r, Sz::W), Sz::W, addr & 0xFFFF); 4 }
            0x28..=0x2C => { let bit = (self.a() & 0xF) as u32; let v = self.load(bus, addr, Sz::B); self.carry_bit(second - 0x28, bit, v, |cpu, nv| cpu.store(bus, addr, Sz::B, nv)); 8 }
            0x30..=0x37 => { self.set_xr(r, addr & 0xFFFFFF); 4 }
            0x40..=0x47 => { let v = self.reg(Self::short(r, Sz::B), Sz::B); self.store(bus, addr, Sz::B, v); 4 }
            0x50..=0x57 => { let v = self.reg(Self::short(r, Sz::W), Sz::W); self.store(bus, addr, Sz::W, v); 4 }
            0x60..=0x67 => { let v = self.xr(r); self.store(bus, addr, Sz::L, v); 6 }
            0x80..=0xA7 => { let v = self.load(bus, addr, Sz::B); self.carry_bit((second - 0x80) >> 3, r as u32, v, |cpu, nv| cpu.store(bus, addr, Sz::B, nv)); 8 }
            0xA8..=0xAF => { let v = self.load(bus, addr, Sz::B); self.put(Z, v & 1 << r == 0); self.put(H, true); self.put(N, false); self.store(bus, addr, Sz::B, v | 1 << r); 10 }
            0xB0..=0xB7 => { let v = self.load(bus, addr, Sz::B); self.store(bus, addr, Sz::B, v & !(1 << r)); 8 }
            0xB8..=0xBF => { let v = self.load(bus, addr, Sz::B); self.store(bus, addr, Sz::B, v | 1 << r); 8 }
            0xC0..=0xC7 => { let v = self.load(bus, addr, Sz::B); self.store(bus, addr, Sz::B, v ^ 1 << r); 8 }
            0xC8..=0xCF => { let v = self.load(bus, addr, Sz::B); self.put(Z, v & 1 << r == 0); self.put(H, true); self.put(N, false); 8 }
            0xD0..=0xDF => { if self.cond(second) { self.pc = addr & 0xFFFFFF; 9 } else { 6 } }
            0xE0..=0xEF => { if self.cond(second) { self.push(bus, Sz::L, self.pc); self.pc = addr & 0xFFFFFF; 12 } else { 6 } }
            0xF0..=0xFF => { if self.cond(second) { self.pc = self.pop(bus, Sz::L) & 0xFFFFFF; 12 } else { 6 } }
            _ => 4,
        }
    }
    /// ANDCF ORCF XORCF LDCF STCF (kind 0..4) on bit `bit` of `v`; STCF writes back through `store`.
    fn carry_bit(&mut self, kind: u8, bit: u32, v: u32, store: impl FnOnce(&mut Cpu, u32)) {
        if bit > 15 { return; }
        let b = (v >> bit) & 1 != 0;
        let c = self.flag(C);
        match kind {
            0 => self.put(C, c & b),
            1 => self.put(C, c | b),
            2 => self.put(C, c ^ b),
            3 => self.put(C, b),
            _ => { let nv = if c { v | 1 << bit } else { v & !(1 << bit) }; store(self, nv); }
        }
    }

    /// The reg table: a register (by code) and a second opcode byte.
    fn regop<M: Bus>(&mut self, bus: &mut M, sz: Sz, code: u8, coded: bool) -> u32 {
        let second = self.fetch8(bus);
        let r = second & 7;
        let big = if sz == Sz::B { Sz::W } else { Sz::L };
        match second {
            0x03 => { let v = self.fetch_sz(bus, sz); self.set_reg(code, sz, v); 4 }
            0x04 => { let v = self.reg(code, sz); self.push(bus, sz, v); 5 }
            0x05 => { let v = self.pop(bus, sz); self.set_reg(code, sz, v); 6 }
            0x06 => { if sz != Sz::L { let v = !self.reg(code, sz) & sz.mask(); self.set_reg(code, sz, v); self.put(H, true); self.put(N, true); } 4 }
            0x07 => { if sz != Sz::L { let v = self.reg(code, sz); let res = self.sub(0, v, false, sz); self.set_reg(code, sz, res); } 5 }
            0x08..=0x0B => {
                if sz == Sz::L { return 8; }
                let imm = self.fetch_sz(bus, sz);
                let t = if coded { code & (if sz == Sz::W { !3 } else { !1 }) } else { match Self::rr_target(self.last_first, sz) { Some(t) => t, None => return 8 } };
                match second { 0x08 => self.mul(t, imm, false, sz), 0x09 => self.mul(t, imm, true, sz), 0x0A => self.div(t, imm, false, sz), _ => self.div(t, imm, true, sz) }
                18
            }
            0x0C => { let d = self.fetch16(bus) as i16 as i32; let v = self.reg(code, Sz::L); self.push(bus, Sz::L, v); let sp = self.xsp(); self.set_reg(code, Sz::L, sp); self.set_xsp(sp.wrapping_add(d as u32)); 10 }
            0x0D => { let v = self.reg(code, Sz::L); self.set_xsp(v); let p = self.pop(bus, Sz::L); self.set_reg(code, Sz::L, p); 8 }
            0x0E => { let v = self.reg(code, Sz::W); self.put(V, false); match (0..15).find(|i| v & 1 << i != 0) { Some(i) => self.set_a(i as u8), None => self.put(V, true) } 4 }
            0x0F => { let v = self.reg(code, Sz::W); self.put(V, false); match (1..16).rev().find(|i| v & 1 << i != 0) { Some(i) => self.set_a(i as u8), None => self.put(V, true) } 4 }
            0x10 => { if sz == Sz::B { let v = self.reg(code, Sz::B) as u8; let r = self.daa(v); self.set_reg(code, Sz::B, r as u32); } 6 }
            0x12 => { if sz != Sz::B { let v = self.reg(code, sz); let r = if sz == Sz::W { v & 0xFF } else { v & 0xFFFF }; self.set_reg(code, sz, r); } 4 }
            0x13 => { if sz != Sz::B { let v = self.reg(code, sz); let r = if sz == Sz::W { v as u8 as i8 as i16 as u16 as u32 } else { v as u16 as i16 as i32 as u32 }; self.set_reg(code, sz, r); } 5 }
            0x14 => { if sz != Sz::B { let v = self.reg(code, sz); if v & 1 != 0 { self.set_reg(code, sz, v.wrapping_add(1)); } } 4 }
            0x16 => { if sz == Sz::W { let v = self.reg(code, Sz::W) as u16; self.set_reg(code, Sz::W, v.reverse_bits() as u32); } 4 }
            0x19 => {
                if sz == Sz::L {
                    let de = self.reg(0xE8, Sz::L); let hl = self.reg(0xEC, Sz::L);
                    let a = bus.read16(de & 0xFFFFFF) as i16 as i32; let b = bus.read16(hl & 0xFFFFFF) as i16 as i32;
                    let old = self.reg(code, Sz::L) as i32;
                    let (r, ov) = old.overflowing_add(a.wrapping_mul(b));
                    self.set_reg(code, Sz::L, r as u32); self.set_reg(0xEC, Sz::L, hl.wrapping_sub(2));
                    self.sz_flags(r as u32, Sz::L); self.put(V, ov);
                }
                31
            }
            0x1C => {
                let d = self.fetch8(bus) as i8 as i32;
                if sz == Sz::L { return 7; }
                let v = self.reg(code, sz).wrapping_sub(1) & sz.mask();
                self.set_reg(code, sz, v);
                if v != 0 { self.pc = self.pc.wrapping_add(d as u32) & 0xFFFFFF; 11 } else { 7 }
            }
            0x20..=0x24 => { let bit = self.fetch8(bus) as u32 & 0xF; let v = self.reg(code, sz); self.carry_bit(second - 0x20, bit, v, |cpu, nv| cpu.set_reg(code, sz, nv)); 4 }
            0x28..=0x2C => { let bit = (self.a() & 0xF) as u32; let v = self.reg(code, sz); self.carry_bit(second - 0x28, bit, v, |cpu, nv| cpu.set_reg(code, sz, nv)); 4 }
            0x2E => { let cr = self.fetch8(bus); let v = self.reg(code, sz); bus.cr_write(cr, sz, v); 8 }
            0x2F => { let cr = self.fetch8(bus); let v = bus.cr_read(cr, sz); self.set_reg(code, sz, v); 8 }
            0x30..=0x34 => {
                let bit = self.fetch8(bus) as u32 & 0xF;
                let v = self.reg(code, sz);
                match second {
                    0x30 => self.set_reg(code, sz, v & !(1 << bit)),
                    0x31 => self.set_reg(code, sz, v | 1 << bit),
                    0x32 => self.set_reg(code, sz, v ^ 1 << bit),
                    0x33 => { self.put(Z, v & 1 << bit == 0); self.put(H, true); self.put(N, false); }
                    _ => { self.put(Z, v & 1 << bit == 0); self.put(H, true); self.put(N, false); self.set_reg(code, sz, v | 1 << bit); }
                }
                4
            }
            0x38..=0x3A | 0x3C..=0x3E => {
                let d = self.fetch16(bus) as u32;
                if sz == Sz::W {
                    let n = 1u32 << (second & 3);
                    let num = d.wrapping_add(n);
                    let v = self.reg(code, Sz::W);
                    if num != 0 {
                        let r = if second < 0x3C { if v % num == num - n { v.wrapping_sub(num - n) } else { v.wrapping_add(n) } }
                                else if v % num == 0 { v.wrapping_add(num - n) } else { v.wrapping_sub(n) };
                        self.set_reg(code, Sz::W, r & 0xFFFF);
                    }
                }
                8
            }
            0x40..=0x5F => {
                let Some(t) = Self::rr_target(r, sz) else { return 8 };
                let v = self.reg(code, sz);
                match (second >> 3) & 3 { 0 => self.mul(t, v, false, sz), 1 => self.mul(t, v, true, sz), 2 => self.div(t, v, false, sz), _ => self.div(t, v, true, sz) }
                if second < 0x50 { 18 } else { 22 }
            }
            0x60..=0x6F => {
                let n = if r == 0 { 8 } else { r as u32 };
                let old = self.reg(code, sz);
                let res = if second < 0x68 { old.wrapping_add(n) } else { old.wrapping_sub(n) } & sz.mask();
                if sz == Sz::B { if second < 0x68 { self.inc_flags(old, res, sz); } else { self.dec_flags(old, res, sz); } }
                self.set_reg(code, sz, res);
                4
            }
            0x70..=0x7F => { if sz != Sz::L { let v = self.cond(second) as u32; self.set_reg(code, sz, v); } 6 }
            0x88..=0x8F => { let v = self.reg(code, sz); self.set_reg(Self::short(r, sz), sz, v); 4 }
            0x98..=0x9F => { let v = self.reg(Self::short(r, sz), sz); self.set_reg(code, sz, v); 4 }
            0xA8..=0xAF => { self.set_reg(code, sz, r as u32); 4 }
            0xB8..=0xBF => { if sz != Sz::L { let rc = Self::short(r, sz); let a = self.reg(code, sz); let b = self.reg(rc, sz); self.set_reg(code, sz, b); self.set_reg(rc, sz, a); } 5 }
            0xC8..=0xCF => { let imm = self.fetch_sz(bus, sz); let a = self.reg(code, sz); let res = self.alu(second & 7, a, imm, sz); if second != 0xCF { self.set_reg(code, sz, res); } 4 }
            0xD8..=0xDF => { let a = self.reg(code, sz); self.sub(a, r as u32, false, sz); 4 }
            0xE8..=0xEF => { let n = self.fetch8(bus) as u32 & 0xF; let v = self.reg(code, sz); let res = self.shift(second & 7, v, n, sz); self.set_reg(code, sz, res); 6 + 2 * if n == 0 { 16 } else { n } }
            0xF8..=0xFF => { let n = (self.a() & 0xF) as u32; let v = self.reg(code, sz); let res = self.shift(second & 7, v, n, sz); self.set_reg(code, sz, res); 6 + 2 * if n == 0 { 16 } else { n } }
            0x80..=0x87 | 0x90..=0x97 | 0xA0..=0xA7 | 0xB0..=0xB7 | 0xC0..=0xC7 | 0xD0..=0xD7 | 0xE0..=0xE7 | 0xF0..=0xF7 => {
                let kind = (second >> 4) - 8;
                let rc = Self::short(r, sz);
                let a = self.reg(rc, sz); let b = self.reg(code, sz);
                let res = self.alu(kind, a, b, sz);
                if kind != 7 { self.set_reg(rc, sz, res); }
                4
            }
            _ => { let _ = big; 4 }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;

    struct Mem(Vec<u8>);
    impl Bus for Mem {
        fn read8(&mut self, a: u32) -> u8 { self.0[(a & 0xFFFF) as usize] }
        fn write8(&mut self, a: u32, v: u8) { self.0[(a & 0xFFFF) as usize] = v; }
    }
    fn run(code: &[u8], steps: usize) -> (Cpu, Mem) {
        let mut m = Mem(vec![0; 0x10000]);
        m.0[..code.len()].copy_from_slice(code);
        let mut cpu = Cpu::new();
        cpu.pc = 0; cpu.sr = 0x0000; cpu.set_xsp(0xF000);
        for _ in 0..steps { cpu.step(&mut m); }
        (cpu, m)
    }

    #[test]
    fn bytes_and_flags() {
        // LD A,#$50 ; ADD A,#$50 -> $A0, V and S set, C clear ; CP A,#3 -> C clear, N set
        let (cpu, _) = run(&[0x21, 0x50, 0xC9, 0xC8, 0x50], 2);
        assert_eq!(cpu.reg(0xE0, Sz::B), 0xA0); assert!(cpu.flag(V) && cpu.flag(S) && !cpu.flag(C));
        let (cpu, _) = run(&[0x21, 0x02, 0xC9, 0xCF, 0x03], 2);
        assert!(cpu.flag(C) && cpu.flag(N) && cpu.flag(S));
        // LD XWA,#$12345678 ; LD XBC,#1 ; ADD XWA,XBC
        let (cpu, _) = run(&[0x40, 0x78, 0x56, 0x34, 0x12, 0x41, 0x01, 0, 0, 0, 0xE9, 0x80], 3);
        assert_eq!(cpu.reg(0xE0, Sz::L), 0x12345679);
        // MUL WA,#$10 with A = $34 -> $340 ; DIV WA,#7 -> quotient $76, remainder 6
        let (cpu, _) = run(&[0x30, 0x34, 0x12, 0xC9, 0x08, 0x10, 0xC9, 0x0A, 0x07], 3);
        assert_eq!(cpu.reg(0xE0, Sz::W), 0x0676);
        // DAA: $19 + $01 = $1A -> $20
        let (cpu, _) = run(&[0x21, 0x19, 0xC9, 0xC8, 0x01, 0xC9, 0x10], 3);
        assert_eq!(cpu.reg(0xE0, Sz::B), 0x20);
    }

    #[test]
    fn memory_and_blocks() {
        // LD ($1000),#$5A ; LD A,($1000) ; LD WA,#$BEEF ; LD ($1002),WA ; LD BC,($1002)
        let (cpu, m) = run(&[0xF1, 0x00, 0x10, 0x00, 0x5A, 0xC1, 0x00, 0x10, 0x21, 0x30, 0xEF, 0xBE, 0xF1, 0x02, 0x10, 0x50, 0xD1, 0x02, 0x10, 0x21], 5);
        assert_eq!(m.0[0x1000], 0x5A); assert_eq!(cpu.reg(0xE4, Sz::W), 0xBEEF);
        // LD XDE,#$2000 ; LD XHL,#$1000 ; LD BC,#4 ; LDIR ; then (XHL+2) addressing: LD A,(XHL+$FE) reads $1100-2+... keep simple
        let mut code = vec![0x42, 0x00, 0x20, 0, 0, 0x43, 0x00, 0x10, 0, 0, 0x31, 0x04, 0x00, 0x83, 0x11];
        code.resize(0x1000, 0);
        let mut m = Mem(vec![0; 0x10000]);
        m.0[..code.len()].copy_from_slice(&code);
        m.0[0x1000..0x1004].copy_from_slice(&[1, 2, 3, 4]);
        let mut cpu = Cpu::new(); cpu.pc = 0; cpu.sr = 0; cpu.set_xsp(0xF000);
        for _ in 0..4 { cpu.step(&mut m); }
        assert_eq!(&m.0[0x2000..0x2004], &[1, 2, 3, 4]); assert_eq!(cpu.reg(0xE4, Sz::W), 0); assert_eq!(cpu.reg(0xEC, Sz::L), 0x1004);
        // pre-decrement store and post-increment load: LD XIX,#$3004 ; LD A,#$77 ; LD (-XIX),A ; LD B,(XIX+)
        let (cpu, m) = run(&[0x44, 0x04, 0x30, 0, 0, 0x21, 0x77, 0xF4, 0xF0, 0x41, 0xC5, 0xF0, 0x22], 4);
        assert_eq!(m.0[0x3003], 0x77); assert_eq!(cpu.reg(0xE5, Sz::B), 0x77); assert_eq!(cpu.reg(0xF0, Sz::L), 0x3004);
    }

    #[test]
    fn flow_and_interrupts() {
        // CALL $0100 ; at $100: LD A,#7 ; RET  -> pc back at 3, A = 7, stack restored
        let mut code = vec![0u8; 0x200];
        code[..3].copy_from_slice(&[0x1C, 0x00, 0x01]);
        code[0x100..0x103].copy_from_slice(&[0x21, 0x07, 0x0E]);
        let (cpu, _) = run(&code, 3);
        assert_eq!(cpu.pc, 3); assert_eq!(cpu.reg(0xE0, Sz::B), 7); assert_eq!(cpu.xsp(), 0xF000);
        // LD B,#3 ; loop: INC 1,A ; DJNZ B,loop -> A = 3
        let (cpu, _) = run(&[0x22, 0x03, 0xC9, 0x61, 0xCA, 0x1C, 0xFB], 7);
        assert_eq!(cpu.reg(0xE0, Sz::B), 3); assert_eq!(cpu.reg(0xE5, Sz::B), 0);
        // JR Z skips LD A,#9 after CP A,#2 with A = 2
        let (cpu, _) = run(&[0x21, 0x02, 0xC9, 0xCF, 0x02, 0x66, 0x02, 0x21, 0x09, 0x00], 4);
        assert_eq!(cpu.reg(0xE0, Sz::B), 2);
        // an interrupt to $300 at level 4, then RETI
        let mut m = Mem(vec![0; 0x10000]);
        m.0[0x300] = 0x07;
        let mut cpu = Cpu::new(); cpu.pc = 0x10; cpu.sr = 0x0000; cpu.set_xsp(0xF000);
        cpu.interrupt(&mut m, 0x300, 4);
        assert_eq!(cpu.pc, 0x300); assert_eq!(cpu.iff(), 5); assert_eq!(cpu.xsp(), 0xF000 - 6);
        cpu.step(&mut m);
        assert_eq!(cpu.pc, 0x10); assert_eq!(cpu.sr, 0); assert_eq!(cpu.xsp(), 0xF000);
        // SWI 1 goes through the table at $FFFE00 (here mirrored at $FE00): LD W3? use bank 3 via LDF 3 ; LD W,#2 ; LDF 0 ; SWI 1
        let mut m = Mem(vec![0; 0x10000]);
        m.0[0xFE08..0xFE0C].copy_from_slice(&0x1234u32.to_le_bytes());
        m.0[..7].copy_from_slice(&[0x17, 0x03, 0x20, 0x02, 0x17, 0x00, 0xF9]);
        let mut cpu = Cpu::new(); cpu.pc = 0; cpu.sr = 0; cpu.set_xsp(0xF000);
        for _ in 0..4 { cpu.step(&mut m); }
        assert_eq!(cpu.pc, 0x1234); assert_eq!(cpu.reg(0x31, Sz::B), 2);
    }
}
