//! The SNES sound system: Sony SPC700 processor with 64 KB of RAM, three timers, four ports to
//! the main CPU and the DSP. At power-on the SPC700 runs a tiny loader that receives the game's
//! sound program through the ports; here that loader is a state machine that follows the
//! documented upload protocol (Nintendo's boot code isn't used).

use super::dsp::Dsp;

pub const CLOCK: u32 = 1_024_000;

const N: u8 = 0x80;
const V: u8 = 0x40;
const P: u8 = 0x20;
const B: u8 = 0x10;
const H: u8 = 0x08;
const I: u8 = 0x04;
const Z: u8 = 0x02;
const C: u8 = 0x01;

const CYCLES: [u8; 256] = [
    2, 8, 4, 5, 3, 4, 3, 6, 2, 6, 5, 4, 5, 4, 6, 8,
    2, 8, 4, 5, 4, 5, 5, 6, 5, 5, 6, 5, 2, 2, 4, 6,
    2, 8, 4, 5, 3, 4, 3, 6, 2, 6, 5, 4, 5, 4, 5, 4,
    2, 8, 4, 5, 4, 5, 5, 6, 5, 5, 6, 5, 2, 2, 3, 8,
    2, 8, 4, 5, 3, 4, 3, 6, 2, 6, 4, 4, 5, 4, 6, 6,
    2, 8, 4, 5, 4, 5, 5, 6, 5, 5, 4, 5, 2, 2, 4, 3,
    2, 8, 4, 5, 3, 4, 3, 6, 2, 6, 4, 4, 5, 4, 5, 5,
    2, 8, 4, 5, 4, 5, 5, 6, 5, 5, 5, 5, 2, 2, 3, 6,
    2, 8, 4, 5, 3, 4, 3, 6, 2, 6, 5, 4, 5, 2, 4, 5,
    2, 8, 4, 5, 4, 5, 5, 6, 5, 5, 5, 5, 2, 2, 12, 5,
    3, 8, 4, 5, 3, 4, 3, 6, 2, 6, 4, 4, 5, 2, 4, 4,
    2, 8, 4, 5, 4, 5, 5, 6, 5, 5, 5, 5, 2, 2, 3, 4,
    3, 8, 4, 5, 4, 5, 4, 7, 2, 5, 6, 4, 5, 2, 4, 9,
    2, 8, 4, 5, 5, 6, 6, 7, 4, 5, 5, 5, 2, 2, 6, 3,
    2, 8, 4, 5, 3, 4, 3, 6, 2, 4, 5, 3, 4, 3, 4, 3,
    2, 8, 4, 5, 4, 5, 5, 6, 3, 4, 5, 4, 2, 2, 4, 3,
];

#[derive(Clone, Copy, PartialEq)]
enum Boot { Off, Init, WaitKick, Start, WaitZero, Transfer, TransferRead }

#[derive(Clone, Copy, Default)]
struct Timer {
    enabled: bool,
    target: u8,
    stage: u8,
    out: u8,
    div: u32,
}

pub struct Apu {
    pub ram: Vec<u8>,
    pub dsp: Dsp,
    pub ports_in: [u8; 4],
    pub ports_out: [u8; 4],
    a: u8,
    x: u8,
    y: u8,
    sp: u8,
    pc: u16,
    psw: u8,
    control: u8,
    dsp_addr: u8,
    timers: [Timer; 3],
    dsp_div: u32,
    owed: i64,
    sleeping: bool,
    boot: Boot,
    boot_idx: u8,
    boot_addr: u16,
}

impl Apu {
    pub fn new() -> Self {
        Apu {
            ram: vec![0; 0x10000], dsp: Dsp::new(), ports_in: [0; 4], ports_out: [0; 4],
            a: 0, x: 0, y: 0, sp: 0xEF, pc: 0xFFC0, psw: 0x02, control: 0x80, dsp_addr: 0,
            timers: [Timer::default(); 3], dsp_div: 0, owed: 0, sleeping: false,
            boot: Boot::Init, boot_idx: 0, boot_addr: 0,
        }
    }

