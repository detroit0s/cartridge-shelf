//! DS I/O registers for both CPUs, timers, DMA, IPC (sync + FIFO), divider / square root.

use super::{Dma, Mem, Side};

fn rd32(io: &[u8], o: usize) -> u32 { u32::from_le_bytes([io[o], io[o + 1], io[o + 2], io[o + 3]]) }
fn rd64(io: &[u8], o: usize) -> u64 { rd32(io, o) as u64 | (rd32(io, o + 4) as u64) << 32 }
fn wr32(io: &mut [u8], o: usize, v: u32) { io[o..o + 4].copy_from_slice(&v.to_le_bytes()); }
fn wr64(io: &mut [u8], o: usize, v: u64) { io[o..o + 8].copy_from_slice(&v.to_le_bytes()); }
fn mask(size: u32) -> u32 { if size >= 4 { u32::MAX } else { (1 << (size * 8)) - 1 } }

fn isqrt(v: u64) -> u32 {
    if v == 0 { return 0; }
    let mut x = (v as f64).sqrt() as u64;
    while x * x > v { x -= 1; }
    while (x + 1) * (x + 1) <= v { x += 1; }
    x as u32
}

impl Mem {
    // ================================================================== shared helpers
    fn side(&mut self, nine: bool) -> &mut Side { if nine { &mut self.s9 } else { &mut self.s7 } }

    fn ipcsync_read(&self, nine: bool) -> u32 {
        let (me, other) = if nine { (&self.s9, &self.s7) } else { (&self.s7, &self.s9) };
        ((me.ipcsync & 0x4F00) | ((other.ipcsync >> 8) & 0xF)) as u32
    }
    fn ipcsync_write(&mut self, nine: bool, v: u16) {
        let (me, other) = if nine { (&mut self.s9, &mut self.s7) } else { (&mut self.s7, &mut self.s9) };
        me.ipcsync = v & 0x4F00;
        if v & 0x2000 != 0 && other.ipcsync & 0x4000 != 0 {
            other.if_ |= 1 << 16;
        }
    }
    fn fifocnt_read(&self, nine: bool) -> u32 {
        let (me, other) = if nine { (&self.s9, &self.s7) } else { (&self.s7, &self.s9) };
        let mut v = me.fifocnt & 0xC404;
        if me.send.is_empty() { v |= 1; }
        if me.send.len() >= 16 { v |= 2; }
        if other.send.is_empty() { v |= 0x100; }
        if other.send.len() >= 16 { v |= 0x200; }
        v as u32
    }
    fn fifocnt_write(&mut self, nine: bool, v: u16) {
        let (me, _) = if nine { (&mut self.s9, &mut self.s7) } else { (&mut self.s7, &mut self.s9) };
        if v & 8 != 0 { me.send.clear(); }
        if v & 0x4000 != 0 { me.fifocnt &= !0x4000; }
        let was = me.fifocnt;
        me.fifocnt = (me.fifocnt & 0x4000) | (v & 0x8404);
        // enabling an IRQ while its condition already holds fires it
        if was & 4 == 0 && v & 4 != 0 && me.send.is_empty() { me.if_ |= 1 << 17; }
        let other_empty = if nine { self.s7.send.is_empty() } else { self.s9.send.is_empty() };
        let me = self.side(nine);
        if was & 0x400 == 0 && v & 0x400 != 0 && !other_empty { me.if_ |= 1 << 18; }
    }
    fn fifo_send(&mut self, nine: bool, v: u32) {
        let (me, other) = if nine { (&mut self.s9, &mut self.s7) } else { (&mut self.s7, &mut self.s9) };
        if me.fifocnt & 0x8000 == 0 { return; }
        if me.send.len() >= 16 { me.fifocnt |= 0x4000; return; }
        let was_empty = me.send.is_empty();
        me.send.push_back(v);
        if self.trace9.is_some() && self.fifo_log.len() < 300 { self.fifo_log.push(format!("{} {:08X} tag {} data {:07X}", if nine { "9->7" } else { "7->9" }, v, v & 0x1F, v >> 6)); }
        let (me, other) = if nine { (&mut self.s9, &mut self.s7) } else { (&mut self.s7, &mut self.s9) };
        let _ = &me;
        if was_empty && other.fifocnt & 0x400 != 0 { other.if_ |= 1 << 18; }
    }
    fn fifo_recv(&mut self, nine: bool) -> u32 {
        let (me, other) = if nine { (&mut self.s9, &mut self.s7) } else { (&mut self.s7, &mut self.s9) };
        if me.fifocnt & 0x8000 == 0 { return other.send.front().copied().unwrap_or(me.last_recv); }
        match other.send.pop_front() {
            Some(v) => {
                me.last_recv = v;
                if other.send.is_empty() && other.fifocnt & 4 != 0 { other.if_ |= 1 << 17; }
                v
            }
            None => { me.fifocnt |= 0x4000; me.last_recv }
        }
    }

