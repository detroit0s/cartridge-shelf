//! The SPU: 24 voices of ADPCM samples from 512 KB of sound RAM with Gaussian interpolation,
//! ADSR envelopes with the chip's step and counter rules, pitch modulation, noise, the reverb
//! unit with its documented formula at 22050 Hz, CD audio input with its volume and capture
//! buffers, manual and DMA transfers, the IRQ address, and the main volume, at 44100 Hz.

use crate::prelude::*;

/// Gaussian interpolation table, 512 entries.
static GAUSS: [i16; 512] = [
    -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 
    0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 3, 3, 
    3, 4, 4, 5, 5, 6, 7, 7, 8, 9, 9, 10, 11, 12, 13, 14, 
    15, 16, 17, 18, 19, 21, 22, 24, 25, 27, 28, 30, 32, 33, 35, 37, 
    39, 41, 44, 46, 48, 51, 53, 56, 58, 61, 64, 67, 70, 73, 77, 80, 
    84, 87, 91, 95, 99, 103, 107, 111, 116, 120, 125, 130, 135, 140, 145, 150, 
    156, 161, 167, 173, 179, 186, 192, 199, 205, 212, 219, 227, 234, 242, 250, 257, 
    266, 274, 283, 291, 300, 309, 319, 328, 338, 348, 358, 369, 379, 390, 401, 412, 
    424, 436, 448, 460, 473, 485, 498, 512, 525, 539, 553, 567, 582, 597, 612, 627, 
    643, 659, 675, 692, 708, 726, 743, 761, 779, 797, 816, 835, 854, 874, 894, 914, 
    935, 956, 977, 999, 1020, 1043, 1066, 1089, 1112, 1136, 1160, 1184, 1209, 1234, 1260, 1286, 
    1312, 1339, 1366, 1394, 1422, 1450, 1479, 1508, 1537, 1567, 1598, 1628, 1660, 1691, 1723, 1756, 
    1789, 1822, 1856, 1890, 1924, 1959, 1995, 2031, 2067, 2104, 2141, 2179, 2217, 2256, 2295, 2334, 
    2374, 2415, 2456, 2497, 2539, 2582, 2624, 2668, 2712, 2756, 2801, 2846, 2892, 2938, 2985, 3032, 
    3079, 3128, 3176, 3225, 3275, 3325, 3376, 3427, 3479, 3531, 3584, 3637, 3691, 3745, 3799, 3855, 
    3910, 3967, 4023, 4081, 4138, 4197, 4255, 4315, 4374, 4435, 4495, 4557, 4619, 4681, 4744, 4807, 
    4871, 4935, 5000, 5065, 5131, 5197, 5264, 5332, 5399, 5468, 5536, 5606, 5676, 5746, 5817, 5888, 
    5959, 6032, 6104, 6177, 6251, 6325, 6400, 6475, 6550, 6626, 6702, 6779, 6856, 6934, 7012, 7091, 
    7170, 7249, 7329, 7409, 7490, 7571, 7653, 7735, 7817, 7900, 7983, 8066, 8150, 8234, 8319, 8404, 
    8489, 8575, 8661, 8748, 8834, 8922, 9009, 9097, 9185, 9273, 9362, 9451, 9541, 9630, 9720, 9811, 
    9901, 9992, 10083, 10174, 10266, 10358, 10450, 10542, 10635, 10727, 10820, 10913, 11007, 11100, 11194, 11288, 
    11382, 11476, 11571, 11665, 11760, 11855, 11950, 12045, 12140, 12236, 12331, 12427, 12522, 12618, 12714, 12809, 
    12905, 13001, 13097, 13193, 13289, 13385, 13481, 13577, 13673, 13769, 13865, 13961, 14056, 14152, 14248, 14343, 
    14439, 14534, 14630, 14725, 14820, 14915, 15010, 15104, 15199, 15293, 15387, 15481, 15575, 15669, 15762, 15855, 
    15948, 16041, 16133, 16226, 16317, 16409, 16500, 16592, 16682, 16773, 16863, 16953, 17042, 17131, 17220, 17308, 
    17396, 17484, 17571, 17658, 17744, 17830, 17916, 18001, 18086, 18170, 18254, 18337, 18420, 18502, 18584, 18665, 
    18746, 18826, 18905, 18985, 19063, 19141, 19219, 19295, 19372, 19447, 19522, 19597, 19671, 19744, 19816, 19888, 
    19959, 20030, 20100, 20169, 20238, 20306, 20373, 20439, 20505, 20570, 20634, 20698, 20760, 20822, 20884, 20944, 
    21004, 21063, 21121, 21178, 21235, 21290, 21345, 21399, 21452, 21505, 21556, 21607, 21657, 21706, 21754, 21801, 
    21848, 21893, 21938, 21982, 22025, 22066, 22107, 22148, 22187, 22225, 22262, 22299, 22334, 22369, 22402, 22435, 
    22467, 22498, 22527, 22556, 22584, 22611, 22637, 22662, 22686, 22709, 22731, 22752, 22772, 22791, 22809, 22826, 
    22842, 22857, 22872, 22885, 22897, 22908, 22918, 22927, 22935, 22942, 22948, 22953, 22957, 22960, 22962, 22963, 
];
static K0: [i32; 5] = [0, 60, 115, 98, 122];
static K1: [i32; 5] = [0, 0, -52, -55, -60];