    pub fn pc(&self) -> u16 { self.pc }
    pub fn cpu_read(&mut self, port: usize) -> u8 { self.ports_out[port] }
    pub fn cpu_write(&mut self, port: usize, v: u8) { self.ports_in[port] = v; }

    /// Run for `cycles` SPC700 clocks.
    pub fn run(&mut self, cycles: u32) {
        self.owed += cycles as i64;
        while self.owed > 0 {
            let used = if self.boot != Boot::Off { self.boot_step() } else if self.sleeping { 2 } else { self.step() };
            self.owed -= used as i64;
            self.clock(used);
        }
    }

    fn clock(&mut self, cycles: u32) {
        for (k, t) in self.timers.iter_mut().enumerate() {
            let period = if k == 2 { 16 } else { 128 };
            t.div += cycles;
            while t.div >= period {
                t.div -= period;
                if !t.enabled { continue; }
                t.stage = t.stage.wrapping_add(1);
                let target = t.target;
                if t.stage == target || (target == 0 && t.stage == 0) {
                    t.stage = 0;
                    t.out = (t.out + 1) & 0x0F;
                }
            }
        }
        self.dsp_div += cycles;
        while self.dsp_div >= 32 {
            self.dsp_div -= 32;
            self.dsp.sample(&mut self.ram);
        }
    }

    // ------------------------------------------------------------------ boot loader (HLE)
    fn boot_step(&mut self) -> u32 {
        match self.boot {
            Boot::Off => {}
            Boot::Init => {
                for b in self.ram[0..0xF0].iter_mut() { *b = 0; }
                self.sp = 0xEF;
                self.ports_out[0] = 0xAA;
                self.ports_out[1] = 0xBB;
                self.boot = Boot::WaitKick;
                return 64;
            }
            Boot::WaitKick => {
                if self.ports_in[0] == 0xCC { self.boot = Boot::Start; }
            }
            Boot::Start => {
                let addr = self.ports_in[2] as u16 | (self.ports_in[3] as u16) << 8;
                self.ram[0] = addr as u8;
                self.ram[1] = (addr >> 8) as u8;
                self.boot_addr = addr;
                self.ports_out[0] = self.ports_in[0];
                if self.ports_in[1] == 0 {
                    // run the uploaded program
                    self.a = 0;
                    self.x = 0;
                    self.y = 0;
                    self.psw = Z;
                    self.pc = addr;
                    self.boot = Boot::Off;
                } else {
                    self.boot = Boot::WaitZero;
                }
            }
            Boot::WaitZero => {
                if self.ports_in[0] == 0 { self.boot_idx = 0; self.boot = Boot::Transfer; }
            }
            Boot::Transfer => {
                let p0 = self.ports_in[0];
                if p0 == self.boot_idx {
                    // like the real loader, pick up the data byte a few cycles later (the main CPU
                    // writes the counter and the byte back to back)
                    self.boot = Boot::TransferRead;
                    return 4;
                } else if (self.boot_idx.wrapping_sub(p0) as i8) < 0 {
                    self.boot = Boot::Start;
                }
            }
            Boot::TransferRead => {
                let v = self.ports_in[1];
                self.ports_out[0] = self.boot_idx;
                self.boot = Boot::Transfer;
                let at = self.boot_addr.wrapping_add(self.boot_idx as u16);
                self.ram[at as usize] = v;
                self.boot_idx = self.boot_idx.wrapping_add(1);
                if self.boot_idx == 0 { self.boot_addr = self.boot_addr.wrapping_add(0x100); }
            }
        }
        8
    }

