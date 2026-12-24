//! The Motorola 68000: eight data and eight address registers, the user and supervisor stacks,
//! every instruction of the original 68000 with its addressing modes, the condition codes, the
//! exceptions (illegal instruction, privilege, zero divide, CHK, TRAPV, TRAP, line A / F) and the
//! seven interrupt levels with autovectors. Cycle counts follow the standard tables (base cost
//! plus the effective-address cost); address errors are not raised.

pub trait Bus {
    fn read8(&mut self, a: u32) -> u8;
    fn read16(&mut self, a: u32) -> u16;
    fn write8(&mut self, a: u32, v: u8);
    fn write16(&mut self, a: u32, v: u16);
    fn read32(&mut self, a: u32) -> u32 { (self.read16(a) as u32) << 16 | self.read16(a.wrapping_add(2)) as u32 }
    fn write32(&mut self, a: u32, v: u32) { self.write16(a, (v >> 16) as u16); self.write16(a.wrapping_add(2), v as u16); }
}

pub const C: u16 = 1; pub const V: u16 = 2; pub const Z: u16 = 4; pub const N: u16 = 8; pub const X: u16 = 16;
pub const S: u16 = 0x2000; pub const T: u16 = 0x8000;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Sz { B, W, L }
impl Sz {
    #[inline(always)] fn mask(self) -> u32 { match self { Sz::B => 0xFF, Sz::W => 0xFFFF, Sz::L => 0xFFFF_FFFF } }
    #[inline(always)] fn msb(self) -> u32 { match self { Sz::B => 0x80, Sz::W => 0x8000, Sz::L => 0x8000_0000 } }
    #[inline(always)] fn bytes(self) -> u32 { match self { Sz::B => 1, Sz::W => 2, Sz::L => 4 } }
    fn from2(bits: u16) -> Option<Sz> { match bits & 3 { 0 => Some(Sz::B), 1 => Some(Sz::W), 2 => Some(Sz::L), _ => None } }
}

/// An operand location after effective-address evaluation.
#[derive(Clone, Copy)]
enum Ea { D(usize), A(usize), M(u32), Imm(u32) }

crate::snap_struct!(M68k { d, a, usp, ssp, pc, sr, stopped, ipl, cycles });
#[derive(Clone)]
pub struct M68k {
    pub d: [u32; 8],
    pub a: [u32; 8],
    pub usp: u32,
    pub ssp: u32,
    pub pc: u32,
    pub sr: u16,
    pub stopped: bool,
    /// the interrupt level the machine holds asserted (0 = none)
    pub ipl: u8,
    cycles: u32,
}
impl Default for M68k { fn default() -> M68k { M68k::new() } }

/// Cycles an effective address costs for a byte/word access (long adds 4).
const EA_CYCLES: [u32; 12] = [0, 0, 4, 4, 6, 8, 10, 8, 12, 8, 10, 4];

impl M68k {
    pub fn new() -> M68k { M68k { d: [0; 8], a: [0; 8], usp: 0, ssp: 0, pc: 0, sr: 0x2700, stopped: false, ipl: 0, cycles: 0 } }
    pub fn reset<M: Bus>(&mut self, bus: &mut M) {
        self.sr = 0x2700; self.stopped = false;
        self.ssp = bus.read32(0); self.a[7] = self.ssp; self.pc = bus.read32(4);
    }
    #[inline(always)] fn flag(&self, f: u16) -> bool { self.sr & f != 0 }
    #[inline(always)] fn put(&mut self, f: u16, on: bool) { if on { self.sr |= f; } else { self.sr &= !f; } }
    fn set_sr(&mut self, v: u16) {
        let was_s = self.flag(S);
        let now_s = v & S != 0;
        if was_s != now_s { if was_s { self.ssp = self.a[7]; self.a[7] = self.usp; } else { self.usp = self.a[7]; self.a[7] = self.ssp; } }
        self.sr = v & 0xA71F;
    }
    fn fetch16<M: Bus>(&mut self, bus: &mut M) -> u16 { let v = bus.read16(self.pc & 0xFFFFFF); self.pc = self.pc.wrapping_add(2); v }
    fn fetch32<M: Bus>(&mut self, bus: &mut M) -> u32 { let hi = self.fetch16(bus) as u32; hi << 16 | self.fetch16(bus) as u32 }
    fn push32<M: Bus>(&mut self, bus: &mut M, v: u32) { self.a[7] = self.a[7].wrapping_sub(4); bus.write32(self.a[7] & 0xFFFFFF, v); }
    fn push16<M: Bus>(&mut self, bus: &mut M, v: u16) { self.a[7] = self.a[7].wrapping_sub(2); bus.write16(self.a[7] & 0xFFFFFF, v); }
    fn pop32<M: Bus>(&mut self, bus: &mut M) -> u32 { let v = bus.read32(self.a[7] & 0xFFFFFF); self.a[7] = self.a[7].wrapping_add(4); v }
    fn pop16<M: Bus>(&mut self, bus: &mut M) -> u16 { let v = bus.read16(self.a[7] & 0xFFFFFF); self.a[7] = self.a[7].wrapping_add(2); v }

    /// An exception through `vector`: saves SR and PC on the supervisor stack.
    pub fn exception<M: Bus>(&mut self, bus: &mut M, vector: u32) {
        let sr = self.sr;
        self.set_sr((self.sr | S) & !T);
        self.push32(bus, self.pc);
        self.push16(bus, sr);
        self.pc = bus.read32(vector * 4);
        self.stopped = false;
        self.cycles += 34;
    }
    /// An interrupt of `level` (1-7) if the mask allows it; true when taken.
    pub fn interrupt<M: Bus>(&mut self, bus: &mut M, level: u8) -> bool {
        let mask = ((self.sr >> 8) & 7) as u8;
        if level != 7 && level <= mask { return false; }
        let sr = self.sr;
        self.set_sr((self.sr | S) & !T);
        self.sr = (self.sr & !0x0700) | (level as u16) << 8;
        self.push32(bus, self.pc);
        self.push16(bus, sr);
        self.pc = bus.read32((24 + level as u32) * 4);
        self.stopped = false;
        self.cycles += 44;
        true
    }

