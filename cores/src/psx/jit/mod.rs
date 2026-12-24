//! The recompiler: basic blocks of R3000A code become native code (x86-64 on the PC, AArch64 on
//! the console). The CPU's registers stay in memory; each guest instruction becomes a few native
//! ones that read and write them, with the RAM fast path inline and the rest through small
//! helpers. Blocks end at a branch (its delay slot included) or after 32 instructions; RAM writes
//! into a page holding code throw its blocks away. The load delay slot is kept exactly inside a
//! block (the value waits in a register until the next instruction has read its operands).

use super::cpu::{self, decode, Dec, EXC_ADEL, EXC_ADES, EXC_BREAK, EXC_CPU, EXC_OVF, EXC_RI, EXC_SYSCALL};
use super::Psx;
use crate::prelude::*;

#[cfg(target_arch = "x86_64")] pub mod x64;
#[cfg(target_arch = "aarch64")] pub mod a64;
#[cfg(target_arch = "x86_64")] pub type Native = x64::X64;
#[cfg(target_arch = "aarch64")] pub type Native = a64::A64;

pub type Tmp = u8;
pub const T0: Tmp = 0;
pub const T1: Tmp = 1;
pub const T2: Tmp = 2;
pub const T3: Tmp = 3;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Alu { Add, Sub, And, Or, Xor, Nor, Sll, Srl, Sra, Slt, Sltu }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cond { Eq, Ne, Lt, Ge, Le, Gt }
#[derive(Clone, Copy)]
pub enum Arg { Tmp(Tmp), Imm(u32), Imm64(u64) }

/// Where the recompiled code finds things inside the machine (byte offsets from its pointer).
#[derive(Clone, Copy)]
pub struct Layout { pub regs: u32, pub pc: u32, pub hi: u32, pub lo: u32, pub sr: u32, pub ram_ptr: u32, pub code_pages: u32 }

/// An exception a fault path raises: the helper, its code and the instruction's info word.
#[derive(Clone, Copy)]
pub struct Exc { pub code: u32, pub info: u64 }

/// What a backend must provide. Temporaries are four 32-bit scratch registers; the backend also
/// keeps a condition register, a pending-load register and the cycle count across the block.
pub trait Emit {
    fn new(layout: Layout) -> Self;
    fn finish(self) -> Vec<u8>;
    fn prologue(&mut self);
    fn epilogue(&mut self);
    fn jmp_exit(&mut self);
    fn load_reg(&mut self, t: Tmp, r: u8);
    fn store_reg(&mut self, r: u8, t: Tmp);
    fn load_imm(&mut self, t: Tmp, v: u32);
    fn mov(&mut self, dst: Tmp, src: Tmp);
    /// dst = a op b; for shifts b holds the amount (low five bits).
    fn alu(&mut self, op: Alu, dst: Tmp, a: Tmp, b: Tmp);
    fn alu_imm(&mut self, op: Alu, dst: Tmp, a: Tmp, imm: u32);
    /// dst = a + b (or a - b, or a + imm) with the overflow exception.
    fn add_checked(&mut self, dst: Tmp, a: Tmp, b: Option<Tmp>, imm: u32, sub: bool, exc: Exc);
    fn mult(&mut self, signed: bool, a: Tmp, b: Tmp);
    fn cmp_set(&mut self, c: Cond, dst: Tmp, a: Tmp, b: Tmp);
    fn cmp_set_zero(&mut self, c: Cond, dst: Tmp, a: Tmp);
    fn field_load(&mut self, t: Tmp, off: u32);
    fn field_store(&mut self, off: u32, t: Tmp);
    fn cond_set(&mut self, t: Tmp);
    fn cond_get(&mut self, t: Tmp);
    /// Calls `f(psx)` when `t` is not zero.
    fn call_if_nonzero(&mut self, t: Tmp, f: usize);
    fn pending_set(&mut self, t: Tmp);
    fn pending_get(&mut self, t: Tmp);
    fn add_cycles(&mut self, n: u32);
    fn add_cycles_tmp(&mut self, t: Tmp);
    fn set_pc_imm(&mut self, v: u32);
    fn set_pc_tmp(&mut self, t: Tmp);
    /// pc = cond != 0 ? target : fall.
    fn set_pc_select(&mut self, target: u32, fall: u32);
    /// Calls `f(psx, args...)`; the low 32 bits of the result land in T0.
    fn call(&mut self, f: usize, args: &[Arg]);
    /// After a call: leaves the block when the result's high 32 bits are set.
    fn exit_if_hi(&mut self);
    fn mem_read(&mut self, size: u8, signed: bool, dst: Tmp, addr: Tmp, slow: usize, info: u64);
    fn mem_write(&mut self, size: u8, addr: Tmp, val: Tmp, slow: usize, info: u64);
}