    // ------------------------------------------------------------------ memory
    fn read(&mut self, a: u16) -> u8 {
        match a {
            0xF0..=0xFF => match a {
                0xF2 => self.dsp_addr,
                0xF3 => self.dsp.read(self.dsp_addr),
                0xF4..=0xF7 => self.ports_in[(a - 0xF4) as usize],
                0xFD..=0xFF => { let t = &mut self.timers[(a - 0xFD) as usize]; let v = t.out; t.out = 0; v }
                0xF8 | 0xF9 => self.ram[a as usize],
                _ => 0,
            },
            _ => self.ram[a as usize],
        }
    }
    fn write(&mut self, a: u16, v: u8) {
        if (0xF0..=0xFF).contains(&a) {
            match a {
                0xF1 => {
                    for k in 0..3 {
                        let on = v & (1 << k) != 0;
                        if on && !self.timers[k].enabled { self.timers[k].stage = 0; self.timers[k].out = 0; }
                        self.timers[k].enabled = on;
                    }
                    if v & 0x10 != 0 { self.ports_in[0] = 0; self.ports_in[1] = 0; }
                    if v & 0x20 != 0 { self.ports_in[2] = 0; self.ports_in[3] = 0; }
                    self.control = v;
                }
                0xF2 => self.dsp_addr = v,
                0xF3 => self.dsp.write(self.dsp_addr, v),
                0xF4..=0xF7 => self.ports_out[(a - 0xF4) as usize] = v,
                0xFA..=0xFC => self.timers[(a - 0xFA) as usize].target = v,
                _ => {}
            }
        }
        self.ram[a as usize] = v;
    }

    fn fetch(&mut self) -> u8 { let v = self.read(self.pc); self.pc = self.pc.wrapping_add(1); v }
    fn fetch16(&mut self) -> u16 { let lo = self.fetch() as u16; lo | (self.fetch() as u16) << 8 }
    fn dp(&self, o: u8) -> u16 { (if self.psw & P != 0 { 0x100 } else { 0 }) | o as u16 }
    fn rd_dp(&mut self, o: u8) -> u8 { let a = self.dp(o); self.read(a) }
    fn wr_dp(&mut self, o: u8, v: u8) { let a = self.dp(o); self.write(a, v) }
    fn rd_dp16(&mut self, o: u8) -> u16 { let lo = self.rd_dp(o) as u16; lo | (self.rd_dp(o.wrapping_add(1)) as u16) << 8 }
    fn wr_dp16(&mut self, o: u8, v: u16) { self.wr_dp(o, v as u8); self.wr_dp(o.wrapping_add(1), (v >> 8) as u8) }
    fn push(&mut self, v: u8) { let a = 0x100 | self.sp as u16; self.write(a, v); self.sp = self.sp.wrapping_sub(1); }
    fn pull(&mut self) -> u8 { self.sp = self.sp.wrapping_add(1); self.read(0x100 | self.sp as u16) }

    fn nz(&mut self, v: u8) { self.psw = (self.psw & !(N | Z)) | (v & N) | if v == 0 { Z } else { 0 }; }
    fn nz16(&mut self, v: u16) { self.psw = (self.psw & !(N | Z)) | ((v >> 8) as u8 & N) | if v == 0 { Z } else { 0 }; }

