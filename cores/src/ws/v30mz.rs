//! The NEC V30MZ, the 8086-compatible CPU of the WonderSwan: the whole 8086 instruction set plus
//! the 80186 additions (PUSHA / POPA, BOUND, ENTER / LEAVE, INS / OUTS, IMUL with an immediate,
//! shifts by an immediate, PUSH immediate), segment and repeat prefixes, the 20-bit address space.
//! Cycle counts follow the V30MZ's own (much shorter than the 8086's).

pub trait Bus {
    fn read8(&mut self, a: u32) -> u8;
    fn write8(&mut self, a: u32, v: u8);
    fn in8(&mut self, port: u16) -> u8;
    fn out8(&mut self, port: u16, v: u8);
    fn read16(&mut self, a: u32) -> u16 { self.read8(a) as u16 | (self.read8(a + 1) as u16) << 8 }
    fn write16(&mut self, a: u32, v: u16) { self.write8(a, v as u8); self.write8(a + 1, (v >> 8) as u8); }
}

pub const CF: u16 = 0x0001; pub const PF: u16 = 0x0004; pub const AF: u16 = 0x0010; pub const ZF: u16 = 0x0040; pub const SF: u16 = 0x0080;
pub const TF: u16 = 0x0100; pub const IF: u16 = 0x0200; pub const DF: u16 = 0x0400; pub const OF: u16 = 0x0800;

pub const AX: usize = 0; pub const CX: usize = 1; pub const DX: usize = 2; pub const BX: usize = 3; pub const SP: usize = 4; pub const BP: usize = 5; pub const SI: usize = 6; pub const DI: usize = 7;
pub const ES: usize = 0; pub const CS: usize = 1; pub const SS: usize = 2; pub const DS: usize = 3;

crate::snap_struct!(Cpu { r, seg, ip, flags, halted, cycles });
#[derive(Clone)]
pub struct Cpu {
    pub r: [u16; 8],
    pub seg: [u16; 4],
    pub ip: u16,
    pub flags: u16,
    pub halted: bool,
    /// cycles of the instruction being executed (accumulated by the helpers)
    cycles: u32,
    // decoding state of the current instruction (not saved: never live between instructions)
    seg_override: Option<usize>,
    modrm: u8,
    ea: u32,
    ea_seg: usize,
    ea_off: u16,
}
impl Default for Cpu { fn default() -> Cpu { Cpu::new() } }

#[inline(always)] fn parity(v: u8) -> bool { v.count_ones() % 2 == 0 }

impl Cpu {
    pub fn new() -> Cpu { Cpu { r: [0; 8], seg: [0, 0xFFFF, 0, 0], ip: 0, flags: 0xF002, halted: false, cycles: 0, seg_override: None, modrm: 0, ea: 0, ea_seg: DS, ea_off: 0 } }
    pub fn reset(&mut self) { *self = Cpu::new(); }

    #[inline(always)] fn flag(&self, f: u16) -> bool { self.flags & f != 0 }
    #[inline(always)] fn put(&mut self, f: u16, on: bool) { if on { self.flags |= f; } else { self.flags &= !f; } }
    #[inline(always)] pub fn phys(seg: u16, off: u16) -> u32 { ((seg as u32) << 4).wrapping_add(off as u32) & 0xFFFFF }
    #[inline(always)] fn r8(&self, n: usize) -> u8 { if n < 4 { self.r[n] as u8 } else { (self.r[n - 4] >> 8) as u8 } }
    #[inline(always)] fn set_r8(&mut self, n: usize, v: u8) { if n < 4 { self.r[n] = (self.r[n] & 0xFF00) | v as u16; } else { self.r[n - 4] = (self.r[n - 4] & 0x00FF) | (v as u16) << 8; } }

    fn fetch8<M: Bus>(&mut self, bus: &mut M) -> u8 { let v = bus.read8(Self::phys(self.seg[CS], self.ip)); self.ip = self.ip.wrapping_add(1); v }
    fn fetch16<M: Bus>(&mut self, bus: &mut M) -> u16 { let lo = self.fetch8(bus) as u16; lo | (self.fetch8(bus) as u16) << 8 }
    fn push<M: Bus>(&mut self, bus: &mut M, v: u16) { self.r[SP] = self.r[SP].wrapping_sub(2); bus.write16(Self::phys(self.seg[SS], self.r[SP]), v); }
    fn pop<M: Bus>(&mut self, bus: &mut M) -> u16 { let v = bus.read16(Self::phys(self.seg[SS], self.r[SP])); self.r[SP] = self.r[SP].wrapping_add(2); v }

    /// A hardware interrupt through vector `n` if interrupts are enabled; the cycles it took.
    pub fn interrupt<M: Bus>(&mut self, bus: &mut M, n: u8) -> u32 {
        if !self.flag(IF) { return 0; }
        self.halted = false;
        self.int(bus, n);
        32
    }
    fn int<M: Bus>(&mut self, bus: &mut M, n: u8) {
        self.push(bus, self.flags);
        self.flags &= !(IF | TF);
        let a = n as u32 * 4;
        let ip = bus.read16(a); let cs = bus.read16(a + 2);
        self.push(bus, self.seg[CS]); self.push(bus, self.ip);
        self.ip = ip; self.seg[CS] = cs;
    }