// ---- flags in the info word (high 32 bits: the instruction's address)
const F_DELAY: u32 = 1;
const F_TAKEN: u32 = 2;
const F_TAKEN_FIELD: u32 = 4;
const F_SIZE_SHIFT: u32 = 3;   // bits 3-4: 0 = byte, 1 = half, 2 = word
const F_SIGNED: u32 = 0x20;
const F_CTRL: u32 = 0x40;      // GTE control register instead of data

fn info(pc: u32, flags: u32) -> u64 { (pc as u64) << 32 | flags as u64 }

// ---- the helpers the generated code calls (C ABI, at most four arguments)
unsafe fn prepare_exception(p: *mut Psx, info: u64) {
    let psx = &mut *p;
    let flags = info as u32;
    psx.cpu.current_pc = (info >> 32) as u32;
    psx.cpu.in_delay = flags & F_DELAY != 0;
    psx.cpu.branch_taken = flags & F_TAKEN != 0 || (flags & F_TAKEN_FIELD != 0 && psx.jit_cond != 0);
}
unsafe extern "C" fn h_exception(p: *mut Psx, code: u32, info: u64) -> u64 {
    prepare_exception(p, info);
    (*p).cpu.exception(code);
    1 << 32
}
unsafe extern "C" fn h_read(p: *mut Psx, addr: u32, info: u64) -> u64 {
    use cpu::Bus;
    let psx = &mut *p;
    let flags = info as u32;
    let size = (flags >> F_SIZE_SHIFT) & 3;
    let misaligned = match size { 1 => addr & 1 != 0, 2 => addr & 3 != 0, _ => false };
    if misaligned { psx.cpu.bad_vaddr = addr; prepare_exception(p, info); psx.cpu.exception(EXC_ADEL); return 1 << 32; }
    let v = match size {
        0 => { let b = psx.read8(addr); if flags & F_SIGNED != 0 { b as u8 as i8 as i32 as u32 } else { b } }
        1 => { let h = psx.read16(addr); if flags & F_SIGNED != 0 { h as u16 as i16 as i32 as u32 } else { h } }
        _ => psx.read32(addr),
    };
    v as u64
}
unsafe extern "C" fn h_write(p: *mut Psx, addr: u32, val: u32, info: u64) -> u64 {
    use cpu::Bus;
    let psx = &mut *p;
    let flags = info as u32;
    let size = (flags >> F_SIZE_SHIFT) & 3;
    let misaligned = match size { 1 => addr & 1 != 0, 2 => addr & 3 != 0, _ => false };
    if misaligned { psx.cpu.bad_vaddr = addr; prepare_exception(p, info); psx.cpu.exception(EXC_ADES); return 1 << 32; }
    if psx.cpu.isolated() { return 0; }
    match size { 0 => psx.write8(addr, val & 0xFF), 1 => psx.write16(addr, val & 0xFFFF), _ => psx.write32(addr, val) }
    0
}
/// Unaligned word pieces: LWL / LWR (`kind` 0 / 1) and SWL / SWR (2 / 3) with the current value.
unsafe extern "C" fn h_unaligned(p: *mut Psx, addr: u32, cur: u32, kind_info: u64) -> u64 {
    use cpu::Bus;
    let psx = &mut *p;
    let kind = ((kind_info as u32) >> 8) & 3;
    let a = addr & !3;
    match kind {
        0 => { let w = psx.read32(a); (match addr & 3 { 0 => (cur & 0x00FFFFFF) | (w << 24), 1 => (cur & 0x0000FFFF) | (w << 16), 2 => (cur & 0x000000FF) | (w << 8), _ => w }) as u64 }
        1 => { let w = psx.read32(a); (match addr & 3 { 0 => w, 1 => (cur & 0xFF000000) | (w >> 8), 2 => (cur & 0xFFFF0000) | (w >> 16), _ => (cur & 0xFFFFFF00) | (w >> 24) }) as u64 }
        2 => { if !psx.cpu.isolated() { let w = psx.read32(a); let v = match addr & 3 { 0 => (w & 0xFFFFFF00) | (cur >> 24), 1 => (w & 0xFFFF0000) | (cur >> 16), 2 => (w & 0xFF000000) | (cur >> 8), _ => cur }; psx.write32(a, v); } 0 }
        _ => { if !psx.cpu.isolated() { let w = psx.read32(a); let v = match addr & 3 { 0 => cur, 1 => (w & 0x000000FF) | (cur << 8), 2 => (w & 0x0000FFFF) | (cur << 16), _ => (w & 0x00FFFFFF) | (cur << 24) }; psx.write32(a, v); } 0 }
    }
}
unsafe fn cop2_usable(p: *mut Psx, info: u64) -> bool {
    let psx = &mut *p;
    if psx.cpu.sr & (1 << 30) != 0 { return true; }
    psx.cpu.cause = (psx.cpu.cause & !0x30000000) | (2 << 28);
    prepare_exception(p, info);
    psx.cpu.exception(EXC_CPU);
    false
}
unsafe extern "C" fn h_gte_cmd(p: *mut Psx, instr: u32, info: u64) -> u64 {
    if !cop2_usable(p, info) { return 1 << 32; }
    (*p).cpu.gte.command(instr) as u64
}
unsafe extern "C" fn h_gte_read(p: *mut Psx, rd: u32, info: u64) -> u64 {
    if !cop2_usable(p, info) { return 1 << 32; }
    let g = &(*p).cpu.gte;
    (if info as u32 & F_CTRL != 0 { g.read_ctrl(rd as usize) } else { g.read_data(rd as usize) }) as u64
}
unsafe extern "C" fn h_gte_write(p: *mut Psx, rd: u32, v: u32, info: u64) -> u64 {
    if !cop2_usable(p, info) { return 1 << 32; }
    let g = &mut (*p).cpu.gte;
    if info as u32 & F_CTRL != 0 { g.write_ctrl(rd as usize, v) } else { g.write_data(rd as usize, v) }
    0
}
unsafe extern "C" fn h_cop0_read(p: *mut Psx, rd: u32) -> u64 {
    let c = &(*p).cpu;
    (match rd { 12 => c.sr, 13 => c.cause, 14 => c.epc, 8 => c.bad_vaddr, 15 => 2, _ => 0 }) as u64
}
unsafe extern "C" fn h_cop0_write(p: *mut Psx, rd: u32, v: u32) -> u64 {
    let c = &mut (*p).cpu;
    match rd { 12 => c.sr = v, 13 => c.cause = (c.cause & !0x300) | (v & 0x300), _ => {} }
    0
}
unsafe extern "C" fn h_rfe(p: *mut Psx) -> u64 { let c = &mut (*p).cpu; let mode = c.sr & 0x3F; c.sr = (c.sr & !0xF) | (mode >> 2); 0 }
unsafe extern "C" fn h_div(p: *mut Psx, a: u32, b: u32, unsigned: u32) -> u64 {
    let c = &mut (*p).cpu;
    if unsigned != 0 {
        if b == 0 { c.hi = a; c.lo = 0xFFFFFFFF; } else { c.hi = a % b; c.lo = a / b; }
    } else {
        let (n, d) = (a as i32, b as i32);
        if d == 0 { c.hi = n as u32; c.lo = if n >= 0 { 0xFFFFFFFF } else { 1 }; }
        else if n == i32::MIN && d == -1 { c.hi = 0; c.lo = 0x80000000; }
        else { c.hi = (n % d) as u32; c.lo = (n / d) as u32; }
    }
    0
}

