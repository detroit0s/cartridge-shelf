//! NEC V810 (the Virtual Boy's "NVC" variant): 32 general registers, 16/32-bit instructions,
//! single-precision floating point in the general registers and bit-string instructions.

pub trait Bus {
    fn read8(&mut self, a: u32) -> u8;
    fn read16(&mut self, a: u32) -> u16;
    fn read32(&mut self, a: u32) -> u32;
    fn write8(&mut self, a: u32, v: u8);
    fn write16(&mut self, a: u32, v: u16);
    fn write32(&mut self, a: u32, v: u32);
    /// Highest pending interrupt level, if any (0 = keypad ... 4 = video).
    fn irq_level(&self) -> Option<u32>;
    /// The processor took an interrupt of this level.
    fn ack_irq(&mut self, level: u32);
}

// PSW bits
const Z: u32 = 1 << 0;
const S: u32 = 1 << 1;
const OV: u32 = 1 << 2;
const CY: u32 = 1 << 3;
const FRO: u32 = 1 << 9; // floating reserved operand
const FIV: u32 = 1 << 8;
const FZD: u32 = 1 << 7;
const ID: u32 = 1 << 12;
const AE: u32 = 1 << 13;
const EP: u32 = 1 << 14;
const NP: u32 = 1 << 15;

pub struct Cpu {
    pub r: [u32; 32],
    pub pc: u32,
    pub psw: u32,
    pub eipc: u32,
    pub eipsw: u32,
    pub fepc: u32,
    pub fepsw: u32,
    pub ecr: u32,
    pub chcw: u32,
    pub adtre: u32,
    pub halted: bool,
}

#[inline] fn sext(v: u32, bits: u32) -> u32 { (((v << (32 - bits)) as i32) >> (32 - bits)) as u32 }

impl Cpu {
    pub fn new() -> Self {
        Cpu { r: [0; 32], pc: 0xFFFF_FFF0, psw: 0x8000, eipc: 0, eipsw: 0, fepc: 0, fepsw: 0, ecr: 0xFFF0, chcw: 0, adtre: 0, halted: false }
    }

    fn cond(&self, c: u32) -> bool {
        let p = self.psw;
        let (z, s, ov, cy) = (p & Z != 0, p & S != 0, p & OV != 0, p & CY != 0);
        let r = match c & 7 {
            0 => ov,
            1 => cy,
            2 => z,
            3 => cy || z,
            4 => s,
            5 => true,
            6 => s != ov,
            _ => (s != ov) || z,
        };
        if c & 8 != 0 { !r } else { r }
    }

    fn flags_zs(&mut self, v: u32) {
        self.psw = (self.psw & !(Z | S | OV)) | if v == 0 { Z } else { 0 } | if v & 0x8000_0000 != 0 { S } else { 0 };
    }
    fn add(&mut self, a: u32, b: u32) -> u32 {
        let (r, c) = a.overflowing_add(b);
        let ov = (!(a ^ b) & (a ^ r)) & 0x8000_0000 != 0;
        self.psw = (self.psw & !(Z | S | OV | CY)) | if r == 0 { Z } else { 0 } | if r & 0x8000_0000 != 0 { S } else { 0 }
            | if ov { OV } else { 0 } | if c { CY } else { 0 };
        r
    }
    fn sub(&mut self, a: u32, b: u32) -> u32 {
        let (r, c) = a.overflowing_sub(b);
        let ov = ((a ^ b) & (a ^ r)) & 0x8000_0000 != 0;
        self.psw = (self.psw & !(Z | S | OV | CY)) | if r == 0 { Z } else { 0 } | if r & 0x8000_0000 != 0 { S } else { 0 }
            | if ov { OV } else { 0 } | if c { CY } else { 0 };
        r
    }
    fn shl(&mut self, v: u32, n: u32) -> u32 {
        let n = n & 31;
        let r = v.wrapping_shl(n);
        let c = n != 0 && (v >> (32 - n)) & 1 != 0;
        self.flags_zs(r);
        self.psw = (self.psw & !CY) | if c { CY } else { 0 };
        r
    }
    fn shr(&mut self, v: u32, n: u32) -> u32 {
        let n = n & 31;
        let r = v.wrapping_shr(n);
        let c = n != 0 && (v >> (n - 1)) & 1 != 0;
        self.flags_zs(r);
        self.psw = (self.psw & !CY) | if c { CY } else { 0 };
        r
    }
    fn sar(&mut self, v: u32, n: u32) -> u32 {
        let n = n & 31;
        let r = ((v as i32) >> n) as u32;
        let c = n != 0 && (v >> (n - 1)) & 1 != 0;
        self.flags_zs(r);
        self.psw = (self.psw & !CY) | if c { CY } else { 0 };
        r
    }

