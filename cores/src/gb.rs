//! Game Boy / Game Boy Color core.
//! CPU (Sharp SM83), memory map + cartridge mappers, timer, PPU (DMG + CGB), joypad.
//! Sound lives in `gb_apu.rs`.
use crate::prelude::*;

use crate::gb_apu::Apu;
use crate::{btn, Core};

const W: usize = 160;
const H: usize = 144;
const CYCLES_PER_FRAME: u32 = 70_224;

// classic green DMG shades
const DMG_SHADES: [[u8; 3]; 4] = [[0xE0, 0xF8, 0xD0], [0x88, 0xC0, 0x70], [0x34, 0x68, 0x56], [0x08, 0x18, 0x20]];

const FZ: u8 = 0x80;
const FN: u8 = 0x40;
const FH: u8 = 0x20;
const FC: u8 = 0x10;

#[derive(Clone, Copy, PartialEq)]
enum Mbc { None, Mbc1, Mbc2, Mbc3, Mbc5 }
crate::snap_enum!(Mbc { None, Mbc1, Mbc2, Mbc3, Mbc5 });

pub struct Gb {
    // ---- cpu
    a: u8, f: u8, b: u8, c: u8, d: u8, e: u8, h: u8, l: u8,
    sp: u16, pc: u16,
    ime: bool, ime_pending: bool, halted: bool, halt_bug: bool,
    // ---- cartridge
    rom: Vec<u8>, ram: Vec<u8>, mbc: Mbc, battery: bool,
    rom_bank: usize, ram_bank: usize, ram_on: bool, mbc1_mode: u8, mbc1_hi: usize,
    // ---- memory
    vram: Vec<u8>, wram: Vec<u8>, oam: [u8; 0xA0], hram: [u8; 0x7F], io: [u8; 0x80],
    ie: u8, iflag: u8,
    // ---- color
    cgb: bool, vram_bank: usize, wram_bank: usize, double_speed: bool, key1: u8,
    bg_pal: [u8; 64], obj_pal: [u8; 64], bcps: u8, ocps: u8,
    hdma_src: u16, hdma_dst: u16, hdma_left: u8, hdma_active: bool,
    // ---- timer
    div: u16,
    // ---- serial port (the link cable): SB, SC, and the cycles left on a transfer we clock
    sb: u8, sc: u8, serial_left: u32,
    // ---- ppu
    dot: u32, ly: u8, mode: u8, win_line: u8, stat_line: bool, frame_done: bool,
    fb: Vec<u8>,
    // ---- input / sound
    buttons: u32,
    apu: Apu,
}

impl Gb {
    pub fn new(rom: Vec<u8>) -> Self {
        let cart_type = *rom.get(0x147).unwrap_or(&0);
        let (mbc, battery) = match cart_type {
            0x00 | 0x08 | 0x09 => (Mbc::None, cart_type == 0x09),
            0x01..=0x03 => (Mbc::Mbc1, cart_type == 0x03),
            0x05 | 0x06 => (Mbc::Mbc2, cart_type == 0x06),
            0x0F..=0x13 => (Mbc::Mbc3, matches!(cart_type, 0x0F | 0x10 | 0x13)),
            0x19..=0x1E => (Mbc::Mbc5, matches!(cart_type, 0x1B | 0x1E)),
            _ => (Mbc::Mbc5, true),
        };
        let ram_size = match (mbc, *rom.get(0x149).unwrap_or(&0)) {
            (Mbc::Mbc2, _) => 512,
            (_, 1) => 0x800,
            (_, 2) => 0x2000,
            (_, 3) => 0x8000,
            (_, 4) => 0x20000,
            (_, 5) => 0x10000,
            _ => 0,
        };
        let cgb = matches!(rom.get(0x143), Some(0x80) | Some(0xC0));
        let mut gb = Gb {
            a: 0, f: 0, b: 0, c: 0, d: 0, e: 0, h: 0, l: 0, sp: 0xFFFE, pc: 0x0100,
            ime: false, ime_pending: false, halted: false, halt_bug: false,
            rom, ram: vec![0xFF; ram_size], mbc, battery,
            rom_bank: 1, ram_bank: 0, ram_on: false, mbc1_mode: 0, mbc1_hi: 0,
            vram: vec![0; 0x4000], wram: vec![0; 0x8000], oam: [0; 0xA0], hram: [0; 0x7F], io: [0; 0x80],
            ie: 0, iflag: 0xE1,
            cgb, vram_bank: 0, wram_bank: 1, double_speed: false, key1: 0,
            bg_pal: [0xFF; 64], obj_pal: [0xFF; 64], bcps: 0, ocps: 0,
            hdma_src: 0, hdma_dst: 0, hdma_left: 0xFF, hdma_active: false,
            div: 0xABCC,
            sb: 0, sc: 0x7E, serial_left: 0,
            dot: 0, ly: 0, mode: 2, win_line: 0, stat_line: false, frame_done: false,
            fb: vec![0xFF; W * H * 4],
            buttons: 0,
            apu: Apu::new(),
        };
        // register state after the boot ROM
        if cgb {
            gb.a = 0x11; gb.f = 0x80; gb.b = 0x00; gb.c = 0x00; gb.d = 0xFF; gb.e = 0x56; gb.h = 0x00; gb.l = 0x0D;
        } else {
            gb.a = 0x01; gb.f = 0xB0; gb.b = 0x00; gb.c = 0x13; gb.d = 0x00; gb.e = 0xD8; gb.h = 0x01; gb.l = 0x4D;
        }
        for (r, v) in [(0x40, 0x91u8), (0x47, 0xFC), (0x48, 0xFF), (0x49, 0xFF), (0x41, 0x85)] {
            gb.io[r] = v;
        }
        gb.apu.power_on_defaults();
        gb
    }

    // =========================================================================== memory
    fn rom_byte(&self, addr: usize) -> u8 {
        if self.rom.is_empty() { 0xFF } else { self.rom[addr % self.rom.len()] }
    }