    // ---- mod r/m
    fn decode_modrm<M: Bus>(&mut self, bus: &mut M) {
        let m = self.fetch8(bus);
        self.modrm = m;
        let md = m >> 6; let rm = m & 7;
        if md == 3 { return; }
        let (mut off, mut seg) = match rm {
            0 => (self.r[BX].wrapping_add(self.r[SI]), DS), 1 => (self.r[BX].wrapping_add(self.r[DI]), DS),
            2 => (self.r[BP].wrapping_add(self.r[SI]), SS), 3 => (self.r[BP].wrapping_add(self.r[DI]), SS),
            4 => (self.r[SI], DS), 5 => (self.r[DI], DS), 6 => if md == 0 { (0, DS) } else { (self.r[BP], SS) }, _ => (self.r[BX], DS),
        };
        match md {
            0 => if rm == 6 { off = self.fetch16(bus); },
            1 => off = off.wrapping_add(self.fetch8(bus) as i8 as i16 as u16),
            _ => off = off.wrapping_add(self.fetch16(bus)),
        }
        if let Some(s) = self.seg_override { seg = s; }
        self.ea_seg = seg; self.ea_off = off;
        self.ea = Self::phys(self.seg[seg], off);
        self.cycles += 1;
    }
    #[inline(always)] fn is_reg(&self) -> bool { self.modrm >> 6 == 3 }
    #[inline(always)] fn reg_field(&self) -> usize { ((self.modrm >> 3) & 7) as usize }
    #[inline(always)] fn rm_field(&self) -> usize { (self.modrm & 7) as usize }
    fn rm8<M: Bus>(&mut self, bus: &mut M) -> u8 { if self.is_reg() { self.r8(self.rm_field()) } else { bus.read8(self.ea) } }
    fn set_rm8<M: Bus>(&mut self, bus: &mut M, v: u8) { if self.is_reg() { self.set_r8(self.rm_field(), v) } else { bus.write8(self.ea, v) } }
    fn rm16<M: Bus>(&mut self, bus: &mut M) -> u16 { if self.is_reg() { self.r[self.rm_field()] } else { self.read_ea16(bus) } }
    fn set_rm16<M: Bus>(&mut self, bus: &mut M, v: u16) { if self.is_reg() { self.r[self.rm_field()] = v } else { self.write_ea16(bus, v) } }
    /// A 16-bit memory operand wraps inside its 64 KB segment block.
    fn read_ea16<M: Bus>(&mut self, bus: &mut M) -> u16 { let a2 = (self.ea & 0xF0000) | (self.ea.wrapping_add(1) & 0xFFFF); bus.read8(self.ea) as u16 | (bus.read8(a2) as u16) << 8 }
    fn write_ea16<M: Bus>(&mut self, bus: &mut M, v: u16) { let a2 = (self.ea & 0xF0000) | (self.ea.wrapping_add(1) & 0xFFFF); bus.write8(self.ea, v as u8); bus.write8(a2, (v >> 8) as u8); }

    // ---- flags
    fn szp8(&mut self, v: u8) { self.put(ZF, v == 0); self.put(SF, v & 0x80 != 0); self.put(PF, parity(v)); }
    fn szp16(&mut self, v: u16) { self.put(ZF, v == 0); self.put(SF, v & 0x8000 != 0); self.put(PF, parity(v as u8)); }
    fn add8(&mut self, a: u8, b: u8, c: bool) -> u8 {
        let r = a as u16 + b as u16 + c as u16;
        self.put(CF, r > 0xFF); self.put(AF, (a & 0xF) + (b & 0xF) + c as u8 > 0xF); self.put(OF, !(a ^ b) & (a ^ r as u8) & 0x80 != 0);
        self.szp8(r as u8); r as u8
    }
    fn add16(&mut self, a: u16, b: u16, c: bool) -> u16 {
        let r = a as u32 + b as u32 + c as u32;
        self.put(CF, r > 0xFFFF); self.put(AF, (a & 0xF) + (b & 0xF) + c as u16 > 0xF); self.put(OF, !(a ^ b) & (a ^ r as u16) & 0x8000 != 0);
        self.szp16(r as u16); r as u16
    }
    fn sub8(&mut self, a: u8, b: u8, c: bool) -> u8 {
        let r = (a as i16 - b as i16 - c as i16) as u16;
        self.put(CF, (a as u16) < b as u16 + c as u16); self.put(AF, (a & 0xF) < (b & 0xF) + c as u8); self.put(OF, (a ^ b) & (a ^ r as u8) & 0x80 != 0);
        self.szp8(r as u8); r as u8
    }
    fn sub16(&mut self, a: u16, b: u16, c: bool) -> u16 {
        let r = (a as i32 - b as i32 - c as i32) as u32;
        self.put(CF, (a as u32) < b as u32 + c as u32); self.put(AF, (a & 0xF) < (b & 0xF) + c as u16); self.put(OF, (a ^ b) & (a ^ r as u16) & 0x8000 != 0);
        self.szp16(r as u16); r as u16
    }
    fn logic8(&mut self, r: u8) -> u8 { self.flags &= !(CF | OF | AF); self.szp8(r); r }
    fn logic16(&mut self, r: u16) -> u16 { self.flags &= !(CF | OF | AF); self.szp16(r); r }
    /// ADD OR ADC SBB AND SUB XOR CMP by the 3-bit group code.
    fn alu8(&mut self, op: u8, a: u8, b: u8) -> u8 {
        match op { 0 => self.add8(a, b, false), 1 => self.logic8(a | b), 2 => { let c = self.flag(CF); self.add8(a, b, c) }, 3 => { let c = self.flag(CF); self.sub8(a, b, c) }, 4 => self.logic8(a & b), 5 => self.sub8(a, b, false), 6 => self.logic8(a ^ b), _ => self.sub8(a, b, false) }
    }
    fn alu16(&mut self, op: u8, a: u16, b: u16) -> u16 {
        match op { 0 => self.add16(a, b, false), 1 => self.logic16(a | b), 2 => { let c = self.flag(CF); self.add16(a, b, c) }, 3 => { let c = self.flag(CF); self.sub16(a, b, c) }, 4 => self.logic16(a & b), 5 => self.sub16(a, b, false), 6 => self.logic16(a ^ b), _ => self.sub16(a, b, false) }
    }
    fn inc8(&mut self, a: u8) -> u8 { let c = self.flag(CF); let r = self.add8(a, 1, false); self.put(CF, c); r }
    fn dec8(&mut self, a: u8) -> u8 { let c = self.flag(CF); let r = self.sub8(a, 1, false); self.put(CF, c); r }
    fn inc16(&mut self, a: u16) -> u16 { let c = self.flag(CF); let r = self.add16(a, 1, false); self.put(CF, c); r }
    fn dec16(&mut self, a: u16) -> u16 { let c = self.flag(CF); let r = self.sub16(a, 1, false); self.put(CF, c); r }
    /// ROL ROR RCL RCR SHL SHR SAL SAR with `count` already masked; `bits` 8 or 16.
    fn shift(&mut self, op: u8, mut v: u32, count: u32, bits: u32) -> u32 {
        if count == 0 { return v; }
        let mask = if bits == 8 { 0xFF } else { 0xFFFF };
        let sign = 1u32 << (bits - 1);
        match op {
            0 => { for _ in 0..count { let c = v & sign != 0; v = ((v << 1) | c as u32) & mask; self.put(CF, c); } self.put(OF, ((v & sign != 0) ^ self.flag(CF)) && count == 1); }
            1 => { for _ in 0..count { let c = v & 1 != 0; v = (v >> 1) | if c { sign } else { 0 }; self.put(CF, c); } self.put(OF, count == 1 && ((v & sign != 0) ^ (v & (sign >> 1) != 0))); }
            2 => { for _ in 0..count { let c = v & sign != 0; v = ((v << 1) | self.flag(CF) as u32) & mask; self.put(CF, c); } self.put(OF, count == 1 && ((v & sign != 0) ^ self.flag(CF))); }
            3 => { for _ in 0..count { let c = v & 1 != 0; v = (v >> 1) | if self.flag(CF) { sign } else { 0 }; self.put(CF, c); } self.put(OF, count == 1 && ((v & sign != 0) ^ (v & (sign >> 1) != 0))); }
            4 | 6 => { let before = v; for _ in 0..count { self.put(CF, v & sign != 0); v = (v << 1) & mask; } self.put(OF, count == 1 && ((v ^ before) & sign != 0)); self.put(AF, true); if bits == 8 { self.szp8(v as u8) } else { self.szp16(v as u16) } }
            5 => { let before = v; for _ in 0..count { self.put(CF, v & 1 != 0); v >>= 1; } self.put(OF, count == 1 && before & sign != 0); self.put(AF, true); if bits == 8 { self.szp8(v as u8) } else { self.szp16(v as u16) } }
            _ => { for _ in 0..count { self.put(CF, v & 1 != 0); v = (v >> 1) | (v & sign); } self.put(OF, false); self.put(AF, true); if bits == 8 { self.szp8(v as u8) } else { self.szp16(v as u16) } }
        }
        v
    }
    pub fn cond(&self, cc: u8) -> bool {
        let r = match (cc >> 1) & 7 {
            0 => self.flag(OF), 1 => self.flag(CF), 2 => self.flag(ZF), 3 => self.flag(CF) || self.flag(ZF),
            4 => self.flag(SF), 5 => self.flag(PF), 6 => self.flag(SF) != self.flag(OF), _ => self.flag(ZF) || (self.flag(SF) != self.flag(OF)),
        };
        if cc & 1 != 0 { !r } else { r }
    }

