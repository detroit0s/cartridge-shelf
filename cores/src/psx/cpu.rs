//! The R3000A of the PlayStation: the MIPS I instruction set with the branch delay slot and the
//! load delay slot, the multiplier and divider with their results in HI and LO, COP0 with the
//! status, cause, EPC and bad-address registers and the exceptions (interrupts, syscall, break,
//! address errors, overflow, reserved instructions, coprocessor unusable), cache isolation, and the
//! GTE as coprocessor 2.

use super::gte::Gte;

pub trait Bus {
    fn read8(&mut self, a: u32) -> u32;
    fn read16(&mut self, a: u32) -> u32;
    fn read32(&mut self, a: u32) -> u32;
    fn write8(&mut self, a: u32, v: u32);
    fn write16(&mut self, a: u32, v: u32);
    fn write32(&mut self, a: u32, v: u32);
}

pub const EXC_INT: u32 = 0;
pub const EXC_ADEL: u32 = 4;
pub const EXC_ADES: u32 = 5;
pub const EXC_SYSCALL: u32 = 8;
pub const EXC_BREAK: u32 = 9;
pub const EXC_RI: u32 = 10;
pub const EXC_CPU: u32 = 11;
pub const EXC_OVF: u32 = 12;

crate::snap_struct!(Cpu { regs, pc, next_pc, current_pc, hi, lo, sr, cause, epc, bad_vaddr, load_reg, load_val, in_delay, branch_taken, gte, cycles });
#[derive(Clone, Default)]
pub struct Cpu {
    pub regs: [u32; 32],
    pub pc: u32,
    pub next_pc: u32,
    pub current_pc: u32,
    pub hi: u32, pub lo: u32,
    pub sr: u32, pub cause: u32, pub epc: u32, pub bad_vaddr: u32,
    load_reg: u8, load_val: u32,
    in_delay: bool, branch_taken: bool,
    pub gte: Gte,
    /// Cycles since the start (33.8688 MHz).
    pub cycles: u64,
}

impl Cpu {
    pub fn new() -> Cpu { let mut c = Cpu::default(); c.reset(); c }
    pub fn reset(&mut self) {
        self.regs = [0; 32]; self.pc = 0xBFC00000; self.next_pc = self.pc.wrapping_add(4); self.current_pc = self.pc;
        self.hi = 0; self.lo = 0; self.sr = 0x10900000; self.cause = 0; self.epc = 0; self.bad_vaddr = 0;
        self.load_reg = 0; self.load_val = 0; self.in_delay = false; self.branch_taken = false;
    }
    /// Starts at `pc` with the given stack and global pointers (a program loaded without the BIOS).
    pub fn start(&mut self, pc: u32, gp: u32, sp: u32) {
        self.pc = pc; self.next_pc = pc.wrapping_add(4); self.current_pc = pc; self.regs[28] = gp; self.regs[29] = sp; self.regs[30] = sp;
    }
    pub fn isolated(&self) -> bool { self.sr & 0x10000 != 0 }
    #[inline] fn set(&mut self, r: usize, v: u32) { if r != 0 { self.regs[r] = v; } }

    /// Raises an exception; the handler runs next.
    pub fn exception(&mut self, code: u32) {
        let handler = if self.sr & (1 << 22) != 0 { 0xBFC00180 } else { 0x80000080 };
        // the mode / interrupt-enable stack shifts up
        let mode = self.sr & 0x3F;
        self.sr = (self.sr & !0x3F) | ((mode << 2) & 0x3F);
        self.cause = (self.cause & !0x7C) | (code << 2);
        if self.in_delay {
            self.epc = self.current_pc.wrapping_sub(4);
            self.cause |= 1 << 31;
            if self.branch_taken { self.cause |= 1 << 30; }
        } else {
            self.epc = self.current_pc;
            self.cause &= !(1 << 31);
        }
        self.pc = handler; self.next_pc = handler.wrapping_add(4);
    }
    /// The interrupt line from I_STAT & I_MASK into cause bit 10.
    pub fn set_irq(&mut self, on: bool) { if on { self.cause |= 1 << 10; } else { self.cause &= !(1 << 10); } }
    fn irq_pending(&self) -> bool { self.sr & 1 != 0 && (self.sr & self.cause & 0xFF00) != 0 }

