//! High-level emulation of the DS BIOS software interrupts (ARM9 and ARM7), so no BIOS
//! files are needed. Only the IRQ vector stubs exist as real code (written by boot.rs).

use super::{Bus7, Bus9};
use crate::arm::{Arm, Bus};
use std::f64::consts::PI;

pub fn swi9(bus: &mut Bus9, cpu: &mut Arm, n: u32, pc: u32) {
    if bus.0.trace9.is_some() { bus.0.swi_counts[(n & 0x1F) as usize] += 1; }
    let flags = bus.0.dtcm_base.wrapping_add(0x3FF8);
    let mut wait = bus.0.s9.swi_wait;
    let halt = swi(bus, cpu, n, pc, flags, true, &mut wait);
    bus.0.s9.swi_wait = wait;
    if halt { bus.0.s9.halt = true; }
}
pub fn swi7(bus: &mut Bus7, cpu: &mut Arm, n: u32, pc: u32) {
    let mut wait = bus.0.s7.swi_wait;
    let halt = swi(bus, cpu, n, pc, 0x0380_FFF8, false, &mut wait);
    bus.0.s7.swi_wait = wait;
    if halt { bus.0.s7.halt = true; }
}

/// Returns true when the CPU should halt.
fn swi<B: Bus>(bus: &mut B, cpu: &mut Arm, n: u32, pc: u32, flags_addr: u32, nine: bool, wait: &mut bool) -> bool {
    let r = cpu.r;
    match n {
        0x03 => false, // WaitByLoop
        0x04 => intr_wait(bus, cpu, r[0] != 0, r[1], pc, flags_addr, wait),
        0x05 => { cpu.r[0] = 1; cpu.r[1] = 1; intr_wait(bus, cpu, true, 1, pc, flags_addr, wait) }
        0x06 => true,
        0x07 if !nine => true,
        0x08 if !nine => false, // SoundBias
        0x09 => {
            let (num, den) = (r[0] as i32, r[1] as i32);
            if den == 0 {
                cpu.r[0] = if num < 0 { 1 } else { -1i32 as u32 };
                cpu.r[1] = num as u32;
                cpu.r[3] = 1;
            } else {
                let q = num.wrapping_div(den);
                cpu.r[0] = q as u32;
                cpu.r[1] = num.wrapping_rem(den) as u32;
                cpu.r[3] = q.unsigned_abs();
            }
            false
        }
        0x0B => { cpu_set(bus, r[0], r[1], r[2], false); false }
        0x0C => { cpu_set(bus, r[0], r[1], r[2], true); false }
        0x0D => { cpu.r[0] = (r[0] as f64).sqrt() as u32; false }
        0x0E => {
            let mut data = Vec::with_capacity(r[2] as usize);
            for i in 0..r[2].min(0x100000) { data.push(bus.read8(r[1].wrapping_add(i))); }
            cpu.r[0] = super::spi::crc16(r[0] as u16, &data) as u32;
            false
        }
        0x0F => { cpu.r[0] = 0; false }
        0x10 => { bit_unpack(bus, r[0], r[1], r[2]); false }
        0x11 => { let d = lz77(bus, r[0]); emit(bus, r[1], &d, false); false }
        0x12 => { let d = lz77(bus, r[0]); emit(bus, r[1], &d, true); false }
        0x13 => { huffman(bus, r[0], r[1]); false }
        0x14 => { let d = rl(bus, r[0]); emit(bus, r[1], &d, false); false }
        0x15 => { let d = rl(bus, r[0]); emit(bus, r[1], &d, true); false }
        0x16 | 0x17 => { diff(bus, r[0], r[1], false); false }
        0x18 => { diff(bus, r[0], r[1], true); false }
        0x1A if !nine => {
            let i = (r[0] & 63) as f64;
            cpu.r[0] = ((i * PI / 128.0).sin() * 32767.0).round() as u32;
            false
        }
        0x1B if !nine => {
            let i = (r[0] % 768) as f64;
            cpu.r[0] = (((2f64.powf(i / 768.0)) - 1.0) * 65536.0).round() as u32 & 0xFFFF;
            false
        }
        0x1C if !nine => {
            let i = r[0].min(723) as f64;
            cpu.r[0] = ((128.0 * 2f64.powf((i - 724.0) / 96.0)).round() as u32).min(127);
            false
        }
        0x1F if !nine => true,
        _ => false,
    }
}

fn intr_wait<B: Bus>(bus: &mut B, cpu: &mut Arm, discard: bool, mask: u32, pc: u32, flags: u32, wait: &mut bool) -> bool {
    bus.write32(0x0400_0208, 1); // IME on, as the BIOS does
    if !*wait {
        *wait = true;
        if discard {
            let f = bus.read32(flags & !3);
            bus.write32(flags & !3, f & !mask);
            cpu.r[15] = pc;
            return true;
        }
    }
    let f = bus.read32(flags & !3);
    if f & mask != 0 {
        bus.write32(flags & !3, f & !mask);
        *wait = false;
        false
    } else {
        cpu.r[15] = pc; // run the SWI again after the next interrupt
        true
    }
}

fn cpu_set<B: Bus>(bus: &mut B, src: u32, dst: u32, ctl: u32, fast: bool) {
    let mut count = ctl & 0x1F_FFFF;
    let fill = ctl & (1 << 24) != 0;
    if fast { count = (count + 7) & !7; }
    if fast || ctl & (1 << 26) != 0 {
        let (src, dst) = (src & !3, dst & !3);
        let first = bus.read32(src);
        for i in 0..count {
            let v = if fill { first } else { bus.read32(src.wrapping_add(i * 4)) };
            bus.write32(dst.wrapping_add(i * 4), v);
        }
    } else {
        let (src, dst) = (src & !1, dst & !1);
        let first = bus.read16(src);
        for i in 0..count {
            let v = if fill { first } else { bus.read16(src.wrapping_add(i * 2)) };
            bus.write16(dst.wrapping_add(i * 2), v);
        }
    }
}