    fn keyinput(&self) -> u32 { (!self.buttons & 0x3FF) as u32 }

    fn timer_read(&self, nine: bool, t: usize) -> u32 {
        let s = if nine { &self.s9 } else { &self.s7 };
        (s.timers[t].counter & 0xFFFF) | (s.timers[t].ctl as u32) << 16
    }
    fn timer_write(&mut self, nine: bool, o: usize, b: u8) {
        let t = (o - 0x100) / 4;
        let s = self.side(nine);
        match o & 3 {
            0 => s.timers[t].reload = (s.timers[t].reload & 0xFF00) | b as u16,
            1 => s.timers[t].reload = (s.timers[t].reload & 0x00FF) | (b as u16) << 8,
            2 => {
                let was = s.timers[t].ctl & 0x80 != 0;
                s.timers[t].ctl = b & 0xC7;
                if !was && b & 0x80 != 0 {
                    s.timers[t].counter = s.timers[t].reload as u32;
                    s.timers[t].acc = 0;
                }
            }
            _ => {}
        }
    }

    pub fn timers_step(&mut self, cycles: u32) {
        for nine in [true, false] {
            for i in 0..4 {
                let s = self.side(nine);
                let ctl = s.timers[i].ctl;
                if ctl & 0x80 == 0 || (i > 0 && ctl & 4 != 0) { continue; }
                let shift = [0, 6, 8, 10][(ctl & 3) as usize];
                s.timers[i].acc += cycles;
                let ticks = s.timers[i].acc >> shift;
                s.timers[i].acc &= (1 << shift) - 1;
                if ticks == 0 { continue; }
                let mut c = s.timers[i].counter + ticks;
                let mut overflows = 0;
                while c >= 0x10000 {
                    c = c - 0x10000 + s.timers[i].reload as u32;
                    overflows += 1;
                    if overflows > 64 { break; }
                }
                s.timers[i].counter = c;
                for _ in 0..overflows { self.timer_overflow(nine, i); }
            }
        }
    }
    fn timer_overflow(&mut self, nine: bool, i: usize) {
        let s = self.side(nine);
        if s.timers[i].ctl & 0x40 != 0 { s.if_ |= 1 << (3 + i); }
        if i < 3 && s.timers[i + 1].ctl & 0x84 == 0x84 {
            s.timers[i + 1].counter += 1;
            if s.timers[i + 1].counter >= 0x10000 {
                s.timers[i + 1].counter = s.timers[i + 1].reload as u32;
                self.timer_overflow(nine, i + 1);
            }
        }
    }