#[derive(Clone, Copy, PartialEq, Default)]
enum Phase { #[default] Off, Attack, Decay, Sustain, Release }
crate::snap_enum!(Phase { Off, Attack, Decay, Sustain, Release });

crate::snap_struct!(Voice { vol_l, vol_r, pitch, start, adsr, env, repeat, addr, counter, phase, adsr_counter, samples, older, old, out, flags, has_block });
#[derive(Clone, Copy, Default)]
struct Voice {
    vol_l: u16, vol_r: u16, pitch: u16, start: u32, adsr: u32, env: i16, repeat: u32,
    addr: u32, counter: u32, phase: Phase, adsr_counter: u32,
    /// The current block's 28 samples after the last three of the previous one.
    samples: [i16; 31],
    older: i16, old: i16,
    out: i16,
    flags: u8,
    has_block: bool,
}

crate::snap_struct!(Spu {
    ram, voices, main_vol, reverb_vol, kon, koff, pmon, non, eon, endx, esa, irq_addr, tsa, cur_addr, cnt, cd_vol, ext_vol, fifo, reverb, reverb_pos, reverb_phase, reverb_in,
    noise_timer, noise_level, irq, capture_pos, cd_buf,
});
pub struct Spu {
    pub ram: Vec<u8>,
    voices: [Voice; 24],
    main_vol: (u16, u16), reverb_vol: (i16, i16),
    kon: u32, koff: u32, pmon: u32, non: u32, eon: u32, endx: u32,
    esa: u32, irq_addr: u32, tsa: u32, cur_addr: u32,
    cnt: u16,
    cd_vol: (i16, i16), ext_vol: (i16, i16),
    fifo: Vec<u16>,
    reverb: [u16; 32],
    reverb_pos: u32, reverb_phase: bool, reverb_in: (i32, i32),
    noise_timer: i32, noise_level: u16,
    pub irq: bool,
    capture_pos: u32,
    /// CD audio waiting to be mixed (44.1 kHz stereo).
    cd_buf: VecDeque<(i16, i16)>,
    /// Output since the last take, 44.1 kHz stereo.
    pub out: Vec<(i16, i16)>,
}

#[inline] fn clamp16(v: i32) -> i32 { v.clamp(-32768, 32767) }
#[inline] fn vol(reg: u16) -> i32 { if reg & 0x8000 != 0 { 0x7FFF } else { ((reg << 1) as i16) as i32 } }

impl Spu {
    pub fn new() -> Spu {
        Spu {
            ram: vec![0; 0x80000], voices: [Voice::default(); 24], main_vol: (0, 0), reverb_vol: (0, 0), kon: 0, koff: 0, pmon: 0, non: 0, eon: 0, endx: 0,
            esa: 0, irq_addr: 0, tsa: 0, cur_addr: 0, cnt: 0, cd_vol: (0, 0), ext_vol: (0, 0), fifo: Vec::new(), reverb: [0; 32], reverb_pos: 0, reverb_phase: false, reverb_in: (0, 0),
            noise_timer: 0, noise_level: 0, irq: false, capture_pos: 0, cd_buf: VecDeque::new(), out: Vec::with_capacity(2048),
        }
    }
    pub fn push_cd(&mut self, l: i16, r: i16) { if self.cd_buf.len() < 65536 { self.cd_buf.push_back((l, r)); } }

