//! The SPC700, the Super NES sound CPU: an 8-bit core with A, X, Y, a stack in page 1, a direct
//! page selected by the P flag, every one of its 256 instructions (the bit operations with their
//! 13-bit address + 3-bit field, the 16-bit word operations on YA, MUL and DIV with the chip's odd
//! overflow result, decimal adjust, TCALL and PCALL) and the cycle counts of the original.

pub trait Bus {
    fn read(&mut self, a: u16) -> u8;
    fn write(&mut self, a: u16, v: u8);
}

pub const N: u8 = 0x80;
pub const V: u8 = 0x40;
pub const P: u8 = 0x20;
pub const B: u8 = 0x10;
pub const H: u8 = 0x08;
pub const I: u8 = 0x04;
pub const Z: u8 = 0x02;
pub const C: u8 = 0x01;

/// Cycles per opcode (branches add 2 when taken).
static CYCLES: [u8; 256] = [
    2, 8, 4, 5, 3, 4, 3, 6, 2, 6, 5, 4, 5, 4, 6, 8,
    2, 8, 4, 5, 4, 5, 5, 6, 5, 5, 6, 5, 2, 2, 4, 6,
    2, 8, 4, 5, 3, 4, 3, 6, 2, 6, 5, 4, 5, 4, 5, 4,
    2, 8, 4, 5, 4, 5, 5, 6, 5, 5, 6, 5, 2, 2, 3, 8,
    2, 8, 4, 5, 3, 4, 3, 6, 2, 6, 4, 4, 5, 4, 6, 6,
    2, 8, 4, 5, 4, 5, 5, 6, 5, 5, 4, 5, 2, 2, 4, 3,
    2, 8, 4, 5, 3, 4, 3, 6, 2, 6, 4, 4, 5, 4, 5, 5,
    2, 8, 4, 5, 4, 5, 5, 6, 5, 5, 5, 5, 2, 2, 3, 6,
    2, 8, 4, 5, 3, 4, 3, 6, 2, 6, 5, 4, 5, 2, 4, 5,
    2, 8, 4, 5, 4, 5, 5, 6, 5, 5, 5, 5, 2, 2, 12, 5,
    3, 8, 4, 5, 3, 4, 3, 6, 2, 6, 4, 4, 5, 2, 4, 4,
    2, 8, 4, 5, 4, 5, 5, 6, 5, 5, 5, 5, 2, 2, 3, 4,
    3, 8, 4, 5, 4, 5, 4, 7, 2, 5, 6, 4, 5, 2, 4, 9,
    2, 8, 4, 5, 5, 6, 6, 7, 4, 5, 5, 5, 2, 2, 6, 3,
    2, 8, 4, 5, 3, 4, 3, 6, 2, 4, 5, 3, 4, 3, 4, 3,
    2, 8, 4, 5, 4, 5, 5, 6, 3, 4, 5, 4, 2, 2, 4, 3,
];

crate::snap_struct!(Spc { a, x, y, sp, pc, psw, stopped });
#[derive(Clone, Default)]
pub struct Spc { pub a: u8, pub x: u8, pub y: u8, pub sp: u8, pub pc: u16, pub psw: u8, pub stopped: bool }

impl Spc {
    pub fn new() -> Spc { Spc { sp: 0xEF, psw: Z, ..Default::default() } }
    #[inline] fn flag(&mut self, f: u8, on: bool) { if on { self.psw |= f } else { self.psw &= !f } }
    #[inline] fn nz(&mut self, v: u8) -> u8 { self.flag(Z, v == 0); self.flag(N, v & 0x80 != 0); v }
    #[inline] fn nz16(&mut self, v: u16) -> u16 { self.flag(Z, v == 0); self.flag(N, v & 0x8000 != 0); v }
    #[inline] fn dp(&self, o: u8) -> u16 { (((self.psw & P) as u16) << 3) | o as u16 }
    #[inline] fn ya(&self) -> u16 { (self.y as u16) << 8 | self.a as u16 }
    #[inline] fn set_ya(&mut self, v: u16) { self.a = v as u8; self.y = (v >> 8) as u8; }

