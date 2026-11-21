//! Direct boot: load both CPU programs from the cartridge and set the machine up the way the
//! DS boot menu leaves it, so neither the BIOS nor the firmware program is needed.

use super::Nds;

/// IRQ vector stubs. ARM9: handler pointer at DTCM+0x3FFC. ARM7: at 0x0380FFFC.
const IRQ9: [u32; 9] = [
    0xE92D500F, // stmfd sp!, {r0-r3, r12, lr}
    0xEE190F11, // mrc   p15, 0, r0, c9, c1, 0   (DTCM region)
    0xE1A00620, // mov   r0, r0, lsr #12
    0xE1A00600, // mov   r0, r0, lsl #12
    0xE2800901, // add   r0, r0, #0x4000
    0xE28FE000, // add   lr, pc, #0
    0xE510F004, // ldr   pc, [r0, #-4]
    0xE8BD500F, // ldmfd sp!, {r0-r3, r12, lr}
    0xE25EF004, // subs  pc, lr, #4
];
const IRQ7: [u32; 6] = [
    0xE92D500F, // stmfd sp!, {r0-r3, r12, lr}
    0xE3A00301, // mov   r0, #0x04000000
    0xE28FE000, // add   lr, pc, #0
    0xE510F004, // ldr   pc, [r0, #-4]   (0x03FFFFFC mirrors 0x0380FFFC)
    0xE8BD500F, // ldmfd sp!, {r0-r3, r12, lr}
    0xE25EF004, // subs  pc, lr, #4
];

fn h32(rom: &[u8], o: usize) -> u32 { u32::from_le_bytes([rom[o], rom[o + 1], rom[o + 2], rom[o + 3]]) }

pub fn direct_boot(n: &mut Nds) {
    let m = &mut *n.m;
    for (i, w) in IRQ9.iter().enumerate() { m.bios9[0x18 + i * 4..0x1C + i * 4].copy_from_slice(&w.to_le_bytes()); }
    for (i, w) in IRQ7.iter().enumerate() { m.bios7[0x18 + i * 4..0x1C + i * 4].copy_from_slice(&w.to_le_bytes()); }

    let rom = std::mem::take(&mut m.card.rom);
    let (o9, e9, a9, s9) = (h32(&rom, 0x20), h32(&rom, 0x24), h32(&rom, 0x28), h32(&rom, 0x2C));
    let (o7, e7, a7, s7) = (h32(&rom, 0x30), h32(&rom, 0x34), h32(&rom, 0x38), h32(&rom, 0x3C));

    // CP15 as the BIOS leaves it: DTCM at 0x03000000 (16 KB), ITCM enabled, high vectors
    m.cp15_write_pub(0x910, 0x0300_000A);
    m.cp15_write_pub(0x911, 0x0000_0020);
    m.cp15_write_pub(0x100, 0x0005_2078);
    m.wramcnt = 3;

    for i in 0..s9.min(0x40_0000) {
        let b = *rom.get((o9 + i) as usize).unwrap_or(&0);
        m.w8_9(a9.wrapping_add(i), b);
    }
    for i in 0..s7.min(0x40_0000) {
        let b = *rom.get((o7 + i) as usize).unwrap_or(&0);
        m.w8_7(a7.wrapping_add(i), b);
    }
    // cartridge header and boot information in main RAM
    for i in 0..0x170usize {
        m.main[0x3F_FE00 + i] = *rom.get(i).unwrap_or(&0);
    }
    let id = m.card.chip_id;
    let hdr_crc = u16::from_le_bytes([rom[0x15E], rom[0x15F]]) as u32;
    let sec_crc = u16::from_le_bytes([rom[0x6C], rom[0x6D]]) as u32;
    for base in [0x027F_F800u32, 0x027F_FC00] {
        m.w32_9(base, id);
        m.w32_9(base + 4, id);
        m.w32_9(base + 8, hdr_crc | sec_crc << 16);
    }
    m.w32_9(0x027F_F850, 0x5835);
    m.w32_9(0x027F_FC10, 0x5835);
    m.w32_9(0x027F_FC30, 0xFFFF);
    m.w32_9(0x027F_FC40, 1);
    let us = super::spi::user_settings();
    for (i, b) in us.iter().enumerate().take(0x70) { m.main[0x3F_FC80 + i] = *b; }
    m.card.rom = rom;

    m.powcnt1 = 0x820F;
    m.s9.io[0x300] = 1;
    m.s7.io[0x300] = 1;
    m.s7.io[0x504..0x506].copy_from_slice(&0x200u16.to_le_bytes());

    for (cpu, entry, sps) in [
        (&mut n.cpu9, e9, [(0x12u32, 0x0300_3F80u32), (0x13, 0x0300_3FC0), (0x1F, 0x0300_2F7C)]),
        (&mut n.cpu7, e7, [(0x12, 0x0380_FF80), (0x13, 0x0380_FFC0), (0x1F, 0x0380_FD80)]),
    ] {
        for (mode, sp) in sps {
            cpu.switch_mode(mode);
            cpu.r[13] = sp;
        }
        cpu.cpsr = 0x1F;
        cpu.r[12] = entry;
        cpu.r[14] = entry;
        cpu.r[15] = entry;
    }
}
