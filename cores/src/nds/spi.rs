//! ARM7 serial devices: power manager, firmware flash (generated, with user settings and
//! touch calibration), touch screen controller (also the microphone), and the RTC.

pub fn crc16(init: u16, data: &[u8]) -> u16 {
    let mut crc = init;
    for &b in data {
        crc ^= b as u16;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xA001 } else { crc >> 1 };
        }
    }
    crc
}

/// User settings block (0x70 bytes + counter + CRC) as stored in firmware and copied to RAM at boot.
pub fn user_settings() -> Vec<u8> {
    let mut u = vec![0u8; 0x74];
    u[0] = 5; // version
    u[2] = 4; // favourite colour
    u[3] = 1; u[4] = 1; // birthday
    for (i, ch) in "Player".encode_utf16().enumerate() {
        u[6 + i * 2..8 + i * 2].copy_from_slice(&ch.to_le_bytes());
    }
    u[0x1A] = 6;
    // touch calibration: ADC = screen pixel * 16
    let cal: [(usize, u16); 4] = [(0x58, 0x200), (0x5A, 0x200), (0x5E, 0xE00), (0x60, 0xA00)];
    for (o, v) in cal { u[o..o + 2].copy_from_slice(&v.to_le_bytes()); }
    u[0x5C] = 0x20; u[0x5D] = 0x20; u[0x62] = 0xE0; u[0x63] = 0xA0;
    u[0x64] = 0x01; // English
    u[0x65] = 0x00;
    u[0x6C..0x70].copy_from_slice(&[0xFF; 4]);
    u[0x70] = 1; // update counter
    let crc = crc16(0xFFFF, &u[0..0x70]);
    u[0x72..0x74].copy_from_slice(&crc.to_le_bytes());
    u
}

fn firmware() -> Vec<u8> {
    let mut f = vec![0xFFu8; 0x40000];
    f[0..0x200].fill(0);
    f[0x08..0x0C].copy_from_slice(b"MACP");
    f[0x1D] = 0xFF; // console type: DS
    f[0x20..0x22].copy_from_slice(&((0x3FE00u32 / 8) as u16).to_le_bytes());
    let u = user_settings();
    f[0x3FE00..0x3FE74].copy_from_slice(&u);
    let mut u2 = u.clone();
    u2[0x70] = 0;
    let crc = crc16(0xFFFF, &u2[0..0x70]);
    u2[0x72..0x74].copy_from_slice(&crc.to_le_bytes());
    f[0x3FF00..0x3FF74].copy_from_slice(&u2);
    f
}

crate::snap_struct!(Spi { cnt, out, touch, mic, active, pos, cmd, addr, fw, pm, tsc, tsc_step, mic_phase, fw_wel });
pub struct Spi {
    pub cnt: u16,
    pub out: u8,
    pub touch: (u16, u16, bool),
    pub mic: bool,
    active: bool,
    pos: usize,
    cmd: u8,
    addr: u32,
    fw: Vec<u8>,
    pm: [u8; 8],
    tsc: u16,
    tsc_step: u8,
    mic_phase: u32,
    fw_wel: bool,
}

impl Spi {
    pub fn new() -> Spi {
        Spi {
            cnt: 0, out: 0, touch: (0, 0, false), mic: false, active: false, pos: 0, cmd: 0, addr: 0,
            fw: firmware(), pm: [0x0D, 0, 0, 0, 0x01, 0, 0, 0], tsc: 0, tsc_step: 0, mic_phase: 0, fw_wel: false,
        }
    }

    pub fn transfer(&mut self, b: u8) {
        if self.cnt & 0x8000 == 0 { return; }
        let dev = (self.cnt >> 8) & 3;
        if !self.active {
            self.active = true;
            self.pos = 0;
        }
        self.out = match dev {
            0 => self.power(b),
            1 => self.flash(b),
            2 => self.touch_ctl(b),
            _ => 0,
        };
        self.pos += 1;
        if self.cnt & 0x800 == 0 {
            self.active = false;
            // a finished program / erase clears write-enable
            if dev == 1 && matches!(self.cmd, 0x0A | 0x02 | 0xDB | 0xD8) && self.pos > 4 { self.fw_wel = false; }
        }
    }

    fn power(&mut self, b: u8) -> u8 {
        if self.pos == 0 {
            self.cmd = b;
            0
        } else {
            let reg = (self.cmd & 7) as usize;
            if self.cmd & 0x80 != 0 { self.pm[reg] } else { self.pm[reg] = b; 0 }
        }
    }

    fn flash(&mut self, b: u8) -> u8 {
        if self.pos == 0 {
            self.cmd = b;
            self.addr = 0;
            match b {
                0x06 => self.fw_wel = true,
                0x04 => self.fw_wel = false,
                _ => {}
            }
            return 0;
        }
        match self.cmd {
            0x0A | 0x02 | 0xDB | 0xD8 => {
                // page write / program / page erase / sector erase (needs write enable)
                if self.pos <= 3 {
                    self.addr = (self.addr << 8) | b as u32;
                    if self.pos == 3 && self.fw_wel && (self.cmd == 0xDB || self.cmd == 0xD8) {
                        let size = if self.cmd == 0xDB { 0x100 } else { 0x10000 };
                        let start = (self.addr as usize & 0x3FFFF) & !(size - 1);
                        for i in start..(start + size).min(self.fw.len()) { self.fw[i] = 0xFF; }
                    }
                } else if self.fw_wel {
                    let i = self.addr as usize & 0x3FFFF;
                    self.fw[i] = if self.cmd == 0x02 { self.fw[i] & b } else { b };
                    self.addr = (self.addr & !0xFF) | ((self.addr + 1) & 0xFF);
                }
                0
            }
            0x05 => (self.fw_wel as u8) << 1,
            0x03 | 0x0B => {
                if self.pos <= 3 {
                    self.addr = (self.addr << 8) | b as u32;
                    0
                } else if self.cmd == 0x0B && self.pos == 4 {
                    0
                } else {
                    let v = self.fw[(self.addr as usize) & 0x3FFFF];
                    self.addr += 1;
                    v
                }
            }
            0x9F => [0x20, 0x40, 0x12][(self.pos - 1).min(2)],
            _ => 0,
        }
    }