    fn set(&mut self, reg: usize, v: u32) { if reg != 0 { self.r[reg] = v; } }

    /// Raise an exception / interrupt: `code` is the exception code, the handler at
    /// 0xFFFF0000 | handler.
    fn exception(&mut self, code: u32, handler: u32, return_pc: u32) {
        if self.psw & EP != 0 {
            // an exception while handling one: duplexed exception
            self.fepc = return_pc;
            self.fepsw = self.psw;
            self.ecr = (self.ecr & 0xFFFF) | (code << 16);
            self.psw |= NP | ID;
            self.psw &= !AE;
            self.pc = 0xFFFF_FFD0;
            return;
        }
        self.eipc = return_pc;
        self.eipsw = self.psw;
        self.ecr = (self.ecr & 0xFFFF_0000) | code;
        self.psw |= EP | ID;
        self.psw &= !AE;
        self.pc = 0xFFFF_0000 | handler;
    }

    /// Check interrupts, then run one instruction. Returns the cycles it took.
    pub fn step(&mut self, bus: &mut impl Bus) -> u32 {
        if let Some(level) = bus.irq_level() {
            let mask = (self.psw >> 16) & 0xF;
            if self.psw & (ID | EP | NP) == 0 && level >= mask {
                bus.ack_irq(level);
                self.halted = false;
                let ret = self.pc;
                self.exception(0xFE00 | (level << 4), 0xFE00 | (level << 4), ret);
                let lvl = (level + 1).min(15);
                self.psw = (self.psw & !(0xF << 16)) | (lvl << 16);
                return 4;
            }
        }
        if self.halted { return 8; }
        let pc = self.pc;
        let ins = bus.read16(pc) as u32;
        let op = ins >> 10;
        let reg2 = ((ins >> 5) & 31) as usize;
        let reg1 = (ins & 31) as usize;
        let imm5 = ins & 31;
        self.pc = pc.wrapping_add(2);
        let mut cyc = 1;
        match op {
            0x00 => { let v = self.r[reg1]; self.set(reg2, v) }
            0x01 => { let v = self.add(self.r[reg2], self.r[reg1]); self.set(reg2, v) }
            0x02 => { let v = self.sub(self.r[reg2], self.r[reg1]); self.set(reg2, v) }
            0x03 => { self.sub(self.r[reg2], self.r[reg1]); }
            0x04 => { let v = self.shl(self.r[reg2], self.r[reg1]); self.set(reg2, v) }
            0x05 => { let v = self.shr(self.r[reg2], self.r[reg1]); self.set(reg2, v) }
            0x06 => { self.pc = self.r[reg1] & !1; cyc = 3 }
            0x07 => { let v = self.sar(self.r[reg2], self.r[reg1]); self.set(reg2, v) }
            0x08 | 0x0A => {
                let r = if op == 0x08 {
                    (self.r[reg2] as i32 as i64 * self.r[reg1] as i32 as i64) as u64
                } else {
                    self.r[reg2] as u64 * self.r[reg1] as u64
                };
                let lo = r as u32;
                let hi = (r >> 32) as u32;
                let ov = if op == 0x08 { (lo as i32 as i64) as u64 != r } else { hi != 0 };
                self.r[30] = hi;
                self.set(reg2, lo);
                self.psw = (self.psw & !(Z | S | OV)) | if lo == 0 { Z } else { 0 } | if lo & 0x8000_0000 != 0 { S } else { 0 } | if ov { OV } else { 0 };
                cyc = 13;
            }
            0x09 | 0x0B => {
                let d = self.r[reg1];
                if d == 0 {
                    self.exception(0xFF80, 0xFF80, pc);
                    return 1;
                }
                let n = self.r[reg2];
                let (q, rem, ov) = if op == 0x09 {
                    if n == 0x8000_0000 && d == 0xFFFF_FFFF { (0x8000_0000, 0, true) }
                    else { ((n as i32 / d as i32) as u32, (n as i32 % d as i32) as u32, false) }
                } else { (n / d, n % d, false) };
                self.r[30] = rem;
                self.set(reg2, q);
                self.psw = (self.psw & !(Z | S | OV)) | if q == 0 { Z } else { 0 } | if q & 0x8000_0000 != 0 { S } else { 0 } | if ov { OV } else { 0 };
                cyc = if op == 0x09 { 38 } else { 36 };
            }
            0x0C => { let v = self.r[reg2] | self.r[reg1]; self.flags_zs(v); self.set(reg2, v) }
            0x0D => { let v = self.r[reg2] & self.r[reg1]; self.flags_zs(v); self.set(reg2, v) }
            0x0E => { let v = self.r[reg2] ^ self.r[reg1]; self.flags_zs(v); self.set(reg2, v) }
            0x0F => { let v = !self.r[reg1]; self.flags_zs(v); self.set(reg2, v) }
            0x10 => self.set(reg2, sext(imm5, 5)),
            0x11 => { let v = self.add(self.r[reg2], sext(imm5, 5)); self.set(reg2, v) }
            0x12 => { let v = self.cond(imm5 & 15) as u32; self.set(reg2, v) }
            0x13 => { self.sub(self.r[reg2], sext(imm5, 5)); }
            0x14 => { let v = self.shl(self.r[reg2], imm5); self.set(reg2, v) }
            0x15 => { let v = self.shr(self.r[reg2], imm5); self.set(reg2, v) }
            0x16 => self.psw &= !ID,
            0x17 => { let v = self.sar(self.r[reg2], imm5); self.set(reg2, v) }
            0x18 => {
                let ret = self.pc;
                let v = imm5;
                self.exception(0xFFA0 + v, if v < 16 { 0xFFA0 } else { 0xFFB0 }, ret);
                cyc = 15;
            }
            0x19 => {
                if self.psw & NP != 0 { self.pc = self.fepc; self.psw = self.fepsw; }
                else { self.pc = self.eipc; self.psw = self.eipsw; }
                cyc = 10;
            }
            0x1A => { self.halted = true; }
            0x1C => {
                let v = self.r[reg2];
                match imm5 {
                    0 => self.eipc = v & !1,
                    1 => self.eipsw = v & 0x000F_F3FF,
                    2 => self.fepc = v & !1,
                    3 => self.fepsw = v & 0x000F_F3FF,
                    5 => self.psw = v & 0x000F_F3FF,
                    24 => self.chcw = v & 2,
                    25 => self.adtre = v & !1,
                    _ => {}
                }
            }
            0x1D => {
                let v = match imm5 {
                    0 => self.eipc, 1 => self.eipsw, 2 => self.fepc, 3 => self.fepsw, 4 => self.ecr,
                    5 => self.psw, 6 => 0x0000_5346, 7 => 0x0000_00E0, 24 => self.chcw, 25 => self.adtre,
                    _ => 0,
                };
                self.set(reg2, v);
            }
            0x1E => self.psw |= ID,
            0x1F => { cyc = self.bitstring(bus, imm5) }
            0x20..=0x27 => {
                let c = (ins >> 9) & 15;
                if c != 0x0D && self.cond(c) {
                    self.pc = pc.wrapping_add(sext(ins & 0x1FF, 9));
                    cyc = 3;
                }
            }
            _ => {
                // 32-bit instructions
                let lo = bus.read16(pc.wrapping_add(2)) as u32;
                self.pc = pc.wrapping_add(4);
                let imm = lo;
                let disp = sext(lo, 16);
                match op {
                    0x28 => { let v = self.r[reg1].wrapping_add(disp); self.set(reg2, v) }
                    0x29 => { let v = self.add(self.r[reg1], disp); self.set(reg2, v) }
                    0x2A | 0x2B => {
                        let d = sext(((ins & 0x3FF) << 16) | lo, 26);
                        if op == 0x2B { self.r[31] = pc.wrapping_add(4); }
                        self.pc = pc.wrapping_add(d) & !1;
                        cyc = 3;
                    }
                    0x2C => { let v = self.r[reg1] | imm; self.flags_zs(v); self.set(reg2, v) }
                    0x2D => { let v = self.r[reg1] & imm; self.flags_zs(v); self.set(reg2, v) }
                    0x2E => { let v = self.r[reg1] ^ imm; self.flags_zs(v); self.set(reg2, v) }
                    0x2F => { let v = self.r[reg1].wrapping_add(imm << 16); self.set(reg2, v) }
                    0x30 | 0x38 => { let a = self.r[reg1].wrapping_add(disp); let b = bus.read8(a) as u32; self.set(reg2, if op == 0x30 { sext(b, 8) } else { b }); cyc = 4 }
                    0x31 | 0x39 => { let a = self.r[reg1].wrapping_add(disp) & !1; let h = bus.read16(a) as u32; self.set(reg2, if op == 0x31 { sext(h, 16) } else { h }); cyc = 4 }
                    0x33 | 0x3B => { let a = self.r[reg1].wrapping_add(disp) & !3; let w = bus.read32(a); self.set(reg2, w); cyc = 4 }
                    0x34 | 0x3C => { let a = self.r[reg1].wrapping_add(disp); bus.write8(a, self.r[reg2] as u8); cyc = 2 }
                    0x35 | 0x3D => { let a = self.r[reg1].wrapping_add(disp) & !1; bus.write16(a, self.r[reg2] as u16); cyc = 2 }
                    0x37 | 0x3F => { let a = self.r[reg1].wrapping_add(disp) & !3; bus.write32(a, self.r[reg2]); cyc = 2 }
                    0x3A => {
                        let a = self.r[reg1].wrapping_add(disp) & !3;
                        let old = bus.read32(a);
                        self.sub(self.r[reg2], old);
                        if old == self.r[reg2] { bus.write32(a, self.r[30]); } else { bus.write32(a, old); }
                        self.r[30] = old;
                        cyc = 22;
                    }
                    0x3E => { cyc = self.extended(reg1, reg2, lo >> 10) }
                    _ => {
                        // illegal opcode
                        self.exception(0xFF90, 0xFF90, pc);
                    }
                }
            }
        }
        cyc
    }

