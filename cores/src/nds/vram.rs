//! DS video RAM: nine banks (A-I) that VRAMCNT maps into different "regions"
//! (2D engine backgrounds/sprites, 3D textures, extended palettes, ARM7 memory, LCDC).
//! Each region is split into 16 KB pages; a page can have several banks overlapping (values OR).

pub const BANK_SIZE: [usize; 9] = [0x20000, 0x20000, 0x20000, 0x20000, 0x10000, 0x4000, 0x4000, 0x8000, 0x4000];
const LCDC_BASE: [u32; 9] = [0x00000, 0x20000, 0x40000, 0x60000, 0x80000, 0x90000, 0x94000, 0x98000, 0xA0000];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Region { ABg = 0, AObj, BBg, BObj, Arm7, Tex, TexPal, AExtBg, AExtObj, BExtBg, BExtObj }
const REGION_PAGES: [usize; 11] = [32, 16, 8, 8, 16, 32, 8, 2, 1, 2, 1];

#[derive(Clone, Copy, Default)]
struct Map { n: u8, bank: [u8; 4], off: [u32; 4] }

crate::snap_struct!(Map { n, bank, off });
crate::snap_struct!(Vram { banks, cnt, maps });
pub struct Vram {
    pub banks: Vec<Vec<u8>>,
    pub cnt: [u8; 9],
    maps: Vec<Vec<Map>>,
}

impl Vram {
    pub fn new() -> Vram {
        Vram {
            banks: BANK_SIZE.iter().map(|&s| vec![0u8; s]).collect(),
            cnt: [0; 9],
            maps: REGION_PAGES.iter().map(|&n| vec![Map::default(); n]).collect(),
        }
    }

    pub fn set_cnt(&mut self, bank: usize, v: u8) {
        self.cnt[bank] = v;
        self.remap();
    }

    fn add(&mut self, r: Region, page: usize, bank: usize, pages: usize) {
        for p in 0..pages {
            let list = &mut self.maps[r as usize];
            let idx = page + p;
            if idx >= list.len() { break; }
            let m = &mut list[idx];
            if (m.n as usize) < 4 {
                m.bank[m.n as usize] = bank as u8;
                m.off[m.n as usize] = (p * 0x4000) as u32;
                m.n += 1;
            }
        }
    }

    fn remap(&mut self) {
        for list in &mut self.maps {
            for m in list.iter_mut() { *m = Map::default(); }
        }
        for bank in 0..9 {
            let c = self.cnt[bank];
            if c & 0x80 == 0 { continue; }
            let mst = if bank < 2 { c & 3 } else { c & 7 };
            let ofs = ((c >> 3) & 3) as usize;
            let pages = BANK_SIZE[bank] / 0x4000;
            use Region::*;
            match (bank, mst) {
                (_, 0) => {} // LCDC: addressed directly
                (0..=3, 1) => self.add(ABg, ofs * 8, bank, 8),
                (0 | 1, 2) => self.add(AObj, (ofs & 1) * 8, bank, 8),
                (0..=3, 3) => self.add(Tex, ofs * 8, bank, 8),
                (2 | 3, 2) => self.add(Arm7, (ofs & 1) * 8, bank, 8),
                (2, 4) => self.add(BBg, 0, bank, 8),
                (3, 4) => self.add(BObj, 0, bank, 8),
                (4, 1) => self.add(ABg, 0, bank, 4),
                (4, 2) => self.add(AObj, 0, bank, 4),
                (4, 3) => self.add(TexPal, 0, bank, 4),
                (4, 4) => self.add(AExtBg, 0, bank, 2),
                (5 | 6, 1) => self.add(ABg, (ofs & 1) + 4 * (ofs >> 1), bank, 1),
                (5 | 6, 2) => self.add(AObj, (ofs & 1) + 4 * (ofs >> 1), bank, 1),
                (5 | 6, 3) => self.add(TexPal, (ofs & 1) + 4 * (ofs >> 1), bank, 1),
                (5 | 6, 4) => self.add(AExtBg, ofs & 1, bank, 1),
                (5 | 6, 5) => self.add(AExtObj, 0, bank, 1),
                (7, 1) => self.add(BBg, 0, bank, 2),
                (7, 2) => self.add(BExtBg, 0, bank, 2),
                (8, 1) => self.add(BBg, 2, bank, 1),
                (8, 2) => self.add(BObj, 0, bank, 1),
                (8, 3) => self.add(BExtObj, 0, bank, 1),
                _ => { let _ = pages; }
            }
        }
    }

