//! WDC 65C816, the SNES main processor (interpreter).
//!
//! The processor only talks to the rest of the console through [`Bus`]: every memory access
//! goes through it (and is charged its real cost in master-clock cycles there), and `idle`
//! charges the internal cycles some instructions spend.

pub trait Bus {
    fn read(&mut self, addr: u32) -> u8;
    fn write(&mut self, addr: u32, v: u8);
    /// One internal cycle (6 master clocks).
    fn idle(&mut self);
    /// Interrupt lines, sampled before each instruction.
    fn nmi_pending(&mut self) -> bool;
    fn irq_line(&self) -> bool;
}

const C: u8 = 0x01;
const Z: u8 = 0x02;
const I: u8 = 0x04;
const D: u8 = 0x08;
const X: u8 = 0x10;
const M: u8 = 0x20;
const V: u8 = 0x40;
const N: u8 = 0x80;

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Dp, DpX, DpY, DpInd, DpIndX, DpIndY, DpIndLong, DpIndLongY,
    Abs, AbsX, AbsY, Long, LongX, Sr, SrIndY,
}

pub struct Cpu {
    pub a: u16,
    pub x: u16,
    pub y: u16,
    pub s: u16,
    pub d: u16,
    pub db: u8,
    pub pb: u8,
    pub pc: u16,
    pub p: u8,
    pub e: bool,
    pub waiting: bool,
    pub stopped: bool,
}

impl Cpu {
    pub fn new() -> Self {
        Cpu { a: 0, x: 0, y: 0, s: 0x01FF, d: 0, db: 0, pb: 0, pc: 0, p: M | X | I, e: true, waiting: false, stopped: false }
    }

    pub fn reset(&mut self, bus: &mut impl Bus) {
        self.e = true;
        self.p = M | X | I;
        self.d = 0;
        self.db = 0;
        self.pb = 0;
        self.s = 0x01FF;
        self.x &= 0xFF;
        self.y &= 0xFF;
        self.waiting = false;
        self.stopped = false;
        let lo = bus.read(0xFFFC) as u16;
        let hi = bus.read(0xFFFD) as u16;
        self.pc = lo | hi << 8;
    }

    #[inline] fn m8(&self) -> bool { self.p & M != 0 }
    #[inline] fn x8(&self) -> bool { self.p & X != 0 }

    fn set_p(&mut self, v: u8) {
        self.p = v;
        if self.e { self.p |= M | X; }
        if self.p & X != 0 { self.x &= 0xFF; self.y &= 0xFF; }
    }

    #[inline]
    fn nz8(&mut self, v: u8) {
        self.p = (self.p & !(N | Z)) | (v & N) | if v == 0 { Z } else { 0 };
    }
    #[inline]
    fn nz16(&mut self, v: u16) {
        self.p = (self.p & !(N | Z)) | ((v >> 8) as u8 & N) | if v == 0 { Z } else { 0 };
    }

    // ---------------------------------------------------------------- fetching
    #[inline]
    fn fetch(&mut self, bus: &mut impl Bus) -> u8 {
        let v = bus.read((self.pb as u32) << 16 | self.pc as u32);
        self.pc = self.pc.wrapping_add(1);
        v
    }
    #[inline]
    fn fetch16(&mut self, bus: &mut impl Bus) -> u16 {
        let lo = self.fetch(bus) as u16;
        lo | (self.fetch(bus) as u16) << 8
    }
    #[inline]
    fn fetch24(&mut self, bus: &mut impl Bus) -> u32 {
        let lo = self.fetch16(bus) as u32;
        lo | (self.fetch(bus) as u32) << 16
    }

    // ---------------------------------------------------------------- stack
    fn push(&mut self, bus: &mut impl Bus, v: u8) {
        bus.write(self.s as u32, v);
        self.s = self.s.wrapping_sub(1);
        if self.e { self.s = 0x0100 | (self.s & 0xFF); }
    }
    fn pull(&mut self, bus: &mut impl Bus) -> u8 {
        self.s = self.s.wrapping_add(1);
        if self.e { self.s = 0x0100 | (self.s & 0xFF); }
        bus.read(self.s as u32)
    }
    fn push16(&mut self, bus: &mut impl Bus, v: u16) {
        self.push(bus, (v >> 8) as u8);
        self.push(bus, v as u8);
    }
    fn pull16(&mut self, bus: &mut impl Bus) -> u16 {
        let lo = self.pull(bus) as u16;
        lo | (self.pull(bus) as u16) << 8
    }

    // ---------------------------------------------------------------- addressing
    /// Direct-page read of a 16-bit pointer at d+off (wraps in bank 0).
    fn dp_ptr(&mut self, bus: &mut impl Bus, off: u16) -> u16 {
        let a = self.d.wrapping_add(off);
        let lo = bus.read(a as u32) as u16;
        let hi = bus.read(a.wrapping_add(1) as u32) as u16;
        lo | hi << 8
    }