    fn fetch<B2: Bus>(&mut self, bus: &mut B2) -> u8 { let v = bus.read(self.pc); self.pc = self.pc.wrapping_add(1); v }
    fn fetch16<B2: Bus>(&mut self, bus: &mut B2) -> u16 { let lo = self.fetch(bus) as u16; lo | (self.fetch(bus) as u16) << 8 }
    fn read16<B2: Bus>(&mut self, bus: &mut B2, a: u16) -> u16 { let lo = bus.read(a) as u16; lo | (bus.read(a.wrapping_add(1)) as u16) << 8 }
    /// A 16-bit read in the direct page wraps inside the page.
    fn read16_dp<B2: Bus>(&mut self, bus: &mut B2, o: u8) -> u16 { let lo = bus.read(self.dp(o)) as u16; lo | (bus.read(self.dp(o.wrapping_add(1))) as u16) << 8 }
    fn push<B2: Bus>(&mut self, bus: &mut B2, v: u8) { bus.write(0x100 | self.sp as u16, v); self.sp = self.sp.wrapping_sub(1); }
    fn pop<B2: Bus>(&mut self, bus: &mut B2) -> u8 { self.sp = self.sp.wrapping_add(1); bus.read(0x100 | self.sp as u16) }
    fn push16<B2: Bus>(&mut self, bus: &mut B2, v: u16) { self.push(bus, (v >> 8) as u8); self.push(bus, v as u8); }
    fn pop16<B2: Bus>(&mut self, bus: &mut B2) -> u16 { let lo = self.pop(bus) as u16; lo | (self.pop(bus) as u16) << 8 }

    // ---- operand addresses
    fn ea_dp<B2: Bus>(&mut self, bus: &mut B2) -> u16 { let o = self.fetch(bus); self.dp(o) }
    fn ea_dpx<B2: Bus>(&mut self, bus: &mut B2) -> u16 { let o = self.fetch(bus).wrapping_add(self.x); self.dp(o) }
    fn ea_dpy<B2: Bus>(&mut self, bus: &mut B2) -> u16 { let o = self.fetch(bus).wrapping_add(self.y); self.dp(o) }
    fn ea_abs<B2: Bus>(&mut self, bus: &mut B2) -> u16 { self.fetch16(bus) }
    fn ea_absx<B2: Bus>(&mut self, bus: &mut B2) -> u16 { self.fetch16(bus).wrapping_add(self.x as u16) }
    fn ea_absy<B2: Bus>(&mut self, bus: &mut B2) -> u16 { self.fetch16(bus).wrapping_add(self.y as u16) }
    fn ea_idx<B2: Bus>(&mut self, bus: &mut B2) -> u16 { let o = self.fetch(bus).wrapping_add(self.x); self.read16_dp(bus, o) }   // [dp+X]
    fn ea_idy<B2: Bus>(&mut self, bus: &mut B2) -> u16 { let o = self.fetch(bus); self.read16_dp(bus, o).wrapping_add(self.y as u16) }   // [dp]+Y