    // ---- registers (offset from 1F801C00, halfword access)
    pub fn read(&self, off: u32) -> u16 {
        match off {
            0x000..=0x17F => {
                let v = &self.voices[(off >> 4) as usize];
                match off & 0xF { 0 => v.vol_l, 2 => v.vol_r, 4 => v.pitch, 6 => (v.start >> 3) as u16, 8 => v.adsr as u16, 0xA => (v.adsr >> 16) as u16, 0xC => v.env as u16, _ => (v.repeat >> 3) as u16 }
            }
            0x180 => self.main_vol.0, 0x182 => self.main_vol.1, 0x184 => self.reverb_vol.0 as u16, 0x186 => self.reverb_vol.1 as u16,
            0x188 => self.kon as u16, 0x18A => (self.kon >> 16) as u16, 0x18C => self.koff as u16, 0x18E => (self.koff >> 16) as u16,
            0x190 => self.pmon as u16, 0x192 => (self.pmon >> 16) as u16, 0x194 => self.non as u16, 0x196 => (self.non >> 16) as u16,
            0x198 => self.eon as u16, 0x19A => (self.eon >> 16) as u16, 0x19C => self.endx as u16, 0x19E => (self.endx >> 16) as u16,
            0x1A2 => (self.esa >> 3) as u16, 0x1A4 => (self.irq_addr >> 3) as u16, 0x1A6 => (self.tsa >> 3) as u16,
            0x1AA => self.cnt, 0x1AC => 4,
            0x1AE => (self.cnt & 0x3F) | (self.irq as u16) << 6 | ((self.cnt >> 5) & 1) << 7 | (((self.cnt >> 4) & 3 == 3) as u16) << 9 | (((self.cnt >> 4) & 3 == 2) as u16) << 8 | ((self.capture_pos >= 0x200) as u16) << 11,
            0x1B0 => self.cd_vol.0 as u16, 0x1B2 => self.cd_vol.1 as u16, 0x1B4 => self.ext_vol.0 as u16, 0x1B6 => self.ext_vol.1 as u16,
            0x1B8 => self.main_vol.0, 0x1BA => self.main_vol.1,
            0x1C0..=0x1FF => self.reverb[((off - 0x1C0) >> 1) as usize],
            0x200..=0x25F => { let v = &self.voices[((off - 0x200) >> 2) as usize]; if off & 2 == 0 { vol(v.vol_l) as u16 } else { vol(v.vol_r) as u16 } }
            _ => 0,
        }
    }
    pub fn write(&mut self, off: u32, v: u16) {
        match off {
            0x000..=0x17F => {
                let vc = &mut self.voices[(off >> 4) as usize];
                match off & 0xF {
                    0 => vc.vol_l = v, 2 => vc.vol_r = v, 4 => vc.pitch = v, 6 => vc.start = (v as u32) << 3,
                    8 => vc.adsr = (vc.adsr & 0xFFFF0000) | v as u32, 0xA => vc.adsr = (vc.adsr & 0xFFFF) | (v as u32) << 16,
                    0xC => vc.env = v as i16, _ => vc.repeat = (v as u32) << 3,
                }
            }
            0x180 => self.main_vol.0 = v, 0x182 => self.main_vol.1 = v, 0x184 => self.reverb_vol.0 = v as i16, 0x186 => self.reverb_vol.1 = v as i16,
            0x188 => { self.kon = (self.kon & 0xFFFF0000) | v as u32; self.key_on(v as u32); }
            0x18A => { self.kon = (self.kon & 0xFFFF) | (v as u32) << 16; self.key_on((v as u32 & 0xFF) << 16); }
            0x18C => { self.koff = (self.koff & 0xFFFF0000) | v as u32; self.key_off(v as u32); }
            0x18E => { self.koff = (self.koff & 0xFFFF) | (v as u32) << 16; self.key_off((v as u32 & 0xFF) << 16); }
            0x190 => self.pmon = (self.pmon & 0xFFFF0000) | v as u32, 0x192 => self.pmon = (self.pmon & 0xFFFF) | (v as u32) << 16,
            0x194 => self.non = (self.non & 0xFFFF0000) | v as u32, 0x196 => self.non = (self.non & 0xFFFF) | (v as u32) << 16,
            0x198 => self.eon = (self.eon & 0xFFFF0000) | v as u32, 0x19A => self.eon = (self.eon & 0xFFFF) | (v as u32) << 16,
            0x19C | 0x19E => {}
            0x1A2 => { self.esa = (v as u32) << 3; self.reverb_pos = self.esa; }
            0x1A4 => self.irq_addr = (v as u32) << 3,
            0x1A6 => { self.tsa = (v as u32) << 3; self.cur_addr = self.tsa; }
            0x1A8 => { if self.fifo.len() < 32 { self.fifo.push(v); } }
            0x1AA => {
                self.cnt = v;
                if v & 0x40 == 0 { self.irq = false; }
                if (v >> 4) & 3 == 1 { let words: Vec<u16> = self.fifo.drain(..).collect(); for w in words { self.write_ram(w); } }
            }
            0x1B0 => self.cd_vol.0 = v as i16, 0x1B2 => self.cd_vol.1 = v as i16, 0x1B4 => self.ext_vol.0 = v as i16, 0x1B6 => self.ext_vol.1 = v as i16,
            0x1C0..=0x1FF => self.reverb[((off - 0x1C0) >> 1) as usize] = v,
            _ => {}
        }
    }
    fn write_ram(&mut self, w: u16) {
        let a = (self.cur_addr & 0x7FFFF) as usize;
        self.ram[a] = w as u8; self.ram[a + 1] = (w >> 8) as u8;
        if self.cnt & 0x40 != 0 && self.cur_addr & !7 == self.irq_addr { self.irq = true; }
        self.cur_addr = (self.cur_addr + 2) & 0x7FFFF;
    }
    /// DMA writes (channel 4, RAM to SPU).
    pub fn dma_write(&mut self, w: u32) { self.write_ram(w as u16); self.write_ram((w >> 16) as u16); }
    pub fn dma_read(&mut self) -> u32 {
        let mut r = |s: &mut Spu| { let a = (s.cur_addr & 0x7FFFF) as usize; let v = s.ram[a] as u32 | (s.ram[a + 1] as u32) << 8; s.cur_addr = (s.cur_addr + 2) & 0x7FFFF; v };
        let lo = r(self); let hi = r(self);
        lo | hi << 16
    }