    // ================================================================== DMA
    fn dma_cnt(&self, nine: bool, ch: usize) -> u32 {
        let io = if nine { &self.s9.io } else { &self.s7.io };
        rd32(io, 0xB8 + ch * 12)
    }
    fn dma_mode(&self, nine: bool, ch: usize) -> u32 {
        let c = self.dma_cnt(nine, ch);
        // ARM7 start modes are mapped onto the ARM9 numbering: imm 0, vblank 1, card 5, wifi 6
        if nine { (c >> 27) & 7 } else { [0, 1, 5, 6][((c >> 28) & 3) as usize] }
    }
    fn dma_control(&mut self, nine: bool, ch: usize) {
        let cnt = self.dma_cnt(nine, ch);
        let on = cnt & 0x8000_0000 != 0;
        let base = 0xB0 + ch * 12;
        let s = self.side(nine);
        if on && !s.dma[ch].on {
            let (src, dst) = (rd32(&s.io, base), rd32(&s.io, base + 4));
            let count = if nine {
                let c = cnt & 0x1F_FFFF;
                if c == 0 { 0x20_0000 } else { c }
            } else {
                let c = cnt & if ch == 3 { 0xFFFF } else { 0x3FFF };
                if c == 0 { if ch == 3 { 0x10000 } else { 0x4000 } } else { c }
            };
            s.dma[ch] = Dma { src: src & 0x0FFF_FFFE, dst: dst & 0x0FFF_FFFE, count, on: true };
            let mode = self.dma_mode(nine, ch);
            // immediate, and geometry FIFO (our FIFO never fills up)
            if mode == 0 || (nine && mode == 7) {
                self.dma_run(nine, ch);
            } else if mode == 5 && self.card.ready() {
                self.dma_card();
            }
            return;
        }
        self.side(nine).dma[ch].on = on;
    }
    pub fn dma_trigger9(&mut self, mode: u32) {
        for ch in 0..4 {
            if self.s9.dma[ch].on && self.dma_mode(true, ch) == mode { self.dma_run(true, ch); }
        }
    }
    pub fn dma_trigger7(&mut self, mode: u32) {
        for ch in 0..4 {
            if self.s7.dma[ch].on && self.dma_mode(false, ch) == mode {
                self.dma_run(false, ch);
            }
        }
    }
    /// card data ready: run the owner's cartridge DMA
    pub fn dma_card(&mut self) {
        let nine = self.exmemcnt & 0x800 == 0;
        for ch in 0..4 {
            let on = if nine { self.s9.dma[ch].on } else { self.s7.dma[ch].on };
            if on && self.dma_mode(nine, ch) == 5 {
                // the card raises a DMA request for every word it has ready
                let mut guard = 0;
                while self.card.ready() && guard < 0x10000 {
                    let still = if nine { self.s9.dma[ch].on } else { self.s7.dma[ch].on };
                    if !still { break; }
                    self.dma_run(nine, ch);
                    guard += 1;
                }
                return;
            }
        }
    }
    fn dma_run(&mut self, nine: bool, ch: usize) {
        let cnt = self.dma_cnt(nine, ch);
        let wide = cnt & (1 << 26) != 0;
        let size: i32 = if wide { 4 } else { 2 };
        let dst_ctl = (cnt >> 21) & 3;
        let src_ctl = (cnt >> 23) & 3;
        let mode = self.dma_mode(nine, ch);
        let step = |c: u32| -> i32 { match c { 0 | 3 => size, 1 => -size, _ => 0 } };
        let d = self.side(nine).dma[ch];
        let (mut src, mut dst) = (d.src, d.dst);
        // a cartridge DMA moves only what the card has ready
        let count = if mode == 5 { d.count.min(self.card.words_left() as u32) } else { d.count };
        for _ in 0..count {
            if wide {
                let v = if nine { self.r32_9(src & !3) } else { self.r32_7(src & !3) };
                if nine { self.w32_9(dst & !3, v) } else { self.w32_7(dst & !3, v) }
            } else {
                let v = if nine { self.r16_9(src & !1) } else { self.r16_7(src & !1) };
                if nine { self.w16_9(dst & !1, v) } else { self.w16_7(dst & !1, v) }
            }
            src = src.wrapping_add(step(src_ctl) as u32);
            dst = dst.wrapping_add(step(dst_ctl) as u32);
        }
        let base = 0xB0 + ch * 12;
        let s = self.side(nine);
        s.dma[ch].src = src;
        s.dma[ch].dst = dst;
        if cnt & (1 << 30) != 0 { s.if_ |= 1 << (8 + ch); }
        if cnt & (1 << 25) != 0 && mode != 0 && mode != 7 {
            if dst_ctl == 3 { s.dma[ch].dst = rd32(&s.io, base + 4) & 0x0FFF_FFFE; }
        } else {
            s.dma[ch].on = false;
            wr32(&mut s.io, base + 8, cnt & 0x7FFF_FFFF);
        }
    }

