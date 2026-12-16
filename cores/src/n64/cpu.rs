//! NEC VR4300, the N64's main processor: 64-bit MIPS III with the system coprocessor
//! (exceptions, interrupts, the TLB) and the floating-point unit. Interpreter.

pub trait Bus {
    fn read8(&mut self, p: u32) -> u8;
    fn read16(&mut self, p: u32) -> u16;
    fn read32(&mut self, p: u32) -> u32;
    fn read64(&mut self, p: u32) -> u64 { (self.read32(p) as u64) << 32 | self.read32(p.wrapping_add(4)) as u64 }
    fn write8(&mut self, p: u32, v: u8);
    fn write16(&mut self, p: u32, v: u16);
    fn write32(&mut self, p: u32, v: u32);
    fn write64(&mut self, p: u32, v: u64) { self.write32(p, (v >> 32) as u32); self.write32(p.wrapping_add(4), v as u32); }
    /// The RCP's interrupt line (MI_INTR & MI_INTR_MASK).
    fn rcp_irq(&self) -> bool;
}

// COP0 register numbers
const INDEX: usize = 0;
const RANDOM: usize = 1;
const ENTRYLO0: usize = 2;
const ENTRYLO1: usize = 3;
const CONTEXT: usize = 4;
const PAGEMASK: usize = 5;
const WIRED: usize = 6;
const BADVADDR: usize = 8;
const COUNT: usize = 9;
const ENTRYHI: usize = 10;
const COMPARE: usize = 11;
const STATUS: usize = 12;
const CAUSE: usize = 13;
const EPC: usize = 14;
const PRID: usize = 15;
const CONFIG: usize = 16;
const LLADDR: usize = 17;
const XCONTEXT: usize = 20;
const ERROREPC: usize = 30;

// exception codes
const EXC_INT: u32 = 0;
const EXC_MOD: u32 = 1;
const EXC_TLBL: u32 = 2;
const EXC_TLBS: u32 = 3;
const EXC_ADEL: u32 = 4;
const EXC_ADES: u32 = 5;
const EXC_SYS: u32 = 8;
const EXC_BP: u32 = 9;
const EXC_RI: u32 = 10;
const EXC_CPU: u32 = 11;
const EXC_OV: u32 = 12;
const EXC_TR: u32 = 13;
const EXC_FPE: u32 = 15;

#[derive(Clone, Copy, Default)]
pub struct TlbEntry {
    mask: u32,
    vpn2: u32, // virtual page number / 2, already masked
    asid: u8,
    global: bool,
    lo: [u32; 2], // PFN << 6 | C << 3 | D << 2 | V << 1
}

#[derive(Debug)]
enum Fault { Tlb(u32, bool, bool), Addr(u32, bool), Mod(u32) }

pub struct Cpu {
    pub r: [u64; 32],
    pub hi: u64,
    pub lo: u64,
    pub pc: u32,
    next_pc: u32,
    in_delay: bool,
    branched: bool,
    target: Option<u32>,
    skip: bool,
    pub cp0: [u64; 32],
    tlb: [TlbEntry; 32],
    ll_bit: bool,
    pub f: [u64; 32],
    fcr31: u32,
    count_half: bool,
    pub cycles: u64,
    pub idle_hint: bool,
    pub idle_hits: u64,
    pending: u32, // cycles not yet added to COUNT
    check_irq: bool,
    exc_taken: bool,
    trace: (u64, u64),
    pub executed: u64,
    cur_instr: u32,
}

#[inline] fn se32(v: u32) -> u64 { v as i32 as i64 as u64 }
#[inline] fn se16(v: u32) -> u64 { v as u16 as i16 as i64 as u64 }

