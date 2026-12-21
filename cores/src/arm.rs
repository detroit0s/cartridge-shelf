//! Generic ARM interpreter shared by the DS cores: ARMv4T (ARM7TDMI) and ARMv5TE (ARM946E-S).
//! The CPU owns only registers; memory, coprocessor 15 and BIOS calls go through [`Bus`].
//! `r[15]` always holds the address of the next instruction to execute.

pub trait Bus {
    fn read8(&mut self, a: u32) -> u8;
    fn read16(&mut self, a: u32) -> u16; // a is halfword aligned
    fn read32(&mut self, a: u32) -> u32; // a is word aligned
    fn write8(&mut self, a: u32, v: u8);
    fn write16(&mut self, a: u32, v: u16);
    fn write32(&mut self, a: u32, v: u32);
    fn fetch16(&mut self, a: u32) -> u16 { self.read16(a) }
    fn fetch32(&mut self, a: u32) -> u32 { self.read32(a) }
    /// Software interrupt; the BIOS is emulated in Rust.
    fn swi(&mut self, cpu: &mut Arm, n: u32, pc: u32);
    fn cp15_read(&mut self, _reg: u32) -> u32 { 0 }
    fn cp15_write(&mut self, _reg: u32, _v: u32) {}
    /// Base address of the exception vectors (0 or 0xFFFF0000).
    fn vectors(&self) -> u32 { 0 }
}

const FN: u32 = 1 << 31;
const FZ: u32 = 1 << 30;
const FC: u32 = 1 << 29;
const FV: u32 = 1 << 28;
const FQ: u32 = 1 << 27;
pub const T: u32 = 1 << 5;

fn bank(mode: u32) -> usize {
    match mode & 0x1F {
        0x11 => 1,
        0x12 => 2,
        0x13 => 3,
        0x17 => 4,
        0x1B => 5,
        _ => 0,
    }
}

crate::snap_struct!(Arm { r, cpsr, bank_sp, bank_lr, bank_spsr, fiq_r, usr_r, v5, halted, extra });
#[derive(Clone)]
pub struct Arm {
    pub r: [u32; 16],
    pub cpsr: u32,
    bank_sp: [u32; 6],
    bank_lr: [u32; 6],
    bank_spsr: [u32; 6],
    fiq_r: [u32; 5],
    usr_r: [u32; 5],
    pub v5: bool,
    pub halted: bool,
    /// extra cycles spent by the current instruction (multiplies, branches, loads)
    extra: u32,
}

impl Arm {
    pub fn new(v5: bool) -> Arm {
        Arm {
            r: [0; 16],
            cpsr: 0xD3,
            bank_sp: [0; 6],
            bank_lr: [0; 6],
            bank_spsr: [0; 6],
            fiq_r: [0; 5],
            usr_r: [0; 5],
            v5,
            halted: false,
            extra: 0,
        }
    }

    // ------------------------------------------------------------------ modes & flags
    pub fn switch_mode(&mut self, new: u32) {
        let old = self.cpsr & 0x1F;
        let (ob, nb) = (bank(old), bank(new));
        if ob != nb {
            self.bank_sp[ob] = self.r[13];
            self.bank_lr[ob] = self.r[14];
            if ob == 1 {
                self.fiq_r.copy_from_slice(&self.r[8..13]);
                self.r[8..13].copy_from_slice(&self.usr_r);
            }
            if nb == 1 {
                self.usr_r.copy_from_slice(&self.r[8..13]);
                self.r[8..13].copy_from_slice(&self.fiq_r);
            }
            self.r[13] = self.bank_sp[nb];
            self.r[14] = self.bank_lr[nb];
        }
        self.cpsr = (self.cpsr & !0x1F) | (new & 0x1F);
    }
    /// Set the stack pointer of another mode (used by direct boot).
    pub fn set_banked_sp(&mut self, mode: u32, sp: u32) {
        if bank(mode) == bank(self.cpsr) { self.r[13] = sp; } else { self.bank_sp[bank(mode)] = sp; }
    }
    pub fn set_cpsr(&mut self, v: u32) {
        self.switch_mode(v & 0x1F);
        self.cpsr = v;
    }
    fn spsr(&self) -> u32 {
        let b = bank(self.cpsr);
        if b == 0 { self.cpsr } else { self.bank_spsr[b] }
    }
    fn set_spsr(&mut self, v: u32) {
        let b = bank(self.cpsr);
        if b != 0 { self.bank_spsr[b] = v; }
    }
    pub fn thumb(&self) -> bool { self.cpsr & T != 0 }

    /// Take an IRQ if they are enabled. Returns true when taken.
    pub fn irq(&mut self, vectors: u32) -> bool {
        if self.cpsr & 0x80 != 0 {
            return false;
        }
        self.halted = false;
        let ret = self.r[15].wrapping_add(4);
        let old = self.cpsr;
        self.switch_mode(0x12);
        self.bank_spsr[2] = old;
        self.r[14] = ret;
        self.cpsr = (self.cpsr & !T) | 0x80;
        self.r[15] = vectors + 0x18;
        true
    }

