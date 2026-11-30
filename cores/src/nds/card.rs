//! DS Game Card: ROM reads (KEY2 "B7" data commands, chip ID) and the SPI save chip
//! (EEPROM 512 B, EEPROM 8/64 KB or Flash), whose type is detected from how the game uses it.

pub struct Card {
    pub rom: Vec<u8>,
    pub chip_id: u32,
    pub romctrl: u32,
    pub auxspicnt: u16,
    pub spi_out: u8,
    buf: Vec<u32>,
    pos: usize,
    pub cmd: [u8; 8],
    pub save: Save,
    pub spi_log: Vec<String>,
    /// Pokémon carts with an infrared port (HeartGold / SoulSilver, Black / White and 2): every
    /// save chip command is prefixed with 0x00, and 0x08 asks the IR chip for its ID (0xAA).
    ir: bool,
    ir_cmd: Option<u8>,
}

/// Game codes (first 3 letters) of the carts with the infrared port.
const IR_GAMES: [&str; 6] = ["IPK", "IPG", "IRB", "IRA", "IRE", "IRD"];
/// Other games known to need a 512 KB flash chip (Pokémon Diamond / Pearl / Platinum, Ranger 2-3, ...).
const FLASH_512K: [&str; 6] = ["ADA", "APA", "CPU", "YP2", "B3R", "UZP"];

impl Card {
    pub fn new(rom: Vec<u8>) -> Card {
        let mb = (rom.len().max(1) as u32 + 0xFFFFF) >> 20;
        let mb = mb.next_power_of_two().max(1);
        let chip_id = 0xC2 | ((mb - 1) & 0xFF) << 8;
        let mut c = Card { rom, chip_id, romctrl: 0, auxspicnt: 0, spi_out: 0, buf: Vec::new(), pos: 0, cmd: [0; 8], save: Save::new(), spi_log: Vec::new(), ir: false, ir_cmd: None };
        let code = c.rom.get(0x0C..0x0F).map(|s| String::from_utf8_lossy(s).into_owned()).unwrap_or_default();
        c.ir = IR_GAMES.contains(&code.as_str());
        if c.ir || FLASH_512K.contains(&code.as_str()) {
            c.save.fixed = Some(0x80000);
            c.save.become_flash();
        }
        c
    }

    fn rom_word(&self, a: u32) -> u32 {
        let a = a as usize;
        if a + 4 <= self.rom.len() {
            u32::from_le_bytes([self.rom[a], self.rom[a + 1], self.rom[a + 2], self.rom[a + 3]])
        } else {
            0xFFFF_FFFF
        }
    }

    pub fn start(&mut self) {
        let bs = (self.romctrl >> 24) & 7;
        let len = match bs { 0 => 0, 7 => 4, n => 0x100 << n };
        let words = len / 4;
        self.buf.clear();
        self.pos = 0;
        let c = self.cmd;
        match c[0] {
            0xB7 => {
                let mut addr = u32::from_be_bytes([c[1], c[2], c[3], c[4]]);
                if self.rom.len() > 0 { addr %= self.rom.len().next_power_of_two() as u32; }
                if addr < 0x8000 { addr = 0x8000 + (addr & 0x1FF); }
                for i in 0..words {
                    let a = (addr & !0xFFF) | ((addr + i * 4) & 0xFFF);
                    self.buf.push(self.rom_word(a));
                }
            }
            0xB8 | 0x90 => self.buf.extend(std::iter::repeat(self.chip_id).take(words as usize)),
            0x00 => {
                for i in 0..words { self.buf.push(self.rom_word((i * 4) & 0xFFF)); }
            }
            _ => self.buf.extend(std::iter::repeat(0xFFFF_FFFF).take(words as usize)),
        }
        if !self.buf.is_empty() { self.romctrl |= 0x0080_0000; }
    }
    pub fn ready(&self) -> bool { self.pos < self.buf.len() }
    pub fn words_left(&self) -> usize { self.buf.len() - self.pos }
    pub fn read_word(&mut self) -> u32 {
        if self.pos < self.buf.len() {
            let v = self.buf[self.pos];
            self.pos += 1;
            v
        } else {
            0xFFFF_FFFF
        }
    }