    fn fset(&mut self, v: f32) -> u32 {
        let b = v.to_bits();
        self.psw = (self.psw & !(Z | S | OV | CY)) | if v == 0.0 { Z } else { 0 } | if v < 0.0 { S | CY } else { 0 };
        b
    }

    fn extended(&mut self, reg1: usize, reg2: usize, sub: u32) -> u32 {
        let a = f32::from_bits(self.r[reg2]);
        let b = f32::from_bits(self.r[reg1]);
        match sub {
            0x00 => { let d = a - b; self.fset(d); 10 }
            0x02 => { let v = self.fset(self.r[reg1] as i32 as f32); self.set(reg2, v); 16 }
            0x03 | 0x0B => {
                let x = if sub == 0x03 { b.round_ties_even() } else { b.trunc() };
                let v = if x.is_nan() || x >= 2147483648.0 || x < -2147483648.0 { self.psw |= FIV; 0x8000_0000 } else { x as i32 as u32 };
                self.flags_zs(v);
                self.set(reg2, v);
                14
            }
            0x04 => { let v = self.fset(a + b); self.set(reg2, v); 28 }
            0x05 => { let v = self.fset(a - b); self.set(reg2, v); 28 }
            0x06 => { let v = self.fset(a * b); self.set(reg2, v); 30 }
            0x07 => {
                if b == 0.0 { self.psw |= FZD; if a == 0.0 { self.psw |= FIV; } }
                let v = self.fset(a / b);
                self.set(reg2, v);
                44
            }
            0x08 => { let v = self.r[reg2]; let r = (v & 0xFFFF_0000) | ((v & 0xFF) << 8) | ((v >> 8) & 0xFF); self.set(reg2, r); 6 }
            0x09 => { let v = self.r[reg2]; self.set(reg2, v.rotate_left(16)); 1 }
            0x0A => { let v = self.r[reg1].reverse_bits(); self.set(reg2, v); 22 }
            0x0C => {
                let x = sext(self.r[reg1] & 0x1FFFF, 17) as i32;
                let y = self.r[reg2] as i16 as i32;
                self.set(reg2, x.wrapping_mul(y) as u32);
                9
            }
            _ => { self.psw |= FRO; 1 }
        }
    }