    #[inline]
    fn flag(&self, f: u32) -> bool { self.cpsr & f != 0 }
    #[inline]
    fn setf(&mut self, f: u32, on: bool) { if on { self.cpsr |= f } else { self.cpsr &= !f } }
    #[inline]
    fn nz(&mut self, v: u32) {
        self.cpsr = (self.cpsr & !(FN | FZ)) | (v & FN) | if v == 0 { FZ } else { 0 };
    }
    fn cond(&self, c: u32) -> bool {
        let (n, z, cf, v) = (self.flag(FN), self.flag(FZ), self.flag(FC), self.flag(FV));
        match c {
            0 => z, 1 => !z, 2 => cf, 3 => !cf, 4 => n, 5 => !n, 6 => v, 7 => !v,
            8 => cf && !z, 9 => !cf || z, 10 => n == v, 11 => n != v,
            12 => !z && n == v, 13 => z || n != v, 14 => true, _ => false,
        }
    }
    fn add(&mut self, a: u32, b: u32, cin: bool, s: bool) -> u32 {
        let r = a as u64 + b as u64 + cin as u64;
        let res = r as u32;
        if s {
            self.nz(res);
            self.setf(FC, r > 0xFFFF_FFFF);
            self.setf(FV, (!(a ^ b) & (a ^ res)) & 0x8000_0000 != 0);
        }
        res
    }
    fn sub(&mut self, a: u32, b: u32, cin: bool, s: bool) -> u32 { self.add(a, !b, cin, s) }

    fn shift_imm(&self, kind: u32, v: u32, amt: u32) -> (u32, bool) {
        let c = self.flag(FC);
        match kind {
            0 => if amt == 0 { (v, c) } else { (v << amt, (v >> (32 - amt)) & 1 != 0) },
            1 => if amt == 0 { (0, v >> 31 != 0) } else { (v >> amt, (v >> (amt - 1)) & 1 != 0) },
            2 => {
                if amt == 0 { let s = ((v as i32) >> 31) as u32; (s, s & 1 != 0) }
                else { (((v as i32) >> amt) as u32, (v >> (amt - 1)) & 1 != 0) }
            }
            _ => {
                if amt == 0 { (((c as u32) << 31) | (v >> 1), v & 1 != 0) }
                else { (v.rotate_right(amt), (v >> (amt - 1)) & 1 != 0) }
            }
        }
    }
    fn shift_reg(&self, kind: u32, v: u32, amt: u32) -> (u32, bool) {
        let c = self.flag(FC);
        if amt == 0 {
            return (v, c);
        }
        match kind {
            0 => if amt < 32 { (v << amt, (v >> (32 - amt)) & 1 != 0) } else if amt == 32 { (0, v & 1 != 0) } else { (0, false) },
            1 => if amt < 32 { (v >> amt, (v >> (amt - 1)) & 1 != 0) } else if amt == 32 { (0, v >> 31 != 0) } else { (0, false) },
            2 => {
                if amt < 32 { (((v as i32) >> amt) as u32, (v >> (amt - 1)) & 1 != 0) }
                else { let s = ((v as i32) >> 31) as u32; (s, s & 1 != 0) }
            }
            _ => {
                let r = amt & 31;
                if r == 0 { (v, v >> 31 != 0) } else { (v.rotate_right(r), (v >> (r - 1)) & 1 != 0) }
            }
        }
    }

    pub fn bx(&mut self, t: u32) {
        if t & 1 != 0 {
            self.cpsr |= T;
            self.r[15] = t & !1;
        } else {
            self.cpsr &= !T;
            self.r[15] = t & !3;
        }
    }
    /// PC written by a load: ARMv5 switches state from bit 0, ARMv4 does not.
    fn load_pc(&mut self, v: u32) {
        if self.v5 { self.bx(v); } else { self.set_pc(v); }
        self.extra += 2;
    }
    fn set_pc(&mut self, v: u32) {
        self.r[15] = if self.cpsr & T != 0 { v & !1 } else { v & !3 };
    }

    fn rd32<B: Bus>(&self, bus: &mut B, a: u32) -> u32 {
        bus.read32(a & !3).rotate_right((a & 3) * 8)
    }

    // ------------------------------------------------------------------ step
    /// Execute one instruction; returns cycles used (roughly).
    pub fn step<B: Bus>(&mut self, bus: &mut B) -> u32 {
        self.extra = 0;
        let pc = self.r[15];
        if self.cpsr & T != 0 {
            let op = bus.fetch16(pc) as u32;
            self.r[15] = pc.wrapping_add(2);
            self.exec_thumb(bus, op, pc);
        } else {
            let op = bus.fetch32(pc);
            self.r[15] = pc.wrapping_add(4);
            self.exec_arm(bus, op, pc);
        }
        1 + self.extra
    }