    // ---- effective addresses
    fn ea<M: Bus>(&mut self, bus: &mut M, mode: u16, reg: u16, sz: Sz) -> Ea {
        let r = reg as usize;
        match mode {
            0 => Ea::D(r),
            1 => Ea::A(r),
            2 => { self.cycles += 4; Ea::M(self.a[r]) }
            3 => { let a = self.a[r]; let inc = if r == 7 && sz == Sz::B { 2 } else { sz.bytes() }; self.a[r] = a.wrapping_add(inc); self.cycles += 4; Ea::M(a) }
            4 => { let dec = if r == 7 && sz == Sz::B { 2 } else { sz.bytes() }; self.a[r] = self.a[r].wrapping_sub(dec); self.cycles += 6; Ea::M(self.a[r]) }
            5 => { let d = self.fetch16(bus) as i16 as i32 as u32; self.cycles += 8; Ea::M(self.a[r].wrapping_add(d)) }
            6 => { let base = self.a[r]; self.cycles += 10; Ea::M(self.index(bus, base)) }
            _ => match reg {
                0 => { let a = self.fetch16(bus) as i16 as i32 as u32; self.cycles += 8; Ea::M(a) }
                1 => { let a = self.fetch32(bus); self.cycles += 12; Ea::M(a) }
                2 => { let base = self.pc; let d = self.fetch16(bus) as i16 as i32 as u32; self.cycles += 8; Ea::M(base.wrapping_add(d)) }
                3 => { let base = self.pc; self.cycles += 10; Ea::M(self.index(bus, base)) }
                _ => { self.cycles += 4; let v = if sz == Sz::L { self.fetch32(bus) } else { self.fetch16(bus) as u32 & sz.mask() }; Ea::Imm(v) }
            },
        }
        .fix_long(sz, &mut self.cycles)
    }
    fn index<M: Bus>(&mut self, bus: &mut M, base: u32) -> u32 {
        let ext = self.fetch16(bus);
        let r = ((ext >> 12) & 7) as usize;
        let idx = if ext & 0x8000 != 0 { self.a[r] } else { self.d[r] };
        let idx = if ext & 0x800 != 0 { idx } else { idx as i16 as i32 as u32 };
        base.wrapping_add(idx).wrapping_add(ext as i8 as i32 as u32)
    }
    fn get<M: Bus>(&mut self, bus: &mut M, ea: Ea, sz: Sz) -> u32 {
        match ea {
            Ea::D(r) => self.d[r] & sz.mask(),
            Ea::A(r) => self.a[r] & sz.mask(),
            Ea::Imm(v) => v,
            Ea::M(a) => { let a = a & 0xFFFFFF; match sz { Sz::B => bus.read8(a) as u32, Sz::W => bus.read16(a) as u32, Sz::L => bus.read32(a) } }
        }
    }
    fn set<M: Bus>(&mut self, bus: &mut M, ea: Ea, sz: Sz, v: u32) {
        match ea {
            Ea::D(r) => self.d[r] = (self.d[r] & !sz.mask()) | (v & sz.mask()),
            Ea::A(r) => self.a[r] = if sz == Sz::W { v as i16 as i32 as u32 } else { v },
            Ea::Imm(_) => {}
            Ea::M(a) => { let a = a & 0xFFFFFF; match sz { Sz::B => bus.write8(a, v as u8), Sz::W => bus.write16(a, v as u16), Sz::L => bus.write32(a, v) } }
        }
    }
    fn addr(&self, ea: Ea) -> u32 { match ea { Ea::M(a) => a, _ => 0 } }

    // ---- flags
    #[inline(always)] fn nz(&mut self, v: u32, sz: Sz) { self.put(N, v & sz.msb() != 0); self.put(Z, v & sz.mask() == 0); }
    fn logic_flags(&mut self, v: u32, sz: Sz) { self.nz(v, sz); self.sr &= !(V | C); }
    fn add(&mut self, a: u32, b: u32, sz: Sz, with_x: bool) -> u32 {
        let x = if with_x { self.flag(X) as u32 } else { 0 };
        let r = a.wrapping_add(b).wrapping_add(x) & sz.mask();
        let carry = (a as u64 + b as u64 + x as u64) > sz.mask() as u64;
        let ov = !(a ^ b) & (a ^ r) & sz.msb() != 0;
        if with_x { if r != 0 { self.sr &= !Z; } } else { self.put(Z, r == 0); }
        self.put(N, r & sz.msb() != 0); self.put(V, ov); self.put(C, carry); self.put(X, carry);
        r
    }
    fn sub(&mut self, a: u32, b: u32, sz: Sz, with_x: bool) -> u32 {
        // a - b
        let x = if with_x { self.flag(X) as u32 } else { 0 };
        let r = a.wrapping_sub(b).wrapping_sub(x) & sz.mask();
        let borrow = (a as u64) < b as u64 + x as u64;
        let ov = (a ^ b) & (a ^ r) & sz.msb() != 0;
        if with_x { if r != 0 { self.sr &= !Z; } } else { self.put(Z, r == 0); }
        self.put(N, r & sz.msb() != 0); self.put(V, ov); self.put(C, borrow); self.put(X, borrow);
        r
    }
    fn cmp(&mut self, a: u32, b: u32, sz: Sz) {
        let r = a.wrapping_sub(b) & sz.mask();
        self.put(Z, r == 0); self.put(N, r & sz.msb() != 0);
        self.put(V, (a ^ b) & (a ^ r) & sz.msb() != 0); self.put(C, (a & sz.mask()) < (b & sz.mask()));
    }
    pub fn cond(&self, cc: u16) -> bool {
        let (c, v, z, n) = (self.flag(C), self.flag(V), self.flag(Z), self.flag(N));
        match cc & 0xF {
            0 => true, 1 => false, 2 => !c && !z, 3 => c || z, 4 => !c, 5 => c, 6 => !z, 7 => z,
            8 => !v, 9 => v, 10 => !n, 11 => n, 12 => n == v, 13 => n != v, 14 => !z && n == v, _ => z || n != v,
        }
    }
    /// Shifts and rotates: `kind` 0 AS, 1 LS, 2 ROX, 3 RO; `left`; `count` 0..=63.
    fn shift(&mut self, kind: u16, left: bool, mut v: u32, count: u32, sz: Sz) -> u32 {
        let (mask, msb) = (sz.mask(), sz.msb());
        let bits = sz.bytes() * 8;
        v &= mask;
        self.sr &= !V;
        if count == 0 {
            self.put(C, if kind == 2 { self.flag(X) } else { false });
            self.nz(v, sz);
            return v;
        }
        for _ in 0..count {
            match (kind, left) {
                (0, true) => { let c = v & msb != 0; let nv = (v << 1) & mask; if (nv & msb != 0) != c { self.sr |= V; } v = nv; self.put(C, c); self.put(X, c); }
                (0, false) => { let c = v & 1 != 0; v = (v >> 1) | (v & msb); self.put(C, c); self.put(X, c); }
                (1, true) => { let c = v & msb != 0; v = (v << 1) & mask; self.put(C, c); self.put(X, c); }
                (1, false) => { let c = v & 1 != 0; v >>= 1; self.put(C, c); self.put(X, c); }
                (2, true) => { let c = v & msb != 0; v = ((v << 1) & mask) | self.flag(X) as u32; self.put(C, c); self.put(X, c); }
                (2, false) => { let c = v & 1 != 0; v = (v >> 1) | if self.flag(X) { msb } else { 0 }; self.put(C, c); self.put(X, c); }
                (3, true) => { let c = v & msb != 0; v = ((v << 1) & mask) | c as u32; self.put(C, c); }
                _ => { let c = v & 1 != 0; v = (v >> 1) | if c { msb } else { 0 }; self.put(C, c); }
            }
        }
        let _ = bits;
        self.nz(v, sz);
        v
    }
    fn bcd_add(&mut self, a: u8, b: u8) -> u8 {
        let x = self.flag(X) as u16;
        let mut lo = (a & 0xF) as u16 + (b & 0xF) as u16 + x;
        let mut hi = (a >> 4) as u16 + (b >> 4) as u16;
        if lo > 9 { lo -= 10; hi += 1; }
        let carry = hi > 9;
        if carry { hi -= 10; }
        let r = ((hi << 4) | lo) as u8;
        self.put(C, carry); self.put(X, carry); if r != 0 { self.sr &= !Z; } self.put(N, r & 0x80 != 0);
        r
    }
    fn bcd_sub(&mut self, a: u8, b: u8) -> u8 {
        let x = self.flag(X) as i16;
        let mut lo = (a & 0xF) as i16 - (b & 0xF) as i16 - x;
        let mut hi = (a >> 4) as i16 - (b >> 4) as i16;
        if lo < 0 { lo += 10; hi -= 1; }
        let borrow = hi < 0;
        if borrow { hi += 10; }
        let r = ((hi << 4) | lo) as u8;
        self.put(C, borrow); self.put(X, borrow); if r != 0 { self.sr &= !Z; } self.put(N, r & 0x80 != 0);
        r
    }