    fn read(&self, addr: u16) -> u8 {
        let a = addr as usize;
        match addr {
            0x0000..=0x3FFF => {
                if self.mbc == Mbc::Mbc1 && self.mbc1_mode == 1 {
                    self.rom_byte((self.mbc1_hi << 5) * 0x4000 + a)
                } else {
                    self.rom_byte(a)
                }
            }
            0x4000..=0x7FFF => self.rom_byte(self.rom_bank * 0x4000 + (a - 0x4000)),
            0x8000..=0x9FFF => self.vram[self.vram_bank * 0x2000 + (a - 0x8000)],
            0xA000..=0xBFFF => {
                if !self.ram_on || self.ram.is_empty() {
                    return 0xFF;
                }
                match self.mbc {
                    Mbc::Mbc2 => self.ram[a & 0x1FF] | 0xF0,
                    Mbc::Mbc3 if self.ram_bank >= 8 => 0, // clock registers (time is not emulated)
                    _ => {
                        let bank = if self.mbc == Mbc::Mbc1 && self.mbc1_mode == 0 { 0 } else { self.ram_bank };
                        self.ram[(bank * 0x2000 + (a - 0xA000)) % self.ram.len()]
                    }
                }
            }
            0xC000..=0xCFFF => self.wram[a - 0xC000],
            0xD000..=0xDFFF => self.wram[self.wram_bank * 0x1000 + (a - 0xD000)],
            0xE000..=0xFDFF => self.read(addr - 0x2000),
            0xFE00..=0xFE9F => self.oam[a - 0xFE00],
            0xFEA0..=0xFEFF => 0xFF,
            0xFF00..=0xFF7F => self.read_io(a - 0xFF00),
            0xFF80..=0xFFFE => self.hram[a - 0xFF80],
            0xFFFF => self.ie,
        }
    }

    fn write(&mut self, addr: u16, v: u8) {
        let a = addr as usize;
        match addr {
            0x0000..=0x7FFF => self.write_mbc(a, v),
            0x8000..=0x9FFF => self.vram[self.vram_bank * 0x2000 + (a - 0x8000)] = v,
            0xA000..=0xBFFF => {
                if !self.ram_on || self.ram.is_empty() {
                    return;
                }
                match self.mbc {
                    Mbc::Mbc2 => self.ram[a & 0x1FF] = v & 0x0F,
                    Mbc::Mbc3 if self.ram_bank >= 8 => {}
                    _ => {
                        let bank = if self.mbc == Mbc::Mbc1 && self.mbc1_mode == 0 { 0 } else { self.ram_bank };
                        let len = self.ram.len();
                        self.ram[(bank * 0x2000 + (a - 0xA000)) % len] = v;
                    }
                }
            }
            0xC000..=0xCFFF => self.wram[a - 0xC000] = v,
            0xD000..=0xDFFF => self.wram[self.wram_bank * 0x1000 + (a - 0xD000)] = v,
            0xE000..=0xFDFF => self.write(addr - 0x2000, v),
            0xFE00..=0xFE9F => self.oam[a - 0xFE00] = v,
            0xFEA0..=0xFEFF => {}
            0xFF00..=0xFF7F => self.write_io(a - 0xFF00, v),
            0xFF80..=0xFFFE => self.hram[a - 0xFF80] = v,
            0xFFFF => self.ie = v,
        }
    }

    fn write_mbc(&mut self, a: usize, v: u8) {
        let banks = (self.rom.len() / 0x4000).max(2);
        match self.mbc {
            Mbc::None => {}
            Mbc::Mbc1 => match a {
                0x0000..=0x1FFF => self.ram_on = v & 0x0F == 0x0A,
                0x2000..=0x3FFF => {
                    let lo = (v & 0x1F).max(1) as usize;
                    self.rom_bank = ((self.mbc1_hi << 5) | lo) % banks;
                }
                0x4000..=0x5FFF => {
                    self.mbc1_hi = (v & 3) as usize;
                    self.ram_bank = (v & 3) as usize;
                    let lo = (self.rom_bank & 0x1F).max(1);
                    self.rom_bank = ((self.mbc1_hi << 5) | lo) % banks;
                }
                _ => self.mbc1_mode = v & 1,
            },
            Mbc::Mbc2 => {
                if a < 0x4000 {
                    if a & 0x100 == 0 {
                        self.ram_on = v & 0x0F == 0x0A;
                    } else {
                        self.rom_bank = ((v & 0x0F).max(1) as usize) % banks;
                    }
                }
            }
            Mbc::Mbc3 => match a {
                0x0000..=0x1FFF => self.ram_on = v & 0x0F == 0x0A,
                0x2000..=0x3FFF => self.rom_bank = ((v & 0x7F).max(1) as usize) % banks,
                0x4000..=0x5FFF => self.ram_bank = (v & 0x0F) as usize,
                _ => {}
            },
            Mbc::Mbc5 => match a {
                0x0000..=0x1FFF => self.ram_on = v & 0x0F == 0x0A,
                0x2000..=0x2FFF => self.rom_bank = ((self.rom_bank & 0x100) | v as usize) % banks,
                0x3000..=0x3FFF => self.rom_bank = ((self.rom_bank & 0xFF) | (((v & 1) as usize) << 8)) % banks,
                0x4000..=0x5FFF => self.ram_bank = (v & 0x0F) as usize,
                _ => {}
            },
        }
    }

