//! A Z80 interpreter: the whole instruction set, the CB / ED / DD / FD / DDCB / FDCB prefixes,
//! the undocumented IXH / IXL halves and the X / Y flag copies games never notice but tests do.
//! Memory and ports go through [`Bus`]. Cycle counts follow the standard tables.

pub trait Bus {
    fn read(&mut self, a: u16) -> u8;
    fn write(&mut self, a: u16, v: u8);
    fn input(&mut self, port: u16) -> u8;
    fn output(&mut self, port: u16, v: u8);
}

const S: u8 = 0x80; const Z: u8 = 0x40; const Y: u8 = 0x20; const H: u8 = 0x10; const X: u8 = 0x08; const PV: u8 = 0x04; const N: u8 = 0x02; const C: u8 = 0x01;

crate::snap_struct!(Z80 { a, f, b, c, d, e, h, l, a2, f2, b2, c2, d2, e2, h2, l2, ix, iy, sp, pc, i, r, iff1, iff2, im, halted, ei_pending, nmi });
#[derive(Clone, Default)]
pub struct Z80 {
    pub a: u8, pub f: u8, pub b: u8, pub c: u8, pub d: u8, pub e: u8, pub h: u8, pub l: u8,
    pub a2: u8, pub f2: u8, pub b2: u8, pub c2: u8, pub d2: u8, pub e2: u8, pub h2: u8, pub l2: u8,
    pub ix: u16, pub iy: u16, pub sp: u16, pub pc: u16,
    pub i: u8, pub r: u8,
    pub iff1: bool, pub iff2: bool, pub im: u8,
    pub halted: bool,
    /// EI takes effect after the next instruction
    pub ei_pending: bool,
    /// a non-maskable interrupt waits (the SMS pause button)
    pub nmi: bool,
}

/// Which index register an instruction with a DD / FD prefix uses.
#[derive(Clone, Copy, PartialEq)]
enum Idx { None, Ix, Iy }

/// Cycles of the unprefixed instructions (the not-taken count for conditional ones).
const CYCLES: [u8; 256] = [
    4, 10, 7, 6, 4, 4, 7, 4, 4, 11, 7, 6, 4, 4, 7, 4, 8, 10, 7, 6, 4, 4, 7, 4, 12, 11, 7, 6, 4, 4, 7, 4,
    7, 10, 16, 6, 4, 4, 7, 4, 7, 11, 16, 6, 4, 4, 7, 4, 7, 10, 13, 6, 11, 11, 10, 4, 7, 11, 13, 6, 4, 4, 7, 4,
    4, 4, 4, 4, 4, 4, 7, 4, 4, 4, 4, 4, 4, 4, 7, 4, 4, 4, 4, 4, 4, 4, 7, 4, 4, 4, 4, 4, 4, 4, 7, 4,
    4, 4, 4, 4, 4, 4, 7, 4, 4, 4, 4, 4, 4, 4, 7, 4, 7, 7, 7, 7, 7, 7, 4, 7, 4, 4, 4, 4, 4, 4, 7, 4,
    4, 4, 4, 4, 4, 4, 7, 4, 4, 4, 4, 4, 4, 4, 7, 4, 4, 4, 4, 4, 4, 4, 7, 4, 4, 4, 4, 4, 4, 4, 7, 4,
    4, 4, 4, 4, 4, 4, 7, 4, 4, 4, 4, 4, 4, 4, 7, 4, 4, 4, 4, 4, 4, 4, 7, 4, 4, 4, 4, 4, 4, 4, 7, 4,
    5, 10, 10, 10, 10, 11, 7, 11, 5, 10, 10, 0, 10, 17, 7, 11, 5, 10, 10, 11, 10, 11, 7, 11, 5, 4, 10, 11, 10, 0, 7, 11,
    5, 10, 10, 19, 10, 11, 7, 11, 5, 4, 10, 4, 10, 0, 7, 11, 5, 10, 10, 4, 10, 11, 7, 11, 5, 6, 10, 4, 10, 0, 7, 11,
];
/// Cycles of the ED-prefixed instructions.
const CYCLES_ED: [u8; 256] = {
    let mut t = [8u8; 256];
    let mut i = 0x40;
    while i < 0x80 {
        t[i] = match i & 7 { 0 | 1 => 12, 2 => 15, 3 => 20, 4 => 8, 5 => 14, 6 => 8, _ => if i == 0x67 || i == 0x6F { 18 } else { 9 } };
        i += 1;
    }
    let mut j = 0xA0;
    while j < 0xC0 { if j & 7 < 4 { t[j] = 16; } j += 1; }
    t
};

fn parity(v: u8) -> bool { v.count_ones() % 2 == 0 }
fn szxy(v: u8) -> u8 { (v & (S | X | Y)) | if v == 0 { Z } else { 0 } }