    /// The segment a string or memory operand uses (DS unless overridden).
    #[inline(always)] fn seg_of(&self, default: usize) -> u16 { self.seg[self.seg_override.unwrap_or(default)] }

    /// One instruction; the cycles it took.
    pub fn step<M: Bus>(&mut self, bus: &mut M) -> u32 {
        if self.halted { return 1; }
        self.cycles = 0;
        self.seg_override = None;
        let mut rep: Option<bool> = None;   // Some(true) = REPE/REP, Some(false) = REPNE
        loop {
            let op = self.fetch8(bus);
            match op {
                0x26 => { self.seg_override = Some(ES); self.cycles += 1; }
                0x2E => { self.seg_override = Some(CS); self.cycles += 1; }
                0x36 => { self.seg_override = Some(SS); self.cycles += 1; }
                0x3E => { self.seg_override = Some(DS); self.cycles += 1; }
                0xF0 => self.cycles += 1,
                0xF2 => { rep = Some(false); self.cycles += 5; }
                0xF3 => { rep = Some(true); self.cycles += 5; }
                _ => { self.exec(bus, op, rep); break; }
            }
        }
        self.cycles.max(1)
    }

    fn exec<M: Bus>(&mut self, bus: &mut M, op: u8, rep: Option<bool>) {
        macro_rules! c { ($n:expr) => { self.cycles += $n } }
        match op {
            // ---- ALU groups: 00-3F except the odd ones
            0x00..=0x3F if op & 7 < 6 && op != 0x0F => {
                let alu = (op >> 3) & 7;
                match op & 7 {
                    0 => { self.decode_modrm(bus); let a = self.rm8(bus); let b = self.r8(self.reg_field()); let r = self.alu8(alu, a, b); if alu != 7 { self.set_rm8(bus, r); } c!(if self.is_reg() { 1 } else { 3 }); }
                    1 => { self.decode_modrm(bus); let a = self.rm16(bus); let b = self.r[self.reg_field()]; let r = self.alu16(alu, a, b); if alu != 7 { self.set_rm16(bus, r); } c!(if self.is_reg() { 1 } else { 3 }); }
                    2 => { self.decode_modrm(bus); let b = self.rm8(bus); let a = self.r8(self.reg_field()); let r = self.alu8(alu, a, b); if alu != 7 { self.set_r8(self.reg_field(), r); } c!(if self.is_reg() { 1 } else { 2 }); }
                    3 => { self.decode_modrm(bus); let b = self.rm16(bus); let a = self.r[self.reg_field()]; let r = self.alu16(alu, a, b); if alu != 7 { self.r[self.reg_field()] = r; } c!(if self.is_reg() { 1 } else { 2 }); }
                    4 => { let b = self.fetch8(bus); let a = self.r8(0); let r = self.alu8(alu, a, b); if alu != 7 { self.set_r8(0, r); } c!(1); }
                    _ => { let b = self.fetch16(bus); let a = self.r[AX]; let r = self.alu16(alu, a, b); if alu != 7 { self.r[AX] = r; } c!(1); }
                }
            }
            0x06 | 0x0E | 0x16 | 0x1E => { let v = self.seg[(op >> 3) as usize & 3]; self.push(bus, v); c!(2); }
            0x07 | 0x17 | 0x1F => { let v = self.pop(bus); self.seg[(op >> 3) as usize & 3] = v; c!(3); }
            0x27 | 0x2F => {   // DAA / DAS
                let mut al = self.r8(0); let old = al; let mut cf = self.flag(CF);
                if (al & 0xF) > 9 || self.flag(AF) { al = if op == 0x27 { al.wrapping_add(6) } else { al.wrapping_sub(6) }; self.put(AF, true); } else { self.put(AF, false); }
                if old > 0x99 || cf { al = if op == 0x27 { al.wrapping_add(0x60) } else { al.wrapping_sub(0x60) }; cf = true; }
                self.put(CF, cf); self.set_r8(0, al); self.szp8(al); c!(10);
            }
            0x37 | 0x3F => {   // AAA / AAS
                if (self.r8(0) & 0xF) > 9 || self.flag(AF) {
                    if op == 0x37 { self.r[AX] = self.r[AX].wrapping_add(0x106); } else { self.r[AX] = self.r[AX].wrapping_sub(6); self.set_r8(4, self.r8(4).wrapping_sub(1)); }
                    self.put(AF, true); self.put(CF, true);
                } else { self.put(AF, false); self.put(CF, false); }
                self.set_r8(0, self.r8(0) & 0xF); c!(9);
            }
            0x40..=0x47 => { let n = (op & 7) as usize; let v = self.r[n]; self.r[n] = self.inc16(v); c!(1); }
            0x48..=0x4F => { let n = (op & 7) as usize; let v = self.r[n]; self.r[n] = self.dec16(v); c!(1); }
            0x50..=0x57 => { let v = self.r[(op & 7) as usize]; self.push(bus, v); c!(1); }
            0x58..=0x5F => { let v = self.pop(bus); self.r[(op & 7) as usize] = v; c!(1); }
            0x60 => { let sp = self.r[SP]; for i in 0..8 { let v = if i == SP { sp } else { self.r[i] }; self.push(bus, v); } c!(9); }
            0x61 => { for i in (0..8).rev() { let v = self.pop(bus); if i != SP { self.r[i] = v; } } c!(8); }
            0x62 => { self.decode_modrm(bus); let lo = self.read_ea16(bus) as i16; self.ea = (self.ea & 0xF0000) | (self.ea.wrapping_add(2) & 0xFFFF); let hi = self.read_ea16(bus) as i16; let v = self.r[self.reg_field()] as i16; if v < lo || v > hi { self.int(bus, 5); } c!(13); }
            0x68 => { let v = self.fetch16(bus); self.push(bus, v); c!(1); }
            0x6A => { let v = self.fetch8(bus) as i8 as i16 as u16; self.push(bus, v); c!(1); }
            0x69 | 0x6B => {
                self.decode_modrm(bus); let a = self.rm16(bus) as i16 as i32;
                let b = if op == 0x69 { self.fetch16(bus) as i16 as i32 } else { self.fetch8(bus) as i8 as i32 };
                let r = a * b; self.r[self.reg_field()] = r as u16;
                let ov = r != r as i16 as i32; self.put(CF, ov); self.put(OF, ov); c!(if self.is_reg() { 3 } else { 4 });
            }
            0x6C | 0x6D | 0x6E | 0x6F => self.string(bus, op, rep),
            0x70..=0x7F => { let d = self.fetch8(bus) as i8 as i16 as u16; if self.cond(op & 0xF) { self.ip = self.ip.wrapping_add(d); c!(3); } else { c!(1); } }
            0x80..=0x83 => {
                self.decode_modrm(bus); let alu = self.reg_field() as u8;
                if op & 1 == 0 { let a = self.rm8(bus); let b = self.fetch8(bus); let r = self.alu8(alu, a, b); if alu != 7 { self.set_rm8(bus, r); } }
                else { let a = self.rm16(bus); let b = if op == 0x81 { self.fetch16(bus) } else { self.fetch8(bus) as i8 as i16 as u16 }; let r = self.alu16(alu, a, b); if alu != 7 { self.set_rm16(bus, r); } }
                c!(if self.is_reg() { 1 } else { 3 });
            }
            0x84 => { self.decode_modrm(bus); let a = self.rm8(bus); let b = self.r8(self.reg_field()); self.logic8(a & b); c!(if self.is_reg() { 1 } else { 2 }); }
            0x85 => { self.decode_modrm(bus); let a = self.rm16(bus); let b = self.r[self.reg_field()]; self.logic16(a & b); c!(if self.is_reg() { 1 } else { 2 }); }
            0x86 => { self.decode_modrm(bus); let a = self.rm8(bus); let r = self.reg_field(); let b = self.r8(r); self.set_rm8(bus, b); self.set_r8(r, a); c!(if self.is_reg() { 3 } else { 5 }); }
            0x87 => { self.decode_modrm(bus); let a = self.rm16(bus); let r = self.reg_field(); let b = self.r[r]; self.set_rm16(bus, b); self.r[r] = a; c!(if self.is_reg() { 3 } else { 5 }); }
            0x88 => { self.decode_modrm(bus); let v = self.r8(self.reg_field()); self.set_rm8(bus, v); c!(1); }
            0x89 => { self.decode_modrm(bus); let v = self.r[self.reg_field()]; self.set_rm16(bus, v); c!(1); }
            0x8A => { self.decode_modrm(bus); let v = self.rm8(bus); self.set_r8(self.reg_field(), v); c!(1); }
            0x8B => { self.decode_modrm(bus); let v = self.rm16(bus); self.r[self.reg_field()] = v; c!(1); }
            0x8C => { self.decode_modrm(bus); let v = self.seg[self.reg_field() & 3]; self.set_rm16(bus, v); c!(1); }
            0x8D => { self.decode_modrm(bus); let off = self.ea_off; self.r[self.reg_field()] = off; c!(1); }
            0x8E => { self.decode_modrm(bus); let v = self.rm16(bus); self.seg[self.reg_field() & 3] = v; c!(if self.is_reg() { 2 } else { 3 }); }
            0x8F => { self.decode_modrm(bus); let v = self.pop(bus); self.set_rm16(bus, v); c!(if self.is_reg() { 1 } else { 3 }); }
            0x90 => c!(3),
            0x91..=0x97 => { let n = (op & 7) as usize; self.r.swap(AX, n); c!(3); }
            0x98 => { self.r[AX] = self.r8(0) as i8 as i16 as u16; c!(1); }
            0x99 => { self.r[DX] = if self.r[AX] & 0x8000 != 0 { 0xFFFF } else { 0 }; c!(1); }
            0x9A => { let ip = self.fetch16(bus); let cs = self.fetch16(bus); self.push(bus, self.seg[CS]); self.push(bus, self.ip); self.ip = ip; self.seg[CS] = cs; c!(10); }
            0x9B => {}
            0x9C => { self.push(bus, self.flags); c!(2); }
            0x9D => { self.flags = (self.pop(bus) & 0x0FD5) | 0xF002; c!(3); }
            0x9E => { self.flags = (self.flags & 0xFF00) | (self.r8(4) as u16 & 0xD5) | 0x02; c!(4); }
            0x9F => { self.set_r8(4, (self.flags as u8 & 0xD7) | 0x02); c!(2); }
            0xA0 => { let a = self.fetch16(bus); let s = self.seg_of(DS); let v = bus.read8(Self::phys(s, a)); self.set_r8(0, v); c!(1); }
            0xA1 => { let a = self.fetch16(bus); let s = self.seg_of(DS); let v = bus.read16(Self::phys(s, a)); self.r[AX] = v; c!(1); }
            0xA2 => { let a = self.fetch16(bus); let s = self.seg_of(DS); bus.write8(Self::phys(s, a), self.r8(0)); c!(1); }
            0xA3 => { let a = self.fetch16(bus); let s = self.seg_of(DS); bus.write16(Self::phys(s, a), self.r[AX]); c!(1); }
            0xA4..=0xA7 | 0xAA..=0xAF => self.string(bus, op, rep),
            0xA8 => { let b = self.fetch8(bus); let a = self.r8(0); self.logic8(a & b); c!(1); }
            0xA9 => { let b = self.fetch16(bus); let a = self.r[AX]; self.logic16(a & b); c!(1); }
            0xB0..=0xB7 => { let v = self.fetch8(bus); self.set_r8((op & 7) as usize, v); c!(1); }
            0xB8..=0xBF => { let v = self.fetch16(bus); self.r[(op & 7) as usize] = v; c!(1); }
            0xC0 | 0xC1 | 0xD0..=0xD3 => {
                self.decode_modrm(bus);
                let count = match op { 0xC0 | 0xC1 => self.fetch8(bus) as u32 & 0x1F, 0xD0 | 0xD1 => 1, _ => self.r8(1) as u32 & 0x1F };
                let sub = self.reg_field() as u8;
                if op & 1 == 0 { let v = self.rm8(bus) as u32; let r = self.shift(sub, v, count, 8); if count != 0 { self.set_rm8(bus, r as u8); } }
                else { let v = self.rm16(bus) as u32; let r = self.shift(sub, v, count, 16); if count != 0 { self.set_rm16(bus, r as u16); } }
                c!(if matches!(op, 0xD0 | 0xD1) { if self.is_reg() { 1 } else { 3 } } else if self.is_reg() { 3 } else { 5 });
            }
            0xC2 => { let n = self.fetch16(bus); self.ip = self.pop(bus); self.r[SP] = self.r[SP].wrapping_add(n); c!(6); }
            0xC3 => { self.ip = self.pop(bus); c!(6); }
            0xC4 | 0xC5 => { self.decode_modrm(bus); let off = self.read_ea16(bus); self.ea = (self.ea & 0xF0000) | (self.ea.wrapping_add(2) & 0xFFFF); let s = self.read_ea16(bus); self.r[self.reg_field()] = off; self.seg[if op == 0xC4 { ES } else { DS }] = s; c!(6); }
            0xC6 => { self.decode_modrm(bus); let v = self.fetch8(bus); self.set_rm8(bus, v); c!(1); }
            0xC7 => { self.decode_modrm(bus); let v = self.fetch16(bus); self.set_rm16(bus, v); c!(1); }
            0xC8 => {
                let size = self.fetch16(bus); let level = self.fetch8(bus) & 0x1F;
                self.push(bus, self.r[BP]); let frame = self.r[SP];
                if level > 0 {
                    for _ in 1..level { self.r[BP] = self.r[BP].wrapping_sub(2); let v = bus.read16(Self::phys(self.seg[SS], self.r[BP])); self.push(bus, v); c!(4); }
                    self.push(bus, frame);
                }
                self.r[BP] = frame; self.r[SP] = self.r[SP].wrapping_sub(size); c!(19);
            }
            0xC9 => { self.r[SP] = self.r[BP]; self.r[BP] = self.pop(bus); c!(2); }
            0xCA => { let n = self.fetch16(bus); self.ip = self.pop(bus); self.seg[CS] = self.pop(bus); self.r[SP] = self.r[SP].wrapping_add(n); c!(9); }
            0xCB => { self.ip = self.pop(bus); self.seg[CS] = self.pop(bus); c!(8); }
            0xCC => { self.int(bus, 3); c!(9); }
            0xCD => { let n = self.fetch8(bus); self.int(bus, n); c!(10); }
            0xCE => { if self.flag(OF) { self.int(bus, 4); c!(13); } else { c!(6); } }
            0xCF => { self.ip = self.pop(bus); self.seg[CS] = self.pop(bus); self.flags = (self.pop(bus) & 0x0FD5) | 0xF002; c!(10); }
            0xD4 => { self.fetch8(bus); let al = self.r8(0); self.set_r8(4, al / 10); self.set_r8(0, al % 10); let v = self.r8(0); self.szp8(v); c!(17); }
            0xD5 => { self.fetch8(bus); let v = self.r8(4).wrapping_mul(10).wrapping_add(self.r8(0)); self.r[AX] = v as u16; self.szp8(v); c!(6); }
            0xD6 => { self.set_r8(0, if self.flag(CF) { 0xFF } else { 0 }); c!(3); }
            0xD7 => { let s = self.seg_of(DS); let v = bus.read8(Self::phys(s, self.r[BX].wrapping_add(self.r8(0) as u16))); self.set_r8(0, v); c!(5); }
            0xD8..=0xDF => { self.decode_modrm(bus); c!(1); }
            0xE0..=0xE2 => {
                let d = self.fetch8(bus) as i8 as i16 as u16;
                self.r[CX] = self.r[CX].wrapping_sub(1);
                let go = self.r[CX] != 0 && match op { 0xE0 => !self.flag(ZF), 0xE1 => self.flag(ZF), _ => true };
                if go { self.ip = self.ip.wrapping_add(d); c!(if op == 0xE2 { 5 } else { 6 }); } else { c!(if op == 0xE2 { 2 } else { 3 }); }
            }
            0xE3 => { let d = self.fetch8(bus) as i8 as i16 as u16; if self.r[CX] == 0 { self.ip = self.ip.wrapping_add(d); c!(4); } else { c!(1); } }
            0xE4 => { let p = self.fetch8(bus) as u16; let v = bus.in8(p); self.set_r8(0, v); c!(6); }
            0xE5 => { let p = self.fetch8(bus) as u16; let v = bus.in8(p) as u16 | (bus.in8(p + 1) as u16) << 8; self.r[AX] = v; c!(6); }
            0xE6 => { let p = self.fetch8(bus) as u16; bus.out8(p, self.r8(0)); c!(6); }
            0xE7 => { let p = self.fetch8(bus) as u16; bus.out8(p, self.r8(0)); bus.out8(p + 1, self.r8(4)); c!(6); }
            0xE8 => { let d = self.fetch16(bus); self.push(bus, self.ip); self.ip = self.ip.wrapping_add(d); c!(5); }
            0xE9 => { let d = self.fetch16(bus); self.ip = self.ip.wrapping_add(d); c!(4); }
            0xEA => { let ip = self.fetch16(bus); let cs = self.fetch16(bus); self.ip = ip; self.seg[CS] = cs; c!(7); }
            0xEB => { let d = self.fetch8(bus) as i8 as i16 as u16; self.ip = self.ip.wrapping_add(d); c!(4); }
            0xEC => { let v = bus.in8(self.r[DX]); self.set_r8(0, v); c!(6); }
            0xED => { let p = self.r[DX]; let v = bus.in8(p) as u16 | (bus.in8(p.wrapping_add(1)) as u16) << 8; self.r[AX] = v; c!(6); }
            0xEE => { bus.out8(self.r[DX], self.r8(0)); c!(6); }
            0xEF => { let p = self.r[DX]; bus.out8(p, self.r8(0)); bus.out8(p.wrapping_add(1), self.r8(4)); c!(6); }
            0xF4 => { self.halted = true; c!(1); }
            0xF5 => { let cf = self.flag(CF); self.put(CF, !cf); c!(4); }
            0xF6 | 0xF7 => self.group3(bus, op),
            0xF8 => { self.put(CF, false); c!(4); }
            0xF9 => { self.put(CF, true); c!(4); }
            0xFA => { self.put(IF, false); c!(4); }
            0xFB => { self.put(IF, true); c!(4); }
            0xFC => { self.put(DF, false); c!(4); }
            0xFD => { self.put(DF, true); c!(4); }
            0xFE => {
                self.decode_modrm(bus); let v = self.rm8(bus);
                match self.reg_field() { 0 => { let r = self.inc8(v); self.set_rm8(bus, r); } 1 => { let r = self.dec8(v); self.set_rm8(bus, r); } _ => {} }
                c!(if self.is_reg() { 1 } else { 3 });
            }
            0xFF => {
                self.decode_modrm(bus); let v = self.rm16(bus);
                match self.reg_field() {
                    0 => { let r = self.inc16(v); self.set_rm16(bus, r); c!(if self.is_reg() { 1 } else { 3 }); }
                    1 => { let r = self.dec16(v); self.set_rm16(bus, r); c!(if self.is_reg() { 1 } else { 3 }); }
                    2 => { self.push(bus, self.ip); self.ip = v; c!(if self.is_reg() { 5 } else { 6 }); }
                    3 => { self.ea = (self.ea & 0xF0000) | (self.ea.wrapping_add(2) & 0xFFFF); let cs = self.read_ea16(bus); self.push(bus, self.seg[CS]); self.push(bus, self.ip); self.ip = v; self.seg[CS] = cs; c!(12); }
                    4 => { self.ip = v; c!(if self.is_reg() { 4 } else { 5 }); }
                    5 => { self.ea = (self.ea & 0xF0000) | (self.ea.wrapping_add(2) & 0xFFFF); let cs = self.read_ea16(bus); self.ip = v; self.seg[CS] = cs; c!(10); }
                    6 => { self.push(bus, v); c!(if self.is_reg() { 1 } else { 2 }); }
                    _ => {}
                }
            }
            _ => c!(10),   // 0x0F, 0x63-0x67, 0xF1: nothing on the V30MZ
        }
    }