    // ---- arithmetic
    fn adc(&mut self, a: u8, b: u8) -> u8 {
        let c = (self.psw & C) as u16;
        let r = a as u16 + b as u16 + c;
        self.flag(C, r > 0xFF);
        self.flag(H, (a & 0xF) as u16 + (b & 0xF) as u16 + c > 0xF);
        self.flag(V, (!(a ^ b) & (a ^ r as u8) & 0x80) != 0);
        self.nz(r as u8)
    }
    fn sbc(&mut self, a: u8, b: u8) -> u8 { self.adc(a, !b) }
    fn cmp(&mut self, a: u8, b: u8) { self.flag(C, a >= b); self.nz(a.wrapping_sub(b)); }
    fn or(&mut self, a: u8, b: u8) -> u8 { self.nz(a | b) }
    fn and(&mut self, a: u8, b: u8) -> u8 { self.nz(a & b) }
    fn eor(&mut self, a: u8, b: u8) -> u8 { self.nz(a ^ b) }
    fn asl(&mut self, v: u8) -> u8 { self.flag(C, v & 0x80 != 0); self.nz(v << 1) }
    fn lsr(&mut self, v: u8) -> u8 { self.flag(C, v & 1 != 0); self.nz(v >> 1) }
    fn rol(&mut self, v: u8) -> u8 { let c = self.psw & C; self.flag(C, v & 0x80 != 0); self.nz((v << 1) | c) }
    fn ror(&mut self, v: u8) -> u8 { let c = self.psw & C; self.flag(C, v & 1 != 0); self.nz((v >> 1) | c << 7) }
    fn inc(&mut self, v: u8) -> u8 { self.nz(v.wrapping_add(1)) }
    fn dec(&mut self, v: u8) -> u8 { self.nz(v.wrapping_sub(1)) }

    fn branch<B2: Bus>(&mut self, bus: &mut B2, cond: bool) -> u32 {
        let off = self.fetch(bus) as i8;
        if cond { self.pc = self.pc.wrapping_add(off as i16 as u16); 2 } else { 0 }
    }
    /// `A op= mem` for the eight-way ALU groups; `op` is the opcode's high three bits.
    fn alu(&mut self, op: u8, a: u8, b: u8) -> Option<u8> {
        Some(match op {
            0 => self.or(a, b), 1 => self.and(a, b), 2 => self.eor(a, b),
            3 => { self.cmp(a, b); return None; }
            4 => self.adc(a, b), 5 => self.sbc(a, b),
            _ => self.nz(b),
        })
    }
    fn rmw<B2: Bus>(&mut self, bus: &mut B2, a: u16, op: u8) {
        let v = bus.read(a);
        let r = match op { 0 => self.asl(v), 1 => self.rol(v), 2 => self.lsr(v), 3 => self.ror(v), 4 => self.dec(v), _ => self.inc(v) };
        bus.write(a, r);
    }