    /// Effective address; the flag says the address lives in bank 0 and wraps at 16 bits.
    fn ea(&mut self, bus: &mut impl Bus, mode: Mode, write: bool) -> (u32, bool) {
        let dbase = (self.db as u32) << 16;
        match mode {
            Mode::Dp => {
                let o = self.fetch(bus) as u16;
                if self.d & 0xFF != 0 { bus.idle(); }
                (self.d.wrapping_add(o) as u32, true)
            }
            Mode::DpX | Mode::DpY => {
                let o = self.fetch(bus) as u16;
                if self.d & 0xFF != 0 { bus.idle(); }
                bus.idle();
                let r = if mode == Mode::DpX { self.x } else { self.y };
                if self.e && self.d & 0xFF == 0 {
                    ((self.d & 0xFF00) | (o.wrapping_add(r) & 0xFF)) as u32
                } else {
                    self.d.wrapping_add(o).wrapping_add(r) as u32
                }
                .then_bank0()
            }
            Mode::DpInd => {
                let o = self.fetch(bus) as u16;
                if self.d & 0xFF != 0 { bus.idle(); }
                let p = self.dp_ptr(bus, o);
                ((dbase + p as u32) & 0xFF_FFFF, false)
            }
            Mode::DpIndX => {
                let o = self.fetch(bus) as u16;
                if self.d & 0xFF != 0 { bus.idle(); }
                bus.idle();
                let p = self.dp_ptr(bus, o.wrapping_add(self.x));
                ((dbase + p as u32) & 0xFF_FFFF, false)
            }
            Mode::DpIndY => {
                let o = self.fetch(bus) as u16;
                if self.d & 0xFF != 0 { bus.idle(); }
                let p = self.dp_ptr(bus, o);
                if write || !self.x8() || (p & 0xFF00) != (p.wrapping_add(self.y) & 0xFF00) { bus.idle(); }
                ((dbase + p as u32 + self.y as u32) & 0xFF_FFFF, false)
            }
            Mode::DpIndLong | Mode::DpIndLongY => {
                let o = self.fetch(bus) as u16;
                if self.d & 0xFF != 0 { bus.idle(); }
                let a = self.d.wrapping_add(o);
                let lo = bus.read(a as u32) as u32;
                let mid = bus.read(a.wrapping_add(1) as u32) as u32;
                let hi = bus.read(a.wrapping_add(2) as u32) as u32;
                let p = lo | mid << 8 | hi << 16;
                let add = if mode == Mode::DpIndLongY { self.y as u32 } else { 0 };
                ((p + add) & 0xFF_FFFF, false)
            }
            Mode::Abs => {
                let a = self.fetch16(bus) as u32;
                (dbase | a, false)
            }
            Mode::AbsX | Mode::AbsY => {
                let a = self.fetch16(bus);
                let r = if mode == Mode::AbsX { self.x } else { self.y };
                if write || !self.x8() || (a & 0xFF00) != (a.wrapping_add(r) & 0xFF00) { bus.idle(); }
                ((dbase + a as u32 + r as u32) & 0xFF_FFFF, false)
            }
            Mode::Long => (self.fetch24(bus), false),
            Mode::LongX => ((self.fetch24(bus) + self.x as u32) & 0xFF_FFFF, false),
            Mode::Sr => {
                let o = self.fetch(bus) as u16;
                bus.idle();
                (self.s.wrapping_add(o) as u32, true)
            }
            Mode::SrIndY => {
                let o = self.fetch(bus) as u16;
                bus.idle();
                let a = self.s.wrapping_add(o);
                let lo = bus.read(a as u32) as u16;
                let hi = bus.read(a.wrapping_add(1) as u32) as u16;
                bus.idle();
                ((dbase + (lo | hi << 8) as u32 + self.y as u32) & 0xFF_FFFF, false)
            }
        }
    }

    fn next_addr(a: u32, bank0: bool) -> u32 {
        if bank0 { (a as u16).wrapping_add(1) as u32 } else { (a + 1) & 0xFF_FFFF }
    }

    fn rd(&mut self, bus: &mut impl Bus, a: (u32, bool), wide: bool) -> u16 {
        let lo = bus.read(a.0) as u16;
        if !wide { return lo; }
        lo | (bus.read(Self::next_addr(a.0, a.1)) as u16) << 8
    }
    fn wr(&mut self, bus: &mut impl Bus, a: (u32, bool), v: u16, wide: bool) {
        if wide {
            bus.write(a.0, v as u8);
            bus.write(Self::next_addr(a.0, a.1), (v >> 8) as u8);
        } else {
            bus.write(a.0, v as u8);
        }
    }

    /// Operand for an accumulator-sized ("M") instruction: immediate or memory.
    fn opm(&mut self, bus: &mut impl Bus, mode: Option<Mode>) -> u16 {
        match mode {
            None => if self.m8() { self.fetch(bus) as u16 } else { self.fetch16(bus) },
            Some(m) => { let a = self.ea(bus, m, false); let w = !self.m8(); self.rd(bus, a, w) }
        }
    }
    fn opx(&mut self, bus: &mut impl Bus, mode: Option<Mode>) -> u16 {
        match mode {
            None => if self.x8() { self.fetch(bus) as u16 } else { self.fetch16(bus) },
            Some(m) => { let a = self.ea(bus, m, false); let w = !self.x8(); self.rd(bus, a, w) }
        }
    }

    // ---------------------------------------------------------------- ALU
    fn ora(&mut self, v: u16) {
        if self.m8() { let r = (self.a as u8) | v as u8; self.a = (self.a & 0xFF00) | r as u16; self.nz8(r); }
        else { self.a |= v; let a = self.a; self.nz16(a); }
    }
    fn and(&mut self, v: u16) {
        if self.m8() { let r = (self.a as u8) & v as u8; self.a = (self.a & 0xFF00) | r as u16; self.nz8(r); }
        else { self.a &= v; let a = self.a; self.nz16(a); }
    }
    fn eor(&mut self, v: u16) {
        if self.m8() { let r = (self.a as u8) ^ v as u8; self.a = (self.a & 0xFF00) | r as u16; self.nz8(r); }
        else { self.a ^= v; let a = self.a; self.nz16(a); }
    }
    fn lda(&mut self, v: u16) {
        if self.m8() { self.a = (self.a & 0xFF00) | (v & 0xFF); self.nz8(v as u8); }
        else { self.a = v; self.nz16(v); }
    }
    fn ldx(&mut self, v: u16) {
        if self.x8() { self.x = v & 0xFF; self.nz8(v as u8); } else { self.x = v; self.nz16(v); }
    }
    fn ldy(&mut self, v: u16) {
        if self.x8() { self.y = v & 0xFF; self.nz8(v as u8); } else { self.y = v; self.nz16(v); }
    }
    fn cmp(&mut self, reg: u16, v: u16, eight: bool) {
        if eight {
            let r = (reg as u8).wrapping_sub(v as u8);
            self.p = (self.p & !C) | if reg as u8 >= v as u8 { C } else { 0 };
            self.nz8(r);
        } else {
            let r = reg.wrapping_sub(v);
            self.p = (self.p & !C) | if reg >= v { C } else { 0 };
            self.nz16(r);
        }
    }
    fn bit(&mut self, v: u16, imm: bool) {
        if self.m8() {
            let r = self.a as u8 & v as u8;
            self.p = (self.p & !Z) | if r == 0 { Z } else { 0 };
            if !imm { self.p = (self.p & !(N | V)) | (v as u8 & (N | V)); }
        } else {
            let r = self.a & v;
            self.p = (self.p & !Z) | if r == 0 { Z } else { 0 };
            if !imm { self.p = (self.p & !(N | V)) | ((v >> 8) as u8 & (N | V)); }
        }
    }

