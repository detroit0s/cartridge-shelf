//! Nintendo Virtual Boy: V810 processor at 20 MHz, the VIP picture processor (one picture per
//! eye), the VSU sound unit, a timer and the two-D-pad controller.

mod cpu;
mod vip;
mod vsu;

use crate::{btn, Core};
use cpu::Cpu;

const CLOCK: u32 = 20_000_000;
const FRAME: u32 = CLOCK / 50; // one display frame: 20 ms

pub struct Sys {
    rom: Vec<u8>,
    wram: Vec<u8>,
    sram: Vec<u8>,
    sram_used: bool,
    vip: vip::Vip,
    vsu: vsu::Vsu,
    snd_acc: f64,
    // timer
    tcr: u8,
    reload: u16,
    counter: u16,
    tdiv: u32,
    zstat: bool,
    timer_irq: bool,
    // controller
    pad: u16,
    sdr: u16,
    scr: u8,
    wcr: u8,
    link: [u8; 4],
}

pub struct Vb {
    cpu: Cpu,
    sys: Sys,
}

impl Vb {
    pub fn new(rom: Vec<u8>) -> Option<Self> {
        if rom.len() < 0x400 || !rom.len().is_power_of_two() { return None; }
        let sys = Sys {
            rom, wram: vec![0; 0x10000], sram: vec![0; 0x2000], sram_used: false,
            vip: vip::Vip::new(), vsu: vsu::Vsu::new(), snd_acc: 0.0,
            tcr: 0, reload: 0, counter: 0xFFFF, tdiv: 0, zstat: false, timer_irq: false,
            pad: 0, sdr: 0, scr: 0, wcr: 0, link: [0; 4],
        };
        Some(Vb { cpu: Cpu::new(), sys })
    }
}

impl Sys {
    fn tick(&mut self, cycles: u32) {
        // the timer counts down every 100 us (or 20 us)
        if self.tcr & 1 != 0 {
            self.tdiv += cycles;
            let period = if self.tcr & 0x10 != 0 { 400 } else { 2000 };
            while self.tdiv >= period {
                self.tdiv -= period;
                if self.counter == 0 || { self.counter -= 1; self.counter == 0 } {
                    self.zstat = true;
                    if self.tcr & 0x08 != 0 { self.timer_irq = true; }
                    self.counter = self.reload;
                }
            }
        }
        self.vsu.run(cycles, &mut self.snd_acc);
    }

    fn misc_read(&mut self, a: u32) -> u8 {
        match a & 0x3C {
            0x00 => self.link[0], 0x04 => self.link[1], 0x08 => self.link[2], 0x0C => self.link[3],
            0x10 => self.sdr as u8,
            0x14 => (self.sdr >> 8) as u8,
            0x18 => self.counter as u8,
            0x1C => (self.counter >> 8) as u8,
            0x20 => (self.tcr & 0x19) | (self.zstat as u8) << 1 | 0xE4,
            0x24 => self.wcr | 0xFC,
            0x28 => (self.scr & 0xB5) | 0x4C,
            _ => 0,
        }
    }
    fn misc_write(&mut self, a: u32, v: u8) {
        match a & 0x3C {
            0x00 => self.link[0] = v, 0x04 => self.link[1] = v, 0x08 => self.link[2] = v, 0x0C => self.link[3] = v,
            0x18 => { self.reload = (self.reload & 0xFF00) | v as u16; self.counter = self.reload; }
            0x1C => { self.reload = (self.reload & 0x00FF) | (v as u16) << 8; self.counter = self.reload; }
            0x20 => {
                if v & 0x04 != 0 { self.zstat = false; }
                if v & 0x04 != 0 || v & 0x08 == 0 { self.timer_irq = false; }
                if v & 1 != 0 && self.tcr & 1 == 0 { self.tdiv = 0; }
                self.tcr = v & 0x19;
            }
            0x24 => self.wcr = v & 3,
            0x28 => {
                if v & 0x04 != 0 { self.sdr = self.pad | 0x0002; } // hardware read: latch the pad
                self.scr = v;
            }
            _ => {}
        }
    }

    fn r8(&mut self, a: u32) -> u8 {
        let a = a & 0x07FF_FFFF;
        match a >> 24 {
            0 => self.vip.read8(a),
            1 => 0,
            2 => self.misc_read(a),
            5 => self.wram[(a & 0xFFFF) as usize],
            6 => self.sram[(a as usize) & (self.sram.len() - 1)],
            7 => self.rom[(a as usize) & (self.rom.len() - 1)],
            _ => 0,
        }
    }
    fn w8(&mut self, a: u32, v: u8) {
        let a = a & 0x07FF_FFFF;
        match a >> 24 {
            0 => self.vip.write8(a, v),
            1 => self.vsu.write(a, v),
            2 => self.misc_write(a, v),
            5 => self.wram[(a & 0xFFFF) as usize] = v,
            6 => { let n = self.sram.len(); self.sram[(a as usize) & (n - 1)] = v; self.sram_used = true; }
            _ => {}
        }
    }
}

