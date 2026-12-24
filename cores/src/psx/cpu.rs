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
    /// The instruction at `pc`, decoded; a bus with a decode cache answers from it.
    fn fetch(&mut self, pc: u32) -> Dec { decode(self.read32(pc)) }
}

/// A decoded instruction: a dense operation number and its fields.
#[derive(Clone, Copy, Default)]
pub struct Dec { pub op: u8, pub rs: u8, pub rt: u8, pub rd: u8, pub sa: u8, pub imm: u32 }
pub const INVALID: u8 = 0xFF;

pub mod ops {
    pub const SLL: u8 = 0; pub const SRL: u8 = 1; pub const SRA: u8 = 2; pub const SLLV: u8 = 3; pub const SRLV: u8 = 4; pub const SRAV: u8 = 5;
    pub const JR: u8 = 6; pub const JALR: u8 = 7; pub const SYSCALL: u8 = 8; pub const BREAK: u8 = 9;
    pub const MFHI: u8 = 10; pub const MTHI: u8 = 11; pub const MFLO: u8 = 12; pub const MTLO: u8 = 13;
    pub const MULT: u8 = 14; pub const MULTU: u8 = 15; pub const DIV: u8 = 16; pub const DIVU: u8 = 17;
    pub const ADD: u8 = 18; pub const ADDU: u8 = 19; pub const SUB: u8 = 20; pub const SUBU: u8 = 21;
    pub const AND: u8 = 22; pub const OR: u8 = 23; pub const XOR: u8 = 24; pub const NOR: u8 = 25; pub const SLT: u8 = 26; pub const SLTU: u8 = 27;
    pub const BLTZ: u8 = 28; pub const BGEZ: u8 = 29; pub const BLTZAL: u8 = 30; pub const BGEZAL: u8 = 31;
    pub const J: u8 = 32; pub const JAL: u8 = 33; pub const BEQ: u8 = 34; pub const BNE: u8 = 35; pub const BLEZ: u8 = 36; pub const BGTZ: u8 = 37;
    pub const ADDI: u8 = 38; pub const ADDIU: u8 = 39; pub const SLTI: u8 = 40; pub const SLTIU: u8 = 41; pub const ANDI: u8 = 42; pub const ORI: u8 = 43; pub const XORI: u8 = 44; pub const LUI: u8 = 45;
    pub const MFC0: u8 = 46; pub const MTC0: u8 = 47; pub const RFE: u8 = 48;
    pub const COP2: u8 = 49; pub const MFC2: u8 = 50; pub const CFC2: u8 = 51; pub const MTC2: u8 = 52; pub const CTC2: u8 = 53;
    pub const LB: u8 = 54; pub const LH: u8 = 55; pub const LWL: u8 = 56; pub const LW: u8 = 57; pub const LBU: u8 = 58; pub const LHU: u8 = 59; pub const LWR: u8 = 60;
    pub const SB: u8 = 61; pub const SH: u8 = 62; pub const SWL: u8 = 63; pub const SW: u8 = 64; pub const SWR: u8 = 65; pub const LWC2: u8 = 66; pub const SWC2: u8 = 67;
    pub const RI: u8 = 68; pub const COPU: u8 = 69;
}