    fn read_io(&self, r: usize) -> u8 {
        match r {
            0x00 => {
                let sel = self.io[0] & 0x30;
                let mut low = 0x0F;
                if sel & 0x10 == 0 {
                    // d-pad
                    if self.buttons & btn::RIGHT != 0 { low &= !1; }
                    if self.buttons & btn::LEFT != 0 { low &= !2; }
                    if self.buttons & btn::UP != 0 { low &= !4; }
                    if self.buttons & btn::DOWN != 0 { low &= !8; }
                }
                if sel & 0x20 == 0 {
                    if self.buttons & btn::A != 0 { low &= !1; }
                    if self.buttons & btn::B != 0 { low &= !2; }
                    if self.buttons & btn::SELECT != 0 { low &= !4; }
                    if self.buttons & btn::START != 0 { low &= !8; }
                }
                0xC0 | sel | low
            }
            0x04 => (self.div >> 8) as u8,
            0x07 => self.io[7] | 0xF8,
            0x01 => self.sb,
            0x02 => if self.cgb { 0x7C | (self.sc & 0x83) } else { 0x7E | (self.sc & 0x81) },
            0x0F => self.iflag | 0xE0,
            0x10..=0x3F => self.apu.read(r),
            0x41 => {
                let coincidence = if self.ly == self.io[0x45] { 4 } else { 0 };
                let mode = if self.io[0x40] & 0x80 == 0 { 0 } else { self.mode };
                0x80 | (self.io[0x41] & 0x78) | coincidence | mode
            }
            0x44 => self.ly,
            0x4D if self.cgb => 0x7E | ((self.double_speed as u8) << 7) | (self.key1 & 1),
            0x4F if self.cgb => 0xFE | self.vram_bank as u8,
            0x55 if self.cgb => if self.hdma_active { self.hdma_left & 0x7F } else { 0xFF },
            0x68 if self.cgb => self.bcps | 0x40,
            0x69 if self.cgb => self.bg_pal[(self.bcps & 0x3F) as usize],
            0x6A if self.cgb => self.ocps | 0x40,
            0x6B if self.cgb => self.obj_pal[(self.ocps & 0x3F) as usize],
            0x70 if self.cgb => 0xF8 | self.wram_bank as u8,
            0x4D | 0x4F | 0x55 | 0x68..=0x6B | 0x70 => 0xFF,
            _ => self.io[r],
        }
    }

    fn write_io(&mut self, r: usize, v: u8) {
        match r {
            0x00 => self.io[0] = v & 0x30,
            0x04 => {
                self.div = 0;
            }
            0x01 => self.sb = v,
            0x02 => {
                self.sc = v & if self.cgb { 0x83 } else { 0x81 };
                // a transfer we clock: 8 bits at 8192 Hz (512 CPU cycles a bit), or 32x faster on the
                // colour model's fast clock; with nobody on the cable 0xFF comes in when it ends
                if self.sc & 0x81 == 0x81 { self.serial_left = 8 * if self.cgb && self.sc & 2 != 0 { 16 } else { 512 }; }
                else { self.serial_left = 0; }
            }
            0x0F => self.iflag = v & 0x1F,
            0x10..=0x3F => self.apu.write(r, v),
            0x40 => {
                let was_on = self.io[0x40] & 0x80 != 0;
                self.io[0x40] = v;
                if was_on && v & 0x80 == 0 {
                    self.ly = 0;
                    self.dot = 0;
                    self.mode = 0;
                } else if !was_on && v & 0x80 != 0 {
                    self.ly = 0;
                    self.dot = 0;
                    self.mode = 2;
                }
            }
            0x41 => self.io[0x41] = v & 0x78,
            0x44 => {}
            0x46 => {
                let src = (v as u16) << 8;
                for i in 0..0xA0u16 {
                    self.oam[i as usize] = self.read(src + i);
                }
                self.io[0x46] = v;
            }
            0x4D if self.cgb => self.key1 = v & 1,
            0x4F if self.cgb => self.vram_bank = (v & 1) as usize,
            0x51 if self.cgb => self.hdma_src = (self.hdma_src & 0x00FF) | ((v as u16) << 8),
            0x52 if self.cgb => self.hdma_src = (self.hdma_src & 0xFF00) | (v & 0xF0) as u16,
            0x53 if self.cgb => self.hdma_dst = (self.hdma_dst & 0x00FF) | (((v & 0x1F) as u16) << 8),
            0x54 if self.cgb => self.hdma_dst = (self.hdma_dst & 0xFF00) | (v & 0xF0) as u16,
            0x55 if self.cgb => {
                if self.hdma_active && v & 0x80 == 0 {
                    self.hdma_active = false; // cancel an HBlank transfer
                    self.hdma_left |= 0x80;
                } else if v & 0x80 != 0 {
                    self.hdma_active = true;
                    self.hdma_left = v & 0x7F;
                } else {
                    for _ in 0..=(v & 0x7F) {
                        self.hdma_block();
                    }
                    self.hdma_left = 0xFF;
                }
            }
            0x68 if self.cgb => self.bcps = v,
            0x69 if self.cgb => {
                self.bg_pal[(self.bcps & 0x3F) as usize] = v;
                if self.bcps & 0x80 != 0 { self.bcps = (self.bcps & 0x80) | ((self.bcps + 1) & 0x3F); }
            }
            0x6A if self.cgb => self.ocps = v,
            0x6B if self.cgb => {
                self.obj_pal[(self.ocps & 0x3F) as usize] = v;
                if self.ocps & 0x80 != 0 { self.ocps = (self.ocps & 0x80) | ((self.ocps + 1) & 0x3F); }
            }
            0x70 if self.cgb => self.wram_bank = ((v & 7) as usize).max(1),
            _ => self.io[r] = v,
        }
    }

    fn hdma_block(&mut self) {
        for i in 0..16u16 {
            let byte = self.read(self.hdma_src.wrapping_add(i));
            let dst = 0x8000 | ((self.hdma_dst.wrapping_add(i)) & 0x1FFF);
            self.vram[self.vram_bank * 0x2000 + (dst as usize - 0x8000)] = byte;
        }
        self.hdma_src = self.hdma_src.wrapping_add(16);
        self.hdma_dst = self.hdma_dst.wrapping_add(16) & 0x1FF0;
    }