    fn key_on(&mut self, bits: u32) {
        for i in 0..24 {
            if bits & (1 << i) == 0 { continue; }
            let v = &mut self.voices[i];
            v.addr = v.start; v.repeat = v.start; v.counter = 0; v.env = 0; v.adsr_counter = 0; v.phase = Phase::Attack; v.has_block = false; v.older = 0; v.old = 0;
            v.samples = [0; 31];
            self.endx &= !(1 << i);
        }
    }
    fn key_off(&mut self, bits: u32) { for i in 0..24 { if bits & (1 << i) != 0 && self.voices[i].phase != Phase::Off { self.voices[i].phase = Phase::Release; self.voices[i].adsr_counter = 0; } } }

    // ---- the envelope
    fn envelope(v: &mut Voice) {
        let adsr = v.adsr;
        let (exp, decrease, shift, step) = match v.phase {
            Phase::Attack => (adsr & 0x8000 != 0, false, (adsr >> 10) & 0x1F, (adsr >> 8) & 3),
            Phase::Decay => (true, true, (adsr >> 4) & 0xF, 0),
            Phase::Sustain => (adsr & 0x8000_0000 != 0, adsr & 0x4000_0000 != 0, (adsr >> 24) & 0x1F, (adsr >> 22) & 3),
            Phase::Release => (adsr & 0x20_0000 != 0, true, (adsr >> 16) & 0x1F, 0),
            Phase::Off => return,
        };
        let level = v.env as i32;
        let mut s: i32 = 7 - step as i32;
        if decrease { s = !s; }
        s <<= 11i32.saturating_sub(shift as i32).max(0);
        let mut inc: u32 = 0x8000 >> (shift as i32 - 11).max(0);
        if exp && !decrease && level > 0x6000 {
            if shift < 10 { s /= 4; } else if shift >= 11 { inc /= 4; } else { s /= 2; inc /= 2; }
        } else if exp && decrease { s = s * level / 0x8000; }
        if (step | shift << 2) != 0x7F { inc = inc.max(1); }
        v.adsr_counter += inc;
        if v.adsr_counter & 0x8000 == 0 { return; }
        v.adsr_counter = 0;
        let mut l = level + s;
        if !decrease { l = l.min(0x7FFF); } else { l = l.max(0); }
        v.env = l as i16;
        match v.phase {
            Phase::Attack => if l >= 0x7FFF { v.phase = Phase::Decay; },
            Phase::Decay => { let sustain = (((adsr & 0xF) + 1) * 0x800).min(0x7FFF) as i32; if l <= sustain { v.phase = Phase::Sustain; } }
            Phase::Release => if l <= 0 { v.phase = Phase::Off; v.env = 0; },
            _ => {}
        }
    }

