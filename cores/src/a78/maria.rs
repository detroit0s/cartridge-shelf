//! The Atari 7800's MARIA: each frame it walks the display list list (one 3-byte entry per zone of
//! up to 16 lines, with the display list interrupt and the holey-DMA flags), and on every line of a
//! zone it walks that zone's display list (4-byte headers, or 5-byte ones for the write mode and the
//! indirect character mode) fetching graphics bytes into a 160-cell line, which the read mode
//! turns into 320 pixels through eight palettes of three colours and the background. The time
//! the fetches take is stolen from the CPU. 262 lines; the picture is lines 25 to 248.

use crate::prelude::*;

pub const W: usize = 320;
pub const H: usize = 224;
const FIRST_LINE: u32 = 16;
const LAST_LINE: u32 = 258;
const TOP: u32 = 25;

/// The 256 colours (hue in the high nibble, luminance in the low), as the ProSystem palette.
pub const PALETTE: [u32; 256] = [
    0x000000, 0x141414, 0x292929, 0x3D3D3D, 0x525252, 0x666666, 0x7A7A7A, 0x8F8F8F, 0xA3A3A3, 0xB8B8B8, 0xCCCCCC, 0xE0E0E0, 0xF5F5F5, 0xFFFFFF, 0xFFFFFF, 0xFFFFFF,
    0x181100, 0x2C2500, 0x413A00, 0x554E00, 0x6A6200, 0x7E7700, 0x928B00, 0xA7A000, 0xBBB40E, 0xD0C822, 0xE4DD37, 0xF8F14B, 0xFFFF5F, 0xFFFF74, 0xFFFF88, 0xFFFF9D,
    0x3B0000, 0x500C00, 0x642100, 0x793500, 0x8D4900, 0xA15E00, 0xB67209, 0xCA871D, 0xDF9B31, 0xF3AF46, 0xFFC45A, 0xFFD86F, 0xFFED83, 0xFFFF97, 0xFFFFAC, 0xFFFFC0,
    0x520000, 0x660000, 0x7B0900, 0x8F1E08, 0xA4321C, 0xB84731, 0xCC5B45, 0xE16F5A, 0xF5846E, 0xFF9882, 0xFFAD97, 0xFFC1AB, 0xFFD5C0, 0xFFEAD4, 0xFFFEE8, 0xFFFFFD,
    0x570013, 0x6B0027, 0x7F003C, 0x940D50, 0xA82265, 0xBD3679, 0xD14B8D, 0xE55FA2, 0xFA73B6, 0xFF88CB, 0xFF9CDF, 0xFFB1F3, 0xFFC5FF, 0xFFD9FF, 0xFFEEFF, 0xFFFFFF,
    0x480057, 0x5D006B, 0x710080, 0x860894, 0x9A1CA9, 0xAE30BD, 0xC345D1, 0xD759E6, 0xEC6EFA, 0xFF82FF, 0xFF96FF, 0xFFABFF, 0xFFBFFF, 0xFFD4FF, 0xFFE8FF, 0xFFFCFF,
    0x2A0088, 0x3F009C, 0x5300B1, 0x670DC5, 0x7C22DA, 0x9036EE, 0xA54AFF, 0xB95FFF, 0xCD73FF, 0xE288FF, 0xF69CFF, 0xFFB0FF, 0xFFC5FF, 0xFFD9FF, 0xFFEEFF, 0xFFFFFF,
    0x03009B, 0x1700B0, 0x2C09C4, 0x401DD9, 0x5532ED, 0x6946FF, 0x7D5BFF, 0x926FFF, 0xA683FF, 0xBB98FF, 0xCFACFF, 0xE3C1FF, 0xF8D5FF, 0xFFE9FF, 0xFFFEFF, 0xFFFFFF,
    0x00008D, 0x000CA1, 0x0420B6, 0x1835CA, 0x2D49DE, 0x415DF3, 0x5672FF, 0x6A86FF, 0x7E9BFF, 0x93AFFF, 0xA7C3FF, 0xBCD8FF, 0xD0ECFF, 0xE4FFFF, 0xF9FFFF, 0xFFFFFF,
    0x001060, 0x002574, 0x003989, 0x004E9D, 0x0D62B1, 0x2176C6, 0x368BDA, 0x4A9FEF, 0x5EB4FF, 0x73C8FF, 0x87DCFF, 0x9CF1FF, 0xB0FFFF, 0xC4FFFF, 0xD9FFFF, 0xEDFFFF,
    0x00261E, 0x003A32, 0x004F46, 0x00635B, 0x00776F, 0x108C84, 0x25A098, 0x39B5AC, 0x4EC9C1, 0x62DDD5, 0x76F2EA, 0x8BFFFE, 0x9FFFFF, 0xB4FFFF, 0xC8FFFF, 0xDCFFFF,
    0x003300, 0x004700, 0x005C00, 0x007012, 0x008527, 0x12993B, 0x27AD50, 0x3BC264, 0x4FD678, 0x64EB8D, 0x78FFA1, 0x8DFFB6, 0xA1FFCA, 0xB5FFDE, 0xCAFFF3, 0xDEFFFF,
    0x003500, 0x004900, 0x005E00, 0x007200, 0x128700, 0x269B00, 0x3BAF10, 0x4FC425, 0x63D839, 0x78ED4E, 0x8CFF62, 0xA1FF76, 0xB5FF8B, 0xC9FF9F, 0xDEFFB4, 0xF2FFC8,
    0x002C00, 0x004000, 0x0B5400, 0x1F6900, 0x347D00, 0x489200, 0x5DA600, 0x71BA00, 0x85CF11, 0x9AE326, 0xAEF83A, 0xC3FF4E, 0xD7FF63, 0xEBFF77, 0xFFFF8C, 0xFFFFA0,
    0x0B1900, 0x1F2D00, 0x334100, 0x485600, 0x5C6A00, 0x717F00, 0x859300, 0x99A700, 0xAEBC09, 0xC2D01D, 0xD7E532, 0xEBF946, 0xFFFF5B, 0xFFFF6F, 0xFFFF83, 0xFFFF98,
    0x310000, 0x451500, 0x5A2900, 0x6E3D00, 0x825200, 0x976600, 0xAB7B00, 0xC08F0E, 0xD4A322, 0xE8B837, 0xFDCC4B, 0xFFE160, 0xFFF574, 0xFFFF88, 0xFFFF9D, 0xFFFFB1,
];