    /// Bit-string instructions: r30 = source address, r27 = source bit offset, r29 = destination
    /// address, r26 = destination bit offset, r28 = length in bits.
    fn bitstring(&mut self, bus: &mut impl Bus, sub: u32) -> u32 {
        match sub {
            0..=3 => {
                // search for a 0 (0, 1) or a 1 (2, 3), upward (0, 2) or downward (1, 3)
                let want = sub >= 2;
                let down = sub & 1 != 0;
                let mut cyc = 0;
                self.psw |= Z;
                while self.r[28] != 0 {
                    let addr = self.r[30] & !3;
                    let word = bus.read32(addr);
                    let bit = self.r[27] & 31;
                    let v = (word >> bit) & 1 != 0;
                    self.r[29] = self.r[29].wrapping_add(1);
                    self.r[28] -= 1;
                    if down {
                        if bit == 0 { self.r[27] = 31; self.r[30] = self.r[30].wrapping_sub(4); } else { self.r[27] -= 1; }
                    } else if bit == 31 { self.r[27] = 0; self.r[30] = self.r[30].wrapping_add(4); } else { self.r[27] += 1; }
                    cyc += 3;
                    if v == want { self.psw &= !Z; break; }
                }
                cyc + 13
            }
            8..=15 => {
                let mut cyc = 0;
                while self.r[28] != 0 {
                    let sa = self.r[30] & !3;
                    let da = self.r[29] & !3;
                    let sb = (bus.read32(sa) >> (self.r[27] & 31)) & 1;
                    let dw = bus.read32(da);
                    let db = (dw >> (self.r[26] & 31)) & 1;
                    let r = match sub {
                        8 => db | sb, 9 => db & sb, 10 => db ^ sb, 11 => sb,
                        12 => db | (sb ^ 1), 13 => db & (sb ^ 1), 14 => db ^ (sb ^ 1), _ => sb ^ 1,
                    };
                    let nw = (dw & !(1 << (self.r[26] & 31))) | (r << (self.r[26] & 31));
                    bus.write32(da, nw);
                    self.r[27] += 1;
                    if self.r[27] == 32 { self.r[27] = 0; self.r[30] = self.r[30].wrapping_add(4); }
                    self.r[26] += 1;
                    if self.r[26] == 32 { self.r[26] = 0; self.r[29] = self.r[29].wrapping_add(4); }
                    self.r[28] -= 1;
                    cyc += 6;
                }
                cyc + 20
            }
            _ => { self.exception(0xFF90, 0xFF90, self.pc.wrapping_sub(2)); 1 }
        }
    }
}