    // ------------------------------------------------------------------ ARM
    fn exec_arm<B: Bus>(&mut self, bus: &mut B, op: u32, pc: u32) {
        let cond = op >> 28;
        if cond == 0xF {
            // ARMv5 unconditional space: BLX <imm>, PLD
            if self.v5 && (op >> 25) & 7 == 5 {
                let off = (((op & 0xFF_FFFF) << 8) as i32 >> 6) as u32 | ((op >> 23) & 2);
                self.r[14] = pc.wrapping_add(4);
                self.cpsr |= T;
                self.r[15] = pc.wrapping_add(8).wrapping_add(off);
                self.extra += 2;
            }
            return;
        }
        if !self.cond(cond) {
            return;
        }
        // fast paths for the common instruction classes
        match (op >> 25) & 7 {
            2 => { self.arm_single(bus, op, pc); return; }
            3 if op & 0x10 == 0 => { self.arm_single(bus, op, pc); return; }
            4 => { self.arm_block(bus, op, pc); return; }
            5 => {
                let off = (((op & 0xFF_FFFF) << 8) as i32 >> 6) as u32;
                if op & (1 << 24) != 0 { self.r[14] = pc.wrapping_add(4); }
                self.r[15] = pc.wrapping_add(8).wrapping_add(off);
                self.extra += 2;
                return;
            }
            1 if op & 0x01B0_0000 != 0x0120_0000 && op & 0x01B0_0000 != 0x0160_0000 => { self.arm_data(op, pc); return; }
            0 if op & 0x90 != 0x90 && op & 0x0190_0000 != 0x0100_0000 => { self.arm_data(op, pc); return; }
            _ => {}
        }
        let rget = |c: &Arm, n: u32| -> u32 { if n == 15 { pc.wrapping_add(8) } else { c.r[n as usize] } };

        if op & 0x0FFF_FFF0 == 0x012F_FF10 {
            let t = rget(self, op & 15);
            self.bx(t);
            self.extra += 2;
            return;
        }
        if self.v5 {
            if op & 0x0FFF_FFF0 == 0x012F_FF30 {
                // BLX <reg>
                let t = rget(self, op & 15);
                self.r[14] = pc.wrapping_add(4);
                self.bx(t);
                self.extra += 2;
                return;
            }
            if op & 0x0FFF_0FF0 == 0x016F_0F10 {
                let v = self.r[(op & 15) as usize];
                self.r[((op >> 12) & 15) as usize] = v.leading_zeros();
                return;
            }
            if op & 0x0F90_0FF0 == 0x0100_0050 {
                self.arm_qarith(op);
                return;
            }
            if op & 0x0F90_0090 == 0x0100_0080 {
                self.arm_smul(op);
                return;
            }
        }
        if op & 0x0FB0_0FF0 == 0x0100_0090 {
            let (rn, rd, rm) = ((op >> 16) & 15, (op >> 12) & 15, op & 15);
            let addr = self.r[rn as usize];
            let src = self.r[rm as usize];
            if op & (1 << 22) != 0 {
                let t = bus.read8(addr) as u32;
                bus.write8(addr, src as u8);
                self.r[rd as usize] = t;
            } else {
                let t = self.rd32(bus, addr);
                bus.write32(addr & !3, src);
                self.r[rd as usize] = t;
            }
            return;
        }
        if op & 0x0FC0_00F0 == 0x0000_0090 {
            let (rd, rn, rs, rm) = ((op >> 16) & 15, (op >> 12) & 15, (op >> 8) & 15, op & 15);
            let mut v = self.r[rm as usize].wrapping_mul(self.r[rs as usize]);
            if op & (1 << 21) != 0 { v = v.wrapping_add(self.r[rn as usize]); }
            self.r[rd as usize] = v;
            if op & (1 << 20) != 0 { self.nz(v); }
            self.extra += 2;
            return;
        }
        if op & 0x0F80_00F0 == 0x0080_0090 {
            let (hi, lo, rs, rm) = ((op >> 16) & 15, (op >> 12) & 15, (op >> 8) & 15, op & 15);
            let (a, b) = (self.r[rm as usize], self.r[rs as usize]);
            let mut v: u64 = if op & (1 << 22) != 0 {
                (a as i32 as i64).wrapping_mul(b as i32 as i64) as u64
            } else {
                a as u64 * b as u64
            };
            if op & (1 << 21) != 0 {
                v = v.wrapping_add(((self.r[hi as usize] as u64) << 32) | self.r[lo as usize] as u64);
            }
            self.r[lo as usize] = v as u32;
            self.r[hi as usize] = (v >> 32) as u32;
            if op & (1 << 20) != 0 {
                self.setf(FN, v >> 63 != 0);
                self.setf(FZ, v == 0);
            }
            self.extra += 3;
            return;
        }
        if op & 0x0E00_0090 == 0x0000_0090 && op & 0x60 != 0 {
            self.arm_halfword(bus, op, pc);
            return;
        }
        if op & 0x0FBF_0FFF == 0x010F_0000 {
            let v = if op & (1 << 22) != 0 { self.spsr() } else { self.cpsr };
            self.r[((op >> 12) & 15) as usize] = v;
            return;
        }
        if op & 0x0DB0_F000 == 0x0120_F000 {
            let v = if op & (1 << 25) != 0 {
                (op & 0xFF).rotate_right(((op >> 8) & 15) * 2)
            } else {
                self.r[(op & 15) as usize]
            };
            let mut mask = 0u32;
            if op & (1 << 19) != 0 { mask |= 0xFF00_0000; }
            if op & (1 << 18) != 0 { mask |= 0x00FF_0000; }
            if op & (1 << 17) != 0 { mask |= 0x0000_FF00; }
            if op & (1 << 16) != 0 { mask |= 0x0000_00FF; }
            if op & (1 << 22) != 0 {
                let s = self.spsr();
                self.set_spsr((s & !mask) | (v & mask));
            } else {
                if self.cpsr & 0x1F == 0x10 { mask &= 0xFF00_0000; }
                let c = (self.cpsr & !mask) | (v & mask);
                self.set_cpsr(c);
            }
            return;
        }
        match (op >> 25) & 7 {
            0 | 1 => self.arm_data(op, pc),
            2 | 3 => {
                if op & (1 << 25) != 0 && op & 0x10 != 0 {
                    return; // undefined
                }
                self.arm_single(bus, op, pc);
            }
            4 => self.arm_block(bus, op, pc),
            5 => {
                let off = (((op & 0xFF_FFFF) << 8) as i32 >> 6) as u32;
                if op & (1 << 24) != 0 {
                    self.r[14] = pc.wrapping_add(4);
                }
                self.r[15] = pc.wrapping_add(8).wrapping_add(off);
                self.extra += 2;
            }
            7 => {
                if op & (1 << 24) != 0 {
                    bus.swi(self, (op >> 16) & 0xFF, pc);
                    self.extra += 10;
                } else if op & 0x10 != 0 && (op >> 8) & 15 == 15 {
                    // MRC / MCR p15
                    let reg = (((op >> 16) & 15) << 8) | ((op & 15) << 4) | ((op >> 5) & 7);
                    let rd = ((op >> 12) & 15) as usize;
                    if op & (1 << 20) != 0 {
                        let v = bus.cp15_read(reg);
                        if rd != 15 { self.r[rd] = v; }
                    } else {
                        let v = if rd == 15 { pc.wrapping_add(12) } else { self.r[rd] };
                        bus.cp15_write(reg, v);
                    }
                }
            }
            _ => {}
        }
    }