impl Z80 {
    pub fn new() -> Z80 { Z80 { sp: 0xDFF0, f: 0xFF, f2: 0xFF, ..Default::default() } }

    // ---- register pairs
    fn bc(&self) -> u16 { (self.b as u16) << 8 | self.c as u16 }
    fn de(&self) -> u16 { (self.d as u16) << 8 | self.e as u16 }
    fn hl(&self) -> u16 { (self.h as u16) << 8 | self.l as u16 }
    fn af(&self) -> u16 { (self.a as u16) << 8 | self.f as u16 }
    fn set_bc(&mut self, v: u16) { self.b = (v >> 8) as u8; self.c = v as u8; }
    fn set_de(&mut self, v: u16) { self.d = (v >> 8) as u8; self.e = v as u8; }
    fn set_hl(&mut self, v: u16) { self.h = (v >> 8) as u8; self.l = v as u8; }
    fn set_af(&mut self, v: u16) { self.a = (v >> 8) as u8; self.f = v as u8; }
    /// HL, IX or IY as the instruction's "HL"
    fn hlx(&self, ix: Idx) -> u16 { match ix { Idx::None => self.hl(), Idx::Ix => self.ix, Idx::Iy => self.iy } }
    fn set_hlx(&mut self, ix: Idx, v: u16) { match ix { Idx::None => self.set_hl(v), Idx::Ix => self.ix = v, Idx::Iy => self.iy = v } }
    fn rp(&self, p: u8, ix: Idx) -> u16 { match p { 0 => self.bc(), 1 => self.de(), 2 => self.hlx(ix), _ => self.sp } }
    fn set_rp(&mut self, p: u8, ix: Idx, v: u16) { match p { 0 => self.set_bc(v), 1 => self.set_de(v), 2 => self.set_hlx(ix, v), _ => self.sp = v } }
    fn rp2(&self, p: u8, ix: Idx) -> u16 { match p { 0 => self.bc(), 1 => self.de(), 2 => self.hlx(ix), _ => self.af() } }
    fn set_rp2(&mut self, p: u8, ix: Idx, v: u16) { match p { 0 => self.set_bc(v), 1 => self.set_de(v), 2 => self.set_hlx(ix, v), _ => self.set_af(v) } }

    // ---- memory helpers
    fn fetch<B: Bus>(&mut self, bus: &mut B) -> u8 { let v = bus.read(self.pc); self.pc = self.pc.wrapping_add(1); v }
    fn fetch16<B: Bus>(&mut self, bus: &mut B) -> u16 { let lo = self.fetch(bus) as u16; let hi = self.fetch(bus) as u16; hi << 8 | lo }
    fn read16<B: Bus>(&mut self, bus: &mut B, a: u16) -> u16 { bus.read(a) as u16 | (bus.read(a.wrapping_add(1)) as u16) << 8 }
    fn write16<B: Bus>(&mut self, bus: &mut B, a: u16, v: u16) { bus.write(a, v as u8); bus.write(a.wrapping_add(1), (v >> 8) as u8); }
    fn push<B: Bus>(&mut self, bus: &mut B, v: u16) { self.sp = self.sp.wrapping_sub(2); self.write16(bus, self.sp, v); }
    fn pop<B: Bus>(&mut self, bus: &mut B) -> u16 { let v = self.read16(bus, self.sp); self.sp = self.sp.wrapping_add(2); v }
    /// The address of (HL), (IX+d) or (IY+d); the displacement is fetched here for indexed ones.
    fn addr<B: Bus>(&mut self, bus: &mut B, ix: Idx) -> u16 {
        match ix { Idx::None => self.hl(), _ => { let d = self.fetch(bus) as i8 as i16; (self.hlx(ix) as i16).wrapping_add(d) as u16 } }
    }
    /// r[z] read: B C D E H L (HL) A, with H / L meaning IXH / IXL under a prefix (not for (HL)).
    fn reg<B: Bus>(&mut self, bus: &mut B, z: u8, ix: Idx) -> u8 {
        match z {
            0 => self.b, 1 => self.c, 2 => self.d, 3 => self.e,
            4 => match ix { Idx::None => self.h, Idx::Ix => (self.ix >> 8) as u8, Idx::Iy => (self.iy >> 8) as u8 },
            5 => match ix { Idx::None => self.l, Idx::Ix => self.ix as u8, Idx::Iy => self.iy as u8 },
            6 => { let a = self.addr(bus, ix); bus.read(a) }
            _ => self.a,
        }
    }
    fn set_reg<B: Bus>(&mut self, bus: &mut B, z: u8, ix: Idx, v: u8) {
        match z {
            0 => self.b = v, 1 => self.c = v, 2 => self.d = v, 3 => self.e = v,
            4 => match ix { Idx::None => self.h = v, Idx::Ix => self.ix = (self.ix & 0xFF) | (v as u16) << 8, Idx::Iy => self.iy = (self.iy & 0xFF) | (v as u16) << 8 },
            5 => match ix { Idx::None => self.l = v, Idx::Ix => self.ix = (self.ix & 0xFF00) | v as u16, Idx::Iy => self.iy = (self.iy & 0xFF00) | v as u16 },
            6 => { let a = self.addr(bus, ix); bus.write(a, v) }
            _ => self.a = v,
        }
    }
    fn cond(&self, y: u8) -> bool {
        match y { 0 => self.f & Z == 0, 1 => self.f & Z != 0, 2 => self.f & C == 0, 3 => self.f & C != 0, 4 => self.f & PV == 0, 5 => self.f & PV != 0, 6 => self.f & S == 0, _ => self.f & S != 0 }
    }

