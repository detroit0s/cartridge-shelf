//! The Lynx's Suzy: the sprite engine (sprite control blocks chained in RAM, four quadrants, 8.8
//! scaling with stretch and tilt, packed and literal pixel data of 1 to 4 bits, eight sprite types
//! with their collision rules, the collision buffer and depository, the everon bit), the 16 x 16
//! multiplier with accumulate and the 32 / 16 divider, the joystick and switches.

use crate::prelude::*;

const W: i32 = 160;
const H: i32 = 102;

crate::snap_struct!(Suzy {
    regs, abcd, efgh, jklm, np, sign_ab, sign_cd, mathbit, sprctl0, sprctl1, sprcoll, sprinit, busen, sprgo, sprsys, pen, joystick, switches, collision, everon_hit,
});
pub struct Suzy {
    /// the 24 16-bit registers at 0xFC00-0xFC2F
    pub regs: [u16; 24],
    abcd: u32, efgh: u32, jklm: u32, np: u16,
    sign_ab: i8, sign_cd: i8,
    mathbit: bool,
    sprctl0: u8, sprctl1: u8, sprcoll: u8, sprinit: u8,
    busen: u8, pub sprgo: u8, sprsys: u8,
    pen: [u8; 16],
    pub joystick: u8, pub switches: u8,
    collision: u8,
    everon_hit: bool,
}

const TMPADR: usize = 0; const TILTACUM: usize = 1; const HOFF: usize = 2; const VOFF: usize = 3; const VIDBAS: usize = 4; const COLLBAS: usize = 5; const VIDADR: usize = 6; const COLLADR: usize = 7;
const SCBNEXT: usize = 8; const SPRDLINE: usize = 9; const HPOSSTRT: usize = 10; const VPOSSTRT: usize = 11; const SPRHSIZ: usize = 12; const SPRVSIZ: usize = 13; const STRETCH: usize = 14; const TILT: usize = 15;
const SPRDOFF: usize = 16; const SPRVPOS: usize = 17; const COLLOFF: usize = 18; const VSIZACUM: usize = 19; const HSIZOFF: usize = 20; const VSIZOFF: usize = 21; const SCBADR: usize = 22; const PROCADR: usize = 23;