// ---- executable memory
struct ExecMem { ptr: *mut u8, cap: usize, used: usize }
impl ExecMem {
    fn new(cap: usize) -> Option<ExecMem> {
        let ptr = unsafe { alloc_exec(cap) };
        if ptr.is_null() { None } else { Some(ExecMem { ptr, cap, used: 0 }) }
    }
    fn place(&mut self, code: &[u8]) -> Option<*const u8> {
        let start = (self.used + 15) & !15;
        if start + code.len() > self.cap { return None; }
        unsafe {
            let dst = self.ptr.add(start);
            core::ptr::copy_nonoverlapping(code.as_ptr(), dst, code.len());
            flush_icache(dst, code.len());
            self.used = start + code.len();
            Some(dst)
        }
    }
}
impl Drop for ExecMem { fn drop(&mut self) { unsafe { free_exec(self.ptr, self.cap); } } }
#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn VirtualAlloc(addr: *mut u8, size: usize, kind: u32, protect: u32) -> *mut u8;
    fn VirtualFree(addr: *mut u8, size: usize, kind: u32) -> i32;
}
#[cfg(windows)]
unsafe fn alloc_exec(size: usize) -> *mut u8 { VirtualAlloc(core::ptr::null_mut(), size, 0x3000, 0x40) }
#[cfg(windows)]
unsafe fn free_exec(p: *mut u8, _size: usize) { VirtualFree(p, 0, 0x8000); }
#[cfg(unix)]
extern "C" {
    fn mmap(addr: *mut u8, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut u8;
    fn munmap(addr: *mut u8, len: usize) -> i32;
}
#[cfg(unix)]
unsafe fn alloc_exec(size: usize) -> *mut u8 { let p = mmap(core::ptr::null_mut(), size, 7, 0x22, -1, 0); if p as isize == -1 { core::ptr::null_mut() } else { p } }
#[cfg(unix)]
unsafe fn free_exec(p: *mut u8, size: usize) { munmap(p, size); }
#[cfg(not(any(windows, unix)))]
unsafe fn alloc_exec(_size: usize) -> *mut u8 { core::ptr::null_mut() }
#[cfg(not(any(windows, unix)))]
unsafe fn free_exec(_p: *mut u8, _size: usize) {}

#[cfg(target_arch = "aarch64")]
unsafe fn flush_icache(start: *mut u8, len: usize) {
    let (s, e) = (start as usize & !63, (start as usize + len + 63) & !63);
    let mut a = s;
    while a < e { core::arch::asm!("dc cvau, {0}", in(reg) a); a += 64; }
    core::arch::asm!("dsb ish");
    a = s;
    while a < e { core::arch::asm!("ic ivau, {0}", in(reg) a); a += 64; }
    core::arch::asm!("dsb ish", "isb");
}
#[cfg(not(target_arch = "aarch64"))]
unsafe fn flush_icache(_start: *mut u8, _len: usize) {}

// ---- the block cache
type Block = unsafe extern "C" fn(*mut Psx) -> u32;
const PAGE_SHIFT: u32 = 10;
pub const CODE_PAGES: usize = 0x200000 >> PAGE_SHIFT;

pub struct Jit {
    mem: ExecMem,
    ram_blocks: Vec<usize>,
    bios_blocks: Vec<usize>,
    /// 1 where a 1 KB page of RAM holds compiled code (the generated stores check it).
    pub code_pages: Vec<u8>,
    layout: Layout,
    pub compiled: u64,
}

impl Jit {
    pub fn new(layout: Layout) -> Option<Jit> {
        let mem = ExecMem::new(16 << 20)?;
        Some(Jit { mem, ram_blocks: vec![0; 0x80000], bios_blocks: vec![0; 0x20000], code_pages: vec![0; CODE_PAGES], layout, compiled: 0 })
    }
    pub fn invalidate_all(&mut self) {
        for b in self.ram_blocks.iter_mut() { *b = 0; }
        for b in self.bios_blocks.iter_mut() { *b = 0; }
        for p in self.code_pages.iter_mut() { *p = 0; }
        self.mem.used = 0;
    }
    /// A RAM write landed in a page with code: its blocks (and the previous page's) go.
    pub fn invalidate_page(&mut self, page: usize) {
        for pg in [page.saturating_sub(1), page] {
            let first = pg << (PAGE_SHIFT - 2);
            for b in self.ram_blocks[first..first + (1 << (PAGE_SHIFT - 2))].iter_mut() { *b = 0; }
        }
        self.code_pages[page] = 0;
    }
    fn slot(&mut self, pc: u32) -> Option<&mut usize> {
        let p = pc & 0x1FFFFFFF;
        if p < 0x800000 { Some(&mut self.ram_blocks[((p & 0x1FFFFF) >> 2) as usize]) }
        else if (0x1FC00000..0x1FC80000).contains(&p) { Some(&mut self.bios_blocks[((p & 0x7FFFF) >> 2) as usize]) }
        else { None }
    }
    /// The block at `pc`, compiled on first use; None where the code is not in RAM or the BIOS.
    pub fn block(&mut self, psx: &Psx, pc: u32) -> Option<Block> {
        if pc & 3 != 0 { return None; }
        if let Some(s) = self.slot(pc) { if *s != 0 { return Some(unsafe { core::mem::transmute::<usize, Block>(*s) }); } } else { return None; }
        let (code, bytes) = compile::<Native>(psx, pc, self.layout);
        let ptr = match self.mem.place(&code) { Some(p) => p, None => { self.invalidate_all(); self.mem.place(&code)? } };
        self.compiled += 1;
        let p = pc & 0x1FFFFFFF;
        if p < 0x800000 {
            let first = (p & 0x1FFFFF) as usize >> PAGE_SHIFT; let last = ((p & 0x1FFFFF) as usize + bytes - 1) >> PAGE_SHIFT;
            for pg in first..=last.min(CODE_PAGES - 1) { self.code_pages[pg] = 1; }
        }
        *self.slot(pc).unwrap() = ptr as usize;
        Some(unsafe { core::mem::transmute::<*const u8, Block>(ptr) })
    }
}

// ---- the compiler
struct Branch { target: Option<u32>, conditional: bool, fall: u32 }

/// Compiles the block at `start`; returns the code and how many guest bytes it covers.
pub fn compile<E: Emit>(psx: &Psx, start: u32, layout: Layout) -> (Vec<u8>, usize) {
    let mut e = E::new(layout);
    e.prologue();
    let mut pc = start;
    let mut n = 0;
    let mut pending: Option<u8> = None;
    let mut branch: Option<Branch> = None;
    let mut cycles = 0u32;
    loop {
        let d = decode(psx.code_word(pc));
        let in_slot = branch.is_some();
        let mut flags = if in_slot { F_DELAY } else { 0 };
        if let Some(b) = &branch { flags |= if b.conditional { F_TAKEN_FIELD } else { F_TAKEN }; }
        if in_slot && branch.as_ref().unwrap().conditional { e.cond_get(T3); e.field_store(layout_jit_cond(), T3); }
        // the count is kept current before each instruction, so an exception exit reports it right
        e.add_cycles(cycles + 1); cycles = 0;
        let (flow, extra) = insn(&mut e, d, pc, flags, &mut pending, n == 0);
        cycles += extra;
        n += 1;
        pc = pc.wrapping_add(4);
        match flow {
            Flow::Exit => { break; }
            Flow::Branch(b) => { branch = Some(b); continue; }
            Flow::Next => {}
        }
        if let Some(b) = branch.take() {
            // the delay slot ran: land the branch
            e.add_cycles(cycles); cycles = 0;
            if let Some(r) = pending.take() { e.load_imm(T0, r as u32); e.field_store(load_reg_off(), T0); e.pending_get(T1); e.field_store(load_val_off(), T1); }
            match (b.target, b.conditional) {
                (Some(t), false) => e.set_pc_imm(t),
                (Some(t), true) => e.set_pc_select(t, b.fall),
                (None, _) => { e.cond_get(T0); e.set_pc_tmp(T0); }
            }
            e.jmp_exit();
            break;
        }
        if n >= 32 {
            e.add_cycles(cycles); cycles = 0;
            if let Some(r) = pending.take() { e.load_imm(T0, r as u32); e.field_store(load_reg_off(), T0); e.pending_get(T1); e.field_store(load_val_off(), T1); }
            e.set_pc_imm(pc);
            e.jmp_exit();
            break;
        }
    }
    if cycles > 0 { e.add_cycles(cycles); }
    e.epilogue();
    (e.finish(), (pc - start) as usize)
}
fn layout_jit_cond() -> u32 { core::mem::offset_of!(Psx, jit_cond) as u32 }

enum Flow { Next, Branch(Branch), Exit }

/// Reads `r` into `t` for an instruction's operand (the memory copy: a pending load is not yet visible).
fn rd(e: &mut impl Emit, t: Tmp, r: u8) { e.load_reg(t, r); }
/// The previous instruction's load lands now that this one has read its operands.
fn land(e: &mut impl Emit, pending: &mut Option<u8>, first: bool) {
    if let Some(r) = pending.take() { e.pending_get(T2); e.store_reg(r, T2); }
    else if first { e.field_load(T2, load_reg_off()); e.call_if_nonzero(T2, h_land as usize); }
}
/// A load left over from the previous block lands (the block's first instruction has read its operands).
unsafe extern "C" fn h_land(p: *mut Psx) -> u64 { let c = &mut (*p).cpu; if c.load_reg != 0 { c.regs[c.load_reg as usize] = c.load_val; c.load_reg = 0; } 0 }
fn load_reg_off() -> u32 { (core::mem::offset_of!(Psx, cpu) + core::mem::offset_of!(cpu::Cpu, load_reg)) as u32 }
fn load_val_off() -> u32 { (core::mem::offset_of!(Psx, cpu) + core::mem::offset_of!(cpu::Cpu, load_val)) as u32 }

/// One instruction; returns its flow and extra cycles beyond the first.
fn insn<E: Emit>(e: &mut E, d: Dec, pc: u32, flags: u32, pending: &mut Option<u8>, first: bool) -> (Flow, u32) {
    use cpu::ops::*;
    let (rs, rt, rd_) = (d.rs, d.rt, d.rd);
    let imm = d.imm; let simm = imm as i16 as i32 as u32;
    let inf = info(pc, flags);
    let exc = |code: u32| Exc { code, info: inf };
    let link = pc.wrapping_add(8);
    let rel = pc.wrapping_add(4).wrapping_add(simm << 2);
    let mut extra = 0;
    macro_rules! alu3 { ($op:expr) => {{ rd(e, T0, rs); rd(e, T1, rt); land(e, pending, first); e.alu($op, T0, T0, T1); if rd_ != 0 { e.store_reg(rd_, T0); } }} }
    macro_rules! alui { ($op:expr, $v:expr) => {{ rd(e, T0, rs); land(e, pending, first); e.alu_imm($op, T0, T0, $v); if rt != 0 { e.store_reg(rt, T0); } }} }
    macro_rules! shift_imm { ($op:expr) => {{ rd(e, T0, rt); land(e, pending, first); e.alu_imm($op, T0, T0, d.sa as u32); if rd_ != 0 { e.store_reg(rd_, T0); } }} }
    macro_rules! shift_reg { ($op:expr) => {{ rd(e, T0, rt); rd(e, T1, rs); land(e, pending, first); e.alu($op, T0, T0, T1); if rd_ != 0 { e.store_reg(rd_, T0); } }} }
    macro_rules! branch_cmp { ($c:expr) => {{ rd(e, T0, rs); rd(e, T1, rt); land(e, pending, first); e.cmp_set($c, T0, T0, T1); e.cond_set(T0); return (Flow::Branch(Branch { target: Some(rel), conditional: true, fall: link }), 0); }} }
    macro_rules! branch_zero { ($c:expr, $link:expr) => {{ rd(e, T0, rs); land(e, pending, first); e.cmp_set_zero($c, T0, T0); e.cond_set(T0); if $link { e.load_imm(T1, link); e.store_reg(31, T1); } return (Flow::Branch(Branch { target: Some(rel), conditional: true, fall: link }), 0); }} }
    macro_rules! load { ($size:expr, $signed:expr) => {{
        rd(e, T0, rs); land(e, pending, first); e.alu_imm(Alu::Add, T0, T0, simm);
        let f = inf | (($size as u64) << F_SIZE_SHIFT) | if $signed { F_SIGNED as u64 } else { 0 };
        e.mem_read(1 << $size, $signed, T1, T0, h_read as usize, f);
        extra = 1;
        if rt != 0 { e.pending_set(T1); *pending = Some(rt); }
    }} }
    macro_rules! store { ($size:expr) => {{
        rd(e, T0, rs); rd(e, T1, rt); land(e, pending, first); e.alu_imm(Alu::Add, T0, T0, simm);
        let f = inf | (($size as u64) << F_SIZE_SHIFT);
        e.mem_write(1 << $size, T0, T1, h_write as usize, f);
        extra = 1;
    }} }
    macro_rules! unaligned { ($kind:expr, $is_load:expr) => {{
        rd(e, T0, rs);
        // LWL / LWR after a load into the same register see that load's value
        if $is_load && *pending == Some(rt) { e.pending_get(T1); } else { rd(e, T1, rt); }
        land(e, pending, first);
        e.alu_imm(Alu::Add, T0, T0, simm);
        e.call(h_unaligned as usize, &[Arg::Tmp(T0), Arg::Tmp(T1), Arg::Imm64(inf | ($kind << 8))]);
        extra = 1;
        if $is_load && rt != 0 { e.pending_set(T0); *pending = Some(rt); }
    }} }
    match d.op {
        SLL => shift_imm!(Alu::Sll), SRL => shift_imm!(Alu::Srl), SRA => shift_imm!(Alu::Sra),
        SLLV => shift_reg!(Alu::Sll), SRLV => shift_reg!(Alu::Srl), SRAV => shift_reg!(Alu::Sra),
        JR => { rd(e, T0, rs); land(e, pending, first); e.cond_set(T0); return (Flow::Branch(Branch { target: None, conditional: false, fall: link }), 0); }
        JALR => { rd(e, T0, rs); land(e, pending, first); e.cond_set(T0); if rd_ != 0 { e.load_imm(T1, link); e.store_reg(rd_, T1); } return (Flow::Branch(Branch { target: None, conditional: false, fall: link }), 0); }
        SYSCALL => { land(e, pending, first); e.call(h_exception as usize, &[Arg::Imm(EXC_SYSCALL), Arg::Imm64(inf)]); e.jmp_exit(); return (Flow::Exit, 0); }
        BREAK => { land(e, pending, first); e.call(h_exception as usize, &[Arg::Imm(EXC_BREAK), Arg::Imm64(inf)]); e.jmp_exit(); return (Flow::Exit, 0); }
        MFHI => { land(e, pending, first); e.field_load(T0, hi_off()); if rd_ != 0 { e.store_reg(rd_, T0); } }
        MTHI => { rd(e, T0, rs); land(e, pending, first); e.field_store(hi_off(), T0); }
        MFLO => { land(e, pending, first); e.field_load(T0, lo_off()); if rd_ != 0 { e.store_reg(rd_, T0); } }
        MTLO => { rd(e, T0, rs); land(e, pending, first); e.field_store(lo_off(), T0); }
        MULT => { rd(e, T0, rs); rd(e, T1, rt); land(e, pending, first); e.mult(true, T0, T1); extra = 5; }
        MULTU => { rd(e, T0, rs); rd(e, T1, rt); land(e, pending, first); e.mult(false, T0, T1); extra = 5; }
        DIV => { rd(e, T0, rs); rd(e, T1, rt); land(e, pending, first); e.call(h_div as usize, &[Arg::Tmp(T0), Arg::Tmp(T1), Arg::Imm(0)]); extra = 20; }
        DIVU => { rd(e, T0, rs); rd(e, T1, rt); land(e, pending, first); e.call(h_div as usize, &[Arg::Tmp(T0), Arg::Tmp(T1), Arg::Imm(1)]); extra = 20; }
        ADD => { rd(e, T0, rs); rd(e, T1, rt); land(e, pending, first); e.add_checked(T0, T0, Some(T1), 0, false, exc(EXC_OVF)); if rd_ != 0 { e.store_reg(rd_, T0); } }
        ADDU => alu3!(Alu::Add),
        SUB => { rd(e, T0, rs); rd(e, T1, rt); land(e, pending, first); e.add_checked(T0, T0, Some(T1), 0, true, exc(EXC_OVF)); if rd_ != 0 { e.store_reg(rd_, T0); } }
        SUBU => alu3!(Alu::Sub),
        AND => alu3!(Alu::And), OR => alu3!(Alu::Or), XOR => alu3!(Alu::Xor), NOR => alu3!(Alu::Nor),
        SLT => alu3!(Alu::Slt), SLTU => alu3!(Alu::Sltu),
        BLTZ => branch_zero!(Cond::Lt, false), BGEZ => branch_zero!(Cond::Ge, false),
        BLTZAL => branch_zero!(Cond::Lt, true), BGEZAL => branch_zero!(Cond::Ge, true),
        J => { land(e, pending, first); return (Flow::Branch(Branch { target: Some((pc.wrapping_add(4) & 0xF0000000) | (imm << 2)), conditional: false, fall: link }), 0); }
        JAL => { land(e, pending, first); e.load_imm(T0, link); e.store_reg(31, T0); return (Flow::Branch(Branch { target: Some((pc.wrapping_add(4) & 0xF0000000) | (imm << 2)), conditional: false, fall: link }), 0); }
        BEQ => branch_cmp!(Cond::Eq), BNE => branch_cmp!(Cond::Ne),
        BLEZ => branch_zero!(Cond::Le, false), BGTZ => branch_zero!(Cond::Gt, false),
        ADDI => { rd(e, T0, rs); land(e, pending, first); e.add_checked(T0, T0, None, simm, false, exc(EXC_OVF)); if rt != 0 { e.store_reg(rt, T0); } }
        ADDIU => alui!(Alu::Add, simm),
        SLTI => alui!(Alu::Slt, simm), SLTIU => alui!(Alu::Sltu, simm),
        ANDI => alui!(Alu::And, imm), ORI => alui!(Alu::Or, imm), XORI => alui!(Alu::Xor, imm),
        LUI => { land(e, pending, first); if rt != 0 { e.load_imm(T0, imm << 16); e.store_reg(rt, T0); } }
        MFC0 => { land(e, pending, first); e.call(h_cop0_read as usize, &[Arg::Imm(rd_ as u32)]); if rt != 0 { e.pending_set(T0); *pending = Some(rt); } }
        MTC0 => { rd(e, T1, rt); land(e, pending, first); e.call(h_cop0_write as usize, &[Arg::Imm(rd_ as u32), Arg::Tmp(T1)]); }
        RFE => { land(e, pending, first); e.call(h_rfe as usize, &[]); }
        COP2 => { land(e, pending, first); e.call(h_gte_cmd as usize, &[Arg::Imm(imm), Arg::Imm64(inf)]); e.exit_if_hi(); e.add_cycles_tmp(T0); }
        MFC2 | CFC2 => { land(e, pending, first); let f = inf | if d.op == CFC2 { F_CTRL as u64 } else { 0 }; e.call(h_gte_read as usize, &[Arg::Imm(rd_ as u32), Arg::Imm64(f)]); e.exit_if_hi(); if rt != 0 { e.pending_set(T0); *pending = Some(rt); } }
        MTC2 | CTC2 => { rd(e, T1, rt); land(e, pending, first); let f = inf | if d.op == CTC2 { F_CTRL as u64 } else { 0 }; e.call(h_gte_write as usize, &[Arg::Imm(rd_ as u32), Arg::Tmp(T1), Arg::Imm64(f)]); e.exit_if_hi(); }
        COPU => { land(e, pending, first); e.call(h_cop_unusable as usize, &[Arg::Imm(imm), Arg::Imm64(inf)]); e.jmp_exit(); return (Flow::Exit, 0); }
        LB => load!(0, true), LBU => load!(0, false), LH => load!(1, true), LHU => load!(1, false), LW => load!(2, false),
        LWL => unaligned!(0, true), LWR => unaligned!(1, true),
        SB => store!(0), SH => store!(1), SW => store!(2),
        SWL => unaligned!(2, false), SWR => unaligned!(3, false),
        LWC2 => { rd(e, T0, rs); land(e, pending, first); e.alu_imm(Alu::Add, T0, T0, simm); e.mem_read(4, false, T1, T0, h_read as usize, inf | (2 << F_SIZE_SHIFT)); e.call(h_gte_write as usize, &[Arg::Imm(rt as u32), Arg::Tmp(T1), Arg::Imm64(inf)]); e.exit_if_hi(); extra = 1; }
        SWC2 => { land(e, pending, first); e.call(h_gte_read as usize, &[Arg::Imm(rt as u32), Arg::Imm64(inf)]); e.exit_if_hi(); e.mov(T1, T0); rd(e, T0, rs); e.alu_imm(Alu::Add, T0, T0, simm); e.mem_write(4, T0, T1, h_write as usize, inf | (2 << F_SIZE_SHIFT)); extra = 1; }
        _ => { land(e, pending, first); e.call(h_exception as usize, &[Arg::Imm(EXC_RI), Arg::Imm64(inf)]); e.jmp_exit(); return (Flow::Exit, 0); }
    }
    (Flow::Next, extra)
}
unsafe extern "C" fn h_cop_unusable(p: *mut Psx, cop: u32, info: u64) -> u64 {
    let psx = &mut *p;
    psx.cpu.cause = (psx.cpu.cause & !0x30000000) | (cop << 28);
    prepare_exception(p, info);
    psx.cpu.exception(EXC_CPU);
    1 << 32
}
fn hi_off() -> u32 { (core::mem::offset_of!(Psx, cpu) + core::mem::offset_of!(cpu::Cpu, hi)) as u32 }
fn lo_off() -> u32 { (core::mem::offset_of!(Psx, cpu) + core::mem::offset_of!(cpu::Cpu, lo)) as u32 }

/// The machine's layout for the backends.
pub fn layout() -> Layout {
    use core::mem::offset_of;
    Layout {
        regs: (offset_of!(Psx, cpu) + offset_of!(cpu::Cpu, regs)) as u32,
        pc: (offset_of!(Psx, cpu) + offset_of!(cpu::Cpu, pc)) as u32,
        hi: hi_off(), lo: lo_off(),
        sr: (offset_of!(Psx, cpu) + offset_of!(cpu::Cpu, sr)) as u32,
        ram_ptr: offset_of!(Psx, ram_ptr) as u32,
        code_pages: offset_of!(Psx, code_pages_ptr) as u32,
    }
}
pub fn h_exception_addr() -> usize { h_exception as usize }