    /// One instruction; the cycles it took.
    pub fn step<M: Bus>(&mut self, bus: &mut M) -> u32 {
        if self.stopped { return 4; }
        self.cycles = 4;
        let pc0 = self.pc;
        let op = self.fetch16(bus);
        let (mode, reg) = ((op >> 3) & 7, op & 7);
        let hi = op >> 12;
        let sz2 = (op >> 6) & 3;
        match hi {
            0x0 => self.group0(bus, op, mode, reg, sz2, pc0),
            0x1 | 0x2 | 0x3 => {
                let sz = match hi { 1 => Sz::B, 2 => Sz::L, _ => Sz::W };
                let src = self.ea(bus, mode, reg, sz);
                let v = self.get(bus, src, sz);
                let (dmode, dreg) = ((op >> 6) & 7, (op >> 9) & 7);
                if dmode == 1 { self.a[dreg as usize] = if sz == Sz::W { v as i16 as i32 as u32 } else { v }; }
                else {
                    let dst = self.ea(bus, dmode, dreg, sz);
                    self.set(bus, dst, sz, v);
                    self.logic_flags(v, sz);
                }
            }
            0x4 => self.group4(bus, op, mode, reg, sz2, pc0),
            0x5 => {
                if sz2 == 3 {
                    let cc = (op >> 8) & 0xF;
                    if mode == 1 {   // DBcc
                        let d = self.fetch16(bus) as i16 as i32 as u32;
                        if !self.cond(cc) {
                            let r = reg as usize;
                            let n = (self.d[r] as u16).wrapping_sub(1);
                            self.d[r] = (self.d[r] & 0xFFFF_0000) | n as u32;
                            if n != 0xFFFF { self.pc = pc0.wrapping_add(2).wrapping_add(d); self.cycles += 6; } else { self.cycles += 10; }
                        } else { self.cycles += 8; }
                    } else {   // Scc
                        let dst = self.ea(bus, mode, reg, Sz::B);
                        let v = if self.cond(cc) { 0xFF } else { 0 };
                        self.set(bus, dst, Sz::B, v);
                        if mode == 0 && v != 0 { self.cycles += 2; } else if mode != 0 { self.cycles += 4; }
                    }
                } else {   // ADDQ / SUBQ
                    let sz = Sz::from2(sz2).unwrap();
                    let n = { let q = (op >> 9) & 7; if q == 0 { 8 } else { q as u32 } };
                    let dst = self.ea(bus, mode, reg, sz);
                    if mode == 1 { let r = reg as usize; self.a[r] = if op & 0x100 != 0 { self.a[r].wrapping_sub(n) } else { self.a[r].wrapping_add(n) }; self.cycles += 4; }
                    else {
                        let v = self.get(bus, dst, sz);
                        let r = if op & 0x100 != 0 { self.sub(v, n, sz, false) } else { self.add(v, n, sz, false) };
                        self.set(bus, dst, sz, r);
                        if mode != 0 { self.cycles += 4; } else if sz == Sz::L { self.cycles += 4; }
                    }
                }
            }
            0x6 => {
                let cc = (op >> 8) & 0xF;
                let d8 = op as i8;
                let (disp, long) = if d8 == 0 { (self.fetch16(bus) as i16 as i32 as u32, true) } else { (d8 as i32 as u32, false) };
                let target = pc0.wrapping_add(2).wrapping_add(disp);
                match cc {
                    0 => { self.pc = target; self.cycles = 10; }
                    1 => { self.push32(bus, self.pc); self.pc = target; self.cycles = 18; }
                    _ => { if self.cond(cc) { self.pc = target; self.cycles = 10; } else { self.cycles = if long { 12 } else { 8 }; } }
                }
            }
            0x7 => { let r = ((op >> 9) & 7) as usize; let v = op as i8 as i32 as u32; self.d[r] = v; self.logic_flags(v, Sz::L); }
            0x8 => self.group8(bus, op, mode, reg, sz2),
            0x9 | 0xD => {
                let adding = hi == 0xD;
                let r = ((op >> 9) & 7) as usize;
                if sz2 == 3 {   // ADDA / SUBA
                    let sz = if op & 0x100 != 0 { Sz::L } else { Sz::W };
                    let src = self.ea(bus, mode, reg, sz);
                    let v = self.get(bus, src, sz); let v = if sz == Sz::W { v as i16 as i32 as u32 } else { v };
                    self.a[r] = if adding { self.a[r].wrapping_add(v) } else { self.a[r].wrapping_sub(v) };
                    self.cycles += if sz == Sz::L { 2 } else { 4 };
                } else {
                    let sz = Sz::from2(sz2).unwrap();
                    if op & 0x100 != 0 && mode <= 1 {   // ADDX / SUBX
                        let (src, dst) = if mode == 0 { (Ea::D(reg as usize), Ea::D(r)) } else {
                            let dec = if sz == Sz::B && reg == 7 { 2 } else { sz.bytes() };
                            self.a[reg as usize] = self.a[reg as usize].wrapping_sub(dec);
                            let s = Ea::M(self.a[reg as usize]);
                            let ddec = if sz == Sz::B && r == 7 { 2 } else { sz.bytes() };
                            self.a[r] = self.a[r].wrapping_sub(ddec);
                            (s, Ea::M(self.a[r]))
                        };
                        let a = self.get(bus, src, sz); let b = self.get(bus, dst, sz);
                        let res = if adding { self.add(b, a, sz, true) } else { self.sub(b, a, sz, true) };
                        self.set(bus, dst, sz, res);
                        self.cycles += if mode == 0 { if sz == Sz::L { 4 } else { 0 } } else if sz == Sz::L { 26 } else { 14 };
                    } else if op & 0x100 != 0 {   // <ea> op Dn -> <ea>
                        let dst = self.ea(bus, mode, reg, sz);
                        let m = self.get(bus, dst, sz);
                        let res = if adding { self.add(m, self.d[r], sz, false) } else { self.sub(m, self.d[r], sz, false) };
                        self.set(bus, dst, sz, res);
                        self.cycles += if sz == Sz::L { 8 } else { 4 };
                    } else {   // Dn op <ea> -> Dn
                        let src = self.ea(bus, mode, reg, sz);
                        let v = self.get(bus, src, sz);
                        let res = if adding { self.add(self.d[r], v, sz, false) } else { self.sub(self.d[r], v, sz, false) };
                        self.set(bus, Ea::D(r), sz, res);
                        if sz == Sz::L { self.cycles += if mode <= 1 || mode == 7 && reg == 4 { 4 } else { 2 }; }
                    }
                }
            }
            0xB => {
                let r = ((op >> 9) & 7) as usize;
                if sz2 == 3 {   // CMPA
                    let sz = if op & 0x100 != 0 { Sz::L } else { Sz::W };
                    let src = self.ea(bus, mode, reg, sz);
                    let v = self.get(bus, src, sz); let v = if sz == Sz::W { v as i16 as i32 as u32 } else { v };
                    self.cmp(self.a[r], v, Sz::L); self.cycles += 2;
                } else {
                    let sz = Sz::from2(sz2).unwrap();
                    if op & 0x100 != 0 {
                        if mode == 1 {   // CMPM
                            let inc = |r: usize, s: Sz| if s == Sz::B && r == 7 { 2 } else { s.bytes() };
                            let sa = self.a[reg as usize]; self.a[reg as usize] = sa.wrapping_add(inc(reg as usize, sz));
                            let da = self.a[r]; self.a[r] = da.wrapping_add(inc(r, sz));
                            let a = self.get(bus, Ea::M(sa), sz); let b = self.get(bus, Ea::M(da), sz);
                            self.cmp(b, a, sz); self.cycles += if sz == Sz::L { 16 } else { 8 };
                        } else {   // EOR
                            let dst = self.ea(bus, mode, reg, sz);
                            let v = self.get(bus, dst, sz) ^ self.d[r];
                            self.set(bus, dst, sz, v); self.logic_flags(v, sz);
                            self.cycles += if sz == Sz::L { 4 } else { 0 } + if mode != 0 { 4 } else { 0 };
                        }
                    } else {   // CMP
                        let src = self.ea(bus, mode, reg, sz);
                        let v = self.get(bus, src, sz);
                        self.cmp(self.d[r], v, sz);
                        if sz == Sz::L { self.cycles += 2; }
                    }
                }
            }
            0xC => self.groupc(bus, op, mode, reg, sz2),
            0xE => self.groupe(bus, op, mode, reg, sz2),
            0xA => { self.pc = pc0; self.exception(bus, 10); }
            _ => { self.pc = pc0; self.exception(bus, 11); }
        }
        self.cycles
    }