    // ================================================================== divider / square root
    fn div_compute(&mut self) {
        let io = &mut self.s9.io;
        let mode = io[0x280] & 3;
        let n64 = rd64(io, 0x290) as i64;
        let d64 = rd64(io, 0x298) as i64;
        let (n, d) = match mode {
            0 => (n64 as i32 as i64, d64 as i32 as i64),
            1 => (n64, d64 as i32 as i64),
            _ => (n64, d64),
        };
        let mut cnt = (io[0x280] & 3) as u16;
        if d64 == 0 { cnt |= 0x4000; }
        let (q, r) = if d == 0 {
            (if n < 0 { 1 } else { -1 }, n)
        } else if n == i64::MIN && d == -1 {
            (n, 0)
        } else {
            (n / d, n % d)
        };
        let q = if mode == 0 && d == 0 { (q as i32 as u32 as u64 | ((!(q as u64 >> 32)) << 32)) as i64 } else { q };
        wr64(io, 0x2A0, q as u64);
        wr64(io, 0x2A8, r as u64);
        io[0x280..0x282].copy_from_slice(&cnt.to_le_bytes());
    }
    fn sqrt_compute(&mut self) {
        let io = &mut self.s9.io;
        let v = if io[0x2B0] & 1 != 0 { rd64(io, 0x2B8) } else { rd32(io, 0x2B8) as u64 };
        wr32(io, 0x2B4, isqrt(v));
    }

    // ================================================================== ARM9 I/O
    pub fn io9_read(&mut self, a: u32, size: u32) -> u32 {
        if a >= 0x0410_0000 {
            let w = match a & !3 {
                0x0410_0000 => self.fifo_recv(true),
                0x0410_0010 => self.card_read_word(),
                _ => 0,
            };
            return (w >> ((a & 3) * 8)) & mask(size);
        }
        let off = (a & 0xFF_FFFF) as usize;
        if off >= 0x2000 { return 0; }
        let w = off & !3;
        let word = match w {
            0x004 => self.s9.dispstat as u32 | (self.vcount << 16),
            0x100 | 0x104 | 0x108 | 0x10C => self.timer_read(true, (w - 0x100) / 4),
            0x130 => self.keyinput() | (rd32(&self.s9.io, 0x130) & 0xFFFF_0000),
            0x180 => self.ipcsync_read(true),
            0x184 => self.fifocnt_read(true),
            0x1A0 => self.card.auxspicnt as u32 | (self.card.spi_out as u32) << 16,
            0x1A4 => self.card.romctrl,
            0x208 => self.s9.ime as u32,
            0x210 => self.s9.ie,
            0x214 => self.s9.if_,
            0x240 => u32::from_le_bytes([self.vram.cnt[0], self.vram.cnt[1], self.vram.cnt[2], self.vram.cnt[3]]),
            0x244 => u32::from_le_bytes([self.vram.cnt[4], self.vram.cnt[5], self.vram.cnt[6], self.wramcnt]),
            0x248 => u32::from_le_bytes([self.vram.cnt[7], self.vram.cnt[8], 0, 0]),
            0x304 => self.powcnt1 as u32,
            0x320..=0x6FF => self.gx.read(w as u32),
            _ => rd32(&self.s9.io, w),
        };
        (word >> ((off & 3) * 8)) & mask(size)
    }