    fn group3<M: Bus>(&mut self, bus: &mut M, op: u8) {
        self.decode_modrm(bus);
        let sub = self.reg_field();
        let mem = !self.is_reg();
        if op == 0xF6 {
            let v = self.rm8(bus);
            match sub {
                0 | 1 => { let b = self.fetch8(bus); self.logic8(v & b); self.cycles += if mem { 2 } else { 1 }; }
                2 => { self.set_rm8(bus, !v); self.cycles += if mem { 3 } else { 1 }; }
                3 => { let r = self.sub8(0, v, false); self.set_rm8(bus, r); self.cycles += if mem { 3 } else { 1 }; }
                4 => { let r = self.r8(0) as u16 * v as u16; self.r[AX] = r; let ov = r > 0xFF; self.put(CF, ov); self.put(OF, ov); self.cycles += if mem { 4 } else { 3 }; }
                5 => { let r = (self.r8(0) as i8 as i16 * v as i8 as i16) as u16; self.r[AX] = r; let ov = r as i16 != r as i8 as i16; self.put(CF, ov); self.put(OF, ov); self.cycles += if mem { 4 } else { 3 }; }
                6 => { self.cycles += if mem { 16 } else { 15 }; if v == 0 { self.int(bus, 0); return; } let q = self.r[AX] / v as u16; if q > 0xFF { self.int(bus, 0); return; } let r = self.r[AX] % v as u16; self.r[AX] = (r << 8) | q; }
                _ => { self.cycles += if mem { 18 } else { 17 }; if v == 0 { self.int(bus, 0); return; } let d = v as i8 as i16; let a = self.r[AX] as i16; let q = a / d; if q > 127 || q < -128 { self.int(bus, 0); return; } let r = a % d; self.r[AX] = ((r as u16) << 8) | (q as u16 & 0xFF); }
            }
        } else {
            let v = self.rm16(bus);
            match sub {
                0 | 1 => { let b = self.fetch16(bus); self.logic16(v & b); self.cycles += if mem { 2 } else { 1 }; }
                2 => { self.set_rm16(bus, !v); self.cycles += if mem { 3 } else { 1 }; }
                3 => { let r = self.sub16(0, v, false); self.set_rm16(bus, r); self.cycles += if mem { 3 } else { 1 }; }
                4 => { let r = self.r[AX] as u32 * v as u32; self.r[AX] = r as u16; self.r[DX] = (r >> 16) as u16; let ov = r > 0xFFFF; self.put(CF, ov); self.put(OF, ov); self.cycles += if mem { 4 } else { 3 }; }
                5 => { let r = (self.r[AX] as i16 as i32 * v as i16 as i32) as u32; self.r[AX] = r as u16; self.r[DX] = (r >> 16) as u16; let ov = r as i32 != r as i16 as i32; self.put(CF, ov); self.put(OF, ov); self.cycles += if mem { 4 } else { 3 }; }
                6 => { self.cycles += if mem { 24 } else { 23 }; if v == 0 { self.int(bus, 0); return; } let a = (self.r[DX] as u32) << 16 | self.r[AX] as u32; let q = a / v as u32; if q > 0xFFFF { self.int(bus, 0); return; } self.r[DX] = (a % v as u32) as u16; self.r[AX] = q as u16; }
                _ => { self.cycles += if mem { 25 } else { 24 }; if v == 0 { self.int(bus, 0); return; } let a = ((self.r[DX] as u32) << 16 | self.r[AX] as u32) as i32; let d = v as i16 as i32; let q = a / d; if q > 32767 || q < -32768 { self.int(bus, 0); return; } self.r[DX] = (a % d) as u16; self.r[AX] = q as u16; }
            }
        }
    }