    fn arm_qarith(&mut self, op: u32) {
        let (rn, rd, rm) = (((op >> 16) & 15) as usize, ((op >> 12) & 15) as usize, (op & 15) as usize);
        let sat = |v: i64, q: &mut bool| -> i32 {
            if v > i32::MAX as i64 { *q = true; i32::MAX } else if v < i32::MIN as i64 { *q = true; i32::MIN } else { v as i32 }
        };
        let mut q = false;
        let a = self.r[rm] as i32 as i64;
        let mut b = self.r[rn] as i32 as i64;
        let opc = (op >> 21) & 3;
        if opc & 2 != 0 {
            b = sat(b * 2, &mut q) as i64;
        }
        let v = if opc & 1 == 0 { sat(a + b, &mut q) } else { sat(a - b, &mut q) };
        self.r[rd] = v as u32;
        if q { self.cpsr |= FQ; }
    }

    fn arm_smul(&mut self, op: u32) {
        let (rd, rn, rs, rm) = (((op >> 16) & 15) as usize, ((op >> 12) & 15) as usize, ((op >> 8) & 15) as usize, (op & 15) as usize);
        let half = |v: u32, top: bool| -> i64 { (if top { (v >> 16) as i16 } else { v as i16 }) as i64 };
        let x = op & (1 << 5) != 0;
        let y = op & (1 << 6) != 0;
        match (op >> 21) & 3 {
            0 => {
                let p = half(self.r[rm], x) * half(self.r[rs], y);
                let s = p + self.r[rn] as i32 as i64;
                if s != s as i32 as i64 { self.cpsr |= FQ; }
                self.r[rd] = s as u32;
            }
            1 => {
                let p = (self.r[rm] as i32 as i64 * half(self.r[rs], y)) >> 16;
                if !x {
                    let s = p + self.r[rn] as i32 as i64;
                    if s != s as i32 as i64 { self.cpsr |= FQ; }
                    self.r[rd] = s as u32;
                } else {
                    self.r[rd] = p as u32;
                }
            }
            2 => {
                let p = half(self.r[rm], x) * half(self.r[rs], y);
                let acc = (((self.r[rd] as u64) << 32) | self.r[rn] as u64) as i64;
                let s = acc.wrapping_add(p) as u64;
                self.r[rn] = s as u32;
                self.r[rd] = (s >> 32) as u32;
            }
            _ => {
                self.r[rd] = (half(self.r[rm], x) * half(self.r[rs], y)) as u32;
            }
        }
        self.extra += 1;
    }

