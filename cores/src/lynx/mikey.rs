//! The Lynx's Mikey: eight timers with their linking chain (timer 0 drives the display lines and
//! timer 2 the frames), the four audio channels (12-bit shift registers with chosen taps, volume,
//! integrate mode, attenuation, pan and stereo), the interrupt flags, the system control and
//! parallel port bits that drive the cartridge's address shifter, a loopback UART, the display
//! DMA of 80 bytes a line into 102 lines, and the 16-colour palette of 12-bit colours.

use crate::prelude::*;

pub const W: usize = 160;
pub const H: usize = 102;
/// Master clock cycles per microsecond (16 MHz).
const US: u32 = 16;

crate::snap_struct!(Timer { bkup, ctla, count, ctlb, acc });
#[derive(Clone, Copy, Default)]
pub struct Timer { pub bkup: u8, pub ctla: u8, pub count: u8, pub ctlb: u8, acc: u32 }

crate::snap_struct!(Audio { vol, shftfb, outval, l8shft, tback, ctl, count, misc, lfsr, acc });
#[derive(Clone, Copy, Default)]
pub struct Audio { vol: i8, shftfb: u8, outval: i8, l8shft: u8, tback: u8, ctl: u8, count: u8, misc: u8, lfsr: u16, acc: u32 }

crate::snap_struct!(Mikey {
    timers, audio, atten, mpan, mstereo, flags, iodir, iodat, sysctl1, serctl, serdat, rx_ready, dispctl, dispadr, green, bluered,
    lynx_line, dma_addr, dma_lines, frame_done, strobe, snd_acc,
});
pub struct Mikey {
    pub timers: [Timer; 8],
    audio: [Audio; 4],
    atten: [u8; 4], mpan: u8, mstereo: u8,
    pub flags: u8,
    pub iodir: u8, pub iodat: u8, sysctl1: u8,
    serctl: u8, serdat: u8, rx_ready: bool,
    pub dispctl: u8, dispadr: u16,
    green: [u8; 16], bluered: [u8; 16],
    lynx_line: i32, dma_addr: u16, dma_lines: u8,
    pub frame_done: bool,
    /// the cartridge address strobe level (SYSCTL1 bit 0)
    pub strobe: bool,
    snd_acc: u32,
    pub fb: Vec<u8>,
    pub skip: bool,
    pub audio_out: Vec<f32>,
}

/// What a timer-0 underflow means to the machine (the cartridge gets no event here).
impl Mikey {
    pub fn new() -> Mikey {
        let mut m = Mikey {
            timers: [Timer::default(); 8], audio: [Audio::default(); 4], atten: [0xFF; 4], mpan: 0, mstereo: 0, flags: 0, iodir: 0, iodat: 0, sysctl1: 0, serctl: 0, serdat: 0, rx_ready: false,
            dispctl: 0, dispadr: 0, green: [0; 16], bluered: [0; 16], lynx_line: 0, dma_addr: 0, dma_lines: 0, frame_done: false, strobe: false, snd_acc: 0,
            fb: vec![0; W * H * 4], skip: false, audio_out: Vec::with_capacity(4096),
        };
        for i in 0..16 { m.green[i] = i as u8; }
        m
    }
    /// What the boot ROM leaves: the line and frame timers running for a 60 Hz picture, DMA on.
    pub fn preset_display(&mut self) {
        self.timers[0].bkup = 0x9E; self.timers[0].ctla = 0x18;
        self.timers[2].bkup = 0x68; self.timers[2].ctla = 0x1F;
        self.dispctl = 0x09;
        self.lynx_line = 0x68;
    }
    pub fn irq(&self) -> bool { self.flags != 0 }
    fn mask(&self) -> u8 { let mut m = 0; for i in 0..8 { if i != 4 && self.timers[i].ctla & 0x80 != 0 { m |= 1 << i; } } m }

