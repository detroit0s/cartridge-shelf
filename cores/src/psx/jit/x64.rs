//! x86-64 backend. rbx = the machine, rbp = the code-page table, r12 = RAM, r13d = cycles,
//! r14d = the branch condition or target, r15d = the pending load; eax, ecx, edx, r10d are the
//! four temporaries; r9 and r11 are scratch inside one operation.

use super::{Alu, Arg, Cond, Emit, Exc, Layout, Tmp};
use crate::prelude::*;

const TMP: [u8; 4] = [0, 1, 2, 10];
#[cfg(windows)] const ARGS: [u8; 4] = [1, 2, 8, 9];
#[cfg(not(windows))] const ARGS: [u8; 4] = [7, 6, 2, 1];
const PSX: u8 = 3; const PAGES: u8 = 5; const RAM: u8 = 12; const CYC: u8 = 13; const COND: u8 = 14; const PEND: u8 = 15;
const S1: u8 = 11; const S2: u8 = 9;

pub struct X64 { c: Vec<u8>, lay: Layout, exits: Vec<usize> }

impl X64 {
    fn b(&mut self, x: u8) { self.c.push(x); }
    fn d32(&mut self, v: u32) { self.c.extend_from_slice(&v.to_le_bytes()); }
    fn rex(&mut self, w: bool, r: u8, x: u8, b: u8) {
        let v = 0x40 | (w as u8) << 3 | ((r >> 3) & 1) << 2 | ((x >> 3) & 1) << 1 | ((b >> 3) & 1);
        if v != 0x40 || w { self.b(v); }
    }
    /// op r/m32, r32 (or the reverse: the opcode decides) with both in registers.
    fn rr(&mut self, op: u8, reg: u8, rm: u8) { self.rex(false, reg, 0, rm); self.b(op); self.b(0xC0 | (reg & 7) << 3 | (rm & 7)); }
    fn rr64(&mut self, op: u8, reg: u8, rm: u8) { self.rex(true, reg, 0, rm); self.b(op); self.b(0xC0 | (reg & 7) << 3 | (rm & 7)); }
    fn rr_0f(&mut self, op2: u8, reg: u8, rm: u8) { self.rex(false, reg, 0, rm); self.b(0x0F); self.b(op2); self.b(0xC0 | (reg & 7) << 3 | (rm & 7)); }
    /// op reg, [rbx + disp32]
    fn mem_psx(&mut self, w: bool, op: u8, reg: u8, disp: u32) { self.rex(w, reg, 0, PSX); self.b(op); self.b(0x80 | (reg & 7) << 3 | (PSX & 7)); self.d32(disp); }
    /// op reg, [r12 + idx]
    fn mem_ram(&mut self, op: u8, reg: u8, idx: u8) { self.rex(false, reg, idx, RAM); self.b(op); self.b((reg & 7) << 3 | 4); self.b((idx & 7) << 3 | (RAM & 7)); }
    fn mem_ram_0f(&mut self, op2: u8, reg: u8, idx: u8) { self.rex(false, reg, idx, RAM); self.b(0x0F); self.b(op2); self.b((reg & 7) << 3 | 4); self.b((idx & 7) << 3 | (RAM & 7)); }
    fn mov_rr(&mut self, dst: u8, src: u8) { if dst != src { self.rr(0x89, src, dst); } }
    fn mov_ri(&mut self, reg: u8, imm: u32) { if imm == 0 { self.rr(0x31, reg, reg); } else { self.rex(false, 0, 0, reg); self.b(0xB8 | (reg & 7)); self.d32(imm); } }
    fn mov_ri64(&mut self, reg: u8, imm: u64) { self.rex(true, 0, 0, reg); self.b(0xB8 | (reg & 7)); self.c.extend_from_slice(&imm.to_le_bytes()); }
    fn alu_ri(&mut self, ext: u8, rm: u8, imm: u32) { self.rex(false, 0, 0, rm); self.b(0x81); self.b(0xC0 | ext << 3 | (rm & 7)); self.d32(imm); }
    fn shift_ri(&mut self, ext: u8, rm: u8, n: u8) { self.rex(false, 0, 0, rm); self.b(0xC1); self.b(0xC0 | ext << 3 | (rm & 7)); self.b(n & 31); }
    fn shift_cl(&mut self, ext: u8, rm: u8) { self.rex(false, 0, 0, rm); self.b(0xD3); self.b(0xC0 | ext << 3 | (rm & 7)); }
    fn setcc(&mut self, cc: u8, dst: u8) { self.rex(false, 0, 0, S1); self.b(0x0F); self.b(cc); self.b(0xC0 | (S1 & 7)); self.rr_0f(0xB6, dst, S1); }
    fn jcc(&mut self, cc: u8) -> usize { self.b(0x0F); self.b(cc); self.d32(0); self.c.len() - 4 }
    fn jmp(&mut self) -> usize { self.b(0xE9); self.d32(0); self.c.len() - 4 }
    fn bind(&mut self, at: usize) { let rel = (self.c.len() - (at + 4)) as u32; self.c[at..at + 4].copy_from_slice(&rel.to_le_bytes()); }
    fn cc(c: Cond) -> u8 { match c { Cond::Eq => 0x94, Cond::Ne => 0x95, Cond::Lt => 0x9C, Cond::Ge => 0x9D, Cond::Le => 0x9E, Cond::Gt => 0x9F } }
    fn raise(&mut self, exc: Exc) {
        self.call(super::h_exception_addr(), &[Arg::Imm(exc.code), Arg::Imm64(exc.info)]);
        self.jmp_exit();
    }
    /// The start of a RAM fast path: S1 = the masked address, or a jump to the slow path.
    fn ram_check(&mut self, size: u8, addr: u8) -> Vec<usize> {
        let mut slow = Vec::new();
        self.mov_rr(S1, TMP[addr as usize]);
        self.alu_ri(4, S1, 0x1FFFFFFF);
        if size > 1 { self.rex(false, 0, 0, S1); self.b(0xF7); self.b(0xC0 | (S1 & 7)); self.d32(size as u32 - 1); slow.push(self.jcc(0x85)); }
        self.alu_ri(7, S1, 0x800000);
        slow.push(self.jcc(0x83));
        self.alu_ri(4, S1, 0x1FFFFF);
        slow
    }
}