    fn arm_data(&mut self, op: u32, pc: u32) {
        let opc = (op >> 21) & 15;
        let s = op & (1 << 20) != 0;
        let rn = (op >> 16) & 15;
        let rd = (op >> 12) & 15;
        let reg_shift = op & (1 << 25) == 0 && op & 0x10 != 0;
        let pcv = pc.wrapping_add(if reg_shift { 12 } else { 8 });
        let (op2, sc) = if op & (1 << 25) != 0 {
            let rot = ((op >> 8) & 15) * 2;
            let v = (op & 0xFF).rotate_right(rot);
            (v, if rot == 0 { self.flag(FC) } else { v >> 31 != 0 })
        } else {
            let rm = op & 15;
            let v = if rm == 15 { pcv } else { self.r[rm as usize] };
            let kind = (op >> 5) & 3;
            if reg_shift {
                self.extra += 1;
                self.shift_reg(kind, v, self.r[((op >> 8) & 15) as usize] & 0xFF)
            } else {
                self.shift_imm(kind, v, (op >> 7) & 31)
            }
        };
        let a = if rn == 15 { pcv } else { self.r[rn as usize] };
        let c = self.flag(FC);
        let res = match opc {
            0 | 8 => a & op2,
            1 | 9 => a ^ op2,
            2 => self.sub(a, op2, true, s),
            3 => self.sub(op2, a, true, s),
            4 => self.add(a, op2, false, s),
            5 => self.add(a, op2, c, s),
            6 => self.sub(a, op2, c, s),
            7 => self.sub(op2, a, c, s),
            10 => self.sub(a, op2, true, true),
            11 => self.add(a, op2, false, true),
            12 => a | op2,
            13 => op2,
            14 => a & !op2,
            _ => !op2,
        };
        if matches!(opc, 0 | 1 | 8 | 9 | 12 | 13 | 14 | 15) && s {
            self.nz(res);
            self.setf(FC, sc);
        }
        if (8..=11).contains(&opc) {
            return;
        }
        if rd == 15 {
            if s {
                let sp = self.spsr();
                self.set_cpsr(sp);
            }
            self.set_pc(res);
            self.extra += 2;
        } else {
            self.r[rd as usize] = res;
        }
    }

    fn arm_single<B: Bus>(&mut self, bus: &mut B, op: u32, pc: u32) {
        let (p, u, b, w, l) = (op & (1 << 24) != 0, op & (1 << 23) != 0, op & (1 << 22) != 0, op & (1 << 21) != 0, op & (1 << 20) != 0);
        let rn = ((op >> 16) & 15) as usize;
        let rd = ((op >> 12) & 15) as usize;
        let off = if op & (1 << 25) != 0 {
            let rm = (op & 15) as usize;
            let v = if rm == 15 { pc.wrapping_add(8) } else { self.r[rm] };
            self.shift_imm((op >> 5) & 3, v, (op >> 7) & 31).0
        } else {
            op & 0xFFF
        };
        let base = if rn == 15 { pc.wrapping_add(8) } else { self.r[rn] };
        let moved = if u { base.wrapping_add(off) } else { base.wrapping_sub(off) };
        let addr = if p { moved } else { base };
        if l {
            let v = if b { bus.read8(addr) as u32 } else { self.rd32(bus, addr) };
            if (!p || w) && rn != 15 { self.r[rn] = moved; }
            if rd == 15 { self.load_pc(v); } else { self.r[rd] = v; }
            self.extra += 1;
        } else {
            let v = if rd == 15 { pc.wrapping_add(12) } else { self.r[rd] };
            if b { bus.write8(addr, v as u8); } else { bus.write32(addr & !3, v); }
            if (!p || w) && rn != 15 { self.r[rn] = moved; }
        }
    }