    // ---- arithmetic
    fn add8(&mut self, b: u8, carry: bool) {
        let a = self.a; let c = carry as u16;
        let r = a as u16 + b as u16 + c;
        let res = r as u8;
        self.f = szxy(res) | if (a & 0xF) + (b & 0xF) + c as u8 > 0xF { H } else { 0 } | if (!(a ^ b) & (a ^ res)) & 0x80 != 0 { PV } else { 0 } | if r > 0xFF { C } else { 0 };
        self.a = res;
    }
    fn sub8(&mut self, b: u8, carry: bool, store: bool) -> u8 {
        let a = self.a; let c = carry as u16;
        let r = (a as u16).wrapping_sub(b as u16).wrapping_sub(c);
        let res = r as u8;
        self.f = szxy(res) | N | if (a & 0xF) < (b & 0xF) + c as u8 { H } else { 0 } | if ((a ^ b) & (a ^ res)) & 0x80 != 0 { PV } else { 0 } | if r > 0xFF { C } else { 0 };
        if store { self.a = res; }
        res
    }
    fn alu(&mut self, y: u8, v: u8) {
        match y {
            0 => self.add8(v, false),
            1 => { let c = self.f & C != 0; self.add8(v, c) }
            2 => { self.sub8(v, false, true); }
            3 => { let c = self.f & C != 0; self.sub8(v, c, true); }
            4 => { self.a &= v; self.f = szxy(self.a) | H | if parity(self.a) { PV } else { 0 }; }
            5 => { self.a ^= v; self.f = szxy(self.a) | if parity(self.a) { PV } else { 0 }; }
            6 => { self.a |= v; self.f = szxy(self.a) | if parity(self.a) { PV } else { 0 }; }
            _ => { let a = self.a; self.sub8(v, false, false); self.f = (self.f & !(X | Y)) | (v & (X | Y)); self.a = a; }   // CP: X / Y from the operand
        }
    }
    fn inc8(&mut self, v: u8) -> u8 {
        let r = v.wrapping_add(1);
        self.f = (self.f & C) | szxy(r) | if v & 0xF == 0xF { H } else { 0 } | if v == 0x7F { PV } else { 0 };
        r
    }
    fn dec8(&mut self, v: u8) -> u8 {
        let r = v.wrapping_sub(1);
        self.f = (self.f & C) | szxy(r) | N | if v & 0xF == 0 { H } else { 0 } | if v == 0x80 { PV } else { 0 };
        r
    }
    fn add16(&mut self, a: u16, b: u16) -> u16 {
        let r = a as u32 + b as u32;
        self.f = (self.f & (S | Z | PV)) | ((r >> 8) as u8 & (X | Y)) | if (a & 0xFFF) + (b & 0xFFF) > 0xFFF { H } else { 0 } | if r > 0xFFFF { C } else { 0 };
        r as u16
    }
    fn adc16(&mut self, a: u16, b: u16) -> u16 {
        let c = (self.f & C) as u32;
        let r = a as u32 + b as u32 + c;
        let res = r as u16;
        self.f = ((res >> 8) as u8 & (S | X | Y)) | if res == 0 { Z } else { 0 } | if (a & 0xFFF) + (b & 0xFFF) + c as u16 > 0xFFF { H } else { 0 }
            | if (!(a ^ b) & (a ^ res)) & 0x8000 != 0 { PV } else { 0 } | if r > 0xFFFF { C } else { 0 };
        res
    }
    fn sbc16(&mut self, a: u16, b: u16) -> u16 {
        let c = (self.f & C) as u32;
        let r = (a as u32).wrapping_sub(b as u32).wrapping_sub(c);
        let res = r as u16;
        self.f = ((res >> 8) as u8 & (S | X | Y)) | if res == 0 { Z } else { 0 } | N | if (a & 0xFFF) < (b & 0xFFF) + c as u16 { H } else { 0 }
            | if ((a ^ b) & (a ^ res)) & 0x8000 != 0 { PV } else { 0 } | if r > 0xFFFF { C } else { 0 };
        res
    }
    fn daa(&mut self) {
        let mut a = self.a; let f = self.f;
        let mut adj = 0u8; let mut carry = f & C != 0;
        if f & H != 0 || a & 0xF > 9 { adj |= 6; }
        if carry || a > 0x99 { adj |= 0x60; carry = true; }
        let h = if f & N != 0 { if f & H != 0 && a & 0xF < 6 { H } else { 0 } } else if a & 0xF > 9 { H } else { 0 };
        a = if f & N != 0 { a.wrapping_sub(adj) } else { a.wrapping_add(adj) };
        self.a = a;
        self.f = szxy(a) | if parity(a) { PV } else { 0 } | (f & N) | h | if carry { C } else { 0 };
    }
    /// The CB rotates and shifts on a value (y = kind).
    fn rot(&mut self, y: u8, v: u8) -> u8 {
        let c = self.f & C != 0;
        let (r, cf) = match y {
            0 => (v.rotate_left(1), v & 0x80 != 0),
            1 => (v.rotate_right(1), v & 1 != 0),
            2 => (v << 1 | c as u8, v & 0x80 != 0),
            3 => (v >> 1 | (c as u8) << 7, v & 1 != 0),
            4 => (v << 1, v & 0x80 != 0),
            5 => ((v as i8 >> 1) as u8, v & 1 != 0),
            6 => (v << 1 | 1, v & 0x80 != 0),
            _ => (v >> 1, v & 1 != 0),
        };
        self.f = szxy(r) | if parity(r) { PV } else { 0 } | if cf { C } else { 0 };
        r
    }