    // =========================================================================== timing
    fn tick(&mut self, cpu_cycles: u32) {
        // the serial transfer we clock runs out: nothing answered, 0xFF came in
        if self.serial_left > 0 {
            self.serial_left = self.serial_left.saturating_sub(cpu_cycles);
            if self.serial_left == 0 { self.sb = 0xFF; self.sc &= 0x7F; self.iflag |= 8; }
        }
        // timer runs at CPU speed
        let tac = self.io[7];
        for _ in 0..cpu_cycles {
            let old = self.div;
            self.div = self.div.wrapping_add(1);
            if tac & 4 != 0 {
                let bit = [9, 3, 5, 7][(tac & 3) as usize];
                if (old >> bit) & 1 == 1 && (self.div >> bit) & 1 == 0 {
                    let (t, over) = self.io[5].overflowing_add(1);
                    if over {
                        self.io[5] = self.io[6];
                        self.iflag |= 4;
                    } else {
                        self.io[5] = t;
                    }
                }
            }
        }
        // PPU and sound run at the base clock
        let dots = if self.double_speed { cpu_cycles / 2 } else { cpu_cycles };
        self.ppu_step(dots);
        self.apu.step(dots);
    }

    // =========================================================================== PPU
    fn ppu_step(&mut self, dots: u32) {
        if self.io[0x40] & 0x80 == 0 {
            return;
        }
        self.dot += dots;
        loop {
            match self.mode {
                2 => {
                    if self.dot < 80 { break; }
                    self.mode = 3;
                }
                3 => {
                    if self.dot < 252 { break; }
                    self.mode = 0;
                    self.render_line();
                    if self.hdma_active {
                        self.hdma_block();
                        if self.hdma_left == 0 {
                            self.hdma_active = false;
                            self.hdma_left = 0xFF;
                        } else {
                            self.hdma_left -= 1;
                        }
                    }
                }
                0 => {
                    if self.dot < 456 { break; }
                    self.dot -= 456;
                    self.ly += 1;
                    if self.ly == 144 {
                        self.mode = 1;
                        self.iflag |= 1;
                        self.frame_done = true;
                    } else {
                        self.mode = 2;
                    }
                }
                _ => {
                    if self.dot < 456 { break; }
                    self.dot -= 456;
                    self.ly += 1;
                    if self.ly > 153 {
                        self.ly = 0;
                        self.win_line = 0;
                        self.mode = 2;
                    }
                }
            }
            self.update_stat();
        }
        self.update_stat();
    }

    fn update_stat(&mut self) {
        let s = self.io[0x41];
        let line = (s & 0x40 != 0 && self.ly == self.io[0x45])
            || (s & 0x08 != 0 && self.mode == 0)
            || (s & 0x10 != 0 && self.mode == 1)
            || (s & 0x20 != 0 && self.mode == 2);
        if line && !self.stat_line {
            self.iflag |= 2;
        }
        self.stat_line = line;
    }

    fn cgb_color(pal: &[u8; 64], palette: usize, color: usize) -> [u8; 3] {
        let i = palette * 8 + color * 2;
        let c = pal[i] as u16 | ((pal[i + 1] as u16) << 8);
        let r = (c & 31) as u32;
        let g = ((c >> 5) & 31) as u32;
        let b = ((c >> 10) & 31) as u32;
        // gentle colour correction so CGB games don't look neon on a modern screen
        let rr = (r * 26 + g * 4 + b * 2).min(960) * 255 / 960;
        let gg = (g * 24 + b * 8).min(960) * 255 / 960;
        let bb = (r * 6 + g * 4 + b * 22).min(960) * 255 / 960;
        [rr as u8, gg as u8, bb as u8]
    }

