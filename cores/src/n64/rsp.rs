//! RSP: the N64's signal processor. A 32-bit MIPS core with 4 KB of data and 4 KB of
//! instruction memory, plus a vector unit (32 registers of 8 x 16-bit lanes, 48-bit
//! accumulators). Games load their own graphics / audio programs ("microcode") into it.

pub trait RspBus {
    /// DMEM (0x000-0xFFF) followed by IMEM (0x1000-0x1FFF).
    fn spmem(&mut self) -> &mut [u8];
    fn cop0_read(&mut self, r: usize) -> u32;
    fn cop0_write(&mut self, r: usize, v: u32);
    fn halted(&self) -> bool;
    /// BREAK: stop, set the "broke" flag, raise the interrupt if asked to.
    fn do_break(&mut self);
    /// IMEM was written since the last call (the RSP keeps a decoded copy).
    fn take_imem_dirty(&mut self) -> bool { true }
}

#[derive(Clone, Copy, Default)]
struct V([u16; 8]);
impl V {
    #[inline] fn byte(&self, i: usize) -> u8 { let l = self.0[(i >> 1) & 7]; if i & 1 == 0 { (l >> 8) as u8 } else { l as u8 } }
    #[inline] fn set_byte(&mut self, i: usize, v: u8) {
        let l = &mut self.0[(i >> 1) & 7];
        *l = if i & 1 == 0 { (*l & 0x00FF) | (v as u16) << 8 } else { (*l & 0xFF00) | v as u16 };
    }
}

pub struct Rsp {
    r: [u32; 32],
    vr: [V; 32],
    acc_hm: [i32; 8], // accumulator bits 47..16 (signed)
    acc_lo: [i32; 8], // accumulator bits 15..0
    vco: u16,
    vcc: u16,
    vce: u8,
    div_in: i32,
    div_out: i32,
    div_dp: bool,
    pub pc: u32,
    next_pc: u32,
    target: Option<u32>,
    rcp_rom: [u16; 512],
    rsq_rom: [u16; 512],
    trace: bool,
    icache: Vec<u32>,
}

#[inline] fn sext48(v: i64) -> i64 { (v << 16) >> 16 }
#[inline] fn sclamp(acc: i64) -> u16 { (acc >> 16).clamp(-32768, 32767) as u16 }
#[inline] fn uclamp(acc: i64) -> u16 { let v = acc >> 16; if v > 32767 { 0xFFFF } else { v.max(0) as u16 } }
#[inline] fn lclamp(acc: i64) -> u16 {
    let v = acc >> 16;
    if v < -32768 { 0x0000 } else if v > 32767 { 0xFFFF } else { acc as u16 }
}