    fn adc(&mut self, v: u16) {
        let c = (self.p & C) as i32;
        if self.m8() {
            let a = (self.a & 0xFF) as i32;
            let b = (v & 0xFF) as i32;
            let mut r;
            if self.p & D == 0 {
                r = a + b + c;
            } else {
                r = (a & 0x0F) + (b & 0x0F) + c;
                if r > 0x09 { r += 0x06; }
                let carry = if r > 0x0F { 0x10 } else { 0 };
                r = (a & 0xF0) + (b & 0xF0) + carry + (r & 0x0F);
            }
            let ov = !(a ^ b) & (a ^ r) & 0x80 != 0;
            if self.p & D != 0 && r > 0x9F { r += 0x60; }
            self.p = (self.p & !(C | V)) | if r > 0xFF { C } else { 0 } | if ov { V } else { 0 };
            let r = r as u8;
            self.a = (self.a & 0xFF00) | r as u16;
            self.nz8(r);
        } else {
            let a = self.a as i32;
            let b = v as i32;
            let mut r;
            if self.p & D == 0 {
                r = a + b + c;
            } else {
                r = (a & 0x000F) + (b & 0x000F) + c;
                if r > 0x0009 { r += 0x0006; }
                let c1 = if r > 0x000F { 0x0010 } else { 0 };
                r = (a & 0x00F0) + (b & 0x00F0) + c1 + (r & 0x000F);
                if r > 0x009F { r += 0x0060; }
                let c2 = if r > 0x00FF { 0x0100 } else { 0 };
                r = (a & 0x0F00) + (b & 0x0F00) + c2 + (r & 0x00FF);
                if r > 0x09FF { r += 0x0600; }
                let c3 = if r > 0x0FFF { 0x1000 } else { 0 };
                r = (a & 0xF000) + (b & 0xF000) + c3 + (r & 0x0FFF);
            }
            let ov = !(a ^ b) & (a ^ r) & 0x8000 != 0;
            if self.p & D != 0 && r > 0x9FFF { r += 0x6000; }
            self.p = (self.p & !(C | V)) | if r > 0xFFFF { C } else { 0 } | if ov { V } else { 0 };
            self.a = r as u16;
            let a = self.a;
            self.nz16(a);
        }
    }

    fn sbc(&mut self, v: u16) {
        let c = (self.p & C) as i32;
        if self.m8() {
            let a = (self.a & 0xFF) as i32;
            let b = (!v & 0xFF) as i32;
            let mut r;
            if self.p & D == 0 {
                r = a + b + c;
            } else {
                r = (a & 0x0F) + (b & 0x0F) + c;
                if r <= 0x0F { r -= 0x06; }
                let carry = if r > 0x0F { 0x10 } else { 0 };
                r = (a & 0xF0) + (b & 0xF0) + carry + (r & 0x0F);
            }
            let ov = !(a ^ b) & (a ^ r) & 0x80 != 0;
            if self.p & D != 0 && r <= 0xFF { r -= 0x60; }
            self.p = (self.p & !(C | V)) | if r > 0xFF { C } else { 0 } | if ov { V } else { 0 };
            let r = r as u8;
            self.a = (self.a & 0xFF00) | r as u16;
            self.nz8(r);
        } else {
            let a = self.a as i32;
            let b = (!v) as i32 & 0xFFFF;
            let mut r;
            if self.p & D == 0 {
                r = a + b + c;
            } else {
                r = (a & 0x000F) + (b & 0x000F) + c;
                if r <= 0x000F { r -= 0x0006; }
                let c1 = if r > 0x000F { 0x0010 } else { 0 };
                r = (a & 0x00F0) + (b & 0x00F0) + c1 + (r & 0x000F);
                if r <= 0x00FF { r -= 0x0060; }
                let c2 = if r > 0x00FF { 0x0100 } else { 0 };
                r = (a & 0x0F00) + (b & 0x0F00) + c2 + (r & 0x00FF);
                if r <= 0x0FFF { r -= 0x0600; }
                let c3 = if r > 0x0FFF { 0x1000 } else { 0 };
                r = (a & 0xF000) + (b & 0xF000) + c3 + (r & 0x0FFF);
            }
            let ov = !(a ^ b) & (a ^ r) & 0x8000 != 0;
            if self.p & D != 0 && r <= 0xFFFF { r -= 0x6000; }
            self.p = (self.p & !(C | V)) | if r > 0xFFFF { C } else { 0 } | if ov { V } else { 0 };
            self.a = r as u16;
            let a = self.a;
            self.nz16(a);
        }
    }