    fn arm_halfword<B: Bus>(&mut self, bus: &mut B, op: u32, pc: u32) {
        let (p, u, imm, w, l) = (op & (1 << 24) != 0, op & (1 << 23) != 0, op & (1 << 22) != 0, op & (1 << 21) != 0, op & (1 << 20) != 0);
        let rn = ((op >> 16) & 15) as usize;
        let rd = ((op >> 12) & 15) as usize;
        let sh = (op >> 5) & 3;
        let off = if imm { ((op >> 4) & 0xF0) | (op & 0xF) } else { self.r[(op & 15) as usize] };
        let base = if rn == 15 { pc.wrapping_add(8) } else { self.r[rn] };
        let moved = if u { base.wrapping_add(off) } else { base.wrapping_sub(off) };
        let addr = if p { moved } else { base };
        if !l && sh >= 2 {
            // ARMv5 LDRD (sh=2) / STRD (sh=3)
            if !self.v5 { return; }
            let rd = rd & !1;
            if sh == 2 {
                let a = bus.read32(addr & !3);
                let b2 = bus.read32(addr.wrapping_add(4) & !3);
                if (!p || w) && rn != 15 { self.r[rn] = moved; }
                self.r[rd] = a;
                if rd + 1 == 15 { self.load_pc(b2); } else { self.r[rd + 1] = b2; }
            } else {
                bus.write32(addr & !3, self.r[rd]);
                let v2 = if rd + 1 == 15 { pc.wrapping_add(12) } else { self.r[rd + 1] };
                bus.write32(addr.wrapping_add(4) & !3, v2);
                if (!p || w) && rn != 15 { self.r[rn] = moved; }
            }
            self.extra += 1;
            return;
        }
        if l {
            let v = match sh {
                1 => {
                    if self.v5 { bus.read16(addr & !1) as u32 } else { (bus.read16(addr & !1) as u32).rotate_right((addr & 1) * 8) }
                }
                2 => bus.read8(addr) as i8 as i32 as u32,
                _ => {
                    if addr & 1 != 0 && !self.v5 { bus.read8(addr) as i8 as i32 as u32 } else { bus.read16(addr & !1) as i16 as i32 as u32 }
                }
            };
            if (!p || w) && rn != 15 { self.r[rn] = moved; }
            if rd == 15 { self.load_pc(v); } else { self.r[rd] = v; }
            self.extra += 1;
        } else {
            let v = if rd == 15 { pc.wrapping_add(12) } else { self.r[rd] };
            bus.write16(addr & !1, v as u16);
            if (!p || w) && rn != 15 { self.r[rn] = moved; }
        }
    }

    fn arm_block<B: Bus>(&mut self, bus: &mut B, op: u32, pc: u32) {
        let (p, u, s, w, l) = (op & (1 << 24) != 0, op & (1 << 23) != 0, op & (1 << 22) != 0, op & (1 << 21) != 0, op & (1 << 20) != 0);
        let rn = ((op >> 16) & 15) as usize;
        let mut list = op & 0xFFFF;
        let base = self.r[rn];
        let count = if list == 0 { list = 0x8000; 16 } else { list.count_ones() };
        let start = match (p, u) {
            (false, true) => base,
            (true, true) => base.wrapping_add(4),
            (false, false) => base.wrapping_sub(count * 4).wrapping_add(4),
            (true, false) => base.wrapping_sub(count * 4),
        };
        let new_base = if u { base.wrapping_add(count * 4) } else { base.wrapping_sub(count * 4) };
        let user = s && !(l && list & 0x8000 != 0);
        let old_mode = self.cpsr & 0x1F;
        if user { self.switch_mode(0x1F); }
        let mut addr = start;
        let first = list.trailing_zeros() as usize;
        let mut loaded_pc = None;
        for i in 0..16 {
            if list & (1 << i) == 0 { continue; }
            if l {
                let v = bus.read32(addr & !3);
                if i == 15 { loaded_pc = Some(v); } else { self.r[i] = v; }
            } else {
                let v = if i == 15 { pc.wrapping_add(12) } else if i == rn && i != first && w { new_base } else { self.r[i] };
                bus.write32(addr & !3, v);
            }
            addr = addr.wrapping_add(4);
        }
        if user { self.switch_mode(old_mode); }
        // writeback: on ARMv5 a loaded base wins unless it is the only / not last register
        let base_in_list = list & (1 << rn) != 0;
        if w {
            if !(l && base_in_list) {
                self.r[rn] = new_base;
            } else if self.v5 && l && (list & !((2u32 << rn) - 1)) != 0 {
                // ARMv5: base is not the last register in the list -> writeback happens
                self.r[rn] = new_base;
            }
        }
        if let Some(v) = loaded_pc {
            if s {
                let sp = self.spsr();
                self.set_cpsr(sp);
                self.set_pc(v);
                self.extra += 2;
            } else {
                self.load_pc(v);
            }
        }
        self.extra += count;
    }