    pub fn read(&mut self, a: u16) -> u8 {
        let r = (a & 0xFF) as u8;
        match r {
            0x00..=0x1F => { let t = &self.timers[(r >> 2) as usize]; match r & 3 { 0 => t.bkup, 1 => t.ctla & 0x9F, 2 => t.count, _ => t.ctlb & 0x0F } }
            0x20..=0x3F => { let c = &self.audio[((r - 0x20) >> 3) as usize]; match r & 7 { 0 => c.vol as u8, 1 => c.shftfb, 2 => c.outval as u8, 3 => (c.lfsr & 0xFF) as u8, 4 => c.tback, 5 => c.ctl & 0xBF, 6 => c.count, _ => ((c.lfsr >> 8) & 0xF) as u8 | (c.misc & 3) } }
            0x40..=0x43 => self.atten[(r - 0x40) as usize], 0x44 => self.mpan, 0x50 => self.mstereo,
            0x80 | 0x81 => self.flags,
            0x86 => 0x80, 0x88 => 0x01,
            0x8B => {
                let mut v = 0u8;
                for bit in 0..5 { if self.iodir & 1 << bit != 0 { v |= self.iodat & 1 << bit; } else { v |= match bit { 2 => 0x04, 3 => 0x08, 4 => 0x10, 0 => 0x01, _ => 0 }; } }
                v
            }
            0x8C => (if true { 0xA0 } else { 0 }) | if self.rx_ready { 0x40 } else { 0 },
            0x8D => { self.rx_ready = false; self.serdat }
            0x94 => self.dispadr as u8, 0x95 => (self.dispadr >> 8) as u8,
            0xA0..=0xAF => self.green[(r & 0xF) as usize] & 0xF,
            0xB0..=0xBF => self.bluered[(r & 0xF) as usize],
            _ => 0xFF,
        }
    }
    /// Returns true when the CPU must sleep (a write to CPUSLEEP).
    pub fn write(&mut self, a: u16, v: u8) -> bool {
        let r = (a & 0xFF) as u8;
        match r {
            0x00..=0x1F => { let t = &mut self.timers[(r >> 2) as usize]; match r & 3 { 0 => t.bkup = v, 1 => { t.ctla = v; if v & 0x40 != 0 { t.ctlb &= !8; } if v & 0x48 != 0 { t.acc = 0; } } 2 => t.count = v, _ => t.ctlb = v & 0xF } }
            0x20..=0x3F => {
                let c = &mut self.audio[((r - 0x20) >> 3) as usize];
                match r & 7 {
                    0 => c.vol = v as i8, 1 => c.shftfb = v, 2 => c.outval = v as i8, 3 => c.lfsr = (c.lfsr & 0xF00) | v as u16,
                    4 => { if c.tback == 0 && v != 0 { c.acc = 0; } c.tback = v; }
                    5 => { c.ctl = v; if v & 0x40 != 0 { c.misc &= !8; } if v & 0x48 != 0 { c.acc = 0; } }
                    6 => c.count = v,
                    _ => { c.lfsr = (c.lfsr & 0xFF) | ((v & 0xF0) as u16) << 4; c.misc = v & 7; }
                }
            }
            0x40..=0x43 => self.atten[(r - 0x40) as usize] = v, 0x44 => self.mpan = v, 0x50 => self.mstereo = v,
            0x80 => self.flags &= !v,
            0x81 => self.flags |= v,
            0x87 => { self.sysctl1 = v; self.strobe = v & 1 != 0; }
            0x8A => self.iodir = v,
            0x8B => self.iodat = v,
            0x8C => self.serctl = v,
            0x8D => { self.serdat = v; self.rx_ready = true; }
            0x91 => return true,
            0x92 => self.dispctl = v,
            0x94 => self.dispadr = (self.dispadr & 0xFF00) | v as u16,
            0x95 => self.dispadr = (self.dispadr & 0x00FF) | (v as u16) << 8,
            0xA0..=0xAF => self.green[(r & 0xF) as usize] = v & 0xF,
            0xB0..=0xBF => self.bluered[(r & 0xF) as usize] = v,
            _ => {}
        }
        false
    }
    fn colour(&self, i: usize) -> [u8; 4] { let g = self.green[i] & 0xF; let r = self.bluered[i] & 0xF; let b = self.bluered[i] >> 4; [r * 17, g * 17, b * 17, 255] }