    // shifts on a value of the accumulator's width
    fn asl(&mut self, v: u16, eight: bool) -> u16 {
        if eight { self.p = (self.p & !C) | ((v >> 7) as u8 & 1); let r = (v << 1) as u8; self.nz8(r); r as u16 }
        else { self.p = (self.p & !C) | ((v >> 15) as u8 & 1); let r = v << 1; self.nz16(r); r }
    }
    fn lsr(&mut self, v: u16, eight: bool) -> u16 {
        self.p = (self.p & !C) | (v as u8 & 1);
        if eight { let r = (v as u8) >> 1; self.nz8(r); r as u16 } else { let r = v >> 1; self.nz16(r); r }
    }
    fn rol(&mut self, v: u16, eight: bool) -> u16 {
        let c = (self.p & C) as u16;
        if eight { self.p = (self.p & !C) | ((v >> 7) as u8 & 1); let r = ((v << 1) | c) as u8; self.nz8(r); r as u16 }
        else { self.p = (self.p & !C) | ((v >> 15) as u8 & 1); let r = (v << 1) | c; self.nz16(r); r }
    }
    fn ror(&mut self, v: u16, eight: bool) -> u16 {
        let c = (self.p & C) as u16;
        let nc = v as u8 & 1;
        let r = if eight { ((v & 0xFF) >> 1) | (c << 7) } else { (v >> 1) | (c << 15) };
        self.p = (self.p & !C) | nc;
        if eight { self.nz8(r as u8) } else { self.nz16(r) }
        r
    }
    fn inc(&mut self, v: u16, eight: bool) -> u16 {
        if eight { let r = (v as u8).wrapping_add(1); self.nz8(r); r as u16 } else { let r = v.wrapping_add(1); self.nz16(r); r }
    }
    fn dec(&mut self, v: u16, eight: bool) -> u16 {
        if eight { let r = (v as u8).wrapping_sub(1); self.nz8(r); r as u16 } else { let r = v.wrapping_sub(1); self.nz16(r); r }
    }
    fn tsb(&mut self, v: u16, eight: bool) -> u16 {
        let a = if eight { self.a & 0xFF } else { self.a };
        self.p = (self.p & !Z) | if v & a == 0 { Z } else { 0 };
        v | a
    }
    fn trb(&mut self, v: u16, eight: bool) -> u16 {
        let a = if eight { self.a & 0xFF } else { self.a };
        self.p = (self.p & !Z) | if v & a == 0 { Z } else { 0 };
        v & !a
    }

    /// Read-modify-write on memory (or on A when `mode` is None).
    fn rmw(&mut self, bus: &mut impl Bus, mode: Option<Mode>, f: fn(&mut Self, u16, bool) -> u16) {
        let eight = self.m8();
        match mode {
            None => {
                bus.idle();
                let a = if eight { self.a & 0xFF } else { self.a };
                let r = f(self, a, eight);
                self.a = if eight { (self.a & 0xFF00) | (r & 0xFF) } else { r };
            }
            Some(m) => {
                let addr = self.ea(bus, m, true);
                let v = self.rd(bus, addr, !eight);
                bus.idle();
                let r = f(self, v, eight);
                if eight {
                    bus.write(addr.0, r as u8);
                } else {
                    bus.write(Self::next_addr(addr.0, addr.1), (r >> 8) as u8);
                    bus.write(addr.0, r as u8);
                }
            }
        }
    }

    fn store(&mut self, bus: &mut impl Bus, mode: Mode, v: u16, eight: bool) {
        let a = self.ea(bus, mode, true);
        self.wr(bus, a, v, !eight);
    }

    fn branch(&mut self, bus: &mut impl Bus, cond: bool) {
        let off = self.fetch(bus) as i8 as i16;
        if cond {
            bus.idle();
            let to = self.pc.wrapping_add(off as u16);
            if self.e && (to & 0xFF00) != (self.pc & 0xFF00) { bus.idle(); }
            self.pc = to;
        }
    }

    // ---------------------------------------------------------------- interrupts
    fn interrupt(&mut self, bus: &mut impl Bus, native: u16, emu: u16, brk: bool) {
        bus.idle();
        if !self.e { self.push(bus, self.pb); }
        let pc = self.pc;
        self.push16(bus, pc);
        let p = if self.e { if brk { self.p | 0x30 } else { (self.p | 0x20) & !0x10 } } else { self.p };
        self.push(bus, p);
        self.p = (self.p | I) & !D;
        self.pb = 0;
        let v = if self.e { emu } else { native } as u32;
        let lo = bus.read(v) as u16;
        let hi = bus.read(v + 1) as u16;
        self.pc = lo | hi << 8;
    }

    /// Run one instruction (or service an interrupt). Returns false when stopped (STP).
    pub fn step(&mut self, bus: &mut impl Bus) {
        if self.stopped { bus.idle(); return; }
        if bus.nmi_pending() {
            self.waiting = false;
            self.interrupt(bus, 0xFFEA, 0xFFFA, false);
            return;
        }
        if bus.irq_line() {
            if self.waiting { self.waiting = false; }
            if self.p & I == 0 {
                self.interrupt(bus, 0xFFEE, 0xFFFE, false);
                return;
            }
        }
        if self.waiting { bus.idle(); return; }
        let op = self.fetch(bus);
        self.exec(bus, op);
    }