    /// Decodes the block at the voice's address into its sample window.
    fn decode_block(&mut self, i: usize) {
        let v = &mut self.voices[i];
        let a = (v.addr & 0x7FFF0) as usize;
        if self.cnt & 0x40 != 0 && (a as u32) == self.irq_addr & !7 { self.irq = true; }
        let header = self.ram[a]; let flags = self.ram[a + 1];
        let mut shift = (header & 0xF) as i32; if shift > 12 { shift = 9; }
        let filter = ((header >> 4) & 7).min(4) as usize;
        // the last three samples of the previous block stay for interpolation
        v.samples.copy_within(28..31, 0);
        let (mut old, mut older) = (v.old as i32, v.older as i32);
        for n in 0..28 {
            let byte = self.ram[a + 2 + n / 2];
            let nib = if n & 1 == 0 { byte & 0xF } else { byte >> 4 };
            let mut s = (((nib as u32) << 12) as i16 as i32) >> shift;
            s += (old * K0[filter] + older * K1[filter] + 32) >> 6;
            let s = clamp16(s);
            v.samples[3 + n] = s as i16;
            older = old; old = s;
        }
        v.old = old as i16; v.older = older as i16;
        v.flags = flags;
        v.has_block = true;
        if flags & 4 != 0 { v.repeat = v.addr & 0x7FFF0; }
    }

    fn noise_step(&mut self) {
        let step = ((self.cnt >> 8) & 3) as i32 + 4;
        let shift = ((self.cnt >> 10) & 0xF) as i32;
        self.noise_timer -= step;
        let l = self.noise_level;
        let parity = ((l >> 15) ^ (l >> 12) ^ (l >> 11) ^ (l >> 10) ^ 1) & 1;
        if self.noise_timer < 0 { self.noise_level = l.wrapping_mul(2).wrapping_add(parity); self.noise_timer += 0x20000 >> shift; if self.noise_timer < 0 { self.noise_timer += 0x20000 >> shift; } }
    }