    fn render_line(&mut self) {
        let ly = self.ly as usize;
        if ly >= H {
            return;
        }
        let lcdc = self.io[0x40];
        let mut bg_color = [0u8; W]; // colour index 0..3 (for sprite priority)
        let mut bg_prio = [false; W]; // CGB "BG over OBJ" attribute
        let mut line = [[0u8; 3]; W];

        let bg_on = lcdc & 1 != 0 || self.cgb;
        if bg_on {
            let scy = self.io[0x42] as usize;
            let scx = self.io[0x43] as usize;
            let wy = self.io[0x4A] as usize;
            let wx = self.io[0x4B] as usize;
            let win_on = lcdc & 0x20 != 0 && ly >= wy && wx <= 166 && (lcdc & 1 != 0 || self.cgb);
            let mut used_window = false;
            for x in 0..W {
                let (map, px, py) = if win_on && x + 7 >= wx {
                    used_window = true;
                    let map = if lcdc & 0x40 != 0 { 0x1C00 } else { 0x1800 };
                    (map, x + 7 - wx, self.win_line as usize)
                } else {
                    let map = if lcdc & 0x08 != 0 { 0x1C00 } else { 0x1800 };
                    (map, (x + scx) & 255, (ly + scy) & 255)
                };
                let map_addr = map + (py / 8) * 32 + px / 8;
                let tile = self.vram[map_addr];
                let attr = if self.cgb { self.vram[0x2000 + map_addr] } else { 0 };
                let mut ty = py & 7;
                let mut tx = px & 7;
                if attr & 0x40 != 0 { ty = 7 - ty; }
                if attr & 0x20 != 0 { tx = 7 - tx; }
                let base = if lcdc & 0x10 != 0 {
                    tile as usize * 16
                } else {
                    (0x1000i32 + (tile as i8 as i32) * 16) as usize
                };
                let bank = if attr & 0x08 != 0 { 0x2000 } else { 0 };
                let lo = self.vram[bank + base + ty * 2];
                let hi = self.vram[bank + base + ty * 2 + 1];
                let bit = 7 - tx;
                let ci = (((hi >> bit) & 1) << 1 | ((lo >> bit) & 1)) as usize;
                bg_color[x] = ci as u8;
                bg_prio[x] = attr & 0x80 != 0;
                line[x] = if self.cgb {
                    Self::cgb_color(&self.bg_pal, (attr & 7) as usize, ci)
                } else {
                    DMG_SHADES[((self.io[0x47] >> (ci * 2)) & 3) as usize]
                };
            }
            if used_window {
                self.win_line += 1;
            }
        } else {
            for px in line.iter_mut() {
                *px = DMG_SHADES[0];
            }
        }

        // sprites
        if lcdc & 0x02 != 0 {
            let tall = lcdc & 0x04 != 0;
            let height = if tall { 16 } else { 8 };
            let mut list: Vec<usize> = Vec::with_capacity(10);
            for i in 0..40 {
                let y = self.oam[i * 4] as i32 - 16;
                if (ly as i32) >= y && (ly as i32) < y + height {
                    list.push(i);
                    if list.len() == 10 { break; }
                }
            }
            if !self.cgb {
                // DMG: lower X wins, then lower OAM index
                list.sort_by_key(|&i| (self.oam[i * 4 + 1], i));
            }
            let mut taken = [false; W];
            for &i in &list {
                let y = self.oam[i * 4] as i32 - 16;
                let x = self.oam[i * 4 + 1] as i32 - 8;
                let mut tile = self.oam[i * 4 + 2] as usize;
                let attr = self.oam[i * 4 + 3];
                if tall { tile &= 0xFE; }
                let mut row = ly as i32 - y;
                if attr & 0x40 != 0 { row = height - 1 - row; }
                let bank = if self.cgb && attr & 0x08 != 0 { 0x2000 } else { 0 };
                let addr = bank + tile * 16 + row as usize * 2;
                let lo = self.vram[addr];
                let hi = self.vram[addr + 1];
                for px in 0..8 {
                    let sx = x + px;
                    if !(0..W as i32).contains(&sx) { continue; }
                    let sx = sx as usize;
                    if taken[sx] { continue; }
                    let bit = if attr & 0x20 != 0 { px } else { 7 - px };
                    let ci = (((hi >> bit) & 1) << 1 | ((lo >> bit) & 1)) as usize;
                    if ci == 0 { continue; }
                    taken[sx] = true;
                    let hidden = if self.cgb {
                        lcdc & 1 != 0 && bg_color[sx] != 0 && (bg_prio[sx] || attr & 0x80 != 0)
                    } else {
                        attr & 0x80 != 0 && bg_color[sx] != 0
                    };
                    if hidden { continue; }
                    line[sx] = if self.cgb {
                        Self::cgb_color(&self.obj_pal, (attr & 7) as usize, ci)
                    } else {
                        let pal = if attr & 0x10 != 0 { self.io[0x49] } else { self.io[0x48] };
                        DMG_SHADES[((pal >> (ci * 2)) & 3) as usize]
                    };
                }
            }
        }

        let row = &mut self.fb[ly * W * 4..(ly + 1) * W * 4];
        for (x, c) in line.iter().enumerate() {
            row[x * 4] = c[0];
            row[x * 4 + 1] = c[1];
            row[x * 4 + 2] = c[2];
            row[x * 4 + 3] = 255;
        }
    }

    // =========================================================================== CPU helpers
    fn fetch(&mut self) -> u8 {
        let v = self.read(self.pc);
        if self.halt_bug {
            self.halt_bug = false;
        } else {
            self.pc = self.pc.wrapping_add(1);
        }
        v
    }
    fn fetch16(&mut self) -> u16 {
        let lo = self.fetch() as u16;
        let hi = self.fetch() as u16;
        lo | (hi << 8)
    }
    fn push(&mut self, v: u16) {
        self.sp = self.sp.wrapping_sub(1);
        self.write(self.sp, (v >> 8) as u8);
        self.sp = self.sp.wrapping_sub(1);
        self.write(self.sp, v as u8);
    }
    fn pop(&mut self) -> u16 {
        let lo = self.read(self.sp) as u16;
        self.sp = self.sp.wrapping_add(1);
        let hi = self.read(self.sp) as u16;
        self.sp = self.sp.wrapping_add(1);
        lo | (hi << 8)
    }
    fn bc(&self) -> u16 { (self.b as u16) << 8 | self.c as u16 }
    fn de(&self) -> u16 { (self.d as u16) << 8 | self.e as u16 }
    fn hl(&self) -> u16 { (self.h as u16) << 8 | self.l as u16 }
    fn af(&self) -> u16 { (self.a as u16) << 8 | self.f as u16 }
    fn set_bc(&mut self, v: u16) { self.b = (v >> 8) as u8; self.c = v as u8; }
    fn set_de(&mut self, v: u16) { self.d = (v >> 8) as u8; self.e = v as u8; }
    fn set_hl(&mut self, v: u16) { self.h = (v >> 8) as u8; self.l = v as u8; }
    fn set_af(&mut self, v: u16) { self.a = (v >> 8) as u8; self.f = v as u8 & 0xF0; }

    fn reg(&self, i: u8) -> u8 {
        match i {
            0 => self.b, 1 => self.c, 2 => self.d, 3 => self.e,
            4 => self.h, 5 => self.l, 6 => self.read(self.hl()), _ => self.a,
        }
    }
    fn set_reg(&mut self, i: u8, v: u8) {
        match i {
            0 => self.b = v, 1 => self.c = v, 2 => self.d = v, 3 => self.e = v,
            4 => self.h = v, 5 => self.l = v, 6 => { let hl = self.hl(); self.write(hl, v) }, _ => self.a = v,
        }
    }
    fn flag(&self, f: u8) -> bool { self.f & f != 0 }
    fn set_flags(&mut self, z: bool, n: bool, h: bool, c: bool) {
        self.f = (if z { FZ } else { 0 }) | (if n { FN } else { 0 }) | (if h { FH } else { 0 }) | (if c { FC } else { 0 });
    }
    fn cond(&self, i: u8) -> bool {
        match i & 3 { 0 => !self.flag(FZ), 1 => self.flag(FZ), 2 => !self.flag(FC), _ => self.flag(FC) }
    }

