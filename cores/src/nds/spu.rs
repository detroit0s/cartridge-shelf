//! DS sound: 16 channels (PCM8, PCM16, IMA-ADPCM, square-wave PSG on 8-13, noise on 14-15),
//! panning, volume dividers and master volume, resampled to 48 kHz.

const ADPCM_INDEX: [i32; 8] = [-1, -1, -1, -1, 2, 4, 6, 8];
const ADPCM_STEP: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66, 73, 80, 88, 97, 107,
    118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449, 494, 544, 598, 658, 724, 796, 876, 963,
    1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272, 2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894,
    6484, 7132, 7845, 8630, 9493, 10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794,
    32767,
];
const CLOCK: f64 = 33_513_982.0 / 2.0;

#[derive(Clone, Copy, Default)]
struct Chan {
    on: bool,
    pos: f64,      // in samples since start
    step: u32,     // last integer sample decoded (ADPCM)
    sample: i32,   // current sample (-32768..32767)
    adpcm_val: i32,
    adpcm_idx: i32,
    loop_val: i32,
    loop_idx: i32,
    lfsr: u32,
    hdr: bool,
}

crate::snap_struct!(Chan { on, pos, step, sample, adpcm_val, adpcm_idx, loop_val, loop_idx, lfsr, hdr });
crate::snap_struct!(Spu { regs, ch, acc, out, hp, hp_prev });
#[derive(Default)]
pub struct Spu {
    regs: Vec<u8>,
    ch: [Chan; 16],
    acc: f64,
    out: Vec<f32>,
    hp: [f32; 2],
    hp_prev: [f32; 2],
}

impl Spu {
    pub fn new() -> Spu { Spu { regs: vec![0; 0x120], out: Vec::with_capacity(4096), ..Default::default() } }

    fn r32(&self, o: usize) -> u32 { u32::from_le_bytes([self.regs[o], self.regs[o + 1], self.regs[o + 2], self.regs[o + 3]]) }
    fn r16(&self, o: usize) -> u16 { u16::from_le_bytes([self.regs[o], self.regs[o + 1]]) }

    pub fn read(&self, off: u32) -> u32 {
        let o = (off - 0x400) as usize & !3;
        if o >= self.regs.len() { return 0; }
        let mut v = self.r32(o);
        if o < 0x100 && o & 0xF == 0 {
            v = (v & 0x7FFF_FFFF) | ((self.ch[o >> 4].on as u32) << 31);
        }
        v
    }

    pub fn write(&mut self, off: u32, v: u8) {
        let o = (off - 0x400) as usize;
        if o >= self.regs.len() { return; }
        let old = self.regs[o];
        self.regs[o] = v;
        if o < 0x100 && o & 0xF == 3 {
            let n = o >> 4;
            if v & 0x80 != 0 && (old & 0x80 == 0 || !self.ch[n].on) {
                self.start(n);
            } else if v & 0x80 == 0 {
                self.ch[n].on = false;
            }
        }
    }

    fn start(&mut self, n: usize) {
        self.ch[n] = Chan { on: true, lfsr: 0x7FFF, ..Default::default() };
    }

    /// Produce `n` output samples, reading sample data through `mem`.
    pub fn mix(&mut self, n: usize, mem: &dyn Fn(u32) -> u8) {
        let master = self.regs[0x100] as f32 / 127.0;
        let enabled = self.regs[0x101] & 0x80 != 0;
        for _ in 0..n {
            let (mut l, mut r) = (0f32, 0f32);
            if enabled {
                for c in 0..16 {
                    if !self.ch[c].on { continue; }
                    let base = c * 16;
                    let cnt = self.r32(base);
                    let s = self.sample(c, cnt, mem) as f32 / 32768.0;
                    let vol = (cnt & 0x7F) as f32 / 127.0;
                    let div = [1.0, 2.0, 4.0, 16.0][((cnt >> 8) & 3) as usize];
                    let pan = ((cnt >> 16) & 0x7F) as f32 / 127.0;
                    let v = s * vol / div;
                    l += v * (1.0 - pan);
                    r += v * pan;
                }
            }
            let mut o = [l * master * 0.38, r * master * 0.38];
            for k in 0..2 {
                let y = o[k] - self.hp_prev[k] + 0.998 * self.hp[k];
                self.hp_prev[k] = o[k];
                self.hp[k] = y;
                // soft limiter instead of hard clipping (less harsh on loud passages)
                o[k] = y.tanh();
            }
            if self.out.len() < 48_000 {
                self.out.push(o[0]);
                self.out.push(o[1]);
            }
        }
    }