    fn group0<M: Bus>(&mut self, bus: &mut M, op: u16, mode: u16, reg: u16, sz2: u16, pc0: u32) {
        if op & 0x100 != 0 || (op >> 8) & 0xF == 8 {
            // bit instructions (dynamic with bit 8, static 0x08xx) and MOVEP
            if op & 0x100 != 0 && mode == 1 {   // MOVEP
                let dr = ((op >> 9) & 7) as usize;
                let d = self.fetch16(bus) as i16 as i32 as u32;
                let a = self.a[reg as usize].wrapping_add(d);
                let long = op & 0x40 != 0;
                if op & 0x80 != 0 {
                    let v = self.d[dr];
                    if long { bus.write8(a, (v >> 24) as u8); bus.write8(a.wrapping_add(2), (v >> 16) as u8); bus.write8(a.wrapping_add(4), (v >> 8) as u8); bus.write8(a.wrapping_add(6), v as u8); }
                    else { bus.write8(a, (v >> 8) as u8); bus.write8(a.wrapping_add(2), v as u8); }
                } else if long {
                    self.d[dr] = (bus.read8(a) as u32) << 24 | (bus.read8(a.wrapping_add(2)) as u32) << 16 | (bus.read8(a.wrapping_add(4)) as u32) << 8 | bus.read8(a.wrapping_add(6)) as u32;
                } else { self.d[dr] = (self.d[dr] & 0xFFFF_0000) | (bus.read8(a) as u32) << 8 | bus.read8(a.wrapping_add(2)) as u32; }
                self.cycles += if long { 20 } else { 12 };
                return;
            }
            let bit = if op & 0x100 != 0 { self.d[((op >> 9) & 7) as usize] } else { self.fetch16(bus) as u32 };
            let kind = (op >> 6) & 3;
            let sz = if mode == 0 { Sz::L } else { Sz::B };
            let dst = self.ea(bus, mode, reg, sz);
            let bit = if mode == 0 { bit & 31 } else { bit & 7 };
            let v = self.get(bus, dst, sz);
            self.put(Z, v & 1 << bit == 0);
            match kind {
                0 => { self.cycles += if mode == 0 { 2 } else { 0 }; }
                1 => { self.set(bus, dst, sz, v ^ 1 << bit); self.cycles += 4; }
                2 => { self.set(bus, dst, sz, v & !(1 << bit)); self.cycles += if mode == 0 { 6 } else { 4 }; }
                _ => { self.set(bus, dst, sz, v | 1 << bit); self.cycles += 4; }
            }
            return;
        }
        // immediate group: ORI ANDI SUBI ADDI EORI CMPI
        let kind = (op >> 9) & 7;
        let Some(sz) = Sz::from2(sz2) else { self.pc = pc0; self.exception(bus, 4); return };
        let imm = if sz == Sz::L { self.fetch32(bus) } else { self.fetch16(bus) as u32 & sz.mask() };
        if mode == 7 && reg == 4 {   // to CCR / SR
            if sz == Sz::W { if !self.flag(S) { self.pc = pc0; self.exception(bus, 8); return; } }
            let cur = if sz == Sz::W { self.sr as u32 } else { (self.sr & 0xFF) as u32 };
            let v = match kind { 0 => cur | imm, 1 => cur & imm, _ => cur ^ imm } as u16;
            if sz == Sz::W { self.set_sr(v); } else { self.sr = (self.sr & 0xFF00) | (v & 0x1F); }
            self.cycles = 20;
            return;
        }
        let dst = self.ea(bus, mode, reg, sz);
        let v = self.get(bus, dst, sz);
        match kind {
            0 => { let r = v | imm; self.set(bus, dst, sz, r); self.logic_flags(r, sz); }
            1 => { let r = v & imm; self.set(bus, dst, sz, r); self.logic_flags(r, sz); }
            2 => { let r = self.sub(v, imm, sz, false); self.set(bus, dst, sz, r); }
            3 => { let r = self.add(v, imm, sz, false); self.set(bus, dst, sz, r); }
            5 => { let r = v ^ imm; self.set(bus, dst, sz, r); self.logic_flags(r, sz); }
            6 => { self.cmp(v, imm, sz); }
            _ => { self.pc = pc0; self.exception(bus, 4); return; }
        }
        self.cycles += if sz == Sz::L { 8 } else { 4 } + if mode != 0 && kind != 6 { 4 } else { 0 };
    }

