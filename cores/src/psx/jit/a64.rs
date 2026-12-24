//! AArch64 backend. x19 = the machine, x20 = RAM, w21 = cycles, w22 = the branch condition or
//! target, w23 = the pending load, x24 = the code-page table; w9-w12 are the four temporaries,
//! w13, w14 and x15 scratch inside one operation, x16 the call target.

use super::{Alu, Arg, Cond, Emit, Exc, Layout, Tmp};
use crate::prelude::*;

const TMP: [u8; 4] = [9, 10, 11, 12];
const PSX: u8 = 19; const RAM: u8 = 20; const CYC: u8 = 21; const COND: u8 = 22; const PEND: u8 = 23; const PAGES: u8 = 24;
const S1: u8 = 13; const S2: u8 = 14; const S3: u8 = 15;
const ZR: u8 = 31;
const EQ: u32 = 0; const NE: u32 = 1; const CS: u32 = 2; const CC: u32 = 3; const VC: u32 = 7; const GE: u32 = 10; const LT: u32 = 11; const GT: u32 = 12; const LE: u32 = 13;

#[derive(Clone, Copy)] enum Kind { B26, B19, B14 }
pub struct A64 { c: Vec<u32>, lay: Layout, exits: Vec<(usize, Kind)> }

impl A64 {
    fn w(&mut self, v: u32) { self.c.push(v); }
    fn pos(&self) -> usize { self.c.len() }
    fn r3(base: u32, rd: u8, rn: u8, rm: u8) -> u32 { base | (rm as u32) << 16 | (rn as u32) << 5 | rd as u32 }
    fn movz(&mut self, rd: u8, imm: u32, hw: u32) { self.w(0x52800000 | hw << 21 | (imm & 0xFFFF) << 5 | rd as u32); }
    fn movk(&mut self, rd: u8, imm: u32, hw: u32) { self.w(0x72800000 | hw << 21 | (imm & 0xFFFF) << 5 | rd as u32); }
    fn mov_imm(&mut self, rd: u8, v: u32) { self.movz(rd, v & 0xFFFF, 0); if v >> 16 != 0 { self.movk(rd, v >> 16, 1); } }
    fn mov_imm64(&mut self, rd: u8, v: u64) {
        self.w(0xD2800000 | ((v & 0xFFFF) as u32) << 5 | rd as u32);
        for hw in 1..4 { let part = ((v >> (16 * hw)) & 0xFFFF) as u32; if part != 0 { self.w(0xF2800000 | hw << 21 | part << 5 | rd as u32); } }
    }
    fn mov_rr(&mut self, rd: u8, rm: u8) { if rd != rm { self.w(Self::r3(0x2A0003E0, rd, ZR, rm)); } }
    fn mov_xx(&mut self, rd: u8, rm: u8) { if rd != rm { self.w(Self::r3(0xAA0003E0, rd, ZR, rm)); } }
    /// A field of the machine: ldr / str w, [x19 + off].
    fn ldr_field(&mut self, rt: u8, off: u32) { if off % 4 == 0 && off / 4 < 4096 { self.w(0xB9400000 | (off / 4) << 10 | (PSX as u32) << 5 | rt as u32); } else { self.mov_imm(S3, off); self.w(Self::r3(0xB8604800, rt, PSX, S3)); } }
    fn str_field(&mut self, rt: u8, off: u32) { if off % 4 == 0 && off / 4 < 4096 { self.w(0xB9000000 | (off / 4) << 10 | (PSX as u32) << 5 | rt as u32); } else { self.mov_imm(S3, off); self.w(Self::r3(0xB8204800, rt, PSX, S3)); } }
    fn ldr_field_x(&mut self, rt: u8, off: u32) { self.w(0xF9400000 | (off / 8) << 10 | (PSX as u32) << 5 | rt as u32); }
    fn cmp_rr(&mut self, rn: u8, rm: u8) { self.w(Self::r3(0x6B00001F, ZR, rn, rm)); }
    fn cmp_ri(&mut self, rn: u8, imm: u32) { if imm < 4096 { self.w(0x7100001F | imm << 10 | (rn as u32) << 5); } else { self.mov_imm(S2, imm); self.cmp_rr(rn, S2); } }
    fn cset(&mut self, rd: u8, cond: u32) { self.w(0x1A9F07E0 | (cond ^ 1) << 12 | rd as u32); }
    fn cond(c: Cond) -> u32 { match c { Cond::Eq => EQ, Cond::Ne => NE, Cond::Lt => LT, Cond::Ge => GE, Cond::Le => LE, Cond::Gt => GT } }
    fn bcond(&mut self, cond: u32) -> usize { self.w(0x54000000 | cond); self.pos() - 1 }
    fn b(&mut self) -> usize { self.w(0x14000000); self.pos() - 1 }
    fn cbnz(&mut self, rt: u8) -> usize { self.w(0x35000000 | rt as u32); self.pos() - 1 }
    fn cbz(&mut self, rt: u8) -> usize { self.w(0x34000000 | rt as u32); self.pos() - 1 }
    fn tbnz(&mut self, rt: u8, bit: u32) -> usize { self.w(0x37000000 | (bit >> 5) << 31 | (bit & 31) << 19 | rt as u32); self.pos() - 1 }
    fn patch(&mut self, at: usize, kind: Kind) {
        let off = (self.pos() as i64 - at as i64) as u32;
        self.c[at] |= match kind { Kind::B26 => off & 0x3FF_FFFF, Kind::B19 => (off & 0x7FFFF) << 5, Kind::B14 => (off & 0x3FFF) << 5 };
    }
    fn bind19(&mut self, at: usize) { self.patch(at, Kind::B19); }
    fn bind26(&mut self, at: usize) { self.patch(at, Kind::B26); }
    /// and wd, wn, #mask where the mask is `ones` low bits set.
    fn and_low_bits(&mut self, rd: u8, rn: u8, ones: u32) { self.w(0x12000000 | (ones - 1) << 10 | (rn as u32) << 5 | rd as u32); }
    fn tst_low_bits(&mut self, rn: u8, ones: u32) { self.w(0x7200001F | (ones - 1) << 10 | (rn as u32) << 5); }
    fn raise(&mut self, exc: Exc) { self.call(super::h_exception_addr(), &[Arg::Imm(exc.code), Arg::Imm64(exc.info)]); self.jmp_exit(); }
    /// The RAM fast path start: S1 = the masked address, or jumps to the slow path.
    fn ram_check(&mut self, size: u8, addr: u8) -> Vec<usize> {
        let mut slow = Vec::new();
        self.and_low_bits(S1, TMP[addr as usize], 29);
        if size > 1 { self.tst_low_bits(S1, if size == 2 { 1 } else { 2 }); slow.push(self.bcond(NE)); }
        self.w(0x7140001F | 0x800 << 10 | (S1 as u32) << 5);   // cmp w13, #0x800000
        slow.push(self.bcond(CS));
        self.and_low_bits(S1, S1, 21);
        slow
    }
}