crate::snap_struct!(Maria { regs, line, dll, zone_left, zone_offset, dli_zone, holey, dl, wmode });
pub struct Maria {
    /// 0x20-0x3F
    pub regs: [u8; 0x20],
    pub line: u32,
    dll: u16,
    zone_left: i32,
    zone_offset: u8,
    dli_zone: bool,
    holey: u8,
    dl: u16,
    wmode: bool,
    pub fb: Vec<u8>,
    pub skip: bool,
}

/// What the machine must give MARIA: a way to read memory for its fetches.
pub trait Mem { fn fetch(&self, a: u16) -> u8; }

impl Maria {
    pub fn new() -> Maria { Maria { regs: [0; 0x20], line: 1, dll: 0, zone_left: -1, zone_offset: 0, dli_zone: false, holey: 0, dl: 0, wmode: false, fb: vec![0; W * H * 4], skip: false } }
    pub fn dma_on(&self) -> bool { self.regs[0x1C] & 0x60 == 0x40 }
    pub fn vblank(&self) -> bool { !(FIRST_LINE..LAST_LINE).contains(&self.line) }

    /// Renders the current line if it is in the display area; returns the CPU cycles MARIA took
    /// and whether a display list interrupt is due.
    pub fn render_line<M: Mem>(&mut self, mem: &M) -> (u32, bool) {
        let line = self.line;
        if !(FIRST_LINE..=LAST_LINE).contains(&line) || !self.dma_on() { return (0, false); }
        let mut cycles = 31u32;
        let mut dli = false;
        if line == FIRST_LINE {
            cycles += 7;
            self.dll = (self.regs[0x0C] as u16) << 8 | self.regs[0x10] as u16;
            self.zone_left = -1;
        }
        if self.zone_left < 0 {
            let b0 = mem.fetch(self.dll);
            self.dli_zone = b0 & 0x80 != 0;
            self.holey = (b0 >> 5) & 3;
            self.zone_offset = b0 & 0xF;
            self.zone_left = self.zone_offset as i32;
            self.dl = (mem.fetch(self.dll.wrapping_add(1)) as u16) << 8 | mem.fetch(self.dll.wrapping_add(2)) as u16;
            self.dll = self.dll.wrapping_add(3);
            if self.dli_zone && line != LAST_LINE { dli = true; }
        }
        let offset = self.zone_left as u8;
        let mut cells = [0u8; 160];
        let kangaroo = self.regs[0x1C] & 4 != 0;
        let two_byte = self.regs[0x1C] & 0x10 != 0;
        let mut dl = self.dl;
        loop {
            let b1 = mem.fetch(dl.wrapping_add(1));
            if b1 & 0x5F == 0 { break; }
            let lo = mem.fetch(dl);
            let (hi, palette, width, hpos, indirect) = if b1 & 0x1F != 0 {
                let r = (mem.fetch(dl.wrapping_add(2)), b1 >> 5, 32 - (b1 & 0x1F) as u32, mem.fetch(dl.wrapping_add(3)), false);
                dl = dl.wrapping_add(4); cycles += 8; r
            } else {
                self.wmode = b1 & 0x80 != 0;
                let b3 = mem.fetch(dl.wrapping_add(3));
                let r = (mem.fetch(dl.wrapping_add(2)), b3 >> 5, 32 - (b3 & 0x1F) as u32, mem.fetch(dl.wrapping_add(4)), b1 & 0x20 != 0);
                dl = dl.wrapping_add(5); cycles += 10; r
            };
            let mut h = hpos as usize;
            let pal = palette << 2;
            let mut put = |cells: &mut [u8; 160], h: &mut usize, byte: u8, wmode: bool| {
                if wmode {
                    let a = (byte & 0x0C) | (byte >> 6);
                    let b = ((byte >> 4) & 3) | ((byte & 3) << 2);
                    for c in [a, b] { if *h < 160 && (c != 0 || kangaroo) { cells[*h] = if c == 0 { 0 } else { (pal & 0x10) | c }; } *h += 1; }
                } else {
                    for i in 0..4 { let c = (byte >> (6 - i * 2)) & 3; if *h < 160 && (c != 0 || kangaroo) { cells[*h] = if c == 0 { 0 } else { pal | c }; } *h += 1; }
                }
            };
            if indirect {
                let charbase = self.regs[0x14].wrapping_add(offset);
                for i in 0..width {
                    let idx = mem.fetch((lo as u16 | (hi as u16) << 8).wrapping_add(i as u16));
                    cycles += 9;
                    let a = (charbase as u16) << 8 | idx as u16;
                    let byte = if self.holey_skip(a) { 0 } else { mem.fetch(a) };
                    put(&mut cells, &mut h, byte, self.wmode);
                    if two_byte {
                        cycles += 3;
                        let a2 = (charbase as u16) << 8 | idx.wrapping_add(1) as u16;
                        let byte = if self.holey_skip(a2) { 0 } else { mem.fetch(a2) };
                        put(&mut cells, &mut h, byte, self.wmode);
                    }
                }
            } else {
                let base = (hi.wrapping_add(offset) as u16) << 8 | lo as u16;
                for i in 0..width {
                    let a = base.wrapping_add(i as u16);
                    cycles += 3;
                    let byte = if self.holey_skip(a) { 0 } else { mem.fetch(a) };
                    put(&mut cells, &mut h, byte, self.wmode);
                }
            }
        }
        if (TOP..TOP + H as u32).contains(&line) && !self.skip { self.output(line - TOP, &cells); }
        self.zone_left -= 1;
        (cycles, dli)
    }
    fn holey_skip(&self, a: u16) -> bool { a >= 0x8000 && ((self.holey & 2 != 0 && a & 0x1000 != 0) || (self.holey & 1 != 0 && a & 0x0800 != 0)) }
    fn colour(&self, cell: u8) -> u32 { let idx = if cell & 3 != 0 { self.regs[(cell & 0x1F) as usize] } else { self.regs[0] }; PALETTE[idx as usize] }
    fn output(&mut self, row: u32, cells: &[u8; 160]) {
        let mode = self.regs[0x1C] & 3;
        let o = row as usize * W * 4;
        for (i, &cell) in cells.iter().enumerate() {
            let (a, b) = match mode {
                0 => (cell, cell),
                2 => ((cell & 0x10) | ((cell >> 3) & 1) | (cell & 2), (cell & 0x10) | ((cell >> 2) & 1) | ((cell & 1) << 1)),
                3 => (cell & 0x1E, (cell & 0x1C) | ((cell & 1) << 1)),
                _ => (0, 0),
            };
            for (k, c) in [a, b].iter().enumerate() {
                let rgb = if mode == 1 { 0 } else { self.colour(*c) };
                let p = o + (i * 2 + k) * 4;
                self.fb[p] = (rgb >> 16) as u8; self.fb[p + 1] = (rgb >> 8) as u8; self.fb[p + 2] = rgb as u8; self.fb[p + 3] = 255;
            }
        }
    }
    /// The next line; true when the frame wrapped.
    pub fn next_line(&mut self, lines: u32) -> bool { self.line += 1; if self.line > lines { self.line = 1; true } else { false } }
}
