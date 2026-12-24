//! The MDEC, the video decoder: quantisation and scale tables, run-length decoding of the 8x8
//! blocks, the inverse DCT as the chip documents it, YUV to RGB for 16x16 colour macroblocks in
//! 15- or 24-bit, and monochrome 4- or 8-bit output, fed and drained through DMA channels 0 and 1.

use crate::prelude::*;

static ZIGZAG: [u8; 64] = [
    0, 1, 5, 6, 14, 15, 27, 28, 2, 4, 7, 13, 16, 26, 29, 42, 3, 8, 12, 17, 25, 30, 41, 43, 9, 11, 18, 24, 31, 40, 44, 53,
    10, 19, 23, 32, 39, 45, 52, 54, 20, 22, 33, 38, 46, 51, 55, 60, 21, 34, 37, 47, 50, 56, 59, 61, 35, 36, 48, 49, 57, 58, 62, 63,
];
/// The standard scale table (what every program uploads).
static SCALE: [i16; 64] = [
    0x5A82, 0x5A82, 0x5A82, 0x5A82, 0x5A82, 0x5A82, 0x5A82, 0x5A82,
    0x7D8A, 0x6A6D, 0x471C, 0x18F8, 0xE707u16 as i16, 0xB8E3u16 as i16, 0x9592u16 as i16, 0x8275u16 as i16,
    0x7641, 0x30FB, 0xCF04u16 as i16, 0x89BEu16 as i16, 0x89BEu16 as i16, 0xCF04u16 as i16, 0x30FB, 0x7641,
    0x6A6D, 0xE707u16 as i16, 0x8275u16 as i16, 0xB8E3u16 as i16, 0x471C, 0x7D8A, 0x18F8, 0x9592u16 as i16,
    0x5A82, 0xA57Du16 as i16, 0xA57Du16 as i16, 0x5A82, 0x5A82, 0xA57Du16 as i16, 0xA57Du16 as i16, 0x5A82,
    0x471C, 0x8275u16 as i16, 0x18F8, 0x6A6D, 0x9592u16 as i16, 0xE707u16 as i16, 0x7D8A, 0xB8E3u16 as i16,
    0x30FB, 0x89BEu16 as i16, 0x7641, 0xCF04u16 as i16, 0xCF04u16 as i16, 0x7641, 0x89BEu16 as i16, 0x30FB,
    0x18F8, 0xB8E3u16 as i16, 0x6A6D, 0x8275u16 as i16, 0x7D8A, 0x9592u16 as i16, 0x471C, 0xE707u16 as i16,
];

#[derive(Clone, Copy, PartialEq, Default)]
enum Phase { #[default] Idle, Decode, Quant, Scale }
crate::snap_enum!(Phase { Idle, Decode, Quant, Scale });

crate::snap_struct!(Mdec { phase, remaining, depth, signed, bit15, colour_tables, qt_lum, qt_col, scale, blocks, block_idx, coeffs, k, q_scale, in_dc, param_pos, output, enable_in, enable_out });
pub struct Mdec {
    phase: Phase,
    remaining: u32,
    depth: u8, signed: bool, bit15: bool,
    colour_tables: bool,
    qt_lum: [u8; 64], qt_col: [u8; 64],
    scale: [i16; 64],
    /// Decoded blocks of the current macroblock: Cr, Cb, Y1..Y4 (mono uses the first).
    blocks: [[i32; 64]; 6],
    block_idx: u8,
    coeffs: [i32; 64],
    k: u8, q_scale: u8, in_dc: bool,
    param_pos: u32,
    pub output: VecDeque<u32>,
    enable_in: bool, enable_out: bool,
}

impl Mdec {
    pub fn new() -> Mdec {
        Mdec { phase: Phase::Idle, remaining: 0, depth: 0, signed: false, bit15: false, colour_tables: false, qt_lum: [0; 64], qt_col: [0; 64], scale: SCALE, blocks: [[0; 64]; 6], block_idx: 4, coeffs: [0; 64], k: 0, q_scale: 0, in_dc: true, param_pos: 0, output: VecDeque::new(), enable_in: false, enable_out: false }
    }
    pub fn reset(&mut self) { self.phase = Phase::Idle; self.remaining = 0; self.output.clear(); self.block_idx = 4; self.in_dc = true; }
    pub fn status(&self) -> u32 {
        let busy = self.phase != Phase::Idle;
        let block = if self.depth >= 2 { self.block_idx as u32 } else { 4 };
        (self.output.is_empty() as u32) << 31 | (busy as u32) << 29 | ((self.enable_in && self.phase != Phase::Idle) as u32) << 28 | ((self.enable_out && !self.output.is_empty()) as u32) << 27
            | (self.depth as u32) << 25 | (self.signed as u32) << 24 | (self.bit15 as u32) << 23 | block << 16 | (self.remaining.wrapping_sub(1) & 0xFFFF)
    }
    pub fn control(&mut self, v: u32) {
        if v & 0x8000_0000 != 0 { self.reset(); }
        self.enable_in = v & 0x4000_0000 != 0; self.enable_out = v & 0x2000_0000 != 0;
    }
    pub fn read(&mut self) -> u32 { self.output.pop_front().unwrap_or(0) }
    pub fn dreq_out(&self) -> bool { self.enable_out && !self.output.is_empty() }