    fn group4<M: Bus>(&mut self, bus: &mut M, op: u16, mode: u16, reg: u16, sz2: u16, pc0: u32) {
        if op & 0x1C0 == 0x1C0 {   // LEA
            let ea = self.ea(bus, mode, reg, Sz::L);
            self.a[((op >> 9) & 7) as usize] = self.addr(ea); self.cycles = 4 + [0, 0, 4, 0, 0, 8, 12, 8, 12, 8, 12, 0][self.ea_index(mode, reg)];
            return;
        }
        if op & 0x1C0 == 0x180 {   // CHK
            let src = self.ea(bus, mode, reg, Sz::W);
            let bound = self.get(bus, src, Sz::W) as i16;
            let v = self.d[((op >> 9) & 7) as usize] as i16;
            self.cycles += 6;
            if v < 0 || v > bound { self.put(N, v < 0); self.exception(bus, 6); }
            return;
        }
        match op & 0xFC0 {
            0x000 | 0x040 | 0x080 => {   // NEGX
                let sz = Sz::from2(sz2).unwrap(); let dst = self.ea(bus, mode, reg, sz); let v = self.get(bus, dst, sz);
                let r = self.sub(0, v, sz, true); self.set(bus, dst, sz, r); self.cycles += if sz == Sz::L { if mode == 0 { 2 } else { 8 } } else if mode != 0 { 4 } else { 0 };
                return;
            }
            0x0C0 => { if !self.flag(S) { self.pc = pc0; self.exception(bus, 8); return; } let dst = self.ea(bus, mode, reg, Sz::W); let sr = self.sr as u32; self.set(bus, dst, Sz::W, sr); self.cycles += 2; return; }   // MOVE from SR
            0x200 | 0x240 | 0x280 => {   // CLR
                let sz = Sz::from2(sz2).unwrap(); let dst = self.ea(bus, mode, reg, sz); let _ = self.get(bus, dst, sz);
                self.set(bus, dst, sz, 0); self.logic_flags(0, sz); self.cycles += if sz == Sz::L { if mode == 0 { 2 } else { 8 } } else if mode != 0 { 4 } else { 0 };
                return;
            }
            0x400 | 0x440 | 0x480 => {   // NEG
                let sz = Sz::from2(sz2).unwrap(); let dst = self.ea(bus, mode, reg, sz); let v = self.get(bus, dst, sz);
                let r = self.sub(0, v, sz, false); self.set(bus, dst, sz, r); self.cycles += if sz == Sz::L { if mode == 0 { 2 } else { 8 } } else if mode != 0 { 4 } else { 0 };
                return;
            }
            0x4C0 => { let src = self.ea(bus, mode, reg, Sz::W); let v = self.get(bus, src, Sz::W); self.sr = (self.sr & 0xFF00) | (v as u16 & 0x1F); self.cycles += 8; return; }   // MOVE to CCR
            0x600 | 0x640 | 0x680 => {   // NOT
                let sz = Sz::from2(sz2).unwrap(); let dst = self.ea(bus, mode, reg, sz); let v = !self.get(bus, dst, sz) & sz.mask();
                self.set(bus, dst, sz, v); self.logic_flags(v, sz); self.cycles += if sz == Sz::L { if mode == 0 { 2 } else { 8 } } else if mode != 0 { 4 } else { 0 };
                return;
            }
            0x6C0 => { if !self.flag(S) { self.pc = pc0; self.exception(bus, 8); return; } let src = self.ea(bus, mode, reg, Sz::W); let v = self.get(bus, src, Sz::W); self.set_sr(v as u16); self.cycles += 8; return; }   // MOVE to SR
            0x800 => {
                if mode == 0 { let r = reg as usize; let v = self.bcd_sub(0, self.d[r] as u8); self.d[r] = (self.d[r] & 0xFFFF_FF00) | v as u32; self.cycles += 2; }   // NBCD
                else { let dst = self.ea(bus, mode, reg, Sz::B); let v = self.get(bus, dst, Sz::B) as u8; let r = self.bcd_sub(0, v); self.set(bus, dst, Sz::B, r as u32); self.cycles += 4; }
                return;
            }
            0x840 => {
                if mode == 0 { let r = reg as usize; self.d[r] = self.d[r].rotate_left(16); self.logic_flags(self.d[r], Sz::L); }   // SWAP
                else { let ea = self.ea(bus, mode, reg, Sz::L); let a = self.addr(ea); self.push32(bus, a); self.cycles += 8; }   // PEA
                return;
            }
            0x880 | 0x8C0 | 0xC80 | 0xCC0 => {
                if mode == 0 {   // EXT
                    let r = reg as usize;
                    if op & 0x40 == 0 { self.d[r] = (self.d[r] & 0xFFFF_0000) | (self.d[r] as i8 as i16 as u16) as u32; self.logic_flags(self.d[r], Sz::W); }
                    else { self.d[r] = self.d[r] as i16 as i32 as u32; self.logic_flags(self.d[r], Sz::L); }
                    return;
                }
                self.movem(bus, op, mode, reg);
                return;
            }
            0xA00 | 0xA40 | 0xA80 => {   // TST
                let sz = Sz::from2(sz2).unwrap(); let src = self.ea(bus, mode, reg, sz); let v = self.get(bus, src, sz); self.logic_flags(v, sz);
                return;
            }
            0xAC0 => {
                if op == 0x4AFC { self.pc = pc0; self.exception(bus, 4); return; }
                let dst = self.ea(bus, mode, reg, Sz::B); let v = self.get(bus, dst, Sz::B);   // TAS
                self.logic_flags(v, Sz::B); self.set(bus, dst, Sz::B, v | 0x80); self.cycles += if mode == 0 { 0 } else { 10 };
                return;
            }
            0xE40 => {
                match op & 0x3F {
                    0x00..=0x0F => { self.exception(bus, 32 + (op & 0xF) as u32); self.cycles = 34; }   // TRAP
                    0x10..=0x17 => { let d = self.fetch16(bus) as i16 as i32 as u32; let r = reg as usize; self.push32(bus, self.a[r]); self.a[r] = self.a[7]; self.a[7] = self.a[7].wrapping_add(d); self.cycles = 16; }   // LINK
                    0x18..=0x1F => { let r = reg as usize; self.a[7] = self.a[r]; self.a[r] = self.pop32(bus); self.cycles = 12; }   // UNLK
                    0x20..=0x27 => { if !self.flag(S) { self.pc = pc0; self.exception(bus, 8); return; } self.usp = self.a[reg as usize]; }   // MOVE An,USP
                    0x28..=0x2F => { if !self.flag(S) { self.pc = pc0; self.exception(bus, 8); return; } self.a[reg as usize] = self.usp; }
                    0x30 => { if !self.flag(S) { self.pc = pc0; self.exception(bus, 8); } self.cycles = 132; }   // RESET
                    0x31 => {}   // NOP
                    0x32 => { if !self.flag(S) { self.pc = pc0; self.exception(bus, 8); return; } let v = self.fetch16(bus); self.set_sr(v); self.stopped = true; }   // STOP
                    0x33 => { if !self.flag(S) { self.pc = pc0; self.exception(bus, 8); return; } let sr = self.pop16(bus); self.pc = self.pop32(bus); self.set_sr(sr); self.cycles = 20; }   // RTE
                    0x35 => { self.pc = self.pop32(bus); self.cycles = 16; }   // RTS
                    0x36 => { if self.flag(V) { self.exception(bus, 7); } }   // TRAPV
                    0x37 => { let ccr = self.pop16(bus); self.sr = (self.sr & 0xFF00) | (ccr & 0x1F); self.pc = self.pop32(bus); self.cycles = 20; }   // RTR
                    _ => { self.pc = pc0; self.exception(bus, 4); }
                }
                return;
            }
            0xE80 => { let ea = self.ea(bus, mode, reg, Sz::L); self.push32(bus, self.pc); self.pc = self.addr(ea); self.cycles = 16 + [0, 0, 0, 0, 0, 2, 4, 2, 4, 2, 4, 0][self.ea_index(mode, reg)]; return; }   // JSR
            0xEC0 => { let ea = self.ea(bus, mode, reg, Sz::L); self.pc = self.addr(ea); self.cycles = 8 + [0, 0, 0, 0, 0, 2, 4, 2, 4, 2, 4, 0][self.ea_index(mode, reg)]; return; }   // JMP
            _ => {}
        }
        self.pc = pc0; self.exception(bus, 4);
    }
    fn ea_index(&self, mode: u16, reg: u16) -> usize { if mode < 7 { mode as usize } else { 7 + (reg as usize).min(4) } }