    fn sample(&mut self, c: usize, cnt: u32, mem: &dyn Fn(u32) -> u8) -> i32 {
        let base = c * 16;
        let sad = self.r32(base + 4) & 0x07FF_FFFC;
        let tmr = self.r16(base + 8) as u32;
        let pnt = self.r16(base + 10) as u32;
        let len = self.r32(base + 12) & 0x3F_FFFF;
        let rate = CLOCK / (0x10000 - tmr.min(0xFFFF)) as f64;
        let fmt = (cnt >> 29) & 3;
        let repeat = (cnt >> 27) & 3;
        let ch = &mut self.ch[c];
        let step = rate / 48_000.0;
        let rd16 = |a: u32| (mem(a) as u16 | (mem(a + 1) as u16) << 8) as i16 as i32;

        let out = match fmt {
            0 | 1 => {
                let bps = if fmt == 0 { 1 } else { 2 };
                let total = ((pnt + len) * 4 / bps) as f64;
                let loop_start = (pnt * 4 / bps) as f64;
                if ch.pos >= total {
                    if repeat == 1 && total > loop_start {
                        ch.pos = loop_start + (ch.pos - total) % (total - loop_start);
                    } else {
                        ch.on = false;
                        return 0;
                    }
                }
                let i = ch.pos as u32;
                if fmt == 0 { (mem(sad + i) as i8 as i32) << 8 } else { rd16(sad + i * 2) }
            }
            2 => {
                // IMA-ADPCM: 4-byte header, then 2 samples per byte
                let total = ((pnt + len) * 4).saturating_sub(4) * 2;
                let loop_start = (pnt * 4).saturating_sub(4) * 2;
                if !ch.hdr {
                    ch.hdr = true;
                    let h = mem(sad) as u32 | (mem(sad + 1) as u32) << 8 | (mem(sad + 2) as u32) << 16;
                    ch.adpcm_val = (h & 0xFFFF) as i16 as i32;
                    ch.adpcm_idx = ((h >> 16) & 0x7F).min(88) as i32;
                    ch.sample = ch.adpcm_val;
                    ch.step = 0;
                    ch.loop_val = ch.adpcm_val;
                    ch.loop_idx = ch.adpcm_idx;
                }
                let target = ch.pos as u32;
                let mut guard = 0;
                while ch.step <= target && guard < 4096 {
                    guard += 1;
                    if ch.step >= total {
                        if repeat == 1 && total > loop_start {
                            ch.step = loop_start;
                            ch.pos = loop_start as f64 + (ch.pos - total as f64).max(0.0);
                            ch.adpcm_val = ch.loop_val;
                            ch.adpcm_idx = ch.loop_idx;
                            break;
                        } else {
                            ch.on = false;
                            return 0;
                        }
                    }
                    if ch.step == loop_start {
                        ch.loop_val = ch.adpcm_val;
                        ch.loop_idx = ch.adpcm_idx;
                    }
                    let byte = mem(sad + 4 + ch.step / 2) as i32;
                    let nib = if ch.step & 1 == 0 { byte & 15 } else { byte >> 4 };
                    let st = ADPCM_STEP[ch.adpcm_idx as usize];
                    let mut diff = st / 8;
                    if nib & 1 != 0 { diff += st / 4; }
                    if nib & 2 != 0 { diff += st / 2; }
                    if nib & 4 != 0 { diff += st; }
                    ch.adpcm_val = if nib & 8 != 0 { (ch.adpcm_val - diff).max(-0x7FFF) } else { (ch.adpcm_val + diff).min(0x7FFF) };
                    ch.adpcm_idx = (ch.adpcm_idx + ADPCM_INDEX[(nib & 7) as usize]).clamp(0, 88);
                    ch.sample = ch.adpcm_val;
                    ch.step += 1;
                }
                ch.sample
            }
            _ => {
                if (8..14).contains(&c) {
                    let duty = ((cnt >> 24) & 7) as f64;
                    let phase = (ch.pos % 8.0).floor();
                    if phase >= 7.0 - duty { 0x7FFF } else { -0x7FFF }
                } else if c >= 14 {
                    let before = ch.pos as u64;
                    let after = (ch.pos + step) as u64;
                    for _ in before..after.min(before + 64) {
                        let carry = ch.lfsr & 1;
                        ch.lfsr >>= 1;
                        if carry != 0 { ch.lfsr ^= 0x6000; }
                    }
                    if ch.lfsr & 1 != 0 { -0x7FFF } else { 0x7FFF }
                } else {
                    0
                }
            }
        };
        ch.pos += step;
        out
    }

    pub fn take(&mut self, out: &mut Vec<f32>) {
        out.extend_from_slice(&self.out);
        self.out.clear();
    }
}
