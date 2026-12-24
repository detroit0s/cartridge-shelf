//! The sound unit: the SPC700 with its 64 KB, the three timers, the four ports to the main CPU,
//! the S-DSP behind its address and data registers, and in place of the 64-byte boot ROM a
//! high-level version of the same upload handshake: the ports show $AA $BB, the main CPU answers
//! $CC with the destination, then sends bytes one at a time, each acknowledged by its index, and
//! finally the start address with a zero in port 1 to jump to the uploaded program.

use crate::prelude::*;
use super::dsp::Dsp;
use super::spc700::{self, Spc};

crate::snap_struct!(Timer { target, counter, out, enabled });
#[derive(Clone, Copy, Default)]
struct Timer { target: u8, counter: u8, out: u8, enabled: bool }
impl Timer {
    fn tick(&mut self) {
        if !self.enabled { return; }
        self.counter = self.counter.wrapping_add(1);
        if self.counter == self.target { self.counter = 0; self.out = (self.out + 1) & 0xF; }
    }
}

crate::snap_struct!(Apu { cpu, ram, dsp, port_in, port_out, control, dsp_addr, timers, stage, step16, dsp_acc, ipl, ipl_dest, ipl_y, cycles });
pub struct Apu {
    pub cpu: Spc,
    pub ram: Vec<u8>,
    pub dsp: Dsp,
    /// Written by the main CPU, read by the SPC700 at $F4-$F7.
    port_in: [u8; 4],
    /// Written by the SPC700, read by the main CPU at $2140-$2143.
    port_out: [u8; 4],
    control: u8,
    dsp_addr: u8,
    timers: [Timer; 3],
    stage: u32, step16: u8,
    dsp_acc: u32,
    ipl: u8, ipl_dest: u16, ipl_y: u8,
    /// SPC700 cycles run so far (1.024 MHz).
    pub cycles: u64,
    /// 32 kHz stereo output since the last take.
    pub out: Vec<(i16, i16)>,
}

impl Apu {
    pub fn new() -> Apu {
        let mut cpu = Spc::new(); cpu.pc = 0xFFC0;
        Apu { cpu, ram: vec![0; 0x10000], dsp: Dsp::new(), port_in: [0; 4], port_out: [0; 4], control: 0xB0, dsp_addr: 0, timers: [Timer::default(); 3],
              stage: 0, step16: 0, dsp_acc: 0, ipl: 0, ipl_dest: 0, ipl_y: 0, cycles: 0, out: Vec::with_capacity(2048) }
    }
    pub fn read_port(&self, i: usize) -> u8 { self.port_out[i & 3] }
    pub fn write_port(&mut self, i: usize, v: u8) { self.port_in[i & 3] = v; }

    /// Runs until the SPC700 has executed `target` cycles in total.
    pub fn run(&mut self, target: u64) {
        while self.cycles < target {
            let c = if self.control & 0x80 != 0 && self.cpu.pc >= 0xFFC0 { self.ipl_step() } else {
                let mut cpu = core::mem::take(&mut self.cpu);
                let c = cpu.step(self);
                self.cpu = cpu;
                c
            };
            self.cycles += c as u64;
            self.stage += c;
            while self.stage >= 16 {
                self.stage -= 16;
                self.timers[2].tick();
                self.step16 = self.step16.wrapping_add(1);
                if self.step16 & 7 == 0 { self.timers[0].tick(); self.timers[1].tick(); }
            }
            self.dsp_acc += c;
            while self.dsp_acc >= 32 {
                self.dsp_acc -= 32;
                let s = self.dsp.sample(&mut self.ram);
                if self.out.len() < 8192 { self.out.push(s); }
            }
        }
    }

    /// The boot handshake, one small step at a time (returns its cycles).
    fn ipl_step(&mut self) -> u32 {
        match self.ipl {
            0 => {
                for b in self.ram[..0xF0].iter_mut() { *b = 0; }
                self.cpu.sp = 0xEF; self.cpu.psw = 0;
                self.port_out[0] = 0xAA; self.port_out[1] = 0xBB;
                self.ipl = 1; 1200
            }
            1 => { if self.port_in[0] == 0xCC { self.ipl = 2; } 5 }
            2 => {
                self.ipl_dest = self.port_in[2] as u16 | (self.port_in[3] as u16) << 8;
                self.ram[0] = self.ipl_dest as u8; self.ram[1] = (self.ipl_dest >> 8) as u8;
                let (a, y) = (self.port_in[0], self.port_in[1]);
                self.port_out[0] = a;
                if y != 0 { self.ipl = 3; } else {
                    self.cpu.pc = self.ipl_dest; self.cpu.a = 0; self.cpu.x = 0; self.cpu.y = 0;
                    self.ipl = 0;
                }
                15
            }
            3 => { if self.port_in[0] == 0 { self.ipl_y = 0; self.ipl = 4; } 4 }
            _ => {
                let p0 = self.port_in[0];
                if p0 == self.ipl_y {
                    let data = self.port_in[1];
                    self.ram[self.ipl_dest as usize] = data;
                    self.ipl_dest = self.ipl_dest.wrapping_add(1);
                    self.ipl_y = self.ipl_y.wrapping_add(1);
                    self.port_out[0] = p0;
                    10
                } else if self.ipl_y.wrapping_sub(p0) & 0x80 == 0 { 4 } else { self.ipl = 2; 4 }
            }
        }
    }