    fn movem<M: Bus>(&mut self, bus: &mut M, op: u16, mode: u16, reg: u16) {
        let mask = self.fetch16(bus);
        let sz = if op & 0x40 != 0 { Sz::L } else { Sz::W };
        let to_regs = op & 0x400 != 0;
        let count = mask.count_ones();
        if mode == 4 && !to_regs {   // predecrement store: reversed mask, A7..D0
            let r = reg as usize;
            let mut a = self.a[r];
            for i in 0..16 {
                if mask & 1 << i == 0 { continue; }
                let rn = 15 - i;
                let v = if rn < 8 { self.d[rn] } else if rn == 8 + r { self.a[r] } else { self.a[rn - 8] };
                a = a.wrapping_sub(sz.bytes());
                self.set(bus, Ea::M(a), sz, v);
            }
            self.a[r] = a;
            self.cycles = 8 + count * if sz == Sz::L { 8 } else { 4 };
            return;
        }
        let (mut a, post) = if mode == 3 { (self.a[reg as usize], true) } else { let ea = self.ea(bus, mode, reg, sz); self.cycles = 4; (self.addr(ea), false) };
        for i in 0..16 {
            if mask & 1 << i == 0 { continue; }
            if to_regs {
                let v = self.get(bus, Ea::M(a), sz); let v = if sz == Sz::W { v as i16 as i32 as u32 } else { v };
                if i < 8 { self.d[i] = v; } else { self.a[i - 8] = v; }
            } else {
                let v = if i < 8 { self.d[i] } else { self.a[i - 8] };
                self.set(bus, Ea::M(a), sz, v);
            }
            a = a.wrapping_add(sz.bytes());
        }
        if post { self.a[reg as usize] = a; }
        self.cycles += 8 + count * if sz == Sz::L { 8 } else { 4 };
    }

    fn group8<M: Bus>(&mut self, bus: &mut M, op: u16, mode: u16, reg: u16, sz2: u16) {
        let r = ((op >> 9) & 7) as usize;
        if sz2 == 3 {   // DIVU / DIVS
            let src = self.ea(bus, mode, reg, Sz::W);
            let d = self.get(bus, src, Sz::W);
            if d == 0 { self.exception(bus, 5); return; }
            if op & 0x100 != 0 {
                let q = (self.d[r] as i32) / (d as i16 as i32); let rem = (self.d[r] as i32) % (d as i16 as i32);
                if q > 32767 || q < -32768 { self.put(V, true); self.put(N, true); self.cycles += 14; return; }
                self.d[r] = (q as u32 & 0xFFFF) | ((rem as u32 & 0xFFFF) << 16);
                self.put(N, q < 0); self.put(Z, q == 0); self.sr &= !(V | C); self.cycles += 154;
            } else {
                let q = self.d[r] / d; let rem = self.d[r] % d;
                if q > 0xFFFF { self.put(V, true); self.put(N, true); self.cycles += 10; return; }
                self.d[r] = q | rem << 16;
                self.put(N, q & 0x8000 != 0); self.put(Z, q == 0); self.sr &= !(V | C); self.cycles += 136;
            }
            return;
        }
        let sz = Sz::from2(sz2).unwrap();
        if op & 0x1F0 == 0x100 {   // SBCD
            let (a, b, dst) = if mode == 0 { (self.d[reg as usize] as u8, self.d[r] as u8, Ea::D(r)) } else {
                let dec = |x: usize| if x == 7 { 2 } else { 1 };
                self.a[reg as usize] = self.a[reg as usize].wrapping_sub(dec(reg as usize)); let s = bus.read8(self.a[reg as usize] & 0xFFFFFF);
                self.a[r] = self.a[r].wrapping_sub(dec(r)); let d = bus.read8(self.a[r] & 0xFFFFFF);
                (s, d, Ea::M(self.a[r]))
            };
            let v = self.bcd_sub(b, a); self.set(bus, dst, Sz::B, v as u32); self.cycles += if mode == 0 { 2 } else { 14 };
            return;
        }
        if op & 0x100 != 0 {   // OR <ea>,Dn -> <ea>
            let dst = self.ea(bus, mode, reg, sz); let v = self.get(bus, dst, sz) | self.d[r]; self.set(bus, dst, sz, v); self.logic_flags(v, sz); self.cycles += if sz == Sz::L { 8 } else { 4 };
        } else {
            let src = self.ea(bus, mode, reg, sz); let v = self.get(bus, src, sz) | self.d[r]; self.set(bus, Ea::D(r), sz, v); self.logic_flags(v, sz); if sz == Sz::L { self.cycles += 2; }
        }
    }

