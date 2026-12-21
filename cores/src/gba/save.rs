//! GBA cartridge save memory: SRAM, Flash (64K / 128K) and serial EEPROM (512 B / 8 KB).
use crate::prelude::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { None, Sram, Flash64, Flash128, Eeprom }
crate::snap_enum!(Kind { None, Sram, Flash64, Flash128, Eeprom });
crate::snap_struct!(Save { kind, data, step, id_mode, erase_ready, write_next, bank_next, bank, ee_bits, ee_in, ee_out, ee_out_n });

pub struct Save {
    pub kind: Kind,
    pub data: Vec<u8>,
    // flash
    step: u8,
    id_mode: bool,
    erase_ready: bool,
    write_next: bool,
    bank_next: bool,
    bank: usize,
    // eeprom
    pub ee_bits: u32, // address width: 6 (512 B) or 14 (8 KB)
    ee_in: Vec<u8>,
    ee_out: u64,
    ee_out_n: u32,
}

impl Save {
    pub fn detect(rom: &[u8]) -> Save {
        let mut kind = Kind::None;
        let tags: [(&[u8], Kind); 6] = [
            (b"EEPROM_V", Kind::Eeprom),
            (b"SRAM_V", Kind::Sram),
            (b"SRAM_F_V", Kind::Sram),
            (b"FLASH_V", Kind::Flash64),
            (b"FLASH512_V", Kind::Flash64),
            (b"FLASH1M_V", Kind::Flash128),
        ];
        'scan: for i in (0..rom.len().saturating_sub(12)).step_by(4) {
            let c = rom[i];
            if c != b'E' && c != b'S' && c != b'F' {
                continue;
            }
            for (tag, k) in tags {
                if rom[i..].starts_with(tag) {
                    kind = k;
                    break 'scan;
                }
            }
        }
        let size = match kind {
            Kind::None => 0,
            Kind::Sram => 0x8000,
            Kind::Flash64 => 0x10000,
            Kind::Flash128 => 0x20000,
            Kind::Eeprom => 0x2000,
        };
        Save {
            kind,
            data: vec![0xFF; size],
            step: 0,
            id_mode: false,
            erase_ready: false,
            write_next: false,
            bank_next: false,
            bank: 0,
            ee_bits: 0,
            ee_in: Vec::with_capacity(96),
            ee_out: 0,
            ee_out_n: 0,
        }
    }

    pub fn load(&mut self, d: &[u8]) {
        if self.kind == Kind::Eeprom && d.len() == 512 {
            self.set_eeprom_bits(6);
        }
        let n = d.len().min(self.data.len());
        self.data[..n].copy_from_slice(&d[..n]);
    }

    pub fn set_eeprom_bits(&mut self, bits: u32) {
        if self.ee_bits == bits {
            return;
        }
        self.ee_bits = bits;
        self.data.resize(if bits == 6 { 512 } else { 0x2000 }, 0xFF);
    }

    // ------------------------------------------------------------------ SRAM / Flash (8-bit bus)
    pub fn read8(&self, a: u32) -> u8 {
        let a = (a & 0xFFFF) as usize;
        match self.kind {
            Kind::Sram => self.data[a & 0x7FFF],
            Kind::Flash64 | Kind::Flash128 => {
                if self.id_mode && a < 2 {
                    let id = if self.kind == Kind::Flash128 { [0xC2, 0x09] } else { [0xBF, 0xD4] };
                    id[a]
                } else {
                    self.data[(self.bank * 0x10000 + a) % self.data.len()]
                }
            }
            _ => 0xFF,
        }
    }

    pub fn write8(&mut self, a: u32, v: u8) {
        let a = (a & 0xFFFF) as usize;
        match self.kind {
            Kind::Sram => self.data[a & 0x7FFF] = v,
            Kind::Flash64 | Kind::Flash128 => self.flash_write(a, v),
            _ => {}
        }
    }

    fn flash_write(&mut self, a: usize, v: u8) {
        if self.write_next {
            let i = (self.bank * 0x10000 + a) % self.data.len();
            self.data[i] = v;
            self.write_next = false;
            return;
        }
        if self.bank_next && a == 0 {
            self.bank = (v & 1) as usize;
            self.bank_next = false;
            return;
        }
        match (self.step, a, v) {
            (0, 0x5555, 0xAA) => self.step = 1,
            (1, 0x2AAA, 0x55) => self.step = 2,
            (2, 0x5555, cmd) => {
                self.step = 0;
                match cmd {
                    0x90 => self.id_mode = true,
                    0xF0 => self.id_mode = false,
                    0x80 => self.erase_ready = true,
                    0x10 if self.erase_ready => {
                        self.data.iter_mut().for_each(|b| *b = 0xFF);
                        self.erase_ready = false;
                    }
                    0xA0 => self.write_next = true,
                    0xB0 => self.bank_next = true,
                    _ => {}
                }
            }
            (2, sector, 0x30) if self.erase_ready => {
                let start = (self.bank * 0x10000 + (sector & 0xF000)) % self.data.len();
                for b in &mut self.data[start..start + 0x1000] {
                    *b = 0xFF;
                }
                self.erase_ready = false;
                self.step = 0;
            }
            (_, _, 0xF0) => {
                self.id_mode = false;
                self.step = 0;
            }
            _ => self.step = 0,
        }
    }

    // ------------------------------------------------------------------ EEPROM (serial, 1 bit per access)
    pub fn ee_read(&mut self) -> u16 {
        if self.ee_out_n > 0 {
            self.ee_out_n -= 1;
            if self.ee_out_n >= 64 { 0 } else { ((self.ee_out >> self.ee_out_n) & 1) as u16 }
        } else {
            1 // ready
        }
    }

    pub fn ee_write(&mut self, v: u16) {
        if self.ee_bits == 0 {
            self.set_eeprom_bits(14);
        }
        self.ee_in.push((v & 1) as u8);
        let n = self.ee_in.len();
        let bits = self.ee_bits as usize;
        if n < 2 {
            return;
        }
        let read = self.ee_in[0] == 1 && self.ee_in[1] == 1;
        let write = self.ee_in[0] == 1 && self.ee_in[1] == 0;
        if !read && !write {
            self.ee_in.clear();
            return;
        }
        let addr = |s: &Save| -> usize {
            s.ee_in[2..2 + bits].iter().fold(0usize, |a, &b| (a << 1) | b as usize) & 0x3FF
        };
        if read && n == 2 + bits + 1 {
            let at = addr(self) * 8;
            let mut v = 0u64;
            for i in 0..8 {
                v = (v << 8) | *self.data.get(at + i).unwrap_or(&0xFF) as u64;
            }
            self.ee_out = v;
            self.ee_out_n = 68;
            self.ee_in.clear();
        } else if write && n == 2 + bits + 64 + 1 {
            let at = addr(self) * 8;
            for i in 0..8 {
                let byte = self.ee_in[2 + bits + i * 8..2 + bits + i * 8 + 8].iter().fold(0u8, |a, &b| (a << 1) | b);
                if let Some(d) = self.data.get_mut(at + i) {
                    *d = byte;
                }
            }
            self.ee_out_n = 0;
            self.ee_in.clear();
        }
    }
}