    fn adc(&mut self, a: u8, b: u8) -> u8 {
        let r = a as u16 + b as u16 + (self.psw & C) as u16;
        let res = r as u8;
        self.psw &= !(V | H | C);
        if !(a ^ b) & (a ^ res) & 0x80 != 0 { self.psw |= V; }
        if (a ^ b ^ res) & 0x10 != 0 { self.psw |= H; }
        if r > 0xFF { self.psw |= C; }
        self.nz(res);
        res
    }
    fn sbc(&mut self, a: u8, b: u8) -> u8 { self.adc(a, !b) }
    fn cmp(&mut self, a: u8, b: u8) {
        let r = a.wrapping_sub(b);
        self.psw = (self.psw & !C) | if a >= b { C } else { 0 };
        self.nz(r);
    }
    fn or(&mut self, a: u8, b: u8) -> u8 { let r = a | b; self.nz(r); r }
    fn and(&mut self, a: u8, b: u8) -> u8 { let r = a & b; self.nz(r); r }
    fn eor(&mut self, a: u8, b: u8) -> u8 { let r = a ^ b; self.nz(r); r }
    fn asl(&mut self, v: u8) -> u8 { self.psw = (self.psw & !C) | (v >> 7); let r = v << 1; self.nz(r); r }
    fn lsr(&mut self, v: u8) -> u8 { self.psw = (self.psw & !C) | (v & 1); let r = v >> 1; self.nz(r); r }
    fn rol(&mut self, v: u8) -> u8 { let c = self.psw & C; self.psw = (self.psw & !C) | (v >> 7); let r = v << 1 | c; self.nz(r); r }
    fn ror(&mut self, v: u8) -> u8 { let c = self.psw & C; self.psw = (self.psw & !C) | (v & 1); let r = v >> 1 | c << 7; self.nz(r); r }
    fn inc(&mut self, v: u8) -> u8 { let r = v.wrapping_add(1); self.nz(r); r }
    fn dec(&mut self, v: u8) -> u8 { let r = v.wrapping_sub(1); self.nz(r); r }

    fn branch(&mut self, cond: bool) -> u32 {
        let off = self.fetch() as i8;
        if cond { self.pc = self.pc.wrapping_add(off as u16); 2 } else { 0 }
    }

    fn mem_bit(&mut self) -> (u16, u8) {
        let w = self.fetch16();
        (w & 0x1FFF, (w >> 13) as u8)
    }

    /// Reads the operand of an "A op x" instruction for opcode columns 4-8 (first half of the
    /// map); returns None for opcodes that aren't of that shape.
    fn alu_operand(&mut self, op: u8) -> Option<u8> {
        Some(match op & 0x1F {
            0x04 => { let o = self.fetch(); self.rd_dp(o) }
            0x14 => { let o = self.fetch().wrapping_add(self.x); self.rd_dp(o) }
            0x05 => { let a = self.fetch16(); self.read(a) }
            0x15 => { let a = self.fetch16().wrapping_add(self.x as u16); self.read(a) }
            0x06 => { let a = self.dp(self.x); self.read(a) }
            0x16 => { let a = self.fetch16().wrapping_add(self.y as u16); self.read(a) }
            0x07 => { let o = self.fetch().wrapping_add(self.x); let p = self.rd_dp16(o); self.read(p) }
            0x17 => { let o = self.fetch(); let p = self.rd_dp16(o).wrapping_add(self.y as u16); self.read(p) }
            0x08 => self.fetch(),
            _ => return None,
        })
    }