    #[inline]
    pub fn read8(&self, r: Region, off: u32) -> u8 {
        let list = &self.maps[r as usize];
        // region page counts are powers of two
        let m = &list[(off as usize >> 14) & (list.len() - 1)];
        let o = off as usize & 0x3FFF;
        match m.n {
            0 => 0,
            1 => self.banks[m.bank[0] as usize][m.off[0] as usize + o],
            n => {
                let mut v = 0u8;
                for i in 0..n as usize { v |= self.banks[m.bank[i] as usize][m.off[i] as usize + o]; }
                v
            }
        }
    }
    #[inline]
    pub fn read16(&self, r: Region, off: u32) -> u16 {
        if off & 1 == 0 {
            let list = &self.maps[r as usize];
            let m = &list[(off as usize >> 14) & (list.len() - 1)];
            if m.n == 1 {
                let b = &self.banks[m.bank[0] as usize];
                let o = m.off[0] as usize + (off as usize & 0x3FFF);
                return u16::from_le_bytes([b[o], b[o + 1]]);
            }
        }
        self.read8(r, off) as u16 | (self.read8(r, off + 1) as u16) << 8
    }
    pub fn read32(&self, r: Region, off: u32) -> u32 {
        self.read16(r, off) as u32 | (self.read16(r, off + 2) as u32) << 16
    }
    pub fn write8(&mut self, r: Region, off: u32, v: u8) {
        let list = &self.maps[r as usize];
        let m = list[(off as usize >> 14) & (list.len() - 1)];
        for i in 0..m.n as usize {
            self.banks[m.bank[i] as usize][m.off[i] as usize + (off as usize & 0x3FFF)] = v;
        }
    }

    /// Copy a whole region into a flat buffer (used by the 3D renderer for fast texture reads).
    pub fn copy_region(&self, r: Region, out: &mut Vec<u8>) {
        let list = &self.maps[r as usize];
        out.resize(list.len() * 0x4000, 0);
        for (p, m) in list.iter().enumerate() {
            let dst = &mut out[p * 0x4000..(p + 1) * 0x4000];
            match m.n {
                0 => dst.fill(0),
                1 => {
                    let o = m.off[0] as usize;
                    dst.copy_from_slice(&self.banks[m.bank[0] as usize][o..o + 0x4000]);
                }
                n => {
                    dst.fill(0);
                    for i in 0..n as usize {
                        let o = m.off[i] as usize;
                        for (d, s) in dst.iter_mut().zip(&self.banks[m.bank[i] as usize][o..o + 0x4000]) { *d |= *s; }
                    }
                }
            }
        }
    }

    /// LCDC mode: banks appear linearly at 0x06800000 when mapped with MST=0.
    fn lcdc(&self, off: u32) -> Option<(usize, usize)> {
        for bank in 0..9 {
            let base = LCDC_BASE[bank];
            if off >= base && off < base + BANK_SIZE[bank] as u32 {
                if self.cnt[bank] & 0x87 == 0x80 { return Some((bank, (off - base) as usize)); }
                return None;
            }
        }
        None
    }

    /// ARM9 view of 0x06000000-0x06FFFFFF
    fn decode9(addr: u32) -> Option<(Region, u32)> {
        let off = addr & 0xFFFFF;
        Some(match (addr >> 21) & 7 {
            0 => (Region::ABg, addr & 0x7FFFF),
            1 => (Region::BBg, addr & 0x1FFFF),
            2 => (Region::AObj, addr & 0x3FFFF),
            3 => (Region::BObj, addr & 0x1FFFF),
            _ => { let _ = off; return None; }
        })
    }
    pub fn arm9_read8(&self, addr: u32) -> u8 {
        if let Some((r, o)) = Self::decode9(addr) { return self.read8(r, o); }
        match self.lcdc(addr & 0xFFFFF) { Some((b, o)) => self.banks[b][o], None => 0 }
    }
    pub fn arm9_write8(&mut self, addr: u32, v: u8) {
        if let Some((r, o)) = Self::decode9(addr) { return self.write8(r, o, v); }
        if let Some((b, o)) = self.lcdc(addr & 0xFFFFF) { self.banks[b][o] = v; }
    }
    pub fn arm7_read8(&self, addr: u32) -> u8 { self.read8(Region::Arm7, addr & 0x3FFFF) }
    pub fn arm7_write8(&mut self, addr: u32, v: u8) { self.write8(Region::Arm7, addr & 0x3FFFF, v) }

    /// VRAMSTAT for the ARM7: which of C/D are mapped to it
    pub fn stat7(&self) -> u8 {
        let c = (self.cnt[2] & 0x87 == 0x82) as u8;
        let d = ((self.cnt[3] & 0x87 == 0x82) as u8) << 1;
        c | d
    }
    pub fn lcdc_bank(&self, bank: usize) -> Option<&[u8]> {
        if self.cnt[bank] & 0x87 == 0x80 { Some(&self.banks[bank]) } else { None }
    }
}
