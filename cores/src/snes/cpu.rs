//! The 65C816 of the Super NES (the 5A22's core): 16-bit accumulator and index registers that the
//! M and X flags narrow to 8 bits, a 16-bit direct page and stack in bank 0, the data and program
//! bank registers, the emulation mode the chip starts in, every instruction and addressing mode,
//! decimal arithmetic, the block moves, and the interrupts with their native and emulation vectors.
//! Time is counted by the bus: every access is one call, every internal cycle one `idle`.

pub trait Bus {
    fn read(&mut self, a: u32) -> u8;
    fn write(&mut self, a: u32, v: u8);
    /// One internal cycle (6 master clocks).
    fn idle(&mut self);
}

pub const C: u8 = 0x01;
pub const Z: u8 = 0x02;
pub const I: u8 = 0x04;
pub const D: u8 = 0x08;
pub const X: u8 = 0x10;
pub const M: u8 = 0x20;
pub const V: u8 = 0x40;
pub const N: u8 = 0x80;

#[derive(Clone, Copy, PartialEq)]
enum Mode { Imm, Dp, DpX, DpY, DpInd, DpIndX, DpIndY, DpIndL, DpIndLY, Abs, AbsX, AbsY, AbsL, AbsLX, Sr, SrIndY }

crate::snap_struct!(Cpu { a, x, y, s, d, db, pb, pc, p, e, stopped, waiting });
#[derive(Clone, Default)]
pub struct Cpu {
    pub a: u16, pub x: u16, pub y: u16, pub s: u16, pub d: u16,
    pub db: u8, pub pb: u8, pub pc: u16, pub p: u8,
    pub e: bool,
    pub stopped: bool,
    pub waiting: bool,
}

impl Cpu {
    pub fn new() -> Cpu { Cpu { s: 0x1FF, p: M | X | I, e: true, ..Default::default() } }
    pub fn reset<B: Bus>(&mut self, bus: &mut B) {
        self.e = true; self.p = (self.p | M | X | I) & !D; self.s = 0x100 | (self.s & 0xFF);
        self.d = 0; self.db = 0; self.pb = 0; self.stopped = false; self.waiting = false;
        self.x &= 0xFF; self.y &= 0xFF;
        self.pc = self.read16(bus, 0xFFFC, true);
    }
    #[inline] pub fn m8(&self) -> bool { self.e || self.p & M != 0 }
    #[inline] pub fn x8(&self) -> bool { self.e || self.p & X != 0 }
    #[inline] fn flag(&mut self, f: u8, on: bool) { if on { self.p |= f } else { self.p &= !f } }
    #[inline] fn xi(&self) -> u16 { if self.x8() { self.x & 0xFF } else { self.x } }
    #[inline] fn yi(&self) -> u16 { if self.x8() { self.y & 0xFF } else { self.y } }

    fn fetch8<B: Bus>(&mut self, bus: &mut B) -> u8 {
        let v = bus.read((self.pb as u32) << 16 | self.pc as u32);
        self.pc = self.pc.wrapping_add(1);
        v
    }
    fn fetch16<B: Bus>(&mut self, bus: &mut B) -> u16 { let lo = self.fetch8(bus) as u16; lo | (self.fetch8(bus) as u16) << 8 }
    fn fetch24<B: Bus>(&mut self, bus: &mut B) -> u32 { let lo = self.fetch16(bus) as u32; lo | (self.fetch8(bus) as u32) << 16 }
    #[inline] fn next(a: u32, wrap16: bool) -> u32 { if wrap16 { (a & 0xFF0000) | (a.wrapping_add(1) & 0xFFFF) } else { a.wrapping_add(1) & 0xFFFFFF } }
    fn read16<B: Bus>(&mut self, bus: &mut B, a: u32, wrap16: bool) -> u16 {
        let lo = bus.read(a) as u16;
        lo | (bus.read(Self::next(a, wrap16)) as u16) << 8
    }
    fn write16<B: Bus>(&mut self, bus: &mut B, a: u32, v: u16, wrap16: bool) {
        bus.write(a, v as u8);
        bus.write(Self::next(a, wrap16), (v >> 8) as u8);
    }
    fn push8<B: Bus>(&mut self, bus: &mut B, v: u8) {
        bus.write(self.s as u32, v);
        self.s = if self.e { 0x100 | (self.s.wrapping_sub(1) & 0xFF) } else { self.s.wrapping_sub(1) };
    }
    fn pop8<B: Bus>(&mut self, bus: &mut B) -> u8 {
        self.s = if self.e { 0x100 | (self.s.wrapping_add(1) & 0xFF) } else { self.s.wrapping_add(1) };
        bus.read(self.s as u32)
    }
    fn push16<B: Bus>(&mut self, bus: &mut B, v: u16) { self.push8(bus, (v >> 8) as u8); self.push8(bus, v as u8); }
    fn pop16<B: Bus>(&mut self, bus: &mut B) -> u16 { let lo = self.pop8(bus) as u16; lo | (self.pop8(bus) as u16) << 8 }
    /// Pushes with no emulation-mode page wrap (PEA, PEI, PER and the 16-bit pushes in the real chip).
    fn push16_n<B: Bus>(&mut self, bus: &mut B, v: u16) {
        bus.write(self.s as u32, (v >> 8) as u8); self.s = self.s.wrapping_sub(1);
        bus.write(self.s as u32, v as u8); self.s = self.s.wrapping_sub(1);
        if self.e { self.s = 0x100 | (self.s & 0xFF); }
    }