    /// One instruction; returns its cycles.
    pub fn step<B2: Bus>(&mut self, bus: &mut B2) -> u32 {
        if self.stopped { return 2; }
        let op = self.fetch(bus);
        let mut cycles = CYCLES[op as usize] as u32;
        let hi = op >> 5;
        match op {
            // ---- the ALU groups on A
            0x04 | 0x24 | 0x44 | 0x64 | 0x84 | 0xA4 | 0xE4 => { let a = self.ea_dp(bus); let b = bus.read(a); if let Some(r) = self.alu(hi, self.a, b) { self.a = r; } }
            0x05 | 0x25 | 0x45 | 0x65 | 0x85 | 0xA5 | 0xE5 => { let a = self.ea_abs(bus); let b = bus.read(a); if let Some(r) = self.alu(hi, self.a, b) { self.a = r; } }
            0x06 | 0x26 | 0x46 | 0x66 | 0x86 | 0xA6 | 0xE6 => { let a = self.dp(self.x); let b = bus.read(a); if let Some(r) = self.alu(hi, self.a, b) { self.a = r; } }
            0x07 | 0x27 | 0x47 | 0x67 | 0x87 | 0xA7 | 0xE7 => { let a = self.ea_idx(bus); let b = bus.read(a); if let Some(r) = self.alu(hi, self.a, b) { self.a = r; } }
            0x08 | 0x28 | 0x48 | 0x68 | 0x88 | 0xA8 | 0xE8 => { let b = self.fetch(bus); if let Some(r) = self.alu(hi, self.a, b) { self.a = r; } }
            0x14 | 0x34 | 0x54 | 0x74 | 0x94 | 0xB4 | 0xF4 => { let a = self.ea_dpx(bus); let b = bus.read(a); if let Some(r) = self.alu(hi, self.a, b) { self.a = r; } }
            0x15 | 0x35 | 0x55 | 0x75 | 0x95 | 0xB5 | 0xF5 => { let a = self.ea_absx(bus); let b = bus.read(a); if let Some(r) = self.alu(hi, self.a, b) { self.a = r; } }
            0x16 | 0x36 | 0x56 | 0x76 | 0x96 | 0xB6 | 0xF6 => { let a = self.ea_absy(bus); let b = bus.read(a); if let Some(r) = self.alu(hi, self.a, b) { self.a = r; } }
            0x17 | 0x37 | 0x57 | 0x77 | 0x97 | 0xB7 | 0xF7 => { let a = self.ea_idy(bus); let b = bus.read(a); if let Some(r) = self.alu(hi, self.a, b) { self.a = r; } }
            // memory to memory: dp,dp (source first), dp,#imm, (X),(Y)
            0x09 | 0x29 | 0x49 | 0x69 | 0x89 | 0xA9 => { let s = self.ea_dp(bus); let b = bus.read(s); let d = self.ea_dp(bus); let a = bus.read(d); if let Some(r) = self.alu(hi, a, b) { bus.write(d, r); } }
            0x18 | 0x38 | 0x58 | 0x78 | 0x98 | 0xB8 => { let b = self.fetch(bus); let d = self.ea_dp(bus); let a = bus.read(d); if let Some(r) = self.alu(hi, a, b) { bus.write(d, r); } }
            0x19 | 0x39 | 0x59 | 0x79 | 0x99 | 0xB9 => { let b = bus.read(self.dp(self.y)); let d = self.dp(self.x); let a = bus.read(d); if let Some(r) = self.alu(hi, a, b) { bus.write(d, r); } }
            0xFA => { let s = self.ea_dp(bus); let v = bus.read(s); let d = self.ea_dp(bus); bus.write(d, v); }
            0x8F => { let v = self.fetch(bus); let d = self.ea_dp(bus); bus.write(d, v); }
            // ---- read-modify-write (ASL ROL LSR ROR DEC INC)
            0x0B | 0x2B | 0x4B | 0x6B | 0x8B | 0xAB => { let a = self.ea_dp(bus); self.rmw(bus, a, hi); }
            0x0C | 0x2C | 0x4C | 0x6C | 0x8C | 0xAC => { let a = self.ea_abs(bus); self.rmw(bus, a, hi); }
            0x1B | 0x3B | 0x5B | 0x7B | 0x9B | 0xBB => { let a = self.ea_dpx(bus); self.rmw(bus, a, hi); }
            0x1C => self.a = self.asl(self.a), 0x3C => self.a = self.rol(self.a), 0x5C => self.a = self.lsr(self.a), 0x7C => self.a = self.ror(self.a),
            0x9C => self.a = self.dec(self.a), 0xBC => self.a = self.inc(self.a),
            0x1D => self.x = self.dec(self.x), 0x3D => self.x = self.inc(self.x), 0xDC => self.y = self.dec(self.y), 0xFC => self.y = self.inc(self.y),
            // ---- loads and stores
            0xE9 => { let a = self.ea_abs(bus); self.x = bus.read(a); self.nz(self.x); }
            0xEB => { let a = self.ea_dp(bus); self.y = bus.read(a); self.nz(self.y); }
            0xEC => { let a = self.ea_abs(bus); self.y = bus.read(a); self.nz(self.y); }
            0xF8 => { let a = self.ea_dp(bus); self.x = bus.read(a); self.nz(self.x); }
            0xF9 => { let a = self.ea_dpy(bus); self.x = bus.read(a); self.nz(self.x); }
            0xFB => { let a = self.ea_dpx(bus); self.y = bus.read(a); self.nz(self.y); }
            0xCD => { self.x = self.fetch(bus); self.nz(self.x); }
            0x8D => { self.y = self.fetch(bus); self.nz(self.y); }
            0xBF => { let a = self.dp(self.x); self.a = bus.read(a); self.x = self.x.wrapping_add(1); self.nz(self.a); }
            0xC4 => { let a = self.ea_dp(bus); bus.write(a, self.a); }
            0xC5 => { let a = self.ea_abs(bus); bus.write(a, self.a); }
            0xC6 => { let a = self.dp(self.x); bus.write(a, self.a); }
            0xC7 => { let a = self.ea_idx(bus); bus.write(a, self.a); }
            0xC9 => { let a = self.ea_abs(bus); bus.write(a, self.x); }
            0xCB => { let a = self.ea_dp(bus); bus.write(a, self.y); }
            0xCC => { let a = self.ea_abs(bus); bus.write(a, self.y); }
            0xD4 => { let a = self.ea_dpx(bus); bus.write(a, self.a); }
            0xD5 => { let a = self.ea_absx(bus); bus.write(a, self.a); }
            0xD6 => { let a = self.ea_absy(bus); bus.write(a, self.a); }
            0xD7 => { let a = self.ea_idy(bus); bus.write(a, self.a); }
            0xD8 => { let a = self.ea_dp(bus); bus.write(a, self.x); }
            0xD9 => { let a = self.ea_dpy(bus); bus.write(a, self.x); }
            0xDB => { let a = self.ea_dpx(bus); bus.write(a, self.y); }
            0xAF => { let a = self.dp(self.x); bus.write(a, self.a); self.x = self.x.wrapping_add(1); }
            0x5D => { self.x = self.a; self.nz(self.x); }
            0x7D => { self.a = self.x; self.nz(self.a); }
            0xDD => { self.a = self.y; self.nz(self.a); }
            0xFD => { self.y = self.a; self.nz(self.y); }
            0x9D => { self.x = self.sp; self.nz(self.x); }
            0xBD => self.sp = self.x,
            // ---- compares on X and Y
            0x1E => { let a = self.ea_abs(bus); let b = bus.read(a); self.cmp(self.x, b); }
            0x3E => { let a = self.ea_dp(bus); let b = bus.read(a); self.cmp(self.x, b); }
            0xC8 => { let b = self.fetch(bus); self.cmp(self.x, b); }
            0x5E => { let a = self.ea_abs(bus); let b = bus.read(a); self.cmp(self.y, b); }
            0x7E => { let a = self.ea_dp(bus); let b = bus.read(a); self.cmp(self.y, b); }
            0xAD => { let b = self.fetch(bus); self.cmp(self.y, b); }
            // ---- 16-bit
            0x1A => { let a = self.ea_dp(bus); let o = a as u8; let v = self.read16_dp(bus, o).wrapping_sub(1); self.nz16(v); bus.write(a, v as u8); bus.write(self.dp(o.wrapping_add(1)), (v >> 8) as u8); }
            0x3A => { let a = self.ea_dp(bus); let o = a as u8; let v = self.read16_dp(bus, o).wrapping_add(1); self.nz16(v); bus.write(a, v as u8); bus.write(self.dp(o.wrapping_add(1)), (v >> 8) as u8); }
            0x5A => { let o = self.fetch(bus); let w = self.read16_dp(bus, o); let ya = self.ya(); self.flag(C, ya >= w); self.nz16(ya.wrapping_sub(w)); }
            0x7A => {
                let o = self.fetch(bus); let w = self.read16_dp(bus, o); let ya = self.ya();
                let r = ya as u32 + w as u32;
                self.flag(C, r > 0xFFFF);
                self.flag(H, (ya & 0xFFF) + (w & 0xFFF) > 0xFFF);
                self.flag(V, (!(ya ^ w) & (ya ^ r as u16) & 0x8000) != 0);
                let r = self.nz16(r as u16); self.set_ya(r);
            }
            0x9A => {
                let o = self.fetch(bus); let w = self.read16_dp(bus, o); let ya = self.ya();
                let r = ya.wrapping_sub(w);
                self.flag(C, ya >= w);
                self.flag(H, (ya & 0xFFF) >= (w & 0xFFF));
                self.flag(V, ((ya ^ w) & (ya ^ r) & 0x8000) != 0);
                let r = self.nz16(r); self.set_ya(r);
            }
            0xBA => { let o = self.fetch(bus); let w = self.read16_dp(bus, o); self.nz16(w); self.set_ya(w); }
            0xDA => { let o = self.fetch(bus); bus.write(self.dp(o), self.a); bus.write(self.dp(o.wrapping_add(1)), self.y); }
            0xCF => { let r = self.y as u16 * self.a as u16; self.set_ya(r); self.nz(self.y); }
            0x9E => {
                let (ya, x) = (self.ya() as u32, self.x as u32);
                self.flag(H, (self.y & 0xF) >= (self.x & 0xF));
                self.flag(V, self.y >= self.x);
                if (self.y as u32) < x << 1 {
                    self.a = (ya / x.max(1)) as u8; self.y = (ya % x.max(1)) as u8;
                } else {
                    let t = ya.wrapping_sub(x << 9); let d = 256 - x;
                    self.a = (255u32.wrapping_sub(t / d)) as u8; self.y = (x + t % d) as u8;
                }
                self.nz(self.a);
            }
            // ---- decimal, nibbles, flags
            0xDF => { if self.psw & C != 0 || self.a > 0x99 { self.a = self.a.wrapping_add(0x60); self.psw |= C; } if self.psw & H != 0 || self.a & 0xF > 9 { self.a = self.a.wrapping_add(6); } self.nz(self.a); }
            0xBE => { if self.psw & C == 0 || self.a > 0x99 { self.a = self.a.wrapping_sub(0x60); self.psw &= !C; } if self.psw & H == 0 || self.a & 0xF > 9 { self.a = self.a.wrapping_sub(6); } self.nz(self.a); }
            0x9F => { self.a = self.a.rotate_left(4); self.nz(self.a); }
            0x60 => self.psw &= !C, 0x80 => self.psw |= C, 0xED => self.psw ^= C,
            0xE0 => self.psw &= !(V | H), 0x20 => self.psw &= !P, 0x40 => self.psw |= P,
            0xA0 => self.psw |= I, 0xC0 => self.psw &= !I,
            // ---- stack
            0x0D => { let p = self.psw; self.push(bus, p); }
            0x2D => { let a = self.a; self.push(bus, a); }
            0x4D => { let x = self.x; self.push(bus, x); }
            0x6D => { let y = self.y; self.push(bus, y); }
            0x8E => self.psw = self.pop(bus),
            0xAE => self.a = self.pop(bus),
            0xCE => self.x = self.pop(bus),
            0xEE => self.y = self.pop(bus),
            // ---- flow
            0x2F => { cycles += self.branch(bus, true); cycles -= 2; }
            0x10 => cycles += self.branch(bus, self.psw & N == 0),
            0x30 => cycles += self.branch(bus, self.psw & N != 0),
            0x50 => cycles += self.branch(bus, self.psw & V == 0),
            0x70 => cycles += self.branch(bus, self.psw & V != 0),
            0x90 => cycles += self.branch(bus, self.psw & C == 0),
            0xB0 => cycles += self.branch(bus, self.psw & C != 0),
            0xD0 => cycles += self.branch(bus, self.psw & Z == 0),
            0xF0 => cycles += self.branch(bus, self.psw & Z != 0),
            0x03 | 0x23 | 0x43 | 0x63 | 0x83 | 0xA3 | 0xC3 | 0xE3 => { let a = self.ea_dp(bus); let v = bus.read(a); cycles += self.branch(bus, v & (1 << hi) != 0); }
            0x13 | 0x33 | 0x53 | 0x73 | 0x93 | 0xB3 | 0xD3 | 0xF3 => { let a = self.ea_dp(bus); let v = bus.read(a); cycles += self.branch(bus, v & (1 << hi) == 0); }
            0x2E => { let a = self.ea_dp(bus); let v = bus.read(a); cycles += self.branch(bus, v != self.a); }
            0xDE => { let a = self.ea_dpx(bus); let v = bus.read(a); cycles += self.branch(bus, v != self.a); }
            0x6E => { let a = self.ea_dp(bus); let v = bus.read(a).wrapping_sub(1); bus.write(a, v); cycles += self.branch(bus, v != 0); }
            0xFE => { self.y = self.y.wrapping_sub(1); cycles += self.branch(bus, self.y != 0); }
            0x5F => self.pc = self.fetch16(bus),
            0x1F => { let a = self.ea_absx(bus); self.pc = self.read16(bus, a); }
            0x3F => { let a = self.fetch16(bus); let pc = self.pc; self.push16(bus, pc); self.pc = a; }
            0x4F => { let u = self.fetch(bus); let pc = self.pc; self.push16(bus, pc); self.pc = 0xFF00 | u as u16; }
            0x01 | 0x11 | 0x21 | 0x31 | 0x41 | 0x51 | 0x61 | 0x71 | 0x81 | 0x91 | 0xA1 | 0xB1 | 0xC1 | 0xD1 | 0xE1 | 0xF1 => {
                let n = (op >> 4) as u16; let pc = self.pc; self.push16(bus, pc); self.pc = self.read16(bus, 0xFFDE - n * 2);
            }
            0x0F => { let pc = self.pc; self.push16(bus, pc); let p = self.psw; self.push(bus, p); self.psw = (self.psw | B) & !I; self.pc = self.read16(bus, 0xFFDE); }
            0x6F => self.pc = self.pop16(bus),
            0x7F => { self.psw = self.pop(bus); self.pc = self.pop16(bus); }
            // ---- bits
            0x02 | 0x22 | 0x42 | 0x62 | 0x82 | 0xA2 | 0xC2 | 0xE2 => { let a = self.ea_dp(bus); let v = bus.read(a); bus.write(a, v | 1 << hi); }
            0x12 | 0x32 | 0x52 | 0x72 | 0x92 | 0xB2 | 0xD2 | 0xF2 => { let a = self.ea_dp(bus); let v = bus.read(a); bus.write(a, v & !(1 << hi)); }
            0x0A | 0x2A | 0x4A | 0x6A | 0x8A | 0xAA | 0xCA | 0xEA => {
                let w = self.fetch16(bus); let a = w & 0x1FFF; let bit = (w >> 13) as u8;
                let v = bus.read(a); let b = (v >> bit) & 1 != 0; let c = self.psw & C != 0;
                match op {
                    0x0A => self.flag(C, c || b), 0x2A => self.flag(C, c || !b),
                    0x4A => self.flag(C, c && b), 0x6A => self.flag(C, c && !b),
                    0x8A => self.flag(C, c ^ b), 0xAA => self.flag(C, b),
                    0xCA => bus.write(a, (v & !(1 << bit)) | (c as u8) << bit),
                    _ => bus.write(a, v ^ (1 << bit)),
                }
            }
            0x0E => { let a = self.ea_abs(bus); let v = bus.read(a); self.nz(self.a.wrapping_sub(v)); bus.write(a, v | self.a); }
            0x4E => { let a = self.ea_abs(bus); let v = bus.read(a); self.nz(self.a.wrapping_sub(v)); bus.write(a, v & !self.a); }
            0x00 => {}
            0xEF | 0xFF => self.stopped = true,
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
    fn run(code: &[u8], steps: usize) -> (Spc, Mem) {
        let mut m = Mem(vec![0; 0x10000]);
        m.0[0x200..0x200 + code.len()].copy_from_slice(code);
        let mut c = Spc::new(); c.pc = 0x200;
        for _ in 0..steps { c.step(&mut m); }
        (c, m)
    }
    #[test]
    fn arithmetic_and_words() {
        // MOV A,#$7F; MOV X,#$01; ADC A,#$01 (no carry) -> $80 V N; MOV $10,#$34; MOV $11,#$12; MOVW YA,$10; ADDW YA,$10 -> $2468
        let (c, _) = run(&[0xE8, 0x7F, 0xCD, 0x01, 0x88, 0x01, 0x8F, 0x34, 0x10, 0x8F, 0x12, 0x11, 0xBA, 0x10, 0x7A, 0x10], 7);
        assert_eq!(c.ya(), 0x2468); assert_eq!(c.psw & (C | Z), 0);
        let (c, _) = run(&[0xE8, 0x7F, 0x88, 0x01], 2);
        assert_eq!(c.a, 0x80); assert_eq!(c.psw & (V | N | H), V | N | H);
        // MUL: Y=3 A=4 -> YA=12; DIV: YA=$0101 X=$10 -> A=$10 Y=1
        let (c, _) = run(&[0x8D, 0x03, 0xE8, 0x04, 0xCF], 3);
        assert_eq!(c.ya(), 12);
        let (c, _) = run(&[0x8D, 0x01, 0xE8, 0x01, 0xCD, 0x10, 0x9E], 4);
        assert_eq!((c.a, c.y), (0x10, 0x01));
        // DAA: $19 + $01 decimal
        let (c, _) = run(&[0x60, 0xE8, 0x19, 0x88, 0x01, 0xDF], 4);
        assert_eq!(c.a, 0x20);
    }
    #[test]
    fn bits_branches_and_stack() {
        // SET1 $20.3; BBS $20.3,+2; MOV A,#$FF (skipped); MOV A,#$55; MOV1 C,$0020.3 -> C; NOT1 $0020.3; CALL sub; (after) MOV X,A
        let code = [
            0x62, 0x20,                   // SET1 $20.3
            0x63, 0x20, 0x02,             // BBS $20.3, skip 2
            0xE8, 0xFF,                   // MOV A,#$FF (skipped)
            0xE8, 0x55,                   // MOV A,#$55
            0xAA, 0x20, 0x60,             // MOV1 C,$0020.3  (bit 3 -> 0x6000 | 0x0020)
            0xEA, 0x20, 0x60,             // NOT1 $0020.3
            0x3F, 0x20, 0x02,             // CALL $0220
            0x5D,                         // MOV X,A
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0xBC,                         // $0220: INC A
            0x6F,                         // RET
        ];
        let (c, m) = run(&code, 9);
        assert_eq!(m.0[0x20], 0x00);
        assert_eq!(c.psw & C, C);
        assert_eq!(c.a, 0x56); assert_eq!(c.x, 0x56); assert_eq!(c.sp, 0xEF); assert_eq!(c.pc, 0x213);
        // DBNZ Y: Y=3, loop decrements A three times
        let (c, _) = run(&[0x8D, 0x03, 0xE8, 0x00, 0x9C, 0xFE, 0xFD], 8);
        assert_eq!(c.a, 0xFD); assert_eq!(c.y, 0);
        // TCALL 1 reads the vector at $FFDC
        let mut m = Mem(vec![0; 0x10000]);
        m.0[0xFFDC] = 0x00; m.0[0xFFDD] = 0x30; m.0[0x200] = 0x11;
        let mut c = Spc::new(); c.pc = 0x200; c.step(&mut m);
        assert_eq!(c.pc, 0x3000); assert_eq!(c.sp, 0xED); assert_eq!(m.0[0x1EF], 0x02); assert_eq!(m.0[0x1EE], 0x01);
    }
}