    fn alu(&mut self, op: u8, v: u8) {
        let a = self.a;
        match op {
            0 => { let r = a as u16 + v as u16; self.set_flags(r & 0xFF == 0, false, (a & 0xF) + (v & 0xF) > 0xF, r > 0xFF); self.a = r as u8; }
            1 => { let c = self.flag(FC) as u16; let r = a as u16 + v as u16 + c; self.set_flags(r & 0xFF == 0, false, (a & 0xF) as u16 + (v & 0xF) as u16 + c > 0xF, r > 0xFF); self.a = r as u8; }
            2 => { let r = a.wrapping_sub(v); self.set_flags(r == 0, true, (a & 0xF) < (v & 0xF), a < v); self.a = r; }
            3 => { let c = self.flag(FC) as i16; let r = a as i16 - v as i16 - c; self.set_flags(r as u8 == 0, true, (a & 0xF) as i16 - (v & 0xF) as i16 - c < 0, r < 0); self.a = r as u8; }
            4 => { self.a &= v; self.set_flags(self.a == 0, false, true, false); }
            5 => { self.a ^= v; self.set_flags(self.a == 0, false, false, false); }
            6 => { self.a |= v; self.set_flags(self.a == 0, false, false, false); }
            _ => { let r = a.wrapping_sub(v); self.set_flags(r == 0, true, (a & 0xF) < (v & 0xF), a < v); }
        }
    }

    fn add_hl(&mut self, v: u16) {
        let hl = self.hl();
        let r = hl as u32 + v as u32;
        let z = self.flag(FZ);
        self.set_flags(z, false, (hl & 0xFFF) + (v & 0xFFF) > 0xFFF, r > 0xFFFF);
        self.set_hl(r as u16);
    }

    fn sp_plus_e(&mut self) -> u16 {
        let e = self.fetch() as i8 as i16 as u16;
        let sp = self.sp;
        self.set_flags(false, false, (sp & 0xF) + (e & 0xF) > 0xF, (sp & 0xFF) + (e & 0xFF) > 0xFF);
        sp.wrapping_add(e)
    }

    // =========================================================================== CPU step
    /// Runs one instruction (or interrupt / halt), returns CPU clock cycles.
    fn step(&mut self) -> u32 {
        let pending = self.ie & self.iflag & 0x1F;
        if self.halted {
            if pending == 0 { return 4; }
            self.halted = false;
        }
        if self.ime && pending != 0 {
            let bit = pending.trailing_zeros() as u8;
            self.iflag &= !(1 << bit);
            self.ime = false;
            let pc = self.pc;
            self.push(pc);
            self.pc = 0x40 + bit as u16 * 8;
            return 20;
        }
        let enable_ime = self.ime_pending;
        self.ime_pending = false;
        let op = self.fetch();
        let cycles = self.exec(op);
        if enable_ime { self.ime = true; }
        cycles
    }