    #[inline] fn nz(&mut self, v: u16, w8: bool) {
        if w8 { self.flag(Z, v & 0xFF == 0); self.flag(N, v & 0x80 != 0); } else { self.flag(Z, v == 0); self.flag(N, v & 0x8000 != 0); }
    }

    /// The effective address of a mode (and whether 16-bit operands wrap inside bank 0).
    fn ea<B: Bus>(&mut self, bus: &mut B, mode: Mode, write: bool) -> (u32, bool) {
        let dp_idle = |c: &mut Cpu, bus: &mut B| if c.d & 0xFF != 0 { bus.idle(); };
        match mode {
            Mode::Imm => unreachable!(),
            Mode::Dp => { let o = self.fetch8(bus) as u16; dp_idle(self, bus); (self.d.wrapping_add(o) as u32, true) }
            Mode::DpX => { let o = self.fetch8(bus) as u16; dp_idle(self, bus); bus.idle(); (self.d.wrapping_add(o).wrapping_add(self.xi()) as u32, true) }
            Mode::DpY => { let o = self.fetch8(bus) as u16; dp_idle(self, bus); bus.idle(); (self.d.wrapping_add(o).wrapping_add(self.yi()) as u32, true) }
            Mode::DpInd => { let o = self.fetch8(bus) as u16; dp_idle(self, bus); let p = self.read16(bus, self.d.wrapping_add(o) as u32, true); ((self.db as u32) << 16 | p as u32, false) }
            Mode::DpIndX => { let o = self.fetch8(bus) as u16; dp_idle(self, bus); bus.idle(); let p = self.read16(bus, self.d.wrapping_add(o).wrapping_add(self.xi()) as u32, true); ((self.db as u32) << 16 | p as u32, false) }
            Mode::DpIndY => {
                let o = self.fetch8(bus) as u16; dp_idle(self, bus);
                let p = self.read16(bus, self.d.wrapping_add(o) as u32, true) as u32;
                let y = self.yi() as u32;
                if write || !self.x8() || (p & 0xFF) + y > 0xFF { bus.idle(); }
                ((((self.db as u32) << 16) + p + y) & 0xFFFFFF, false)
            }
            Mode::DpIndL => { let o = self.fetch8(bus) as u16; dp_idle(self, bus); let a = self.d.wrapping_add(o) as u32; let lo = self.read16(bus, a, true) as u32; let hi = bus.read(Self::next(Self::next(a, true), true)) as u32; (hi << 16 | lo, false) }
            Mode::DpIndLY => { let o = self.fetch8(bus) as u16; dp_idle(self, bus); let a = self.d.wrapping_add(o) as u32; let lo = self.read16(bus, a, true) as u32; let hi = bus.read(Self::next(Self::next(a, true), true)) as u32; ((hi << 16 | lo).wrapping_add(self.yi() as u32) & 0xFFFFFF, false) }
            Mode::Abs => { let o = self.fetch16(bus) as u32; ((self.db as u32) << 16 | o, false) }
            Mode::AbsX => { let o = self.fetch16(bus) as u32; let x = self.xi() as u32; if write || !self.x8() || (o & 0xFF) + x > 0xFF { bus.idle(); } ((((self.db as u32) << 16) + o + x) & 0xFFFFFF, false) }
            Mode::AbsY => { let o = self.fetch16(bus) as u32; let y = self.yi() as u32; if write || !self.x8() || (o & 0xFF) + y > 0xFF { bus.idle(); } ((((self.db as u32) << 16) + o + y) & 0xFFFFFF, false) }
            Mode::AbsL => (self.fetch24(bus), false),
            Mode::AbsLX => { let a = self.fetch24(bus); (a.wrapping_add(self.xi() as u32) & 0xFFFFFF, false) }
            Mode::Sr => { let o = self.fetch8(bus) as u16; bus.idle(); (self.s.wrapping_add(o) as u32, true) }
            Mode::SrIndY => { let o = self.fetch8(bus) as u16; bus.idle(); let p = self.read16(bus, self.s.wrapping_add(o) as u32, true) as u32; bus.idle(); ((((self.db as u32) << 16) + p + self.yi() as u32) & 0xFFFFFF, false) }
        }
    }
    /// Reads an operand of 8 or 16 bits.
    fn operand<B: Bus>(&mut self, bus: &mut B, mode: Mode, w8: bool) -> u16 {
        if mode == Mode::Imm { return if w8 { self.fetch8(bus) as u16 } else { self.fetch16(bus) }; }
        let (a, wrap) = self.ea(bus, mode, false);
        if w8 { bus.read(a) as u16 } else { self.read16(bus, a, wrap) }
    }
    fn store<B: Bus>(&mut self, bus: &mut B, mode: Mode, v: u16, w8: bool) {
        let (a, wrap) = self.ea(bus, mode, true);
        if w8 { bus.write(a, v as u8) } else { self.write16(bus, a, v, wrap) }
    }
    fn rmw<B: Bus>(&mut self, bus: &mut B, mode: Mode, f: fn(&mut Cpu, u16, bool) -> u16) {
        let w8 = self.m8();
        let (a, wrap) = self.ea(bus, mode, true);
        let v = if w8 { bus.read(a) as u16 } else { self.read16(bus, a, wrap) };
        bus.idle();
        let r = f(self, v, w8);
        if w8 { bus.write(a, r as u8) } else { bus.write(Self::next(a, wrap), (r >> 8) as u8); bus.write(a, r as u8); }
    }

    // ---- arithmetic
    fn adc(&mut self, v: u16) {
        let w8 = self.m8();
        let (mask, sign) = if w8 { (0xFFu32, 0x80u32) } else { (0xFFFF, 0x8000) };
        let a = (self.a as u32) & mask; let v = (v as u32) & mask; let c = (self.p & C) as u32;
        let bin = a + v + c;
        let r = if self.p & D != 0 {
            let n = if w8 { 2 } else { 4 };
            let mut carry = c; let mut res = 0u32;
            for i in 0..n { let s = i * 4; let mut d = ((a >> s) & 0xF) + ((v >> s) & 0xF) + carry; if d > 9 { d += 6; } carry = (d > 0xF) as u32; res |= (d & 0xF) << s; }
            res | carry << (n * 4)
        } else { bin };
        self.flag(V, (!(a ^ v) & (a ^ bin) & sign) != 0);
        self.flag(C, r > mask);
        let r = (r & mask) as u16;
        self.a = if w8 { (self.a & 0xFF00) | r } else { r };
        self.nz(r, w8);
    }
    fn sbc(&mut self, v: u16) {
        let w8 = self.m8();
        let (mask, sign) = if w8 { (0xFFu32, 0x80u32) } else { (0xFFFF, 0x8000) };
        let a = (self.a as u32) & mask; let v = (v as u32) & mask; let c = (self.p & C) as u32;
        let nv = !v & mask;
        let bin = a + nv + c;
        let r = if self.p & D != 0 {
            let n = if w8 { 2 } else { 4 };
            let mut borrow = 1 - c as i32; let mut res = 0u32;
            for i in 0..n { let s = i * 4; let mut d = ((a >> s) & 0xF) as i32 - ((v >> s) & 0xF) as i32 - borrow; if d < 0 { d -= 6; borrow = 1; } else { borrow = 0; } res |= ((d & 0xF) as u32) << s; }
            res | ((1 - borrow) as u32) << (n * 4)
        } else { bin };
        self.flag(V, (!(a ^ nv) & (a ^ bin) & sign) != 0);
        self.flag(C, r > mask);
        let r = (r & mask) as u16;
        self.a = if w8 { (self.a & 0xFF00) | r } else { r };
        self.nz(r, w8);
    }
    fn cmp(&mut self, reg: u16, v: u16, w8: bool) {
        let (r, v) = if w8 { (reg & 0xFF, v & 0xFF) } else { (reg, v) };
        self.flag(C, r >= v);
        self.nz(r.wrapping_sub(v), w8);
    }
    fn set_a(&mut self, v: u16) { if self.m8() { self.a = (self.a & 0xFF00) | (v & 0xFF); self.nz(v, true); } else { self.a = v; self.nz(v, false); } }
    fn set_x(&mut self, v: u16) { if self.x8() { self.x = v & 0xFF; self.nz(v, true); } else { self.x = v; self.nz(v, false); } }
    fn set_y(&mut self, v: u16) { if self.x8() { self.y = v & 0xFF; self.nz(v, true); } else { self.y = v; self.nz(v, false); } }

    fn asl(&mut self, v: u16, w8: bool) -> u16 { let r = if w8 { self.flag(C, v & 0x80 != 0); (v << 1) & 0xFF } else { self.flag(C, v & 0x8000 != 0); v << 1 }; self.nz(r, w8); r }
    fn lsr(&mut self, v: u16, w8: bool) -> u16 { let v = if w8 { v & 0xFF } else { v }; self.flag(C, v & 1 != 0); let r = v >> 1; self.nz(r, w8); r }
    fn rol(&mut self, v: u16, w8: bool) -> u16 { let c = (self.p & C) as u16; let r = if w8 { self.flag(C, v & 0x80 != 0); ((v << 1) | c) & 0xFF } else { self.flag(C, v & 0x8000 != 0); (v << 1) | c }; self.nz(r, w8); r }
    fn ror(&mut self, v: u16, w8: bool) -> u16 { let c = (self.p & C) as u16; let v = if w8 { v & 0xFF } else { v }; self.flag(C, v & 1 != 0); let r = if w8 { (v >> 1) | c << 7 } else { (v >> 1) | c << 15 }; self.nz(r, w8); r }
    fn inc(&mut self, v: u16, w8: bool) -> u16 { let r = if w8 { v.wrapping_add(1) & 0xFF } else { v.wrapping_add(1) }; self.nz(r, w8); r }
    fn dec(&mut self, v: u16, w8: bool) -> u16 { let r = if w8 { v.wrapping_sub(1) & 0xFF } else { v.wrapping_sub(1) }; self.nz(r, w8); r }
    fn tsb(&mut self, v: u16, w8: bool) -> u16 { let a = if w8 { self.a & 0xFF } else { self.a }; self.flag(Z, (v & a) == 0); v | a }
    fn trb(&mut self, v: u16, w8: bool) -> u16 { let a = if w8 { self.a & 0xFF } else { self.a }; self.flag(Z, (v & a) == 0); v & !a }

    fn bit(&mut self, v: u16, imm: bool) {
        let w8 = self.m8();
        let a = if w8 { self.a & 0xFF } else { self.a };
        self.flag(Z, (v & a) == 0);
        if !imm { if w8 { self.flag(N, v & 0x80 != 0); self.flag(V, v & 0x40 != 0); } else { self.flag(N, v & 0x8000 != 0); self.flag(V, v & 0x4000 != 0); } }
    }
    fn branch<B: Bus>(&mut self, bus: &mut B, cond: bool) {
        let off = self.fetch8(bus) as i8 as i16;
        if cond {
            bus.idle();
            let np = self.pc.wrapping_add(off as u16);
            if self.e && (np & 0xFF00) != (self.pc & 0xFF00) { bus.idle(); }
            self.pc = np;
        }
    }
    /// Setting E forces M and X on and the registers to 8 bits; the stack returns to page 1.
    fn set_e(&mut self, e: bool) {
        self.e = e;
        if e { self.p |= M | X; self.x &= 0xFF; self.y &= 0xFF; self.s = 0x100 | (self.s & 0xFF); }
    }
    fn apply_p(&mut self) { if self.e { self.p |= M | X; } if self.p & X != 0 { self.x &= 0xFF; self.y &= 0xFF; } }

    // ---- interrupts
    fn interrupt<B: Bus>(&mut self, bus: &mut B, vector_native: u16, vector_emu: u16, brk: bool) {
        self.waiting = false;
        if !self.e { self.push8(bus, self.pb); }
        self.push16(bus, self.pc);
        let mut p = self.p;
        if self.e { if brk { p |= 0x10 } else { p &= !0x10 } }
        self.push8(bus, p);
        self.p = (self.p | I) & !D;
        self.pb = 0;
        let v = if self.e { vector_emu } else { vector_native };
        self.pc = self.read16(bus, v as u32, true);
    }
    pub fn nmi<B: Bus>(&mut self, bus: &mut B) { self.stopped = false; bus.idle(); bus.idle(); self.interrupt(bus, 0xFFEA, 0xFFFA, false); }
    /// Takes an IRQ if the I flag allows it; returns whether it was taken. A waiting CPU wakes either way.
    pub fn irq<B: Bus>(&mut self, bus: &mut B) -> bool {
        self.waiting = false;
        if self.p & I != 0 { return false; }
        bus.idle(); bus.idle();
        self.interrupt(bus, 0xFFEE, 0xFFFE, false);
        true
    }

    /// One instruction.
    pub fn step<B: Bus>(&mut self, bus: &mut B) {
        if self.stopped || self.waiting { bus.idle(); return; }
        let op = self.fetch8(bus);
        let m8 = self.m8(); let x8 = self.x8();
        use Mode::*;
        // group 1 (ORA AND EOR ADC STA LDA CMP SBC) by the low nibble
        let g1 = match op & 0x1F {
            0x01 => Some(DpIndX), 0x03 => Some(Sr), 0x05 => Some(Dp), 0x07 => Some(DpIndL), 0x09 => Some(Imm), 0x0D => Some(Abs), 0x0F => Some(AbsL),
            0x11 => Some(DpIndY), 0x12 => Some(DpInd), 0x13 => Some(SrIndY), 0x15 => Some(DpX), 0x17 => Some(DpIndLY), 0x19 => Some(AbsY), 0x1D => Some(AbsX), 0x1F => Some(AbsLX),
            _ => None,
        };
        if let Some(mode) = g1 {
            match op >> 5 {
                0 => { let v = self.operand(bus, mode, m8); let r = self.a | v; self.set_a(r); }
                1 => { let v = self.operand(bus, mode, m8); let r = self.a & v; self.set_a(if m8 { (self.a & 0xFF00) | (r & 0xFF) } else { r }); }
                2 => { let v = self.operand(bus, mode, m8); let r = self.a ^ v; self.set_a(r); }
                3 => { let v = self.operand(bus, mode, m8); self.adc(v); }
                4 => { let a = self.a; self.store(bus, mode, a, m8); }
                5 => { let v = self.operand(bus, mode, m8); self.set_a(v); }
                6 => { let v = self.operand(bus, mode, m8); let a = self.a; self.cmp(a, v, m8); }
                _ => { let v = self.operand(bus, mode, m8); self.sbc(v); }
            }
            return;
        }
        match op {
            // shifts and rotates
            0x0A => { bus.idle(); let a = self.a; let r = self.asl(a, m8); self.a = if m8 { (a & 0xFF00) | r } else { r }; }
            0x2A => { bus.idle(); let a = self.a; let r = self.rol(a, m8); self.a = if m8 { (a & 0xFF00) | r } else { r }; }
            0x4A => { bus.idle(); let a = self.a; let r = self.lsr(a, m8); self.a = if m8 { (a & 0xFF00) | r } else { r }; }
            0x6A => { bus.idle(); let a = self.a; let r = self.ror(a, m8); self.a = if m8 { (a & 0xFF00) | r } else { r }; }
            0x1A => { bus.idle(); let a = self.a; let r = self.inc(a, m8); self.a = if m8 { (a & 0xFF00) | r } else { r }; }
            0x3A => { bus.idle(); let a = self.a; let r = self.dec(a, m8); self.a = if m8 { (a & 0xFF00) | r } else { r }; }
            0x06 => self.rmw(bus, Dp, Cpu::asl), 0x0E => self.rmw(bus, Abs, Cpu::asl), 0x16 => self.rmw(bus, DpX, Cpu::asl), 0x1E => self.rmw(bus, AbsX, Cpu::asl),
            0x26 => self.rmw(bus, Dp, Cpu::rol), 0x2E => self.rmw(bus, Abs, Cpu::rol), 0x36 => self.rmw(bus, DpX, Cpu::rol), 0x3E => self.rmw(bus, AbsX, Cpu::rol),
            0x46 => self.rmw(bus, Dp, Cpu::lsr), 0x4E => self.rmw(bus, Abs, Cpu::lsr), 0x56 => self.rmw(bus, DpX, Cpu::lsr), 0x5E => self.rmw(bus, AbsX, Cpu::lsr),
            0x66 => self.rmw(bus, Dp, Cpu::ror), 0x6E => self.rmw(bus, Abs, Cpu::ror), 0x76 => self.rmw(bus, DpX, Cpu::ror), 0x7E => self.rmw(bus, AbsX, Cpu::ror),
            0xE6 => self.rmw(bus, Dp, Cpu::inc), 0xEE => self.rmw(bus, Abs, Cpu::inc), 0xF6 => self.rmw(bus, DpX, Cpu::inc), 0xFE => self.rmw(bus, AbsX, Cpu::inc),
            0xC6 => self.rmw(bus, Dp, Cpu::dec), 0xCE => self.rmw(bus, Abs, Cpu::dec), 0xD6 => self.rmw(bus, DpX, Cpu::dec), 0xDE => self.rmw(bus, AbsX, Cpu::dec),
            0x04 => self.rmw(bus, Dp, Cpu::tsb), 0x0C => self.rmw(bus, Abs, Cpu::tsb),
            0x14 => self.rmw(bus, Dp, Cpu::trb), 0x1C => self.rmw(bus, Abs, Cpu::trb),
            // BIT
            0x24 => { let v = self.operand(bus, Dp, m8); self.bit(v, false); }
            0x2C => { let v = self.operand(bus, Abs, m8); self.bit(v, false); }
            0x34 => { let v = self.operand(bus, DpX, m8); self.bit(v, false); }
            0x3C => { let v = self.operand(bus, AbsX, m8); self.bit(v, false); }
            0x89 => { let v = self.operand(bus, Imm, m8); self.bit(v, true); }
            // STZ
            0x64 => self.store(bus, Dp, 0, m8), 0x74 => self.store(bus, DpX, 0, m8), 0x9C => self.store(bus, Abs, 0, m8), 0x9E => self.store(bus, AbsX, 0, m8),
            // index loads and stores
            0xA2 => { let v = self.operand(bus, Imm, x8); self.set_x(v); }
            0xA6 => { let v = self.operand(bus, Dp, x8); self.set_x(v); }
            0xAE => { let v = self.operand(bus, Abs, x8); self.set_x(v); }
            0xB6 => { let v = self.operand(bus, DpY, x8); self.set_x(v); }
            0xBE => { let v = self.operand(bus, AbsY, x8); self.set_x(v); }
            0xA0 => { let v = self.operand(bus, Imm, x8); self.set_y(v); }
            0xA4 => { let v = self.operand(bus, Dp, x8); self.set_y(v); }
            0xAC => { let v = self.operand(bus, Abs, x8); self.set_y(v); }
            0xB4 => { let v = self.operand(bus, DpX, x8); self.set_y(v); }
            0xBC => { let v = self.operand(bus, AbsX, x8); self.set_y(v); }
            0x86 => { let x = self.x; self.store(bus, Dp, x, x8); }
            0x8E => { let x = self.x; self.store(bus, Abs, x, x8); }
            0x96 => { let x = self.x; self.store(bus, DpY, x, x8); }
            0x84 => { let y = self.y; self.store(bus, Dp, y, x8); }
            0x8C => { let y = self.y; self.store(bus, Abs, y, x8); }
            0x94 => { let y = self.y; self.store(bus, DpX, y, x8); }
            0xE0 => { let v = self.operand(bus, Imm, x8); let x = self.x; self.cmp(x, v, x8); }
            0xE4 => { let v = self.operand(bus, Dp, x8); let x = self.x; self.cmp(x, v, x8); }
            0xEC => { let v = self.operand(bus, Abs, x8); let x = self.x; self.cmp(x, v, x8); }
            0xC0 => { let v = self.operand(bus, Imm, x8); let y = self.y; self.cmp(y, v, x8); }
            0xC4 => { let v = self.operand(bus, Dp, x8); let y = self.y; self.cmp(y, v, x8); }
            0xCC => { let v = self.operand(bus, Abs, x8); let y = self.y; self.cmp(y, v, x8); }
            // branches
            0x10 => { let c = self.p & N == 0; self.branch(bus, c); }
            0x30 => { let c = self.p & N != 0; self.branch(bus, c); }
            0x50 => { let c = self.p & V == 0; self.branch(bus, c); }
            0x70 => { let c = self.p & V != 0; self.branch(bus, c); }
            0x90 => { let c = self.p & C == 0; self.branch(bus, c); }
            0xB0 => { let c = self.p & C != 0; self.branch(bus, c); }
            0xD0 => { let c = self.p & Z == 0; self.branch(bus, c); }
            0xF0 => { let c = self.p & Z != 0; self.branch(bus, c); }
            0x80 => self.branch(bus, true),
            0x82 => { let off = self.fetch16(bus); bus.idle(); self.pc = self.pc.wrapping_add(off); }
            // jumps and calls
            0x4C => { self.pc = self.fetch16(bus); }
            0x5C => { let a = self.fetch24(bus); self.pb = (a >> 16) as u8; self.pc = a as u16; }
            0x6C => { let p = self.fetch16(bus); self.pc = self.read16(bus, p as u32, true); }
            0x7C => { let p = self.fetch16(bus).wrapping_add(self.xi()); bus.idle(); self.pc = self.read16(bus, (self.pb as u32) << 16 | p as u32, true); }
            0xDC => { let p = self.fetch16(bus); let lo = self.read16(bus, p as u32, true); let hi = bus.read(p.wrapping_add(2) as u32); self.pb = hi; self.pc = lo; }
            0x20 => { let a = self.fetch16(bus); bus.idle(); let r = self.pc.wrapping_sub(1); self.push16(bus, r); self.pc = a; }
            0xFC => { let a = self.fetch16(bus).wrapping_add(self.xi()); let r = self.pc.wrapping_sub(1); self.push16_n(bus, r); bus.idle(); self.pc = self.read16(bus, (self.pb as u32) << 16 | a as u32, true); }
            0x22 => { let a = self.fetch24(bus); let pb = self.pb; self.push8(bus, pb); bus.idle(); let r = self.pc.wrapping_sub(1); self.push16_n(bus, r); self.pb = (a >> 16) as u8; self.pc = a as u16; }
            0x60 => { bus.idle(); bus.idle(); self.pc = self.pop16(bus).wrapping_add(1); bus.idle(); }
            0x6B => { bus.idle(); bus.idle(); self.pc = self.pop16(bus).wrapping_add(1); self.pb = self.pop8(bus); if self.e { self.s = 0x100 | (self.s & 0xFF); } }
            0x40 => { bus.idle(); bus.idle(); self.p = self.pop8(bus); self.pc = self.pop16(bus); if !self.e { self.pb = self.pop8(bus); } self.apply_p(); }
            // stack
            0x08 => { bus.idle(); let p = self.p; self.push8(bus, p); }
            0x28 => { bus.idle(); bus.idle(); self.p = self.pop8(bus); self.apply_p(); }
            0x48 => { bus.idle(); if m8 { let a = self.a as u8; self.push8(bus, a); } else { let a = self.a; self.push16(bus, a); } }
            0x68 => { bus.idle(); bus.idle(); let v = if m8 { self.pop8(bus) as u16 } else { self.pop16(bus) }; self.set_a(v); }
            0x5A => { bus.idle(); if x8 { let y = self.y as u8; self.push8(bus, y); } else { let y = self.y; self.push16(bus, y); } }
            0x7A => { bus.idle(); bus.idle(); let v = if x8 { self.pop8(bus) as u16 } else { self.pop16(bus) }; self.set_y(v); }
            0xDA => { bus.idle(); if x8 { let x = self.x as u8; self.push8(bus, x); } else { let x = self.x; self.push16(bus, x); } }
            0xFA => { bus.idle(); bus.idle(); let v = if x8 { self.pop8(bus) as u16 } else { self.pop16(bus) }; self.set_x(v); }
            0x0B => { bus.idle(); let d = self.d; self.push16_n(bus, d); }
            0x2B => { bus.idle(); bus.idle(); let v = self.pop16(bus); self.d = v; self.nz(v, false); }
            0x4B => { bus.idle(); let pb = self.pb; self.push8(bus, pb); }
            0x8B => { bus.idle(); let db = self.db; self.push8(bus, db); }
            0xAB => { bus.idle(); bus.idle(); let v = self.pop8(bus); self.db = v; self.nz(v as u16, true); }
            0xF4 => { let v = self.fetch16(bus); self.push16_n(bus, v); }
            0xD4 => { let o = self.fetch8(bus) as u16; if self.d & 0xFF != 0 { bus.idle(); } let v = self.read16(bus, self.d.wrapping_add(o) as u32, true); self.push16_n(bus, v); }
            0x62 => { let o = self.fetch16(bus); bus.idle(); let v = self.pc.wrapping_add(o); self.push16_n(bus, v); }
            // flags
            0x18 => { bus.idle(); self.p &= !C; }
            0x38 => { bus.idle(); self.p |= C; }
            0x58 => { bus.idle(); self.p &= !I; }
            0x78 => { bus.idle(); self.p |= I; }
            0xB8 => { bus.idle(); self.p &= !V; }
            0xD8 => { bus.idle(); self.p &= !D; }
            0xF8 => { bus.idle(); self.p |= D; }
            0xC2 => { let v = self.fetch8(bus); bus.idle(); self.p &= !v; self.apply_p(); }
            0xE2 => { let v = self.fetch8(bus); bus.idle(); self.p |= v; self.apply_p(); }
            0xFB => { bus.idle(); let c = self.p & C != 0; let e = self.e; self.flag(C, e); self.set_e(c); }
            // transfers
            0xAA => { bus.idle(); let a = self.a; self.set_x(a); }
            0xA8 => { bus.idle(); let a = self.a; self.set_y(a); }
            0x8A => { bus.idle(); let x = self.x; self.set_a(x); }
            0x98 => { bus.idle(); let y = self.y; self.set_a(y); }
            0xBA => { bus.idle(); let s = self.s; self.set_x(s); }
            0x9A => { bus.idle(); self.s = if self.e { 0x100 | (self.x & 0xFF) } else { self.x }; }
            0x9B => { bus.idle(); let x = self.x; self.set_y(x); }
            0xBB => { bus.idle(); let y = self.y; self.set_x(y); }
            0x5B => { bus.idle(); self.d = self.a; let d = self.d; self.nz(d, false); }
            0x7B => { bus.idle(); self.a = self.d; let a = self.a; self.nz(a, false); }
            0x1B => { bus.idle(); self.s = if self.e { 0x100 | (self.a & 0xFF) } else { self.a }; }
            0x3B => { bus.idle(); self.a = self.s; let a = self.a; self.nz(a, false); }
            0xEB => { bus.idle(); bus.idle(); self.a = self.a.rotate_right(8); let a = self.a; self.nz(a, true); }
            // increments
            0xE8 => { bus.idle(); let x = self.x.wrapping_add(1); self.set_x(x); }
            0xC8 => { bus.idle(); let y = self.y.wrapping_add(1); self.set_y(y); }
            0xCA => { bus.idle(); let x = self.x.wrapping_sub(1); self.set_x(x); }
            0x88 => { bus.idle(); let y = self.y.wrapping_sub(1); self.set_y(y); }
            // the rest
            0xEA => bus.idle(),
            0x42 => { self.fetch8(bus); }
            0x00 => { self.fetch8(bus); self.interrupt(bus, 0xFFE6, 0xFFFE, true); }
            0x02 => { self.fetch8(bus); self.interrupt(bus, 0xFFE4, 0xFFF4, true); }
            0xDB => { bus.idle(); bus.idle(); self.stopped = true; }
            0xCB => { bus.idle(); bus.idle(); self.waiting = true; }
            0x44 | 0x54 => {
                // MVP / MVN: one byte per step, the instruction repeats while A != $FFFF
                let dst_bank = self.fetch8(bus); let src_bank = self.fetch8(bus);
                self.db = dst_bank;
                let v = bus.read((src_bank as u32) << 16 | self.xi() as u32);
                bus.write((dst_bank as u32) << 16 | self.yi() as u32, v);
                bus.idle(); bus.idle();
                let step: u16 = if op == 0x44 { 0xFFFF } else { 1 };
                self.x = self.x.wrapping_add(step); self.y = self.y.wrapping_add(step);
                if x8 { self.x &= 0xFF; self.y &= 0xFF; }
                self.a = self.a.wrapping_sub(1);
                if self.a != 0xFFFF { self.pc = self.pc.wrapping_sub(3); }
            }
            _ => unreachable!("65c816 opcode {op:02X}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;

    struct Mem { m: Vec<u8>, cycles: u32 }
    impl Bus for Mem {
        fn read(&mut self, a: u32) -> u8 { self.cycles += 1; self.m[(a & 0x1FFFF) as usize] }
        fn write(&mut self, a: u32, v: u8) { self.cycles += 1; self.m[(a & 0x1FFFF) as usize] = v; }
        fn idle(&mut self) { self.cycles += 1; }
    }
    fn run(code: &[u8], steps: usize) -> (Cpu, Mem) {
        let mut m = Mem { m: vec![0; 0x20000], cycles: 0 };
        m.m[0xFFFC] = 0x00; m.m[0xFFFD] = 0x80;
        m.m[0x8000..0x8000 + code.len()].copy_from_slice(code);
        let mut c = Cpu::new();
        c.reset(&mut m);
        for _ in 0..steps { c.step(&mut m); }
        (c, m)
    }

    #[test]
    fn native_mode_and_widths() {
        // CLC XCE (native), REP #$30 (16-bit), LDA #$1234, TAX, SEP #$20, LDA #$56, XBA, STA $00
        let (c, m) = run(&[0x18, 0xFB, 0xC2, 0x30, 0xA9, 0x34, 0x12, 0xAA, 0xE2, 0x20, 0xA9, 0x56, 0xEB, 0x85, 0x00], 9);
        assert!(!c.e);
        assert_eq!(c.x, 0x1234);
        assert_eq!(c.a, 0x5612);   // XBA swapped the bytes: A = $12 (low) $56 (high)
        assert_eq!(m.m[0], 0x12);
        assert_eq!(c.p & M, M); assert_eq!(c.p & X, 0);
    }

    #[test]
    fn arithmetic_flags_and_decimal() {
        // CLC, LDA #$7F, ADC #$01 -> $80, V set, N set
        let (c, _) = run(&[0x18, 0xA9, 0x7F, 0x69, 0x01], 3);
        assert_eq!(c.a & 0xFF, 0x80); assert_eq!(c.p & (V | N), V | N); assert_eq!(c.p & C, 0);
        // SED, SEC, LDA #$19, ADC #$01 -> $21 (decimal 19 + 1 + carry)
        let (c, _) = run(&[0xF8, 0x38, 0xA9, 0x19, 0x69, 0x01], 4);
        assert_eq!(c.a & 0xFF, 0x21); assert_eq!(c.p & C, 0);
        // SED, SEC, LDA #$10, SBC #$01 -> $09
        let (c, _) = run(&[0xF8, 0x38, 0xA9, 0x10, 0xE9, 0x01], 4);
        assert_eq!(c.a & 0xFF, 0x09); assert_eq!(c.p & C, C);
        // 16-bit: CLC XCE REP #$20 LDA #$FFFF CLC ADC #$0001 -> 0, Z and C
        let (c, _) = run(&[0x18, 0xFB, 0xC2, 0x20, 0xA9, 0xFF, 0xFF, 0x18, 0x69, 0x01, 0x00], 6);
        assert_eq!(c.a, 0); assert_eq!(c.p & (Z | C), Z | C);
        // CMP: LDA #$10 CMP #$20 -> C clear, N set
        let (c, _) = run(&[0xA9, 0x10, 0xC9, 0x20], 2);
        assert_eq!(c.p & C, 0); assert_eq!(c.p & N, N);
    }

    #[test]
    fn addressing_modes_stack_and_moves() {
        // native 16-bit: LDA #$BEEF, STA $1000, LDX #$0002, LDA $0FFE,X -> $BEEF; LDA #$0012, TCD, LDY #$0001, LDA #$AA55, STA ($00),Y via pointer at D
        let code = [
            0x18, 0xFB, 0xC2, 0x30,             // native, 16-bit A and X
            0xA9, 0xEF, 0xBE,                   // LDA #$BEEF
            0x8D, 0x00, 0x10,                   // STA $1000
            0xA2, 0x02, 0x00,                   // LDX #2
            0xBD, 0xFE, 0x0F,                   // LDA $0FFE,X
            0x48,                               // PHA
            0xA9, 0x00, 0x20,                   // LDA #$2000
            0x85, 0x10,                         // STA $10 (pointer)
            0xA0, 0x04, 0x00,                   // LDY #4
            0xA9, 0x55, 0xAA,                   // LDA #$AA55
            0x91, 0x10,                         // STA ($10),Y  -> $2004
            0x68,                               // PLA -> $BEEF
            0xA9, 0x01, 0x00,                   // LDA #1   (MVN count: 2 bytes)
            0xA2, 0x04, 0x20,                   // LDX #$2004
            0xA0, 0x00, 0x30,                   // LDY #$3000
            0x54, 0x00, 0x00,                   // MVN $00,$00
            0x54, 0x00, 0x00,                   // (repeats in place: the same 3 bytes again)
        ];
        let (c, m) = run(&code, 19);
        assert_eq!(m.m[0x1000], 0xEF); assert_eq!(m.m[0x1001], 0xBE);
        assert_eq!(m.m[0x2004], 0x55); assert_eq!(m.m[0x2005], 0xAA);
        assert_eq!(c.a, 0xFFFF);                 // the move finished
        assert_eq!(m.m[0x3000], 0x55); assert_eq!(m.m[0x3001], 0xAA);
        assert_eq!(c.x, 0x2006); assert_eq!(c.y, 0x3002);
        assert_eq!(c.s, 0x1FF);                  // PHA / PLA balanced, native stack
    }

    #[test]
    fn interrupts_and_subroutines() {
        let mut m = Mem { m: vec![0; 0x20000], cycles: 0 };
        m.m[0xFFFC] = 0x00; m.m[0xFFFD] = 0x80;
        m.m[0xFFEA] = 0x00; m.m[0xFFEB] = 0x90;   // native NMI vector
        m.m[0xFFFE] = 0x00; m.m[0xFFFF] = 0xA0;   // emulation BRK / IRQ vector
        // $8000: CLC XCE; JSR $8100; JSL $018200; WAI
        m.m[0x8000..0x800B].copy_from_slice(&[0x18, 0xFB, 0x20, 0x00, 0x81, 0x22, 0x00, 0x82, 0x01, 0xCB, 0xEA]);
        m.m[0x8100..0x8104].copy_from_slice(&[0xA9, 0x11, 0x60, 0xEA]);         // LDA #$11; RTS
        m.m[0x18200..0x18204].copy_from_slice(&[0xA2, 0x22, 0x6B, 0xEA]);       // LDX #$22; RTL
        m.m[0x9000..0x9002].copy_from_slice(&[0xE8, 0x40]);                     // NMI: INX; RTI
        let mut c = Cpu::new();
        c.reset(&mut m);
        for _ in 0..8 { c.step(&mut m); }
        assert_eq!(c.a & 0xFF, 0x11); assert_eq!(c.x, 0x22); assert_eq!(c.pb, 0); assert_eq!(c.pc, 0x8009);
        c.step(&mut m); assert!(c.waiting);
        c.nmi(&mut m);
        assert!(!c.waiting); assert_eq!(c.pc, 0x9000); assert_eq!(c.p & I, I);
        c.step(&mut m); c.step(&mut m);
        assert_eq!(c.x, 0x23); assert_eq!(c.pc, 0x800A); assert_eq!(c.s, 0x1FF);
        // the IRQ is masked by I only; SEI then irq() returns false
        c.p |= I; assert!(!c.irq(&mut m));
        c.p &= !I; assert!(c.irq(&mut m)); assert_eq!(c.pc, 0); // native IRQ vector unset -> $0000
        // emulation BRK pushes with B set and vectors through $FFFE
        let mut c2 = Cpu::new(); c2.reset(&mut m);
        m.m[0x8000] = 0x00; m.m[0x8001] = 0x00;
        c2.step(&mut m);
        assert_eq!(c2.pc, 0xA000); assert_eq!(m.m[0x1FD] & 0x10, 0x10); assert_eq!(c2.s, 0x1FC);
    }
}