    fn step(&mut self) -> u32 {
        let op = self.fetch();
        let mut extra = 0;
        let hi = op >> 4;
        match op {
            // ---- A op operand, for OR/AND/EOR/CMP/ADC/SBC (rows 0-B, columns 4-8)
            _ if op < 0xC0 && matches!(op & 0x0F, 0x04..=0x08) && !(op & 0x0F == 0x08 && op & 0x10 != 0) => {
                let v = self.alu_operand(op).unwrap();
                match hi >> 1 {
                    0 => self.a = self.or(self.a, v),
                    1 => self.a = self.and(self.a, v),
                    2 => self.a = self.eor(self.a, v),
                    3 => self.cmp(self.a, v),
                    4 => self.a = self.adc(self.a, v),
                    _ => self.a = self.sbc(self.a, v),
                }
            }
            // ---- memory op memory: dd,ds (x9 even rows), (X),(Y) (x9 odd rows), d,#imm (x8 odd rows)
            _ if op < 0xC0 && (op & 0x0F == 0x09 || (op & 0x0F == 0x08 && op & 0x10 != 0)) => {
                let (src, dst_addr) = if op & 0x0F == 0x08 {
                    let imm = self.fetch();
                    let d = self.fetch();
                    (imm, self.dp(d))
                } else if op & 0x10 == 0 {
                    let s = self.fetch();
                    let sv = self.rd_dp(s);
                    let d = self.fetch();
                    (sv, self.dp(d))
                } else {
                    let ya = self.dp(self.y);
                    let sv = self.read(ya);
                    (sv, self.dp(self.x))
                };
                let dv = self.read(dst_addr);
                let r = match hi >> 1 {
                    0 => Some(self.or(dv, src)),
                    1 => Some(self.and(dv, src)),
                    2 => Some(self.eor(dv, src)),
                    3 => { self.cmp(dv, src); None }
                    4 => Some(self.adc(dv, src)),
                    _ => Some(self.sbc(dv, src)),
                };
                if let Some(r) = r { self.write(dst_addr, r); }
            }

            // ---- column 0
            0x00 => {}
            0x10 => extra = self.branch(self.psw & N == 0),
            0x20 => self.psw &= !P,
            0x30 => extra = self.branch(self.psw & N != 0),
            0x40 => self.psw |= P,
            0x50 => extra = self.branch(self.psw & V == 0),
            0x60 => self.psw &= !C,
            0x70 => extra = self.branch(self.psw & V != 0),
            0x80 => self.psw |= C,
            0x90 => extra = self.branch(self.psw & C == 0),
            0xA0 => self.psw |= I,
            0xB0 => extra = self.branch(self.psw & C != 0),
            0xC0 => self.psw &= !I,
            0xD0 => extra = self.branch(self.psw & Z == 0),
            0xE0 => self.psw &= !(V | H),
            0xF0 => extra = self.branch(self.psw & Z != 0),

            // ---- TCALL n
            _ if op & 0x0F == 0x01 => {
                let pc = self.pc;
                self.push((pc >> 8) as u8);
                self.push(pc as u8);
                let v = 0xFFDE - (hi as u16) * 2;
                let lo = self.read(v) as u16;
                self.pc = lo | (self.read(v + 1) as u16) << 8;
            }
            // ---- SET1 / CLR1 d.n
            _ if op & 0x0F == 0x02 => {
                let o = self.fetch();
                let bit = 1 << (hi >> 1);
                let v = self.rd_dp(o);
                let r = if hi & 1 == 0 { v | bit } else { v & !bit };
                self.wr_dp(o, r);
            }
            // ---- BBS / BBC d.n, rel
            _ if op & 0x0F == 0x03 => {
                let o = self.fetch();
                let v = self.rd_dp(o);
                let set = v & (1 << (hi >> 1)) != 0;
                extra = self.branch(if hi & 1 == 0 { set } else { !set });
            }

            // ---- MOV stores (column 4-7 rows C/D) and loads (rows E/F)
            0xC4 => { let o = self.fetch(); self.wr_dp(o, self.a) }
            0xD4 => { let o = self.fetch().wrapping_add(self.x); self.wr_dp(o, self.a) }
            0xC5 => { let a = self.fetch16(); self.write(a, self.a) }
            0xD5 => { let a = self.fetch16().wrapping_add(self.x as u16); self.write(a, self.a) }
            0xC6 => { let a = self.dp(self.x); self.write(a, self.a) }
            0xD6 => { let a = self.fetch16().wrapping_add(self.y as u16); self.write(a, self.a) }
            0xC7 => { let o = self.fetch().wrapping_add(self.x); let p = self.rd_dp16(o); self.write(p, self.a) }
            0xD7 => { let o = self.fetch(); let p = self.rd_dp16(o).wrapping_add(self.y as u16); self.write(p, self.a) }
            0xE4 | 0xF4 | 0xE5 | 0xF5 | 0xE6 | 0xF6 | 0xE7 | 0xF7 | 0xE8 => {
                let v = self.alu_operand(op).unwrap();
                self.a = v;
                self.nz(v);
            }
            0xC8 => { let v = self.fetch(); self.cmp(self.x, v) }
            0xD8 => { let o = self.fetch(); self.wr_dp(o, self.x) }
            0xF8 => { let o = self.fetch(); let v = self.rd_dp(o); self.x = v; self.nz(v) }
            0xC9 => { let a = self.fetch16(); self.write(a, self.x) }
            0xD9 => { let o = self.fetch().wrapping_add(self.y); self.wr_dp(o, self.x) }
            0xE9 => { let a = self.fetch16(); let v = self.read(a); self.x = v; self.nz(v) }
            0xF9 => { let o = self.fetch().wrapping_add(self.y); let v = self.rd_dp(o); self.x = v; self.nz(v) }

            // ---- column A: bit ops and 16-bit ops
            0x0A | 0x2A | 0x4A | 0x6A | 0x8A | 0xAA => {
                let (a, b) = self.mem_bit();
                let bit = (self.read(a) >> b) & 1;
                let c = self.psw & C;
                let r = match op {
                    0x0A => c | bit,
                    0x2A => c | (bit ^ 1),
                    0x4A => c & bit,
                    0x6A => c & (bit ^ 1),
                    0x8A => c ^ bit,
                    _ => bit,
                };
                self.psw = (self.psw & !C) | r;
            }
            0xCA => {
                let (a, b) = self.mem_bit();
                let v = self.read(a);
                let r = (v & !(1 << b)) | ((self.psw & C) << b);
                self.write(a, r);
            }
            0xEA => {
                let (a, b) = self.mem_bit();
                let v = self.read(a);
                self.write(a, v ^ (1 << b));
            }
            0x1A => { let o = self.fetch(); let v = self.rd_dp16(o).wrapping_sub(1); self.wr_dp16(o, v); self.nz16(v) }
            0x3A => { let o = self.fetch(); let v = self.rd_dp16(o).wrapping_add(1); self.wr_dp16(o, v); self.nz16(v) }
            0x5A => {
                let o = self.fetch();
                let w = self.rd_dp16(o);
                let ya = (self.y as u16) << 8 | self.a as u16;
                self.psw = (self.psw & !C) | if ya >= w { C } else { 0 };
                self.nz16(ya.wrapping_sub(w));
            }
            0x7A | 0x9A => {
                let o = self.fetch();
                let w = self.rd_dp16(o);
                let ya = (self.y as u16) << 8 | self.a as u16;
                self.psw &= !(V | H | C);
                let res;
                if op == 0x7A {
                    let r = ya as u32 + w as u32;
                    res = r as u16;
                    if r > 0xFFFF { self.psw |= C; }
                    if !(ya ^ w) & (ya ^ res) & 0x8000 != 0 { self.psw |= V; }
                    if (ya ^ w ^ res) & 0x1000 != 0 { self.psw |= H; }
                } else {
                    res = ya.wrapping_sub(w);
                    if ya >= w { self.psw |= C; }
                    if (ya ^ w) & (ya ^ res) & 0x8000 != 0 { self.psw |= V; }
                    if (ya ^ w ^ res) & 0x1000 == 0 { self.psw |= H; }
                }
                self.a = res as u8;
                self.y = (res >> 8) as u8;
                self.nz16(res);
            }
            0xBA => { let o = self.fetch(); let w = self.rd_dp16(o); self.a = w as u8; self.y = (w >> 8) as u8; self.nz16(w) }
            0xDA => { let o = self.fetch(); let ya = (self.y as u16) << 8 | self.a as u16; self.wr_dp16(o, ya) }
            0xFA => { let s = self.fetch(); let v = self.rd_dp(s); let d = self.fetch(); self.wr_dp(d, v) }

            // ---- column B / C: shifts, INC/DEC, Y moves
            0x0B | 0x1B | 0x2B | 0x3B | 0x4B | 0x5B | 0x6B | 0x7B | 0x8B | 0x9B | 0xAB | 0xBB
            | 0x0C | 0x2C | 0x4C | 0x6C | 0x8C | 0xAC => {
                let addr = match op & 0x1F {
                    0x0B => { let o = self.fetch(); self.dp(o) }
                    0x1B => { let o = self.fetch().wrapping_add(self.x); self.dp(o) }
                    _ => self.fetch16(),
                };
                let v = self.read(addr);
                let r = match hi >> 1 {
                    0 => self.asl(v),
                    1 => self.rol(v),
                    2 => self.lsr(v),
                    3 => self.ror(v),
                    4 => self.dec(v),
                    _ => self.inc(v),
                };
                self.write(addr, r);
            }
            0x1C => self.a = self.asl(self.a),
            0x3C => self.a = self.rol(self.a),
            0x5C => self.a = self.lsr(self.a),
            0x7C => self.a = self.ror(self.a),
            0x9C => self.a = self.dec(self.a),
            0xBC => self.a = self.inc(self.a),
            0xCB => { let o = self.fetch(); self.wr_dp(o, self.y) }
            0xDB => { let o = self.fetch().wrapping_add(self.x); self.wr_dp(o, self.y) }
            0xEB => { let o = self.fetch(); let v = self.rd_dp(o); self.y = v; self.nz(v) }
            0xFB => { let o = self.fetch().wrapping_add(self.x); let v = self.rd_dp(o); self.y = v; self.nz(v) }
            0xCC => { let a = self.fetch16(); self.write(a, self.y) }
            0xDC => self.y = self.dec(self.y),
            0xEC => { let a = self.fetch16(); let v = self.read(a); self.y = v; self.nz(v) }
            0xFC => self.y = self.inc(self.y),

            // ---- column D
            0x0D => { let p = self.psw; self.push(p) }
            0x1D => self.x = self.dec(self.x),
            0x2D => { let a = self.a; self.push(a) }
            0x3D => self.x = self.inc(self.x),
            0x4D => { let x = self.x; self.push(x) }
            0x5D => { self.x = self.a; self.nz(self.x) }
            0x6D => { let y = self.y; self.push(y) }
            0x7D => { self.a = self.x; self.nz(self.a) }
            0x8D => { self.y = self.fetch(); self.nz(self.y) }
            0x9D => { self.x = self.sp; self.nz(self.x) }
            0xAD => { let v = self.fetch(); self.cmp(self.y, v) }
            0xBD => self.sp = self.x,
            0xCD => { self.x = self.fetch(); self.nz(self.x) }
            0xDD => { self.a = self.y; self.nz(self.a) }
            0xED => self.psw ^= C,
            0xFD => { self.y = self.a; self.nz(self.y) }

            // ---- column E
            0x0E | 0x4E => {
                let a = self.fetch16();
                let v = self.read(a);
                let r = self.a.wrapping_sub(v);
                self.nz(r);
                self.write(a, if op == 0x0E { v | self.a } else { v & !self.a });
            }
            0x1E => { let a = self.fetch16(); let v = self.read(a); self.cmp(self.x, v) }
            0x3E => { let o = self.fetch(); let v = self.rd_dp(o); self.cmp(self.x, v) }
            0x5E => { let a = self.fetch16(); let v = self.read(a); self.cmp(self.y, v) }
            0x7E => { let o = self.fetch(); let v = self.rd_dp(o); self.cmp(self.y, v) }
            0x2E => { let o = self.fetch(); let v = self.rd_dp(o); extra = self.branch(self.a != v) }
            0xDE => { let o = self.fetch().wrapping_add(self.x); let v = self.rd_dp(o); extra = self.branch(self.a != v) }
            0x6E => { let o = self.fetch(); let v = self.rd_dp(o).wrapping_sub(1); self.wr_dp(o, v); extra = self.branch(v != 0) }
            0xFE => { self.y = self.y.wrapping_sub(1); let y = self.y; extra = self.branch(y != 0) }
            0x8E => self.psw = self.pull(),
            0xAE => self.a = self.pull(),
            0xCE => self.x = self.pull(),
            0xEE => self.y = self.pull(),
            0x9E => {
                let ya = (self.y as u32) << 8 | self.a as u32;
                let x = self.x as u32;
                self.psw &= !(V | H);
                if self.y as u32 >= x { self.psw |= V; }
                if (self.y & 15) >= (self.x & 15) { self.psw |= H; }
                if (self.y as u32) < (x << 1) {
                    self.a = (ya / x.max(1)) as u8;
                    self.y = (ya % x.max(1)) as u8;
                    if x == 0 { self.a = 0xFF; self.y = (ya >> 8) as u8; }
                } else {
                    let d = 256 - x;
                    let n = ya - (x << 9);
                    self.a = (255 - n / d) as u8;
                    self.y = (x + n % d) as u8;
                }
                self.nz(self.a);
            }
            0xBE => {
                let mut a = self.a;
                if self.psw & C == 0 || a > 0x99 { a = a.wrapping_sub(0x60); self.psw &= !C; }
                if self.psw & H == 0 || (a & 0x0F) > 9 { a = a.wrapping_sub(6); }
                self.a = a;
                self.nz(a);
            }

            // ---- column F
            0x0F => {
                let pc = self.pc;
                self.push((pc >> 8) as u8);
                self.push(pc as u8);
                let p = self.psw;
                self.push(p);
                self.psw = (self.psw | B) & !I;
                let lo = self.read(0xFFDE) as u16;
                self.pc = lo | (self.read(0xFFDF) as u16) << 8;
            }
            0x1F => {
                let a = self.fetch16().wrapping_add(self.x as u16);
                let lo = self.read(a) as u16;
                self.pc = lo | (self.read(a.wrapping_add(1)) as u16) << 8;
            }
            0x2F => extra = self.branch(true),
            0x3F => {
                let a = self.fetch16();
                let pc = self.pc;
                self.push((pc >> 8) as u8);
                self.push(pc as u8);
                self.pc = a;
            }
            0x4F => {
                let u = self.fetch();
                let pc = self.pc;
                self.push((pc >> 8) as u8);
                self.push(pc as u8);
                self.pc = 0xFF00 | u as u16;
            }
            0x5F => self.pc = self.fetch16(),
            0x6F => { let lo = self.pull() as u16; self.pc = lo | (self.pull() as u16) << 8 }
            0x7F => { self.psw = self.pull(); let lo = self.pull() as u16; self.pc = lo | (self.pull() as u16) << 8 }
            0x8F => { let v = self.fetch(); let d = self.fetch(); self.wr_dp(d, v) }
            0x9F => { self.a = self.a.rotate_left(4); self.nz(self.a) }
            0xAF => { let a = self.dp(self.x); self.write(a, self.a); self.x = self.x.wrapping_add(1) }
            0xBF => { let a = self.dp(self.x); let v = self.read(a); self.a = v; self.nz(v); self.x = self.x.wrapping_add(1) }
            0xCF => {
                let r = self.y as u16 * self.a as u16;
                self.a = r as u8;
                self.y = (r >> 8) as u8;
                self.nz(self.y);
            }
            0xDF => {
                let mut a = self.a;
                if self.psw & C != 0 || a > 0x99 { a = a.wrapping_add(0x60); self.psw |= C; }
                if self.psw & H != 0 || (a & 0x0F) > 9 { a = a.wrapping_add(6); }
                self.a = a;
                self.nz(a);
            }
            0xEF | 0xFF => { self.sleeping = true; self.pc = self.pc.wrapping_sub(1); }
            _ => {}
        }
        // Re-entering the boot loader (some games jump back to it to load more data).
        if self.pc >= 0xFFC0 && self.control & 0x80 != 0 { self.boot = Boot::Init; }
        CYCLES[op as usize] as u32 + extra
    }
}