impl Emit for A64 {
    fn new(lay: Layout) -> A64 { A64 { c: Vec::with_capacity(1024), lay, exits: Vec::new() } }
    fn finish(self) -> Vec<u8> { let mut out = Vec::with_capacity(self.c.len() * 4); for w in self.c { out.extend_from_slice(&w.to_le_bytes()); } out }
    fn prologue(&mut self) {
        self.w(0xD10143FF);                                   // sub sp, sp, #0x50
        for (i, (a, b)) in [(29u8, 30u8), (19, 20), (21, 22), (23, 24)].iter().enumerate() { self.w(0xA9000000 | (2 * i as u32) << 15 | (*b as u32) << 10 | (ZR as u32) << 5 | *a as u32); }
        self.mov_xx(PSX, 0);
        let (ram, pages) = (self.lay.ram_ptr, self.lay.code_pages);
        self.ldr_field_x(RAM, ram);
        self.ldr_field_x(PAGES, pages);
        self.mov_rr(CYC, ZR);
    }
    fn epilogue(&mut self) {
        let exits = core::mem::take(&mut self.exits);
        for (at, kind) in exits { self.patch(at, kind); }
        self.mov_rr(0, CYC);
        for (i, (a, b)) in [(29u8, 30u8), (19, 20), (21, 22), (23, 24)].iter().enumerate() { self.w(0xA9400000 | (2 * i as u32) << 15 | (*b as u32) << 10 | (ZR as u32) << 5 | *a as u32); }
        self.w(0x910143FF);                                   // add sp, sp, #0x50
        self.w(0xD65F03C0);                                   // ret
    }
    fn jmp_exit(&mut self) { let at = self.b(); self.exits.push((at, Kind::B26)); }
    fn load_reg(&mut self, t: Tmp, r: u8) { let d = TMP[t as usize]; if r == 0 { self.mov_rr(d, ZR); } else { let off = self.lay.regs + 4 * r as u32; self.ldr_field(d, off); } }
    fn store_reg(&mut self, r: u8, t: Tmp) { let off = self.lay.regs + 4 * r as u32; self.str_field(TMP[t as usize], off); }
    fn load_imm(&mut self, t: Tmp, v: u32) { self.mov_imm(TMP[t as usize], v); }
    fn mov(&mut self, dst: Tmp, src: Tmp) { self.mov_rr(TMP[dst as usize], TMP[src as usize]); }
    fn alu(&mut self, op: Alu, dst: Tmp, a: Tmp, b: Tmp) {
        let (d, a, b) = (TMP[dst as usize], TMP[a as usize], TMP[b as usize]);
        match op {
            Alu::Add => self.w(Self::r3(0x0B000000, d, a, b)),
            Alu::Sub => self.w(Self::r3(0x4B000000, d, a, b)),
            Alu::And => self.w(Self::r3(0x0A000000, d, a, b)),
            Alu::Or => self.w(Self::r3(0x2A000000, d, a, b)),
            Alu::Xor => self.w(Self::r3(0x4A000000, d, a, b)),
            Alu::Nor => { self.w(Self::r3(0x2A000000, d, a, b)); self.w(Self::r3(0x2A2003E0, d, ZR, d)); }
            Alu::Sll => self.w(Self::r3(0x1AC02000, d, a, b)),
            Alu::Srl => self.w(Self::r3(0x1AC02400, d, a, b)),
            Alu::Sra => self.w(Self::r3(0x1AC02800, d, a, b)),
            Alu::Slt => { self.cmp_rr(a, b); self.cset(d, LT); }
            Alu::Sltu => { self.cmp_rr(a, b); self.cset(d, CC); }
        }
    }
    fn alu_imm(&mut self, op: Alu, dst: Tmp, a: Tmp, imm: u32) {
        let (d, a) = (TMP[dst as usize], TMP[a as usize]);
        match op {
            Alu::Add | Alu::Sub => {
                let (mut v, mut sub) = (imm, op == Alu::Sub);
                if (v as i32) < 0 { v = v.wrapping_neg(); sub = !sub; }
                if v < 4096 { self.w((if sub { 0x51000000 } else { 0x11000000 }) | v << 10 | (a as u32) << 5 | d as u32); }
                else { self.mov_imm(S1, imm); self.w(Self::r3(if op == Alu::Sub { 0x4B000000 } else { 0x0B000000 }, d, a, S1)); }
            }
            Alu::And | Alu::Or | Alu::Xor | Alu::Nor => {
                self.mov_imm(S1, imm);
                let base = match op { Alu::And => 0x0A000000, Alu::Xor => 0x4A000000, _ => 0x2A000000 };
                self.w(Self::r3(base, d, a, S1));
                if op == Alu::Nor { self.w(Self::r3(0x2A2003E0, d, ZR, d)); }
            }
            Alu::Sll => { let sh = imm & 31; self.w(0x53000000 | ((32 - sh) & 31) << 16 | (31 - sh) << 10 | (a as u32) << 5 | d as u32); }
            Alu::Srl => { let sh = imm & 31; self.w(0x53000000 | sh << 16 | 31 << 10 | (a as u32) << 5 | d as u32); }
            Alu::Sra => { let sh = imm & 31; self.w(0x13000000 | sh << 16 | 31 << 10 | (a as u32) << 5 | d as u32); }
            Alu::Slt => { self.cmp_ri(a, imm); self.cset(d, LT); }
            Alu::Sltu => { self.cmp_ri(a, imm); self.cset(d, CC); }
        }
    }
    fn add_checked(&mut self, dst: Tmp, a: Tmp, b: Option<Tmp>, imm: u32, sub: bool, exc: Exc) {
        let (d, a) = (TMP[dst as usize], TMP[a as usize]);
        match b {
            Some(b) => self.w(Self::r3(if sub { 0x6B000000 } else { 0x2B000000 }, S1, a, TMP[b as usize])),
            None => { self.mov_imm(S2, imm); self.w(Self::r3(0x2B000000, S1, a, S2)); }
        }
        let ok = self.bcond(VC);
        self.raise(exc);
        self.bind19(ok);
        self.mov_rr(d, S1);
    }
    fn mult(&mut self, signed: bool, a: Tmp, b: Tmp) {
        let (a, b) = (TMP[a as usize], TMP[b as usize]);
        self.w(Self::r3(if signed { 0x9B207C00 } else { 0x9BA07C00 }, S1, a, b));
        let (lo, hi) = (self.lay.lo, self.lay.hi);
        self.str_field(S1, lo);
        self.w(0xD360FC00 | (S1 as u32) << 5 | S1 as u32);   // lsr x13, x13, #32
        self.str_field(S1, hi);
    }
    fn cmp_set(&mut self, c: Cond, dst: Tmp, a: Tmp, b: Tmp) { self.cmp_rr(TMP[a as usize], TMP[b as usize]); self.cset(TMP[dst as usize], Self::cond(c)); }
    fn cmp_set_zero(&mut self, c: Cond, dst: Tmp, a: Tmp) { self.cmp_ri(TMP[a as usize], 0); self.cset(TMP[dst as usize], Self::cond(c)); }
    fn field_load(&mut self, t: Tmp, off: u32) { self.ldr_field(TMP[t as usize], off); }
    fn field_store(&mut self, off: u32, t: Tmp) { self.str_field(TMP[t as usize], off); }
    fn cond_set(&mut self, t: Tmp) { self.mov_rr(COND, TMP[t as usize]); }
    fn cond_get(&mut self, t: Tmp) { self.mov_rr(TMP[t as usize], COND); }
    fn call_if_nonzero(&mut self, t: Tmp, f: usize) {
        let skip = self.cbz(TMP[t as usize]);
        self.w(0xA9BE0000 | 10 << 10 | (ZR as u32) << 5 | 9);    // stp x9, x10, [sp, #-32]!
        self.w(0xA9010000 | 12 << 10 | (ZR as u32) << 5 | 11);   // stp x11, x12, [sp, #16]
        self.call(f, &[]);
        self.w(0xA9410000 | 12 << 10 | (ZR as u32) << 5 | 11);   // ldp x11, x12, [sp, #16]
        self.w(0xA8C20000 | 10 << 10 | (ZR as u32) << 5 | 9);    // ldp x9, x10, [sp], #32
        self.bind19(skip);
    }
    fn pending_set(&mut self, t: Tmp) { self.mov_rr(PEND, TMP[t as usize]); }
    fn pending_get(&mut self, t: Tmp) { self.mov_rr(TMP[t as usize], PEND); }
    fn add_cycles(&mut self, n: u32) { if n == 0 { return; } if n < 4096 { self.w(0x11000000 | n << 10 | (CYC as u32) << 5 | CYC as u32); } else { self.mov_imm(S1, n); self.w(Self::r3(0x0B000000, CYC, CYC, S1)); } }
    fn add_cycles_tmp(&mut self, t: Tmp) { self.w(Self::r3(0x0B000000, CYC, CYC, TMP[t as usize])); }
    fn set_pc_imm(&mut self, v: u32) { self.mov_imm(S1, v); let pc = self.lay.pc; self.str_field(S1, pc); }
    fn set_pc_tmp(&mut self, t: Tmp) { let pc = self.lay.pc; self.str_field(TMP[t as usize], pc); }
    fn set_pc_select(&mut self, target: u32, fall: u32) {
        self.mov_imm(S1, fall); self.mov_imm(S2, target);
        self.cmp_ri(COND, 0);
        self.w(0x1A800000 | (S1 as u32) << 16 | NE << 12 | (S2 as u32) << 5 | S1 as u32);   // csel w13, w14, w13, ne
        let pc = self.lay.pc; self.str_field(S1, pc);
    }
    fn call(&mut self, f: usize, args: &[Arg]) {
        let mut moves: Vec<(u8, u8)> = vec![(0, PSX)];
        let mut imms: Vec<(u8, u64)> = Vec::new();
        for (i, a) in args.iter().enumerate() {
            let d = (i + 1) as u8;
            match a { Arg::Tmp(t) => moves.push((d, TMP[*t as usize])), Arg::Imm(v) => imms.push((d, *v as u64)), Arg::Imm64(v) => imms.push((d, *v)) }
        }
        moves.retain(|(d, s)| d != s);
        while !moves.is_empty() {
            let pick = moves.iter().position(|(d, _)| !moves.iter().any(|(_, s)| s == d));
            match pick {
                Some(i) => { let (d, s) = moves.remove(i); self.mov_xx(d, s); }
                None => { let (_, s) = moves[0]; self.mov_xx(S3, s); for m in moves.iter_mut() { if m.1 == s { m.1 = S3; } } }
            }
        }
        for (d, v) in imms { if v >> 32 == 0 { self.mov_imm(d, v as u32); } else { self.mov_imm64(d, v); } }
        self.mov_imm64(16, f as u64);
        self.w(0xD63F0200);                                   // blr x16
        self.mov_rr(TMP[0], 0);
    }
    fn exit_if_hi(&mut self) {
        self.w(0xD360FC00 | 0 << 5 | S1 as u32);              // lsr x13, x0, #32
        let at = self.cbnz(S1); self.exits.push((at, Kind::B19));
    }
    fn mem_read(&mut self, size: u8, signed: bool, dst: Tmp, addr: Tmp, slow: usize, info: u64) {
        let d = TMP[dst as usize];
        let slow_jumps = self.ram_check(size, addr);
        let base = match (size, signed) { (1, false) => 0x38604800, (1, true) => 0x38E04800, (2, false) => 0x78604800, (2, true) => 0x78E04800, _ => 0xB8604800 };
        self.w(Self::r3(base, d, RAM, S1));
        let done = self.b();
        for j in slow_jumps { self.bind19(j); }
        self.call(slow, &[Arg::Tmp(addr), Arg::Imm64(info)]);
        self.exit_if_hi();
        self.mov_rr(d, TMP[0]);
        self.bind26(done);
    }
    fn mem_write(&mut self, size: u8, addr: Tmp, val: Tmp, slow: usize, info: u64) {
        let v = TMP[val as usize];
        let mut slow_jumps = self.ram_check(size, addr);
        let sr = self.lay.sr;
        self.ldr_field(S2, sr);
        let t = self.tbnz(S2, 16); slow_jumps.push(t);
        self.w(0x53000000 | 10 << 16 | 31 << 10 | (S1 as u32) << 5 | S2 as u32);   // lsr w14, w13, #10
        self.w(Self::r3(0x38604800, S2, PAGES, S2));                                 // ldrb w14, [x24, w14, uxtw]
        let p = self.cbnz(S2); slow_jumps.push(p);
        let base = match size { 1 => 0x38204800, 2 => 0x78204800, _ => 0xB8204800 };
        self.w(Self::r3(base, v, RAM, S1));
        let done = self.b();
        for j in slow_jumps { let kind = if self.c[j] >> 24 == 0x37 { Kind::B14 } else { Kind::B19 }; self.patch(j, kind); }
        self.call(slow, &[Arg::Tmp(addr), Arg::Tmp(val), Arg::Imm64(info)]);
        self.exit_if_hi();
        self.bind26(done);
    }
}