    fn exec(&mut self, bus: &mut impl Bus, op: u8) {
        use Mode::*;
        let m8 = self.m8();
        let x8 = self.x8();
        match op {
            // ---- ORA / AND / EOR / ADC / LDA / CMP / SBC groups
            0x09 => { let v = self.opm(bus, None); self.ora(v) }
            0x05 => { let v = self.opm(bus, Some(Dp)); self.ora(v) }
            0x15 => { let v = self.opm(bus, Some(DpX)); self.ora(v) }
            0x12 => { let v = self.opm(bus, Some(DpInd)); self.ora(v) }
            0x01 => { let v = self.opm(bus, Some(DpIndX)); self.ora(v) }
            0x11 => { let v = self.opm(bus, Some(DpIndY)); self.ora(v) }
            0x07 => { let v = self.opm(bus, Some(DpIndLong)); self.ora(v) }
            0x17 => { let v = self.opm(bus, Some(DpIndLongY)); self.ora(v) }
            0x0D => { let v = self.opm(bus, Some(Abs)); self.ora(v) }
            0x1D => { let v = self.opm(bus, Some(AbsX)); self.ora(v) }
            0x19 => { let v = self.opm(bus, Some(AbsY)); self.ora(v) }
            0x0F => { let v = self.opm(bus, Some(Long)); self.ora(v) }
            0x1F => { let v = self.opm(bus, Some(LongX)); self.ora(v) }
            0x03 => { let v = self.opm(bus, Some(Sr)); self.ora(v) }
            0x13 => { let v = self.opm(bus, Some(SrIndY)); self.ora(v) }

            0x29 => { let v = self.opm(bus, None); self.and(v) }
            0x25 => { let v = self.opm(bus, Some(Dp)); self.and(v) }
            0x35 => { let v = self.opm(bus, Some(DpX)); self.and(v) }
            0x32 => { let v = self.opm(bus, Some(DpInd)); self.and(v) }
            0x21 => { let v = self.opm(bus, Some(DpIndX)); self.and(v) }
            0x31 => { let v = self.opm(bus, Some(DpIndY)); self.and(v) }
            0x27 => { let v = self.opm(bus, Some(DpIndLong)); self.and(v) }
            0x37 => { let v = self.opm(bus, Some(DpIndLongY)); self.and(v) }
            0x2D => { let v = self.opm(bus, Some(Abs)); self.and(v) }
            0x3D => { let v = self.opm(bus, Some(AbsX)); self.and(v) }
            0x39 => { let v = self.opm(bus, Some(AbsY)); self.and(v) }
            0x2F => { let v = self.opm(bus, Some(Long)); self.and(v) }
            0x3F => { let v = self.opm(bus, Some(LongX)); self.and(v) }
            0x23 => { let v = self.opm(bus, Some(Sr)); self.and(v) }
            0x33 => { let v = self.opm(bus, Some(SrIndY)); self.and(v) }

            0x49 => { let v = self.opm(bus, None); self.eor(v) }
            0x45 => { let v = self.opm(bus, Some(Dp)); self.eor(v) }
            0x55 => { let v = self.opm(bus, Some(DpX)); self.eor(v) }
            0x52 => { let v = self.opm(bus, Some(DpInd)); self.eor(v) }
            0x41 => { let v = self.opm(bus, Some(DpIndX)); self.eor(v) }
            0x51 => { let v = self.opm(bus, Some(DpIndY)); self.eor(v) }
            0x47 => { let v = self.opm(bus, Some(DpIndLong)); self.eor(v) }
            0x57 => { let v = self.opm(bus, Some(DpIndLongY)); self.eor(v) }
            0x4D => { let v = self.opm(bus, Some(Abs)); self.eor(v) }
            0x5D => { let v = self.opm(bus, Some(AbsX)); self.eor(v) }
            0x59 => { let v = self.opm(bus, Some(AbsY)); self.eor(v) }
            0x4F => { let v = self.opm(bus, Some(Long)); self.eor(v) }
            0x5F => { let v = self.opm(bus, Some(LongX)); self.eor(v) }
            0x43 => { let v = self.opm(bus, Some(Sr)); self.eor(v) }
            0x53 => { let v = self.opm(bus, Some(SrIndY)); self.eor(v) }

            0x69 => { let v = self.opm(bus, None); self.adc(v) }
            0x65 => { let v = self.opm(bus, Some(Dp)); self.adc(v) }
            0x75 => { let v = self.opm(bus, Some(DpX)); self.adc(v) }
            0x72 => { let v = self.opm(bus, Some(DpInd)); self.adc(v) }
            0x61 => { let v = self.opm(bus, Some(DpIndX)); self.adc(v) }
            0x71 => { let v = self.opm(bus, Some(DpIndY)); self.adc(v) }
            0x67 => { let v = self.opm(bus, Some(DpIndLong)); self.adc(v) }
            0x77 => { let v = self.opm(bus, Some(DpIndLongY)); self.adc(v) }
            0x6D => { let v = self.opm(bus, Some(Abs)); self.adc(v) }
            0x7D => { let v = self.opm(bus, Some(AbsX)); self.adc(v) }
            0x79 => { let v = self.opm(bus, Some(AbsY)); self.adc(v) }
            0x6F => { let v = self.opm(bus, Some(Long)); self.adc(v) }
            0x7F => { let v = self.opm(bus, Some(LongX)); self.adc(v) }
            0x63 => { let v = self.opm(bus, Some(Sr)); self.adc(v) }
            0x73 => { let v = self.opm(bus, Some(SrIndY)); self.adc(v) }

            0xA9 => { let v = self.opm(bus, None); self.lda(v) }
            0xA5 => { let v = self.opm(bus, Some(Dp)); self.lda(v) }
            0xB5 => { let v = self.opm(bus, Some(DpX)); self.lda(v) }
            0xB2 => { let v = self.opm(bus, Some(DpInd)); self.lda(v) }
            0xA1 => { let v = self.opm(bus, Some(DpIndX)); self.lda(v) }
            0xB1 => { let v = self.opm(bus, Some(DpIndY)); self.lda(v) }
            0xA7 => { let v = self.opm(bus, Some(DpIndLong)); self.lda(v) }
            0xB7 => { let v = self.opm(bus, Some(DpIndLongY)); self.lda(v) }
            0xAD => { let v = self.opm(bus, Some(Abs)); self.lda(v) }
            0xBD => { let v = self.opm(bus, Some(AbsX)); self.lda(v) }
            0xB9 => { let v = self.opm(bus, Some(AbsY)); self.lda(v) }
            0xAF => { let v = self.opm(bus, Some(Long)); self.lda(v) }
            0xBF => { let v = self.opm(bus, Some(LongX)); self.lda(v) }
            0xA3 => { let v = self.opm(bus, Some(Sr)); self.lda(v) }
            0xB3 => { let v = self.opm(bus, Some(SrIndY)); self.lda(v) }

            0xC9 => { let v = self.opm(bus, None); self.cmp(self.a, v, m8) }
            0xC5 => { let v = self.opm(bus, Some(Dp)); self.cmp(self.a, v, m8) }
            0xD5 => { let v = self.opm(bus, Some(DpX)); self.cmp(self.a, v, m8) }
            0xD2 => { let v = self.opm(bus, Some(DpInd)); self.cmp(self.a, v, m8) }
            0xC1 => { let v = self.opm(bus, Some(DpIndX)); self.cmp(self.a, v, m8) }
            0xD1 => { let v = self.opm(bus, Some(DpIndY)); self.cmp(self.a, v, m8) }
            0xC7 => { let v = self.opm(bus, Some(DpIndLong)); self.cmp(self.a, v, m8) }
            0xD7 => { let v = self.opm(bus, Some(DpIndLongY)); self.cmp(self.a, v, m8) }
            0xCD => { let v = self.opm(bus, Some(Abs)); self.cmp(self.a, v, m8) }
            0xDD => { let v = self.opm(bus, Some(AbsX)); self.cmp(self.a, v, m8) }
            0xD9 => { let v = self.opm(bus, Some(AbsY)); self.cmp(self.a, v, m8) }
            0xCF => { let v = self.opm(bus, Some(Long)); self.cmp(self.a, v, m8) }
            0xDF => { let v = self.opm(bus, Some(LongX)); self.cmp(self.a, v, m8) }
            0xC3 => { let v = self.opm(bus, Some(Sr)); self.cmp(self.a, v, m8) }
            0xD3 => { let v = self.opm(bus, Some(SrIndY)); self.cmp(self.a, v, m8) }

            0xE9 => { let v = self.opm(bus, None); self.sbc(v) }
            0xE5 => { let v = self.opm(bus, Some(Dp)); self.sbc(v) }
            0xF5 => { let v = self.opm(bus, Some(DpX)); self.sbc(v) }
            0xF2 => { let v = self.opm(bus, Some(DpInd)); self.sbc(v) }
            0xE1 => { let v = self.opm(bus, Some(DpIndX)); self.sbc(v) }
            0xF1 => { let v = self.opm(bus, Some(DpIndY)); self.sbc(v) }
            0xE7 => { let v = self.opm(bus, Some(DpIndLong)); self.sbc(v) }
            0xF7 => { let v = self.opm(bus, Some(DpIndLongY)); self.sbc(v) }
            0xED => { let v = self.opm(bus, Some(Abs)); self.sbc(v) }
            0xFD => { let v = self.opm(bus, Some(AbsX)); self.sbc(v) }
            0xF9 => { let v = self.opm(bus, Some(AbsY)); self.sbc(v) }
            0xEF => { let v = self.opm(bus, Some(Long)); self.sbc(v) }
            0xFF => { let v = self.opm(bus, Some(LongX)); self.sbc(v) }
            0xE3 => { let v = self.opm(bus, Some(Sr)); self.sbc(v) }
            0xF3 => { let v = self.opm(bus, Some(SrIndY)); self.sbc(v) }

            // ---- STA
            0x85 => self.store(bus, Dp, self.a, m8),
            0x95 => self.store(bus, DpX, self.a, m8),
            0x92 => self.store(bus, DpInd, self.a, m8),
            0x81 => self.store(bus, DpIndX, self.a, m8),
            0x91 => self.store(bus, DpIndY, self.a, m8),
            0x87 => self.store(bus, DpIndLong, self.a, m8),
            0x97 => self.store(bus, DpIndLongY, self.a, m8),
            0x8D => self.store(bus, Abs, self.a, m8),
            0x9D => self.store(bus, AbsX, self.a, m8),
            0x99 => self.store(bus, AbsY, self.a, m8),
            0x8F => self.store(bus, Long, self.a, m8),
            0x9F => self.store(bus, LongX, self.a, m8),
            0x83 => self.store(bus, Sr, self.a, m8),
            0x93 => self.store(bus, SrIndY, self.a, m8),
            // ---- STX / STY / STZ
            0x86 => self.store(bus, Dp, self.x, x8),
            0x96 => self.store(bus, DpY, self.x, x8),
            0x8E => self.store(bus, Abs, self.x, x8),
            0x84 => self.store(bus, Dp, self.y, x8),
            0x94 => self.store(bus, DpX, self.y, x8),
            0x8C => self.store(bus, Abs, self.y, x8),
            0x64 => self.store(bus, Dp, 0, m8),
            0x74 => self.store(bus, DpX, 0, m8),
            0x9C => self.store(bus, Abs, 0, m8),
            0x9E => self.store(bus, AbsX, 0, m8),

            // ---- LDX / LDY / CPX / CPY
            0xA2 => { let v = self.opx(bus, None); self.ldx(v) }
            0xA6 => { let v = self.opx(bus, Some(Dp)); self.ldx(v) }
            0xB6 => { let v = self.opx(bus, Some(DpY)); self.ldx(v) }
            0xAE => { let v = self.opx(bus, Some(Abs)); self.ldx(v) }
            0xBE => { let v = self.opx(bus, Some(AbsY)); self.ldx(v) }
            0xA0 => { let v = self.opx(bus, None); self.ldy(v) }
            0xA4 => { let v = self.opx(bus, Some(Dp)); self.ldy(v) }
            0xB4 => { let v = self.opx(bus, Some(DpX)); self.ldy(v) }
            0xAC => { let v = self.opx(bus, Some(Abs)); self.ldy(v) }
            0xBC => { let v = self.opx(bus, Some(AbsX)); self.ldy(v) }
            0xE0 => { let v = self.opx(bus, None); self.cmp(self.x, v, x8) }
            0xE4 => { let v = self.opx(bus, Some(Dp)); self.cmp(self.x, v, x8) }
            0xEC => { let v = self.opx(bus, Some(Abs)); self.cmp(self.x, v, x8) }
            0xC0 => { let v = self.opx(bus, None); self.cmp(self.y, v, x8) }
            0xC4 => { let v = self.opx(bus, Some(Dp)); self.cmp(self.y, v, x8) }
            0xCC => { let v = self.opx(bus, Some(Abs)); self.cmp(self.y, v, x8) }

            // ---- BIT
            0x89 => { let v = self.opm(bus, None); self.bit(v, true) }
            0x24 => { let v = self.opm(bus, Some(Dp)); self.bit(v, false) }
            0x34 => { let v = self.opm(bus, Some(DpX)); self.bit(v, false) }
            0x2C => { let v = self.opm(bus, Some(Abs)); self.bit(v, false) }
            0x3C => { let v = self.opm(bus, Some(AbsX)); self.bit(v, false) }

            // ---- shifts, INC/DEC, TSB/TRB
            0x0A => self.rmw(bus, None, Self::asl),
            0x06 => self.rmw(bus, Some(Dp), Self::asl),
            0x16 => self.rmw(bus, Some(DpX), Self::asl),
            0x0E => self.rmw(bus, Some(Abs), Self::asl),
            0x1E => self.rmw(bus, Some(AbsX), Self::asl),
            0x4A => self.rmw(bus, None, Self::lsr),
            0x46 => self.rmw(bus, Some(Dp), Self::lsr),
            0x56 => self.rmw(bus, Some(DpX), Self::lsr),
            0x4E => self.rmw(bus, Some(Abs), Self::lsr),
            0x5E => self.rmw(bus, Some(AbsX), Self::lsr),
            0x2A => self.rmw(bus, None, Self::rol),
            0x26 => self.rmw(bus, Some(Dp), Self::rol),
            0x36 => self.rmw(bus, Some(DpX), Self::rol),
            0x2E => self.rmw(bus, Some(Abs), Self::rol),
            0x3E => self.rmw(bus, Some(AbsX), Self::rol),
            0x6A => self.rmw(bus, None, Self::ror),
            0x66 => self.rmw(bus, Some(Dp), Self::ror),
            0x76 => self.rmw(bus, Some(DpX), Self::ror),
            0x6E => self.rmw(bus, Some(Abs), Self::ror),
            0x7E => self.rmw(bus, Some(AbsX), Self::ror),
            0x1A => self.rmw(bus, None, Self::inc),
            0xE6 => self.rmw(bus, Some(Dp), Self::inc),
            0xF6 => self.rmw(bus, Some(DpX), Self::inc),
            0xEE => self.rmw(bus, Some(Abs), Self::inc),
            0xFE => self.rmw(bus, Some(AbsX), Self::inc),
            0x3A => self.rmw(bus, None, Self::dec),
            0xC6 => self.rmw(bus, Some(Dp), Self::dec),
            0xD6 => self.rmw(bus, Some(DpX), Self::dec),
            0xCE => self.rmw(bus, Some(Abs), Self::dec),
            0xDE => self.rmw(bus, Some(AbsX), Self::dec),
            0x04 => self.rmw(bus, Some(Dp), Self::tsb),
            0x0C => self.rmw(bus, Some(Abs), Self::tsb),
            0x14 => self.rmw(bus, Some(Dp), Self::trb),
            0x1C => self.rmw(bus, Some(Abs), Self::trb),

            // ---- register increments / transfers
            0xE8 => { bus.idle(); let r = self.x.wrapping_add(1); self.ldx(if x8 { r & 0xFF } else { r }) }
            0xC8 => { bus.idle(); let r = self.y.wrapping_add(1); self.ldy(if x8 { r & 0xFF } else { r }) }
            0xCA => { bus.idle(); let r = self.x.wrapping_sub(1); self.ldx(if x8 { r & 0xFF } else { r }) }
            0x88 => { bus.idle(); let r = self.y.wrapping_sub(1); self.ldy(if x8 { r & 0xFF } else { r }) }
            0xAA => { bus.idle(); let v = self.a; self.ldx(if x8 { v & 0xFF } else { v }) }
            0xA8 => { bus.idle(); let v = self.a; self.ldy(if x8 { v & 0xFF } else { v }) }
            0x8A => { bus.idle(); let v = self.x; self.lda(v) }
            0x98 => { bus.idle(); let v = self.y; self.lda(v) }
            0x9B => { bus.idle(); let v = self.x; self.ldy(v) }
            0xBB => { bus.idle(); let v = self.y; self.ldx(v) }
            0xBA => { bus.idle(); let v = self.s; self.ldx(if x8 { v & 0xFF } else { v }) }
            0x9A => { bus.idle(); self.s = if self.e { 0x0100 | (self.x & 0xFF) } else { self.x } }
            0x5B => { bus.idle(); self.d = self.a; let v = self.d; self.nz16(v) }
            0x7B => { bus.idle(); self.a = self.d; let v = self.a; self.nz16(v) }
            0x1B => { bus.idle(); self.s = if self.e { 0x0100 | (self.a & 0xFF) } else { self.a } }
            0x3B => { bus.idle(); self.a = self.s; let v = self.a; self.nz16(v) }
            0xEB => { bus.idle(); bus.idle(); self.a = self.a.rotate_left(8); let v = self.a as u8; self.nz8(v) }

            // ---- flags
            0x18 => { bus.idle(); self.p &= !C }
            0x38 => { bus.idle(); self.p |= C }
            0x58 => { bus.idle(); self.p &= !I }
            0x78 => { bus.idle(); self.p |= I }
            0xD8 => { bus.idle(); self.p &= !D }
            0xF8 => { bus.idle(); self.p |= D }
            0xB8 => { bus.idle(); self.p &= !V }
            0xC2 => { let v = self.fetch(bus); bus.idle(); let p = self.p & !v; self.set_p(p) }
            0xE2 => { let v = self.fetch(bus); bus.idle(); let p = self.p | v; self.set_p(p) }
            0xFB => {
                bus.idle();
                let c = self.p & C;
                self.p = (self.p & !C) | self.e as u8;
                self.e = c != 0;
                if self.e { self.p |= M | X; self.x &= 0xFF; self.y &= 0xFF; self.s = 0x0100 | (self.s & 0xFF); }
            }

            // ---- stack
            0x48 => { bus.idle(); if m8 { self.push(bus, self.a as u8) } else { let a = self.a; self.push16(bus, a) } }
            0xDA => { bus.idle(); if x8 { self.push(bus, self.x as u8) } else { let x = self.x; self.push16(bus, x) } }
            0x5A => { bus.idle(); if x8 { self.push(bus, self.y as u8) } else { let y = self.y; self.push16(bus, y) } }
            0x08 => { bus.idle(); let p = self.p; self.push(bus, p) }
            0x8B => { bus.idle(); let b = self.db; self.push(bus, b) }
            0x4B => { bus.idle(); let b = self.pb; self.push(bus, b) }
            0x0B => { bus.idle(); let d = self.d; self.push16(bus, d) }
            0x68 => { bus.idle(); bus.idle(); let v = if m8 { self.pull(bus) as u16 } else { self.pull16(bus) }; self.lda(v) }
            0xFA => { bus.idle(); bus.idle(); let v = if x8 { self.pull(bus) as u16 } else { self.pull16(bus) }; self.ldx(v) }
            0x7A => { bus.idle(); bus.idle(); let v = if x8 { self.pull(bus) as u16 } else { self.pull16(bus) }; self.ldy(v) }
            0x28 => { bus.idle(); bus.idle(); let v = self.pull(bus); self.set_p(v) }
            0xAB => { bus.idle(); bus.idle(); self.db = self.pull(bus); let v = self.db; self.nz8(v) }
            0x2B => { bus.idle(); bus.idle(); self.d = self.pull16(bus); let v = self.d; self.nz16(v) }
            0xF4 => { let v = self.fetch16(bus); self.push16(bus, v) }
            0xD4 => {
                let o = self.fetch(bus) as u16;
                if self.d & 0xFF != 0 { bus.idle(); }
                let v = self.dp_ptr(bus, o);
                self.push16(bus, v)
            }
            0x62 => { let o = self.fetch16(bus); bus.idle(); let v = self.pc.wrapping_add(o); self.push16(bus, v) }

            // ---- jumps / calls
            0x4C => { self.pc = self.fetch16(bus) }
            0x5C => { let a = self.fetch24(bus); self.pc = a as u16; self.pb = (a >> 16) as u8 }
            0x6C => {
                let a = self.fetch16(bus);
                let lo = bus.read(a as u32) as u16;
                let hi = bus.read(a.wrapping_add(1) as u32) as u16;
                self.pc = lo | hi << 8;
            }
            0x7C => {
                let a = self.fetch16(bus).wrapping_add(self.x);
                bus.idle();
                let base = (self.pb as u32) << 16;
                let lo = bus.read(base | a as u32) as u16;
                let hi = bus.read(base | a.wrapping_add(1) as u32) as u16;
                self.pc = lo | hi << 8;
            }
            0xDC => {
                let a = self.fetch16(bus);
                let lo = bus.read(a as u32) as u16;
                let hi = bus.read(a.wrapping_add(1) as u32) as u16;
                let bank = bus.read(a.wrapping_add(2) as u32);
                self.pc = lo | hi << 8;
                self.pb = bank;
            }
            0x20 => {
                let a = self.fetch16(bus);
                bus.idle();
                let r = self.pc.wrapping_sub(1);
                self.push16(bus, r);
                self.pc = a;
            }
            0x22 => {
                let lo = self.fetch16(bus);
                let pb = self.pb;
                self.push(bus, pb);
                bus.idle();
                let bank = self.fetch(bus);
                let r = self.pc.wrapping_sub(1);
                self.push16(bus, r);
                self.pc = lo;
                self.pb = bank;
            }
            0xFC => {
                let a = self.fetch16(bus);
                let r = self.pc.wrapping_sub(1);
                self.push16(bus, r);
                let a = a.wrapping_add(self.x);
                bus.idle();
                let base = (self.pb as u32) << 16;
                let lo = bus.read(base | a as u32) as u16;
                let hi = bus.read(base | a.wrapping_add(1) as u32) as u16;
                self.pc = lo | hi << 8;
            }
            0x60 => { bus.idle(); bus.idle(); self.pc = self.pull16(bus).wrapping_add(1); bus.idle() }
            0x6B => { bus.idle(); bus.idle(); self.pc = self.pull16(bus).wrapping_add(1); self.pb = self.pull(bus) }
            0x40 => {
                bus.idle(); bus.idle();
                let p = self.pull(bus);
                self.set_p(p);
                self.pc = self.pull16(bus);
                if !self.e { self.pb = self.pull(bus); }
            }

            // ---- branches
            0x80 => self.branch(bus, true),
            0x10 => { let c = self.p & N == 0; self.branch(bus, c) }
            0x30 => { let c = self.p & N != 0; self.branch(bus, c) }
            0x50 => { let c = self.p & V == 0; self.branch(bus, c) }
            0x70 => { let c = self.p & V != 0; self.branch(bus, c) }
            0x90 => { let c = self.p & C == 0; self.branch(bus, c) }
            0xB0 => { let c = self.p & C != 0; self.branch(bus, c) }
            0xD0 => { let c = self.p & Z == 0; self.branch(bus, c) }
            0xF0 => { let c = self.p & Z != 0; self.branch(bus, c) }
            0x82 => { let o = self.fetch16(bus); bus.idle(); self.pc = self.pc.wrapping_add(o) }

            // ---- block moves
            0x54 | 0x44 => {
                let dst = self.fetch(bus);
                let src = self.fetch(bus);
                self.db = dst;
                let v = bus.read((src as u32) << 16 | self.x as u32);
                bus.write((dst as u32) << 16 | self.y as u32, v);
                bus.idle(); bus.idle();
                if op == 0x54 {
                    self.x = self.x.wrapping_add(1);
                    self.y = self.y.wrapping_add(1);
                } else {
                    self.x = self.x.wrapping_sub(1);
                    self.y = self.y.wrapping_sub(1);
                }
                if x8 { self.x &= 0xFF; self.y &= 0xFF; }
                self.a = self.a.wrapping_sub(1);
                if self.a != 0xFFFF { self.pc = self.pc.wrapping_sub(3); }
            }

            // ---- misc
            0xEA => bus.idle(),
            0x42 => { self.fetch(bus); }
            0x00 => { self.fetch(bus); self.interrupt(bus, 0xFFE6, 0xFFFE, true) }
            0x02 => { self.fetch(bus); self.interrupt(bus, 0xFFE4, 0xFFF4, false) }
            0xCB => { bus.idle(); bus.idle(); self.waiting = true }
            0xDB => { bus.idle(); bus.idle(); self.stopped = true }
        }
    }
}

trait Bank0 {
    fn then_bank0(self) -> (u32, bool);
}
impl Bank0 for u32 {
    fn then_bank0(self) -> (u32, bool) { (self & 0xFFFF, true) }
}