    /// An interrupt request from outside (the VDP), level-sensitive: checked before each instruction.
    pub fn irq<B: Bus>(&mut self, bus: &mut B) -> u32 {
        if !self.iff1 || self.ei_pending { return 0; }
        self.halted = false;
        self.iff1 = false; self.iff2 = false;
        let pc = self.pc;
        self.push(bus, pc);
        self.r = self.r.wrapping_add(1);
        if self.im == 2 {
            let vec = (self.i as u16) << 8 | 0xFF;
            self.pc = self.read16(bus, vec);
            19
        } else {
            self.pc = 0x38;
            13
        }
    }
    fn take_nmi<B: Bus>(&mut self, bus: &mut B) -> u32 {
        self.nmi = false; self.halted = false;
        self.iff2 = self.iff1; self.iff1 = false;
        let pc = self.pc;
        self.push(bus, pc);
        self.pc = 0x66;
        11
    }

    /// One instruction; returns the cycles it took.
    pub fn step<B: Bus>(&mut self, bus: &mut B) -> u32 {
        if self.nmi { return self.take_nmi(bus); }
        if self.ei_pending { self.ei_pending = false; self.iff1 = true; self.iff2 = true; }
        if self.halted { self.r = self.r.wrapping_add(1); return 4; }
        self.r = self.r.wrapping_add(1);
        let op = self.fetch(bus);
        match op {
            0xDD => self.exec_indexed(bus, Idx::Ix),
            0xFD => self.exec_indexed(bus, Idx::Iy),
            0xCB => self.exec_cb(bus, Idx::None),
            0xED => self.exec_ed(bus),
            _ => self.exec(bus, op, Idx::None),
        }
    }

    fn exec_indexed<B: Bus>(&mut self, bus: &mut B, ix: Idx) -> u32 {
        self.r = self.r.wrapping_add(1);
        let op = self.fetch(bus);
        match op {
            0xDD | 0xFD | 0xED => { self.pc = self.pc.wrapping_sub(1); 4 }   // the prefix is a NOP, the next one counts
            0xCB => self.exec_cb(bus, ix),
            _ => {
                // instructions that touch (HL) take 8 more cycles with a displacement
                let touches_mem = matches!(op, 0x34 | 0x35 | 0x36) || (op & 0xC0 == 0x40 && (op & 7 == 6 || (op >> 3) & 7 == 6) && op != 0x76) || (op & 0xC7 == 0x86);
                let extra = if touches_mem { 12 } else { 4 };
                self.exec(bus, op, ix) + extra
            }
        }
    }