    /// Advances `cycles` of the 16 MHz clock: timers, display, audio.
    pub fn update(&mut self, cycles: u32, ram: &[u8]) {
        // timers 0, 2, 4 first, then the 1-3-5-7 chain, then the audio chain, then 6
        let mut borrow = [false; 8];
        for &i in &[0usize, 2, 4, 1, 3, 5, 7, 6] {
            let t = self.timers[i];
            let link = (t.ctla & 7) as usize;
            let counting = t.ctla & 8 != 0 && (t.ctla & 0x10 != 0 || t.ctlb & 8 == 0 || matches!(i, 0 | 2 | 4));
            if !counting { continue; }
            let mut ticks = 0u32;
            match i {
                2 => { if borrow[0] { ticks = 1; } }
                3 if link == 7 => { if borrow[1] { ticks = 1; } }
                5 if link == 7 => { if borrow[3] { ticks = 1; } }
                7 if link == 7 => { if borrow[5] { ticks = 1; } }
                1 if link == 7 => {}
                _ => {
                    let period = US << if i == 4 { (link as u32 + 3).min(10) } else { link as u32 };
                    let t = &mut self.timers[i];
                    t.acc += cycles;
                    ticks = t.acc / period; t.acc %= period;
                }
            }
            if ticks == 0 { continue; }
            let t = &mut self.timers[i];
            let mut c = t.count as i32 - ticks as i32;
            let mut underflows = 0;
            while c < 0 { underflows += 1; if t.ctla & 0x10 != 0 || matches!(i, 0 | 2) { c += t.bkup as i32 + 1; } else { c = 0; break; } }
            t.count = c as u8;
            if underflows > 0 {
                t.ctlb |= 8 | 1;
                borrow[i] = true;
                if i != 4 && t.ctla & 0x80 != 0 { self.flags |= 1 << i; }
                for _ in 0..underflows {
                    match i { 0 => self.line_done(ram), 2 => self.frame_end(), _ => {} }
                }
            }
        }
        // audio
        let mut aborrow = borrow[7];
        for i in 0..4 {
            let c = self.audio[i];
            let link = (c.ctl & 7) as usize;
            if c.ctl & 8 == 0 || (c.ctl & 0x10 == 0 && c.misc & 8 != 0) { aborrow = false; continue; }
            let ticks = if link == 7 { aborrow as u32 } else { let period = US << link; let a = &mut self.audio[i]; a.acc += cycles; let t = a.acc / period; a.acc %= period; t };
            aborrow = false;
            if ticks == 0 { continue; }
            let a = &mut self.audio[i];
            let mut cnt = a.count as i32 - ticks as i32;
            let mut under = 0;
            while cnt < 0 { under += 1; if a.ctl & 0x10 != 0 { cnt += a.tback as i32 + 1; } else { cnt = 0; break; } }
            a.count = cnt as u8;
            if under > 0 {
                aborrow = true;
                a.misc |= 8;
                if a.tback != 0 || link != 0 {
                    for _ in 0..under.min(8) {
                        let taps = ((a.ctl & 0x80) != 0) as u16 * 0x080
                            | (a.shftfb & 0x3F) as u16 | if a.shftfb & 0x40 != 0 { 0x400 } else { 0 } | if a.shftfb & 0x80 != 0 { 0x800 } else { 0 };
                        let fb = ((a.lfsr & taps).count_ones() & 1) as u16;
                        a.lfsr = ((a.lfsr << 1) | (fb ^ 1)) & 0xFFF;
                        let v = if a.lfsr & 1 != 0 { a.vol as i32 } else { -(a.vol as i32) };
                        a.outval = if a.ctl & 0x20 != 0 { (a.outval as i32 + v).clamp(-128, 127) as i8 } else { v as i8 };
                    }
                }
            }
        }
        // samples at 48 kHz
        self.snd_acc += cycles * crate::SAMPLE_RATE;
        while self.snd_acc >= 16_000_000 {
            self.snd_acc -= 16_000_000;
            let (mut l, mut r) = (0i32, 0i32);
            for i in 0..4 {
                let o = self.audio[i].outval as i32;
                if self.mstereo & 0x10 << i == 0 { l += if self.mpan & 0x10 << i != 0 { o * (self.atten[i] >> 4) as i32 / 16 } else { o }; }
                if self.mstereo & 0x01 << i == 0 { r += if self.mpan & 0x01 << i != 0 { o * (self.atten[i] & 0xF) as i32 / 16 } else { o }; }
            }
            if self.audio_out.len() < 48_000 { self.audio_out.push(l as f32 / 512.0 * 0.6); self.audio_out.push(r as f32 / 512.0 * 0.6); }
        }
    }
    fn line_done(&mut self, ram: &[u8]) {
        let frame_lines = self.timers[2].bkup as i32;
        if self.lynx_line == frame_lines - 3 && self.dispctl & 1 != 0 {
            self.dma_addr = self.dispadr & 0xFFFC; if self.dispctl & 2 != 0 { self.dma_addr = self.dma_addr.wrapping_add(3); }
            self.dma_lines = H as u8;
        }
        if self.dma_lines > 0 && self.dispctl & 1 != 0 {
            let row = H - self.dma_lines as usize;
            if !self.skip {
                let flip = self.dispctl & 2 != 0;
                let mut a = self.dma_addr;
                for x in 0..80 {
                    let b = ram[a as usize];
                    let (first, second) = if flip { (b & 0xF, b >> 4) } else { (b >> 4, b & 0xF) };
                    let o = (row * W + x * 2) * 4;
                    let (c1, c2) = (self.colour(first as usize), self.colour(second as usize));
                    self.fb[o..o + 4].copy_from_slice(&c1);
                    self.fb[o + 4..o + 8].copy_from_slice(&c2);
                    a = if flip { a.wrapping_sub(1) } else { a.wrapping_add(1) };
                }
            }
            self.dma_addr = if self.dispctl & 2 != 0 { self.dma_addr.wrapping_sub(80) } else { self.dma_addr.wrapping_add(80) };
            self.dma_lines -= 1;
        }
        self.lynx_line -= 1;
        if self.lynx_line < 0 { self.lynx_line = frame_lines; }
    }
    fn frame_end(&mut self) {
        self.lynx_line = self.timers[2].bkup as i32;
        self.dma_lines = 0;
        self.frame_done = true;
    }
    /// The "rest" line signal the parallel port reports near the end of the frame.
    pub fn rest(&self) -> bool { let n = self.timers[2].bkup as i32; (n - 4..=n - 2).contains(&self.lynx_line) }
}