impl Emit for X64 {
    fn new(lay: Layout) -> X64 { X64 { c: Vec::with_capacity(4096), lay, exits: Vec::new() } }
    fn finish(self) -> Vec<u8> { self.c }
    fn prologue(&mut self) {
        for r in [3u8, 5, 12, 13, 14, 15] { self.rex(false, 0, 0, r); self.b(0x50 | (r & 7)); }
        self.c.extend_from_slice(&[0x48, 0x83, 0xEC, 0x28]);
        self.rr64(0x89, ARGS[0], PSX);
        let (ram, pages) = (self.lay.ram_ptr, self.lay.code_pages);
        self.mem_psx(true, 0x8B, RAM, ram);
        self.mem_psx(true, 0x8B, PAGES, pages);
        self.rr(0x31, CYC, CYC);
    }
    fn epilogue(&mut self) {
        let exits = core::mem::take(&mut self.exits);
        for at in exits { self.bind(at); }
        self.rr(0x89, CYC, 0);
        self.c.extend_from_slice(&[0x48, 0x83, 0xC4, 0x28]);
        for r in [15u8, 14, 13, 12, 5, 3] { self.rex(false, 0, 0, r); self.b(0x58 | (r & 7)); }
        self.b(0xC3);
    }
    fn jmp_exit(&mut self) { let at = self.jmp(); self.exits.push(at); }
    fn load_reg(&mut self, t: Tmp, r: u8) { let d = TMP[t as usize]; if r == 0 { self.rr(0x31, d, d); } else { let off = self.lay.regs + 4 * r as u32; self.mem_psx(false, 0x8B, d, off); } }
    fn store_reg(&mut self, r: u8, t: Tmp) { let off = self.lay.regs + 4 * r as u32; self.mem_psx(false, 0x89, TMP[t as usize], off); }
    fn load_imm(&mut self, t: Tmp, v: u32) { self.mov_ri(TMP[t as usize], v); }
    fn mov(&mut self, dst: Tmp, src: Tmp) { self.mov_rr(TMP[dst as usize], TMP[src as usize]); }
    fn alu(&mut self, op: Alu, dst: Tmp, a: Tmp, b: Tmp) {
        let (d, a, b) = (TMP[dst as usize], TMP[a as usize], TMP[b as usize]);
        match op {
            Alu::Add | Alu::And | Alu::Or | Alu::Xor | Alu::Nor => {
                let opc = match op { Alu::Add => 0x01, Alu::And => 0x21, Alu::Or | Alu::Nor => 0x09, _ => 0x31 };
                if d == b && d != a { self.rr(opc, a, d); } else { self.mov_rr(d, a); self.rr(opc, b, d); }
                if op == Alu::Nor { self.rex(false, 0, 0, d); self.b(0xF7); self.b(0xD0 | (d & 7)); }
            }
            Alu::Sub => { self.mov_rr(S1, a); self.rr(0x29, b, S1); self.mov_rr(d, S1); }
            Alu::Sll | Alu::Srl | Alu::Sra => {
                self.mov_rr(S1, a);
                self.mov_rr(1, b);
                self.shift_cl(match op { Alu::Sll => 4, Alu::Srl => 5, _ => 7 }, S1);
                self.mov_rr(d, S1);
            }
            Alu::Slt | Alu::Sltu => { self.rr(0x39, b, a); self.setcc(if op == Alu::Slt { 0x9C } else { 0x92 }, d); }
        }
    }
    fn alu_imm(&mut self, op: Alu, dst: Tmp, a: Tmp, imm: u32) {
        let (d, a) = (TMP[dst as usize], TMP[a as usize]);
        match op {
            Alu::Add | Alu::Sub | Alu::And | Alu::Or | Alu::Xor => { self.mov_rr(d, a); self.alu_ri(match op { Alu::Add => 0, Alu::Sub => 5, Alu::And => 4, Alu::Or => 1, _ => 6 }, d, imm); }
            Alu::Sll | Alu::Srl | Alu::Sra => { self.mov_rr(d, a); self.shift_ri(match op { Alu::Sll => 4, Alu::Srl => 5, _ => 7 }, d, imm as u8); }
            Alu::Slt | Alu::Sltu => { self.alu_ri(7, a, imm); self.setcc(if op == Alu::Slt { 0x9C } else { 0x92 }, d); }
            Alu::Nor => { self.mov_rr(d, a); self.alu_ri(1, d, imm); self.rex(false, 0, 0, d); self.b(0xF7); self.b(0xD0 | (d & 7)); }
        }
    }
    fn add_checked(&mut self, dst: Tmp, a: Tmp, b: Option<Tmp>, imm: u32, sub: bool, exc: Exc) {
        let (d, a) = (TMP[dst as usize], TMP[a as usize]);
        self.mov_rr(S1, a);
        match b { Some(b) => self.rr(if sub { 0x29 } else { 0x01 }, TMP[b as usize], S1), None => self.alu_ri(0, S1, imm) }
        let ok = self.jcc(0x81);
        self.raise(exc);
        self.bind(ok);
        self.mov_rr(d, S1);
    }
    fn mult(&mut self, signed: bool, a: Tmp, b: Tmp) {
        let (a, b) = (TMP[a as usize], TMP[b as usize]);
        self.mov_rr(S1, b);
        if signed { self.rr64(0x63, 0, a); self.rr64(0x63, 1, S1); } else { self.mov_rr(0, a); self.mov_rr(1, S1); }
        self.rex(true, 0, 0, 1); self.b(0x0F); self.b(0xAF); self.b(0xC1);
        let (lo, hi) = (self.lay.lo, self.lay.hi);
        self.mem_psx(false, 0x89, 0, lo);
        self.c.extend_from_slice(&[0x48, 0xC1, 0xE8, 0x20]);
        self.mem_psx(false, 0x89, 0, hi);
    }
    fn cmp_set(&mut self, c: Cond, dst: Tmp, a: Tmp, b: Tmp) { self.rr(0x39, TMP[b as usize], TMP[a as usize]); self.setcc(Self::cc(c), TMP[dst as usize]); }
    fn cmp_set_zero(&mut self, c: Cond, dst: Tmp, a: Tmp) { let a = TMP[a as usize]; self.rr(0x85, a, a); self.setcc(Self::cc(c), TMP[dst as usize]); }
    fn field_load(&mut self, t: Tmp, off: u32) { self.mem_psx(false, 0x8B, TMP[t as usize], off); }
    fn field_store(&mut self, off: u32, t: Tmp) { self.mem_psx(false, 0x89, TMP[t as usize], off); }
    fn cond_set(&mut self, t: Tmp) { self.mov_rr(COND, TMP[t as usize]); }
    fn cond_get(&mut self, t: Tmp) { self.mov_rr(TMP[t as usize], COND); }
    fn call_if_nonzero(&mut self, t: Tmp, f: usize) {
        // the other temporaries stay live across this call
        let r = TMP[t as usize]; self.rr(0x85, r, r); let skip = self.jcc(0x84);
        self.c.extend_from_slice(&[0x50, 0x51, 0x41, 0x52, 0x48, 0x83, 0xEC, 0x08]);
        self.call(f, &[]);
        self.c.extend_from_slice(&[0x48, 0x83, 0xC4, 0x08, 0x41, 0x5A, 0x59, 0x58]);
        self.bind(skip);
    }
    fn pending_set(&mut self, t: Tmp) { self.mov_rr(PEND, TMP[t as usize]); }
    fn pending_get(&mut self, t: Tmp) { self.mov_rr(TMP[t as usize], PEND); }
    fn add_cycles(&mut self, n: u32) { if n != 0 { self.alu_ri(0, CYC, n); } }
    fn add_cycles_tmp(&mut self, t: Tmp) { self.rr(0x01, TMP[t as usize], CYC); }
    fn set_pc_imm(&mut self, v: u32) { self.mov_ri(S1, v); let pc = self.lay.pc; self.mem_psx(false, 0x89, S1, pc); }
    fn set_pc_tmp(&mut self, t: Tmp) { let pc = self.lay.pc; self.mem_psx(false, 0x89, TMP[t as usize], pc); }
    fn set_pc_select(&mut self, target: u32, fall: u32) {
        self.mov_ri(0, fall); self.mov_ri(1, target);
        self.rr(0x85, COND, COND);
        self.rr_0f(0x45, 0, 1);
        let pc = self.lay.pc; self.mem_psx(false, 0x89, 0, pc);
    }
    fn call(&mut self, f: usize, args: &[Arg]) {
        // register arguments move in an order that never overwrites a source still needed
        let mut moves: Vec<(u8, u8)> = vec![(ARGS[0], PSX)];
        let mut imms: Vec<(u8, u64)> = Vec::new();
        for (i, a) in args.iter().enumerate() {
            match a { Arg::Tmp(t) => moves.push((ARGS[i + 1], TMP[*t as usize])), Arg::Imm(v) => imms.push((ARGS[i + 1], *v as u64)), Arg::Imm64(v) => imms.push((ARGS[i + 1], *v)) }
        }
        moves.retain(|(d, s)| d != s);
        while !moves.is_empty() {
            let pick = moves.iter().position(|(d, _)| !moves.iter().any(|(_, s)| s == d));
            match pick {
                Some(i) => { let (d, s) = moves.remove(i); self.rr64(0x89, s, d); }
                None => { let (_, s) = moves[0]; self.rr64(0x89, s, S1); for m in moves.iter_mut() { if m.1 == s { m.1 = S1; } } }
            }
        }
        for (d, v) in imms { if v >> 32 == 0 { self.mov_ri(d, v as u32); } else { self.mov_ri64(d, v); } }
        self.mov_ri64(0, f as u64);
        self.c.extend_from_slice(&[0xFF, 0xD0]);
    }
    fn exit_if_hi(&mut self) {
        self.rr64(0x89, 0, S1);
        self.rex(true, 0, 0, S1); self.b(0xC1); self.b(0xE8 | (S1 & 7)); self.b(0x20);
        self.rr(0x85, S1, S1);
        let at = self.jcc(0x85); self.exits.push(at);
    }
    fn mem_read(&mut self, size: u8, signed: bool, dst: Tmp, addr: Tmp, slow: usize, info: u64) {
        let d = TMP[dst as usize];
        let slow_jumps = self.ram_check(size, addr);
        match (size, signed) {
            (1, false) => self.mem_ram_0f(0xB6, d, S1), (1, true) => self.mem_ram_0f(0xBE, d, S1),
            (2, false) => self.mem_ram_0f(0xB7, d, S1), (2, true) => self.mem_ram_0f(0xBF, d, S1),
            _ => self.mem_ram(0x8B, d, S1),
        }
        let done = self.jmp();
        for j in slow_jumps { self.bind(j); }
        self.call(slow, &[Arg::Tmp(addr), Arg::Imm64(info)]);
        self.exit_if_hi();
        self.mov_rr(d, 0);
        self.bind(done);
    }
    fn mem_write(&mut self, size: u8, addr: Tmp, val: Tmp, slow: usize, info: u64) {
        let v = TMP[val as usize];
        let mut slow_jumps = self.ram_check(size, addr);
        // stores with the cache isolated go nowhere; pages with code need their blocks dropped
        let sr = self.lay.sr;
        self.mem_psx(false, 0xF7, 0, sr); self.d32(0x10000);
        slow_jumps.push(self.jcc(0x85));
        self.mov_rr(S2, S1); self.shift_ri(5, S2, 10);
        self.rex(false, 0, S2, PAGES); self.b(0x80); self.b(0x7C); self.b((S2 & 7) << 3 | (PAGES & 7)); self.b(0); self.b(0);
        slow_jumps.push(self.jcc(0x85));
        match size { 1 => self.mem_ram(0x88, v, S1), 2 => { self.b(0x66); self.mem_ram(0x89, v, S1); } _ => self.mem_ram(0x89, v, S1) }
        let done = self.jmp();
        for j in slow_jumps { self.bind(j); }
        self.call(slow, &[Arg::Tmp(addr), Arg::Tmp(val), Arg::Imm64(info)]);
        self.exit_if_hi();
        self.bind(done);
    }
}