impl Cpu {
    pub fn new() -> Self {
        let mut c = Cpu {
            r: [0; 32], hi: 0, lo: 0, pc: 0xA400_0040, next_pc: 0xA400_0044, in_delay: false, branched: false, target: None, skip: false,
            cp0: [0; 32], tlb: [TlbEntry::default(); 32], ll_bit: false, f: [0; 32], fcr31: 0,
            count_half: false, cycles: 0, idle_hint: false, idle_hits: 0, pending: 0, check_irq: true, exc_taken: false,
            trace: Self::trace_env(), executed: 0, cur_instr: 0,
        };
        c.cp0[RANDOM] = 31;
        c.cp0[STATUS] = 0x3400_0000;
        c.cp0[PRID] = 0x0B22;
        c.cp0[CONFIG] = 0x7006_E463;
        c
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn trace_env() -> (u64, u64) {
        std::env::var("N64_TRACE").ok().and_then(|s| { let (a, b) = s.split_once(':')?; Some((a.parse().ok()?, b.parse().ok()?)) }).unwrap_or((u64::MAX, 0))
    }
    #[cfg(target_arch = "wasm32")]
    fn trace_env() -> (u64, u64) { (u64::MAX, 0) }

    pub fn jump(&mut self, pc: u32) { self.pc = pc; self.next_pc = pc.wrapping_add(4); self.exc_taken = true; }

    // ------------------------------------------------------------------ address translation
    fn tlb_lookup(&self, va: u32, write: bool) -> Result<u32, Fault> {
        let asid = (self.cp0[ENTRYHI] & 0xFF) as u8;
        for e in self.tlb.iter() {
            let m = !(e.mask | 0x1FFF);
            if (va & m) != (e.vpn2 & m) { continue; }
            if !e.global && e.asid != asid { continue; }
            let odd_bit = (e.mask | 0x1FFF).wrapping_add(1) >> 1;
            let lo = e.lo[(va & odd_bit != 0) as usize];
            if lo & 2 == 0 { return Err(Fault::Tlb(va, write, false)); }
            if write && lo & 4 == 0 { return Err(Fault::Mod(va)); }
            let pfn = (lo >> 6) << 12;
            let off_mask = odd_bit - 1;
            return Ok((pfn & !off_mask) | (va & off_mask));
        }
        Err(Fault::Tlb(va, write, true))
    }

    #[inline]
    fn translate(&self, va: u32, write: bool) -> Result<u32, Fault> {
        match va >> 29 {
            4 | 5 => Ok(va & 0x1FFF_FFFF),
            _ => self.tlb_lookup(va, write),
        }
    }

    #[inline(never)]
    fn fault(&mut self, f: Fault) {
        match f {
            Fault::Tlb(va, w, refill) => {
                self.set_badvaddr(va);
                self.exception(if w { EXC_TLBS } else { EXC_TLBL }, refill);
            }
            Fault::Mod(va) => { self.set_badvaddr(va); self.exception(EXC_MOD, false); }
            Fault::Addr(va, w) => {
                #[cfg(not(target_arch = "wasm32"))]
                if std::env::var_os("N64_FAULTS").is_some() { eprintln!("ADDR fault #{} va={:08X} write={} pc={:08X} instr={:08X} r={:08X?}", self.executed, va, w, self.pc, self.cur_instr, self.r.iter().map(|x| *x as u32).collect::<Vec<_>>()); } self.cp0[BADVADDR] = se32(va); self.exception(if w { EXC_ADES } else { EXC_ADEL }, false); }
        }
    }

    fn set_badvaddr(&mut self, va: u32) {
        self.cp0[BADVADDR] = se32(va);
        self.cp0[CONTEXT] = (self.cp0[CONTEXT] & !0x7F_FFF0) | (((va >> 13) as u64) << 4);
        self.cp0[XCONTEXT] = (self.cp0[XCONTEXT] & !0x1_FFFF_FFF0) | (((va >> 13) as u64) << 4);
        self.cp0[ENTRYHI] = (self.cp0[ENTRYHI] & 0xFF) | (va & !0x1FFF) as u64 | (se32(va) & 0xFFFF_FFFF_0000_0000) ;
    }

    #[inline(never)]
    fn exception(&mut self, code: u32, tlb_refill: bool) {
        self.check_irq = true;
        let status = self.cp0[STATUS];
        let exl = status & 2 != 0;
        let mut cause = self.cp0[CAUSE] & !0x8000_007C;
        cause |= (code as u64) << 2;
        if !exl {
            let epc = if self.in_delay { cause |= 0x8000_0000; self.pc.wrapping_sub(4) } else { self.pc };
            self.cp0[EPC] = se32(epc);
        }
        self.cp0[CAUSE] = cause;
        self.cp0[STATUS] |= 2;
        let base: u32 = if status & (1 << 22) != 0 { 0xBFC0_0200 } else { 0x8000_0000 };
        let off = if tlb_refill && !exl { 0x000 } else { 0x180 };
        self.jump(base + off);
        self.in_delay = false;
    }

    fn cop_unusable(&mut self, n: u32) {
        self.cp0[CAUSE] = (self.cp0[CAUSE] & !(3 << 28)) | ((n as u64) << 28);
        self.exception(EXC_CPU, false);
    }

    // ------------------------------------------------------------------ memory
    #[inline]
    fn ld_addr(&mut self, va: u32, align: u32) -> Option<u32> {
        if va & (align - 1) != 0 { self.fault(Fault::Addr(va, false)); return None; }
        if va >> 30 == 2 { return Some(va & 0x1FFF_FFFF); }
        match self.translate(va, false) { Ok(p) => Some(p), Err(e) => { self.fault(e); None } }
    }
    #[inline]
    fn st_addr(&mut self, va: u32, align: u32) -> Option<u32> {
        if va & (align - 1) != 0 { self.fault(Fault::Addr(va, true)); return None; }
        if va >> 30 == 2 { let p = va & 0x1FFF_FFFF; if p >= 0x0400_0000 { self.check_irq = true; } return Some(p); }
        match self.translate(va, true) { Ok(p) => Some(p), Err(e) => { self.fault(e); None } }
    }

    fn timer_tick(&mut self, n: u32) {
        // COUNT runs at half the CPU clock; the timer interrupt fires when it passes COMPARE
        let total = n + self.count_half as u32;
        self.count_half = total & 1 != 0;
        let k = total / 2;
        if k == 0 { return; }
        let old = self.cp0[COUNT] as u32;
        let cmp = self.cp0[COMPARE] as u32;
        if cmp.wrapping_sub(old).wrapping_sub(1) < k { self.cp0[CAUSE] |= 0x8000; }
        self.cp0[COUNT] = old.wrapping_add(k) as u64;
    }

    /// Let time pass without running (the CPU sat in an idle loop).
    pub fn add_cycles(&mut self, n: u32) { self.flush_timer(); self.timer_tick(n); self.cycles += n as u64; }

    /// Bring COUNT up to date (it is advanced in batches).
    #[inline]
    fn flush_timer(&mut self) { if self.pending > 0 { let n = self.pending; self.pending = 0; self.timer_tick(n); } }

    /// Cycles until COUNT reaches COMPARE (lets idle loops skip ahead).
    pub fn cycles_to_timer(&self) -> u32 {
        let d = (self.cp0[COMPARE] as u32).wrapping_sub(self.cp0[COUNT] as u32);
        d.saturating_mul(2).max(2)
    }

    fn irq_pending(&self, bus: &impl Bus) -> bool {
        let st = self.cp0[STATUS];
        if st & 1 == 0 || st & 6 != 0 { return false; }
        let mut ip = self.cp0[CAUSE] & 0xFF00;
        if bus.rcp_irq() { ip |= 0x400; }
        (ip & st & 0xFF00) != 0
    }

    #[inline]
    fn branch(&mut self, cond: bool, target: u32) {
        self.branched = true;
        if cond { self.target = Some(target); }
    }
    #[inline]
    fn branch_likely(&mut self, cond: bool, target: u32) {
        if cond { self.branched = true; self.target = Some(target); } else { self.skip = true; }
    }

    /// Run instructions for about `budget` cycles. Stops early on an idle loop.
    pub fn run(&mut self, bus: &mut impl Bus, budget: u32) -> u32 {
        let mut done = 0;
        self.check_irq = true;
        let mut done = 0;
        while done < budget {
            // interrupts can only become due at the start of a slice, after an I/O store, a
            // system-coprocessor instruction or an exception, so only look then
            if self.check_irq {
                // the RCP interrupt line shows up as IP2 in Cause
                if bus.rcp_irq() { self.cp0[CAUSE] |= 0x400; } else { self.cp0[CAUSE] &= !0x400; }
                if self.irq_pending(bus) {
                    if self.in_delay { /* look again after the delay slot */ } else {
                        self.check_irq = false;
                        self.exception(EXC_INT, false);
                    }
                } else { self.check_irq = false; }
            }
            let pc = self.pc;
            self.exc_taken = false;
            let instr = if pc >> 30 == 2 {
                if pc & 3 != 0 { self.fault(Fault::Addr(pc, false)); done += 1; self.pending += 1; continue; }
                bus.read32(pc & 0x1FFF_FFFF)
            } else {
                match self.translate(pc, false) {
                    Ok(p) => bus.read32(p),
                    Err(e) => { self.fault(e); done += 1; self.pending += 1; continue; }
                }
            };
            self.branched = false;
            self.target = None;
            self.skip = false;
            #[cfg(not(target_arch = "wasm32"))]
            if self.executed >= self.trace.0 && self.executed < self.trace.0 + self.trace.1 {
                eprintln!("{:08X} {:08X} at={:08X} v0={:08X} a0={:08X} a1={:08X} t0={:08X} t1={:08X} sp={:08X} ra={:08X} st={:X}", pc, instr, self.r[1] as u32, self.r[2] as u32, self.r[4] as u32, self.r[5] as u32, self.r[8] as u32, self.r[9] as u32, self.r[29] as u32, self.r[31] as u32, self.cp0[STATUS]);
            }
            self.executed += 1;
            self.cur_instr = instr;
            let c = self.exec(bus, instr, pc);
            if !self.exc_taken {
                if self.skip {
                    self.pc = self.next_pc.wrapping_add(4);
                    self.next_pc = self.pc.wrapping_add(4);
                    self.in_delay = false;
                } else {
                    self.pc = self.next_pc;
                    self.next_pc = match self.target { Some(t) => t, None => self.pc.wrapping_add(4) };
                    self.in_delay = self.branched;
                }
            }
            done += c;
            self.pending += c;
            self.cycles += c as u64;
            if self.idle_hint { self.idle_hint = false; self.idle_hits += 1; break; }
        }
        self.flush_timer();
        done
    }

    fn exec(&mut self, bus: &mut impl Bus, i: u32, pc: u32) -> u32 {
        let op = i >> 26;
        let rs = ((i >> 21) & 31) as usize;
        let rt = ((i >> 16) & 31) as usize;
        let rd = ((i >> 11) & 31) as usize;
        let sa = (i >> 6) & 31;
        let imm = i & 0xFFFF;
        let simm = se16(imm);
        macro_rules! set { ($reg:expr, $v:expr) => { { let v = $v; if $reg != 0 { self.r[$reg] = v; } } } }
        let addr = (self.r[rs] as u32).wrapping_add(simm as u32);
        match op {
            0x00 => return self.special(bus, i, pc, rs, rt, rd, sa),
            0x01 => {
                let v = self.r[rs] as i64;
                let target = pc.wrapping_add(4).wrapping_add((simm << 2) as u32);
                match rt {
                    0x00 => self.branch(v < 0, target),
                    0x01 => self.branch(v >= 0, target),
                    0x02 => self.branch_likely(v < 0, target),
                    0x03 => self.branch_likely(v >= 0, target),
                    0x10 => { self.r[31] = se32(pc.wrapping_add(8)); self.branch(v < 0, target) }
                    0x11 => {
                        self.r[31] = se32(pc.wrapping_add(8));
                        // "bgezal $zero, x" in an endless loop with the target being itself is a
                        // common idle loop; nothing to do here
                        self.branch(v >= 0, target)
                    }
                    0x12 => { self.r[31] = se32(pc.wrapping_add(8)); self.branch_likely(v < 0, target) }
                    0x13 => { self.r[31] = se32(pc.wrapping_add(8)); self.branch_likely(v >= 0, target) }
                    0x08..=0x0E => {
                        let s = self.r[rs] as i64;
                        let t = simm as i64;
                        let trap = match rt { 0x08 => s >= t, 0x09 => (s as u64) >= (t as u64), 0x0A => s < t, 0x0B => (s as u64) < (t as u64), 0x0C => s == t, _ => s != t };
                        if trap { self.exception(EXC_TR, false); }
                    }
                    _ => { self.exception(EXC_RI, false); }
                }
            }
            0x02 | 0x03 => {
                let target = (pc.wrapping_add(4) & 0xF000_0000) | ((i & 0x03FF_FFFF) << 2);
                if op == 0x03 { self.r[31] = se32(pc.wrapping_add(8)); }
                // a jump to itself is an idle loop: let time pass
                if target == pc { self.idle_hint = true; }
                self.branch(true, target);
            }
            0x04..=0x07 | 0x14..=0x17 => {
                let s = self.r[rs];
                let t = self.r[rt];
                let target = pc.wrapping_add(4).wrapping_add((simm << 2) as u32);
                let cond = match op & 3 { 0 => s == t, 1 => s != t, 2 => (s as i64) <= 0, _ => (s as i64) > 0 };
                if cond && target == pc && op & 3 == 0 && !self.in_delay {
                    // "b ." (with a nop in the delay slot) waits for an interrupt
                    if bus.read32(self.phys_quiet(pc.wrapping_add(4))) == 0 { self.idle_hint = true; }
                }
                if op >= 0x14 { self.branch_likely(cond, target) } else { self.branch(cond, target) }
            }
            0x08 | 0x18 => {
                let (r, ov) = if op == 0x08 {
                    let (r, o) = (self.r[rs] as i32).overflowing_add(simm as i32);
                    (r as i64 as u64, o)
                } else {
                    let (r, o) = (self.r[rs] as i64).overflowing_add(simm as i64);
                    (r as u64, o)
                };
                if ov { self.exception(EXC_OV, false); } else { set!(rt, r) }
            }
            0x09 => set!(rt, se32((self.r[rs] as u32).wrapping_add(simm as u32))),
            0x19 => set!(rt, self.r[rs].wrapping_add(simm)),
            0x0A => set!(rt, ((self.r[rs] as i64) < simm as i64) as u64),
            0x0B => set!(rt, (self.r[rs] < simm) as u64),
            0x0C => set!(rt, self.r[rs] & imm as u64),
            0x0D => set!(rt, self.r[rs] | imm as u64),
            0x0E => set!(rt, self.r[rs] ^ imm as u64),
            0x0F => set!(rt, se32(imm << 16)),
            0x10 => return self.cop0(bus, i, pc, rt, rd),
            0x11 => {
                if self.cp0[STATUS] & (1 << 29) == 0 { self.cop_unusable(1); return 1; }
                return self.cop1(i, pc);
            }
            0x12 => { if self.cp0[STATUS] & (1 << 30) == 0 { self.cop_unusable(2); } }
            // ---- loads
            0x20 => { if let Some(v) = self.ld_addr(addr, 1).map(|p| bus.read8(p)) { set!(rt, v as i8 as i64 as u64) } }
            0x24 => { if let Some(v) = self.ld_addr(addr, 1).map(|p| bus.read8(p)) { set!(rt, v as u64) } }
            0x21 => { if let Some(v) = self.ld_addr(addr, 2).map(|p| bus.read16(p)) { set!(rt, v as i16 as i64 as u64) } }
            0x25 => { if let Some(v) = self.ld_addr(addr, 2).map(|p| bus.read16(p)) { set!(rt, v as u64) } }
            0x23 => { if let Some(v) = self.ld_addr(addr, 4).map(|p| bus.read32(p)) { set!(rt, se32(v)) } }
            0x27 => { if let Some(v) = self.ld_addr(addr, 4).map(|p| bus.read32(p)) { set!(rt, v as u64) } }
            0x37 => { if let Some(v) = self.ld_addr(addr, 8).map(|p| bus.read64(p)) { set!(rt, v) } }
            0x30 => {
                                if let Some(v) = self.ld_addr(addr, 4).map(|p| bus.read32(p)) {
                                        self.ll_bit = true;
                    self.cp0[LLADDR] = (self.phys_quiet(addr) >> 4) as u64;
                    set!(rt, se32(v))
                }
            }
            0x34 => {
                                if let Some(v) = self.ld_addr(addr, 8).map(|p| bus.read64(p)) { self.ll_bit = true; set!(rt, v) }
            }
            0x22 | 0x26 => {
                // LWL / LWR
                                let al = addr & !3;
                if let Some(w) = self.ld_addr(al, 4).map(|p| bus.read32(p)) {
                                        let sh = (addr & 3) * 8;
                    let old = self.r[rt] as u32;
                    let v = if op == 0x22 {
                        (w << sh) | (old & ((1u64 << sh) - 1) as u32)
                    } else {
                        let sh2 = 24 - sh;
                        (w >> sh2) | if sh2 == 0 { 0 } else { old & !(u32::MAX >> sh2) }
                    };
                    set!(rt, se32(v))
                }
            }
            0x1A | 0x1B => {
                // LDL / LDR
                                let al = addr & !7;
                if let Some(w) = self.ld_addr(al, 8).map(|p| bus.read64(p)) {
                                        let sh = (addr & 7) * 8;
                    let old = self.r[rt];
                    let v = if op == 0x1A {
                        (w << sh) | if sh == 0 { 0 } else { old & ((1u64 << sh) - 1) }
                    } else {
                        let sh2 = 56 - sh;
                        (w >> sh2) | if sh2 == 0 { 0 } else { old & !(u64::MAX >> sh2) }
                    };
                    set!(rt, v)
                }
            }
            // ---- stores
            0x28 => { let v = self.r[rt] as u8; self.st_addr(addr, 1).map(|p| bus.write8(p, v)).is_some(); }
            0x29 => { let v = self.r[rt] as u16; self.st_addr(addr, 2).map(|p| bus.write16(p, v)).is_some(); }
            0x2B => { let v = self.r[rt] as u32; self.st_addr(addr, 4).map(|p| bus.write32(p, v)).is_some(); }
            0x3F => { let v = self.r[rt]; self.st_addr(addr, 8).map(|p| bus.write64(p, v)).is_some(); }
            0x38 => {
                                if self.ll_bit {
                    let v = self.r[rt] as u32;
                    if self.st_addr(addr, 4).map(|p| bus.write32(p, v)).is_some() { set!(rt, 1) }
                } else { set!(rt, 0) }
            }
            0x3C => {
                                if self.ll_bit {
                    let v = self.r[rt];
                    if self.st_addr(addr, 8).map(|p| bus.write64(p, v)).is_some() { set!(rt, 1) }
                } else { set!(rt, 0) }
            }
            0x2A | 0x2E => {
                // SWL / SWR
                                let al = addr & !3;
                if let Some(w) = self.ld_addr(al, 4).map(|p| bus.read32(p)) {
                    let sh = (addr & 3) * 8;
                    let v = self.r[rt] as u32;
                    let nw = if op == 0x2A {
                        (w & !(u32::MAX >> sh)) | (v >> sh)
                    } else {
                        let sh2 = 24 - sh;
                        (w & if sh2 == 0 { 0 } else { u32::MAX >> (32 - sh2) }) | (v << sh2)
                    };
                    self.st_addr(al, 4).map(|p| bus.write32(p, nw)).is_some();
                }
            }
            0x2C | 0x2D => {
                // SDL / SDR
                                let al = addr & !7;
                if let Some(w) = self.ld_addr(al, 8).map(|p| bus.read64(p)) {
                    let sh = (addr & 7) * 8;
                    let v = self.r[rt];
                    let nw = if op == 0x2C {
                        (w & if sh == 0 { 0 } else { !(u64::MAX >> sh) }) | (v >> sh)
                    } else {
                        let sh2 = 56 - sh;
                        (w & if sh2 == 0 { 0 } else { u64::MAX >> (64 - sh2) }) | (v << sh2)
                    };
                    self.st_addr(al, 8).map(|p| bus.write64(p, nw)).is_some();
                }
            }
            0x2F => {} // CACHE
            // ---- FPU loads / stores
            0x31 | 0x35 | 0x39 | 0x3D => {
                if self.cp0[STATUS] & (1 << 29) == 0 { self.cop_unusable(1); return 1; }
                                match op {
                    0x31 => if let Some(v) = self.ld_addr(addr, 4).map(|p| bus.read32(p)) { self.set_fs(rt, v) },
                    0x35 => if let Some(v) = self.ld_addr(addr, 8).map(|p| bus.read64(p)) { self.set_fd(rt, v) },
                    0x39 => { let v = self.get_fs(rt); self.st_addr(addr, 4).map(|p| bus.write32(p, v)).is_some(); }
                    _ => { let v = self.get_fd(rt); self.st_addr(addr, 8).map(|p| bus.write64(p, v)).is_some(); }
                }
            }
            _ => { self.exception(EXC_RI, false); }
        }
        1
    }

    fn phys_quiet(&self, va: u32) -> u32 { self.translate(va, false).unwrap_or(0) }

    fn special(&mut self, bus: &mut impl Bus, i: u32, pc: u32, rs: usize, rt: usize, rd: usize, sa: u32) -> u32 {
        macro_rules! set { ($reg:expr, $v:expr) => { { let v = $v; if $reg != 0 { self.r[$reg] = v; } } } }
        let s = self.r[rs];
        let t = self.r[rt];
        match i & 0x3F {
            0x00 => set!(rd, se32((t as u32) << sa)),
            0x02 => set!(rd, se32((t as u32) >> sa)),
            0x03 => set!(rd, se32(((t as u32 as i32) >> sa) as u32)),
            0x04 => set!(rd, se32((t as u32) << (s & 31))),
            0x06 => set!(rd, se32((t as u32) >> (s & 31))),
            0x07 => set!(rd, se32(((t as u32 as i32) >> (s & 31)) as u32)),
            0x08 => { let target = s as u32; self.branch(true, target) }
            0x09 => { let target = s as u32; set!(rd, se32(pc.wrapping_add(8))); self.branch(true, target) }
            0x0C => { self.exception(EXC_SYS, false) }
            0x0D => { self.exception(EXC_BP, false) }
            0x0F => {} // SYNC
            0x10 => set!(rd, self.hi),
            0x11 => self.hi = s,
            0x12 => set!(rd, self.lo),
            0x13 => self.lo = s,
            0x14 => set!(rd, t << (s & 63)),
            0x16 => set!(rd, t >> (s & 63)),
            0x17 => set!(rd, ((t as i64) >> (s & 63)) as u64),
            0x18 => {
                let r = (s as i32 as i64) * (t as i32 as i64);
                self.lo = se32(r as u32);
                self.hi = se32((r >> 32) as u32);
                return 5;
            }
            0x19 => {
                let r = (s as u32 as u64) * (t as u32 as u64);
                self.lo = se32(r as u32);
                self.hi = se32((r >> 32) as u32);
                return 5;
            }
            0x1A => {
                let (n, d) = (s as i32, t as i32);
                if d == 0 {
                    self.lo = if n < 0 { 1 } else { u64::MAX };
                    self.hi = se32(n as u32);
                } else if n == i32::MIN && d == -1 {
                    self.lo = se32(n as u32);
                    self.hi = 0;
                } else {
                    self.lo = se32((n / d) as u32);
                    self.hi = se32((n % d) as u32);
                }
                return 37;
            }
            0x1B => {
                let (n, d) = (s as u32, t as u32);
                if d == 0 { self.lo = u64::MAX; self.hi = se32(n); } else { self.lo = se32(n / d); self.hi = se32(n % d); }
                return 37;
            }
            0x1C => {
                let r = (s as i64 as i128) * (t as i64 as i128);
                self.lo = r as u64;
                self.hi = (r >> 64) as u64;
                return 8;
            }
            0x1D => {
                let r = (s as u128) * (t as u128);
                self.lo = r as u64;
                self.hi = (r >> 64) as u64;
                return 8;
            }
            0x1E => {
                let (n, d) = (s as i64, t as i64);
                if d == 0 { self.lo = if n < 0 { 1 } else { u64::MAX }; self.hi = n as u64; }
                else if n == i64::MIN && d == -1 { self.lo = n as u64; self.hi = 0; }
                else { self.lo = (n / d) as u64; self.hi = (n % d) as u64; }
                return 69;
            }
            0x1F => {
                if t == 0 { self.lo = u64::MAX; self.hi = s; } else { self.lo = s / t; self.hi = s % t; }
                return 69;
            }
            0x20 => {
                let (r, o) = (s as i32).overflowing_add(t as i32);
                if o { self.exception(EXC_OV, false) } else { set!(rd, r as i64 as u64) }
            }
            0x21 => set!(rd, se32((s as u32).wrapping_add(t as u32))),
            0x22 => {
                let (r, o) = (s as i32).overflowing_sub(t as i32);
                if o { self.exception(EXC_OV, false) } else { set!(rd, r as i64 as u64) }
            }
            0x23 => set!(rd, se32((s as u32).wrapping_sub(t as u32))),
            0x24 => set!(rd, s & t),
            0x25 => set!(rd, s | t),
            0x26 => set!(rd, s ^ t),
            0x27 => set!(rd, !(s | t)),
            0x2A => set!(rd, ((s as i64) < (t as i64)) as u64),
            0x2B => set!(rd, (s < t) as u64),
            0x2C => {
                let (r, o) = (s as i64).overflowing_add(t as i64);
                if o { self.exception(EXC_OV, false) } else { set!(rd, r as u64) }
            }
            0x2D => set!(rd, s.wrapping_add(t)),
            0x2E => {
                let (r, o) = (s as i64).overflowing_sub(t as i64);
                if o { self.exception(EXC_OV, false) } else { set!(rd, r as u64) }
            }
            0x2F => set!(rd, s.wrapping_sub(t)),
            0x30..=0x36 => {
                let (a, b) = (s as i64, t as i64);
                let trap = match i & 0x3F { 0x30 => a >= b, 0x31 => s >= t, 0x32 => a < b, 0x33 => s < t, 0x34 => a == b, _ => a != b };
                if trap { self.exception(EXC_TR, false) }
            }
            0x38 => set!(rd, t << sa),
            0x3A => set!(rd, t >> sa),
            0x3B => set!(rd, ((t as i64) >> sa) as u64),
            0x3C => set!(rd, t << (sa + 32)),
            0x3E => set!(rd, t >> (sa + 32)),
            0x3F => set!(rd, ((t as i64) >> (sa + 32)) as u64),
            _ => { self.exception(EXC_RI, false) }
        }
        let _ = bus;
        1
    }

    #[inline(never)]
    fn cop0(&mut self, bus: &mut impl Bus, i: u32, pc: u32, rt: usize, rd: usize) -> u32 {
        self.check_irq = true;
        let _ = bus;
        let kernel = self.cp0[STATUS] & 0x1E == 0 || self.cp0[STATUS] & 6 != 0;
        if !kernel && self.cp0[STATUS] & (1 << 28) == 0 { self.cop_unusable(0); return 1; }
        match (i >> 21) & 31 {
            0x00 => { let v = self.read_cp0(rd); if rt != 0 { self.r[rt] = se32(v as u32); } }
            0x01 => { let v = self.read_cp0(rd); if rt != 0 { self.r[rt] = v; } }
            0x04 | 0x05 => { let v = self.r[rt]; self.write_cp0(rd, if (i >> 21) & 31 == 4 { se32(v as u32) } else { v }); }
            0x10..=0x1F => match i & 0x3F {
                0x01 => {
                    // TLBR
                    let e = self.tlb[(self.cp0[INDEX] & 31) as usize];
                    self.cp0[PAGEMASK] = e.mask as u64;
                    self.cp0[ENTRYHI] = se32(e.vpn2) & !0x1FFF | e.asid as u64;
                    self.cp0[ENTRYLO0] = (e.lo[0] | e.global as u32) as u64;
                    self.cp0[ENTRYLO1] = (e.lo[1] | e.global as u32) as u64;
                }
                0x02 => { let n = (self.cp0[INDEX] & 31) as usize; self.write_tlb(n) }
                0x06 => { let n = (self.cp0[RANDOM] & 31) as usize; self.write_tlb(n) }
                0x08 => {
                    // TLBP
                    let hi = self.cp0[ENTRYHI] as u32;
                    let asid = (hi & 0xFF) as u8;
                    self.cp0[INDEX] = 0x8000_0000;
                    for (n, e) in self.tlb.iter().enumerate() {
                        let m = !(e.mask | 0x1FFF);
                        if (hi & m) == (e.vpn2 & m) && (e.global || e.asid == asid) { self.cp0[INDEX] = n as u64; break; }
                    }
                }
                0x18 => {
                    // ERET
                    if self.cp0[STATUS] & 4 != 0 {
                        self.jump(self.cp0[ERROREPC] as u32);
                        self.cp0[STATUS] &= !4;
                    } else {
                        self.jump(self.cp0[EPC] as u32);
                        self.cp0[STATUS] &= !2;
                    }
                    self.ll_bit = false;
                    self.in_delay = false;
                }
                _ => {}
            },
            _ => {}
        }
        1
    }

    #[inline(never)]
    fn write_tlb(&mut self, n: usize) {
        let mask = (self.cp0[PAGEMASK] as u32) & 0x01FF_E000;
        let hi = self.cp0[ENTRYHI] as u32;
        let lo0 = self.cp0[ENTRYLO0] as u32;
        let lo1 = self.cp0[ENTRYLO1] as u32;
        self.tlb[n] = TlbEntry {
            mask,
            vpn2: hi & !(mask | 0x1FFF),
            asid: (hi & 0xFF) as u8,
            global: lo0 & lo1 & 1 != 0,
            lo: [lo0 & 0x03FF_FFFE, lo1 & 0x03FF_FFFE],
        };
    }

    fn read_cp0(&mut self, n: usize) -> u64 {
        if n == COUNT || n == CAUSE { self.flush_timer(); }
        match n {
            RANDOM => {
                // decremented on each read between WIRED and 31 (good enough for games)
                let wired = (self.cp0[WIRED] & 31) as u64;
                let r = self.cp0[RANDOM];
                self.cp0[RANDOM] = if r <= wired { 31 } else { r - 1 };
                r
            }
            _ => self.cp0[n],
        }
    }

    fn write_cp0(&mut self, n: usize, v: u64) {
        if n == COUNT || n == COMPARE { self.flush_timer(); }
        match n {
            INDEX => self.cp0[n] = (self.cp0[n] & 0x8000_0000) | (v & 0x3F),
            RANDOM | BADVADDR | PRID => {}
            WIRED => { self.cp0[n] = v & 0x3F; self.cp0[RANDOM] = 31; }
            COUNT => self.cp0[n] = v & 0xFFFF_FFFF,
            COMPARE => { self.cp0[n] = v & 0xFFFF_FFFF; self.cp0[CAUSE] &= !0x8000; }
            CAUSE => self.cp0[n] = (self.cp0[n] & !0x300) | (v & 0x300),
            ENTRYHI => self.cp0[n] = v & 0xC000_00FF_FFFF_E0FF,
            PAGEMASK => self.cp0[n] = v & 0x01FF_E000,
            STATUS => self.cp0[n] = v & 0xFF57_FFFF,
            _ => self.cp0[n] = v,
        }
    }

    // ------------------------------------------------------------------ FPU
    fn fr(&self) -> bool { self.cp0[STATUS] & (1 << 26) != 0 }
    fn get_fs(&self, n: usize) -> u32 {
        if self.fr() { self.f[n] as u32 } else if n & 1 == 0 { self.f[n] as u32 } else { (self.f[n & !1] >> 32) as u32 }
    }
    fn set_fs(&mut self, n: usize, v: u32) {
        if self.fr() || n & 1 == 0 {
            self.f[n] = (self.f[n] & 0xFFFF_FFFF_0000_0000) | v as u64;
        } else {
            let e = n & !1;
            self.f[e] = (self.f[e] & 0xFFFF_FFFF) | (v as u64) << 32;
        }
    }
    fn get_fd(&self, n: usize) -> u64 { if self.fr() { self.f[n] } else { self.f[n & !1] } }
    fn set_fd(&mut self, n: usize, v: u64) { if self.fr() { self.f[n] = v } else { self.f[n & !1] = v } }
    fn fsf(&self, n: usize) -> f32 { f32::from_bits(self.get_fs(n)) }
    fn fdf(&self, n: usize) -> f64 { f64::from_bits(self.get_fd(n)) }

    fn round_mode(&self, v: f64) -> f64 {
        match self.fcr31 & 3 { 0 => v.round_ties_even(), 1 => v.trunc(), 2 => v.ceil(), _ => v.floor() }
    }

    #[inline(never)]
    fn cop1(&mut self, i: u32, pc: u32) -> u32 {
        let fmt = (i >> 21) & 31;
        let ft = ((i >> 16) & 31) as usize;
        let fs = ((i >> 11) & 31) as usize;
        let fd = ((i >> 6) & 31) as usize;
        let rt = ft;
        match fmt {
            0x00 => { if rt != 0 { self.r[rt] = se32(self.get_fs(fs)); } return 1; }
            0x01 => { if rt != 0 { self.r[rt] = self.get_fd(fs); } return 1; }
            0x02 => { if rt != 0 { self.r[rt] = se32(if fs == 31 { self.fcr31 } else if fs == 0 { 0x0A00 } else { 0 }); } return 1; }
            0x04 => { let v = self.r[rt] as u32; self.set_fs(fs, v); return 1; }
            0x05 => { let v = self.r[rt]; self.set_fd(fs, v); return 1; }
            0x06 => { if fs == 31 { self.fcr31 = self.r[rt] as u32 & 0x0183_FFFF; } return 1; }
            0x08 => {
                let c = self.fcr31 & (1 << 23) != 0;
                let simm = se16(i & 0xFFFF);
                let target = pc.wrapping_add(4).wrapping_add((simm << 2) as u32);
                match (i >> 16) & 3 {
                    0 => self.branch(!c, target),
                    1 => self.branch(c, target),
                    2 => self.branch_likely(!c, target),
                    _ => self.branch_likely(c, target),
                }
                return 1;
            }
            _ => {}
        }
        let func = i & 0x3F;
        match fmt {
            0x10 => {
                // single
                let a = self.fsf(fs);
                let b = self.fsf(ft);
                match func {
                    0x00 => { let v = a + b; self.set_fs(fd, v.to_bits()) }
                    0x01 => { let v = a - b; self.set_fs(fd, v.to_bits()) }
                    0x02 => { let v = a * b; self.set_fs(fd, v.to_bits()) }
                    0x03 => { let v = a / b; self.set_fs(fd, v.to_bits()); return 29; }
                    0x04 => { let v = a.sqrt(); self.set_fs(fd, v.to_bits()); return 29; }
                    0x05 => self.set_fs(fd, a.abs().to_bits()),
                    0x06 => self.set_fs(fd, a.to_bits()),
                    0x07 => self.set_fs(fd, (-a).to_bits()),
                    0x08..=0x0B | 0x0C..=0x0F | 0x24 | 0x25 => self.to_int(func, a as f64, fd),
                    0x21 => self.set_fd(fd, (a as f64).to_bits()),
                    0x30..=0x3F => self.fcmp(func, a as f64, b as f64),
                    _ => {}
                }
            }
            0x11 => {
                let a = self.fdf(fs);
                let b = self.fdf(ft);
                match func {
                    0x00 => self.set_fd(fd, (a + b).to_bits()),
                    0x01 => self.set_fd(fd, (a - b).to_bits()),
                    0x02 => self.set_fd(fd, (a * b).to_bits()),
                    0x03 => { self.set_fd(fd, (a / b).to_bits()); return 58; }
                    0x04 => { self.set_fd(fd, a.sqrt().to_bits()); return 58; }
                    0x05 => self.set_fd(fd, a.abs().to_bits()),
                    0x06 => self.set_fd(fd, a.to_bits()),
                    0x07 => self.set_fd(fd, (-a).to_bits()),
                    0x08..=0x0B | 0x0C..=0x0F | 0x24 | 0x25 => self.to_int(func, a, fd),
                    0x20 => self.set_fs(fd, (a as f32).to_bits()),
                    0x30..=0x3F => self.fcmp(func, a, b),
                    _ => {}
                }
            }
            0x14 => {
                let w = self.get_fs(fs) as i32;
                match func { 0x20 => self.set_fs(fd, (w as f32).to_bits()), 0x21 => self.set_fd(fd, (w as f64).to_bits()), _ => {} }
            }
            0x15 => {
                let l = self.get_fd(fs) as i64;
                match func { 0x20 => self.set_fs(fd, (l as f32).to_bits()), 0x21 => self.set_fd(fd, (l as f64).to_bits()), _ => {} }
            }
            _ => {}
        }
        1
    }

    fn to_int(&mut self, func: u32, v: f64, fd: usize) {
        let r = match func & 3 { 0 => v.round_ties_even(), 1 => v.trunc(), 2 => v.ceil(), _ => v.floor() };
        let r = if func >= 0x24 { self.round_mode(v) } else { r };
        let long = func < 0x0C || func == 0x25;
        if long { self.set_fd(fd, r as i64 as u64) } else { self.set_fs(fd, r as i32 as u32) }
    }

    fn fcmp(&mut self, func: u32, a: f64, b: f64) {
        let unordered = a.is_nan() || b.is_nan();
        let c = func & 0xF;
        let r = ((c & 1 != 0) && unordered) || ((c & 2 != 0) && a == b) || ((c & 4 != 0) && a < b);
        if r { self.fcr31 |= 1 << 23 } else { self.fcr31 &= !(1 << 23) }
    }
}

// The load / store helpers take a trait object so one closure type works for any bus.
pub trait BusDyn {
    fn r8(&mut self, p: u32) -> u8;
    fn r16(&mut self, p: u32) -> u16;
    fn r32(&mut self, p: u32) -> u32;
    fn r64(&mut self, p: u32) -> u64;
    fn w8(&mut self, p: u32, v: u8);
    fn w16(&mut self, p: u32, v: u16);
    fn w32(&mut self, p: u32, v: u32);
    fn w64(&mut self, p: u32, v: u64);
}
struct BusWrap<'a, B: Bus>(&'a mut B);
impl<B: Bus> BusDyn for BusWrap<'_, B> {
    fn r8(&mut self, p: u32) -> u8 { self.0.read8(p) }
    fn r16(&mut self, p: u32) -> u16 { self.0.read16(p) }
    fn r32(&mut self, p: u32) -> u32 { self.0.read32(p) }
    fn r64(&mut self, p: u32) -> u64 { self.0.read64(p) }
    fn w8(&mut self, p: u32, v: u8) { self.0.write8(p, v) }
    fn w16(&mut self, p: u32, v: u16) { self.0.write16(p, v) }
    fn w32(&mut self, p: u32, v: u32) { self.0.write32(p, v) }
    fn w64(&mut self, p: u32, v: u64) { self.0.write64(p, v) }
}