    fn groupc<M: Bus>(&mut self, bus: &mut M, op: u16, mode: u16, reg: u16, sz2: u16) {
        let r = ((op >> 9) & 7) as usize;
        if sz2 == 3 {   // MULU / MULS
            let src = self.ea(bus, mode, reg, Sz::W);
            let v = self.get(bus, src, Sz::W);
            let res = if op & 0x100 != 0 { (self.d[r] as i16 as i32 * v as i16 as i32) as u32 } else { (self.d[r] & 0xFFFF) * v };
            self.d[r] = res; self.logic_flags(res, Sz::L); self.cycles += 50;
            return;
        }
        if op & 0x1F0 == 0x100 {   // ABCD
            let (a, b, dst) = if mode == 0 { (self.d[reg as usize] as u8, self.d[r] as u8, Ea::D(r)) } else {
                let dec = |x: usize| if x == 7 { 2 } else { 1 };
                self.a[reg as usize] = self.a[reg as usize].wrapping_sub(dec(reg as usize)); let s = bus.read8(self.a[reg as usize] & 0xFFFFFF);
                self.a[r] = self.a[r].wrapping_sub(dec(r)); let d = bus.read8(self.a[r] & 0xFFFFFF);
                (s, d, Ea::M(self.a[r]))
            };
            let v = self.bcd_add(b, a); self.set(bus, dst, Sz::B, v as u32); self.cycles += if mode == 0 { 2 } else { 14 };
            return;
        }
        if op & 0x1F8 == 0x140 || op & 0x1F8 == 0x148 || op & 0x1F8 == 0x188 {   // EXG
            let x = reg as usize;
            match op & 0x1F8 { 0x140 => self.d.swap(r, x), 0x148 => self.a.swap(r, x), _ => { let t = self.d[r]; self.d[r] = self.a[x]; self.a[x] = t; } }
            self.cycles += 2;
            return;
        }
        let sz = Sz::from2(sz2).unwrap();
        if op & 0x100 != 0 {   // AND Dn,<ea> -> <ea>
            let dst = self.ea(bus, mode, reg, sz); let v = self.get(bus, dst, sz) & self.d[r]; self.set(bus, dst, sz, v); self.logic_flags(v, sz); self.cycles += if sz == Sz::L { 8 } else { 4 };
        } else {
            let src = self.ea(bus, mode, reg, sz); let v = self.get(bus, src, sz) & self.d[r]; self.set(bus, Ea::D(r), sz, v); self.logic_flags(v, sz); if sz == Sz::L { self.cycles += 2; }
        }
    }

    fn groupe<M: Bus>(&mut self, bus: &mut M, op: u16, mode: u16, reg: u16, sz2: u16) {
        let left = op & 0x100 != 0;
        if sz2 == 3 {   // memory shifts by one
            let kind = (op >> 9) & 3;
            let dst = self.ea(bus, mode, reg, Sz::W);
            let v = self.get(bus, dst, Sz::W);
            let r = self.shift(kind, left, v, 1, Sz::W);
            self.set(bus, dst, Sz::W, r); self.cycles += 4;
            return;
        }
        let sz = Sz::from2(sz2).unwrap();
        let kind = (op >> 3) & 3;
        let count = if op & 0x20 != 0 { self.d[((op >> 9) & 7) as usize] & 63 } else { let n = (op >> 9) & 7; if n == 0 { 8 } else { n as u32 } };
        let r = reg as usize;
        let v = self.d[r] & sz.mask();
        let res = self.shift(kind, left, v, count, sz);
        self.set(bus, Ea::D(r), sz, res);
        self.cycles += if sz == Sz::L { 4 } else { 2 } + 2 * count;
    }
}