    pub fn io9_write(&mut self, a: u32, v: u32, size: u32) {
        if a >= 0x0410_0000 { return; }
        let off = (a & 0xFF_FFFF) as usize;
        if off >= 0x2000 { return; }
        if (0x320..0x700).contains(&off) {
            self.gx.write(off as u32, v, size, &mut self.s9.if_);
            return;
        }
        if off == 0x188 && size == 4 { self.fifo_send(true, v); return; }
        for i in 0..size as usize {
            let o = off + i;
            let b = (v >> (i * 8)) as u8;
            match o {
                0x004 => self.s9.dispstat = (self.s9.dispstat & 0xFF07) | (b as u16 & 0xB8),
                0x005 => self.s9.dispstat = (self.s9.dispstat & 0x00FF) | (b as u16) << 8,
                0x100..=0x10F => self.timer_write(true, o, b),
                0x180 => {}
                0x181 => self.ipcsync_write(true, (b as u16) << 8),
                0x184 => { let c = self.s9.fifocnt; self.fifocnt_write(true, (c & 0xFF00) | b as u16); }
                0x185 => { let c = self.s9.fifocnt; self.fifocnt_write(true, (c & 0x00FF) | (b as u16) << 8); }
                0x188..=0x18B => {}
                0x1A0 => self.card.auxspicnt = (self.card.auxspicnt & 0xFF00) | b as u16,
                0x1A1 => self.card.auxspicnt = (self.card.auxspicnt & 0x00FF) | (b as u16) << 8,
                0x1A2 => self.card.spi_write(b),
                0x1A3 => {}
                0x1A4..=0x1A7 => {
                    let sh = (o - 0x1A4) * 8;
                    self.card.romctrl = (self.card.romctrl & !(0xFF << sh)) | (b as u32) << sh;
                }
                0x204 => { self.exmemcnt = (self.exmemcnt & 0xFF00) | b as u16; }
                0x205 => { self.exmemcnt = (self.exmemcnt & 0x00FF) | (b as u16) << 8; }
                0x208 => self.s9.ime = b & 1 != 0,
                0x210..=0x213 => { let sh = (o - 0x210) * 8; self.s9.ie = (self.s9.ie & !(0xFF << sh)) | (b as u32) << sh; }
                0x214..=0x217 => { let sh = (o - 0x214) * 8; self.s9.if_ &= !((b as u32) << sh); }
                0x240..=0x246 => self.vram.set_cnt(o - 0x240, b),
                0x247 => self.wramcnt = b & 3,
                0x248 | 0x249 => self.vram.set_cnt(o - 0x248 + 7, b),
                0x304 => self.powcnt1 = (self.powcnt1 & 0xFF00) | b as u16,
                0x305 => self.powcnt1 = (self.powcnt1 & 0x00FF) | (b as u16) << 8,
                _ => self.s9.io[o] = b,
            }
        }
        let end = off + size as usize;
        let hit = |lo: usize, hi: usize| off <= hi && end > lo;
        for ch in 0..4 {
            let base = 0xB0 + ch * 12;
            if hit(base + 8, base + 11) {
                if off <= base + 11 && end > base + 11 { self.dma_control(true, ch); }
            }
        }
        if hit(0x1A7, 0x1A7) && self.card.romctrl & 0x8000_0000 != 0 { self.card_start(); }
        if hit(0x280, 0x29F) { self.div_compute(); }
        if hit(0x2B0, 0x2BF) { self.sqrt_compute(); }
    }