/// Decodes one instruction word.
pub fn decode(instr: u32) -> Dec {
    use ops::*;
    let rs = ((instr >> 21) & 31) as u8; let rt = ((instr >> 16) & 31) as u8; let rd = ((instr >> 11) & 31) as u8; let sa = ((instr >> 6) & 31) as u8;
    let imm = instr & 0xFFFF;
    let mut d = Dec { op: RI, rs, rt, rd, sa, imm };
    d.op = match instr >> 26 {
        0x00 => match instr & 0x3F {
            0x00 => SLL, 0x02 => SRL, 0x03 => SRA, 0x04 => SLLV, 0x06 => SRLV, 0x07 => SRAV, 0x08 => JR, 0x09 => JALR, 0x0C => SYSCALL, 0x0D => BREAK,
            0x10 => MFHI, 0x11 => MTHI, 0x12 => MFLO, 0x13 => MTLO, 0x18 => MULT, 0x19 => MULTU, 0x1A => DIV, 0x1B => DIVU,
            0x20 => ADD, 0x21 => ADDU, 0x22 => SUB, 0x23 => SUBU, 0x24 => AND, 0x25 => OR, 0x26 => XOR, 0x27 => NOR, 0x2A => SLT, 0x2B => SLTU,
            _ => RI,
        },
        0x01 => match rt & 0x11 { 0x00 => BLTZ, 0x01 => BGEZ, 0x10 => BLTZAL, _ => BGEZAL },
        0x02 => { d.imm = instr & 0x3FFFFFF; J } 0x03 => { d.imm = instr & 0x3FFFFFF; JAL }
        0x04 => BEQ, 0x05 => BNE, 0x06 => BLEZ, 0x07 => BGTZ,
        0x08 => ADDI, 0x09 => ADDIU, 0x0A => SLTI, 0x0B => SLTIU, 0x0C => ANDI, 0x0D => ORI, 0x0E => XORI, 0x0F => LUI,
        0x10 => match rs { 0x00 => MFC0, 0x04 => MTC0, 0x10 => RFE, _ => RI },
        0x12 => { d.imm = instr; if instr & (1 << 25) != 0 { COP2 } else { match rs { 0x00 => MFC2, 0x02 => CFC2, 0x04 => MTC2, 0x06 => CTC2, _ => RI } } }
        0x11 | 0x13 => { d.imm = (instr >> 26) & 3; COPU }
        0x20 => LB, 0x21 => LH, 0x22 => LWL, 0x23 => LW, 0x24 => LBU, 0x25 => LHU, 0x26 => LWR,
        0x28 => SB, 0x29 => SH, 0x2A => SWL, 0x2B => SW, 0x2E => SWR, 0x32 => LWC2, 0x3A => SWC2,
        _ => RI,
    };
    d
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
    pub(crate) load_reg: u32, pub(crate) load_val: u32,
    pub(crate) in_delay: bool, pub(crate) branch_taken: bool,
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
    pub(crate) fn irq_pending(&self) -> bool { self.sr & 1 != 0 && (self.sr & self.cause & 0xFF00) != 0 }

    /// Runs up to `max` instructions (a branch and its delay slot count as one); returns the cycles.
    /// The program counter lives in a local for the whole run.
    pub fn run<B: Bus>(&mut self, bus: &mut B, max: u32) -> u32 {
        if self.irq_pending() { self.current_pc = self.pc; self.exception(EXC_INT); return 1; }
        let mut pc = self.pc;
        let mut total = 0u32;
        let mut n = 0;
        // a taken or not-taken branch waiting for its delay slot to run: (target, taken)
        let mut pending: Option<(u32, bool)> = None;
        loop {
            if pc & 3 != 0 { self.current_pc = pc; self.bad_vaddr = pc; self.exception(EXC_ADEL); self.cycles += total as u64 + 1; return total + 1; }
            let d = bus.fetch(pc);
            match self.exec(bus, pc, d) {
                Exec::Next(c) => { total += c; pc = match pending.take() { Some((t, _)) => t, None => pc.wrapping_add(4) }; }
                Exec::Branch(c, target, taken) => {
                    total += c;
                    match pending.take() {
                        Some(_) => pc = target,   // a branch in a delay slot: the second one wins
                        None => { pending = Some((target, taken)); pc = pc.wrapping_add(4); }
                    }
                }
                Exec::Exception => { self.in_delay = false; self.cycles += total as u64 + 1; return total + 1; }
            }
            self.in_delay = pending.is_some(); self.branch_taken = pending.map(|p| p.1).unwrap_or(false);
            n += 1;
            if n >= max && pending.is_none() { break; }
        }
        self.pc = pc; self.next_pc = pc.wrapping_add(4);
        self.cycles += total as u64;
        total
    }
    /// One instruction (with its delay slot when it branches); returns its cycles.
    pub fn step<B: Bus>(&mut self, bus: &mut B) -> u32 { self.run(bus, 1) }

    /// Executes one decoded instruction at `pc`.
    #[inline(always)]
    fn exec<B: Bus>(&mut self, bus: &mut B, pc: u32, d: Dec) -> Exec {
        use ops::*;
        macro_rules! exc { ($code:expr) => {{ self.current_pc = pc; self.exception($code); return Exec::Exception; }} }
        // the load delay: the value from the previous instruction lands now, after this one's reads
        let (lreg, lval) = (self.load_reg as usize, self.load_val);
        self.load_reg = 0;
        let mut cycles = 1;
        let (rs, rt, rd) = (d.rs as usize, d.rt as usize, d.rd as usize);
        let sa = d.sa as u32; let imm = d.imm; let simm = imm as i16 as i32 as u32;
        let (vs, vt) = (self.regs[rs], self.regs[rt]);
        if lreg != 0 { self.regs[lreg] = lval; }
        let link = pc.wrapping_add(8);
        let rel = pc.wrapping_add(4).wrapping_add(simm << 2);
        macro_rules! load { ($v:expr) => {{ self.load_reg = rt as u32; self.load_val = $v; cycles += 1; }} }
        match d.op {
            SLL => self.set(rd, vt << sa),
            SRL => self.set(rd, vt >> sa),
            SRA => self.set(rd, ((vt as i32) >> sa) as u32),
            SLLV => self.set(rd, vt << (vs & 31)),
            SRLV => self.set(rd, vt >> (vs & 31)),
            SRAV => self.set(rd, ((vt as i32) >> (vs & 31)) as u32),
            JR => return Exec::Branch(cycles, vs, true),
            JALR => { self.set(rd, link); return Exec::Branch(cycles, vs, true); }
            SYSCALL => exc!(EXC_SYSCALL),
            BREAK => exc!(EXC_BREAK),
            MFHI => self.set(rd, self.hi),
            MTHI => self.hi = vs,
            MFLO => self.set(rd, self.lo),
            MTLO => self.lo = vs,
            MULT => { let r = (vs as i32 as i64) * (vt as i32 as i64); self.hi = (r >> 32) as u32; self.lo = r as u32; cycles += 5; }
            MULTU => { let r = (vs as u64) * (vt as u64); self.hi = (r >> 32) as u32; self.lo = r as u32; cycles += 5; }
            DIV => {
                let (n, dv) = (vs as i32, vt as i32);
                if dv == 0 { self.hi = n as u32; self.lo = if n >= 0 { 0xFFFFFFFF } else { 1 }; }
                else if n == i32::MIN && dv == -1 { self.hi = 0; self.lo = 0x80000000; }
                else { self.hi = (n % dv) as u32; self.lo = (n / dv) as u32; }
                cycles += 20;
            }
            DIVU => { if vt == 0 { self.hi = vs; self.lo = 0xFFFFFFFF; } else { self.hi = vs % vt; self.lo = vs / vt; } cycles += 20; }
            ADD => { match (vs as i32).checked_add(vt as i32) { Some(r) => self.set(rd, r as u32), None => exc!(EXC_OVF) } }
            ADDU => self.set(rd, vs.wrapping_add(vt)),
            SUB => { match (vs as i32).checked_sub(vt as i32) { Some(r) => self.set(rd, r as u32), None => exc!(EXC_OVF) } }
            SUBU => self.set(rd, vs.wrapping_sub(vt)),
            AND => self.set(rd, vs & vt),
            OR => self.set(rd, vs | vt),
            XOR => self.set(rd, vs ^ vt),
            NOR => self.set(rd, !(vs | vt)),
            SLT => self.set(rd, ((vs as i32) < (vt as i32)) as u32),
            SLTU => self.set(rd, (vs < vt) as u32),
            BLTZ => { let t = (vs as i32) < 0; return Exec::Branch(cycles, if t { rel } else { link }, t); }
            BGEZ => { let t = (vs as i32) >= 0; return Exec::Branch(cycles, if t { rel } else { link }, t); }
            BLTZAL => { let t = (vs as i32) < 0; self.set(31, link); return Exec::Branch(cycles, if t { rel } else { link }, t); }
            BGEZAL => { let t = (vs as i32) >= 0; self.set(31, link); return Exec::Branch(cycles, if t { rel } else { link }, t); }
            J => return Exec::Branch(cycles, (pc.wrapping_add(4) & 0xF0000000) | (imm << 2), true),
            JAL => { self.set(31, link); return Exec::Branch(cycles, (pc.wrapping_add(4) & 0xF0000000) | (imm << 2), true); }
            BEQ => { let t = vs == vt; return Exec::Branch(cycles, if t { rel } else { link }, t); }
            BNE => { let t = vs != vt; return Exec::Branch(cycles, if t { rel } else { link }, t); }
            BLEZ => { let t = (vs as i32) <= 0; return Exec::Branch(cycles, if t { rel } else { link }, t); }
            BGTZ => { let t = (vs as i32) > 0; return Exec::Branch(cycles, if t { rel } else { link }, t); }
            ADDI => { match (vs as i32).checked_add(simm as i32) { Some(r) => self.set(rt, r as u32), None => exc!(EXC_OVF) } }
            ADDIU => self.set(rt, vs.wrapping_add(simm)),
            SLTI => self.set(rt, ((vs as i32) < (simm as i32)) as u32),
            SLTIU => self.set(rt, (vs < simm) as u32),
            ANDI => self.set(rt, vs & imm),
            ORI => self.set(rt, vs | imm),
            XORI => self.set(rt, vs ^ imm),
            LUI => self.set(rt, imm << 16),
            MFC0 => { let v = match rd { 12 => self.sr, 13 => self.cause, 14 => self.epc, 8 => self.bad_vaddr, 15 => 0x00000002, _ => 0 }; load!(v); cycles -= 1; }
            MTC0 => match rd { 12 => self.sr = vt, 13 => self.cause = (self.cause & !0x300) | (vt & 0x300), _ => {} },
            RFE => { let mode = self.sr & 0x3F; self.sr = (self.sr & !0xF) | (mode >> 2); }
            COP2 | MFC2 | CFC2 | MTC2 | CTC2 => {
                if self.sr & (1 << 30) == 0 { self.cause = (self.cause & !0x30000000) | (2 << 28); exc!(EXC_CPU); }
                match d.op {
                    COP2 => cycles += self.gte.command(imm),
                    MFC2 => { let v = self.gte.read_data(rd); load!(v); cycles -= 1; }
                    CFC2 => { let v = self.gte.read_ctrl(rd); load!(v); cycles -= 1; }
                    MTC2 => self.gte.write_data(rd, vt),
                    _ => self.gte.write_ctrl(rd, vt),
                }
            }
            COPU => { self.cause = (self.cause & !0x30000000) | (imm << 28); exc!(EXC_CPU); }
            LB => { let a = vs.wrapping_add(simm); let v = bus.read8(a) as i8 as i32 as u32; load!(v); }
            LH => { let a = vs.wrapping_add(simm); if a & 1 != 0 { self.bad_vaddr = a; exc!(EXC_ADEL); } let v = bus.read16(a) as i16 as i32 as u32; load!(v); }
            LWL => {
                let a = vs.wrapping_add(simm);
                let cur = if lreg == rt { lval } else { vt };
                let w = bus.read32(a & !3);
                let v = match a & 3 { 0 => (cur & 0x00FFFFFF) | (w << 24), 1 => (cur & 0x0000FFFF) | (w << 16), 2 => (cur & 0x000000FF) | (w << 8), _ => w };
                load!(v);
            }
            LW => { let a = vs.wrapping_add(simm); if a & 3 != 0 { self.bad_vaddr = a; exc!(EXC_ADEL); } let v = bus.read32(a); load!(v); }
            LBU => { let a = vs.wrapping_add(simm); let v = bus.read8(a); load!(v); }
            LHU => { let a = vs.wrapping_add(simm); if a & 1 != 0 { self.bad_vaddr = a; exc!(EXC_ADEL); } let v = bus.read16(a); load!(v); }
            LWR => {
                let a = vs.wrapping_add(simm);
                let cur = if lreg == rt { lval } else { vt };
                let w = bus.read32(a & !3);
                let v = match a & 3 { 0 => w, 1 => (cur & 0xFF000000) | (w >> 8), 2 => (cur & 0xFFFF0000) | (w >> 16), _ => (cur & 0xFFFFFF00) | (w >> 24) };
                load!(v);
            }
            SB => { let a = vs.wrapping_add(simm); if !self.isolated() { bus.write8(a, vt & 0xFF); } cycles += 1; }
            SH => { let a = vs.wrapping_add(simm); if a & 1 != 0 { self.bad_vaddr = a; exc!(EXC_ADES); } if !self.isolated() { bus.write16(a, vt & 0xFFFF); } cycles += 1; }
            SWL => {
                let a = vs.wrapping_add(simm);
                if !self.isolated() {
                    let w = bus.read32(a & !3);
                    let v = match a & 3 { 0 => (w & 0xFFFFFF00) | (vt >> 24), 1 => (w & 0xFFFF0000) | (vt >> 16), 2 => (w & 0xFF000000) | (vt >> 8), _ => vt };
                    bus.write32(a & !3, v);
                }
                cycles += 1;
            }
            SW => { let a = vs.wrapping_add(simm); if a & 3 != 0 { self.bad_vaddr = a; exc!(EXC_ADES); } if !self.isolated() { bus.write32(a, vt); } cycles += 1; }
            SWR => {
                let a = vs.wrapping_add(simm);
                if !self.isolated() {
                    let w = bus.read32(a & !3);
                    let v = match a & 3 { 0 => vt, 1 => (w & 0x000000FF) | (vt << 8), 2 => (w & 0x0000FFFF) | (vt << 16), _ => (w & 0x00FFFFFF) | (vt << 24) };
                    bus.write32(a & !3, v);
                }
                cycles += 1;
            }
            LWC2 => { let a = vs.wrapping_add(simm); if a & 3 != 0 { self.bad_vaddr = a; exc!(EXC_ADEL); } let v = bus.read32(a); self.gte.write_data(rt, v); cycles += 1; }
            SWC2 => { let a = vs.wrapping_add(simm); if a & 3 != 0 { self.bad_vaddr = a; exc!(EXC_ADES); } let v = self.gte.read_data(rt); if !self.isolated() { bus.write32(a, v); } cycles += 1; }
            _ => exc!(EXC_RI),
        }
        Exec::Next(cycles)
    }
}

/// What one instruction did: fell through, branched (cycles, target, taken) or raised an exception.
enum Exec { Next(u32), Branch(u32, u32, bool), Exception }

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
        let (c, _) = run(&code, 4);   // a branch and its delay slot are one step
        assert_eq!((c.regs[1], c.regs[2], c.regs[3]), (1, 2, 3)); assert_eq!(c.regs[31], 0x80001008);
        // the break raised an exception: EPC = its address, cause code 9, pc at the handler
        assert_eq!(c.epc, 0x8000100C); assert_eq!((c.cause >> 2) & 0x1F, EXC_BREAK); assert_eq!(c.pc, 0x80000080);
        // bne taken / not taken with the delay slot executing either way
        let code = [0x24010001, 0x14200002, 0x24020002, 0x24030003, 0x24040004];   // r1=1; bne r1,r0,+2 (delay r2=2); r3=3 skipped; r4=4
        let (c, _) = run(&code, 3);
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