impl Suzy {
    pub fn new() -> Suzy {
        let mut s = Suzy { regs: [0; 24], abcd: 0xFFFF_FFFF, efgh: 0xFFFF_FFFF, jklm: 0xFFFF_FFFF, np: 0xFFFF, sign_ab: 1, sign_cd: 1, mathbit: false, sprctl0: 0, sprctl1: 0, sprcoll: 0, sprinit: 0, busen: 0, sprgo: 0, sprsys: 0, pen: [0; 16], joystick: 0, switches: 0, collision: 0, everon_hit: false };
        s.regs[HSIZOFF] = 0x7F; s.regs[VSIZOFF] = 0x7F;
        for i in 0..16 { s.pen[i] = i as u8; }
        s
    }
    pub fn read(&self, a: u16) -> u8 {
        let r = (a & 0xFF) as u8;
        match r {
            0x00..=0x2F => { let v = self.regs[(r >> 1) as usize]; if r & 1 == 0 { v as u8 } else { (v >> 8) as u8 } }
            0x52 => self.abcd as u8, 0x53 => (self.abcd >> 8) as u8, 0x54 => (self.abcd >> 16) as u8, 0x55 => (self.abcd >> 24) as u8,
            0x56 => self.np as u8, 0x57 => (self.np >> 8) as u8,
            0x60 => self.efgh as u8, 0x61 => (self.efgh >> 8) as u8, 0x62 => (self.efgh >> 16) as u8, 0x63 => (self.efgh >> 24) as u8,
            0x6C => self.jklm as u8, 0x6D => (self.jklm >> 8) as u8, 0x6E => (self.jklm >> 16) as u8, 0x6F => (self.jklm >> 24) as u8,
            0x88 => 0x01,
            0x92 => (self.sprsys & 0x1A) | if self.mathbit { 0x40 } else { 0 },
            0xB0 => {
                let j = self.joystick;
                if self.sprsys & 8 != 0 { j } else { (j & 0x0F) | ((j & 0x10) << 1) | ((j & 0x20) >> 1) | ((j & 0x40) << 1) | ((j & 0x80) >> 1) }
            }
            0xB1 => self.switches,
            _ => 0xFF,
        }
    }
    /// A write; RCART0 / RCART1 are the machine's (it owns the cartridge).
    pub fn write(&mut self, a: u16, v: u8) {
        let r = (a & 0xFF) as u8;
        match r {
            0x00..=0x2F => { let i = (r >> 1) as usize; if r & 1 == 0 { self.regs[i] = v as u16; } else { self.regs[i] = (self.regs[i] & 0xFF) | (v as u16) << 8; } }
            0x52 => { self.abcd = (self.abcd & 0xFFFF_0000) | v as u32; }                                                   // D (C = 0)
            0x53 => { self.abcd = (self.abcd & 0xFFFF_00FF) | (v as u32) << 8; self.sign_cd = self.signify((self.abcd & 0xFFFF) as u16, 0); }
            0x54 => { self.abcd = (self.abcd & 0x0000_FFFF) | (v as u32) << 16; }                                           // B (A = 0)
            0x55 => { self.abcd = (self.abcd & 0x00FF_FFFF) | (v as u32) << 24; self.sign_ab = self.signify((self.abcd >> 16) as u16, 1); self.multiply(); }
            0x56 => self.np = v as u16, 0x57 => self.np = (self.np & 0xFF) | (v as u16) << 8,
            0x60 => self.efgh = (self.efgh & 0xFFFF_0000) | v as u32, 0x61 => self.efgh = (self.efgh & 0xFFFF_00FF) | (v as u32) << 8,
            0x62 => self.efgh = (self.efgh & 0x0000_FFFF) | (v as u32) << 16,
            0x63 => { self.efgh = (self.efgh & 0x00FF_FFFF) | (v as u32) << 24; self.divide(); }
            0x6C => { self.jklm = (self.jklm & 0xFFFF_0000) | v as u32; self.mathbit = false; }
            0x6D => self.jklm = (self.jklm & 0xFFFF_00FF) | (v as u32) << 8,
            0x6E => self.jklm = (self.jklm & 0x0000_FFFF) | (v as u32) << 16,
            0x6F => self.jklm = (self.jklm & 0x00FF_FFFF) | (v as u32) << 24,
            0x80 => self.sprctl0 = v, 0x81 => self.sprctl1 = v, 0x82 => self.sprcoll = v, 0x83 => self.sprinit = v,
            0x90 => self.busen = v, 0x91 => self.sprgo = v,
            0x92 => { self.sprsys = v & 0xFA; if v & 4 != 0 { self.sprsys &= !4; } }
            _ => {}
        }
    }
    /// Signed-math conversion: the magnitude into the register pair, the sign returned.
    fn signify(&mut self, v: u16, which: u8) -> i8 {
        if self.sprsys & 0x80 == 0 { return 1; }
        if v.wrapping_sub(1) & 0x8000 != 0 {
            let mag = (!v).wrapping_add(1);
            if which == 0 { self.abcd = (self.abcd & 0xFFFF_0000) | mag as u32; } else { self.abcd = (self.abcd & 0x0000_FFFF) | (mag as u32) << 16; }
            -1
        } else { 1 }
    }
    fn multiply(&mut self) {
        self.mathbit = false;
        let ab = (self.abcd >> 16) & 0xFFFF; let cd = self.abcd & 0xFFFF;
        let mut r = ab * cd;
        if self.sprsys & 0x80 != 0 && self.sign_ab != self.sign_cd { r = (!r).wrapping_add(1); }
        self.efgh = r;
        if self.sprsys & 0x40 != 0 { self.jklm = self.jklm.wrapping_add(r); }
    }
    fn divide(&mut self) {
        self.mathbit = false;
        if self.np == 0 { self.abcd = 0xFFFF_FFFF; self.jklm = 0; self.mathbit = true; }
        else { self.abcd = self.efgh / self.np as u32; self.jklm = self.efgh % self.np as u32; }
    }