    /// MOVS CMPS STOS LODS SCAS INS OUTS, with or without a repeat prefix.
    fn string<M: Bus>(&mut self, bus: &mut M, op: u8, rep: Option<bool>) {
        let word = op & 1 != 0;
        let step: u16 = if self.flag(DF) { if word { 0xFFFE } else { 0xFFFF } } else if word { 2 } else { 1 };
        loop {
            if rep.is_some() && self.r[CX] == 0 { break; }
            let src = Self::phys(self.seg_of(DS), self.r[SI]);
            let dst = Self::phys(self.seg[ES], self.r[DI]);
            let mut cmp = false;
            match op & 0xFE {
                0xA4 => { if word { let v = bus.read16(src); bus.write16(dst, v); } else { let v = bus.read8(src); bus.write8(dst, v); } self.r[SI] = self.r[SI].wrapping_add(step); self.r[DI] = self.r[DI].wrapping_add(step); self.cycles += 5; }
                0xA6 => { if word { let a = bus.read16(src); let b = bus.read16(dst); self.sub16(a, b, false); } else { let a = bus.read8(src); let b = bus.read8(dst); self.sub8(a, b, false); } self.r[SI] = self.r[SI].wrapping_add(step); self.r[DI] = self.r[DI].wrapping_add(step); cmp = true; self.cycles += 6; }
                0xAA => { if word { bus.write16(dst, self.r[AX]); } else { bus.write8(dst, self.r8(0)); } self.r[DI] = self.r[DI].wrapping_add(step); self.cycles += 3; }
                0xAC => { if word { self.r[AX] = bus.read16(src); } else { let v = bus.read8(src); self.set_r8(0, v); } self.r[SI] = self.r[SI].wrapping_add(step); self.cycles += 3; }
                0xAE => { if word { let b = bus.read16(dst); let a = self.r[AX]; self.sub16(a, b, false); } else { let b = bus.read8(dst); let a = self.r8(0); self.sub8(a, b, false); } self.r[DI] = self.r[DI].wrapping_add(step); cmp = true; self.cycles += 4; }
                0x6C => { let p = self.r[DX]; if word { let v = bus.in8(p) as u16 | (bus.in8(p.wrapping_add(1)) as u16) << 8; bus.write16(dst, v); } else { let v = bus.in8(p); bus.write8(dst, v); } self.r[DI] = self.r[DI].wrapping_add(step); self.cycles += 6; }
                _ => { let p = self.r[DX]; if word { let v = bus.read16(src); bus.out8(p, v as u8); bus.out8(p.wrapping_add(1), (v >> 8) as u8); } else { let v = bus.read8(src); bus.out8(p, v); } self.r[SI] = self.r[SI].wrapping_add(step); self.cycles += 7; }
            }
            match rep {
                None => break,
                Some(z) => {
                    self.r[CX] = self.r[CX].wrapping_sub(1);
                    if cmp && self.flag(ZF) != z { break; }
                    if cmp { self.cycles += 3; }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;

    struct Mem { m: Vec<u8>, ports: Vec<u8> }
    impl Bus for Mem {
        fn read8(&mut self, a: u32) -> u8 { self.m[(a & 0xFFFFF) as usize] }
        fn write8(&mut self, a: u32, v: u8) { self.m[(a & 0xFFFFF) as usize] = v; }
        fn in8(&mut self, p: u16) -> u8 { self.ports[(p & 0xFF) as usize] }
        fn out8(&mut self, p: u16, v: u8) { self.ports[(p & 0xFF) as usize] = v; }
    }
    fn run(code: &[u8], steps: usize) -> (Cpu, Mem) {
        let mut m = Mem { m: vec![0; 0x100000], ports: vec![0; 256] };
        m.m[0x1000..0x1000 + code.len()].copy_from_slice(code);
        let mut cpu = Cpu::new();
        cpu.seg[CS] = 0x100; cpu.ip = 0; cpu.seg[SS] = 0; cpu.r[SP] = 0x8000; cpu.seg[DS] = 0x200; cpu.seg[ES] = 0x200;
        for _ in 0..steps { cpu.step(&mut m); }
        (cpu, m)
    }

    #[test]
    fn arithmetic_and_flags() {
        // MOV AL,50h ; ADD AL,50h -> A0h, OF and SF set, CF clear ; CMP AL,0C0h -> CF set
        let (cpu, _) = run(&[0xB0, 0x50, 0x04, 0x50], 2);
        assert_eq!(cpu.r8(0), 0xA0); assert!(cpu.flag(OF) && cpu.flag(SF) && !cpu.flag(CF));
        let (cpu, _) = run(&[0xB0, 0x50, 0x3C, 0xC0], 2);
        assert!(cpu.flag(CF) && !cpu.flag(ZF));
        // MOV AX,1234h ; MOV CX,10h ; MUL CX -> DX:AX = 0001:2340 ; DIV CX -> AX = 1234h, DX = 0
        let (cpu, _) = run(&[0xB8, 0x34, 0x12, 0xB9, 0x10, 0x00, 0xF7, 0xE1, 0xF7, 0xF1], 4);
        assert_eq!(cpu.r[AX], 0x1234); assert_eq!(cpu.r[DX], 0);
        // IMUL AX,CX,-3 (6B C1 FD) with CX = 10h -> AX = -48
        let (cpu, _) = run(&[0xB9, 0x10, 0x00, 0x6B, 0xC1, 0xFD], 2);
        assert_eq!(cpu.r[AX] as i16, -48);
        // DAA: 19h + 01h -> 20h ; SHL AL,4 (C0 E0 04) -> 00h with CF set? 20h<<4 = 200h -> AL 0, CF = 0 (bit 5 of 20h... shift 4: last bit out = bit 4 of 0x20 = 0)
        let (cpu, _) = run(&[0xB0, 0x19, 0x04, 0x01, 0x27, 0xC0, 0xE0, 0x04], 4);
        assert_eq!(cpu.r8(0), 0x00); assert!(cpu.flag(ZF) && !cpu.flag(CF));
        // ROR AX,1 of 0001h -> 8000h with CF and OF set
        let (cpu, _) = run(&[0xB8, 0x01, 0x00, 0xD1, 0xC8], 2);
        assert_eq!(cpu.r[AX], 0x8000); assert!(cpu.flag(CF) && cpu.flag(OF));
    }

    #[test]
    fn memory_strings_and_stack() {
        // MOV [BX+SI+4],AX ; MOV DX,[0200h] with DS = 200h -> address 2000h + ...
        let (cpu, m) = run(&[0xBB, 0x00, 0x01, 0xBE, 0x04, 0x00, 0xB8, 0xCD, 0xAB, 0x89, 0x40, 0x04, 0x8B, 0x16, 0x08, 0x01], 5);
        assert_eq!(m.m[0x2108], 0xCD); assert_eq!(m.m[0x2109], 0xAB); assert_eq!(cpu.r[DX], 0xABCD);
        // REP MOVSB 4 bytes from DS:SI = 200:0 to ES:DI = 200:100 ; then LODSW
        let mut code = vec![0xBE, 0x00, 0x00, 0xBF, 0x00, 0x01, 0xB9, 0x04, 0x00, 0xF3, 0xA4, 0xBE, 0x00, 0x01, 0xAD];
        let (cpu, m) = { let mut mm = Mem { m: vec![0; 0x100000], ports: vec![0; 256] }; mm.m[0x1000..0x1000 + code.len()].copy_from_slice(&code); mm.m[0x2000..0x2004].copy_from_slice(&[1, 2, 3, 4]);
            let mut cpu = Cpu::new(); cpu.seg[CS] = 0x100; cpu.ip = 0; cpu.r[SP] = 0x8000; cpu.seg[DS] = 0x200; cpu.seg[ES] = 0x200; for _ in 0..6 { cpu.step(&mut mm); } (cpu, mm) };
        assert_eq!(&m.m[0x2100..0x2104], &[1, 2, 3, 4]); assert_eq!(cpu.r[CX], 0); assert_eq!(cpu.r[AX], 0x0201);
        code.clear();
        // PUSH 1234h ; PUSHA ; POPA ; POP BX ; CALL +3 ; (skipped: MOV AL,9 ; NOP) ; RET -> BX = 1234h
        let (cpu, _) = run(&[0x68, 0x34, 0x12, 0x60, 0x61, 0x5B, 0xE8, 0x03, 0x00, 0xB0, 0x09, 0x90, 0xC3], 6);
        assert_eq!(cpu.r[BX], 0x1234); assert_eq!(cpu.r[SP], 0x8000); assert_eq!(cpu.ip, 9); assert_eq!(cpu.r8(0), 0);
        // ES: override: MOV AL,ES:[BX] with ES = 300h, BX = 5 -> byte at 3005h
        let (cpu, _) = { let mut mm = Mem { m: vec![0; 0x100000], ports: vec![0; 256] }; mm.m[0x1000..0x1006].copy_from_slice(&[0xBB, 0x05, 0x00, 0x26, 0x8A, 0x07]); mm.m[0x3005] = 0x77;
            let mut cpu = Cpu::new(); cpu.seg[CS] = 0x100; cpu.ip = 0; cpu.seg[DS] = 0x200; cpu.seg[ES] = 0x300; for _ in 0..2 { cpu.step(&mut mm); } (cpu, mm) };
        assert_eq!(cpu.r8(0), 0x77);
        // OUT 0x42,AL ; IN AL,0x43 with port 0x43 = 0x5A
        let (cpu, m) = { let mut mm = Mem { m: vec![0; 0x100000], ports: vec![0; 256] }; mm.ports[0x43] = 0x5A; mm.m[0x1000..0x1006].copy_from_slice(&[0xB0, 0x11, 0xE6, 0x42, 0xE4, 0x43]);
            let mut cpu = Cpu::new(); cpu.seg[CS] = 0x100; cpu.ip = 0; for _ in 0..3 { cpu.step(&mut mm); } (cpu, mm) };
        assert_eq!(m.ports[0x42], 0x11); assert_eq!(cpu.r8(0), 0x5A);
    }

    #[test]
    fn interrupts_and_jumps() {
        let mut m = Mem { m: vec![0; 0x100000], ports: vec![0; 256] };
        m.m[0x20..0x24].copy_from_slice(&[0x00, 0x00, 0x50, 0x00]);   // vector 8 -> 0050:0000
        m.m[0x500] = 0xCF;                                             // IRET
        m.m[0x1000..0x1004].copy_from_slice(&[0xFB, 0x90, 0x74, 0xFC]); // STI ; NOP ; JZ -4 (not taken: ZF clear)
        let mut cpu = Cpu::new(); cpu.seg[CS] = 0x100; cpu.ip = 0; cpu.r[SP] = 0x8000;
        assert_eq!(cpu.interrupt(&mut m, 8), 0, "IF clear: refused");
        cpu.step(&mut m);
        assert_eq!(cpu.interrupt(&mut m, 8), 32);
        assert_eq!((cpu.seg[CS], cpu.ip), (0x50, 0)); assert!(!cpu.flag(IF)); assert_eq!(cpu.r[SP], 0x8000 - 6);
        cpu.step(&mut m);
        assert_eq!((cpu.seg[CS], cpu.ip), (0x100, 1)); assert!(cpu.flag(IF)); assert_eq!(cpu.r[SP], 0x8000);
        cpu.step(&mut m); cpu.step(&mut m);
        assert_eq!(cpu.ip, 4);
        // LOOP: MOV CX,3 ; loop: INC AX ; LOOP loop -> AX = 3 ; DIV by zero -> vector 0
        let (cpu, _) = run(&[0xB9, 0x03, 0x00, 0x40, 0xE2, 0xFD], 7);
        assert_eq!(cpu.r[AX], 3);
        let mut m = Mem { m: vec![0; 0x100000], ports: vec![0; 256] };
        m.m[0..4].copy_from_slice(&[0x34, 0x12, 0x00, 0x00]);
        m.m[0x1000..0x1004].copy_from_slice(&[0xB1, 0x00, 0xF6, 0xF1]);   // MOV CL,0 ; DIV CL
        let mut cpu = Cpu::new(); cpu.seg[CS] = 0x100; cpu.ip = 0; cpu.r[SP] = 0x8000;
        cpu.step(&mut m); cpu.step(&mut m);
        assert_eq!((cpu.seg[CS], cpu.ip), (0, 0x1234));
    }
}