fn emit<B: Bus>(bus: &mut B, dst: u32, data: &[u8], wide: bool) {
    if wide {
        for (i, ch) in data.chunks(2).enumerate() {
            let v = ch[0] as u16 | (*ch.get(1).unwrap_or(&0) as u16) << 8;
            bus.write16(dst + i as u32 * 2, v);
        }
    } else {
        for (i, &b) in data.iter().enumerate() { bus.write8(dst + i as u32, b); }
    }
}

fn lz77<B: Bus>(bus: &mut B, src: u32) -> Vec<u8> {
    let hdr = bus.read32(src & !3);
    let mut s = src + 4;
    let size = ((hdr >> 8) as usize).min(0x40_0000);
    let mut out: Vec<u8> = Vec::with_capacity(size);
    while out.len() < size {
        let flags = bus.read8(s);
        s += 1;
        for bit in (0..8).rev() {
            if out.len() >= size { break; }
            if flags & (1 << bit) == 0 {
                out.push(bus.read8(s));
                s += 1;
            } else {
                let b1 = bus.read8(s) as usize;
                let b2 = bus.read8(s + 1) as usize;
                s += 2;
                let len = (b1 >> 4) + 3;
                let disp = (((b1 & 0xF) << 8) | b2) + 1;
                for _ in 0..len {
                    let v = if disp <= out.len() { out[out.len() - disp] } else { 0 };
                    out.push(v);
                }
            }
        }
    }
    out.truncate(size);
    out
}

fn rl<B: Bus>(bus: &mut B, src: u32) -> Vec<u8> {
    let hdr = bus.read32(src & !3);
    let mut s = src + 4;
    let size = ((hdr >> 8) as usize).min(0x40_0000);
    let mut out: Vec<u8> = Vec::with_capacity(size);
    while out.len() < size {
        let f = bus.read8(s);
        s += 1;
        if f & 0x80 != 0 {
            let b = bus.read8(s);
            s += 1;
            for _ in 0..(f & 0x7F) as usize + 3 { out.push(b); }
        } else {
            for _ in 0..(f & 0x7F) as usize + 1 { out.push(bus.read8(s)); s += 1; }
        }
    }
    out.truncate(size);
    out
}

fn huffman<B: Bus>(bus: &mut B, src: u32, mut dst: u32) {
    let hdr = bus.read32(src & !3);
    let bits = hdr & 0xF;
    let size = (hdr >> 8).min(0x40_0000);
    let tree_size = bus.read8(src + 4) as u32;
    let root = src + 5;
    let mut stream = src + 4 + (tree_size + 1) * 2;
    let (mut word_out, mut nbits, mut written) = (0u32, 0, 0);
    let mut cur = root;
    let mut node = bus.read8(cur);
    'outer: while written < size {
        let word = bus.read32(stream & !3);
        stream += 4;
        for i in (0..32).rev() {
            let bit = (word >> i) & 1;
            let next = (cur & !1) + ((node & 0x3F) as u32) * 2 + 2;
            let (child, leaf) = if bit == 0 { (next, node & 0x80 != 0) } else { (next + 1, node & 0x40 != 0) };
            if leaf {
                word_out |= ((bus.read8(child) as u32) & ((1 << bits) - 1)) << nbits;
                nbits += bits;
                if nbits >= 32 {
                    bus.write32(dst, word_out);
                    dst += 4;
                    written += 4;
                    word_out = 0;
                    nbits = 0;
                    if written >= size { break 'outer; }
                }
                cur = root;
                node = bus.read8(root);
            } else {
                cur = child;
                node = bus.read8(child);
            }
        }
    }
}

fn bit_unpack<B: Bus>(bus: &mut B, src: u32, mut dst: u32, info: u32) {
    let len = bus.read16(info) as u32;
    let sw = bus.read8(info + 2) as u32;
    let dw = bus.read8(info + 3) as u32;
    let raw = bus.read32(info + 4);
    let (off, zero) = (raw & 0x7FFF_FFFF, raw & 0x8000_0000 != 0);
    if sw == 0 || dw == 0 || sw > 8 || dw > 32 { return; }
    let mut acc: u64 = 0;
    let mut bits = 0;
    for i in 0..len {
        let byte = bus.read8(src + i) as u32;
        let mut j = 0;
        while j < 8 {
            let v = (byte >> j) & ((1 << sw) - 1);
            let mut o = v;
            if v != 0 || zero { o = o.wrapping_add(off); }
            let m = if dw == 32 { u32::MAX } else { (1u32 << dw) - 1 };
            acc |= ((o & m) as u64) << bits;
            bits += dw;
            if bits >= 32 {
                bus.write32(dst, acc as u32);
                dst += 4;
                acc >>= 32;
                bits -= 32;
            }
            j += sw;
        }
    }
}

fn diff<B: Bus>(bus: &mut B, src: u32, dst: u32, sixteen: bool) {
    let hdr = bus.read32(src & !3);
    let size = (hdr >> 8).min(0x40_0000);
    if sixteen {
        let mut acc: u16 = 0;
        let mut i = 0;
        while i < size {
            acc = acc.wrapping_add(bus.read16((src + 4 + i) & !1));
            bus.write16(dst + i, acc);
            i += 2;
        }
    } else {
        let mut acc: u8 = 0;
        for i in 0..size {
            acc = acc.wrapping_add(bus.read8(src + 4 + i));
            bus.write8(dst + i, acc);
        }
    }
}