    // ================================================================== ARM7 I/O
    pub fn io7_read(&mut self, a: u32, size: u32) -> u32 {
        if a >= 0x0480_0000 {
            if self.trace9.is_some() { self.wifi_reads += 1; self.wifi_last = a; }
            return self.wifi_read(a, size);
        }
        if a >= 0x0410_0000 {
            let w = match a & !3 {
                0x0410_0000 => self.fifo_recv(false),
                0x0410_0010 => self.card_read_word(),
                _ => 0,
            };
            return (w >> ((a & 3) * 8)) & mask(size);
        }
        let off = (a & 0xFF_FFFF) as usize;
        if off >= 0x2000 { return 0; }
        let w = off & !3;
        let word = match w {
            0x004 => self.s7.dispstat as u32 | (self.vcount << 16),
            0x100 | 0x104 | 0x108 | 0x10C => self.timer_read(false, (w - 0x100) / 4),
            0x130 => self.keyinput() | (rd32(&self.s7.io, 0x130) & 0xFFFF_0000),
            0x134 => {
                // RCNT (raw) | EXTKEYIN: X, Y, pen down (0 = touching), hinge (1 = closed)
                let b = self.buttons;
                let mut ext: u32 = 0x3C | 0x40;
                if b & crate::btn::X == 0 { ext |= 1; }
                if b & crate::btn::Y == 0 { ext |= 2; }
                if self.touch.2 { ext &= !0x40; }
                if self.lid_closed { ext |= 0x80; }
                (rd32(&self.s7.io, 0x134) & 0xFFFF) | ext << 16
            }
            0x138 => self.rtc.read(),
            0x180 => self.ipcsync_read(false),
            0x184 => self.fifocnt_read(false),
            0x1A0 => self.card.auxspicnt as u32 | (self.card.spi_out as u32) << 16,
            0x1A4 => self.card.romctrl,
            0x1C0 => self.spi.cnt as u32 | (self.spi.out as u32) << 16,
            0x204 => self.exmemcnt as u32,
            0x208 => self.s7.ime as u32,
            0x210 => self.s7.ie,
            0x214 => self.s7.if_,
            0x240 => self.vram.stat7() as u32 | (self.wramcnt as u32) << 8,
            0x400..=0x51F => self.spu.read(w as u32),
            _ => rd32(&self.s7.io, w),
        };

        let r = (word >> ((off & 3) * 8)) & mask(size);
        if self.trace9.is_some() && (0x1C0..0x1C4).contains(&off) { if self.io_log.len() >= 120 { self.io_log.remove(0); } self.io_log.push(format!("R7 {:03X}/{} = {:X}", off, size, r)); }
        r
    }