    fn exec<B: Bus>(&mut self, bus: &mut B, op: u8, ix: Idx) -> u32 {
        let (x, y, z) = (op >> 6, (op >> 3) & 7, op & 7);
        let (p, q) = (y >> 1, y & 1);
        let mut cycles = CYCLES[op as usize] as u32;
        match x {
            0 => match z {
                0 => match y {
                    0 => {}
                    1 => { core::mem::swap(&mut self.a, &mut self.a2); core::mem::swap(&mut self.f, &mut self.f2); }
                    2 => { let d = self.fetch(bus) as i8; self.b = self.b.wrapping_sub(1); if self.b != 0 { self.pc = (self.pc as i16).wrapping_add(d as i16) as u16; cycles = 13; } }
                    3 => { let d = self.fetch(bus) as i8; self.pc = (self.pc as i16).wrapping_add(d as i16) as u16; }
                    _ => { let d = self.fetch(bus) as i8; if self.cond(y - 4) { self.pc = (self.pc as i16).wrapping_add(d as i16) as u16; cycles = 12; } }
                },
                1 => if q == 0 { let v = self.fetch16(bus); self.set_rp(p, ix, v); } else { let (a, b) = (self.hlx(ix), self.rp(p, ix)); let r = self.add16(a, b); self.set_hlx(ix, r); },
                2 => match (q, p) {
                    (0, 0) => { let a = self.bc(); bus.write(a, self.a); }
                    (0, 1) => { let a = self.de(); bus.write(a, self.a); }
                    (0, 2) => { let a = self.fetch16(bus); let v = self.hlx(ix); self.write16(bus, a, v); }
                    (0, _) => { let a = self.fetch16(bus); bus.write(a, self.a); }
                    (_, 0) => { let a = self.bc(); self.a = bus.read(a); }
                    (_, 1) => { let a = self.de(); self.a = bus.read(a); }
                    (_, 2) => { let a = self.fetch16(bus); let v = self.read16(bus, a); self.set_hlx(ix, v); }
                    _ => { let a = self.fetch16(bus); self.a = bus.read(a); }
                },
                3 => { let v = self.rp(p, ix); self.set_rp(p, ix, if q == 0 { v.wrapping_add(1) } else { v.wrapping_sub(1) }); }
                4 => {
                    if y == 6 { let a = self.addr(bus, ix); let v = bus.read(a); let r = self.inc8(v); bus.write(a, r); }
                    else { let v = self.reg(bus, y, ix); let r = self.inc8(v); self.set_reg(bus, y, ix, r); }
                }
                5 => {
                    if y == 6 { let a = self.addr(bus, ix); let v = bus.read(a); let r = self.dec8(v); bus.write(a, r); }
                    else { let v = self.reg(bus, y, ix); let r = self.dec8(v); self.set_reg(bus, y, ix, r); }
                }
                6 => {
                    if y == 6 { let a = self.addr(bus, ix); let v = self.fetch(bus); bus.write(a, v); }
                    else { let v = self.fetch(bus); self.set_reg(bus, y, ix, v); }
                }
                _ => match y {
                    0 => { let c = self.a >> 7; self.a = self.a.rotate_left(1); self.f = (self.f & (S | Z | PV)) | (self.a & (X | Y)) | c; }
                    1 => { let c = self.a & 1; self.a = self.a.rotate_right(1); self.f = (self.f & (S | Z | PV)) | (self.a & (X | Y)) | c; }
                    2 => { let c = self.a >> 7; self.a = self.a << 1 | (self.f & C); self.f = (self.f & (S | Z | PV)) | (self.a & (X | Y)) | c; }
                    3 => { let c = self.a & 1; self.a = self.a >> 1 | (self.f & C) << 7; self.f = (self.f & (S | Z | PV)) | (self.a & (X | Y)) | c; }
                    4 => self.daa(),
                    5 => { self.a = !self.a; self.f = (self.f & (S | Z | PV | C)) | H | N | (self.a & (X | Y)); }
                    6 => { self.f = (self.f & (S | Z | PV)) | C | (self.a & (X | Y)); }
                    _ => { let c = self.f & C; self.f = (self.f & (S | Z | PV)) | (c << 4) | (c ^ C) | (self.a & (X | Y)); }
                },
            },
            1 => {
                if op == 0x76 { self.halted = true; }
                else if z == 6 { let a = self.addr(bus, ix); let v = bus.read(a); self.set_reg(bus, y, Idx::None, v); }   // LD r,(IX+d): r is the plain register
                else if y == 6 { let v = self.reg(bus, z, Idx::None); let a = self.addr(bus, ix); bus.write(a, v); }
                else { let v = self.reg(bus, z, ix); self.set_reg(bus, y, ix, v); }
            }
            2 => { let v = self.reg(bus, z, ix); self.alu(y, v); }
            _ => match z {
                0 => { if self.cond(y) { self.pc = self.pop(bus); cycles = 11; } }
                1 => if q == 0 { let v = self.pop(bus); self.set_rp2(p, ix, v); } else { match p {
                    0 => self.pc = self.pop(bus),
                    1 => { core::mem::swap(&mut self.b, &mut self.b2); core::mem::swap(&mut self.c, &mut self.c2); core::mem::swap(&mut self.d, &mut self.d2); core::mem::swap(&mut self.e, &mut self.e2); core::mem::swap(&mut self.h, &mut self.h2); core::mem::swap(&mut self.l, &mut self.l2); }
                    2 => self.pc = self.hlx(ix),
                    _ => self.sp = self.hlx(ix),
                } },
                2 => { let a = self.fetch16(bus); if self.cond(y) { self.pc = a; } }
                3 => match y {
                    0 => self.pc = self.fetch16(bus),
                    1 => return self.exec_cb(bus, ix),
                    2 => { let n = self.fetch(bus); bus.output((self.a as u16) << 8 | n as u16, self.a); }
                    3 => { let n = self.fetch(bus); self.a = bus.input((self.a as u16) << 8 | n as u16); }
                    4 => { let sp = self.sp; let v = self.read16(bus, sp); let h = self.hlx(ix); self.write16(bus, sp, h); self.set_hlx(ix, v); }
                    5 => { let (d, h) = (self.de(), self.hl()); self.set_de(h); self.set_hl(d); }
                    6 => { self.iff1 = false; self.iff2 = false; }
                    _ => self.ei_pending = true,
                },
                4 => { let a = self.fetch16(bus); if self.cond(y) { let pc = self.pc; self.push(bus, pc); self.pc = a; cycles = 17; } }
                5 => if q == 0 { let v = self.rp2(p, ix); self.push(bus, v); } else { match p {
                    0 => { let a = self.fetch16(bus); let pc = self.pc; self.push(bus, pc); self.pc = a; }
                    1 => return self.exec_indexed(bus, Idx::Ix),
                    2 => return self.exec_ed(bus),
                    _ => return self.exec_indexed(bus, Idx::Iy),
                } },
                6 => { let v = self.fetch(bus); self.alu(y, v); }
                _ => { let pc = self.pc; self.push(bus, pc); self.pc = (y * 8) as u16; }
            },
        }
        cycles
    }