    fn touch_ctl(&mut self, b: u8) -> u8 {
        let out = match self.tsc_step {
            1 => (self.tsc >> 5) as u8,
            2 => (self.tsc << 3) as u8,
            _ => 0,
        };
        if self.tsc_step > 0 { self.tsc_step += 1; }
        if b & 0x80 != 0 {
            let (x, y, down) = self.touch;
            self.tsc = match (b >> 4) & 7 {
                1 => if down { y * 16 } else { 0xFFF },
                5 => if down { x * 16 } else { 0 },
                6 => {
                    // microphone: loud noise while "blowing", silence otherwise
                    self.mic_phase = self.mic_phase.wrapping_mul(1103515245).wrapping_add(12345);
                    if self.mic { ((self.mic_phase >> 16) & 0xFFF) as u16 } else { 0x800 }
                }
                0 => 0x2A0,
                7 => 0x2C0,
                _ => 0,
            };
            self.tsc_step = 1;
        }
        out
    }
}

// ---------------------------------------------------------------------- RTC (Seiko S-35180)
crate::snap_struct!(Rtc { reg, bits_in, nbits, cmd, out, out_bit, data_out, status1, base, elapsed });
pub struct Rtc {
    reg: u8,
    bits_in: u8,
    nbits: u8,
    cmd: Option<u8>,
    out: Vec<u8>,
    out_bit: usize,
    data_out: u8,
    status1: u8,
    /// seconds since 2000-01-01 at power-on, plus elapsed emulated time
    pub base: f64,
    pub elapsed: f64,
}

impl Rtc {
    pub fn new() -> Rtc {
        #[cfg(not(target_arch = "wasm32"))]
        let base = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs_f64() - 946_684_800.0)
            .unwrap_or(0.0);
        #[cfg(target_arch = "wasm32")]
        let base = 0.0;
        Rtc { reg: 0, bits_in: 0, nbits: 0, cmd: None, out: Vec::new(), out_bit: 0, data_out: 0, status1: 0x02, base, elapsed: 0.0 }
    }

    pub fn read(&self) -> u32 {
        ((self.reg & 0x76) | self.data_out) as u32
    }

    fn bcd(v: u32) -> u8 { ((v / 10) << 4 | (v % 10)) as u8 }

    fn datetime(&self) -> [u8; 7] {
        let t = (self.base + self.elapsed).max(0.0) as u64;
        let days = t / 86400;
        let secs = t % 86400;
        // civil date from days since 2000-01-01
        let mut y = 2000u64;
        let mut d = days;
        loop {
            let len = if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) { 366 } else { 365 };
            if d < len { break; }
            d -= len;
            y += 1;
        }
        let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
        let mdays = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
        let mut m = 0;
        while d >= mdays[m] { d -= mdays[m]; m += 1; }
        let weekday = (days + 6) % 7; // 2000-01-01 was a Saturday
        let h = (secs / 3600) as u32;
        let mut hour = Self::bcd(h);
        if h >= 12 { hour |= 0x40; }
        [
            Self::bcd((y % 100) as u32), Self::bcd(m as u32 + 1), Self::bcd(d as u32 + 1), weekday as u8,
            hour, Self::bcd(((secs / 60) % 60) as u32), Self::bcd((secs % 60) as u32),
        ]
    }

    pub fn write(&mut self, v: u8) {
        let old = self.reg;
        self.reg = v;
        let cs = v & 4 != 0;
        if !cs {
            self.cmd = None;
            self.nbits = 0;
            self.bits_in = 0;
            return;
        }
        if old & 4 == 0 {
            self.cmd = None;
            self.nbits = 0;
            self.bits_in = 0;
            return;
        }
        // act on the rising clock edge
        if old & 2 == 0 && v & 2 != 0 {
            if v & 0x10 != 0 {
                self.bits_in |= (v & 1) << self.nbits;
                self.nbits += 1;
                if self.nbits == 8 {
                    let byte = self.bits_in;
                    self.nbits = 0;
                    self.bits_in = 0;
                    self.byte_in(byte);
                }
            } else {
                let byte = self.out.get(self.out_bit / 8).copied().unwrap_or(0);
                self.data_out = (byte >> (self.out_bit % 8)) & 1;
                self.out_bit += 1;
            }
        }
    }

    fn byte_in(&mut self, b: u8) {
        match self.cmd {
            None => {
                let c = if b & 0xF0 == 0x60 { b } else { b.reverse_bits() };
                if c & 0xF0 != 0x60 { return; }
                self.cmd = Some(c);
                self.out_bit = 0;
                let read = c & 1 != 0;
                self.out = if read {
                    match (c >> 1) & 7 {
                        0 => vec![self.status1],
                        2 => self.datetime().to_vec(),
                        3 => self.datetime()[4..7].to_vec(),
                        _ => vec![0; 3],
                    }
                } else {
                    Vec::new()
                };
            }
            Some(c) => {
                if (c >> 1) & 7 == 0 && c & 1 == 0 {
                    self.status1 = (self.status1 & 0xF1) | (b & 0x0E);
                }
            }
        }
    }
}
