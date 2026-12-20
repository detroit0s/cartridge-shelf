//! ARM7TDMI interpreter (ARM + Thumb). `r[15]` always holds the address of the next
//! instruction to execute; reads of PC as an operand add the pipeline offset.
use crate::prelude::*;

use super::Gba;

const FN: u32 = 1 << 31;
const FZ: u32 = 1 << 30;
const FC: u32 = 1 << 29;
const FV: u32 = 1 << 28;
const T: u32 = 1 << 5;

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

impl Gba {
    // ------------------------------------------------------------------ modes & flags
    pub(super) fn switch_mode(&mut self, new: u32) {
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
    fn set_cpsr(&mut self, v: u32) {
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

    pub(super) fn irq(&mut self) {
        let ret = self.r[15].wrapping_add(4);
        let old = self.cpsr;
        self.switch_mode(0x12);
        self.bank_spsr[2] = old;
        self.r[14] = ret;
        self.cpsr = (self.cpsr & !T) | 0x80;
        self.r[15] = 0x18;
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

    fn bx(&mut self, t: u32) {
        if t & 1 != 0 {
            self.cpsr |= T;
            self.r[15] = t & !1;
        } else {
            self.cpsr &= !T;
            self.r[15] = t & !3;
        }
    }
    fn set_pc(&mut self, v: u32) {
        self.r[15] = if self.cpsr & T != 0 { v & !1 } else { v & !3 };
    }

    // ------------------------------------------------------------------ step
    pub(super) fn cpu_step(&mut self) -> u32 {
        self.wait = 0;
        let pc = self.r[15];
        if self.tracing {
            if self.ring.len() == 48 { self.ring.pop_front(); }
            let thumb = self.cpsr & T != 0;
            let op = if thumb { self.fetch16(pc) as u32 } else { self.fetch32(pc) };
            let looping = self.ring.iter().rev().skip(1).take(40).any(|e| e.0 == pc);
            self.ring.push_back((pc, op, thumb, self.r));
            if !looping && self.printed < 3000 {
                self.printed += 1;
                #[cfg(feature = "std")]
                eprintln!("{pc:08X} {} {op:08X} r0={:08X} r1={:08X} r2={:08X} r3={:08X} cpsr={:08X}", if thumb { "T" } else { "A" }, self.r[0], self.r[1], self.r[2], self.r[3], self.cpsr);
            }
            let region = pc >> 24;
            let trap = crate::env_flag("EMU_TRAP");
            if (!trap && (!matches!(region, 0 | 2 | 3 | 8 | 9) || (region == 0 && pc >= 0x4000) || (!thumb && op == 0))) || (trap && (pc >> 8) == 0x02FFFF) {
                if self.crash.is_empty() {
                    for (p, o, t, regs) in &self.ring {
                        self.crash += &format!("{p:08X} {} {o:08X}  r0-3 {:08X} {:08X} {:08X} {:08X} sp {:08X} lr {:08X}\n",
                            if *t { "T" } else { "A" }, regs[0], regs[1], regs[2], regs[3], regs[13], regs[14]);
                    }
                }
            }
        }
        if self.cpsr & T != 0 {
            let op = self.fetch16(pc);
            self.r[15] = pc.wrapping_add(2);
            self.exec_thumb(op as u32, pc);
            self.code_cost(pc, true) + self.wait
        } else {
            let op = self.fetch32(pc);
            self.r[15] = pc.wrapping_add(4);
            self.exec_arm(op, pc);
            self.code_cost(pc, false) + self.wait
        }
    }

    // ------------------------------------------------------------------ ARM
    fn exec_arm(&mut self, op: u32, pc: u32) {
        if !self.cond(op >> 28) {
            return;
        }
        let rget = |g: &Gba, n: u32| -> u32 { if n == 15 { pc.wrapping_add(8) } else { g.r[n as usize] } };

        if op & 0x0FFF_FFF0 == 0x012F_FF10 {
            let t = rget(self, op & 15);
            self.bx(t);
            return;
        }
        if op & 0x0FB0_0FF0 == 0x0100_0090 {
            // SWP / SWPB
            let (rn, rd, rm) = ((op >> 16) & 15, (op >> 12) & 15, op & 15);
            let addr = self.r[rn as usize];
            let src = self.r[rm as usize];
            if op & (1 << 22) != 0 {
                let t = self.read8(addr) as u32;
                self.write8(addr, src as u8);
                self.r[rd as usize] = t;
            } else {
                let t = self.read32(addr).rotate_right((addr & 3) * 8);
                self.write32(addr, src);
                self.r[rd as usize] = t;
            }
            return;
        }
        if op & 0x0FC0_00F0 == 0x0000_0090 {
            // MUL / MLA
            let (rd, rn, rs, rm) = ((op >> 16) & 15, (op >> 12) & 15, (op >> 8) & 15, op & 15);
            let mut v = self.r[rm as usize].wrapping_mul(self.r[rs as usize]);
            if op & (1 << 21) != 0 { v = v.wrapping_add(self.r[rn as usize]); }
            self.r[rd as usize] = v;
            if op & (1 << 20) != 0 { self.nz(v); }
            self.wait += 2;
            return;
        }
        if op & 0x0F80_00F0 == 0x0080_0090 {
            // UMULL / UMLAL / SMULL / SMLAL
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
            self.wait += 3;
            return;
        }
        if op & 0x0E00_0090 == 0x0000_0090 && op & 0x60 != 0 {
            self.arm_halfword(op, pc);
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
                self.arm_single(op, pc);
            }
            4 => self.arm_block(op, pc),
            5 => {
                let off = (((op & 0xFF_FFFF) << 8) as i32 >> 6) as u32;
                if op & (1 << 24) != 0 {
                    self.r[14] = pc.wrapping_add(4);
                }
                self.r[15] = pc.wrapping_add(8).wrapping_add(off);
                self.wait += 2;
            }
            7 => {
                if op & (1 << 24) != 0 {
                    self.swi((op >> 16) & 0xFF, pc);
                }
            }
            _ => {}
        }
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
                self.wait += 1;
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
            self.wait += 2;
        } else {
            self.r[rd as usize] = res;
        }
    }

    fn arm_single(&mut self, op: u32, pc: u32) {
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
            let v = if b { self.read8(addr) as u32 } else { self.read32(addr).rotate_right((addr & 3) * 8) };
            if (!p || w) && rn != 15 { self.r[rn] = moved; }
            if rd == 15 { self.set_pc(v); self.wait += 2; } else { self.r[rd] = v; }
            self.wait += 1;
        } else {
            let v = if rd == 15 { pc.wrapping_add(12) } else { self.r[rd] };
            if b { self.write8(addr, v as u8); } else { self.write32(addr, v); }
            if (!p || w) && rn != 15 { self.r[rn] = moved; }
        }
    }