    pub fn io7_write(&mut self, a: u32, v: u32, size: u32) {
        if a >= 0x0410_0000 { return; }
        let off = (a & 0xFF_FFFF) as usize;
        if self.trace9.is_some() && (0x1C0..0x1C4).contains(&off) { if self.io_log.len() >= 120 { self.io_log.remove(0); } self.io_log.push(format!("W7 {:03X}/{} = {:X}", off, size, v)); }
        if off >= 0x2000 { return; }
        if off == 0x188 && size == 4 { self.fifo_send(false, v); return; }
        if (0x400..0x520).contains(&off) {
            for i in 0..size as usize { self.spu.write((off + i) as u32, (v >> (i * 8)) as u8); }
            return;
        }
        for i in 0..size as usize {
            let o = off + i;
            let b = (v >> (i * 8)) as u8;
            match o {
                0x004 => self.s7.dispstat = (self.s7.dispstat & 0xFF07) | (b as u16 & 0xB8),
                0x005 => self.s7.dispstat = (self.s7.dispstat & 0x00FF) | (b as u16) << 8,
                0x100..=0x10F => self.timer_write(false, o, b),
                0x138 => self.rtc.write(b),
                0x180 => {}
                0x181 => self.ipcsync_write(false, (b as u16) << 8),
                0x184 => { let c = self.s7.fifocnt; self.fifocnt_write(false, (c & 0xFF00) | b as u16); }
                0x185 => { let c = self.s7.fifocnt; self.fifocnt_write(false, (c & 0x00FF) | (b as u16) << 8); }
                0x188..=0x18B => {}
                0x1A0 => self.card.auxspicnt = (self.card.auxspicnt & 0xFF00) | b as u16,
                0x1A1 => self.card.auxspicnt = (self.card.auxspicnt & 0x00FF) | (b as u16) << 8,
                0x1A2 => self.card.spi_write(b),
                0x1A4..=0x1A7 => {
                    let sh = (o - 0x1A4) * 8;
                    self.card.romctrl = (self.card.romctrl & !(0xFF << sh)) | (b as u32) << sh;
                }
                0x1C0 => self.spi.cnt = (self.spi.cnt & 0xFF00) | b as u16,
                0x1C1 => self.spi.cnt = (self.spi.cnt & 0x00FF) | (b as u16) << 8,
                0x1C2 => {
                    self.spi.touch = self.touch;
                    self.spi.mic = self.mic;
                    self.spi.transfer(b);
                    if self.spi.cnt & 0x4000 != 0 { self.s7.if_ |= 1 << 23; }
                }
                0x208 => self.s7.ime = b & 1 != 0,
                0x210..=0x213 => { let sh = (o - 0x210) * 8; self.s7.ie = (self.s7.ie & !(0xFF << sh)) | (b as u32) << sh; }
                0x214..=0x217 => { let sh = (o - 0x214) * 8; self.s7.if_ &= !((b as u32) << sh); }
                0x301 => if b & 0xC0 >= 0x80 { self.s7.halt = true },
                _ => self.s7.io[o] = b,
            }
        }
        let end = off + size as usize;
        for ch in 0..4 {
            let hi = 0xB0 + ch * 12 + 11;
            if off <= hi && end > hi { self.dma_control(false, ch); }
        }
        if off <= 0x1A7 && end > 0x1A7 && self.card.romctrl & 0x8000_0000 != 0 { self.card_start(); }
    }

    // ================================================================== cartridge glue
    fn card_start(&mut self) {
        let io = if self.exmemcnt & 0x800 == 0 { &self.s9.io } else { &self.s7.io };
        self.card.cmd.copy_from_slice(&io[0x1A8..0x1B0]);
        self.card.start();
        self.card_cmds += 1;
        if self.trace9.is_some() && self.log.len() < 400 {
            let d9: Vec<String> = (0..4).map(|ch| format!("{:08X}", rd32(&self.s9.io, 0xB8 + ch * 12))).collect();
            self.log.push(format!("card {:02X?} ctrl={:08X} aux={:04X} exmem={:04X} words={} dma9={:?}", self.card.cmd, self.card.romctrl, self.card.auxspicnt, self.exmemcnt, self.card.words_left(), d9));
        }
        if self.card.ready() {
            self.dma_card();
        } else {
            self.card_done();
        }
    }
    fn card_read_word(&mut self) -> u32 {
        let v = self.card.read_word();
        if !self.card.ready() && self.card.romctrl & 0x8000_0000 != 0 {
            self.card_done();
        }
        v
    }
    fn card_done(&mut self) {
        self.card.romctrl &= !0x8080_0000;
        if self.card.auxspicnt & 0x4000 != 0 {
            if self.exmemcnt & 0x800 == 0 { self.s9.if_ |= 1 << 19; } else { self.s7.if_ |= 1 << 19; }
        }
    }
}

impl Mem {
    /// Wi-Fi hardware (0x04800000+): plain register storage, enough for games that only initialise it.
    pub fn wifi_read(&mut self, a: u32, size: u32) -> u32 {
        let o = (a & 0x1FFF) as usize & !1;
        let v = u16::from_le_bytes([self.wifi[o], self.wifi[o + 1]]) as u32;
        let v = match a & 0x7FFF {
            0x000 => 0x1440, // W_ID
            _ => v,
        };
        if size == 4 { v | (self.wifi_read(a + 2, 2) << 16) } else { v }
    }
}