impl Rsp {
    pub fn new() -> Self {
        let mut rcp_rom = [0u16; 512];
        let mut rsq_rom = [0u16; 512];
        for i in 0..512u64 {
            rcp_rom[i as usize] = ((((1u64 << 34) / (i + 512)) + 1) >> 8) as u16;
            let a = (i + 512) >> (i & 1);
            let mut b: u64 = 1 << 17;
            while a * (b + 1) * (b + 1) < (1u64 << 44) { b += 1; }
            rsq_rom[i as usize] = (b >> 1) as u16;
        }
        Rsp { r: [0; 32], vr: [V::default(); 32], acc_hm: [0; 8], acc_lo: [0; 8], vco: 0, vcc: 0, vce: 0, div_in: 0, div_out: 0, div_dp: false,
            pc: 0, next_pc: 4, target: None, rcp_rom, rsq_rom, trace: Self::trace_on(), icache: vec![0; 1024] }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn trace_on() -> bool { std::env::var_os("N64_RSP_TRACE").is_some() }
    #[cfg(target_arch = "wasm32")]
    fn trace_on() -> bool { false }

    /// What the boot code leaves in the RSP: games on CIC-6105 cartridges check for it.
    pub fn after_boot(&mut self) { self.r[4] = 0x03A0_4820; self.r[5] = 0x4_E000; self.r[6] = 0x2529_0004; self.r[11] = 0x3D8; }

    fn reload_icache(&mut self, bus: &mut impl RspBus) {
        let m = bus.spmem();
        for (k, w) in self.icache.iter_mut().enumerate() { let a = 0x1000 + k * 4; *w = u32::from_be_bytes([m[a], m[a + 1], m[a + 2], m[a + 3]]); }
    }

    pub fn set_pc(&mut self, pc: u32) { self.pc = pc & 0xFFC; self.next_pc = (self.pc + 4) & 0xFFC; self.target = None; }

    #[inline] fn dm8(m: &[u8], a: u32) -> u8 { m[(a & 0xFFF) as usize] }
    #[inline] fn dw8(m: &mut [u8], a: u32, v: u8) { m[(a & 0xFFF) as usize] = v; }

    #[inline]
    fn el(e: u32, i: usize) -> usize { EL[e as usize & 15][i & 7] as usize }

    /// Run until halted or `cycles` instructions have executed.
    pub fn run(&mut self, bus: &mut impl RspBus, cycles: u32) -> u32 {
        let mut n = 0;
        if bus.halted() { return 0; }
        if bus.take_imem_dirty() { self.reload_icache(bus); }
        while n < cycles {
            let pc = self.pc;
            let i = self.icache[(pc as usize >> 2) & 1023];
            #[cfg(not(target_arch = "wasm32"))]
            if self.trace { eprintln!("RSP {:03X} {:08X} r11={:08X} r12={:08X} r19={:08X} r20={:08X} r22={:08X} r23={:08X} r24={:08X}", pc, i, self.r[11], self.r[12], self.r[19], self.r[20], self.r[22], self.r[23], self.r[24]); }
            #[cfg(not(target_arch = "wasm32"))]
            let watch0 = if self.trace { let m = bus.spmem(); u32::from_be_bytes([m[0x2E4], m[0x2E5], m[0x2E6], m[0x2E7]]) } else { 0 };
            self.target = None;
            #[cfg(feature = "prof")]
            RSP_PCS.with(|c| c.borrow_mut()[(pc as usize >> 2) & 1023] += 1);
            let may_halt = self.exec(bus, i, pc);
            #[cfg(not(target_arch = "wasm32"))]
            if self.trace { let m = bus.spmem(); let w1 = u32::from_be_bytes([m[0x2E4], m[0x2E5], m[0x2E6], m[0x2E7]]); if w1 != watch0 { eprintln!("DMEM2E4 changed by {:03X} {:08X}: {:08X} -> {:08X} r={:08X?}", pc, i, watch0, w1, &self.r[..]); } }
            n += 1;
            self.pc = self.next_pc;
            self.next_pc = match self.target { Some(t) => t & 0xFFC, None => (self.pc + 4) & 0xFFC };
            if may_halt {
                // BREAK, a status write or a DMA into IMEM may have happened
                if bus.halted() { break; }
                if bus.take_imem_dirty() { self.reload_icache(bus); }
            }
        }
        n
    }

    fn exec(&mut self, bus: &mut impl RspBus, i: u32, pc: u32) -> bool {
        let op = i >> 26;
        let rs = ((i >> 21) & 31) as usize;
        let rt = ((i >> 16) & 31) as usize;
        let rd = ((i >> 11) & 31) as usize;
        let sa = (i >> 6) & 31;
        let imm = i & 0xFFFF;
        let simm = imm as u16 as i16 as i32 as u32;
        macro_rules! set { ($reg:expr, $v:expr) => { { let v = $v; if $reg != 0 { self.r[$reg] = v; } } } }
        let s = self.r[rs];
        let t = self.r[rt];
        let br = |cond: bool, this: &mut Self| { if cond { this.target = Some(pc.wrapping_add(4).wrapping_add(simm << 2)); } };
        match op {
            0x00 => match i & 0x3F {
                0x00 => set!(rd, t << sa),
                0x02 => set!(rd, t >> sa),
                0x03 => set!(rd, ((t as i32) >> sa) as u32),
                0x04 => set!(rd, t << (s & 31)),
                0x06 => set!(rd, t >> (s & 31)),
                0x07 => set!(rd, ((t as i32) >> (s & 31)) as u32),
                0x08 => self.target = Some(s),
                0x09 => { self.target = Some(s); set!(rd, (pc + 8) & 0xFFC) }
                0x0D => { bus.do_break(); return true; }
                0x20 | 0x21 => set!(rd, s.wrapping_add(t)),
                0x22 | 0x23 => set!(rd, s.wrapping_sub(t)),
                0x24 => set!(rd, s & t),
                0x25 => set!(rd, s | t),
                0x26 => set!(rd, s ^ t),
                0x27 => set!(rd, !(s | t)),
                0x2A => set!(rd, ((s as i32) < (t as i32)) as u32),
                0x2B => set!(rd, (s < t) as u32),
                _ => {}
            },
            0x01 => {
                let v = s as i32;
                match rt {
                    0x00 => br(v < 0, self),
                    0x01 => br(v >= 0, self),
                    0x10 => { br(v < 0, self); self.r[31] = (pc + 8) & 0xFFC }
                    0x11 => { br(v >= 0, self); self.r[31] = (pc + 8) & 0xFFC }
                    _ => {}
                }
            }
            0x02 => self.target = Some((i & 0x3FF) << 2),
            0x03 => { self.target = Some((i & 0x3FF) << 2); self.r[31] = (pc + 8) & 0xFFC }
            0x04 => br(s == t, self),
            0x05 => br(s != t, self),
            0x06 => br((s as i32) <= 0, self),
            0x07 => br((s as i32) > 0, self),
            0x08 | 0x09 => set!(rt, s.wrapping_add(simm)),
            0x0A => set!(rt, ((s as i32) < (simm as i32)) as u32),
            0x0B => set!(rt, (s < simm) as u32),
            0x0C => set!(rt, s & imm),
            0x0D => set!(rt, s | imm),
            0x0E => set!(rt, s ^ imm),
            0x0F => set!(rt, imm << 16),
            0x10 => match rs {
                0x00 => { let v = bus.cop0_read(rd & 15); set!(rt, v) }
                0x04 => { bus.cop0_write(rd & 15, t); if rd & 15 == 4 || rd & 15 == 2 { return true; } }
                _ => {}
            },
            0x12 => {
                super::prof::set(3);
                if i & (1 << 25) != 0 && FAST_V[(i & 0x3F) as usize] { self.vfast(i); } else { self.cop2(i, rs, rt, rd); }
                super::prof::set(2)
            }
            0x20 | 0x24 => { let a = s.wrapping_add(simm); let v = Self::dm8(bus.spmem(), a); set!(rt, if op == 0x20 { v as i8 as i32 as u32 } else { v as u32 }) }
            0x21 | 0x25 => {
                let a = s.wrapping_add(simm);
                let m = bus.spmem();
                let v = (Self::dm8(m, a) as u16) << 8 | Self::dm8(m, a + 1) as u16;
                set!(rt, if op == 0x21 { v as i16 as i32 as u32 } else { v as u32 })
            }
            0x23 | 0x27 => {
                let a = s.wrapping_add(simm);
                let m = bus.spmem();
                let v = u32::from_be_bytes([Self::dm8(m, a), Self::dm8(m, a + 1), Self::dm8(m, a + 2), Self::dm8(m, a + 3)]);
                set!(rt, v)
            }
            0x28 => { let a = s.wrapping_add(simm); Self::dw8(bus.spmem(), a, t as u8) }
            0x29 => { let a = s.wrapping_add(simm); let m = bus.spmem(); Self::dw8(m, a, (t >> 8) as u8); Self::dw8(m, a + 1, t as u8) }
            0x2B => {
                let a = s.wrapping_add(simm);
                let m = bus.spmem();
                for (k, b) in t.to_be_bytes().iter().enumerate() { Self::dw8(m, a + k as u32, *b); }
            }
            0x32 => { super::prof::set(4); self.lwc2(bus.spmem(), i, s, rt); super::prof::set(2) }
            0x3A => { super::prof::set(4); self.swc2(bus.spmem(), i, s, rt); super::prof::set(2) }
            _ => {}
        }
        false
    }

    // ------------------------------------------------------------------ vector loads / stores
    #[inline(never)]
    fn lwc2(&mut self, m: &mut [u8], i: u32, base: u32, vt: usize) {
        let kind = (i >> 11) & 31;
        let e = ((i >> 7) & 15) as usize;
        let off = ((i & 0x7F) as i32) << 25 >> 25;
        let scale = match kind { 0 => 1, 1 => 2, 2 => 4, 3 | 6 | 7 => 8, _ => 16 };
        let addr = base.wrapping_add((off * scale) as u32);
        // fast paths: aligned whole-register (LQV) and half-register (LDV) loads
        let a = (addr & 0xFFF) as usize;
        if kind == 4 && e == 0 && a & 15 == 0 {
            let r = &mut self.vr[vt].0;
            for n in 0..8 { r[n] = u16::from_be_bytes([m[a + n * 2], m[a + n * 2 + 1]]); }
            return;
        }
        if kind == 3 && (e == 0 || e == 8) && a & 7 == 0 {
            let r = &mut self.vr[vt].0;
            for n in 0..4 { r[e / 2 + n] = u16::from_be_bytes([m[a + n * 2], m[a + n * 2 + 1]]); }
            return;
        }
        let v = &mut self.vr[vt];
        match kind {
            0..=3 => {
                let n = scale as usize;
                for k in 0..n { if e + k < 16 { v.set_byte(e + k, Self::dm8(m, addr + k as u32)); } }
            }
            4 => {
                let end = (addr & !15) + 16;
                let mut a = addr;
                let mut k = e;
                while a < end && k < 16 { v.set_byte(k, Self::dm8(m, a)); a += 1; k += 1; }
            }
            5 => {
                let start = addr & !15;
                let count = (addr & 15) as usize;
                for k in 0..count {
                    let idx = e + 16 - count + k;
                    if idx < 16 { v.set_byte(idx, Self::dm8(m, start + k as u32)); }
                }
            }
            6 | 7 => {
                let aligned = addr & !7;
                let o = (addr & 7) as usize;
                let shift = if kind == 6 { 8 } else { 7 };
                for n in 0..8 {
                    let b = Self::dm8(m, aligned + ((o + 16 - e + n) & 15) as u32);
                    v.0[n] = (b as u16) << shift;
                }
            }
            8 => {
                let aligned = addr & !7;
                let o = (addr & 7) as usize;
                for n in 0..8 {
                    let b = Self::dm8(m, aligned + ((o + 16 - e + n * 2) & 15) as u32);
                    v.0[n] = (b as u16) << 7;
                }
            }
            9 => {
                let aligned = addr & !7;
                let o = (addr & 7) as usize;
                let mut tmp = V::default();
                for n in 0..4 {
                    tmp.0[n] = (Self::dm8(m, aligned + ((o + 16 - e + n * 4) & 15) as u32) as u16) << 7;
                    tmp.0[n + 4] = (Self::dm8(m, aligned + ((o + 16 - e + n * 4 + 8) & 15) as u32) as u16) << 7;
                }
                for k in e..(e + 8).min(16) { v.set_byte(k, tmp.byte(k)); }
            }
            11 => {
                // LTV: transposed load into 8 registers
                let start = addr & !7;
                let base_reg = vt & !7;
                let o = (addr & 8) as usize;
                for n in 0..8 {
                    let reg = base_reg + ((e / 2 + n) & 7);
                    let b0 = Self::dm8(m, start + ((o + n * 2) & 15) as u32);
                    let b1 = Self::dm8(m, start + ((o + n * 2 + 1) & 15) as u32);
                    self.vr[reg].0[n] = (b0 as u16) << 8 | b1 as u16;
                }
            }
            _ => {}
        }
    }

    #[inline(never)]
    fn swc2(&mut self, m: &mut [u8], i: u32, base: u32, vt: usize) {
        let kind = (i >> 11) & 31;
        let e = ((i >> 7) & 15) as usize;
        let off = ((i & 0x7F) as i32) << 25 >> 25;
        let scale = match kind { 0 => 1, 1 => 2, 2 => 4, 3 | 6 | 7 => 8, _ => 16 };
        let addr = base.wrapping_add((off * scale) as u32);
        let a = (addr & 0xFFF) as usize;
        if kind == 4 && e == 0 && a & 15 == 0 {
            let r = self.vr[vt].0;
            for n in 0..8 { m[a + n * 2..a + n * 2 + 2].copy_from_slice(&r[n].to_be_bytes()); }
            return;
        }
        if kind == 3 && (e == 0 || e == 8) && a & 7 == 0 {
            let r = self.vr[vt].0;
            for n in 0..4 { m[a + n * 2..a + n * 2 + 2].copy_from_slice(&r[e / 2 + n].to_be_bytes()); }
            return;
        }
        let v = self.vr[vt];
        match kind {
            0..=3 => {
                for k in 0..scale as usize { Self::dw8(m, addr + k as u32, v.byte((e + k) & 15)); }
            }
            4 => {
                let end = (addr & !15) + 16;
                let mut a = addr;
                let mut k = e;
                while a < end { Self::dw8(m, a, v.byte(k & 15)); a += 1; k += 1; }
            }
            5 => {
                let start = addr & !15;
                let count = (addr & 15) as usize;
                for k in 0..count { Self::dw8(m, start + k as u32, v.byte((e + 16 - count + k) & 15)); }
            }
            6 | 7 => {
                for n in 0..8 {
                    let idx = (e + n) & 15;
                    let pack = idx < 8;
                    let lane = v.0[idx & 7];
                    let b = if (kind == 6) == pack { (lane >> 8) as u8 } else { (lane >> 7) as u8 };
                    Self::dw8(m, addr + n as u32, b);
                }
            }
            8 => {
                let aligned = addr & !7;
                let o = (addr & 7) as usize;
                for n in 0..8 {
                    let byte_i = (e + n * 2) & 15;
                    let val = ((v.byte(byte_i) as u16) << 1) | (v.byte((byte_i + 1) & 15) >> 7) as u16;
                    Self::dw8(m, aligned + ((o + n * 2) & 15) as u32, val as u8);
                }
            }
            9 => {
                let aligned = addr & !7;
                let o = (addr & 7) as usize;
                for n in 0..4 {
                    let lane = v.0[(e / 2 + n) & 7];
                    Self::dw8(m, aligned + ((o + n * 4) & 15) as u32, (lane >> 7) as u8);
                }
            }
            10 => {
                // SWV
                let start = addr & !7;
                let o = (addr & 7) as usize;
                for k in 0..16 { Self::dw8(m, start + ((o + k) & 15) as u32, v.byte((e + k) & 15)); }
            }
            11 => {
                // STV: transposed store
                let start = addr & !7;
                let base_reg = vt & !7;
                let o = (addr & 8) as usize;
                for n in 0..8 {
                    let reg = base_reg + ((e / 2 + n) & 7);
                    let lane = self.vr[reg].0[n];
                    Self::dw8(m, start + ((o + n * 2) & 15) as u32, (lane >> 8) as u8);
                    Self::dw8(m, start + ((o + n * 2 + 1) & 15) as u32, lane as u8);
                }
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------------ vector unit
    /// The most frequent vector instructions, each in a small function of its own (the general
    /// `cop2` is big; entering it costs more than these instructions' maths).
    #[inline]
    fn vfast(&mut self, i: u32) {
        let e = (i >> 21) & 15;
        let vt = ((i >> 16) & 31) as usize;
        let vs = ((i >> 11) & 31) as usize;
        let vd = ((i >> 6) & 31) as usize;
        let s = self.vr[vs].0;
        let tr = self.vr[vt].0;
        let t = if e < 2 { tr } else { let mut t = tr; for n in 0..8 { t[n] = tr[Self::el(e, n)]; } t };
        #[cfg(feature = "prof")]
        VOPS.with(|c| { let mut v = c.get(); v[(i & 0x3F) as usize] += 1; c.set(v); });
        let f = i & 0x3F;
        let d = match f {
            0x00 | 0x01 | 0x08 | 0x09 => self.v_mulf(f, &s, &t),
            0x04 | 0x0C => self.v_mudl(f, &s, &t),
            0x05 | 0x0D | 0x06 | 0x0E => self.v_mudmn(f, &s, &t),
            0x07 | 0x0F => self.v_mudh(f, &s, &t),
            0x10 | 0x11 => self.v_addsub(f, &s, &t),
            0x27 => {
                let mut d = [0u16; 8];
                for n in 0..8 { d[n] = if (self.vcc >> n) & 1 != 0 { s[n] } else { t[n] }; self.acc_lo[n] = d[n] as i32; }
                d
            }
            _ => {
                let mut d = [0u16; 8];
                for n in 0..8 {
                    d[n] = match f { 0x28 => s[n] & t[n], 0x29 => !(s[n] & t[n]), 0x2A => s[n] | t[n], 0x2B => !(s[n] | t[n]), 0x2C => s[n] ^ t[n], _ => !(s[n] ^ t[n]) };
                    self.acc_lo[n] = d[n] as i32;
                }
                d
            }
        };
        self.vr[vd].0 = d;
    }

    #[inline(never)]
    fn v_mulf(&mut self, f: u32, s: &[u16; 8], t: &[u16; 8]) -> [u16; 8] {
        let mut d = [0u16; 8];
        let (mut hm, mut lo) = (self.acc_hm, self.acc_lo);
        for n in 0..8 {
            let p = (s[n] as i16 as i32) * (t[n] as i16 as i32);
            let (l2, h2) = ((p << 1) & 0xFFFF, p >> 15);
            let l = if f & 8 == 0 { l2 + 0x8000 } else { lo[n] + l2 };
            hm[n] = if f & 8 == 0 { h2 + (l >> 16) } else { hm[n].wrapping_add(h2 + (l >> 16)) };
            lo[n] = l & 0xFFFF;
            d[n] = if f & 1 == 0 { sc(hm[n]) } else { uc(hm[n]) };
        }
        self.acc_hm = hm;
        self.acc_lo = lo;
        d
    }

    #[inline(never)]
    fn v_mudl(&mut self, f: u32, s: &[u16; 8], t: &[u16; 8]) -> [u16; 8] {
        let mut d = [0u16; 8];
        let (mut hm, mut lo) = (self.acc_hm, self.acc_lo);
        for n in 0..8 {
            let p = ((s[n] as u32 * t[n] as u32) >> 16) as i32;
            if f & 8 == 0 { hm[n] = 0; lo[n] = p; } else {
                let l = lo[n] + p;
                hm[n] = hm[n].wrapping_add(l >> 16);
                lo[n] = l & 0xFFFF;
            }
            d[n] = lc(hm[n], lo[n]);
        }
        self.acc_hm = hm;
        self.acc_lo = lo;
        d
    }

    #[inline(never)]
    fn v_mudmn(&mut self, f: u32, s: &[u16; 8], t: &[u16; 8]) -> [u16; 8] {
        let mut d = [0u16; 8];
        let mid = f & 3 == 1;
        let (mut hm, mut lo) = (self.acc_hm, self.acc_lo);
        for n in 0..8 {
            let p = if mid { (s[n] as i16 as i32) * (t[n] as i32) } else { (s[n] as i32) * (t[n] as i16 as i32) };
            if f & 8 == 0 { hm[n] = p >> 16; lo[n] = p & 0xFFFF; } else {
                let l = lo[n] + (p & 0xFFFF);
                hm[n] = hm[n].wrapping_add((p >> 16) + (l >> 16));
                lo[n] = l & 0xFFFF;
            }
            d[n] = if mid { sc(hm[n]) } else { lc(hm[n], lo[n]) };
        }
        self.acc_hm = hm;
        self.acc_lo = lo;
        d
    }

    #[inline(never)]
    fn v_mudh(&mut self, f: u32, s: &[u16; 8], t: &[u16; 8]) -> [u16; 8] {
        let mut d = [0u16; 8];
        let mut hm = self.acc_hm;
        if f & 8 == 0 {
            for n in 0..8 { let p = (s[n] as i16 as i32) * (t[n] as i16 as i32); hm[n] = p; d[n] = sc(p); }
            self.acc_lo = [0; 8];
        } else {
            for n in 0..8 { let p = (s[n] as i16 as i32) * (t[n] as i16 as i32); hm[n] = hm[n].wrapping_add(p); d[n] = sc(hm[n]); }
        }
        self.acc_hm = hm;
        d
    }

    #[inline(never)]
    fn v_addsub(&mut self, f: u32, s: &[u16; 8], t: &[u16; 8]) -> [u16; 8] {
        let mut d = [0u16; 8];
        for n in 0..8 {
            let c = ((self.vco >> n) & 1) as i32;
            let r = if f == 0x10 { s[n] as i16 as i32 + t[n] as i16 as i32 + c } else { s[n] as i16 as i32 - t[n] as i16 as i32 - c };
            self.acc_lo[n] = r & 0xFFFF;
            d[n] = r.clamp(-32768, 32767) as u16;
        }
        self.vco = 0;
        d
    }

    #[inline(never)]
    fn cop2(&mut self, i: u32, rs: usize, rt: usize, rd: usize) {
        if i & (1 << 25) == 0 {
            let e = ((i >> 7) & 15) as usize;
            match rs {
                0x00 => {
                    let v = &self.vr[rd];
                    let x = (v.byte(e) as u16) << 8 | v.byte((e + 1) & 15) as u16;
                    if rt != 0 { self.r[rt] = x as i16 as i32 as u32; }
                }
                0x02 => {
                    let x = match rd & 3 { 0 => self.vco, 1 => self.vcc, _ => self.vce as u16 };
                    if rt != 0 { self.r[rt] = x as i16 as i32 as u32; }
                }
                0x04 => {
                    let x = self.r[rt];
                    let v = &mut self.vr[rd];
                    v.set_byte(e, (x >> 8) as u8);
                    if e + 1 < 16 { v.set_byte(e + 1, x as u8); }
                }
                0x06 => match rd & 3 { 0 => self.vco = self.r[rt] as u16, 1 => self.vcc = self.r[rt] as u16, _ => self.vce = self.r[rt] as u8 },
                _ => {}
            }
            return;
        }
        let e = (i >> 21) & 15;
        let vt = ((i >> 16) & 31) as usize;
        let vs = ((i >> 11) & 31) as usize;
        let vd = ((i >> 6) & 31) as usize;
        let s = self.vr[vs].0;
        let tr = self.vr[vt].0;
        let mut t = tr;
        if e >= 2 { for n in 0..8 { t[n] = tr[Self::el(e, n)]; } }
        let mut d = [0u16; 8];
        #[cfg(feature = "prof")]
        VOPS.with(|c| { let mut v = c.get(); v[(i & 0x3F) as usize] += 1; c.set(v); });
        let f = i & 0x3F;
        match f {
            0x00 | 0x01 | 0x08 | 0x09 => {
                // VMULF / VMULU / VMACF / VMACU: acc (+)= vs * vt * 2 (+ 0x8000 when not accumulating)
                let (mut hm, mut lo) = (self.acc_hm, self.acc_lo);
                for n in 0..8 {
                    let p = (s[n] as i16 as i32) * (t[n] as i16 as i32);
                    let (l2, h2) = ((p << 1) & 0xFFFF, p >> 15);
                    let l = if f & 8 == 0 { l2 + 0x8000 } else { lo[n] + l2 };
                    hm[n] = if f & 8 == 0 { h2 + (l >> 16) } else { hm[n].wrapping_add(h2 + (l >> 16)) };
                    lo[n] = l & 0xFFFF;
                    d[n] = if f & 1 == 0 { sc(hm[n]) } else { uc(hm[n]) };
                }
                self.acc_hm = hm;
                self.acc_lo = lo;
            }
            0x02 | 0x0A => {
                // VRNDP / VRNDN (approximation of the rounding accumulate)
                for n in 0..8 {
                    let mut v = t[n] as i16 as i64;
                    if vs & 1 != 0 { v <<= 16; }
                    let a = self.get48(n);
                    if (f == 0x02 && a >= 0) || (f == 0x0A && a < 0) { self.set48(n, a + v); }
                    d[n] = sc(self.acc_hm[n]);
                }
            }
            0x04 | 0x0C => {
                // VMUDL / VMADL: (vs * vt) >> 16, both unsigned
                let (mut hm, mut lo) = (self.acc_hm, self.acc_lo);
                for n in 0..8 {
                    let p = ((s[n] as u32 * t[n] as u32) >> 16) as i32;
                    if f & 8 == 0 { hm[n] = 0; lo[n] = p; } else {
                        let l = lo[n] + p;
                        hm[n] = hm[n].wrapping_add(l >> 16);
                        lo[n] = l & 0xFFFF;
                    }
                    d[n] = lc(hm[n], lo[n]);
                }
                self.acc_hm = hm;
                self.acc_lo = lo;
            }
            0x05 | 0x0D | 0x06 | 0x0E => {
                // VMUDM / VMADM (signed vs x unsigned vt) and VMUDN / VMADN (unsigned vs x signed vt)
                let mid = f & 3 == 1;
                let (mut hm, mut lo) = (self.acc_hm, self.acc_lo);
                for n in 0..8 {
                    let p = if mid { (s[n] as i16 as i32) * (t[n] as i32) } else { (s[n] as i32) * (t[n] as i16 as i32) };
                    if f & 8 == 0 { hm[n] = p >> 16; lo[n] = p & 0xFFFF; } else {
                        let l = lo[n] + (p & 0xFFFF);
                        hm[n] = hm[n].wrapping_add((p >> 16) + (l >> 16));
                        lo[n] = l & 0xFFFF;
                    }
                    d[n] = if mid { sc(hm[n]) } else { lc(hm[n], lo[n]) };
                }
                self.acc_hm = hm;
                self.acc_lo = lo;
            }
            0x07 | 0x0F => {
                // VMUDH / VMADH: (vs * vt) << 16
                let (mut hm, mut lo) = (self.acc_hm, self.acc_lo);
                for n in 0..8 {
                    let p = (s[n] as i16 as i32) * (t[n] as i16 as i32);
                    if f & 8 == 0 { hm[n] = p; lo[n] = 0; } else { hm[n] = hm[n].wrapping_add(p); }
                    d[n] = sc(hm[n]);
                }
                self.acc_hm = hm;
                self.acc_lo = lo;
            }
            0x03 | 0x0B => {
                // VMULQ / VMACQ (MPEG helpers): rough
                for n in 0..8 {
                    let p = ((s[n] as i16 as i64) * (t[n] as i16 as i64)) << 16;
                    let a = if f & 8 != 0 { self.get48(n) + p } else { p };
                    self.set48(n, a);
                    d[n] = (sc(self.acc_hm[n]) as i16 as i32 & !15) as u16;
                }
            }
            0x10 | 0x11 => {
                // VADD / VSUB (with the carry from VCO)
                for n in 0..8 {
                    let c = ((self.vco >> n) & 1) as i32;
                    let r = if f == 0x10 { s[n] as i16 as i32 + t[n] as i16 as i32 + c } else { s[n] as i16 as i32 - t[n] as i16 as i32 - c };
                    self.set_acc_lo(n, r as u16);
                    d[n] = r.clamp(-32768, 32767) as u16;
                }
                self.vco = 0;
            }
            0x13 => {
                // VABS
                for n in 0..8 {
                    let a = s[n] as i16;
                    let b = t[n] as i16;
                    let r: u16 = if a < 0 { if b == -32768 { self.set_acc_lo(n, 0x8000); d[n] = 0x7FFF; continue } else { (-b) as u16 } } else if a == 0 { 0 } else { b as u16 };
                    self.set_acc_lo(n, r);
                    d[n] = r;
                }
            }
            0x14 | 0x15 => {
                // VADDC / VSUBC
                let mut vco = 0u16;
                for n in 0..8 {
                    let (a, b) = (s[n] as u32, t[n] as u32);
                    let r = if f == 0x14 { a + b } else { a.wrapping_sub(b) };
                    if f == 0x14 {
                        if r > 0xFFFF { vco |= 1 << n; }
                    } else {
                        if a < b { vco |= 1 << n; }
                        if r & 0xFFFF != 0 || a < b { vco |= 0x100 << n; }
                    }
                    self.set_acc_lo(n, r as u16);
                    d[n] = r as u16;
                }
                self.vco = vco;
            }
            0x1D => {
                // VSAR
                for n in 0..8 {
                    d[n] = match e { 8 => (self.acc_hm[n] >> 16) as u16, 9 => self.acc_hm[n] as u16, 10 => self.acc_lo[n] as u16, _ => 0 };
                }
            }
            0x20..=0x23 => {
                // VLT / VEQ / VNE / VGE
                let mut cc = 0u16;
                for n in 0..8 {
                    let (a, b) = (s[n] as i16, t[n] as i16);
                    let carry = (self.vco >> n) & 1 != 0;
                    let ne = (self.vco >> (n + 8)) & 1 != 0;
                    let cond = match f {
                        0x20 => a < b || (a == b && ne && carry),
                        0x21 => a == b && !ne,
                        0x22 => a != b || ne,
                        _ => a > b || (a == b && !(ne && carry)),
                    };
                    let r = if cond { s[n] } else { t[n] };
                    if cond { cc |= 1 << n; }
                    self.set_acc_lo(n, r);
                    d[n] = r;
                }
                self.vcc = cc;
                self.vco = 0;
            }
            0x24 => {
                // VCL
                let mut le_m = 0u16;
                let mut ge_m = 0u16;
                for n in 0..8 {
                    let (a, b) = (s[n] as u32, t[n] as u32);
                    let sign = (self.vco >> n) & 1 != 0;
                    let eq = (self.vco >> (n + 8)) & 1 == 0;
                    let vce = (self.vce >> n) & 1 != 0;
                    let mut le = (self.vcc >> n) & 1 != 0;
                    let mut ge = (self.vcc >> (n + 8)) & 1 != 0;
                    let r;
                    if sign {
                        let sum = a + b;
                        let carry = sum > 0xFFFF;
                        let zero = sum & 0xFFFF == 0;
                        if eq { le = if vce { zero || carry } else { zero && carry }; }
                        r = if le { (b as u16).wrapping_neg() } else { a as u16 };
                    } else {
                        if eq { ge = a >= b; }
                        r = if ge { b as u16 } else { a as u16 };
                    }
                    if le { le_m |= 1 << n; }
                    if ge { ge_m |= 1 << n; }
                    self.set_acc_lo(n, r);
                    d[n] = r;
                }
                self.vcc = le_m | ge_m << 8;
                self.vco = 0;
                self.vce = 0;
            }
            0x25 => {
                // VCH
                let (mut vco, mut vcc, mut vce) = (0u16, 0u16, 0u8);
                for n in 0..8 {
                    let (a, b) = (s[n] as i16 as i32, t[n] as i16 as i32);
                    let sign = (a ^ b) < 0;
                    let (le, ge, ce, eq, r);
                    if sign {
                        let sum = a + b;
                        ge = b < 0;
                        le = sum <= 0;
                        ce = sum == -1;
                        eq = sum == 0;
                        r = if le { (-b) as u16 } else { a as u16 };
                    } else {
                        let diff = a - b;
                        le = b < 0;
                        ge = diff >= 0;
                        ce = false;
                        eq = diff == 0;
                        r = if ge { b as u16 } else { a as u16 };
                    }
                    if sign { vco |= 1 << n; }
                    if !(eq || ce) { vco |= 0x100 << n; }
                    if le { vcc |= 1 << n; }
                    if ge { vcc |= 0x100 << n; }
                    if ce { vce |= 1 << n; }
                    self.set_acc_lo(n, r);
                    d[n] = r;
                }
                self.vco = vco;
                self.vcc = vcc;
                self.vce = vce;
            }
            0x26 => {
                // VCR
                let mut vcc = 0u16;
                for n in 0..8 {
                    let (a, b) = (s[n] as i16 as i32, t[n] as i16 as i32);
                    let sign = (a ^ b) < 0;
                    let (le, ge, r);
                    if sign {
                        ge = b < 0;
                        le = a + b + 1 <= 0;
                        r = if le { !(b as u16) } else { a as u16 };
                    } else {
                        le = b < 0;
                        ge = a - b >= 0;
                        r = if ge { b as u16 } else { a as u16 };
                    }
                    if le { vcc |= 1 << n; }
                    if ge { vcc |= 0x100 << n; }
                    self.set_acc_lo(n, r);
                    d[n] = r;
                }
                self.vcc = vcc;
                self.vco = 0;
                self.vce = 0;
            }
            0x27 => {
                // VMRG
                for n in 0..8 {
                    let r = if (self.vcc >> n) & 1 != 0 { s[n] } else { t[n] };
                    self.set_acc_lo(n, r);
                    d[n] = r;
                }
            }
            0x28..=0x2D => {
                for n in 0..8 {
                    let r = match f {
                        0x28 => s[n] & t[n],
                        0x29 => !(s[n] & t[n]),
                        0x2A => s[n] | t[n],
                        0x2B => !(s[n] | t[n]),
                        0x2C => s[n] ^ t[n],
                        _ => !(s[n] ^ t[n]),
                    };
                    self.set_acc_lo(n, r);
                    d[n] = r;
                }
            }
            0x30..=0x37 => {
                // VRCP / VRCPL / VRCPH / VMOV / VRSQ / VRSQL / VRSQH / VNOP
                let de = vs & 7;
                let src = tr[(e & 7) as usize];
                for n in 0..8 { self.set_acc_lo(n, t[n]); }
                let mut out = self.vr[vd].0;
                match f {
                    0x30 | 0x31 | 0x34 | 0x35 => {
                        let long = (f == 0x31 || f == 0x35) && self.div_dp;
                        let input: i32 = if long { (self.div_in << 16) | src as i32 } else { src as i16 as i32 };
                        let r = if f < 0x34 { self.rcp(input) } else { self.rsq(input) };
                        self.div_dp = false;
                        self.div_out = r >> 16;
                        out[de] = r as u16;
                    }
                    0x32 | 0x36 => {
                        self.div_dp = true;
                        self.div_in = src as i16 as i32;
                        out[de] = self.div_out as u16;
                    }
                    0x33 => out[de] = src,
                    _ => {}
                }
                self.vr[vd] = V(out);
                return;
            }
            _ => return,
        }
        self.vr[vd] = V(d);
    }

    #[inline]
    fn set_acc_lo(&mut self, n: usize, v: u16) { self.acc_lo[n] = v as i32; }
    #[inline]
    fn get48(&self, n: usize) -> i64 { ((self.acc_hm[n] as i64) << 16) | self.acc_lo[n] as i64 }
    #[inline]
    fn set48(&mut self, n: usize, v: i64) { let v = sext48(v); self.acc_hm[n] = (v >> 16) as i32; self.acc_lo[n] = (v & 0xFFFF) as i32; }

    fn rcp(&self, input: i32) -> i32 {
        let mask = input >> 31;
        let mut data = input ^ mask;
        if input > -32768 { data -= mask; }
        if data == 0 { return 0x7FFF_FFFF; }
        if input == -32768 { return 0xFFFF_0000u32 as i32; }
        let shift = (data as u32).leading_zeros();
        let index = (((data as u32 as u64) << shift) & 0x7FC0_0000) >> 22;
        let mut r = self.rcp_rom[index as usize] as u32;
        r = (0x10000 | r) << 14;
        ((r >> (31 - shift)) as i32) ^ mask
    }

    fn rsq(&self, input: i32) -> i32 {
        let mask = input >> 31;
        let mut data = input ^ mask;
        if input > -32768 { data -= mask; }
        if data == 0 { return 0x7FFF_FFFF; }
        if input == -32768 { return 0xFFFF_0000u32 as i32; }
        let shift = (data as u32).leading_zeros();
        let mut index = ((((data as u32 as u64) << shift) & 0x7FC0_0000) >> 22) as u32;
        index = ((index | 0x200) & 0x3FE) | (shift & 1);
        let mut r = self.rsq_rom[(index & 511) as usize] as u32;
        r = (0x10000 | r) << 14;
        ((r >> ((31 - shift) >> 1)) as i32) ^ mask
    }
}

/// Which lane of vt each lane of the result reads, for each element selector.
const EL: [[u8; 8]; 16] = {
    let mut t = [[0u8; 8]; 16];
    let mut e = 0;
    while e < 16 {
        let mut i = 0;
        while i < 8 {
            t[e][i] = match e {
                0 | 1 => i as u8,
                2 | 3 => ((i & !1) | (e & 1)) as u8,
                4..=7 => ((i & !3) | (e & 3)) as u8,
                _ => (e - 8) as u8,
            };
            i += 1;
        }
        e += 1;
    }
    t
};

#[cfg(feature = "prof")]
thread_local! { pub static VOPS: std::cell::Cell<[u64; 64]> = const { std::cell::Cell::new([0; 64]) }; }
#[cfg(feature = "prof")]
pub fn vop_report() -> String {
    let v = VOPS.with(|c| c.get());
    let mut l: Vec<(usize, u64)> = v.iter().copied().enumerate().filter(|x| x.1 > 0).collect();
    l.sort_by(|a, b| b.1.cmp(&a.1));
    l.iter().take(14).map(|(i, n)| format!("{:02X}:{}M", i, n / 1_000_000)).collect::<Vec<_>>().join(" ")
}

// clamps on the accumulator's upper 32 bits (and lower 16)
#[inline] fn sc(hm: i32) -> u16 { hm.clamp(-32768, 32767) as u16 }
#[inline] fn uc(hm: i32) -> u16 { if hm > 32767 { 0xFFFF } else { hm.max(0) as u16 } }
#[inline] fn lc(hm: i32, lo: i32) -> u16 { if hm < -32768 { 0 } else if hm > 32767 { 0xFFFF } else { lo as u16 } }
#[cfg(feature = "prof")]
thread_local! { pub static RSP_PCS: std::cell::RefCell<Vec<u64>> = std::cell::RefCell::new(vec![0; 1024]); }
#[cfg(feature = "prof")]
pub fn pc_report() -> String {
    RSP_PCS.with(|c| {
        let v = c.borrow();
        let total: u64 = v.iter().sum::<u64>().max(1);
        // group into 32-instruction blocks
        let mut blocks: Vec<(usize, u64)> = (0..32).map(|b| (b * 128, v[b * 32..b * 32 + 32].iter().sum())).collect();
        blocks.sort_by(|a, b| b.1.cmp(&a.1));
        blocks.iter().take(8).map(|(a, n)| format!("{:03X}:{:.0}%", a, *n as f64 * 100.0 / total as f64)).collect::<Vec<_>>().join(" ")
    })
}

#[cfg(test)]
mod bench {
    use super::*;
    struct B { mem: Vec<u8>, halted: bool }
    impl RspBus for B {
        fn spmem(&mut self) -> &mut [u8] { &mut self.mem }
        fn cop0_read(&mut self, _r: usize) -> u32 { 0 }
        fn cop0_write(&mut self, _r: usize, _v: u32) {}
        fn halted(&self) -> bool { self.halted }
        fn do_break(&mut self) { self.halted = true; }
    }
    fn run_loop(instr: u32, name: &str) {
        // IMEM: 1023 copies of the instruction, then "j 0" back to the start (+ nop in the slot)
        let mut b = B { mem: vec![0; 0x2000], halted: false };
        for k in 0..1022 { b.mem[0x1000 + k * 4..0x1000 + k * 4 + 4].copy_from_slice(&instr.to_be_bytes()); }
        b.mem[0x1000 + 1022 * 4..0x1000 + 1023 * 4].copy_from_slice(&0x0800_0000u32.to_be_bytes());
        let mut r = Rsp::new();
        for v in 0..32 { for n in 0..8 { r.vr[v].0[n] = (v * 37 + n * 1001) as u16; } }
        let t = std::time::Instant::now();
        let n = 20_000_000;
        r.run(&mut b, n);
        let ns = t.elapsed().as_nanos() as f64 / n as f64;
        println!("{name:10} {ns:.2} ns/instr");
    }
    #[test]
    #[ignore]
    fn rsp_speed() {
        run_loop(0x0000_0000, "nop");
        run_loop(0x2108_0001, "addi");
        run_loop(0x4B4B_6BCF, "vmadh");   // COP2 vmadh v15, v13, v11[e]
        run_loop(0x4B4B_6BCE, "vmadn");
        run_loop(0x4B4B_6BC8, "vmacf");
        run_loop(0x4B4B_6BD0, "vadd");
        run_loop(0x4B4B_6BE8, "vand");
        run_loop(0x4A4B_6BE8, "vand e0");
        run_loop(0x4A4B_6BCF, "vmadh e0");
        run_loop(0xC9C1_2000, "lqv");      // lqv v1[0], 0(t6)
        run_loop(0xE9C1_2000, "sqv");
    }
}

/// Vector instructions handled by `vfast`.
const FAST_V: [bool; 64] = {
    let mut t = [false; 64];
    let ops = [0x00, 0x01, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0C, 0x0D, 0x0E, 0x0F, 0x10, 0x11, 0x27, 0x28, 0x29, 0x2A, 0x2B, 0x2C, 0x2D];
    let mut k = 0;
    while k < ops.len() { t[ops[k]] = true; k += 1; }
    t
};