#[cfg(test)]
mod bench {
    use super::*;
    struct B { ram: Vec<u8> }
    impl Bus for B {
        fn read8(&mut self, p: u32) -> u8 { self.ram[p as usize & 0xFFFFF] }
        fn read16(&mut self, p: u32) -> u16 { let a = p as usize & 0xFFFFE; u16::from_be_bytes([self.ram[a], self.ram[a + 1]]) }
        fn read32(&mut self, p: u32) -> u32 { let a = p as usize & 0xFFFFC; u32::from_be_bytes(self.ram[a..a + 4].try_into().unwrap()) }
        fn write8(&mut self, p: u32, v: u8) { self.ram[p as usize & 0xFFFFF] = v; }
        fn write16(&mut self, p: u32, v: u16) { let a = p as usize & 0xFFFFE; self.ram[a..a + 2].copy_from_slice(&v.to_be_bytes()); }
        fn write32(&mut self, p: u32, v: u32) { let a = p as usize & 0xFFFFC; self.ram[a..a + 4].copy_from_slice(&v.to_be_bytes()); }
        fn rcp_irq(&self) -> bool { false }
    }
    fn run_loop(body: &[u32], name: &str) {
        let mut b = B { ram: vec![0; 0x100000] };
        // body repeated, then "j start" + nop
        let mut a = 0x1000usize;
        for _ in 0..200 { for &w in body { b.ram[a..a + 4].copy_from_slice(&w.to_be_bytes()); a += 4; } }
        let j = 0x0800_0000 | (0x8000_1000u32 >> 2 & 0x03FF_FFFF);
        b.ram[a..a + 4].copy_from_slice(&j.to_be_bytes());
        let mut c = Cpu::new();
        c.cp0[STATUS] = 0x3400_0000;
        c.jump(0x8000_1000);
        c.r[4] = 0xFFFF_FFFF_8008_0000;
        let t = std::time::Instant::now();
        let mut done = 0u64;
        while done < 30_000_000 { done += c.run(&mut b, 100_000) as u64; }
        println!("{name:10} {:.2} ns/instr", t.elapsed().as_nanos() as f64 / done as f64);
    }
    #[test]
    #[ignore]
    fn cpu_speed() {
        run_loop(&[0x2508_0001], "addiu");          // addiu t0, t0, 1
        run_loop(&[0x8C85_0010], "lw");             // lw a1, 16(a0)
        run_loop(&[0xAC85_0010], "sw");             // sw a1, 16(a0)
        run_loop(&[0x1000_0001, 0x0000_0000], "b+nop"); // b +1; nop
    }
}