    // ------------------------------------------------------------------ Thumb
    fn exec_thumb<B: Bus>(&mut self, bus: &mut B, op: u32, pc: u32) {
        match op >> 11 {
            0..=2 => {
                let (rs, rd) = (((op >> 3) & 7) as usize, (op & 7) as usize);
                let (v, c) = self.shift_imm(op >> 11, self.r[rs], (op >> 6) & 31);
                self.r[rd] = v;
                self.nz(v);
                self.setf(FC, c);
            }
            3 => {
                let (rs, rd) = (((op >> 3) & 7) as usize, (op & 7) as usize);
                let n = (op >> 6) & 7;
                let b = if op & (1 << 10) != 0 { n } else { self.r[n as usize] };
                let a = self.r[rs];
                self.r[rd] = if op & (1 << 9) != 0 { self.sub(a, b, true, true) } else { self.add(a, b, false, true) };
            }
            4..=7 => {
                let rd = ((op >> 8) & 7) as usize;
                let imm = op & 0xFF;
                let a = self.r[rd];
                match (op >> 11) & 3 {
                    0 => { self.r[rd] = imm; self.nz(imm); }
                    1 => { self.sub(a, imm, true, true); }
                    2 => self.r[rd] = self.add(a, imm, false, true),
                    _ => self.r[rd] = self.sub(a, imm, true, true),
                }
            }
            8 => {
                if op & 0x400 == 0 {
                    self.thumb_alu(op);
                } else {
                    let opc = (op >> 8) & 3;
                    let rd = ((op & 7) | ((op >> 4) & 8)) as usize;
                    let rs = ((op >> 3) & 15) as usize;
                    let sv = if rs == 15 { pc.wrapping_add(4) } else { self.r[rs] };
                    let dv = if rd == 15 { pc.wrapping_add(4) } else { self.r[rd] };
                    match opc {
                        0 => { let v = dv.wrapping_add(sv); if rd == 15 { self.r[15] = v & !1; } else { self.r[rd] = v; } }
                        1 => { self.sub(dv, sv, true, true); }
                        2 => { if rd == 15 { self.r[15] = sv & !1; } else { self.r[rd] = sv; } }
                        _ => {
                            if op & 0x80 != 0 && self.v5 {
                                self.r[14] = pc.wrapping_add(2) | 1; // BLX <reg>
                            }
                            self.bx(sv);
                            self.extra += 2;
                        }
                    }
                }
            }
            9 => {
                let rd = ((op >> 8) & 7) as usize;
                let addr = (pc.wrapping_add(4) & !3).wrapping_add((op & 0xFF) * 4);
                self.r[rd] = bus.read32(addr);
                self.extra += 1;
            }
            10 | 11 => {
                let (ro, rb, rd) = (((op >> 6) & 7) as usize, ((op >> 3) & 7) as usize, (op & 7) as usize);
                let a = self.r[rb].wrapping_add(self.r[ro]);
                match (op >> 9) & 7 {
                    0 => bus.write32(a & !3, self.r[rd]),
                    1 => bus.write16(a & !1, self.r[rd] as u16),
                    2 => bus.write8(a, self.r[rd] as u8),
                    3 => self.r[rd] = bus.read8(a) as i8 as i32 as u32,
                    4 => self.r[rd] = self.rd32(bus, a),
                    5 => self.r[rd] = if self.v5 { bus.read16(a & !1) as u32 } else { (bus.read16(a & !1) as u32).rotate_right((a & 1) * 8) },
                    6 => self.r[rd] = bus.read8(a) as u32,
                    _ => {
                        self.r[rd] = if a & 1 != 0 && !self.v5 { bus.read8(a) as i8 as i32 as u32 } else { bus.read16(a & !1) as i16 as i32 as u32 }
                    }
                }
                self.extra += 1;
            }
            12..=15 => {
                let (off, rb, rd) = ((op >> 6) & 31, ((op >> 3) & 7) as usize, (op & 7) as usize);
                match (op >> 11) & 3 {
                    0 => { let a = self.r[rb].wrapping_add(off * 4); bus.write32(a & !3, self.r[rd]); }
                    1 => { let a = self.r[rb].wrapping_add(off * 4); self.r[rd] = self.rd32(bus, a); }
                    2 => { let a = self.r[rb].wrapping_add(off); bus.write8(a, self.r[rd] as u8); }
                    _ => { let a = self.r[rb].wrapping_add(off); self.r[rd] = bus.read8(a) as u32; }
                }
                self.extra += 1;
            }
            16 | 17 => {
                let (off, rb, rd) = ((op >> 6) & 31, ((op >> 3) & 7) as usize, (op & 7) as usize);
                let a = self.r[rb].wrapping_add(off * 2);
                if op & 0x800 != 0 {
                    self.r[rd] = if self.v5 { bus.read16(a & !1) as u32 } else { (bus.read16(a & !1) as u32).rotate_right((a & 1) * 8) };
                } else {
                    bus.write16(a & !1, self.r[rd] as u16);
                }
                self.extra += 1;
            }
            18 | 19 => {
                let rd = ((op >> 8) & 7) as usize;
                let a = self.r[13].wrapping_add((op & 0xFF) * 4);
                if op & 0x800 != 0 {
                    self.r[rd] = self.rd32(bus, a);
                } else {
                    bus.write32(a & !3, self.r[rd]);
                }
                self.extra += 1;
            }
            20 | 21 => {
                let rd = ((op >> 8) & 7) as usize;
                let base = if op & 0x800 != 0 { self.r[13] } else { pc.wrapping_add(4) & !3 };
                self.r[rd] = base.wrapping_add((op & 0xFF) * 4);
            }
            22 | 23 => {
                if op & 0x0F00 == 0 {
                    let imm = (op & 0x7F) * 4;
                    self.r[13] = if op & 0x80 != 0 { self.r[13].wrapping_sub(imm) } else { self.r[13].wrapping_add(imm) };
                } else if op & 0x0600 == 0x0400 {
                    let list = op & 0xFF;
                    let extra = op & 0x100 != 0;
                    if op & 0x800 == 0 {
                        let n = list.count_ones() + extra as u32;
                        let mut a = self.r[13].wrapping_sub(n * 4);
                        self.r[13] = a;
                        for i in 0..8 {
                            if list & (1 << i) != 0 { bus.write32(a & !3, self.r[i]); a = a.wrapping_add(4); }
                        }
                        if extra { bus.write32(a & !3, self.r[14]); }
                    } else {
                        let mut a = self.r[13];
                        for i in 0..8 {
                            if list & (1 << i) != 0 { self.r[i] = bus.read32(a & !3); a = a.wrapping_add(4); }
                        }
                        let mut pcv = None;
                        if extra { pcv = Some(bus.read32(a & !3)); a = a.wrapping_add(4); }
                        self.r[13] = a;
                        if let Some(v) = pcv {
                            if self.v5 { self.bx(v); } else { self.r[15] = v & !1; }
                            self.extra += 2;
                        }
                    }
                    self.extra += list.count_ones();
                }
            }
            24 | 25 => {
                let rb = ((op >> 8) & 7) as usize;
                let list = op & 0xFF;
                let mut a = self.r[rb];
                if list == 0 {
                    if op & 0x800 != 0 { self.r[15] = bus.read32(a & !3) & !1; } else { bus.write32(a & !3, pc.wrapping_add(6)); }
                    self.r[rb] = a.wrapping_add(0x40);
                    return;
                }
                if op & 0x800 != 0 {
                    for i in 0..8 {
                        if list & (1 << i) != 0 { self.r[i] = bus.read32(a & !3); a = a.wrapping_add(4); }
                    }
                    // ARMv4: no writeback when base is in the list; ARMv5: writeback unless base is the last/only one
                    if list & (1 << rb) == 0 || (self.v5 && (list & !((2u32 << rb) - 1)) != 0) { self.r[rb] = a; }
                } else {
                    let first = list.trailing_zeros() as usize;
                    let end = a.wrapping_add(list.count_ones() * 4);
                    for i in 0..8 {
                        if list & (1 << i) != 0 {
                            let v = if i == rb && i != first { end } else { self.r[i] };
                            bus.write32(a & !3, v);
                            a = a.wrapping_add(4);
                        }
                    }
                    self.r[rb] = a;
                }
                self.extra += list.count_ones();
            }
            26 | 27 => {
                let c = (op >> 8) & 15;
                if c == 15 {
                    bus.swi(self, op & 0xFF, pc);
                    self.extra += 10;
                } else if c != 14 && self.cond(c) {
                    let off = ((op & 0xFF) as i8 as i32) << 1;
                    self.r[15] = pc.wrapping_add(4).wrapping_add(off as u32);
                    self.extra += 2;
                }
            }
            28 => {
                let off = (((op & 0x7FF) << 21) as i32) >> 20;
                self.r[15] = pc.wrapping_add(4).wrapping_add(off as u32);
                self.extra += 2;
            }
            29 => {
                // ARMv5 BLX suffix: branch to ARM code
                if self.v5 {
                    let next = pc.wrapping_add(2);
                    self.r[15] = self.r[14].wrapping_add((op & 0x7FF) << 1) & !3;
                    self.r[14] = next | 1;
                    self.cpsr &= !T;
                    self.extra += 2;
                }
            }
            30 => {
                let off = (((op & 0x7FF) << 21) as i32) >> 9;
                self.r[14] = pc.wrapping_add(4).wrapping_add(off as u32);
            }
            _ => {
                let next = pc.wrapping_add(2);
                self.r[15] = self.r[14].wrapping_add((op & 0x7FF) << 1) & !1;
                self.r[14] = next | 1;
                self.extra += 2;
            }
        }
    }