    /// A command or parameter word (1F801820 or DMA channel 0).
    pub fn write(&mut self, v: u32) {
        if self.phase == Phase::Idle {
            match v >> 29 {
                1 => { self.phase = Phase::Decode; self.remaining = v & 0xFFFF; self.depth = ((v >> 27) & 3) as u8; self.signed = v & 0x0400_0000 != 0; self.bit15 = v & 0x0200_0000 != 0; self.block_idx = if self.depth >= 2 { 4 } else { 0 }; self.in_dc = true; self.param_pos = 0; }
                2 => { self.phase = Phase::Quant; self.colour_tables = v & 1 != 0; self.remaining = if self.colour_tables { 32 } else { 16 }; self.param_pos = 0; }
                3 => { self.phase = Phase::Scale; self.remaining = 32; self.param_pos = 0; }
                _ => { self.remaining = v & 0xFFFF; }
            }
            if self.remaining == 0 { self.phase = Phase::Idle; }
            return;
        }
        match self.phase {
            Phase::Quant => {
                let p = self.param_pos as usize * 4;
                for i in 0..4 { let b = (v >> (i * 8)) as u8; if p + i < 64 { self.qt_lum[p + i] = b; } else { self.qt_col[p + i - 64] = b; } }
            }
            Phase::Scale => { let p = self.param_pos as usize * 2; self.scale[p] = v as i16; self.scale[p + 1] = (v >> 16) as i16; }
            Phase::Decode => { self.halfword(v as u16); self.halfword((v >> 16) as u16); }
            Phase::Idle => {}
        }
        self.param_pos += 1;
        self.remaining -= 1;
        if self.remaining == 0 { self.phase = Phase::Idle; }
    }