    // ---- reverb
    fn rv(&self, i: usize) -> i32 { self.reverb[i] as i16 as i32 }
    fn rv_addr(&self, i: usize) -> u32 { (self.reverb[i] as u32) << 3 }
    fn rb_addr(&self, rel: u32) -> usize {
        let mut a = self.reverb_pos.wrapping_add(rel) & 0x7FFFF;
        if a < self.esa { a = self.esa + (a.wrapping_sub(self.esa) & 0x7FFFF) % (0x80000 - self.esa).max(2); }
        (a & 0x7FFFE) as usize
    }
    fn rb_read(&self, rel: u32) -> i32 { let a = self.rb_addr(rel); (self.ram[a] as u16 | (self.ram[a + 1] as u16) << 8) as i16 as i32 }
    fn rb_write(&mut self, rel: u32, v: i32) {
        if self.cnt & 0x80 == 0 { return; }
        let a = self.rb_addr(rel); let v = clamp16(v) as i16 as u16;
        self.ram[a] = v as u8; self.ram[a + 1] = (v >> 8) as u8;
    }
    fn reverb_run(&mut self, lin: i32, rin: i32) -> (i32, i32) {
        #[inline] fn m(a: i32, b: i32) -> i32 { (a * b) >> 15 }
        let (d_apf1, d_apf2) = (self.rv_addr(0), self.rv_addr(1));
        let (v_iir, v_comb1, v_comb2, v_comb3, v_comb4, v_wall, v_apf1, v_apf2) = (self.rv(2), self.rv(3), self.rv(4), self.rv(5), self.rv(6), self.rv(7), self.rv(8), self.rv(9));
        let (m_lsame, m_rsame, m_lcomb1, m_rcomb1, m_lcomb2, m_rcomb2, d_lsame, d_rsame) = (self.rv_addr(10), self.rv_addr(11), self.rv_addr(12), self.rv_addr(13), self.rv_addr(14), self.rv_addr(15), self.rv_addr(16), self.rv_addr(17));
        let (m_ldiff, m_rdiff, m_lcomb3, m_rcomb3, m_lcomb4, m_rcomb4, d_ldiff, d_rdiff) = (self.rv_addr(18), self.rv_addr(19), self.rv_addr(20), self.rv_addr(21), self.rv_addr(22), self.rv_addr(23), self.rv_addr(24), self.rv_addr(25));
        let (m_lapf1, m_rapf1, m_lapf2, m_rapf2) = (self.rv_addr(26), self.rv_addr(27), self.rv_addr(28), self.rv_addr(29));
        let (v_lin, v_rin) = (self.rv(30), self.rv(31));
        let lin = m(v_lin, lin); let rin = m(v_rin, rin);
        let same_l = clamp16(m(lin + m(self.rb_read(d_lsame), v_wall) - self.rb_read(m_lsame.wrapping_sub(2)), v_iir) + self.rb_read(m_lsame.wrapping_sub(2)));
        let same_r = clamp16(m(rin + m(self.rb_read(d_rsame), v_wall) - self.rb_read(m_rsame.wrapping_sub(2)), v_iir) + self.rb_read(m_rsame.wrapping_sub(2)));
        let diff_l = clamp16(m(lin + m(self.rb_read(d_rdiff), v_wall) - self.rb_read(m_ldiff.wrapping_sub(2)), v_iir) + self.rb_read(m_ldiff.wrapping_sub(2)));
        let diff_r = clamp16(m(rin + m(self.rb_read(d_ldiff), v_wall) - self.rb_read(m_rdiff.wrapping_sub(2)), v_iir) + self.rb_read(m_rdiff.wrapping_sub(2)));
        self.rb_write(m_lsame, same_l); self.rb_write(m_rsame, same_r); self.rb_write(m_ldiff, diff_l); self.rb_write(m_rdiff, diff_r);
        let mut lout = clamp16(m(v_comb1, self.rb_read(m_lcomb1)) + m(v_comb2, self.rb_read(m_lcomb2)) + m(v_comb3, self.rb_read(m_lcomb3)) + m(v_comb4, self.rb_read(m_lcomb4)));
        let mut rout = clamp16(m(v_comb1, self.rb_read(m_rcomb1)) + m(v_comb2, self.rb_read(m_rcomb2)) + m(v_comb3, self.rb_read(m_rcomb3)) + m(v_comb4, self.rb_read(m_rcomb4)));
        let a1l = self.rb_read(m_lapf1.wrapping_sub(d_apf1)); lout = clamp16(lout - m(v_apf1, a1l)); self.rb_write(m_lapf1, lout); lout = clamp16(m(lout, v_apf1) + a1l);
        let a1r = self.rb_read(m_rapf1.wrapping_sub(d_apf1)); rout = clamp16(rout - m(v_apf1, a1r)); self.rb_write(m_rapf1, rout); rout = clamp16(m(rout, v_apf1) + a1r);
        let a2l = self.rb_read(m_lapf2.wrapping_sub(d_apf2)); lout = clamp16(lout - m(v_apf2, a2l)); self.rb_write(m_lapf2, lout); lout = clamp16(m(lout, v_apf2) + a2l);
        let a2r = self.rb_read(m_rapf2.wrapping_sub(d_apf2)); rout = clamp16(rout - m(v_apf2, a2r)); self.rb_write(m_rapf2, rout); rout = clamp16(m(rout, v_apf2) + a2r);
        self.reverb_pos = (self.reverb_pos + 2) & 0x7FFFE;
        if self.reverb_pos < self.esa || self.reverb_pos >= 0x80000 { self.reverb_pos = self.esa; }
        (m(lout, self.reverb_vol.0 as i32), m(rout, self.reverb_vol.1 as i32))
    }