    /// One instruction; returns its cycles.
    pub fn step<B: Bus>(&mut self, bus: &mut B) -> u32 {
        self.current_pc = self.pc;
        if self.pc & 3 != 0 { self.bad_vaddr = self.pc; self.exception(EXC_ADEL); return 1; }
        if self.irq_pending() { self.exception(EXC_INT); return 1; }
        let instr = bus.read32(self.pc);
        self.pc = self.next_pc;
        self.next_pc = self.next_pc.wrapping_add(4);
        let was_delay = self.in_delay;
        self.in_delay = false; self.branch_taken = false;
        // the load delay: the value from the previous instruction lands now, after this one's reads
        let (lreg, lval) = (self.load_reg as usize, self.load_val);
        self.load_reg = 0;
        let mut cycles = 1;
        let op = instr >> 26; let rs = ((instr >> 21) & 31) as usize; let rt = ((instr >> 16) & 31) as usize; let rd = ((instr >> 11) & 31) as usize;
        let sa = (instr >> 6) & 31; let imm = instr & 0xFFFF; let simm = imm as i16 as i32 as u32;
        let (vs, vt) = (self.regs[rs], self.regs[rt]);
        // pending load value becomes visible to later instructions (written before this one's own write)
        if lreg != 0 { self.regs[lreg] = lval; }
        let _ = was_delay;
        let mut branch = |cpu: &mut Cpu, taken: bool, target: u32| { cpu.in_delay = true; cpu.branch_taken = taken; if taken { cpu.next_pc = target; } };
        match op {
            0x00 => match instr & 0x3F {
                0x00 => self.set(rd, vt << sa),
                0x02 => self.set(rd, vt >> sa),
                0x03 => self.set(rd, ((vt as i32) >> sa) as u32),
                0x04 => self.set(rd, vt << (vs & 31)),
                0x06 => self.set(rd, vt >> (vs & 31)),
                0x07 => self.set(rd, ((vt as i32) >> (vs & 31)) as u32),
                0x08 => branch(self, true, vs),
                0x09 => { let ret = self.next_pc; branch(self, true, vs); self.set(rd, ret); }
                0x0C => { self.exception(EXC_SYSCALL); return 1; }
                0x0D => { self.exception(EXC_BREAK); return 1; }
                0x10 => self.set(rd, self.hi),
                0x11 => self.hi = vs,
                0x12 => self.set(rd, self.lo),
                0x13 => self.lo = vs,
                0x18 => { let r = (vs as i32 as i64) * (vt as i32 as i64); self.hi = (r >> 32) as u32; self.lo = r as u32; cycles += 5; }
                0x19 => { let r = (vs as u64) * (vt as u64); self.hi = (r >> 32) as u32; self.lo = r as u32; cycles += 5; }
                0x1A => {
                    let (n, d) = (vs as i32, vt as i32);
                    if d == 0 { self.hi = n as u32; self.lo = if n >= 0 { 0xFFFFFFFF } else { 1 }; }
                    else if n == i32::MIN && d == -1 { self.hi = 0; self.lo = 0x80000000; }
                    else { self.hi = (n % d) as u32; self.lo = (n / d) as u32; }
                    cycles += 20;
                }
                0x1B => { if vt == 0 { self.hi = vs; self.lo = 0xFFFFFFFF; } else { self.hi = vs % vt; self.lo = vs / vt; } cycles += 20; }
                0x20 => { match (vs as i32).checked_add(vt as i32) { Some(r) => self.set(rd, r as u32), None => { self.exception(EXC_OVF); return 1; } } }
                0x21 => self.set(rd, vs.wrapping_add(vt)),
                0x22 => { match (vs as i32).checked_sub(vt as i32) { Some(r) => self.set(rd, r as u32), None => { self.exception(EXC_OVF); return 1; } } }
                0x23 => self.set(rd, vs.wrapping_sub(vt)),
                0x24 => self.set(rd, vs & vt),
                0x25 => self.set(rd, vs | vt),
                0x26 => self.set(rd, vs ^ vt),
                0x27 => self.set(rd, !(vs | vt)),
                0x2A => self.set(rd, ((vs as i32) < (vt as i32)) as u32),
                0x2B => self.set(rd, (vs < vt) as u32),
                _ => { self.exception(EXC_RI); return 1; }
            },
            0x01 => {
                let target = self.pc.wrapping_add(simm << 2);
                let cond = if rt & 1 != 0 { (vs as i32) >= 0 } else { (vs as i32) < 0 };
                if rt & 0x1E == 0x10 { self.set(31, self.next_pc); }
                branch(self, cond, target);
            }
            0x02 => { let t = (self.pc & 0xF0000000) | ((instr & 0x3FFFFFF) << 2); branch(self, true, t); }
            0x03 => { let t = (self.pc & 0xF0000000) | ((instr & 0x3FFFFFF) << 2); let ret = self.next_pc; branch(self, true, t); self.set(31, ret); }
            0x04 => { let t = self.pc.wrapping_add(simm << 2); branch(self, vs == vt, t); }
            0x05 => { let t = self.pc.wrapping_add(simm << 2); branch(self, vs != vt, t); }
            0x06 => { let t = self.pc.wrapping_add(simm << 2); branch(self, (vs as i32) <= 0, t); }
            0x07 => { let t = self.pc.wrapping_add(simm << 2); branch(self, (vs as i32) > 0, t); }
            0x08 => { match (vs as i32).checked_add(simm as i32) { Some(r) => self.set(rt, r as u32), None => { self.exception(EXC_OVF); return 1; } } }
            0x09 => self.set(rt, vs.wrapping_add(simm)),
            0x0A => self.set(rt, ((vs as i32) < (simm as i32)) as u32),
            0x0B => self.set(rt, (vs < simm) as u32),
            0x0C => self.set(rt, vs & imm),
            0x0D => self.set(rt, vs | imm),
            0x0E => self.set(rt, vs ^ imm),
            0x0F => self.set(rt, imm << 16),
            0x10 => match rs {
                0x00 => { let v = match rd { 12 => self.sr, 13 => self.cause, 14 => self.epc, 8 => self.bad_vaddr, 15 => 0x00000002, _ => 0 }; self.load_reg = rt as u8; self.load_val = v; }
                0x04 => match rd { 12 => self.sr = vt, 13 => self.cause = (self.cause & !0x300) | (vt & 0x300), _ => {} },
                0x10 => { let mode = self.sr & 0x3F; self.sr = (self.sr & !0xF) | (mode >> 2); }
                _ => { self.exception(EXC_RI); return 1; }
            },
            0x12 => {
                if self.sr & (1 << 30) == 0 { self.cause = (self.cause & !0x30000000) | (2 << 28); self.exception(EXC_CPU); return 1; }
                if instr & (1 << 25) != 0 { cycles += self.gte.command(instr); }
                else {
                    match rs {
                        0x00 => { let v = self.gte.read_data(rd); self.load_reg = rt as u8; self.load_val = v; }
                        0x02 => { let v = self.gte.read_ctrl(rd); self.load_reg = rt as u8; self.load_val = v; }
                        0x04 => self.gte.write_data(rd, vt),
                        0x06 => self.gte.write_ctrl(rd, vt),
                        _ => { self.exception(EXC_RI); return 1; }
                    }
                }
            }
            0x11 | 0x13 => { self.cause = (self.cause & !0x30000000) | ((op & 3) << 28); self.exception(EXC_CPU); return 1; }
            0x20 => { let a = vs.wrapping_add(simm); let v = bus.read8(a) as i8 as i32 as u32; self.load_reg = rt as u8; self.load_val = v; cycles += 1; }
            0x21 => { let a = vs.wrapping_add(simm); if a & 1 != 0 { self.bad_vaddr = a; self.exception(EXC_ADEL); return 1; } let v = bus.read16(a) as i16 as i32 as u32; self.load_reg = rt as u8; self.load_val = v; cycles += 1; }
            0x22 => {
                let a = vs.wrapping_add(simm);
                let cur = if lreg == rt { lval } else { vt };
                let w = bus.read32(a & !3);
                let v = match a & 3 { 0 => (cur & 0x00FFFFFF) | (w << 24), 1 => (cur & 0x0000FFFF) | (w << 16), 2 => (cur & 0x000000FF) | (w << 8), _ => w };
                self.load_reg = rt as u8; self.load_val = v; cycles += 1;
            }
            0x23 => { let a = vs.wrapping_add(simm); if a & 3 != 0 { self.bad_vaddr = a; self.exception(EXC_ADEL); return 1; } let v = bus.read32(a); self.load_reg = rt as u8; self.load_val = v; cycles += 1; }
            0x24 => { let a = vs.wrapping_add(simm); let v = bus.read8(a); self.load_reg = rt as u8; self.load_val = v; cycles += 1; }
            0x25 => { let a = vs.wrapping_add(simm); if a & 1 != 0 { self.bad_vaddr = a; self.exception(EXC_ADEL); return 1; } let v = bus.read16(a); self.load_reg = rt as u8; self.load_val = v; cycles += 1; }
            0x26 => {
                let a = vs.wrapping_add(simm);
                let cur = if lreg == rt { lval } else { vt };
                let w = bus.read32(a & !3);
                let v = match a & 3 { 0 => w, 1 => (cur & 0xFF000000) | (w >> 8), 2 => (cur & 0xFFFF0000) | (w >> 16), _ => (cur & 0xFFFFFF00) | (w >> 24) };
                self.load_reg = rt as u8; self.load_val = v; cycles += 1;
            }
            0x28 => { let a = vs.wrapping_add(simm); if !self.isolated() { bus.write8(a, vt & 0xFF); } cycles += 1; }
            0x29 => { let a = vs.wrapping_add(simm); if a & 1 != 0 { self.bad_vaddr = a; self.exception(EXC_ADES); return 1; } if !self.isolated() { bus.write16(a, vt & 0xFFFF); } cycles += 1; }
            0x2A => {
                let a = vs.wrapping_add(simm);
                if !self.isolated() {
                    let w = bus.read32(a & !3);
                    let v = match a & 3 { 0 => (w & 0xFFFFFF00) | (vt >> 24), 1 => (w & 0xFFFF0000) | (vt >> 16), 2 => (w & 0xFF000000) | (vt >> 8), _ => vt };
                    bus.write32(a & !3, v);
                }
                cycles += 1;
            }
            0x2B => { let a = vs.wrapping_add(simm); if a & 3 != 0 { self.bad_vaddr = a; self.exception(EXC_ADES); return 1; } if !self.isolated() { bus.write32(a, vt); } cycles += 1; }
            0x2E => {
                let a = vs.wrapping_add(simm);
                if !self.isolated() {
                    let w = bus.read32(a & !3);
                    let v = match a & 3 { 0 => vt, 1 => (w & 0x000000FF) | (vt << 8), 2 => (w & 0x0000FFFF) | (vt << 16), _ => (w & 0x00FFFFFF) | (vt << 24) };
                    bus.write32(a & !3, v);
                }
                cycles += 1;
            }
            0x32 => { let a = vs.wrapping_add(simm); if a & 3 != 0 { self.bad_vaddr = a; self.exception(EXC_ADEL); return 1; } let v = bus.read32(a); self.gte.write_data(rt, v); cycles += 1; }
            0x3A => { let a = vs.wrapping_add(simm); if a & 3 != 0 { self.bad_vaddr = a; self.exception(EXC_ADES); return 1; } let v = self.gte.read_data(rt); if !self.isolated() { bus.write32(a, v); } cycles += 1; }
            _ => { self.exception(EXC_RI); return 1; }
        }
        self.regs[0] = 0;
        self.cycles += cycles as u64;
        cycles
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;
    struct Mem(Vec<u8>);
    impl Bus for Mem {
        fn read8(&mut self, a: u32) -> u32 { self.0[(a & 0xFFFFF) as usize] as u32 }
        fn read16(&mut self, a: u32) -> u32 { let i = (a & 0xFFFFF) as usize; u16::from_le_bytes([self.0[i], self.0[i + 1]]) as u32 }
        fn read32(&mut self, a: u32) -> u32 { let i = (a & 0xFFFFF) as usize; u32::from_le_bytes([self.0[i], self.0[i + 1], self.0[i + 2], self.0[i + 3]]) }
        fn write8(&mut self, a: u32, v: u32) { self.0[(a & 0xFFFFF) as usize] = v as u8; }
        fn write16(&mut self, a: u32, v: u32) { let i = (a & 0xFFFFF) as usize; self.0[i..i + 2].copy_from_slice(&(v as u16).to_le_bytes()); }
        fn write32(&mut self, a: u32, v: u32) { let i = (a & 0xFFFFF) as usize; self.0[i..i + 4].copy_from_slice(&v.to_le_bytes()); }
    }
    fn run(code: &[u32], steps: usize) -> (Cpu, Mem) {
        let mut m = Mem(vec![0; 0x100000]);
        for (i, w) in code.iter().enumerate() { m.0[0x1000 + i * 4..0x1004 + i * 4].copy_from_slice(&w.to_le_bytes()); }
        let mut c = Cpu::new(); c.start(0x80001000, 0, 0x801FFF00);
        for _ in 0..steps { c.step(&mut m); }
        (c, m)
    }
    #[test]
    fn arithmetic_and_delays() {
        // addiu r1, r0, 5; addiu r2, r0, 7; mult r1, r2; mflo r3; sw r3, 0x2000(r0); lw r4, 0x2000(r0); addiu r5, r4, 1 (delay slot sees old r4 = 0); nop
        let code = [0x24010005, 0x24020007, 0x00220018, 0x00001812, 0xAC032000, 0x8C042000, 0x24850001, 0];
        let (c, mut m) = run(&code, 8);
        assert_eq!(c.regs[3], 35); assert_eq!(m.read32(0x2000), 35);
        assert_eq!(c.regs[4], 35); assert_eq!(c.regs[5], 1, "the load delay slot must see the old value");
        // div: -7 / 2 -> lo = -3, hi = -1; divu by 0 -> lo = FFFFFFFF
        let code = [0x2401FFF9, 0x24020002, 0x0022001A, 0x00001812, 0x00002010, 0x0040001B, 0x00002812];
        let (c, _) = run(&code, 7);
        assert_eq!(c.regs[3] as i32, -3); assert_eq!(c.regs[4] as i32, -1); assert_eq!(c.regs[5], 0xFFFFFFFF);
        // lwl/lwr unaligned load of 0x11223344 at 0x3001
        let mut m = Mem(vec![0; 0x100000]);
        m.write32(0x3000, 0x33445566); m.write32(0x3004, 0x00001122);
        let code: [u32; 3] = [0x24010000, 0x88023004, 0x98023001];   // lwl r2, 0x3004(r1); lwr r2, 0x3001(r1)
        for (i, w) in code.iter().enumerate() { m.0[0x1000 + i * 4..0x1004 + i * 4].copy_from_slice(&w.to_le_bytes()); }
        let mut c = Cpu::new(); c.start(0x80001000, 0, 0);
        for _ in 0..4 { c.step(&mut m); }
        assert_eq!(c.regs[2], 0x22334455);   // the bytes at $3001: 55 44 33 22
    }
    #[test]
    fn branches_and_exceptions() {
        // jal sub (delay: addiu r1,r0,1); after: addiu r2,r0,2; sub at +0x20: jr ra (delay: addiu r3,r0,3)
        let mut code = vec![0u32; 16];
        code[0] = 0x0C000408; code[1] = 0x24010001; code[2] = 0x24020002; code[3] = 0x0000000D;   // break
        code[8] = 0x03E00008; code[9] = 0x24030003;
        let (c, _) = run(&code, 6);
        assert_eq!((c.regs[1], c.regs[2], c.regs[3]), (1, 2, 3)); assert_eq!(c.regs[31], 0x80001008);
        // the break raised an exception: EPC = its address, cause code 9, pc at the handler
        assert_eq!(c.epc, 0x8000100C); assert_eq!((c.cause >> 2) & 0x1F, EXC_BREAK); assert_eq!(c.pc, 0x80000080);
        // bne taken / not taken with the delay slot executing either way
        let code = [0x24010001, 0x14200002, 0x24020002, 0x24030003, 0x24040004];   // r1=1; bne r1,r0,+2 (delay r2=2); r3=3 skipped; r4=4
        let (c, _) = run(&code, 4);
        assert_eq!((c.regs[2], c.regs[3], c.regs[4]), (2, 0, 4));
        // an interrupt: SR IEc + IM2, cause IP2 -> exception 0 at the next step
        let mut c = Cpu::new(); let mut m = Mem(vec![0; 0x100000]);
        c.start(0x80001000, 0, 0); c.sr = 0x401; c.set_irq(true);
        c.step(&mut m);
        assert_eq!((c.cause >> 2) & 0x1F, EXC_INT); assert_eq!(c.epc, 0x80001000); assert_eq!(c.sr & 0x3F, 0x04);
        // rfe restores the mode bits
        m.write32(0x80, 0x42000010); c.step(&mut m);
        assert_eq!(c.sr & 0x3F, 0x01);
    }
}