    fn arm_halfword(&mut self, op: u32, pc: u32) {
        let (p, u, imm, w, l) = (op & (1 << 24) != 0, op & (1 << 23) != 0, op & (1 << 22) != 0, op & (1 << 21) != 0, op & (1 << 20) != 0);
        let rn = ((op >> 16) & 15) as usize;
        let rd = ((op >> 12) & 15) as usize;
        let sh = (op >> 5) & 3;
        let off = if imm { ((op >> 4) & 0xF0) | (op & 0xF) } else { self.r[(op & 15) as usize] };
        let base = if rn == 15 { pc.wrapping_add(8) } else { self.r[rn] };
        let moved = if u { base.wrapping_add(off) } else { base.wrapping_sub(off) };
        let addr = if p { moved } else { base };
        if l {
            let v = match sh {
                1 => (self.read16(addr) as u32).rotate_right((addr & 1) * 8),
                2 => self.read8(addr) as i8 as i32 as u32,
                _ => {
                    if addr & 1 != 0 { self.read8(addr) as i8 as i32 as u32 } else { self.read16(addr) as i16 as i32 as u32 }
                }
            };
            if (!p || w) && rn != 15 { self.r[rn] = moved; }
            if rd == 15 { self.set_pc(v); } else { self.r[rd] = v; }
            self.wait += 1;
        } else {
            let v = if rd == 15 { pc.wrapping_add(12) } else { self.r[rd] };
            self.write16(addr, v as u16);
            if (!p || w) && rn != 15 { self.r[rn] = moved; }
        }
    }