    /// One 44.1 kHz sample.
    pub fn sample(&mut self) {
        self.noise_step();
        let (mut sum_l, mut sum_r, mut rev_l, mut rev_r) = (0i32, 0i32, 0i32, 0i32);
        let mut prev_out = 0i32;
        for i in 0..24 {
            let on = self.voices[i].phase != Phase::Off;
            if !on { self.voices[i].out = 0; prev_out = 0; continue; }
            if !self.voices[i].has_block { self.decode_block(i); }
            let v = &self.voices[i];
            // the interpolated sample
            let idx = (v.counter >> 12) as usize; let g = ((v.counter >> 4) & 0xFF) as usize;
            let s = &v.samples;
            let raw = if self.non & (1 << i) != 0 { self.noise_level as i16 as i32 } else {
                let mut o = (GAUSS[0xFF - g] as i32 * s[idx] as i32) >> 15;
                o += (GAUSS[0x1FF - g] as i32 * s[idx + 1] as i32) >> 15;
                o += (GAUSS[0x100 + g] as i32 * s[idx + 2] as i32) >> 15;
                o += (GAUSS[g] as i32 * s[idx + 3] as i32) >> 15;
                clamp16(o)
            };
            let env = self.voices[i].env as i32;
            let out = (raw * env) >> 15;
            let v = &mut self.voices[i];
            v.out = out as i16;
            let l = (out * vol(v.vol_l)) >> 15; let r = (out * vol(v.vol_r)) >> 15;
            sum_l += l; sum_r += r;
            if self.eon & (1 << i) != 0 { rev_l += l; rev_r += r; }
            // envelope and pitch
            Self::envelope(v);
            let mut step = v.pitch as i32;
            if i > 0 && self.pmon & (1 << i) != 0 { let factor = prev_out + 0x8000; step = (((step as i16 as i32) * factor) >> 15) & 0xFFFF; }
            if step > 0x3FFF { step = 0x4000; }
            v.counter += step as u32;
            prev_out = out;
            // next block
            while (self.voices[i].counter >> 12) >= 28 {
                let v = &mut self.voices[i];
                v.counter -= 28 << 12;
                let flags = v.flags;
                v.addr = (v.addr + 16) & 0x7FFFF;
                if flags & 1 != 0 {
                    v.addr = v.repeat;
                    self.endx |= 1 << i;
                    if flags & 2 == 0 { v.phase = Phase::Release; v.env = 0; }
                }
                self.decode_block(i);
            }
            if i == 1 || i == 3 { let p = (0x800 + if i == 3 { 0x400 } else { 0 } + self.capture_pos) as usize; self.ram[p] = out as u8; self.ram[p + 1] = (out >> 8) as u8; }
        }
        // CD audio
        let (cl, cr) = self.cd_buf.pop_front().unwrap_or((0, 0));
        {
            let p = self.capture_pos as usize;
            self.ram[p] = cl as u8; self.ram[p + 1] = (cl >> 8) as u8; self.ram[0x400 + p] = cr as u8; self.ram[0x401 + p] = (cr >> 8) as u8;
            if self.cnt & 0x40 != 0 && (self.irq_addr < 0x1000) && (self.irq_addr & 0x3FE) == self.capture_pos { self.irq = true; }
            self.capture_pos = (self.capture_pos + 2) & 0x3FF;
        }
        if self.cnt & 1 != 0 {
            let l = (cl as i32 * self.cd_vol.0 as i32) >> 15; let r = (cr as i32 * self.cd_vol.1 as i32) >> 15;
            sum_l += l; sum_r += r;
            if self.cnt & 4 != 0 { rev_l += l; rev_r += r; }
        }
        // reverb at half rate
        self.reverb_in.0 += clamp16(rev_l); self.reverb_in.1 += clamp16(rev_r);
        self.reverb_phase = !self.reverb_phase;
        let (rl, rr) = if self.reverb_phase { (0, 0) } else {
            let (il, ir) = (self.reverb_in.0 / 2, self.reverb_in.1 / 2);
            self.reverb_in = (0, 0);
            self.reverb_run(il, ir)
        };
        let l = clamp16((clamp16(sum_l) * vol(self.main_vol.0)) >> 15) + rl;
        let r = clamp16((clamp16(sum_r) * vol(self.main_vol.1)) >> 15) + rr;
        let (l, r) = if self.cnt & 0x4000 == 0 { (0, 0) } else { (clamp16(l), clamp16(r)) };
        if self.out.len() < 8192 { self.out.push((l as i16, r as i16)); }
    }
}
