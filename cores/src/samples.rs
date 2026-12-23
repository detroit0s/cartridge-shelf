//! Tiny made-up programs for each of our systems: enough to boot the core and keep it busy
//! (a counter, a scrolling background). The state tests and `emu-bench` use them; they are not
//! games, so the speeds they give are worst cases: every CPU runs flat out, nothing waits for
//! vblank the way real games do.

pub fn gb() -> Vec<u8> {
    let mut rom = vec![0u8; 0x8000];
    rom[0x100..0x104].copy_from_slice(&[0x00, 0xC3, 0x50, 0x01]);
    rom[0x134..0x13B].copy_from_slice(b"STATEST");
    rom[0x147] = 0x03; rom[0x149] = 0x02;                       // MBC1 + battery RAM
    // enable RAM, then loop: count in C000, copy to A000, toggle the LCD now and then
    rom[0x150..0x16B].copy_from_slice(&[
        0x3E, 0x0A, 0xEA, 0x00, 0x00,       // ld a,0x0A ; ld (0000),a
        0xFA, 0x00, 0xC0, 0x3C, 0xEA, 0x00, 0xC0,   // loop: ld a,(C000) ; inc a ; ld (C000),a
        0xEA, 0x00, 0xA0,                   // ld (A000),a
        0xE0, 0x47,                         // ldh (47),a  (palette scrolls through values)
        0xE0, 0x42,                         // ldh (42),a  (scroll Y)
        0xC3, 0x55, 0x01,                   // jp loop
        0, 0, 0, 0, 0]);
    rom[0x14D] = (0u8).wrapping_sub(rom[0x134..0x14D].iter().fold(0u8, |a, &b| a.wrapping_add(b))).wrapping_sub(25);
    rom
}

pub fn nes() -> Vec<u8> {
    let mut rom = vec![0u8; 16 + 0x4000 + 0x2000];
    rom[0..4].copy_from_slice(b"NES\x1A"); rom[4] = 1; rom[5] = 1;
    let prg = 16;
    // reset: lda #$80 ; sta $2000 (NMI on) ; lda #$1E ; sta $2001 ; loop: inc $00 ; lda $00 ; sta $2005 ; jmp loop
    rom[prg..prg + 18].copy_from_slice(&[0xA9, 0x80, 0x8D, 0x00, 0x20, 0xA9, 0x1E, 0x8D, 0x01, 0x20,
        0xE6, 0x00, 0xA5, 0x00, 0x8D, 0x05, 0x20, 0x4C]);
    rom[prg + 18] = 0x0A; rom[prg + 19] = 0x80;                // jmp $800A
    // nmi: inc $01 ; rti
    rom[prg + 0x40..prg + 0x43].copy_from_slice(&[0xE6, 0x01, 0x40]);
    rom[prg + 0x3FFA] = 0x40; rom[prg + 0x3FFB] = 0x80;         // NMI  -> $8040
    rom[prg + 0x3FFC] = 0x00; rom[prg + 0x3FFD] = 0x80;         // RESET -> $8000
    for i in 0..0x2000 { rom[16 + 0x4000 + i] = (i * 7) as u8; }   // some tiles
    rom
}

pub fn gba() -> Vec<u8> {
    let mut rom = vec![0u8; 0x1000];
    // mov r0,#0x04000000 ; mov r1,#0x403 ; strh r1,[r0] ; (mode 3, bg2 on)
    // loop: ldr r2,[r0,#6] (vcount) ; add r2,r2,r2 ; str r2,[r0,#0x28] (bg2x) ; b loop
    let code: [u32; 7] = [0xE3A00301, 0xE3A01F01, 0xE3811003, 0xE1C010B0, 0xE1D020B6, 0xE5802028, 0xEAFFFFFC];
    for (i, w) in code.iter().enumerate() { rom[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes()); }
    rom
}

pub fn nds() -> Vec<u8> {
    let mut rom = vec![0u8; 0x1000];
    rom[0..8].copy_from_slice(b"STATEST\0");
    let put32 = |rom: &mut Vec<u8>, at: usize, v: u32| rom[at..at + 4].copy_from_slice(&v.to_le_bytes());
    put32(&mut rom, 0x20, 0x200); put32(&mut rom, 0x24, 0x0200_0000); put32(&mut rom, 0x28, 0x0200_0000); put32(&mut rom, 0x2C, 0x40);
    put32(&mut rom, 0x30, 0x400); put32(&mut rom, 0x34, 0x0380_0000); put32(&mut rom, 0x38, 0x0380_0000); put32(&mut rom, 0x3C, 0x40);
    put32(&mut rom, 0x80, 0x1000);
    // ARM9: mov r0,#0x04000000 ; mov r1,#0x10000 ; orr r1,r1,#3 ; str r1,[r0] (display on, mode 0)
    // loop: ldr r2,[r0,#4] ; add r2,r2,#1 ; str r2,[r0,#0x10] (bg0 scroll) ; b loop
    let a9: [u32; 8] = [0xE3A00301, 0xE3A01801, 0xE3811003, 0xE5801000, 0xE5902004, 0xE2822001, 0xE5802010, 0xEAFFFFFB];
    for (i, w) in a9.iter().enumerate() { put32(&mut rom, 0x200 + i * 4, *w); }
    // ARM7: loop: b .
    put32(&mut rom, 0x400, 0xEAFFFFFE);
    rom
}

/// (system, sample) for every core.
pub fn all() -> Vec<(&'static str, Vec<u8>)> {
    vec![("gb", gb()), ("nes", nes()), ("gba", gba()), ("nds", nds())]
}