    fn exec(&mut self, op: u8) -> u32 {
        match op {
            0x00 => 4,
            0x01 => { let v = self.fetch16(); self.set_bc(v); 12 }
            0x11 => { let v = self.fetch16(); self.set_de(v); 12 }
            0x21 => { let v = self.fetch16(); self.set_hl(v); 12 }
            0x31 => { self.sp = self.fetch16(); 12 }
            0x02 => { self.write(self.bc(), self.a); 8 }
            0x12 => { self.write(self.de(), self.a); 8 }
            0x22 => { let hl = self.hl(); self.write(hl, self.a); self.set_hl(hl.wrapping_add(1)); 8 }
            0x32 => { let hl = self.hl(); self.write(hl, self.a); self.set_hl(hl.wrapping_sub(1)); 8 }
            0x0A => { self.a = self.read(self.bc()); 8 }
            0x1A => { self.a = self.read(self.de()); 8 }
            0x2A => { let hl = self.hl(); self.a = self.read(hl); self.set_hl(hl.wrapping_add(1)); 8 }
            0x3A => { let hl = self.hl(); self.a = self.read(hl); self.set_hl(hl.wrapping_sub(1)); 8 }
            0x03 => { let v = self.bc().wrapping_add(1); self.set_bc(v); 8 }
            0x13 => { let v = self.de().wrapping_add(1); self.set_de(v); 8 }
            0x23 => { let v = self.hl().wrapping_add(1); self.set_hl(v); 8 }
            0x33 => { self.sp = self.sp.wrapping_add(1); 8 }
            0x0B => { let v = self.bc().wrapping_sub(1); self.set_bc(v); 8 }
            0x1B => { let v = self.de().wrapping_sub(1); self.set_de(v); 8 }
            0x2B => { let v = self.hl().wrapping_sub(1); self.set_hl(v); 8 }
            0x3B => { self.sp = self.sp.wrapping_sub(1); 8 }
            0x09 => { self.add_hl(self.bc()); 8 }
            0x19 => { self.add_hl(self.de()); 8 }
            0x29 => { self.add_hl(self.hl()); 8 }
            0x39 => { self.add_hl(self.sp); 8 }
            // INC r / DEC r / LD r,n
            0x04 | 0x0C | 0x14 | 0x1C | 0x24 | 0x2C | 0x34 | 0x3C => {
                let r = (op >> 3) & 7;
                let v = self.reg(r);
                let n = v.wrapping_add(1);
                self.set_reg(r, n);
                let c = self.flag(FC);
                self.set_flags(n == 0, false, v & 0xF == 0xF, c);
                if r == 6 { 12 } else { 4 }
            }
            0x05 | 0x0D | 0x15 | 0x1D | 0x25 | 0x2D | 0x35 | 0x3D => {
                let r = (op >> 3) & 7;
                let v = self.reg(r);
                let n = v.wrapping_sub(1);
                self.set_reg(r, n);
                let c = self.flag(FC);
                self.set_flags(n == 0, true, v & 0xF == 0, c);
                if r == 6 { 12 } else { 4 }
            }
            0x06 | 0x0E | 0x16 | 0x1E | 0x26 | 0x2E | 0x36 | 0x3E => {
                let r = (op >> 3) & 7;
                let v = self.fetch();
                self.set_reg(r, v);
                if r == 6 { 12 } else { 8 }
            }
            0x07 => { let c = self.a >> 7; self.a = self.a.rotate_left(1); self.set_flags(false, false, false, c == 1); 4 }
            0x0F => { let c = self.a & 1; self.a = self.a.rotate_right(1); self.set_flags(false, false, false, c == 1); 4 }
            0x17 => { let c = self.a >> 7; self.a = (self.a << 1) | self.flag(FC) as u8; self.set_flags(false, false, false, c == 1); 4 }
            0x1F => { let c = self.a & 1; self.a = (self.a >> 1) | ((self.flag(FC) as u8) << 7); self.set_flags(false, false, false, c == 1); 4 }
            0x08 => { let addr = self.fetch16(); self.write(addr, self.sp as u8); self.write(addr.wrapping_add(1), (self.sp >> 8) as u8); 20 }
            0x10 => {
                self.fetch();
                if self.cgb && self.key1 & 1 != 0 {
                    self.double_speed = !self.double_speed;
                    self.key1 = 0;
                }
                4
            }
            0x18 => { let e = self.fetch() as i8; self.pc = self.pc.wrapping_add(e as u16); 12 }
            0x20 | 0x28 | 0x30 | 0x38 => {
                let e = self.fetch() as i8;
                if self.cond((op >> 3) & 3) { self.pc = self.pc.wrapping_add(e as u16); 12 } else { 8 }
            }
            0x27 => {
                let mut a = self.a as i16;
                let (n, h, c) = (self.flag(FN), self.flag(FH), self.flag(FC));
                let mut carry = c;
                if !n {
                    if c || a > 0x99 { a += 0x60; carry = true; }
                    if h || (a & 0x0F) > 0x09 { a += 0x06; }
                } else {
                    if c { a -= 0x60; }
                    if h { a -= 0x06; }
                }
                self.a = a as u8;
                self.set_flags(self.a == 0, n, false, carry);
                4
            }
            0x2F => { self.a = !self.a; self.f |= FN | FH; 4 }
            0x37 => { self.f = (self.f & FZ) | FC; 4 }
            0x3F => { let c = self.flag(FC); self.f = (self.f & FZ) | if c { 0 } else { FC }; 4 }
            0x76 => {
                if !self.ime && self.ie & self.iflag & 0x1F != 0 {
                    self.halt_bug = true;
                } else {
                    self.halted = true;
                }
                4
            }
            0x40..=0x7F => {
                let v = self.reg(op & 7);
                self.set_reg((op >> 3) & 7, v);
                if op & 7 == 6 || (op >> 3) & 7 == 6 { 8 } else { 4 }
            }
            0x80..=0xBF => {
                let v = self.reg(op & 7);
                self.alu((op >> 3) & 7, v);
                if op & 7 == 6 { 8 } else { 4 }
            }
            0xC6 | 0xCE | 0xD6 | 0xDE | 0xE6 | 0xEE | 0xF6 | 0xFE => {
                let v = self.fetch();
                self.alu((op >> 3) & 7, v);
                8
            }
            0xC0 | 0xC8 | 0xD0 | 0xD8 => {
                if self.cond((op >> 3) & 3) { self.pc = self.pop(); 20 } else { 8 }
            }
            0xC9 => { self.pc = self.pop(); 16 }
            0xD9 => { self.pc = self.pop(); self.ime = true; 16 }
            0xC2 | 0xCA | 0xD2 | 0xDA => {
                let addr = self.fetch16();
                if self.cond((op >> 3) & 3) { self.pc = addr; 16 } else { 12 }
            }
            0xC3 => { self.pc = self.fetch16(); 16 }
            0xE9 => { self.pc = self.hl(); 4 }
            0xC4 | 0xCC | 0xD4 | 0xDC => {
                let addr = self.fetch16();
                if self.cond((op >> 3) & 3) { let pc = self.pc; self.push(pc); self.pc = addr; 24 } else { 12 }
            }
            0xCD => { let addr = self.fetch16(); let pc = self.pc; self.push(pc); self.pc = addr; 24 }
            0xC7 | 0xCF | 0xD7 | 0xDF | 0xE7 | 0xEF | 0xF7 | 0xFF => {
                let pc = self.pc;
                self.push(pc);
                self.pc = (op & 0x38) as u16;
                16
            }
            0xC1 => { let v = self.pop(); self.set_bc(v); 12 }
            0xD1 => { let v = self.pop(); self.set_de(v); 12 }
            0xE1 => { let v = self.pop(); self.set_hl(v); 12 }
            0xF1 => { let v = self.pop(); self.set_af(v); 12 }
            0xC5 => { self.push(self.bc()); 16 }
            0xD5 => { self.push(self.de()); 16 }
            0xE5 => { self.push(self.hl()); 16 }
            0xF5 => { self.push(self.af()); 16 }
            0xE0 => { let n = self.fetch() as u16; self.write(0xFF00 | n, self.a); 12 }
            0xF0 => { let n = self.fetch() as u16; self.a = self.read(0xFF00 | n); 12 }
            0xE2 => { self.write(0xFF00 | self.c as u16, self.a); 8 }
            0xF2 => { self.a = self.read(0xFF00 | self.c as u16); 8 }
            0xEA => { let addr = self.fetch16(); self.write(addr, self.a); 16 }
            0xFA => { let addr = self.fetch16(); self.a = self.read(addr); 16 }
            0xE8 => { self.sp = self.sp_plus_e(); 16 }
            0xF8 => { let v = self.sp_plus_e(); self.set_hl(v); 12 }
            0xF9 => { self.sp = self.hl(); 8 }
            0xF3 => { self.ime = false; self.ime_pending = false; 4 }
            0xFB => { self.ime_pending = true; 4 }
            0xCB => self.exec_cb(),
            _ => 4, // the 11 undefined opcodes lock up real hardware; treat them as NOP
        }
    }