    fn exec_cb<B: Bus>(&mut self, bus: &mut B, ix: Idx) -> u32 {
        // DDCB / FDCB: the displacement comes before the opcode, the operand is always memory
        let addr = if ix != Idx::None { Some(self.addr(bus, ix)) } else { None };
        if ix == Idx::None { self.r = self.r.wrapping_add(1); }
        let op = self.fetch(bus);
        let (x, y, z) = (op >> 6, (op >> 3) & 7, op & 7);
        let v = match addr { Some(a) => bus.read(a), None => self.reg(bus, z, Idx::None) };
        let mut cycles = if addr.is_some() { 23 } else if z == 6 { 15 } else { 8 };
        let out = match x {
            0 => Some(self.rot(y, v)),
            1 => {
                let bit = v & (1 << y) != 0;
                let xy = match addr { Some(a) => (a >> 8) as u8 & (X | Y), None => v & (X | Y) };
                self.f = (self.f & C) | H | if bit { 0 } else { Z | PV } | if y == 7 && bit { S } else { 0 } | xy;
                if addr.is_some() { cycles = 20; } else if z == 6 { cycles = 12; }
                None
            }
            2 => Some(v & !(1 << y)),
            _ => Some(v | (1 << y)),
        };
        if let Some(r) = out {
            match addr {
                Some(a) => { bus.write(a, r); if z != 6 { self.set_reg(bus, z, Idx::None, r); } }   // DDCB stores a copy in r[z] too
                None => self.set_reg(bus, z, Idx::None, r),
            }
        }
        cycles
    }