    fn io_read(&mut self, a: u16) -> u8 {
        match a {
            0xF2 => self.dsp_addr,
            0xF3 => self.dsp.read(self.dsp_addr),
            0xF4..=0xF7 => self.port_in[(a - 0xF4) as usize],
            0xF8 | 0xF9 => self.ram[a as usize],
            0xFD..=0xFF => { let t = &mut self.timers[(a - 0xFD) as usize]; let v = t.out; t.out = 0; v }
            _ => 0,
        }
    }
    fn io_write(&mut self, a: u16, v: u8) {
        match a {
            0xF1 => {
                for (i, t) in self.timers.iter_mut().enumerate() {
                    let on = v & (1 << i) != 0;
                    if on && !t.enabled { t.counter = 0; t.out = 0; }
                    t.enabled = on;
                }
                if v & 0x10 != 0 { self.port_in[0] = 0; self.port_in[1] = 0; }
                if v & 0x20 != 0 { self.port_in[2] = 0; self.port_in[3] = 0; }
                self.control = v;
            }
            0xF2 => self.dsp_addr = v,
            0xF3 => self.dsp.write(self.dsp_addr, v),
            0xF4..=0xF7 => self.port_out[(a - 0xF4) as usize] = v,
            0xF8 | 0xF9 => self.ram[a as usize] = v,
            0xFA..=0xFC => self.timers[(a - 0xFA) as usize].target = v,
            _ => {}
        }
    }
}

impl spc700::Bus for Apu {
    fn read(&mut self, a: u16) -> u8 {
        match a {
            0x00F0..=0x00FF => self.io_read(a),
            0xFFC0..=0xFFFF if self.control & 0x80 != 0 => match a { 0xFFFE => 0xC0, 0xFFFF => 0xFF, _ => 0xFF },
            _ => self.ram[a as usize],
        }
    }
    fn write(&mut self, a: u16, v: u8) {
        match a {
            0x00F0..=0x00FF => self.io_write(a, v),
            _ => self.ram[a as usize] = v,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The main CPU uploads a tiny program through the handshake and the SPC700 runs it.
    #[test]
    fn upload_and_run() {
        let mut apu = Apu::new();
        apu.run(2000);
        assert_eq!((apu.read_port(0), apu.read_port(1)), (0xAA, 0xBB));
        // destination $0200, then $CC with a non-zero port 1
        apu.write_port(2, 0x00); apu.write_port(3, 0x02); apu.write_port(1, 0x01); apu.write_port(0, 0xCC);
        apu.run(apu.cycles + 200);
        assert_eq!(apu.read_port(0), 0xCC);
        // program: MOV A,#$42; MOV $F6,A; BRA *   (writes $42 to port 2)
        let prog = [0xE8, 0x42, 0xC4, 0xF6, 0x2F, 0xFE];
        for (i, b) in prog.iter().enumerate() {
            apu.write_port(1, *b); apu.write_port(0, i as u8);
            apu.run(apu.cycles + 100);
            assert_eq!(apu.read_port(0), i as u8, "byte {i} not acknowledged");
        }
        // jump: new address, index + 2, port 1 = 0
        apu.write_port(2, 0x00); apu.write_port(3, 0x02); apu.write_port(1, 0x00); apu.write_port(0, prog.len() as u8 + 2);
        apu.run(apu.cycles + 500);
        assert_eq!(apu.read_port(2), 0x42, "pc={:04X} ipl={} a={:02X} ports={:02X?} ram={:02X?}", apu.cpu.pc, apu.ipl, apu.cpu.a, apu.port_out, &apu.ram[0x200..0x206]);
        assert_eq!(apu.ram[0x200], 0xE8);
    }
}