    fn exec_cb(&mut self) -> u32 {
        let op = self.fetch();
        let r = op & 7;
        let v = self.reg(r);
        let x = op >> 6;
        let y = (op >> 3) & 7;
        match x {
            0 => {
                let c_in = self.flag(FC) as u8;
                let (res, c) = match y {
                    0 => (v.rotate_left(1), v >> 7),
                    1 => (v.rotate_right(1), v & 1),
                    2 => ((v << 1) | c_in, v >> 7),
                    3 => ((v >> 1) | (c_in << 7), v & 1),
                    4 => (v << 1, v >> 7),
                    5 => ((v >> 1) | (v & 0x80), v & 1),
                    6 => (v.rotate_left(4), 0),
                    _ => (v >> 1, v & 1),
                };
                self.set_reg(r, res);
                self.set_flags(res == 0, false, false, c == 1);
            }
            1 => {
                let c = self.flag(FC);
                self.set_flags(v & (1 << y) == 0, false, true, c);
                return if r == 6 { 12 } else { 8 };
            }
            2 => self.set_reg(r, v & !(1 << y)),
            _ => self.set_reg(r, v | (1 << y)),
        }
        if r == 6 { 16 } else { 8 }
    }
}

// everything but the ROM
crate::snap_struct!(Gb {
    a, f, b, c, d, e, h, l, sp, pc, ime, ime_pending, halted, halt_bug,
    ram, mbc, battery, rom_bank, ram_bank, ram_on, mbc1_mode, mbc1_hi,
    vram, wram, oam, hram, io, ie, iflag,
    cgb, vram_bank, wram_bank, double_speed, key1, bg_pal, obj_pal, bcps, ocps,
    hdma_src, hdma_dst, hdma_left, hdma_active, div, sb, sc, serial_left,
    dot, ly, mode, win_line, stat_line, frame_done, fb, buttons, apu,
});
const STATE_VERSION: u16 = 2;

impl Core for Gb {
    // RetroAchievements layout: the CPU's addresses, with $D000 always WRAM bank 1 and the colour
    // model's banks 2-7 at $10000-$15FFF; cartridge RAM and VRAM as bank 0.
    fn peek(&self, addr: u32) -> Option<u8> {
        let a = addr as usize;
        Some(match addr {
            0x0000..=0x7FFF => self.read(addr as u16),
            0x8000..=0x9FFF => self.vram[a - 0x8000],
            0xA000..=0xBFFF => if self.ram.is_empty() { 0xFF } else { self.ram[(a - 0xA000) % self.ram.len()] },
            0xC000..=0xDFFF => self.wram[a - 0xC000],
            0xE000..=0xFDFF => self.wram[a - 0xE000],
            0xFE00..=0xFE9F => self.oam[a - 0xFE00],
            0xFEA0..=0xFEFF => 0xFF,
            0xFF00..=0xFF7F => self.read_io(a - 0xFF00),
            0xFF80..=0xFFFE => self.hram[a - 0xFF80],
            0xFFFF => self.ie,
            0x10000..=0x15FFF if self.cgb => self.wram[0x2000 + (a - 0x10000)],
            _ => return None,
        })
    }
    fn ra_console(&self) -> u32 { if self.cgb { 6 } else { 4 } }
    fn poke(&mut self, addr: u32, val: u8) {
        let a = addr as usize;
        match addr {
            0x8000..=0x9FFF => self.vram[a - 0x8000] = val,
            0xA000..=0xBFFF => if !self.ram.is_empty() { let n = self.ram.len(); self.ram[(a - 0xA000) % n] = val; },
            0xC000..=0xDFFF => self.wram[a - 0xC000] = val,
            0xE000..=0xFDFF => self.wram[a - 0xE000] = val,
            0xFF80..=0xFFFE => self.hram[a - 0xFF80] = val,
            0x10000..=0x15FFF if self.cgb => self.wram[0x2000 + (a - 0x10000)] = val,
            _ => {}
        }
    }
    fn rom_mut(&mut self) -> &mut [u8] { &mut self.rom }
    fn save_state(&self) -> Vec<u8> { crate::state::save_all("GB", STATE_VERSION, self) }
    fn load_state(&mut self, data: &[u8]) -> bool {
        let keep = self.save_state();
        if crate::state::load_all("GB", STATE_VERSION, self, data).is_ok() { return true; }
        let _ = crate::state::load_all("GB", STATE_VERSION, self, &keep);
        false
    }
    fn run_frame(&mut self) {
        self.frame_done = false;
        let budget = CYCLES_PER_FRAME * if self.double_speed { 2 } else { 1 } + 1000;
        let mut spent = 0;
        while !self.frame_done && spent < budget {
            let c = self.step();
            self.tick(c);
            spent += c;
        }
    }
    fn run_slice(&mut self) -> bool {
        if self.frame_done { self.frame_done = false; }
        let budget = 456 * if self.double_speed { 2 } else { 1 };
        let mut spent = 0;
        while !self.frame_done && spent < budget {
            let c = self.step();
            self.tick(c);
            spent += c;
        }
        self.frame_done
    }
    fn link_master(&self) -> Option<u8> { if self.serial_left > 0 { Some(self.sb) } else { None } }
    fn link_slave(&self) -> Option<u8> { if self.sc & 0x81 == 0x80 { Some(self.sb) } else { None } }
    fn link_complete(&mut self, received: u8) {
        self.sb = received; self.sc &= 0x7F; self.serial_left = 0; self.iflag |= 8;
    }
    fn framebuffer(&self) -> &[u8] { &self.fb }
    fn width(&self) -> usize { W }
    fn height(&self) -> usize { H }
    fn set_buttons(&mut self, b: u32) {
        let newly = b & !self.buttons;
        self.buttons = b;
        if newly & 0xFF != 0 {
            self.iflag |= 0x10; // joypad interrupt
        }
    }
    fn take_audio(&mut self, out: &mut Vec<f32>) { self.apu.take(out); }
    fn save_ram(&self) -> &[u8] { if self.battery { &self.ram } else { &[] } }
    fn load_save_ram(&mut self, data: &[u8]) {
        let n = data.len().min(self.ram.len());
        self.ram[..n].copy_from_slice(&data[..n]);
    }
    fn fps(&self) -> f64 { 4_194_304.0 / CYCLES_PER_FRAME as f64 }
}