impl cpu::Bus for Sys {
    fn read8(&mut self, a: u32) -> u8 { self.r8(a) }
    fn read16(&mut self, a: u32) -> u16 {
        let a = a & 0x07FF_FFFE;
        match a >> 24 {
            0 => self.vip.read16(a),
            7 => { let i = (a as usize) & (self.rom.len() - 1); u16::from_le_bytes([self.rom[i], self.rom[i + 1]]) }
            5 => { let i = (a & 0xFFFF) as usize; u16::from_le_bytes([self.wram[i], self.wram[i + 1]]) }
            _ => self.r8(a) as u16 | (self.r8(a + 1) as u16) << 8,
        }
    }
    fn read32(&mut self, a: u32) -> u32 { self.read16(a) as u32 | (self.read16(a.wrapping_add(2)) as u32) << 16 }
    fn write8(&mut self, a: u32, v: u8) { self.w8(a, v) }
    fn write16(&mut self, a: u32, v: u16) {
        let a = a & 0x07FF_FFFE;
        match a >> 24 {
            0 => self.vip.write16(a, v),
            1 | 2 => self.w8(a, v as u8),
            _ => { self.w8(a, v as u8); self.w8(a + 1, (v >> 8) as u8); }
        }
    }
    fn write32(&mut self, a: u32, v: u32) {
        let a = a & 0x07FF_FFFC;
        match a >> 24 {
            1 | 2 => self.w8(a, v as u8),
            _ => { self.write16(a, v as u16); self.write16(a + 2, (v >> 16) as u16); }
        }
    }
    fn irq_level(&self) -> Option<u32> {
        if self.vip.intpnd & self.vip.intenb != 0 { return Some(4); }
        if self.timer_irq { return Some(1); }
        None
    }
    fn ack_irq(&mut self, level: u32) { if level == 1 { self.timer_irq = false; } }
}

impl Vb {
    fn run_until(&mut self, at: u32, now: &mut u32) {
        #[cfg(not(target_arch = "wasm32"))]
        let trace = std::env::var_os("VB_TRACE").is_some();
        while *now < at {
            #[cfg(not(target_arch = "wasm32"))]
            if trace {
                let pc = self.cpu.pc;
                let ins = cpu::Bus::read16(&mut self.sys, pc);
                eprintln!("{:08X} {:04X} psw={:05X} r1={:08X} r6={:08X} r7={:08X} r10={:08X} r31={:08X}", pc, ins, self.cpu.psw, self.cpu.r[1], self.cpu.r[6], self.cpu.r[7], self.cpu.r[10], self.cpu.r[31]);
            }
            let c = self.cpu.step(&mut self.sys);
            self.sys.tick(c);
            *now += c;
        }
    }
}

impl Core for Vb {
    fn run_frame(&mut self) {
        let mut t = 0u32;
        let v = &mut self.sys.vip;
        // frame start; every FRMCYC+1 display frames a new game frame begins
        v.intpnd |= vip::FRAMESTART;
        v.frame_count += 1;
        let mut drew = false;
        if v.frame_count >= v.game_frame_len() {
            v.frame_count = 0;
            v.intpnd |= vip::GAMESTART;
            v.draw_buf ^= 1;
            if v.draw_on() {
                v.drawing = true;
                v.draw_frame();
                drew = true;
            }
        }
        let shown = v.draw_buf ^ 1;
        // left eye on the LEDs
        v.displaying = if v.display_on() { 1 << (shown * 2) } else { 0 };
        self.run_until(FRAME / 4, &mut t);
        self.sys.vip.displaying = 0;
        self.sys.vip.intpnd |= vip::LFBEND;
        self.run_until(FRAME * 3 / 10, &mut t);
        if drew {
            self.sys.vip.drawing = false;
            self.sys.vip.intpnd |= vip::XPEND;
        }
        self.run_until(FRAME / 2, &mut t);
        let v = &mut self.sys.vip;
        v.displaying = if v.display_on() { 2 << (shown * 2) } else { 0 };
        self.run_until(FRAME * 3 / 4, &mut t);
        self.sys.vip.displaying = 0;
        self.sys.vip.intpnd |= vip::RFBEND;
        self.run_until(FRAME, &mut t);
        self.sys.vip.output();
    }
    fn framebuffer(&self) -> &[u8] { &self.sys.vip.fb }
    fn width(&self) -> usize { vip::W }
    fn height(&self) -> usize { vip::H }
    fn set_buttons(&mut self, b: u32) {
        // pad word: R-pad down, R-pad left, Select, Start, L-pad up, down, left, right,
        // R-pad right, R-pad up, L trigger, R trigger, B, A, (always 1), (battery low)
        let map = [
            (btn::RDOWN, 15), (btn::RLEFT, 14), (btn::SELECT, 13), (btn::START, 12),
            (btn::UP, 11), (btn::DOWN, 10), (btn::LEFT, 9), (btn::RIGHT, 8),
            (btn::RRIGHT, 7), (btn::RUP, 6), (btn::L, 5), (btn::R, 4), (btn::B, 3), (btn::A, 2),
        ];
        let mut p = 0u16;
        for (m, bit) in map { if b & m != 0 { p |= 1 << bit; } }
        self.sys.pad = p;
    }
    fn take_audio(&mut self, out: &mut Vec<f32>) {
        out.extend_from_slice(&self.sys.vsu.out);
        self.sys.vsu.out.clear();
    }
    fn save_ram(&self) -> &[u8] { if self.sys.sram_used { &self.sys.sram } else { &[] } }
    fn load_save_ram(&mut self, data: &[u8]) {
        if data.is_empty() { return; }
        let n = data.len().min(self.sys.sram.len());
        self.sys.sram[..n].copy_from_slice(&data[..n]);
        self.sys.sram_used = true;
    }
    fn fps(&self) -> f64 { CLOCK as f64 / FRAME as f64 }
    fn rom_region(&self) -> (usize, usize) { (self.sys.rom.as_ptr() as usize, self.sys.rom.len()) }
    fn debug(&self) -> String {
        let c = &self.cpu;
        format!("pc={:08X} psw={:08X} halted={} intpnd={:04X} intenb={:04X} tcr={:02X} r={:08X?}", c.pc, c.psw, c.halted, self.sys.vip.intpnd, self.sys.vip.intenb, self.sys.tcr, &c.r[..]) + " " + &self.sys.vip.dbg()
    }
}