    fn arm_block(&mut self, op: u32, pc: u32) {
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
        let mut loaded_pc = false;
        for i in 0..16 {
            if list & (1 << i) == 0 { continue; }
            if l {
                let v = self.read32(addr);
                if i == 15 { self.r[15] = v; loaded_pc = true; } else { self.r[i] = v; }
            } else {
                let v = if i == 15 { pc.wrapping_add(12) } else if i == rn && i != first && w { new_base } else { self.r[i] };
                self.write32(addr, v);
            }
            addr = addr.wrapping_add(4);
        }
        if user { self.switch_mode(old_mode); }
        if w && !(l && list & (1 << rn) != 0) {
            self.r[rn] = new_base;
        }
        if loaded_pc {
            if s {
                let sp = self.spsr();
                self.set_cpsr(sp);
            }
            let v = self.r[15];
            self.set_pc(v);
            self.wait += 2;
        }
        if l { self.wait += 1; }
    }

    // ------------------------------------------------------------------ Thumb
    fn exec_thumb(&mut self, op: u32, pc: u32) {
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
                        _ => self.bx(sv),
                    }
                }
            }
            9 => {
                let rd = ((op >> 8) & 7) as usize;
                let addr = (pc.wrapping_add(4) & !3).wrapping_add((op & 0xFF) * 4);
                self.r[rd] = self.read32(addr);
            }
            10 | 11 => {
                let (ro, rb, rd) = (((op >> 6) & 7) as usize, ((op >> 3) & 7) as usize, (op & 7) as usize);
                let a = self.r[rb].wrapping_add(self.r[ro]);
                match (op >> 9) & 7 {
                    0 => self.write32(a, self.r[rd]),
                    1 => self.write16(a, self.r[rd] as u16),
                    2 => self.write8(a, self.r[rd] as u8),
                    3 => self.r[rd] = self.read8(a) as i8 as i32 as u32,
                    4 => self.r[rd] = self.read32(a).rotate_right((a & 3) * 8),
                    5 => self.r[rd] = (self.read16(a) as u32).rotate_right((a & 1) * 8),
                    6 => self.r[rd] = self.read8(a) as u32,
                    _ => {
                        self.r[rd] = if a & 1 != 0 { self.read8(a) as i8 as i32 as u32 } else { self.read16(a) as i16 as i32 as u32 }
                    }
                }
            }
            12..=15 => {
                let (off, rb, rd) = ((op >> 6) & 31, ((op >> 3) & 7) as usize, (op & 7) as usize);
                match (op >> 11) & 3 {
                    0 => { let a = self.r[rb].wrapping_add(off * 4); self.write32(a, self.r[rd]); }
                    1 => { let a = self.r[rb].wrapping_add(off * 4); self.r[rd] = self.read32(a).rotate_right((a & 3) * 8); }
                    2 => { let a = self.r[rb].wrapping_add(off); self.write8(a, self.r[rd] as u8); }
                    _ => { let a = self.r[rb].wrapping_add(off); self.r[rd] = self.read8(a) as u32; }
                }
            }
            16 | 17 => {
                let (off, rb, rd) = ((op >> 6) & 31, ((op >> 3) & 7) as usize, (op & 7) as usize);
                let a = self.r[rb].wrapping_add(off * 2);
                if op & 0x800 != 0 {
                    self.r[rd] = (self.read16(a) as u32).rotate_right((a & 1) * 8);
                } else {
                    self.write16(a, self.r[rd] as u16);
                }
            }
            18 | 19 => {
                let rd = ((op >> 8) & 7) as usize;
                let a = self.r[13].wrapping_add((op & 0xFF) * 4);
                if op & 0x800 != 0 {
                    self.r[rd] = self.read32(a).rotate_right((a & 3) * 8);
                } else {
                    self.write32(a, self.r[rd]);
                }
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
                            if list & (1 << i) != 0 { self.write32(a, self.r[i]); a = a.wrapping_add(4); }
                        }
                        if extra { self.write32(a, self.r[14]); }
                    } else {
                        let mut a = self.r[13];
                        for i in 0..8 {
                            if list & (1 << i) != 0 { self.r[i] = self.read32(a); a = a.wrapping_add(4); }
                        }
                        if extra { self.r[15] = self.read32(a) & !1; a = a.wrapping_add(4); }
                        self.r[13] = a;
                    }
                }
            }
            24 | 25 => {
                let rb = ((op >> 8) & 7) as usize;
                let list = op & 0xFF;
                let mut a = self.r[rb];
                if list == 0 {
                    if op & 0x800 != 0 { self.r[15] = self.read32(a) & !1; } else { self.write32(a, pc.wrapping_add(6)); }
                    self.r[rb] = a.wrapping_add(0x40);
                    return;
                }
                if op & 0x800 != 0 {
                    for i in 0..8 {
                        if list & (1 << i) != 0 { self.r[i] = self.read32(a); a = a.wrapping_add(4); }
                    }
                    if list & (1 << rb) == 0 { self.r[rb] = a; }
                } else {
                    let first = list.trailing_zeros() as usize;
                    let end = a.wrapping_add(list.count_ones() * 4);
                    for i in 0..8 {
                        if list & (1 << i) != 0 {
                            let v = if i == rb && i != first { end } else { self.r[i] };
                            self.write32(a, v);
                            a = a.wrapping_add(4);
                        }
                    }
                    self.r[rb] = a;
                }
            }
            26 | 27 => {
                let c = (op >> 8) & 15;
                if c == 15 {
                    self.swi(op & 0xFF, pc);
                } else if c != 14 && self.cond(c) {
                    let off = ((op & 0xFF) as i8 as i32) << 1;
                    self.r[15] = pc.wrapping_add(4).wrapping_add(off as u32);
                    self.wait += 2;
                }
            }
            28 => {
                let off = (((op & 0x7FF) << 21) as i32) >> 20;
                self.r[15] = pc.wrapping_add(4).wrapping_add(off as u32);
                self.wait += 2;
            }
            29 => {}
            30 => {
                let off = (((op & 0x7FF) << 21) as i32) >> 9;
                self.r[14] = pc.wrapping_add(4).wrapping_add(off as u32);
            }
            _ => {
                let next = pc.wrapping_add(2);
                self.r[15] = self.r[14].wrapping_add((op & 0x7FF) << 1) & !1;
                self.r[14] = next | 1;
                self.wait += 2;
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
                self.wait += 1;
            }
            5 => self.r[rd] = self.add(a, b, c, true),
            6 => self.r[rd] = self.sub(a, b, c, true),
            8 => self.nz(a & b),
            9 => self.r[rd] = self.sub(0, b, true, true),
            10 => { self.sub(a, b, true, true); }
            11 => { self.add(a, b, false, true); }
            12 => { let v = a | b; self.r[rd] = v; self.nz(v); }
            13 => { let v = a.wrapping_mul(b); self.r[rd] = v; self.nz(v); self.wait += 2; }
            14 => { let v = a & !b; self.r[rd] = v; self.nz(v); }
            _ => { let v = !b; self.r[rd] = v; self.nz(v); }
        }
    }
}