    // ---- the sprite engine
    /// Paints every sprite of the chain starting at SCBNEXT; the cycles it took (16 MHz units).
    pub fn paint_sprites(&mut self, ram: &mut [u8]) -> u32 {
        if self.busen & 1 == 0 || self.sprgo & 1 == 0 { return 0; }
        let mut cycles = 0u32;
        let mut count = 0;
        while self.regs[SCBNEXT] & 0xFF00 != 0 {
            count += 1; if count > 4096 { break; }
            cycles += self.paint_one(ram);
        }
        self.sprgo &= !1;
        cycles
    }
    fn paint_one(&mut self, ram: &mut [u8]) -> u32 {
        let rd = |ram: &[u8], a: u16| ram[a as usize];
        let rd16 = |ram: &[u8], a: u16| ram[a as usize] as u16 | (ram[a.wrapping_add(1) as usize] as u16) << 8;
        let mut cycles = 5u32 * 5;
        let scb = self.regs[SCBNEXT];
        self.regs[SCBADR] = scb;
        self.sprctl0 = rd(ram, scb); self.sprctl1 = rd(ram, scb + 1); self.sprcoll = rd(ram, scb + 2);
        self.regs[SCBNEXT] = rd16(ram, scb + 3);
        if self.sprctl1 & 4 != 0 { return cycles; }
        cycles += 6 * 5;
        self.regs[SPRDLINE] = rd16(ram, scb + 5); self.regs[HPOSSTRT] = rd16(ram, scb + 7); self.regs[VPOSSTRT] = rd16(ram, scb + 9);
        let depth = (self.sprctl1 >> 4) & 3;
        let mut p = scb + 11;
        if depth >= 1 { self.regs[SPRHSIZ] = rd16(ram, p); self.regs[SPRVSIZ] = rd16(ram, p + 2); p += 4; cycles += 4 * 5; }
        if depth >= 2 { self.regs[STRETCH] = rd16(ram, p); p += 2; cycles += 2 * 5; }
        if depth >= 3 { self.regs[TILT] = rd16(ram, p); p += 2; cycles += 2 * 5; }
        if self.sprctl1 & 8 == 0 { for i in 0..8 { let b = rd(ram, p + i); self.pen[(i * 2) as usize] = b >> 4; self.pen[(i * 2 + 1) as usize] = b & 0xF; } cycles += 8 * 5; }
        self.collision = 0; self.everon_hit = false;
        let kind = self.sprctl0 & 7;
        let bpp = ((self.sprctl0 >> 6) & 3) as u32 + 1;
        let (hflip, vflip) = (self.sprctl0 & 0x20 != 0, self.sprctl0 & 0x10 != 0);
        let literal = self.sprctl1 & 0x80 != 0;
        let collide = self.sprcoll & 0x20 == 0 && self.sprsys & 0x20 == 0;
        let number = self.sprcoll & 0xF;
        let vstretch = self.sprsys & 0x10 != 0;
        let (hoff, voff) = (self.regs[HOFF] as i16 as i32, self.regs[VOFF] as i16 as i32);
        let start_quadrant = match (self.sprctl1 & 1 != 0, self.sprctl1 & 2 != 0) { (false, false) => 0, (false, true) => 1, (true, true) => 2, (true, false) => 3 };
        // superclip: when the start is off-screen only the quadrants that reach the screen are drawn
        let (hs, vs) = (self.regs[HPOSSTRT] as i16 as i32, self.regs[VPOSSTRT] as i16 as i32);
        let on_screen_start = hs >= hoff && hs < hoff + W && vs >= voff && vs < voff + H;
        let mut first_hsign = 0i32; let mut first_vsign = 0i32;
        for pass in 0..4 {
            let q = (start_quadrant + pass) & 3;
            let mut hsign = if q == 0 || q == 1 { 1 } else { -1 };
            let mut vsign = if q == 0 || q == 3 { 1 } else { -1 };
            if hflip { hsign = -hsign; } if vflip { vsign = -vsign; }
            if pass == 0 { first_hsign = hsign; first_vsign = vsign; }
            let render = on_screen_start || {
                let (cx, cy) = (hoff + 80, voff + 51);
                let sx = (cx - hs) * hsign; let sy = (cy - vs) * vsign;
                sx >= 0 && sy >= 0 || true
            };
            let mut vpos = self.regs[VPOSSTRT] as i16 as i32 - voff;
            self.regs[TILTACUM] = 0;
            self.regs[VSIZACUM] = if vsign == 1 { self.regs[VSIZOFF] } else { 0 };
            if vsign != first_vsign { vpos += vsign; }
            let hadjust = if hsign != first_hsign { hsign } else { 0 };
            let mut line_ptr = self.regs[SPRDLINE];
            loop {
                self.regs[VSIZACUM] = self.regs[VSIZACUM].wrapping_add(self.regs[SPRVSIZ]);
                let repeats = (self.regs[VSIZACUM] >> 8) as i32;
                self.regs[VSIZACUM] &= 0xFF;
                let offset = rd(ram, line_ptr) as u16;
                if offset == 0 { self.regs[SPRDLINE] = line_ptr; return cycles + self.finish(ram, collide, kind); }
                if offset == 1 { line_ptr = line_ptr.wrapping_add(1); break; }
                if render {
                    for _ in 0..repeats {
                        if vpos < 0 || vpos >= H { vpos += vsign; self.advance_line(depth); continue; }
                        let tilt = (self.regs[TILTACUM] >> 8) as i8 as i32;
                        self.regs[HPOSSTRT] = (self.regs[HPOSSTRT] as i32 + tilt) as u16;
                        self.regs[TILTACUM] &= 0xFF;
                        let mut hpos = self.regs[HPOSSTRT] as i16 as i32 - hoff + hadjust;
                        let mut hsizacum = self.regs[HSIZOFF] as u32;
                        let mut bits = BitReader::new(ram, line_ptr + 1, (offset as u32 - 1) * 8);
                        let mut on_line = false;
                        'pixels: loop {
                            let (pix, run) = if literal {
                                if bits.left < bpp { break; }
                                let v = bits.get(ram, bpp); (v, 1u32)
                            } else {
                                let lit = bits.get(ram, 1); let n = bits.get(ram, 4);
                                if bits.exhausted { break; }
                                if lit == 1 { for _ in 0..n + 1 { let v = bits.get(ram, bpp); if bits.exhausted { break 'pixels; } let c = self.draw_run(ram, &mut hpos, &mut hsizacum, hsign, vpos, v, kind, collide, number, &mut on_line); cycles += c; } continue; }
                                if n == 0 { break; }
                                (bits.get(ram, bpp), n as u32 + 1)
                            };
                            if bits.exhausted && literal { break; }
                            for _ in 0..run { let c = self.draw_run(ram, &mut hpos, &mut hsizacum, hsign, vpos, pix, kind, collide, number, &mut on_line); cycles += c; }
                            if literal && bits.left < bpp { break; }
                        }
                        cycles += bits.refills * 15;
                        vpos += vsign;
                        self.advance_line(depth);
                    }
                    if vstretch { self.regs[SPRVSIZ] = self.regs[SPRVSIZ].wrapping_add(self.regs[STRETCH].wrapping_mul(repeats as u16)); }
                } else {
                    for _ in 0..repeats { vpos += vsign; self.advance_line(depth); }
                }
                line_ptr = line_ptr.wrapping_add(offset);
            }
            self.regs[SPRDLINE] = line_ptr;
        }
        cycles + self.finish(ram, collide, kind)
    }
    fn advance_line(&mut self, depth: u8) {
        if depth >= 2 { self.regs[SPRHSIZ] = self.regs[SPRHSIZ].wrapping_add(self.regs[STRETCH]); }
        if depth >= 3 { self.regs[TILTACUM] = self.regs[TILTACUM].wrapping_add(self.regs[TILT]); }
    }
    fn finish(&mut self, ram: &mut [u8], collide: bool, kind: u8) -> u32 {
        let dep = self.regs[SCBADR].wrapping_add(self.regs[COLLOFF]) as usize;
        if collide && matches!(kind, 2 | 3 | 4 | 6 | 7) { ram[dep] = self.collision; }
        if self.sprgo & 4 != 0 { if self.everon_hit { ram[dep] &= !0x80; } else { ram[dep] |= 0x80; } }
        0
    }
    /// One source pixel, stretched by HSIZACUM; returns the cycles spent.
    #[allow(clippy::too_many_arguments)]
    fn draw_run(&mut self, ram: &mut [u8], hpos: &mut i32, hsizacum: &mut u32, hsign: i32, vpos: i32, raw: u8, kind: u8, collide: bool, number: u8, on_line: &mut bool) -> u32 {
        let pix = self.pen[(raw & 0xF) as usize];
        *hsizacum += self.regs[SPRHSIZ] as u32;
        let n = *hsizacum >> 8;
        *hsizacum &= 0xFF;
        let mut cycles = 0;
        for _ in 0..n {
            if *hpos >= 0 && *hpos < W {
                *on_line = true;
                self.everon_hit = true;
                cycles += self.pixel(ram, *hpos as usize, vpos as usize, pix, kind, collide, number);
            } else if *on_line { break; }
            *hpos += hsign;
        }
        cycles
    }
    fn pixel(&mut self, ram: &mut [u8], x: usize, y: usize, pix: u8, kind: u8, collide: bool, number: u8) -> u32 {
        let vaddr = (self.regs[VIDBAS] as usize + y * 80 + x / 2) & 0xFFFF;
        let caddr = (self.regs[COLLBAS] as usize + y * 80 + x / 2) & 0xFFFF;
        let even = x & 1 == 0;
        let mut cycles = 0;
        let put = |ram: &mut [u8], a: usize, v: u8| { if even { ram[a] = (ram[a] & 0x0F) | v << 4; } else { ram[a] = (ram[a] & 0xF0) | v; } };
        let get = |ram: &[u8], a: usize| if even { ram[a] >> 4 } else { ram[a] & 0xF };
        let mut coll_max = |s: &mut Suzy, ram: &mut [u8]| { let old = get(ram, caddr); if old > s.collision { s.collision = old; } put(ram, caddr, number); 3 };
        match kind {
            0 => { put(ram, vaddr, pix); cycles += 2; if collide && pix != 0xE { put(ram, caddr, number); cycles += 2; } }
            1 => { put(ram, vaddr, pix); cycles += 2; }
            2 => { if pix != 0 && pix != 0xE && pix != 0xF { put(ram, vaddr, pix); cycles += 2; } if collide && pix != 0 && pix != 0xE { cycles += coll_max(self, ram); } }
            3 => { if pix != 0 && pix != 0xF { put(ram, vaddr, pix); cycles += 2; } if collide && pix != 0 { cycles += coll_max(self, ram); } }
            4 => { if pix != 0 { put(ram, vaddr, pix); cycles += 2; if collide { cycles += coll_max(self, ram); } } }
            5 => { if pix != 0 { put(ram, vaddr, pix); cycles += 2; } }
            6 => { if pix != 0 { let v = get(ram, vaddr) ^ pix; put(ram, vaddr, v); cycles += 3; if collide && pix != 0xE { cycles += coll_max(self, ram); } } }
            _ => { if pix != 0 { put(ram, vaddr, pix); cycles += 2; if collide && pix != 0xE { cycles += coll_max(self, ram); } } }
        }
        cycles
    }
}

/// The sprite data bit stream: most significant bit first, refilled three bytes at a time.
struct BitReader { addr: u16, buf: u32, have: u32, left: u32, exhausted: bool, refills: u32 }
impl BitReader {
    fn new(_ram: &[u8], addr: u16, budget: u32) -> BitReader { BitReader { addr, buf: 0, have: 0, left: budget, exhausted: false, refills: 0 } }
    fn get(&mut self, ram: &[u8], n: u32) -> u8 {
        if self.left <= n { self.exhausted = true; return 0; }
        while self.have < n { self.buf = (self.buf << 8) | ram[self.addr as usize] as u32; self.addr = self.addr.wrapping_add(1); self.have += 8; self.refills += 1; }
        self.have -= n; self.left -= n;
        ((self.buf >> self.have) & ((1 << n) - 1)) as u8
    }
}