    fn thumb_alu(&mut self, op: u32) {
        let rs = ((op >> 3) & 7) as usize;
        let rd = (op & 7) as usize;
        let (a, b) = (self.r[rd], self.r[rs]);
        let c = self.flag(FC);
        match (op >> 6) & 15 {
            0 => { let v = a & b; self.r[rd] = v; self.nz(v); }
            1 => { let v = a ^ b; self.r[rd] = v; self.nz(v); }
            k @ (2 | 3 | 4 | 7) => {
                let kind = match k { 2 => 0, 3 => 1, 4 => 2, _ => 3 };
                let (v, cf) = self.shift_reg(kind, a, b & 0xFF);
                self.r[rd] = v;
                self.nz(v);
                self.setf(FC, cf);
                self.extra += 1;
            }
            5 => self.r[rd] = self.add(a, b, c, true),
            6 => self.r[rd] = self.sub(a, b, c, true),
            8 => self.nz(a & b),
            9 => self.r[rd] = self.sub(0, b, true, true),
            10 => { self.sub(a, b, true, true); }
            11 => { self.add(a, b, false, true); }
            12 => { let v = a | b; self.r[rd] = v; self.nz(v); }
            13 => { let v = a.wrapping_mul(b); self.r[rd] = v; self.nz(v); self.extra += 2; }
            14 => { let v = a & !b; self.r[rd] = v; self.nz(v); }
            _ => { let v = !b; self.r[rd] = v; self.nz(v); }
        }
    }
}