    fn exec_ed<B: Bus>(&mut self, bus: &mut B) -> u32 {
        self.r = self.r.wrapping_add(1);
        let op = self.fetch(bus);
        let (x, y, z) = (op >> 6, (op >> 3) & 7, op & 7);
        let (p, q) = (y >> 1, y & 1);
        let mut cycles = CYCLES_ED[op as usize] as u32;
        match x {
            1 => match z {
                0 => { let v = bus.input(self.bc()); self.f = (self.f & C) | szxy(v) | if parity(v) { PV } else { 0 }; if y != 6 { self.set_reg(bus, y, Idx::None, v); } }
                1 => { let v = if y == 6 { 0 } else { self.reg(bus, y, Idx::None) }; bus.output(self.bc(), v); }
                2 => { let (a, b) = (self.hl(), self.rp(p, Idx::None)); let r = if q == 0 { self.sbc16(a, b) } else { self.adc16(a, b) }; self.set_hl(r); }
                3 => { let a = self.fetch16(bus); if q == 0 { let v = self.rp(p, Idx::None); self.write16(bus, a, v); } else { let v = self.read16(bus, a); self.set_rp(p, Idx::None, v); } }
                4 => { let a = self.a; self.a = 0; self.sub8(a, false, true); }
                5 => { self.pc = self.pop(bus); self.iff1 = self.iff2; }
                6 => self.im = match y & 3 { 0 | 1 => 0, 2 => 1, _ => 2 },
                _ => match y {
                    0 => self.i = self.a,
                    1 => self.r = self.a,
                    2 => { self.a = self.i; self.f = (self.f & C) | szxy(self.a) | if self.iff2 { PV } else { 0 }; }
                    3 => { self.a = self.r; self.f = (self.f & C) | szxy(self.a) | if self.iff2 { PV } else { 0 }; }
                    4 => { let a = self.hl(); let m = bus.read(a); bus.write(a, (self.a & 0xF) << 4 | m >> 4); self.a = (self.a & 0xF0) | (m & 0xF); self.f = (self.f & C) | szxy(self.a) | if parity(self.a) { PV } else { 0 }; }
                    5 => { let a = self.hl(); let m = bus.read(a); bus.write(a, m << 4 | (self.a & 0xF)); self.a = (self.a & 0xF0) | (m >> 4); self.f = (self.f & C) | szxy(self.a) | if parity(self.a) { PV } else { 0 }; }
                    _ => {}
                },
            },
            2 if z < 4 && y >= 4 => {
                let inc = y & 1 == 0;
                let repeat = y >= 6;
                let step = |v: u16| if inc { v.wrapping_add(1) } else { v.wrapping_sub(1) };
                match z {
                    0 => { // LDI / LDD (R)
                        let (hl, de) = (self.hl(), self.de());
                        let v = bus.read(hl); bus.write(de, v);
                        self.set_hl(step(hl)); self.set_de(step(de));
                        let bc = self.bc().wrapping_sub(1); self.set_bc(bc);
                        let n = v.wrapping_add(self.a);
                        self.f = (self.f & (S | Z | C)) | if bc != 0 { PV } else { 0 } | (n & X) | if n & 2 != 0 { Y } else { 0 };
                        if repeat && bc != 0 { self.pc = self.pc.wrapping_sub(2); cycles = 21; }
                    }
                    1 => { // CPI / CPD (R)
                        let hl = self.hl();
                        let v = bus.read(hl);
                        let c = self.f & C;
                        let r = self.a.wrapping_sub(v);
                        let h = (self.a & 0xF) < (v & 0xF);
                        self.set_hl(step(hl));
                        let bc = self.bc().wrapping_sub(1); self.set_bc(bc);
                        let n = r.wrapping_sub(h as u8);
                        self.f = (r & S) | if r == 0 { Z } else { 0 } | if h { H } else { 0 } | if bc != 0 { PV } else { 0 } | N | c | (n & X) | if n & 2 != 0 { Y } else { 0 };
                        if repeat && bc != 0 && r != 0 { self.pc = self.pc.wrapping_sub(2); cycles = 21; }
                    }
                    2 => { // INI / IND (R)
                        let hl = self.hl();
                        let v = bus.input(self.bc());
                        bus.write(hl, v);
                        self.set_hl(step(hl));
                        self.b = self.b.wrapping_sub(1);
                        self.f = szxy(self.b) | N;
                        if repeat && self.b != 0 { self.pc = self.pc.wrapping_sub(2); cycles = 21; }
                    }
                    _ => { // OUTI / OUTD (R)
                        let hl = self.hl();
                        let v = bus.read(hl);
                        self.b = self.b.wrapping_sub(1);
                        bus.output(self.bc(), v);
                        self.set_hl(step(hl));
                        self.f = szxy(self.b) | N;
                        if repeat && self.b != 0 { self.pc = self.pc.wrapping_sub(2); cycles = 21; }
                    }
                }
            }
            _ => {}
        }
        cycles
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Ram(Vec<u8>, Vec<u8>);
    impl Bus for Ram {
        fn read(&mut self, a: u16) -> u8 { self.0[a as usize] }
        fn write(&mut self, a: u16, v: u8) { self.0[a as usize] = v; }
        fn input(&mut self, port: u16) -> u8 { (port & 0xFF) as u8 }
        fn output(&mut self, port: u16, v: u8) { self.1.push((port & 0xFF) as u8); self.1.push(v); }
    }
    fn run(code: &[u8], steps: usize) -> (Z80, Ram) {
        let mut ram = Ram(vec![0; 0x10000], vec![]);
        ram.0[..code.len()].copy_from_slice(code);
        let mut cpu = Z80::new();
        cpu.sp = 0xFF00;
        for _ in 0..steps { cpu.step(&mut ram); }
        (cpu, ram)
    }
    #[test]
    fn arithmetic_flags() {
        let (c, _) = run(&[0x3E, 0x0F, 0xC6, 0x01], 2);             // ld a,0x0F ; add a,1
        assert_eq!((c.a, c.f & (H | Z | C | N)), (0x10, H));
        let (c, _) = run(&[0x3E, 0x7F, 0xC6, 0x01], 2);             // overflow
        assert_eq!((c.a, c.f & (S | PV)), (0x80, S | PV));
        let (c, _) = run(&[0x3E, 0x00, 0xD6, 0x01], 2);             // sub 1 from 0
        assert_eq!((c.a, c.f & (S | C | N | H)), (0xFF, S | C | N | H));
        let (c, _) = run(&[0x3E, 0x15, 0xC6, 0x27, 0x27], 3);       // 15 + 27 = 42 in BCD
        assert_eq!(c.a, 0x42);
        let (c, _) = run(&[0x3E, 0x42, 0xD6, 0x15, 0x27], 3);       // 42 - 15 = 27 in BCD
        assert_eq!(c.a, 0x27);
        let (c, _) = run(&[0x21, 0xFF, 0x7F, 0x01, 0x01, 0x00, 0x09], 3);   // add hl,bc: 0x7FFF + 1
        assert_eq!((c.h, c.l, c.f & (H | C)), (0x80, 0x00, H));
        let (c, _) = run(&[0x37, 0x21, 0x00, 0x00, 0x01, 0x01, 0x00, 0xED, 0x42], 4);   // scf ; sbc hl,bc: 0 - 1 - 1
        assert_eq!((c.h, c.l, c.f & (S | C | N)), (0xFF, 0xFE, S | C | N));
    }
    #[test]
    fn branches_and_blocks() {
        // ld b,5 ; loop: djnz loop ; halt
        let (c, _) = run(&[0x06, 0x05, 0x10, 0xFE, 0x76], 7);
        assert_eq!((c.b, c.halted), (0, true));
        // ldir: copy 4 bytes from 0x100 to 0x200
        let mut code = vec![0x21, 0x00, 0x01, 0x11, 0x00, 0x02, 0x01, 0x04, 0x00, 0xED, 0xB0, 0x76];
        code.resize(0x104, 0); code[0x100..0x104].copy_from_slice(&[1, 2, 3, 4]);
        let (c, m) = run(&code, 9);
        assert_eq!((&m.0[0x200..0x204], c.b, c.c, c.f & PV), (&[1, 2, 3, 4][..], 0, 0, 0));
        // call / ret through the stack, with a conditional
        let (c, _) = run(&[0xCD, 0x06, 0x00, 0x3E, 0x07, 0x76, 0x3E, 0x01, 0xB7, 0xC0, 0x76], 6);
        assert_eq!((c.a, c.halted, c.sp), (0x07, true, 0xFF00));
    }
    #[test]
    fn indexed_and_bits() {
        // ld ix,0x300 ; ld (ix+2),0x55 ; set 1,(ix+2) ; ld a,(ix+2) ; bit 0,a
        let (c, m) = run(&[0xDD, 0x21, 0x00, 0x03, 0xDD, 0x36, 0x02, 0x55, 0xDD, 0xCB, 0x02, 0xCE, 0xDD, 0x7E, 0x02, 0xCB, 0x47], 5);
        assert_eq!((m.0[0x302], c.a, c.f & Z), (0x57, 0x57, 0));
        // ld hl,0x1234 ; ex de,hl ; exx ; ld hl,0x5678 ; exx
        let (c, _) = run(&[0x21, 0x34, 0x12, 0xEB, 0xD9, 0x21, 0x78, 0x56, 0xD9], 5);
        assert_eq!((c.d, c.e, c.h2, c.l2), (0x12, 0x34, 0x56, 0x78));
        // rotates: ld a,0x81 ; rlca ; rrc a (cb)
        let (c, _) = run(&[0x3E, 0x81, 0x07, 0xCB, 0x0F], 3);
        assert_eq!((c.a, c.f & C), (0x81, C));
        // ports: ld a,0x12 ; out (0x7F),a ; in a,(0x42)
        let (c, m) = run(&[0x3E, 0x12, 0xD3, 0x7F, 0xDB, 0x42], 3);
        assert_eq!((&m.1[..], c.a), (&[0x7F, 0x12][..], 0x42));
    }
    #[test]
    fn interrupts() {
        // im 1 ; ei ; nop ; halt — an IRQ lands at 0x38 (ret there), then the halt ends
        let mut code = vec![0xED, 0x56, 0xFB, 0x00, 0x76, 0x00];
        code.resize(0x40, 0); code[0x38] = 0xC9;
        let mut ram = Ram(vec![0; 0x10000], vec![]);
        ram.0[..code.len()].copy_from_slice(&code);
        let mut cpu = Z80::new(); cpu.sp = 0xFF00;
        for _ in 0..4 { cpu.step(&mut ram); }
        assert!(cpu.halted && cpu.iff1);
        assert_eq!(cpu.irq(&mut ram), 13);
        assert_eq!((cpu.pc, cpu.iff1, cpu.halted), (0x38, false, false));
        cpu.step(&mut ram);                        // ret
        assert_eq!(cpu.pc, 0x05);
        cpu.nmi = true; cpu.step(&mut ram);
        assert_eq!(cpu.pc, 0x66);
    }
}