    fn halfword(&mut self, n: u16) {
        if self.in_dc {
            if n == 0xFE00 { return; }
            self.coeffs = [0; 64];
            self.q_scale = ((n >> 10) & 0x3F) as u8;
            let dc = ((n & 0x3FF) << 6) as i16 as i32 >> 6;
            let qt = self.table()[0] as i32;
            let val = if self.q_scale == 0 { dc * 2 } else { dc * qt };
            self.coeffs[0] = val.clamp(-0x400, 0x3FF);
            self.k = 0; self.in_dc = false;
            return;
        }
        if n == 0xFE00 { self.finish_block(); return; }
        let run = ((n >> 10) & 0x3F) as u32;
        let k = self.k as u32 + run + 1;
        if k > 63 { self.finish_block(); return; }
        self.k = k as u8;
        let ac = ((n & 0x3FF) << 6) as i16 as i32 >> 6;
        let qt = self.table()[k as usize] as i32;
        let val = if self.q_scale == 0 { ac * 2 } else { (ac * qt * self.q_scale as i32 + 4) / 8 };
        let pos = if self.q_scale == 0 { k as usize } else { ZIGZAG[k as usize] as usize };
        self.coeffs[pos] = val.clamp(-0x400, 0x3FF);
        if k == 63 { self.finish_block(); }
    }
    fn table(&self) -> &[u8; 64] { if self.depth >= 2 && self.block_idx >= 4 { &self.qt_col } else { &self.qt_lum } }
    fn finish_block(&mut self) {
        self.in_dc = true;
        let out = Self::idct(&self.coeffs, &self.scale);
        let idx = self.block_idx as usize;
        self.blocks[idx] = out;
        if self.depth >= 2 {
            // Cr (4), Cb (5), Y1..Y4 (0..3)
            self.block_idx = match idx { 4 => 5, 5 => 0, 3 => 4, i => i as u8 + 1 };
            if idx == 3 { self.emit_colour(); }
        } else { self.emit_mono(); }
    }
    fn idct(src: &[i32; 64], scale: &[i16; 64]) -> [i32; 64] {
        let mut a = *src; let mut b = [0i32; 64];
        for _pass in 0..2 {
            for x in 0..8 { for y in 0..8 {
                let mut sum: i64 = 0;
                for z in 0..8 { sum += a[y + z * 8] as i64 * (scale[x + z * 8] as i64 / 8); }
                b[x + y * 8] = ((sum + 0xFFF) / 0x2000) as i32;
            } }
            core::mem::swap(&mut a, &mut b);
        }
        a
    }
    fn emit_colour(&mut self) {
        let mut rgb = [[0u8; 3]; 256];
        for (bi, (xx, yy)) in [(0usize, 0usize), (8, 0), (0, 8), (8, 8)].iter().enumerate() {
            let yb = self.blocks[bi];
            for y in 0..8 { for x in 0..8 {
                let ci = ((x + xx) / 2) + ((y + yy) / 2) * 8;
                let cr = self.blocks[4][ci]; let cb = self.blocks[5][ci];
                let lum = yb[x + y * 8];
                let r = (359 * cr) >> 8; let g = (-88 * cb - 183 * cr) >> 8; let b = (454 * cb) >> 8;
                let mut r = (lum + r).clamp(-128, 127); let mut g = (lum + g).clamp(-128, 127); let mut b = (lum + b).clamp(-128, 127);
                if !self.signed { r ^= -128; g ^= -128; b ^= -128; }
                rgb[(x + xx) + (y + yy) * 16] = [r as u8, g as u8, b as u8];
            } }
        }
        if self.depth == 3 {
            let bit = if self.bit15 { 0x8000u32 } else { 0 };
            for i in (0..256).step_by(2) {
                let p = |c: [u8; 3]| -> u32 { ((c[0] >> 3) as u32) | ((c[1] >> 3) as u32) << 5 | ((c[2] >> 3) as u32) << 10 | bit };
                self.output.push_back(p(rgb[i]) | p(rgb[i + 1]) << 16);
            }
        } else {
            let mut bytes: Vec<u8> = Vec::with_capacity(768);
            for c in rgb.iter() { bytes.extend_from_slice(c); }
            for w in bytes.chunks_exact(4) { self.output.push_back(u32::from_le_bytes([w[0], w[1], w[2], w[3]])); }
        }
    }
    fn emit_mono(&mut self) {
        let blk = self.blocks[0];
        let mut px = [0u8; 64];
        for i in 0..64 { let mut y = ((blk[i] & 0x1FF) << 23 >> 23).clamp(-128, 127); if !self.signed { y ^= -128; } px[i] = y as u8; }
        if self.depth == 1 { for w in px.chunks_exact(4) { self.output.push_back(u32::from_le_bytes([w[0], w[1], w[2], w[3]])); } }
        else { for w in px.chunks_exact(8) { let mut v = 0u32; for (i, p) in w.iter().enumerate() { v |= ((p >> 4) as u32) << (i * 4); } self.output.push_back(v); } }
    }
}