    /// AUXSPIDATA write: one byte to the save chip.
    pub fn spi_write(&mut self, b: u8) {
        let hold = self.auxspicnt & 0x40 != 0;
        self.spi_out = if !self.ir {
            self.save.transfer(b)
        } else {
            match self.ir_cmd {
                None => { self.ir_cmd = Some(b); 0xFF }
                Some(0x00) => self.save.transfer(b), // passthrough to the flash chip
                Some(0x08) => 0xAA,                   // IR chip ID
                Some(_) => 0x00,                      // IR send / receive: nothing out there
            }
        };
        if self.spi_log.len() < 400 { self.spi_log.push(format!("{:02X}>{:02X}{}", b, self.spi_out, if hold { "" } else { " |" })); }
        if !hold {
            self.save.release();
            self.ir_cmd = None;
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { Unknown, Eeprom512, Eeprom, Flash }

pub struct Save {
    pub kind: Kind,
    pub data: Vec<u8>,
    tx: Vec<u8>,
    cmd: u8,
    addr: u32,
    wel: bool,
    /// chip size known from the game code (always flash)
    pub fixed: Option<usize>,
}

impl Save {
    fn new() -> Save {
        Save { kind: Kind::Unknown, data: vec![0xFF; 0x10000], tx: Vec::new(), cmd: 0, addr: 0, wel: false, fixed: None }
    }
    pub fn load(&mut self, d: &[u8]) {
        if let Some(size) = self.fixed {
            // known flash chip: a short or never-written file is padded to the real size
            self.kind = Kind::Flash;
            self.data = d.to_vec();
            self.data.resize(size.max(d.len()), 0xFF);
            return;
        }
        // a never-written save (all 0xFF) says nothing about the chip: keep detecting it from the game
        if d.iter().all(|&b| b == 0xFF) {
            self.kind = Kind::Unknown;
            self.data = vec![0xFF; d.len().max(0x10000)];
            return;
        }
        self.kind = match d.len() {
            0 => return,
            1..=512 => Kind::Eeprom512,
            513..=0x10000 => Kind::Eeprom,
            _ => Kind::Flash,
        };
        self.data = d.to_vec();
        if self.kind == Kind::Eeprom && self.data.len() < 0x2000 { self.data.resize(0x2000, 0xFF); }
    }
    fn addr_bytes(&self) -> usize {
        match self.kind { Kind::Eeprom512 => 1, Kind::Flash => 3, _ => 2 }
    }
    fn put(&mut self, a: u32, v: u8) {
        let len = self.data.len().max(1);
        self.data[a as usize % len] = v;
    }
    fn get(&self, a: u32) -> u8 { self.data[a as usize % self.data.len().max(1)] }

    fn transfer(&mut self, b: u8) -> u8 {
        self.tx.push(b);
        let n = self.tx.len();
        if n == 1 {
            self.cmd = b;
            match b {
                0x06 => self.wel = true,
                0x04 => self.wel = false,
                0x9F | 0x0A | 0xD8 | 0xDB | 0x20 if self.kind == Kind::Unknown => self.become_flash(),
                // a 64 KB file can't tell 64 KB EEPROM from flash: flash-only commands settle it
                0x9F | 0x0A | 0xD8 | 0xDB if self.kind == Kind::Eeprom && self.data.len() == 0x10000 => self.become_flash(),
                _ => {}
            }
            return 0xFF;
        }
        let ab = self.addr_bytes();
        match self.cmd {
            0x05 => (self.wel as u8) << 1,
            0x9F => [0x20, 0x40, (self.data.len().max(0x40000).trailing_zeros()) as u8][(n - 2).min(2)],
            0x03 | 0x0B if !(self.kind == Kind::Eeprom512 && self.cmd == 0x0B && false) => {
                let fast = self.cmd == 0x0B && self.kind == Kind::Flash;
                let hi = if self.kind == Kind::Eeprom512 && self.cmd == 0x0B { 0x100 } else { 0 };
                if n <= 1 + ab {
                    self.addr = (self.addr << 8) | b as u32;
                    if n == 1 + ab { self.addr = (self.addr & ((1 << (8 * ab)) - 1)) | hi; }
                    0xFF
                } else if fast && n == 2 + ab {
                    0xFF
                } else {
                    let v = self.get(self.addr);
                    self.addr += 1;
                    v
                }
            }
            _ => 0xFF, // writes are applied when the chip is deselected
        }
    }

    pub fn become_flash(&mut self) {
        self.kind = Kind::Flash;
        // 512 KB unless the game is known: bigger is harmless, too small corrupts saves
        let size = self.fixed.unwrap_or(0x80000);
        if self.data.len() < size { self.data.resize(size, 0xFF); }
    }

    fn release(&mut self) {
        let tx = std::mem::take(&mut self.tx);
        if tx.is_empty() { return; }
        let cmd = tx[0];
        let is_write = matches!(cmd, 0x02) || (cmd == 0x0A && self.kind != Kind::Unknown);
        if self.kind == Kind::Unknown && cmd == 0x02 {
            // decide the chip from the page size of the first write
            let payload = tx.len() - 1;
            self.kind = if payload <= 1 + 16 {
                Kind::Eeprom512
            } else if payload <= 2 + 128 {
                Kind::Eeprom
            } else {
                Kind::Flash
            };
            if self.kind == Kind::Eeprom512 { self.data.truncate(512); }
            if self.kind == Kind::Flash { self.become_flash(); }
        }
        if is_write && tx.len() > 1 {
            let mut ab = self.addr_bytes();
            let mut hi = 0;
            if self.kind == Kind::Eeprom512 && cmd == 0x0A { hi = 0x100; }
            if self.kind == Kind::Eeprom512 && cmd == 0x0A || cmd == 0x02 || self.kind == Kind::Flash {
                ab = ab.min(tx.len() - 1);
                let mut a = tx[1..1 + ab].iter().fold(0u32, |a, &b| (a << 8) | b as u32) | hi;
                for &v in &tx[1 + ab..] {
                    self.put(a, v);
                    a += 1;
                }
            }
            self.wel = false;
        }
        if self.kind == Kind::Flash && tx.len() >= 4 && (cmd == 0xD8 || cmd == 0xDB) {
            let a = ((tx[1] as u32) << 16 | (tx[2] as u32) << 8 | tx[3] as u32) as usize;
            let (start, size) = if cmd == 0xD8 { (a & !0xFFFF, 0x10000) } else { (a & !0xFF, 0x100) };
            for i in start..(start + size).min(self.data.len()) { self.data[i] = 0xFF; }
        }
        self.addr = 0;
    }
}