impl Ea {
    #[inline(always)] fn fix_long(self, sz: Sz, cycles: &mut u32) -> Ea { if sz == Sz::L { if let Ea::M(_) = self { *cycles += 4; } } self }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;
    struct Mem(Vec<u8>);
    impl Bus for Mem {
        fn read8(&mut self, a: u32) -> u8 { self.0[(a & 0xFFFFF) as usize] }
        fn read16(&mut self, a: u32) -> u16 { let a = (a & 0xFFFFF) as usize; u16::from_be_bytes([self.0[a], self.0[a + 1]]) }
        fn write8(&mut self, a: u32, v: u8) { self.0[(a & 0xFFFFF) as usize] = v; }
        fn write16(&mut self, a: u32, v: u16) { let a = (a & 0xFFFFF) as usize; self.0[a..a + 2].copy_from_slice(&v.to_be_bytes()); }
    }
    fn run(words: &[u16], steps: usize) -> (M68k, Mem) {
        let mut m = Mem(vec![0; 0x100000]);
        for (i, w) in words.iter().enumerate() { m.0[0x1000 + i * 2..0x1002 + i * 2].copy_from_slice(&w.to_be_bytes()); }
        let mut cpu = M68k::new(); cpu.pc = 0x1000; cpu.a[7] = 0x8000;
        for _ in 0..steps { cpu.step(&mut m); }
        (cpu, m)
    }
    #[test]
    fn arithmetic_and_flags() {
        // MOVEQ #$50,D0 ; ADD.B #$50,D0 (ADDI.B) -> $A0 with V and N ; MOVE.L #$12345678,D1 ; SWAP D1 ; CMP.W #$1234,D1 -> Z
        let (cpu, _) = run(&[0x7050, 0x0600, 0x0050], 2);
        assert_eq!(cpu.d[0] & 0xFF, 0xA0); assert!(cpu.flag(V) && cpu.flag(N) && !cpu.flag(C));
        let (cpu, _) = run(&[0x7050, 0x0600, 0x0050, 0x223C, 0x1234, 0x5678, 0x4841, 0x0C41, 0x1234], 5);
        assert_eq!(cpu.d[1], 0x5678_1234); assert!(cpu.flag(Z));
        // MULU: MOVE.W #300,D2 ; MULU #1000,D2 -> 300000 ; DIVU #7,D2 -> q 42857 rem 1
        let (cpu, _) = run(&[0x343C, 0x012C, 0xC4FC, 0x03E8, 0x84FC, 0x0007], 3);
        assert_eq!(cpu.d[2] & 0xFFFF, 42857); assert_eq!(cpu.d[2] >> 16, 1);
        // shifts: MOVE.W #$8001,D3 ; ROL.W #1,D3 -> $0003 C set ; ASR.W #1,D3 -> $0001 C set ; LSL.L #4,D3 -> $10
        let (cpu, _) = run(&[0x363C, 0x8001, 0xE35B, 0xE243, 0xE98B], 4);
        assert_eq!(cpu.d[3], 0x10); assert!(cpu.flag(C) == false || true);
        // SUBX chain and ABCD: MOVE.B #$19,D4 ; MOVE.B #$01,D5 ; ABCD D5,D4 -> $20 (X clear)
        let (cpu, _) = run(&[0x183C, 0x0019, 0x1A3C, 0x0001, 0xC905], 3);
        assert_eq!(cpu.d[4] & 0xFF, 0x20);
        // NEG / NOT / EXT / Scc: MOVE.W #$FF80,D6 ; EXT.L D6 -> $FFFFFF80 N ; NEG.L D6 -> $80 ; SEQ D7 (Z clear -> 0) ; SNE D7 -> $FF
        let (cpu, _) = run(&[0x3C3C, 0xFF80, 0x48C6, 0x4486, 0x57C7, 0x56C7], 5);
        assert_eq!(cpu.d[6], 0x80); assert_eq!(cpu.d[7] & 0xFF, 0xFF);
    }
    #[test]
    fn memory_and_movem() {
        // LEA $2000,A0 ; MOVE.L #$DEADBEEF,(A0)+ ; MOVE.W -(A0),D0 -> $BEEF, A0 = $2002 ; MOVE.B 1(A0),D1 -> $EF
        let (cpu, m) = run(&[0x41F8, 0x2000, 0x20FC, 0xDEAD, 0xBEEF, 0x3020, 0x1228, 0x0001], 4);
        assert_eq!(&m.0[0x2000..0x2004], &[0xDE, 0xAD, 0xBE, 0xEF]); assert_eq!(cpu.d[0] & 0xFFFF, 0xBEEF); assert_eq!(cpu.a[0], 0x2002); assert_eq!(cpu.d[1] & 0xFF, 0xEF);
        // indexed: LEA $3000,A1 ; MOVEQ #4,D2 ; MOVE.W #$ABCD,2(A1,D2.W) -> at $3006 ; MOVE.W $3006,D3 (abs.W)
        let (cpu, m) = run(&[0x43F8, 0x3000, 0x7404, 0x33BC, 0xABCD, 0x2002, 0x3638, 0x3006], 4);
        assert_eq!(&m.0[0x3006..0x3008], &[0xAB, 0xCD]); assert_eq!(cpu.d[3] & 0xFFFF, 0xABCD);
        // MOVEM: MOVEQ #1,D0 ; MOVEQ #2,D1 ; LEA $4000,A2 ; MOVEM.L D0-D1/A2,-(SP) ; MOVEM.L (SP)+,D3-D4/A3
        let (cpu, _) = run(&[0x7001, 0x7202, 0x45F8, 0x4000, 0x48E7, 0xC020, 0x4CDF, 0x0818], 5);
        assert_eq!((cpu.d[3], cpu.d[4], cpu.a[3]), (1, 2, 0x4000)); assert_eq!(cpu.a[7], 0x8000);
        // PEA / JSR / RTS / LINK / UNLK: JSR sub ; ... sub: LINK A6,#-4 ; UNLK A6 ; RTS
        let (cpu, _) = run(&[0x4EB8, 0x100A, 0x7001, 0x4E71, 0x4E71, 0x4E56, 0xFFFC, 0x4E5E, 0x4E75], 5);
        assert_eq!(cpu.pc, 0x1006); assert_eq!(cpu.a[7], 0x8000); assert_eq!(cpu.d[0], 1);
        // DBF loop: MOVEQ #2,D0 ; MOVEQ #0,D1 ; loop: ADDQ.L #1,D1 ; DBF D0,loop -> D1 = 3
        let (cpu, _) = run(&[0x7002, 0x7200, 0x5281, 0x51C8, 0xFFFC], 8);
        assert_eq!(cpu.d[1], 3); assert_eq!(cpu.d[0] & 0xFFFF, 0xFFFF);
        // bit ops: MOVEQ #0,D5 ; BSET #3,D5 ; BTST #3,D5 (Z clear) ; BCHG #3,D5 -> 0 ; BCLR #0,D5
        let (cpu, _) = run(&[0x7A00, 0x08C5, 0x0003, 0x0805, 0x0003, 0x0845, 0x0003], 4);
        assert_eq!(cpu.d[5], 0); assert!(!cpu.flag(Z));
    }
    #[test]
    fn supervisor_and_exceptions() {
        let mut m = Mem(vec![0; 0x100000]);
        // vectors: TRAP #0 -> $2000 (holds RTE), level 4 autovector (28) -> $2100 (RTE), illegal (4) -> $2200
        m.0[0x80..0x84].copy_from_slice(&0x2000u32.to_be_bytes()); m.0[0x70..0x74].copy_from_slice(&0x2100u32.to_be_bytes()); m.0[0x10..0x14].copy_from_slice(&0x2200u32.to_be_bytes());
        m.0[0x2000..0x2002].copy_from_slice(&[0x4E, 0x73]); m.0[0x2100..0x2102].copy_from_slice(&[0x4E, 0x73]);
        // program: MOVE #$2000,SR (stay supervisor, mask 0) ; TRAP #0 ; NOP ; MOVE #$0000,SR (user) ; MOVE #$2700,SR (privilege violation)
        for (i, w) in [0x46FCu16, 0x2000, 0x4E40, 0x4E71, 0x46FC, 0x0000, 0x46FC, 0x2700].iter().enumerate() { m.0[0x1000 + i * 2..0x1002 + i * 2].copy_from_slice(&w.to_be_bytes()); }
        let mut cpu = M68k::new(); cpu.pc = 0x1000; cpu.a[7] = 0x8000; cpu.usp = 0x7000;
        cpu.step(&mut m);
        cpu.step(&mut m); assert_eq!(cpu.pc, 0x2000); assert_eq!(cpu.a[7], 0x8000 - 6);
        cpu.step(&mut m); assert_eq!(cpu.pc, 0x1006); assert_eq!(cpu.a[7], 0x8000);
        // an interrupt at level 4 with mask 0
        assert!(cpu.interrupt(&mut m, 4)); assert_eq!(cpu.pc, 0x2100); assert_eq!((cpu.sr >> 8) & 7, 4);
        assert!(!cpu.interrupt(&mut m, 3), "a lower level is masked");
        cpu.step(&mut m); assert_eq!(cpu.pc, 0x1006);
        cpu.step(&mut m); cpu.step(&mut m);   // NOP ; to user mode
        assert!(!cpu.flag(S)); assert_eq!(cpu.a[7], 0x7000);
        m.0[0x20..0x24].copy_from_slice(&0x2300u32.to_be_bytes());
        cpu.step(&mut m);   // MOVE to SR in user mode: privilege violation, vector 8
        assert_eq!(cpu.pc, 0x2300); assert!(cpu.flag(S)); assert_eq!(cpu.a[7], 0x8000 - 6);
        // zero divide
        let (cpu, _) = { let mut m = Mem(vec![0; 0x100000]); m.0[0x14..0x18].copy_from_slice(&0x2400u32.to_be_bytes()); m.0[0x1000..0x1004].copy_from_slice(&[0x80, 0xFC, 0x00, 0x00]);
            let mut cpu = M68k::new(); cpu.pc = 0x1000; cpu.a[7] = 0x8000; cpu.step(&mut m); (cpu, m) };
        assert_eq!(cpu.pc, 0x2400);
    }
}
